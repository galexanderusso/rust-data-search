// What the suites share: starting the real program on made-up folders and speaking with it as the Claude app
// does. The program tested is the one cargo has just built, or the one named in DATASEARCH_TEST_PROGRAM (the
// program unpacked from an installer). The same files run on the Mac and on Linux.
#![allow(dead_code)]
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

pub fn program() -> PathBuf {
    match std::env::var("DATASEARCH_TEST_PROGRAM") {
        Ok(p) if !p.trim().is_empty() => PathBuf::from(p),
        _ => PathBuf::from(env!("CARGO_BIN_EXE_rust-data-search")),
    }
}

/// The model the engine uses unless told otherwise, and the other one it knows.
pub const MODEL_IN_USE: &str = "multilingual-e5-base";
pub const OTHER_MODEL: &str = "multilingual-e5-small";

/// The folder of a real model, which bears the model's name: in the folder named in DATASEARCH_TEST_MODELS_DIR,
/// or in work/model of the project. None when its files are not on this computer: a test that needs them
/// then says LEFT OUT.
pub fn real_model(name: &str) -> Option<PathBuf> {
    let models = match std::env::var("DATASEARCH_TEST_MODELS_DIR") {
        Ok(p) if !p.trim().is_empty() => PathBuf::from(p),
        _ => project().join("work").join("model"),
    };
    let dir = models.join(name);
    dir.join("model.safetensors").exists().then_some(dir)
}

/// Every copy of the engine the tests start is given a home folder under work/ of the project, and no other.
/// Without one it would find the real engine folder by itself, and where the engine is installed that folder
/// exists and belongs to the installed engine.
pub fn under_work(home: &Path) {
    let work = std::fs::canonicalize(project().join("work")).unwrap_or_else(|_| project().join("work"));
    let real = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    assert!(real.starts_with(&work), "a copy of the engine is started with the home folder {}, which is not under {}: the tests never point the engine at the real home folder", real.display(), work.display());
}

/// The program of the build before this one, for the test of an update over it: in the file named in
/// DATASEARCH_TEST_EARLIER_PROGRAM, or in work/earlier/rust-data-search. None when there is none: the test
/// then says LEFT OUT.
pub fn earlier_program() -> Option<PathBuf> {
    let p = match std::env::var("DATASEARCH_TEST_EARLIER_PROGRAM") {
        Ok(p) if !p.trim().is_empty() => PathBuf::from(p),
        _ => project().join("work").join("earlier").join("rust-data-search"),
    };
    p.exists().then_some(p)
}

pub fn project() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh scratch folder for one test, with a made-up home folder in it.
pub fn scratch(name: &str) -> PathBuf {
    let dir = project().join("work").join("tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("home")).unwrap();
    std::fs::canonicalize(&dir).unwrap()
}

pub struct Copy {
    pub child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    next: u64,
}

impl Copy {
    /// Starts one copy of the engine. It sees the made-up home folder and the settings given, and nothing else.
    pub fn start(home: &Path, settings: &[(&str, &str)]) -> Copy {
        Copy::start_program(&program(), home, settings)
    }

    /// The same with another program than the one under test: the build before, for the test of an update.
    pub fn start_program(program: &Path, home: &Path, settings: &[(&str, &str)]) -> Copy {
        under_work(home);
        let mut cmd = Command::new(program);
        // Whether the computer the tests run on is on its battery must make no difference: every copy is told
        // where to read that from, and the file is not there (which means mains power) unless a test writes it.
        cmd.env_clear().env("HOME", home).env("DATASEARCH_HOME_DIR", home).env("DATASEARCH_POWER_FILE", home.join("power-for-the-tests"));
        // Search by meaning is switched off unless a test switches it on: the suites of the earlier steps
        // test the engine on words alone, which must always work.
        cmd.env("DATASEARCH_MEANING", "off");
        // The reader of Box files lies beside the engine in the install. Beside the program cargo builds there is
        // none: on the Mac the copy is given the one reader/build.sh built (tools/check.sh builds it before the
        // tests). Its self-check tries the reader on made-up files.
        if cfg!(target_os = "macos") && !program.with_file_name("rust-data-search-reader").exists() {
            let reader = project().join("work").join("reader").join("rust-data-search-reader");
            assert!(reader.exists(), "the reader of Box files is not built: run sh reader/build.sh first (tools/check.sh does)");
            cmd.env("DATASEARCH_BOX_READER", reader);
        }
        for (k, v) in settings {
            cmd.env(k, v);
        }
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().expect("the program starts");
        let stdin = child.stdin.take();
        let out = child.stdout.take().unwrap();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Copy { child, stdin, lines: rx, next: 0 }
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn send_line(&mut self, line: &str) {
        let stdin = self.stdin.as_mut().unwrap();
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
    }

    pub fn read_message(&mut self) -> Value {
        let line = self.lines.recv_timeout(Duration::from_secs(60)).expect("a reply within 60 seconds");
        serde_json::from_str(&line).unwrap_or_else(|_| panic!("the standard output carried a line that is not a message: {}", line))
    }

    pub fn request(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.send_line(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string());
        let reply = self.read_message();
        assert_eq!(reply["id"], json!(id), "the reply carries the number of the question");
        assert_eq!(reply["jsonrpc"], json!("2.0"));
        reply
    }

    pub fn hello(&mut self) -> Value {
        let reply = self.request("initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "suite", "version": "0" } }));
        self.send_line(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string());
        reply["result"].clone()
    }

    /// Calls a tool: (the text of the reply, whether it is a refusal or a failure).
    pub fn call(&mut self, tool: &str, args: Value) -> (String, bool) {
        let reply = self.request("tools/call", json!({ "name": tool, "arguments": args }));
        let result = &reply["result"];
        assert!(result.is_object(), "a tool call is answered with a result: {}", reply);
        (result["content"][0]["text"].as_str().unwrap().to_string(), result["isError"].as_bool().unwrap())
    }

    pub fn status(&mut self) -> String {
        let (text, is_error) = self.call("datasearch_status", json!({}));
        assert!(!is_error);
        text
    }

    /// Closes the input, which is how the Claude app tells the engine to stop, and waits for it to end.
    pub fn stop(mut self) -> i32 {
        drop(self.stdin.take());
        let started = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.code().unwrap_or(-1);
            }
            assert!(started.elapsed() < Duration::from_secs(60), "the engine ends within 60 seconds of its input closing");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Stops the copy abruptly, as a crash or a forced quit would.
    pub fn kill(mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Every file and folder below a folder, with its size: what is on disk.
pub fn listing(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            let meta = std::fs::symlink_metadata(&p).unwrap();
            let rel = p.strip_prefix(base).unwrap().display().to_string();
            if meta.is_dir() {
                out.push(format!("{}/", rel));
                walk(&p, base, out);
            } else {
                out.push(format!("{} ({} bytes)", rel, meta.len()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

pub fn mode(p: &Path) -> u32 {
    std::fs::metadata(p).unwrap().permissions().mode() & 0o777
}

pub fn wait_until(what: &str, seconds: u64, mut ready: impl FnMut() -> bool) {
    let started = Instant::now();
    while !ready() {
        assert!(started.elapsed() < Duration::from_secs(seconds), "not within {} seconds: {}", seconds, what);
        std::thread::sleep(Duration::from_millis(50));
    }
}


// ---- A stand-in for the index of Tresorit Files -----------------------------------------------------------------
// Written by this project FROM THE CODE OF TRESORIT FILES AS READ (version 1.5.1, connector/server/lib/textindex.js
// and core/setup.js). The connector's own code is not run. That is the weaker way: a mistake in reading that code
// would be here and in the engine alike. The first proof on an index the connector itself wrote is test 4 of the
// brief.
use sha1::{Digest as _, Sha1};
use sha2::Sha256;

pub struct Standin {
    /// The stand-in for the connector's index folder: <home>/TresoritConnector/index.
    pub index: PathBuf,
    /// Every file the test itself wrote there, with the fingerprint of what it wrote last.
    written: std::cell::RefCell<std::collections::BTreeMap<String, String>>,
}

/// The entry of a readable document as Tresorit Files writes it, for a given text.
pub fn readable(text: &str, more: Value) -> Value {
    let mut e = json!({ "s": 1000 + text.len(), "m": 1795000000000.5f64, "st": "ok", "c": text.encode_utf16().count(), "n": "", "f": text.len(), "fv": 2 });
    for (k, v) in more.as_object().unwrap() {
        e[k] = v.clone();
    }
    e
}

impl Standin {
    pub fn new(home: &Path) -> Standin {
        Standin::at(home.join("TresoritConnector").join("index"))
    }

    /// The same layout at another place: the folder where the reader of Box files writes (in the engine's folder).
    pub fn at(index: PathBuf) -> Standin {
        std::fs::create_dir_all(index.join("text")).unwrap();
        Standin { index, written: Default::default() }
    }

    /// Writes a file of the stand-in, as the connector would, and notes it.
    pub fn put_raw(&self, file: &Path, bytes: &[u8]) {
        std::fs::write(file, bytes).unwrap();
        self.note(file, bytes);
    }

    fn note(&self, file: &Path, bytes: &[u8]) {
        self.written.borrow_mut().insert(file.strip_prefix(&self.index).unwrap().display().to_string(), sha256_hex(bytes));
    }

    /// The guard at the end of every test: the stand-in holds exactly the files the test wrote, each with
    /// exactly the content it wrote last. Anything more, anything less or anything altered is the engine's doing.
    pub fn assert_untouched(&self) {
        fn walk(dir: &Path, base: &Path, out: &mut std::collections::BTreeMap<String, String>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if std::fs::symlink_metadata(&p).unwrap().is_dir() {
                    walk(&p, base, out);
                } else {
                    out.insert(p.strip_prefix(base).unwrap().display().to_string(), sha256_hex(&std::fs::read(&p).unwrap()));
                }
            }
        }
        let mut now = std::collections::BTreeMap::new();
        walk(&self.index, &self.index, &mut now);
        let folders: Vec<String> = std::fs::read_dir(&self.index).unwrap().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(folders, ["text"], "the stand-in for the connector's index holds no folder the test did not make");
        assert_eq!(now, *self.written.borrow(), "the stand-in for the connector's index holds exactly what the test wrote there");
    }

    pub fn text_file(&self, path: &str) -> PathBuf {
        let hex: String = Sha1::digest(path.as_bytes()).iter().map(|b| format!("{:02x}", b)).collect();
        self.index.join("text").join(format!("{}.txt", hex))
    }

    /// Writes the text of a document as the connector does: the text, and beside it the form for its own search.
    pub fn put_text(&self, path: &str, text: &str) {
        self.put_raw(&self.text_file(path), text.as_bytes());
        self.put_raw(&self.text_file(path).with_extension("fold"), text.to_lowercase().as_bytes());
    }

    /// Writes the catalog as the connector does: whole under another name, then put in place.
    pub fn write_catalog_raw(&self, content: &str) {
        let tmp = self.index.join("catalog.json.999.tmp");
        std::fs::write(&tmp, content).unwrap();
        std::fs::rename(&tmp, self.index.join("catalog.json")).unwrap();
        self.note(&self.index.join("catalog.json"), content.as_bytes());
    }

    pub fn write_catalog(&self, version: Value, entries: &[(&str, Value)]) {
        let mut map = serde_json::Map::new();
        for (path, e) in entries {
            map.insert(path.to_string(), e.clone());
        }
        self.write_catalog_raw(&json!({ "v": version, "entries": map }).to_string());
    }

    /// A catalog of readable documents with their texts on disk.
    pub fn documents(&self, docs: &[(&str, &str)]) {
        let entries: Vec<(&str, Value)> = docs.iter().map(|(p, t)| (*p, readable(t, json!({})))).collect();
        for (p, t) in docs {
            self.put_text(p, t);
        }
        self.write_catalog(json!(3), &entries);
    }

    /// Takes a file of the stand-in away, as the connector would.
    pub fn remove(&self, file: &Path) {
        std::fs::remove_file(file).unwrap();
        self.written.borrow_mut().remove(&file.strip_prefix(&self.index).unwrap().display().to_string());
    }

    /// The list the user confirmed in the connector's window.
    pub fn confirm(&self, folders: &[&str]) {
        let tmp = self.index.join("not-indexed.confirmed.json.999.tmp");
        let content = json!({ "folders": folders, "when": "2026-11-24 09:15:00", "version": "1.5.1" }).to_string();
        std::fs::write(&tmp, &content).unwrap();
        std::fs::rename(&tmp, self.index.join("not-indexed.confirmed.json")).unwrap();
        self.note(&self.index.join("not-indexed.confirmed.json"), content.as_bytes());
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{:02x}", b)).collect()
}

/// Everything below a folder with its size, its date of change, its rights and the fingerprint of its content:
/// two of these are equal only when nothing was created, removed or changed in between.
pub fn exact_state(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            let meta = std::fs::symlink_metadata(&p).unwrap();
            let rel = p.strip_prefix(base).unwrap().display().to_string();
            let changed = meta.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            let rights = meta.permissions().mode() & 0o7777;
            if meta.is_dir() {
                out.push(format!("{}/ changed {} rights {:o}", rel, changed, rights));
                walk(&p, base, out);
            } else {
                out.push(format!("{} {} bytes changed {} rights {:o} {}", rel, meta.len(), changed, rights, sha256_hex(&std::fs::read(&p).unwrap())));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

/// Whether a word stands in any file below a folder, as written or in small letters: a look at the bytes on
/// disk, the way someone with the disk in hand would look.
pub fn on_disk(dir: &Path, word: &str) -> bool {
    fn walk(dir: &Path, needles: &[Vec<u8>]) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else { return false };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                if walk(&p, needles) {
                    return true;
                }
            } else if let Ok(bytes) = std::fs::read(&p) {
                if needles.iter().any(|n| bytes.windows(n.len()).any(|w| w == n.as_slice())) {
                    return true;
                }
            }
        }
        false
    }
    walk(dir, &[word.as_bytes().to_vec(), word.to_lowercase().into_bytes()])
}

/// The engine's record of what it took in from Tresorit Files.
pub fn record(data: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(data.join("intake").join("tresorit.json")).unwrap()).unwrap()
}

/// Waits until the access log holds the words, and returns what the tool shows of it. The engine writes the line
/// of a look a moment after it has saved its record, so a test that has just seen the status report change must
/// wait for the line and not expect it at once. (Found on 27 November 2026 by running the suites under load.)
pub fn log_with(copy: &mut Copy, words: &str) -> String {
    let started = Instant::now();
    loop {
        let (log, _) = copy.call("datasearch_access_log", json!({ "lines": 500 }));
        if log.contains(words) {
            return log;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "the access log did not come to hold \"{}\" within 60 seconds:\n{}", words, log);
        std::thread::sleep(Duration::from_millis(60));
    }
}

/// Waits until the status report holds the words, and returns it.
pub fn status_with(copy: &mut Copy, words: &str) -> String {
    let started = Instant::now();
    loop {
        let status = copy.status();
        if status.contains(words) {
            return status;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "the status report did not come to say \"{}\" within 60 seconds:\n{}", words, status);
        std::thread::sleep(Duration::from_millis(60));
    }
}

// ---- A stand-in for the index of Mail Files ---------------------------------------------------------------------
// Written by this project FROM THE CODE OF MAIL FILES AS READ (version 1.0.0-rc.5, connector/server/lib/textindex.js):
// the same tables, made by the same statements, in the same mode (a journal beside the database), with the stand-in
// keeping its own connection open as a running connector does. The connector's own code is not run.
// The hand-over tables are the ones the engine reads (src/mail.rs), written from their description.
pub struct MailStandin {
    /// The stand-in for the connector's index folder: <home>/MailFilesConnector/index.
    pub index: PathBuf,
    db: rusqlite::Connection,
    /// What the folder looked like after the stand-in last wrote to it.
    settled: std::cell::RefCell<Vec<String>>,
}

/// One attachment of a made-up message: (name, state as Mail Files notes it, text when it was read).
pub type Attachment<'a> = (&'a str, &'a str, &'a str);

/// The stamp Mail Files gives a message received at noon of a day in 2026, counted from 2001 as Mail counts today.
pub fn mail_stamp(seconds_since_1970: i64, mailbox_number: i64) -> String {
    format!("{}|{}", seconds_since_1970 - 978_307_200, mailbox_number)
}

impl MailStandin {
    pub fn new(home: &Path) -> MailStandin {
        MailStandin::with_format(home, Some("2"))
    }

    pub fn with_format(home: &Path, format: Option<&str>) -> MailStandin {
        let index = home.join("MailFilesConnector").join("index");
        std::fs::create_dir_all(&index).unwrap();
        let db = rusqlite::Connection::open(index.join("search.sqlite")).unwrap();
        db.execute_batch(
            r#"PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;
            CREATE TABLE IF NOT EXISTS info (key TEXT PRIMARY KEY, value TEXT);
            CREATE TABLE IF NOT EXISTS docs (id INTEGER PRIMARY KEY, stamp TEXT NOT NULL, state TEXT NOT NULL, files TEXT NOT NULL DEFAULT '');
            CREATE VIRTUAL TABLE IF NOT EXISTS texts USING fts5(subject, people, body, files, tokenize = "unicode61 remove_diacritics 2");
            CREATE TABLE IF NOT EXISTS files (id INTEGER PRIMARY KEY, msg INTEGER NOT NULL, part TEXT NOT NULL, name TEXT NOT NULL, state TEXT NOT NULL, why TEXT NOT NULL DEFAULT '', chars INTEGER NOT NULL DEFAULT 0, whole INTEGER NOT NULL DEFAULT 0, tries INTEGER NOT NULL DEFAULT 0);
            CREATE INDEX IF NOT EXISTS files_msg ON files (msg);
            CREATE INDEX IF NOT EXISTS files_state ON files (state);
            CREATE VIRTUAL TABLE IF NOT EXISTS filetexts USING fts5(body, tokenize = "unicode61 remove_diacritics 2");"#,
        )
        .unwrap();
        let s = MailStandin { index, db, settled: Default::default() };
        if let Some(f) = format {
            s.info("format", f);
        }
        s.settle();
        s
    }

    fn settle(&self) {
        // SQLite writes the helper file (-shm) of the stand-in's own open database through a memory map, and the
        // Mac writes such pages to the disk, with a new date, when it likes: seconds later, in the middle of a test.
        // Pushed to the disk here, the date is the one of the stand-in's last write, and a later change of it is
        // somebody else's doing. (Seen as a guard that failed with the same content and a date some seconds on.)
        if let Ok(shm) = std::fs::File::open(self.index.join("search.sqlite-shm")) {
            let _ = shm.sync_all();
        }
        *self.settled.borrow_mut() = exact_state(&self.index);
    }

    /// Runs statements on the stand-in, as the connector would write to its own index.
    pub fn run(&self, sql: &str) {
        self.db.execute_batch(sql).unwrap();
        self.settle();
    }

    pub fn info(&self, key: &str, value: &str) {
        self.db.execute("INSERT INTO info (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", [key, value]).unwrap();
        self.settle();
    }

    /// Writes one message as Mail Files does (put in lib/textindex.js): state 'ok' with its words, or 'absent' /
    /// 'failed' without any.
    pub fn message(&self, id: i64, stamp: &str, state: &str, subject: &str, body: &str, attachments: &[Attachment]) {
        self.forget(id);
        if state == "ok" {
            let names: Vec<&str> = attachments.iter().map(|a| a.0).collect();
            self.db.execute("INSERT INTO texts (rowid, subject, people, body, files) VALUES (?1, ?2, ?3, ?4, ?5)", rusqlite::params![id, subject, "Made Up made.up@example.com", body, names.join(" ")]).unwrap();
        }
        self.db.execute("INSERT INTO docs (id, stamp, state, files) VALUES (?1, ?2, ?3, ?4)", rusqlite::params![id, stamp, state, "1"]).unwrap();
        for (n, (name, astate, text)) in attachments.iter().enumerate() {
            let text = if *astate == "read" { *text } else { "" };
            self.db.execute("INSERT INTO files (msg, part, name, state, chars) VALUES (?1, ?2, ?3, ?4, ?5)", rusqlite::params![id, format!("{}", n + 2), name, astate, text.encode_utf16().count() as i64]).unwrap();
            if !text.is_empty() {
                self.db.execute("INSERT INTO filetexts (rowid, body) VALUES (?1, ?2)", rusqlite::params![self.db.last_insert_rowid(), text]).unwrap();
            }
        }
        self.settle();
    }

    fn forget(&self, id: i64) {
        self.db.execute("DELETE FROM filetexts WHERE rowid IN (SELECT id FROM files WHERE msg = ?1)", [id]).unwrap();
        self.db.execute("DELETE FROM files WHERE msg = ?1", [id]).unwrap();
        self.db.execute("DELETE FROM texts WHERE rowid = ?1", [id]).unwrap();
        self.db.execute("DELETE FROM docs WHERE id = ?1", [id]).unwrap();
    }

    /// Takes a message out, as Mail Files does when it is gone from Mail (or was moved and got a new number).
    pub fn remove(&self, id: i64) {
        self.forget(id);
        if self.has_handover() {
            self.db.execute("DELETE FROM handover_messages WHERE id = ?1", [id]).unwrap();
        }
        self.settle();
    }

    fn has_handover(&self) -> bool {
        self.db.query_row("SELECT 1 FROM sqlite_master WHERE name = 'handover_messages'", [], |_| Ok(())).is_ok()
    }

    /// Adds the hand-over of the proposal, in the version given. (The proposal as changed on 28 November 2026:
    /// a mailbox is known by Mail's own number and an account by its identifier.)
    pub fn handover(&self, version: &str) {
        self.db
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS handover_messages (id INTEGER PRIMARY KEY, received INTEGER NOT NULL, sent INTEGER NOT NULL, sender_name TEXT NOT NULL, sender_address TEXT NOT NULL, recipients TEXT NOT NULL, mailbox INTEGER NOT NULL, message_id TEXT NOT NULL, thread TEXT NOT NULL);
                 CREATE TABLE IF NOT EXISTS handover_mailboxes (number INTEGER PRIMARY KEY, account_id TEXT NOT NULL, account TEXT NOT NULL, mailbox TEXT NOT NULL, kind TEXT NOT NULL, state TEXT NOT NULL);",
            )
            .unwrap();
        self.info("handover-list", "Work/Archive/2019; Old Account");
        self.info("handover-applied", "2026-11-27 09:00:00");
        self.info("handover", version);
    }

    /// The hand-over row of one message: when it was received, who sent it, and Mail's number of its mailbox.
    pub fn details(&self, id: i64, received: i64, sender_name: &str, sender_address: &str, mailbox: i64) {
        self.details_with(id, received, sender_name, sender_address, mailbox, &format!("<{}@example.com>", id));
    }

    /// The same, with the message's own Message-ID, which stays with a message when Mail gives it a new number.
    pub fn details_with(&self, id: i64, received: i64, sender_name: &str, sender_address: &str, mailbox: i64, message_id: &str) {
        self.db
            .execute(
                "INSERT OR REPLACE INTO handover_messages (id, received, sent, sender_name, sender_address, recipients, mailbox, message_id, thread) VALUES (?1, ?2, ?2, ?3, ?4, '[]', ?5, ?6, '')",
                rusqlite::params![id, received, sender_name, sender_address, mailbox, message_id],
            )
            .unwrap();
        self.settle();
    }

    /// What Mail Files says of one mailbox, under Mail's number: the identifier and the name of its account,
    /// its own name, and 'covered', 'not-indexed' or 'off'. Written again under the same number, it is the
    /// same mailbox with another name or another state.
    pub fn mailbox(&self, number: i64, account_id: &str, account: &str, mailbox: &str, state: &str) {
        self.db.execute("INSERT OR REPLACE INTO handover_mailboxes (number, account_id, account, mailbox, kind, state) VALUES (?1, ?2, ?3, ?4, 'other', ?5)", rusqlite::params![number, account_id, account, mailbox, state]).unwrap();
        self.settle();
    }

    /// The guard at the end of every test: since the stand-in last wrote to it, nothing in the folder was
    /// created, removed or changed, down to the dates and the helper file that every reader of a live
    /// database leaves its marks in. The engine works from a copy, so it leaves none.
    pub fn assert_untouched(&self) {
        let now = exact_state(&self.index);
        assert_eq!(now, *self.settled.borrow(), "the stand-in for the index of Mail Files is exactly as the test left it");
        for line in &now {
            let name = line.split(' ').next().unwrap();
            assert!(["search.sqlite", "search.sqlite-wal", "search.sqlite-shm"].contains(&name), "a file the test did not make: {}", name);
        }
    }
}

/// The engine's record of what it took in from Mail Files.
pub fn mail_record(data: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(data.join("intake").join("mail.json")).unwrap()).unwrap()
}

/// The results of a reply, in the order shown: "Tresorit: <path>" or "Mail: #<number> ...".
pub fn results(reply: &str) -> Vec<String> {
    reply.lines().filter(|l| !l.starts_with(' ')).filter_map(|l| l.split_once(". ").filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())).map(|(_, p)| p.to_string())).collect()
}

/// The lines of one result, by the beginning of its first line.
pub fn result_lines<'a>(reply: &'a str, begins: &str) -> Vec<&'a str> {
    let lines: Vec<&str> = reply.lines().collect();
    let at = lines.iter().position(|l| !l.starts_with(' ') && l.split_once(". ").map(|(_, p)| p.starts_with(begins)).unwrap_or(false)).unwrap_or_else(|| panic!("no result that begins \"{}\" in:\n{}", begins, reply));
    lines[at..].iter().take_while(|l| !l.is_empty()).cloned().collect()
}

// ---- The file of the numbers of meaning, read the way the engine writes it (src/vectors.rs) ----------------------
/// What the file of rows holds: for each text, by the number it is known by, how many passages it has rows for
/// and how often it is closed as whole. None when there is no such file.
pub fn rows_in(data: &Path, model: &str) -> Option<std::collections::BTreeMap<u64, (usize, usize)>> {
    let bytes = std::fs::read(data.join("index").join("meaning").join(format!("{}.rows", model))).ok()?;
    // The engine makes the file and writes its head a moment later. A file that has no head yet is "not there
    // yet", to the engine's own reader (src/vectors.rs) and so here: a test never expects at once what the
    // engine writes a moment later.
    if bytes.len() < 16 {
        return None;
    }
    assert!(&bytes[..8] == b"RDSVEC01", "the file of rows begins with its sign");
    let dims = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let record = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    assert_eq!(record, 16 + dims);
    let mut out: std::collections::BTreeMap<u64, (usize, usize)> = Default::default();
    for r in bytes[16..].chunks(record) {
        if r.len() < record {
            break; // a record cut off by a stop
        }
        let number = u64::from_le_bytes(r[0..8].try_into().unwrap());
        let passage = u32::from_le_bytes(r[8..12].try_into().unwrap());
        let e = out.entry(number).or_insert((0, 0));
        if passage == u32::MAX {
            e.1 += 1;
        } else {
            e.0 += 1;
        }
    }
    Some(out)
}

/// The number a text is known by in the engine's files: the first sixteen signs of its fingerprint.
pub fn number_of(text: &str) -> u64 {
    u64::from_str_radix(&sha256_hex(text.as_bytes())[..16], 16).unwrap()
}
