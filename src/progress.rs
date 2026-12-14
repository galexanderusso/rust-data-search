// The file of progress, for watching long work from outside the engine (since 0.1.18): one bar for each source
// and each way of taking in, each with its own expected end.
//
// The engine keeps no window and opens no connection, so it cannot show a bar or an icon by itself. It writes a
// small file of its own instead, `progress.json` in the engine's folder, which a watcher on this Mac can read
// without reading the engine's inner files. Its layout carries its own version number and stays the same from
// build to build: a reader that knows a version can rely on every field of it below. The file is written whole each
// time, under another name first and then put in place, so that a reader never sees half of it. It holds counts
// and times only: no name of any document, mailbox or message, and no text.
//
// Version 2, since 0.2.0 (Box as a third source), is version 1 with one change:
// "passes" holds any number of passes, each naming its source, in the order Tresorit, mail, Box, words before
// meaning. Box is there from the engine's first look at it; an engine that has never looked at Box (Box Drive not
// on the Mac, or the setting "Box folders to take" says "none") writes the four passes of version 1 under "v": 2. A watcher that knows only version 1 shows nothing for a file
// of version 2: the watcher 0.2.0 reads both, and is installed with the engine 0.2.0.
//
// Version 1 (the engine until 0.1.19):
//   "v": 1
//   "engine": "0.1.19"                 the version of the engine that wrote it
//   "written": "2026-11-30 01:02:03"   when it was written, the Mac's own time. The engine writes it again
//                                      whenever a figure changes state, and at least every 30 seconds between
//                                      two stretches of work, at work or not. One stretch can take longer: the
//                                      model on a very long text, or the first look at a great deal of mail,
//                                      a few minutes on a busy Mac. So a file older than five minutes means
//                                      the engine has stopped (the Claude app closed, the Mac asleep)
//   "written_ms": 1796000000000        the same, in milliseconds since 1970
//   "process": 5783                    the process of the copy of the engine that wrote it
//   "self_check": "passed"             "passed", "did not pass" or "not run yet". Until it has passed the
//                                      engine takes nothing in, and the four passes do not move
//   "passes": four, always in this order:
//      Tresorit, words; Tresorit, meaning; mail, words; mail, meaning
// Each pass:
//   "what": "words" or "meaning";  "source": "tresorit" or "mail" (version 2: or "box")
//   "state":        "not looked at yet", "under way", "complete", "not covered", "waiting for mains power",
//                   "off" (meaning switched off in the settings), "no model", "problem"
//   "why":          one line, when the state is "not covered", "no model" or "problem"; else ""
//   "done", "of":   whole numbers; "unit" says of what ("documents", "messages", "texts"; version 2: "files").
//                   For Box words, "of" counts also what the reader of Box files has still to read, and what
//                   waits for mains power for its text recognition: the reader does the slow part
//   "percent":      0 to 100, a whole number (100 only when all is done)
//   "as_of":        when the engine last knew these figures, the Mac's own time
//   "as_of_ms":     the same in milliseconds since 1970, or null when not known
//   "started":      when the work under way began, the Mac's own time; null when nothing is under way
//   "started_ms":   the same in milliseconds since 1970, or null
//   "estimating":   true while the work is under way and too young for a fair estimate
//   "seconds_left": the time left at the speed so far, or null (not under way, or estimating)
//   "expected_end": when it should be done at that speed, the Mac's own time, or null. An estimate: the speed
//                   of the model differs from text to text.
//   "expected_end_ms": the same in milliseconds since 1970, or null
//
// The times as numbers mean the same whatever the clock of the Mac does: the times as text are the Mac's own
// time without its zone, and are an hour out around the two changes of the clock each year.
//
// Added in 0.1.19, inside version 1: "self_check", "as_of_ms" and
// "expected_end_ms". Nothing was changed or taken away, so a reader of version 1 still finds every field it
// knew; a reader that uses the three new ones must allow them to be missing in a file written by 0.1.18.
//
// The meaning of the two sources is one piece of work: the model reads the texts of both in one queue. The
// expected end of each source is when the last of its texts in that queue should be read.
use crate::intake::{Intake, Look, MailRecord, Record};
use crate::reader;
use crate::pass::{Progress, Share};
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const VERSION: u32 = 2;
pub const FILE: &str = "progress.json";
/// The file is written at least this often, and, while nothing changes state, no more often than every few
/// seconds. An estimate is given once the work has been under way for a while: on 29 November the first
/// minutes of the model ran at twice the later speed.
const AT_LEAST_EVERY_MS: u64 = 30_000;
const AT_MOST_EVERY_MS: u64 = 3_000;
const WORDS_SETTLE_MS: u64 = 60_000;
const MEANING_SETTLE_MS: u64 = 10 * 60_000;

/// The tests shorten these times (DATASEARCH_TEST_PROGRESS_MS: "at least every, at most every, settle"). Not in
/// the installer sheet, and never set in real use.
fn times() -> (u64, u64, Option<u64>) {
    let set: Vec<u64> = std::env::var("DATASEARCH_TEST_PROGRESS_MS").unwrap_or_default().split(',').filter_map(|v| v.trim().parse().ok()).collect();
    match set.as_slice() {
        [at_least, at_most, settle] => (*at_least, *at_most, Some(*settle)),
        _ => (AT_LEAST_EVERY_MS, AT_MOST_EVERY_MS, None),
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Pass {
    pub what: &'static str,
    pub source: &'static str,
    pub state: String,
    pub why: String,
    pub done: u64,
    pub of: u64,
    pub unit: &'static str,
    pub percent: u64,
    pub as_of: String,
    pub as_of_ms: Option<u64>,
    pub started: Option<String>,
    pub started_ms: Option<u64>,
    pub estimating: bool,
    pub seconds_left: Option<u64>,
    pub expected_end: Option<String>,
    pub expected_end_ms: Option<u64>,
}

#[derive(Serialize)]
struct File<'a> {
    v: u32,
    engine: &'a str,
    written: String,
    written_ms: u64,
    process: u32,
    self_check: &'static str,
    passes: Vec<Pass>,
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn stamp_ms(ms: u64) -> String {
    crate::log::stamp_of_time(UNIX_EPOCH + Duration::from_millis(ms))
}

fn percent(done: u64, of: u64, complete: bool) -> u64 {
    if of == 0 {
        return if complete { 100 } else { 0 };
    }
    if done >= of {
        return 100;
    }
    (done * 100 / of).min(99)
}

fn blank(what: &'static str, source: &'static str, unit: &'static str) -> Pass {
    Pass { what, source, state: "not looked at yet".to_string(), why: String::new(), done: 0, of: 0, unit, percent: 0, as_of: String::new(), as_of_ms: None, started: None, started_ms: None, estimating: false, seconds_left: None, expected_end: None, expected_end_ms: None }
}

/// The time left and the end, from a start, an amount left and a speed in that amount an hour.
fn timing(p: &mut Pass, started_ms: u64, settle_ms: u64, left: f64, per_hour: f64) {
    p.started_ms = Some(started_ms);
    p.started = Some(stamp_ms(started_ms));
    if now_ms().saturating_sub(started_ms) < times().2.unwrap_or(settle_ms) || per_hour <= 0.0 {
        p.estimating = true;
        return;
    }
    let seconds = (left / per_hour * 3600.0).round().max(0.0) as u64;
    p.seconds_left = Some(seconds);
    p.expected_end_ms = Some(now_ms() + seconds * 1000);
    p.expected_end = p.expected_end_ms.map(stamp_ms);
}

/// The pass of the words over one source, from the engine's record of its last look.
fn words(source: &'static str, unit: &'static str, held: usize, last: Option<&Look>) -> Pass {
    let mut p = blank("words", source, unit);
    let Some(last) = last else { return p };
    p.as_of = last.when.clone();
    p.as_of_ms = (last.when_ms > 0).then_some(last.when_ms);
    if last.state != "taken" {
        // What is held is shown by no search while the source cannot be read (explore.rs).
        p.state = "not covered".to_string();
        p.why = last.why.clone();
        return p;
    }
    p.done = held as u64;
    p.of = (last.readable.saturating_sub(last.kept_out) as u64).max(p.done);
    if last.wait_power > 0 {
        p.state = "waiting for mains power".to_string();
    } else if last.under_way {
        p.state = "under way".to_string();
        p.as_of = crate::log::stamp();
        p.as_of_ms = Some(now_ms());
        let elapsed_h = now_ms().saturating_sub(last.started_ms) as f64 / 3_600_000.0;
        let per_hour = if elapsed_h > 0.0 { last.newly_taken as f64 / elapsed_h } else { 0.0 };
        let left = p.of.saturating_sub(p.done) as f64;
        if last.started_ms > 0 {
            timing(&mut p, last.started_ms, WORDS_SETTLE_MS, left, per_hour);
        }
    } else {
        p.state = "complete".to_string();
    }
    p.percent = percent(p.done, p.of, p.state == "complete");
    p
}

/// The words of Box: what is taken in, against what the reader of Box files has read and has still to read.
fn box_words(held: usize, last: Option<&Look>, read: Option<&reader::State>, started: &mut u64) -> Pass {
    let mut p = words("box", "files", held, last);
    if p.state == "not covered" || last.is_none() {
        return p;
    }
    let Some(r) = read else { return p };
    let more = r.to_read + r.wait_mains;
    p.of = p.of.max(p.done) + more;
    if r.to_read > 0 || (r.state == "stopped" && more > 0) || (r.wait_mains > 0 && !crate::power::state().battery) || p.state == "under way" {
        p.state = "under way".to_string();
        if *started == 0 {
            *started = now_ms();
        }
        p.as_of = crate::log::stamp();
        p.as_of_ms = Some(now_ms());
        let elapsed_h = now_ms().saturating_sub(*started) as f64 / 3_600_000.0;
        let per_hour = if elapsed_h > 0.0 { held as f64 / elapsed_h } else { 0.0 };
        let left = p.of.saturating_sub(p.done) as f64;
        timing(&mut p, *started, WORDS_SETTLE_MS, left, per_hour);
    } else if r.wait_mains > 0 {
        p.state = "waiting for mains power".to_string();
        *started = 0;
    } else {
        *started = 0;
    }
    p.percent = percent(p.done, p.of, p.state == "complete");
    p
}

/// The meaning of one source, from the record of the model's pass.
fn meaning(source: &'static str, share: &Share, m: Option<&Progress>, words: &Pass) -> Pass {
    let mut p = blank("meaning", source, "texts");
    let Some(m) = m else {
        if words.state == "not covered" {
            p.state = words.state.clone();
            p.why = words.why.clone();
        }
        return p;
    };
    p.as_of = m.when.clone();
    p.as_of_ms = (m.when_ms > 0).then_some(m.when_ms);
    p.done = share.gone as u64;
    p.of = (share.to_go as u64).max(p.done);
    p.state = match m.state.as_str() {
        _ if share.to_go == 0 && words.state != "complete" && words.state != "under way" => words.state.clone(),
        "off" | "no model" | "problem" | "waiting for mains power" => m.state.clone(),
        _ if share.gone >= share.to_go => "complete".to_string(),
        state => state.to_string(),
    };
    if p.state == "not covered" {
        p.why = words.why.clone();
    } else if p.state == "no model" || p.state == "problem" {
        p.why = m.why.clone();
    }
    p.percent = percent(p.done, p.of, p.state == "complete");
    if p.state == "under way" && m.started_ms > 0 {
        // The model's speed is in passages; a text has as many passages as the ones read so far, on average.
        let texts_per_hour = if m.passages > 0 && m.gone > 0 { m.rate * 3600.0 * m.gone as f64 / m.passages as f64 } else { 0.0 };
        timing(&mut p, m.started_ms, MEANING_SETTLE_MS, share.until as f64, texts_per_hour);
    }
    p
}

/// The passes as they stand: Tresorit and mail, and Box once the engine has looked at it.
pub fn passes(t: &Record, m: &MailRecord, b: &Record, read: Option<&reader::State>, model: Option<&Progress>) -> Vec<Pass> {
    all_passes((t.docs.len(), t.last.clone()), (m.messages.len(), m.last.clone()), (b.docs.len(), b.last.clone()), read, model, &mut 0)
}

fn all_passes(t: (usize, Option<Look>), m: (usize, Option<Look>), b: (usize, Option<Look>), read: Option<&reader::State>, model: Option<&Progress>, box_started: &mut u64) -> Vec<Pass> {
    let tw = words("tresorit", "documents", t.0, t.1.as_ref());
    let mw = words("mail", "messages", m.0, m.1.as_ref());
    let none = Share::default();
    let tm = meaning("tresorit", model.map(|p| &p.tresorit).unwrap_or(&none), model, &tw);
    let mm = meaning("mail", model.map(|p| &p.mail).unwrap_or(&none), model, &mw);
    let mut all = vec![tw, tm, mw, mm];
    if b.1.is_some() {
        let bw = box_words(b.0, b.1.as_ref(), read, box_started);
        let bm = meaning("box", model.map(|p| &p.r#box).unwrap_or(&none), model, &bw);
        all.extend([bw, bm]);
    }
    all
}

// ---- Writing the file. Only the copy that does the background work writes it, as it writes its records. It
// keeps what it last wrote into its records in memory, so that the file can be written often without the
// records being read from disk each time.
#[derive(Default)]
struct Known {
    tresorit: Option<(usize, Option<Look>)>,
    mail: Option<(usize, Option<Look>)>,
    r#box: Option<(usize, Option<Look>)>,
    box_started: u64,
    model: Option<Option<Progress>>,
    written_ms: u64,
    states: Vec<String>,
}

static KNOWN: Mutex<BTreeMap<PathBuf, Known>> = Mutex::new(BTreeMap::new());

pub fn note_tresorit(data: &Path, record: &Record) {
    note(data, |k| k.tresorit = Some((record.docs.len(), record.last.clone())));
}

pub fn note_box(data: &Path, record: &Record) {
    note(data, |k| k.r#box = Some((record.docs.len(), record.last.clone())));
}

/// The reader of Box files ended a round: its figures go into the Box pass.
pub fn note_reader(data: &Path) {
    note(data, |_| {});
}

pub fn note_mail(data: &Path, record: &MailRecord) {
    note(data, |k| k.mail = Some((record.messages.len(), record.last.clone())));
}

pub fn note_model(data: &Path, progress: &Progress) {
    note(data, |k| k.model = Some(Some(progress.clone())));
}

/// Writes the file again if work is under way and it was last written long enough ago. Called by the copy
/// that does the background work between two stretches of work.
pub fn keep_fresh(data: &Path) {
    let due = KNOWN.lock().map(|m| m.get(data).map(|k| now_ms().saturating_sub(k.written_ms) >= times().0).unwrap_or(true)).unwrap_or(false);
    if due {
        note(data, |_| {});
    }
}

fn note(data: &Path, change: impl FnOnce(&mut Known)) {
    let Ok(mut all) = KNOWN.lock() else { return };
    let k = all.entry(data.to_path_buf()).or_default();
    change(k);
    let intake = Intake::new(data);
    let t = match &k.tresorit {
        Some((n, last)) => (*n, last.clone()),
        None => {
            let r = intake.load();
            let v = (r.docs.len(), r.last.clone());
            k.tresorit = Some(v.clone());
            v
        }
    };
    let m = match &k.mail {
        Some((n, last)) => (*n, last.clone()),
        None => {
            let r = intake.load_mail();
            let v = (r.messages.len(), r.last.clone());
            k.mail = Some(v.clone());
            v
        }
    };
    let model = match &k.model {
        Some(p) => p.clone(),
        None => {
            let p = crate::pass::load_progress(data);
            k.model = Some(p.clone());
            p
        }
    };
    let b = match &k.r#box {
        Some((n, last)) => (*n, last.clone()),
        None => {
            let r = intake.load_box();
            let v = (r.docs.len(), r.last.clone());
            k.r#box = Some(v.clone());
            v
        }
    };
    let read = reader::state(data);
    let passes = all_passes(t, m, b, read.as_ref(), model.as_ref(), &mut k.box_started);
    let self_check = crate::check::state(data);
    let mut states: Vec<String> = passes.iter().map(|p| p.state.clone()).collect();
    states.push(self_check.to_string());
    let now = now_ms();
    if states == k.states && now.saturating_sub(k.written_ms) < times().1 {
        return;
    }
    let file = File { v: VERSION, engine: crate::config::VERSION, written: stamp_ms(now), written_ms: now, process: std::process::id(), self_check, passes };
    let Ok(json) = serde_json::to_string_pretty(&file) else { return };
    let tmp = data.join(format!("{}.{}.tmp", FILE, std::process::id()));
    let written = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp).and_then(|mut f| f.write_all(json.as_bytes()));
    if written.is_ok() && std::fs::rename(&tmp, data.join(FILE)).is_ok() {
        k.written_ms = now;
        k.states = states;
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// One line of the status report for one pass: a bar of twenty blocks, and what it means.
pub fn line(p: &Pass) -> String {
    let name = format!("{}, {}:", match p.source { "tresorit" => "Tresorit", "box" => "Box", _ => "Mail" }, p.what);
    let full = (p.percent as usize * 20 + 50) / 100;
    let bar: String = (0..20).map(|i| if i < full { '\u{2588}' } else { '\u{2591}' }).collect();
    let mut s = format!("  {:<19} {} {:>3}%", name, bar, p.percent);
    match p.state.as_str() {
        "under way" => {
            s.push_str(&format!(", {} of {} {}", crate::intake::thousands(p.done), crate::intake::thousands(p.of), p.unit));
            match (&p.expected_end, p.estimating) {
                (Some(end), _) => s.push_str(&format!("; ready about {}, at the speed so far", &end[..end.len().min(16)])),
                (None, true) => s.push_str("; estimating the time left"),
                _ => {}
            }
        }
        "complete" => s.push_str(&format!(", ready: {} of {} {}", crate::intake::thousands(p.done), crate::intake::thousands(p.of), p.unit)),
        other => s.push_str(&format!(", {}", other)),
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_percent_is_whole_and_reaches_100_only_when_all_is_done() {
        assert_eq!(percent(0, 0, false), 0);
        assert_eq!(percent(0, 0, true), 100);
        assert_eq!(percent(1, 3, false), 33);
        assert_eq!(percent(999, 1000, false), 99);
        assert_eq!(percent(1000, 1000, false), 100);
    }

    #[test]
    fn a_line_of_the_status_shows_twenty_blocks() {
        let mut p = blank("meaning", "mail", "texts");
        p.state = "under way".into();
        p.done = 50;
        p.of = 100;
        p.percent = 50;
        p.estimating = true;
        assert_eq!(line(&p), format!("  Mail, meaning:      {}{}  50%, 50 of 100 texts; estimating the time left", "\u{2588}".repeat(10), "\u{2591}".repeat(10)));
    }
}
