// The self-check: the engine tries itself on this Mac before it takes anything in or answers a search.
//
// The rule: no searching after an update until the self-check passes on that Mac. The pattern is
// the one of the two connectors. The engine sets up a small made-up library in a folder of its own inside its
// own folder: a made-up index as Tresorit Files keeps one, a made-up index as Mail Files keeps one, and a
// trial copy of the engine's own files. It runs its own taking in and its own search on them, the very code
// that Claude's questions go through, and compares what comes back with what must come back. Then it looks at
// the real sources only as far as to say whether their layout is one it understands.
//
// When every check has passed it leaves a mark in the engine's folder. The mark counts for this version of
// the engine, on this computer, under this version of the system. After an update of either, the engine is
// back to taking nothing in and answering no search until the check has passed again.
//
// The check runs by itself: the copy that does the background work runs it when there is no mark that counts
// (tools.rs). It can be asked for at any time through the status tool.
//
// Nothing here reads a real document or a real message, and nothing is written outside the engine's folder.
// The made-up texts are removed when the check is over, passed or not.
use crate::config::{Config, VERSION};
use crate::intake::Intake;
use crate::tools::{Engine, EXPLORE};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// What the mark holds. It says nothing of any document or message.
#[derive(Serialize, Deserialize, Clone)]
pub struct Mark {
    pub version: String,
    /// The name of the computer at the time, for the reader only: the mark is not tied to it.
    pub host: String,
    /// The computer itself (see `this_computer`). A mark without it, as 0.1.15 and earlier left it, does not count.
    #[serde(default)]
    pub computer: String,
    pub system: String,
    pub machine: String,
    pub when: String,
    pub checks: usize,
}

/// The last self-check on this Mac, passed or not, so that every copy can report it.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Last {
    pub version: String,
    pub when: String,
    pub passed: bool,
    pub checks: usize,
    /// What did not pass, each with its reason. Empty when all passed.
    pub failed: Vec<String>,
}

pub struct Outcome {
    pub report: String,
    /// One line for the access log.
    pub line: String,
}

fn mark_file(data: &Path) -> PathBuf {
    data.join("self-check-passed.json")
}

fn folder(data: &Path) -> PathBuf {
    data.join("self-check")
}

/// This computer as the system names it: (its name, the version of the system, the kind of chip).
fn computer() -> (String, String, String) {
    let mut u: libc::utsname = unsafe { std::mem::zeroed() };
    if unsafe { libc::uname(&mut u) } != 0 {
        return (String::new(), String::new(), String::new());
    }
    let text = |field: &[libc::c_char]| unsafe { std::ffi::CStr::from_ptr(field.as_ptr()) }.to_string_lossy().to_string();
    (text(&u.nodename), text(&u.release), text(&u.machine))
}

/// What the system keeps to tell this computer from every other, when it keeps such a thing: on the Mac the
/// identifier of the machine, elsewhere the one the system made for itself when it was set up.
#[cfg(target_os = "macos")]
fn identifier_of_the_machine() -> Option<Vec<u8>> {
    let mut id = [0u8; 16];
    let wait = libc::timespec { tv_sec: 5, tv_nsec: 0 };
    (unsafe { libc::gethostuuid(id.as_mut_ptr(), &wait) } == 0 && id.iter().any(|b| *b != 0)).then(|| id.to_vec())
}

#[cfg(not(target_os = "macos"))]
fn identifier_of_the_machine() -> Option<Vec<u8>> {
    let text = std::fs::read_to_string("/etc/machine-id").ok()?;
    (!text.trim().is_empty()).then(|| text.trim().as_bytes().to_vec())
}

/// This computer itself, for the mark. Until 0.1.15 the mark was tied to the computer's name, and a laptop
/// takes another name from one network to the next: the check then ran again for nothing and searches were
/// refused meanwhile. The identifier of the machine does not change. It is
/// not kept and not shown anywhere: the mark holds only a fingerprint made from it, which is of no use
/// outside this engine. Where the system keeps no identifier, the name is all there is.
fn this_computer(name: &str) -> String {
    let from = identifier_of_the_machine().unwrap_or_else(|| format!("by its name: {}", name).into_bytes());
    let mut print = Sha256::new();
    print.update(b"Rust Data Search: the computer a self-check was passed on\n");
    print.update(&from);
    print.finalize().iter().take(16).map(|b| format!("{:02x}", b)).collect()
}

/// The mark, when it counts: left by this version of the engine, on this computer, under this system.
pub fn passed(data: &Path) -> Option<Mark> {
    let mark: Mark = serde_json::from_str(&std::fs::read_to_string(mark_file(data)).ok()?).ok()?;
    let (host, system, machine) = computer();
    (mark.version == VERSION && mark.computer == this_computer(&host) && mark.system == system && mark.machine == machine).then_some(mark)
}

fn write_private(file: &Path, text: &str) -> std::io::Result<()> {
    let tmp = PathBuf::from(format!("{}.{}.tmp", file.display(), std::process::id()));
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
    f.write_all(text.as_bytes())?;
    drop(f);
    std::fs::rename(&tmp, file)
}

fn last_file(data: &Path) -> PathBuf {
    data.join("self-check-last.json")
}

fn last(data: &Path) -> Option<Last> {
    serde_json::from_str(&std::fs::read_to_string(last_file(data)).ok()?).ok()
}

/// The self-check in a word, for the file of progress: "passed", "did not pass" (it was tried for this version
/// and failed) or "not run yet".
pub fn state(data: &Path) -> &'static str {
    if passed(data).is_some() {
        "passed"
    } else if last(data).map(|l| l.version == VERSION && !l.passed).unwrap_or(false) {
        "did not pass"
    } else {
        "not run yet"
    }
}

/// What the gate says while it is shut, for a search that it refuses. None when the engine may search.
pub fn shut(cfg: &Config, data: &Path) -> Option<String> {
    if !cfg.gate || passed(data).is_some() {
        return None;
    }
    Some(match last(data).filter(|l| l.version == VERSION && !l.passed) {
        Some(l) => format!("the self-check of the engine did not pass on this Mac ({}): {}", l.when, l.failed.first().cloned().unwrap_or_default()),
        None => "the self-check of the engine has not passed yet on this Mac for this version. It runs by itself within moments of the start".to_string(),
    })
}

/// The lines of the status report.
pub fn describe(cfg: &Config, data: Option<&Path>) -> Vec<String> {
    let Some(data) = data else { return vec!["Self-check: NOT RUN. The engine has no folder to try itself in.".to_string()] };
    if let Some(mark) = passed(data) {
        return vec![format!("Self-check: PASSED on this Mac for this version, on {} ({} checks). It is run again by itself after every update of the engine or of macOS.", mark.when, mark.checks)];
    }
    let mut out = Vec::new();
    match last(data).filter(|l| l.version == VERSION && !l.passed) {
        Some(l) => {
            out.push(format!("Self-check: NOT PASSED on this Mac, on {}. {} of {} checks did not pass:", l.when, l.failed.len(), l.checks));
            out.extend(l.failed.iter().map(|f| format!("    {}", f)));
        }
        None => out.push("Self-check: NOT PASSED YET on this Mac for this version. It runs by itself within moments of the start.".to_string()),
    }
    if cfg.gate {
        out.push("  UNTIL IT HAS PASSED THE ENGINE TAKES NOTHING IN AND ANSWERS NO SEARCH. To run it now, call datasearch_status with self_check set to true. Meanwhile use tresorit_search_contents and mail_search.".to_string());
    }
    out
}

// ---- The made-up library ---------------------------------------------------------------------------------------
// Every word below is invented for this check. The longer words with figures stand in one text each, so that a
// search for one of them has exactly one right answer.
const SUPPLY: &str = "Trial/Contracts/supply.txt";
const SUPPLY_TEXT: &str = "The supply agreements with Alder Works were renewed in December. The reference of this made-up text is heronsbill4471.";
const GARDEN: &str = "Trial/Notes/garden.txt";
const GARDEN_TEXT: &str = "Tomatoes and beans were planted in the garden in spring.";
const GARDEN_COPY: &str = "Trial/Notes/Old/garden once more.txt";
const GARDEN_COPY_TEXT: &str = "TOMATOES and beans  were planted in the garden, in spring";
const KEPT_OUT: &str = "Trial/Kept out/vault.txt";
const KEPT_OUT_TEXT: &str = "The made-up word quillwort9038 stands only in this text, which lies in a folder on the list.";
const LATER: &str = "Trial/Listed later/plan.txt";
const LATER_TEXT: &str = "The made-up word marshwren5526 stands only in this text. Its folder is put on the list after it was taken in.";
const LONG: &str = "Trial/Reports/long.txt";
const LONG_MIDDLE: &str = "The bittern was heard at the reservoir on Tuesday.";
const MESSAGE_WORD: &str = "siskinfield7715";
/// The made-up Box of the trial: a folder taken, and a folder inside it on the Box "do not index" list.
pub const BOX_FOLDER: &str = "Trial Box";
pub const BOX_KEPT_OUT: &str = "Trial Box/Kept out";
const PRIVATE_WORD: &str = "dunlinmere6620";

fn long_text() -> String {
    format!("{}{} {}", "Nothing of note was written down that week. ".repeat(40), LONG_MIDDLE, "Nothing of note was written down the week after. ".repeat(40))
}

/// One entry of the catalog as Tresorit Files writes it for a document that it has read.
fn entry(text: &str) -> serde_json::Value {
    json!({ "s": 1000 + text.len(), "m": 1795000000000.5f64, "st": "ok", "c": text.encode_utf16().count(), "n": "", "f": text.len(), "fv": 2 })
}

fn write_tresorit(index: &Path, version: u64, docs: &[(&str, String)], list: &[&str]) -> std::io::Result<()> {
    std::fs::create_dir_all(index.join("text"))?;
    let mut entries = serde_json::Map::new();
    for (path, text) in docs {
        std::fs::write(crate::tresorit::text_file(index, path), text)?;
        entries.insert(path.to_string(), entry(text));
    }
    std::fs::write(index.join("catalog.json"), json!({ "v": version, "entries": entries }).to_string())?;
    write_list(index, list)
}

fn write_list(index: &Path, list: &[&str]) -> std::io::Result<()> {
    std::fs::write(index.join("not-indexed.confirmed.json"), json!({ "folders": list, "when": "2026-11-27 09:15:00", "version": "made up for the self-check" }).to_string())
}

/// A made-up index as Mail Files keeps one, with or without its hand-over table. Two messages: one in a
/// mailbox that Mail Files marks as covered, one in a mailbox that it marks as kept out.
///
/// It is made by the statements Mail Files makes its own with (lib/textindex.js, as read), in the same mode,
/// with a journal beside the database, and the connection is handed back and kept open by the caller, as a
/// running connector keeps its own: so the engine's copying of the database with its journal is tried here
/// too. (Until 0.1.15 this stand-in named one column otherwise and had no journal.)
fn write_mail(index: &Path, with_table: bool) -> Result<rusqlite::Connection, String> {
    std::fs::create_dir_all(index).map_err(|e| e.to_string())?;
    let db = rusqlite::Connection::open(index.join("search.sqlite")).map_err(|e| e.to_string())?;
    let run = |sql: &str| db.execute_batch(sql).map_err(|e| e.to_string());
    run(r#"PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;
        CREATE TABLE IF NOT EXISTS info (key TEXT PRIMARY KEY, value TEXT);
        CREATE TABLE IF NOT EXISTS docs (id INTEGER PRIMARY KEY, stamp TEXT NOT NULL, state TEXT NOT NULL, files TEXT NOT NULL DEFAULT '');
        CREATE VIRTUAL TABLE IF NOT EXISTS texts USING fts5(subject, people, body, files, tokenize = "unicode61 remove_diacritics 2");
        CREATE TABLE IF NOT EXISTS files (id INTEGER PRIMARY KEY, msg INTEGER NOT NULL, part TEXT NOT NULL, name TEXT NOT NULL, state TEXT NOT NULL, why TEXT NOT NULL DEFAULT '', chars INTEGER NOT NULL DEFAULT 0, whole INTEGER NOT NULL DEFAULT 0, tries INTEGER NOT NULL DEFAULT 0);
        CREATE INDEX IF NOT EXISTS files_msg ON files (msg);
        CREATE INDEX IF NOT EXISTS files_state ON files (state);
        CREATE VIRTUAL TABLE IF NOT EXISTS filetexts USING fts5(body, tokenize = "unicode61 remove_diacritics 2");
        INSERT INTO info (key, value) VALUES ('format', '2');"#)?;
    // Received at noon on 3 October 2026, counted from 2001 as Mail counts today.
    let received = 1_791_028_800i64 - 978_307_200;
    for (id, mailbox, subject, word) in [(9001i64, 7, "Made-up message one", MESSAGE_WORD), (9002, 8, "Made-up message two", PRIVATE_WORD)] {
        let stamp = format!("{}|{}", received, mailbox);
        let body = format!("The made-up word {} stands only in this message.", word);
        db.execute("INSERT INTO texts (rowid, subject, people, body, files) VALUES (?1, ?2, 'Made Up made.up@example.com', ?3, '')", rusqlite::params![id, subject, body]).map_err(|e| e.to_string())?;
        db.execute("INSERT INTO docs (id, stamp, state, files) VALUES (?1, ?2, 'ok', '1')", rusqlite::params![id, stamp]).map_err(|e| e.to_string())?;
    }
    if with_table {
        // Two accounts bear the same name, "Trial": the covered mailbox lies in one, the kept-out one in the
        // other, and both mailboxes are called "Inbox". Only Mail's numbers tell them apart.
        run("CREATE TABLE IF NOT EXISTS handover_messages (id INTEGER PRIMARY KEY, received INTEGER NOT NULL, sent INTEGER NOT NULL, sender_name TEXT NOT NULL, sender_address TEXT NOT NULL, recipients TEXT NOT NULL, mailbox INTEGER NOT NULL, message_id TEXT NOT NULL, thread TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS handover_mailboxes (number INTEGER PRIMARY KEY, account_id TEXT NOT NULL, account TEXT NOT NULL, mailbox TEXT NOT NULL, kind TEXT NOT NULL, state TEXT NOT NULL);
            INSERT INTO handover_messages VALUES (9001, 1791028800, 1791028800, 'Made Up', 'made.up@example.com', '[]', 7, '<9001@example.com>', '');
            INSERT INTO handover_messages VALUES (9002, 1791028800, 1791028800, 'Made Up', 'made.up@example.com', '[]', 8, '<9002@example.com>', '');
            INSERT INTO handover_mailboxes VALUES (7, 'MADE-UP-ACCOUNT-1', 'Trial', 'Inbox', 'inbox', 'covered');
            INSERT INTO handover_mailboxes VALUES (8, 'MADE-UP-ACCOUNT-2', 'Trial', 'Inbox', 'inbox', 'not-indexed');
            INSERT INTO info (key, value) VALUES ('handover-list', 'the Inbox of the second account named Trial');
            INSERT INTO info (key, value) VALUES ('handover-applied', '2026-11-27 09:00:00');
            INSERT INTO info (key, value) VALUES ('handover', '1');")?;
    }
    Ok(db)
}

/// Every file under a folder: its name, size, date and fingerprint. Two such lists are the same only when no
/// file was made, changed, touched or removed in between.
fn tree(dir: &Path) -> Vec<String> {
    fn walk(top: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let path = e.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
            let name = path.strip_prefix(top).unwrap_or(&path).display().to_string();
            if meta.is_dir() {
                out.push(format!("{}/", name));
                walk(top, &path, out);
            } else {
                let print: String = std::fs::read(&path).map(|b| Sha256::digest(&b).iter().map(|x| format!("{:02x}", x)).collect()).unwrap_or_default();
                out.push(format!("{} {} {}.{} {}", name, meta.len(), meta.mtime(), meta.mtime_nsec(), print));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

/// Whether a made-up word stands in any file under a folder, read as it lies on the disk.
fn on_disk(dir: &Path, word: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    for e in entries.flatten() {
        let path = e.path();
        if path.is_dir() {
            if on_disk(&path, word) {
                return true;
            }
        } else if let Ok(bytes) = std::fs::read(&path) {
            if bytes.windows(word.len()).any(|w| w == word.as_bytes()) {
                return true;
            }
        }
    }
    false
}

/// What a search of the trial copy shows: (the reply, its results in order, by what each is called).
fn search(trial: &Engine, args: serde_json::Value) -> (String, Vec<String>) {
    let reply = trial.call(EXPLORE, &args).map(|r| r.text).unwrap_or_default();
    let shown = reply.lines().filter(|l| !l.starts_with(' ')).filter_map(|l| l.split_once(". ").filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())).map(|(_, p)| p.to_string())).collect();
    (reply, shown)
}

struct Checks {
    done: Vec<(bool, String, String)>,
}

impl Checks {
    fn add(&mut self, label: &str, pass: bool, detail: String) {
        let detail: String = detail.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
        self.done.push((pass, label.to_string(), if pass { String::new() } else { detail }));
    }
}

/// The checks on the made-up library. Everything happens under `sandbox`.
fn try_on_made_up_library(cfg: &Config, sandbox: &Path, checks: &mut Checks) -> Result<(), String> {
    let trial_cfg = cfg.for_trial(sandbox).map_err(|e| format!("the folder for the trial could not be made: {}", e))?;
    let data = trial_cfg.data_dir.clone().unwrap();
    let (tresorit, mail) = (trial_cfg.tresorit_index.clone(), trial_cfg.mail_index.clone());
    let docs: Vec<(&str, String)> = vec![(SUPPLY, SUPPLY_TEXT.to_string()), (GARDEN, GARDEN_TEXT.to_string()), (GARDEN_COPY, GARDEN_COPY_TEXT.to_string()), (KEPT_OUT, KEPT_OUT_TEXT.to_string()), (LATER, LATER_TEXT.to_string()), (LONG, long_text())];
    write_tresorit(&tresorit, 3, &docs, &["Trial/Kept out"]).map_err(|e| format!("the made-up documents could not be written: {}", e))?;
    let _mail_files = write_mail(&mail, true).map_err(|e| format!("the made-up mail could not be written: {}", e))?;
    let connectors = sandbox.to_path_buf();
    let stand_ins = |c: &Path| (tree(&c.join("TresoritConnector")), tree(&c.join("MailFilesConnector")));
    let before = stand_ins(&connectors);

    let trial = Engine::new(trial_cfg);
    let intake = Intake::new(&data);
    let never = || false;
    intake.look(&trial.cfg, &never);
    let (t, m) = (intake.load(), intake.load_mail());

    // ---- Taking in.
    let held: Vec<&str> = t.docs.keys().map(String::as_str).collect();
    let mut want = vec![SUPPLY, GARDEN, GARDEN_COPY, LATER, LONG];
    want.sort();
    checks.add("made-up documents are taken in from an index as Tresorit Files keeps one", held == want, format!("held: {:?}", held));
    checks.add("a document in a folder on the \"do not index\" list is not taken in, and none of its words is kept", !t.docs.contains_key(KEPT_OUT) && !on_disk(&data, "quillwort9038"), "the made-up word of the listed folder is in the engine's files".to_string());
    checks.add("made-up mail is taken in from an index as Mail Files keeps one, with its hand-over table", m.with_table && m.messages.contains_key(&9001), format!("with the table: {}, messages held: {:?}", m.with_table, m.messages.keys().collect::<Vec<_>>()));
    checks.add("a message in a mailbox that Mail Files marks as kept out is not taken in, and none of its words is kept, though a covered mailbox of another account bears the same names", !m.messages.contains_key(&9002) && !on_disk(&data, PRIVATE_WORD), "the made-up word of that mailbox is in the engine's files".to_string());
    let copies_left: Vec<String> = std::fs::read_dir(&data).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("mail-copy")).collect()).unwrap_or_default();
    checks.add("the engine's copy of the index of Mail Files is removed after it was read", copies_left.is_empty(), format!("left: {:?}", copies_left));

    // ---- Searching by words.
    let tresorit_label = |p: &str| format!("Tresorit: {}", p);
    let (reply, shown) = search(&trial, json!({ "query": "heronsbill4471" }));
    checks.add("a word finds the one document that holds it", shown == [tresorit_label(SUPPLY)], format!("shown: {:?}", shown));
    checks.add("a result names the exact call to read the document through Tresorit Files", reply.contains(&format!("To read it: tresorit_read_file {}", json!({ "path": SUPPLY }))), reply.clone());
    let (_, shown) = search(&trial, json!({ "query": "agreement renew" }));
    checks.add("a word is found by its base form (agreement, renew)", shown.first() == Some(&tresorit_label(SUPPLY)), format!("shown: {:?}", shown));
    let (_, exact) = search(&trial, json!({ "query": "\"renewed in December\"" }));
    let (_, turned) = search(&trial, json!({ "query": "\"December in renewed\"" }));
    checks.add("an exact phrase is found as written, and not in another order", exact == [tresorit_label(SUPPLY)] && turned.is_empty(), format!("as written: {:?}; turned round: {:?}", exact, turned));
    let (reply, shown) = search(&trial, json!({ "query": "tomatoes beans" }));
    checks.add("the same text in two places is one result that names both places", shown.len() == 1 && reply.contains("The same text is in 2 places") && reply.contains(GARDEN) && reply.contains(GARDEN_COPY), reply.clone());
    let (reply, shown) = search(&trial, json!({ "query": "bittern reservoir" }));
    let excerpt = reply.lines().find_map(|l| l.trim_start().strip_prefix("Excerpt: ")).unwrap_or("").to_string();
    checks.add("an excerpt shows the place that answers, is short, and is never the whole text", shown == [tresorit_label(LONG)] && excerpt.contains("bittern") && excerpt.chars().count() <= 310 && !reply.contains(&long_text()), format!("excerpt of {} characters: {}", excerpt.chars().count(), excerpt));
    let (reply, shown) = search(&trial, json!({ "query": MESSAGE_WORD }));
    checks.add("a word finds the message that holds it, with its sender and mailbox, and the call to read it through Mail Files", shown.len() == 1 && shown[0].starts_with("Mail: #9001") && reply.contains("in Trial/Inbox") && reply.contains(&format!("To read it: mail_read_message {}", json!({ "id": 9001 }))), reply.clone());
    let (_, shown) = search(&trial, json!({ "query": "heronsbill4471", "source": "mail" }));
    let (_, in_folder) = search(&trial, json!({ "query": "made-up", "folder": "Trial/Contracts" }));
    checks.add("the filters hold (the source, the folder)", shown.is_empty() && in_folder == [tresorit_label(SUPPLY)], format!("in mail: {:?}; in the folder: {:?}", shown, in_folder));
    let (reply, shown) = search(&trial, json!({ "query": "zzyzxwort0000" }));
    checks.add("a word that stands nowhere finds nothing, and the reply says that this is no proof", shown.is_empty() && reply.contains("Nothing found here is never proof"), reply.clone());

    // ---- The "do not index" list at the moment of a search: the list changes, and the engine has not looked
    // at the sources since.
    let (_, before_listing) = search(&trial, json!({ "query": "marshwren5526" }));
    write_list(&tresorit, &["Trial/Kept out", "Trial/Listed later"]).map_err(|e| e.to_string())?;
    let (_, after_listing) = search(&trial, json!({ "query": "marshwren5526" }));
    checks.add("a folder newly on the list is held back at the very next search, before the engine has taken the list in", before_listing == [tresorit_label(LATER)] && after_listing.is_empty(), format!("before: {:?}; after: {:?}", before_listing, after_listing));
    intake.look(&trial.cfg, &never);
    // (The access log is left out of this look: the word was searched for a moment ago, and the log keeps the
    // questions.)
    let still_held = on_disk(&data.join("index"), "marshwren5526") || on_disk(&data.join("intake"), "marshwren5526");
    checks.add("at the next look everything held of that folder is gone from the engine's index and records", !intake.load().docs.contains_key(LATER) && !still_held, "its made-up word is still in the engine's index or records".to_string());

    // ---- The access log of the trial copy.
    let log = trial.log.tail(None, 500).map(|(_, lines, _)| lines.join("\n")).unwrap_or_default();
    checks.add("every search is in the access log with its question, and no excerpt is", log.contains("\"heronsbill4471\"") && log.contains("SEARCH") && !log.contains("supply agreements with Alder Works") && !log.contains("Tomatoes"), "the log of the trial does not hold what it must, or holds an excerpt".to_string());

    // ---- The connectors' side was only read.
    let after = stand_ins(&connectors);
    let untouched = before.1 == after.1 && {
        // The list was rewritten by this check itself: every other file of the made-up Tresorit index is as it was.
        let rest = |t: &[String]| t.iter().filter(|l| !l.starts_with("not-indexed.confirmed.json") && !l.contains("/not-indexed.confirmed.json")).cloned().collect::<Vec<_>>();
        rest(&before.0) == rest(&after.0)
    };
    checks.add("the engine made, changed and touched no file in the folders of the two connectors", untouched, "a file of the made-up connector folders is not as it was".to_string());

    // ---- A source that can no longer be read. The index of Tresorit Files turns into a layout the engine does
    // not know, as it would after an update of Tresorit Files: nothing of what was taken in before is shown,
    // the reply says so, and the engine keeps it all (since 0.1.16).
    write_tresorit(&tresorit, 4, &docs, &["Trial/Kept out", "Trial/Listed later"]).map_err(|e| e.to_string())?;
    intake.look(&trial.cfg, &never);
    let (reply, shown) = search(&trial, json!({ "query": "heronsbill4471" }));
    let kept = intake.load().docs.len();
    checks.add("when the index of Tresorit Files turns into a layout the engine does not know, a search shows nothing of what was taken in before and says so, and the engine keeps it", shown.is_empty() && reply.contains("Tresorit documents: NOT COVERED.") && reply.contains("shows none of them") && kept > 0, format!("shown: {:?}; still held: {} document(s)", shown, kept));
    drop(trial);

    // ---- Box: the real reader of Box files on made-up files, a made-up scan among them (the Mac only: the reader
    // is a Mac program, as Box Drive is). Its trial has a folder of its own, so that nothing above disturbs it.
    if cfg!(target_os = "macos") {
        try_box(cfg, &sandbox.join("box-trial"), checks)?;
    }

    // ---- Layouts the engine does not know, and mail without the hand-over table: each in a trial of its own.
    let other = sandbox.join("other-layout");
    let cfg2 = cfg.for_trial(&other).map_err(|e| e.to_string())?;
    write_tresorit(&cfg2.tresorit_index, 4, &[(SUPPLY, SUPPLY_TEXT.to_string())], &[]).map_err(|e| e.to_string())?;
    let _mail_files_2 = write_mail(&cfg2.mail_index, false)?;
    let data2 = cfg2.data_dir.clone().unwrap();
    let intake2 = Intake::new(&data2);
    intake2.look(&cfg2, &never);
    let (t2, m2) = (intake2.load(), intake2.load_mail());
    let refused = t2.last.as_ref().map(|l| l.state == "refused").unwrap_or(false);
    checks.add("a catalog of Tresorit Files in a layout the engine does not know is refused, and nothing is taken from it", refused && t2.docs.is_empty() && !on_disk(&data2, "heronsbill4471"), format!("state: {}", t2.last.as_ref().map(|l| l.state.clone()).unwrap_or_default()));
    checks.add("without the hand-over table of Mail Files no mail is taken in", m2.messages.is_empty() && !on_disk(&data2, MESSAGE_WORD), format!("messages held: {}", m2.messages.len()));
    Ok(())
}

/// The made-up scan of the self-check, drawn by the project (black words on white) and built into the engine.
const BOX_SCAN: &[u8] = include_bytes!("self-check-scan.png");
const BOX_NOTE: &str = "Trial Box/Notes/kite.txt";
const BOX_NOTE_TEXT: &str = "A made-up note in the made-up Box of the self-check: the word lapwingrill3307 stands only here.";
const BOX_SCAN_PATH: &str = "Trial Box/Scans/scan.png";
const BOX_SECRET: &str = "Trial Box/Kept out/secret.txt";
const BOX_SECRET_TEXT: &str = "A made-up text in a folder on the Box list: the word teaselmoor6618 stands only here.";
const BOX_OUTSIDE: &str = "Other Box folder/outside.txt";
const BOX_OUTSIDE_TEXT: &str = "A made-up text outside the folders taken: the word burnetvale2754 stands only here.";
const BOX_TOP: &str = "top.txt";
const BOX_TOP_TEXT: &str = "A made-up text at the very top of the made-up Box Drive: the word ptarmiganrise4471 stands only here.";

fn try_box(cfg: &Config, sandbox: &Path, checks: &mut Checks) -> Result<(), String> {
    let trial_cfg = cfg.for_trial(sandbox).map_err(|e| format!("the folder for the trial of Box could not be made: {}", e))?;
    let data = trial_cfg.data_dir.clone().unwrap();
    let root = trial_cfg.box_root.clone();
    let put = |path: &str, bytes: &[u8]| -> std::io::Result<()> {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap())?;
        std::fs::write(file, bytes)
    };
    for (path, bytes) in [(BOX_NOTE, BOX_NOTE_TEXT.as_bytes()), (BOX_SCAN_PATH, BOX_SCAN), (BOX_SECRET, BOX_SECRET_TEXT.as_bytes()), (BOX_OUTSIDE, BOX_OUTSIDE_TEXT.as_bytes()), (BOX_TOP, BOX_TOP_TEXT.as_bytes())] {
        put(path, bytes).map_err(|e| format!("the made-up Box could not be written: {}", e))?;
    }
    let before = tree(&root);
    let reader = trial_cfg.box_reader.clone().filter(|p| p.is_file());
    checks.add("the reader of Box files is in the install, beside the engine", reader.is_some(), format!("not found at {}", trial_cfg.box_reader.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(none set)".to_string())));
    if reader.is_none() {
        return Ok(());
    }
    let never = || false;
    let round = crate::reader::round(&trial_cfg, &data, true, &never);
    checks.add("the reader of Box files reads a round of made-up files to its end", round.as_ref().map(|s| s.state == "done").unwrap_or(false), match &round { Ok(s) => format!("its round ended as \"{}\": {}", s.state, s.line()), Err(why) => why.clone() });
    let mut trial = Engine::new(trial_cfg);
    let intake = Intake::new(&data);
    intake.look(&trial.cfg, &never);
    let b = intake.load_box();
    let held: Vec<&str> = b.docs.keys().map(String::as_str).collect();
    checks.add("what the reader wrote is taken in: a plain text, and a made-up scan read by text recognition", held == [BOX_NOTE, BOX_SCAN_PATH] && b.docs.get(BOX_SCAN_PATH).map(|h| h.recognised).unwrap_or(false), format!("held: {:?}", held));
    checks.add("nothing of a folder on the Box list, nor of a folder not taken, nor at the top of Box Drive, is read or kept", !on_disk(&data, "teaselmoor6618") && !on_disk(&data, "burnetvale2754") && !on_disk(&data, "ptarmiganrise4471"), "a made-up word of a folder not taken, or kept out, is in the engine's files".to_string());
    let (reply, shown) = search(&trial, json!({ "query": "lapwingrill3307" }));
    checks.add("a word finds the Box file that holds it, with the way to open it through Mac Files, and else through the Box connector", shown == [format!("Box: {}", BOX_NOTE)] && reply.contains(&format!("macfiles_read {{\"path\":\"Box Drive/{}\"}}", BOX_NOTE)) && reply.contains("search_files_keyword"), reply.clone());
    let (reply, shown) = search(&trial, json!({ "query": "sandpiper 5172" }));
    checks.add("a word of the made-up scan is found, and the result says its text was read by text recognition", shown == [format!("Box: {}", BOX_SCAN_PATH)] && reply.contains("text recognition"), reply.clone());
    // The setting "Box folders to take" left empty: all of the made-up Box Drive, the files at its top included,
    // and still nothing of the folder on the Box list.
    trial.cfg.box_folders = Vec::new();
    let round = crate::reader::round(&trial.cfg, &data, true, &never);
    checks.add("with the setting empty, the reader reads all of the made-up Box Drive to its end", round.as_ref().map(|s| s.state == "done" && s.files == 4 && s.read == 4).unwrap_or(false), match &round { Ok(s) => format!("its round ended as \"{}\": {}", s.state, s.line()), Err(why) => why.clone() });
    intake.look(&trial.cfg, &never);
    let held: Vec<String> = intake.load_box().docs.keys().cloned().collect();
    checks.add("with the setting empty, all of it is taken in, the files at its top included, and the folder on the Box list still not", held == [BOX_OUTSIDE, BOX_NOTE, BOX_SCAN_PATH, BOX_TOP] && !on_disk(&data, "teaselmoor6618"), format!("held: {:?}", held));
    let (reply, shown) = search(&trial, json!({ "query": "ptarmiganrise4471" }));
    checks.add("with the setting empty, a word of a file at the top of Box Drive is found", shown == [format!("Box: {}", BOX_TOP)] && reply.contains("All of Box Drive is covered"), reply.clone());
    checks.add("the reader and the engine made, changed and touched no file in the made-up Box", tree(&root) == before, "a file of the made-up Box is not as it was".to_string());
    Ok(())
}

/// What the real sources look like, as far as the engine needs to know before its first look. For the report
/// only: a source that is not there, or in a layout the engine does not know, is skipped and said so. It is
/// not a fault of the engine.
fn what_is_here(engine: &Engine) -> Vec<String> {
    let cfg = &engine.cfg;
    let mut out = Vec::new();
    out.push(match crate::tresorit::read_catalog(&cfg.tresorit_index) {
        crate::tresorit::Seen::Absent => format!("Tresorit Files: no index was found at {}. Tresorit documents are not covered until there is one.", cfg.tresorit_index.display()),
        crate::tresorit::Seen::Unreadable(why) => format!("Tresorit Files: its index at {} cannot be read: {}", cfg.tresorit_index.display(), why),
        crate::tresorit::Seen::Refused(found, why) => format!("Tresorit Files: its index is in a layout the engine does not know ({}). {} Tresorit documents are skipped.", found, why),
        crate::tresorit::Seen::Catalog(_) => match crate::tresorit::read_confirmed(&cfg.tresorit_index) {
            crate::tresorit::Confirmed::List { folders, when } => format!("Tresorit Files: its index was found, in the layout the engine knows. Its \"do not index\" list was confirmed on {} and names {} folder(s).", when, folders.len()),
            crate::tresorit::Confirmed::None => "Tresorit Files: its index was found, in the layout the engine knows. No \"do not index\" list has been confirmed there yet: until one is, the engine takes nothing from it.".to_string(),
        },
    });
    out.push(if cfg.mail_index.join("search.sqlite").exists() {
        "Mail Files: its index was found. Whether it provides its hand-over table is seen at the first look, and stands in the status report. Without the table no mail is taken in.".to_string()
    } else {
        format!("Mail Files: no index was found at {}. Mail is not covered until there is one.", cfg.mail_index.display())
    });
    out.push(if !cfg.meaning {
        "Meaning: switched off in the settings. The engine searches by words alone.".to_string()
    } else if cfg.toy_model {
        "Meaning: A STAND-IN FOR THE MODEL THAT ONLY THE TESTS USE.".to_string()
    } else if engine.lock.holding() {
        match engine.model.lock().unwrap_or_else(|e| e.into_inner()).open(cfg) {
            Ok(_) => format!("Meaning: the model {} was opened. Its three files are the expected ones by their fingerprints, and it read a made-up question sensibly.", cfg.model_name),
            Err(Some(why)) => format!("Meaning: NOT IN USE. {} The engine searches by words alone.", why),
            Err(None) => "Meaning: NOT IN USE. The model could not be opened a moment ago. The engine searches by words alone.".to_string(),
        }
    } else {
        "Meaning: the model is held by the copy of the engine that does the background work. Its state stands in the status report.".to_string()
    });
    out
}

/// Runs the self-check, writes its report and the mark, and removes what it made.
pub fn run(engine: &Engine) -> Outcome {
    // One at a time in a copy of the engine: the check that the background work starts by itself and a check
    // asked for through the status tool can fall together, and each must have its trial to itself. (Two copies
    // of the engine can run it at once: each names its trial after its own process.)
    static ONE_AT_A_TIME: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
    let mut run_number = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    *run_number += 1;
    let started = std::time::Instant::now();
    let (host, system, machine) = computer();
    let mut checks = Checks { done: Vec::new() };
    let Some(data) = engine.cfg.data_dir.as_ref() else {
        let report = format!("Rust Data Search {}: self-check\nRESULT: NOT RUN. The engine has no folder of its own to try itself in: {}", VERSION, engine.cfg.refused.clone().unwrap_or_default());
        return Outcome { line: "not run: the engine has no folder of its own".to_string(), report };
    };
    let stamp = crate::log::stamp();
    let name: String = stamp.chars().map(|c| if c.is_ascii_digit() { c } else { '-' }).collect();
    let dir = folder(data);
    let sandbox = dir.join(format!("trial-{}-{}-{}", name, std::process::id(), *run_number));

    // ---- This computer and the engine's own folder.
    let private = |p: &Path| std::fs::metadata(p).map(|m| m.permissions().mode() & 0o077 == 0).unwrap_or(false);
    checks.add("the engine's folder is for this user only", private(data), format!("{} can be read by others", data.display()));
    let made = std::fs::DirBuilder::new().recursive(true).create(&sandbox).and_then(|_| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)));
    checks.add("the engine can write in its own folder", made.is_ok(), made.as_ref().err().map(|e| format!("a folder for the trial could not be made in {}: {}", dir.display(), e)).unwrap_or_default());
    checks.add("the system says which computer and which version of the system this is", !host.is_empty() && !system.is_empty() && !machine.is_empty(), "the mark of a passed check could not be tied to this computer".to_string());

    // ---- The engine on a made-up library.
    if made.is_ok() {
        if let Err(why) = try_on_made_up_library(&engine.cfg, &sandbox, &mut checks) {
            checks.add("the trial on made-up documents and mail came to its end", false, why);
        }
    }
    let _ = std::fs::remove_dir_all(&sandbox);
    // Trials left by a copy that was stopped in the middle of its check are removed as well.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let old = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).map(|d| d.as_secs() > 600).unwrap_or(false);
            if old && e.file_name().to_string_lossy().starts_with("trial-") {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    checks.add("the made-up documents and mail of the trial are removed again", !sandbox.exists(), format!("{} is still there", sandbox.display()));

    // ---- The verdict.
    let failed: Vec<String> = checks.done.iter().filter(|c| !c.0).map(|c| if c.2.is_empty() { c.1.clone() } else { format!("{} ({})", c.1, c.2) }).collect();
    let ok = failed.is_empty();
    let found = what_is_here(engine);
    let mut lines = vec![
        format!("Rust Data Search {}: self-check on this computer ({}, system {}, {})", VERSION, host, system, machine),
        format!("RESULT: {}. {} of {} checks passed{}. Took {:.1} seconds.", if ok { "PASSED" } else { "NOT PASSED" }, checks.done.len() - failed.len(), checks.done.len(), if ok { String::new() } else { format!(", {} failed", failed.len()) }, started.elapsed().as_secs_f64()),
        if ok { "The engine takes in and answers searches on this Mac from now on.".to_string() } else { "Until every check passes, the engine takes nothing in and answers no search on this Mac. Use tresorit_search_contents and mail_search meanwhile.".to_string() },
        String::new(),
    ];
    for (pass, label, detail) in &checks.done {
        lines.push(format!("{}  {}", if *pass { "ok  " } else { "FAIL" }, label));
        if !detail.is_empty() {
            lines.push(format!("        {}", detail));
        }
    }
    lines.push(String::new());
    lines.push("What was found on this Mac:".to_string());
    lines.extend(found.iter().map(|f| format!("  {}", f)));
    lines.push(String::new());
    lines.push("The check used made-up documents and made-up mail only, in a folder of its own inside the engine's folder, and has removed them again. Of the real sources it read no document and no message: it looked only at whether the index of each is there, and at the layout of the catalog of Tresorit Files. It changed nothing outside the engine's folder.".to_string());
    let report = lines.join("\n");

    // ---- What is kept: the outcome for the status report of every copy, the report, and the mark.
    let record = Last { version: VERSION.to_string(), when: stamp.clone(), passed: ok, checks: checks.done.len(), failed: failed.clone() };
    let _ = write_private(&last_file(data), &serde_json::to_string(&record).unwrap_or_default());
    if std::fs::DirBuilder::new().recursive(true).create(&dir).is_ok() {
        // Named like the trial: by the time, the process and the number of the run, so that two checks in the
        // same second each leave their report. (Named by the second alone, one took the place of the other:
        // found on Linux, before 0.1.16.)
        let _ = write_private(&dir.join(format!("report-{}-{}-{:04}.txt", name, std::process::id(), *run_number)), &format!("{}\n", report));
        // The newest five reports are kept.
        let mut reports: Vec<PathBuf> = std::fs::read_dir(&dir).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.file_name().map(|n| n.to_string_lossy().starts_with("report-")).unwrap_or(false)).collect()).unwrap_or_default();
        reports.sort();
        for old in reports.iter().rev().skip(5) {
            let _ = std::fs::remove_file(old);
        }
    }
    let marked = if ok {
        let mark = Mark { version: VERSION.to_string(), computer: this_computer(&host), host, system, machine, when: stamp, checks: checks.done.len() };
        write_private(&mark_file(data), &serde_json::to_string(&mark).unwrap_or_default()).is_ok()
    } else {
        let _ = std::fs::remove_file(mark_file(data));
        false
    };
    let line = if ok && marked {
        format!("passed: {} checks, in {:.1} seconds; the engine takes in and answers searches from now on", checks.done.len(), started.elapsed().as_secs_f64())
    } else if ok {
        "passed, but its mark could not be written in the engine's folder: the engine goes on waiting".to_string()
    } else {
        format!("NOT PASSED: {} of {} checks failed; the first: {}", failed.len(), checks.done.len(), failed.first().cloned().unwrap_or_default())
    };
    Outcome { report, line }
}
