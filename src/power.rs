// Is this Mac running on its battery, and how full is it?
//
// The rule: on battery the engine goes on taking in until the battery is at 15%.
// Then it stops taking in until the Mac is plugged in, and says so. Searching goes on.
//
// Asked of the system's own power tool, as Tresorit Files does (its lib/power.js): /usr/bin/pmset, by its full
// path, with nothing handed to it and nothing taken from the surroundings. It involves no connection. On Linux
// the answer is read from the files the system keeps on its power supplies. On a computer without a battery, or
// where the question cannot be answered, the answer is "mains power": such a computer is never held back.
//
// For the tests the answer is given from outside: DATASEARCH_POWER_FILE names a file that holds "mains", or
// "battery" and the charge ("battery 40"). It is read anew at every look, so that a test can pull the plug, let
// the battery run down and put the plug back. A file that is not there means mains power.
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// At this charge, and below it, taking in stops while the Mac is on its battery.
pub const STOP_AT_PERCENT: u32 = 15;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Power {
    pub battery: bool,
    /// The charge in per cent. None when it could not be read.
    pub percent: Option<u32>,
}

impl Power {
    pub const MAINS: Power = Power { battery: false, percent: None };

    /// On battery, with the charge at the stopping point or below it. A charge that could not be read never
    /// stops anything: the engine does not guess that the battery is low.
    pub fn low(&self) -> bool {
        self.battery && self.percent.map(|p| p <= STOP_AT_PERCENT).unwrap_or(false)
    }
}

/// The first number that stands directly before a "%" sign. (For the Mac's power tool, so it is built on the
/// Mac and for the tests only: elsewhere the compiler would rightly call it unused.)
#[cfg(any(target_os = "macos", test))]
fn percent_in(text: &str) -> Option<u32> {
    let bytes = text.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        if *b == b'%' {
            let start = bytes[..i].iter().rposition(|c| !c.is_ascii_digit()).map(|p| p + 1).unwrap_or(0);
            if start < i && i - start <= 3 {
                return text[start..i].parse().ok().map(|p: u32| p.min(100));
            }
        }
    }
    None
}

/// What the Mac's power tool printed, read as Tresorit Files reads it.
#[cfg(any(target_os = "macos", test))]
pub fn read_pmset(out: &str) -> Power {
    Power { battery: out.to_lowercase().contains("drawing from 'battery power'"), percent: percent_in(out) }
}

/// What a test wrote into its power file.
pub fn read_power_file(text: &str) -> Power {
    let mut parts = text.split_whitespace();
    match parts.next() {
        Some("battery") => Power { battery: true, percent: parts.next().and_then(|p| p.trim_end_matches('%').parse().ok()) },
        _ => Power::MAINS,
    }
}

#[cfg(target_os = "macos")]
fn ask_the_system() -> Power {
    use std::process::{Command, Stdio};
    let tool = "/usr/bin/pmset";
    if !std::path::Path::new(tool).exists() {
        return Power::MAINS;
    }
    let Ok(mut child) = Command::new(tool).args(["-g", "batt"]).env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else {
        return Power::MAINS;
    };
    // The tool answers at once. If it ever does not, it is ended after five seconds and the answer is "mains".
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Power::MAINS;
            }
        }
    }
    let mut out = String::new();
    if let Some(mut pipe) = child.stdout.take() {
        use std::io::Read;
        let _ = pipe.read_to_string(&mut out);
    }
    read_pmset(&out)
}

#[cfg(not(target_os = "macos"))]
fn ask_the_system() -> Power {
    let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") else { return Power::MAINS };
    let mut mains_online = false;
    let mut discharging = false;
    let mut percent: Option<u32> = None;
    for e in entries.flatten() {
        let read = |name: &str| std::fs::read_to_string(e.path().join(name)).map(|s| s.trim().to_string()).unwrap_or_default();
        match read("type").as_str() {
            "Mains" | "USB" => mains_online = mains_online || read("online") == "1",
            "Battery" => {
                discharging = discharging || read("status") == "Discharging";
                if percent.is_none() {
                    percent = read("capacity").parse().ok();
                }
            }
            _ => {}
        }
    }
    Power { battery: discharging && !mains_online, percent }
}

/// The state of the power now. The system is asked at most every fifteen seconds.
pub fn state() -> Power {
    if let Ok(file) = std::env::var("DATASEARCH_POWER_FILE") {
        if !file.trim().is_empty() {
            return std::fs::read_to_string(file.trim()).map(|t| read_power_file(&t)).unwrap_or(Power::MAINS);
        }
    }
    static LAST: Mutex<Option<(Instant, Power)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((when, power)) = *last {
        if when.elapsed() < Duration::from_secs(15) {
            return power;
        }
    }
    let power = ask_the_system();
    *last = Some((Instant::now(), power));
    power
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_of_the_power_tool_is_read_as_tresorit_files_reads_it() {
        // A desktop Mac: no battery at all.
        assert_eq!(read_pmset("Now drawing from 'AC Power'\n"), Power { battery: false, percent: None });
        // A laptop, plugged in.
        assert_eq!(read_pmset("Now drawing from 'AC Power'\n -InternalBattery-0 (id=4653155)\t100%; charged; 0:00 remaining present: true\n"), Power { battery: false, percent: Some(100) });
        // A laptop on its battery.
        let on_battery = read_pmset("Now drawing from 'Battery Power'\n -InternalBattery-0 (id=4653155)\t82%; discharging; 4:12 remaining present: true\n");
        assert_eq!(on_battery, Power { battery: true, percent: Some(82) });
        assert!(!on_battery.low());
        // Just unplugged, the time left still being worked out.
        assert_eq!(read_pmset("Now drawing from 'Battery Power'\n -InternalBattery-0 (id=4653155)\t15%; discharging; (no estimate) present: true\n"), Power { battery: true, percent: Some(15) });
        // Nothing that makes sense: mains power, and nothing is held back.
        assert_eq!(read_pmset(""), Power::MAINS);
        assert_eq!(read_pmset("pmset: command not understood"), Power::MAINS);
    }

    #[test]
    fn taking_in_stops_at_fifteen_per_cent_on_battery_and_at_no_other_time() {
        assert!(!Power { battery: true, percent: Some(16) }.low());
        assert!(Power { battery: true, percent: Some(15) }.low());
        assert!(Power { battery: true, percent: Some(3) }.low());
        assert!(!Power { battery: false, percent: Some(3) }.low(), "plugged in, a nearly empty battery holds nothing back");
        assert!(!Power { battery: true, percent: None }.low(), "a charge that could not be read stops nothing");
        assert!(!Power::MAINS.low());
        assert_eq!(read_power_file("battery 40\n"), Power { battery: true, percent: Some(40) });
        assert_eq!(read_power_file("battery 15%"), Power { battery: true, percent: Some(15) });
        assert_eq!(read_power_file("battery"), Power { battery: true, percent: None });
        assert_eq!(read_power_file("mains"), Power::MAINS);
        assert_eq!(read_power_file(""), Power::MAINS);
    }
}
