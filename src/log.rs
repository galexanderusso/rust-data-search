// Access log: one plain-text line per action, in monthly files, kept in the engine's own folder.
// The same form as the log of Tresorit Files and of Mail Files. It holds the questions asked, never an excerpt.
use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

pub struct Now {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// The time on this Mac's own clock, in its own time zone.
pub fn now() -> Now {
    local(unsafe { libc::time(std::ptr::null_mut()) })
}

fn local(t: libc::time_t) -> Now {
    // The system's own conversion to local time. It reads the time zone of the Mac and touches nothing else.
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm
    };
    Now { year: tm.tm_year + 1900, month: (tm.tm_mon + 1) as u32, day: tm.tm_mday as u32, hour: tm.tm_hour as u32, minute: tm.tm_min as u32, second: tm.tm_sec as u32 }
}

pub fn stamp() -> String {
    show(&now())
}

/// A moment recorded on a file, in the same form.
pub fn stamp_of_time(t: std::time::SystemTime) -> String {
    let secs = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    show(&local(secs as libc::time_t))
}

/// The day of a moment given in milliseconds, on this Mac's own clock: YYYY-MM-DD.
pub fn day_of_ms(ms: f64) -> String {
    let n = local((ms / 1000.0).floor() as libc::time_t);
    format!("{:04}-{:02}-{:02}", n.year, n.month, n.day)
}

/// The first moment of a day written as YYYY-MM-DD, on this Mac's own clock, in milliseconds. None when it is
/// not a day.
pub fn start_of_day_ms(day: &str) -> Option<f64> {
    let b = day.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' || !b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return None;
    }
    let (year, month, dom): (i32, i32, i32) = (day[0..4].parse().ok()?, day[5..7].parse().ok()?, day[8..10].parse().ok()?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&dom) || year < 1970 {
        return None;
    }
    let t = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        tm.tm_year = year - 1900;
        tm.tm_mon = month - 1;
        tm.tm_mday = dom;
        tm.tm_isdst = -1;
        libc::mktime(&mut tm)
    };
    // A day that does not exist (31 February) is moved on by the system: such a day is refused.
    let back = local(t);
    if t < 0 || back.month != month as u32 || back.day != dom as u32 {
        return None;
    }
    Some(t as f64 * 1000.0)
}

fn show(n: &Now) -> String {
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", n.year, n.month, n.day, n.hour, n.minute, n.second)
}

fn one_line(s: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for ch in s.chars() {
        if ch == '\r' || ch == '\n' {
            gap = true;
            continue;
        }
        if gap {
            out.push(' ');
            gap = false;
        }
        out.push(ch);
    }
    out.chars().take(600).collect()
}

pub struct AccessLog {
    dir: Option<PathBuf>,
}

impl AccessLog {
    pub fn new(dir: Option<PathBuf>) -> AccessLog {
        AccessLog { dir }
    }

    pub fn file_for(&self, month: &str) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(format!("access-{}.log", month)))
    }

    pub fn current_file(&self) -> Option<PathBuf> {
        let n = now();
        self.file_for(&format!("{:04}-{:02}", n.year, n.month))
    }

    /// Writes one line. A problem with the log never breaks a tool.
    pub fn log(&self, action: &str, target: &str, detail: &str) {
        let Some(file) = self.current_file() else { return };
        let mut line = format!("{} | {:<8} | {}", stamp(), action, one_line(target));
        if !detail.is_empty() {
            line.push_str(" | ");
            line.push_str(&one_line(detail));
        }
        line.push('\n');
        // The whole line goes out in one piece, so that the copies of the engine never mix their lines.
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).mode(0o600).open(&file) {
            let _ = f.write_all(line.as_bytes());
        }
    }

    /// The last lines of one month's file: (the file, the lines, how many lines the file holds).
    pub fn tail(&self, month: Option<&str>, most: usize) -> Result<(PathBuf, Vec<String>, usize), String> {
        let file = match month {
            Some(m) => self.file_for(m),
            None => self.current_file(),
        }
        .ok_or_else(|| "the engine has no folder to keep a log in".to_string())?;
        let text = match fs::read_to_string(&file) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("the log {} cannot be read: {}", file.display(), e)),
        };
        let all: Vec<&str> = text.lines().collect();
        let from = all.len().saturating_sub(most);
        Ok((file, all[from..].iter().map(|s| s.to_string()).collect(), all.len()))
    }
}
