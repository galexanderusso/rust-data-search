// Taking in: the copy of the engine that does the background work looks at each source and keeps a record, in
// the engine's own folder, of what it holds from it. The record knows each text by its fingerprint.
//
// Two sources: the index of Tresorit Files and the index of Mail Files. Each text goes into the one word index
// once, under its fingerprint, and the records say where it lies. The index is written first and the records
// after it, so that a stop in between costs a text being put in a second time and never a text being thought
// to be there when it is not.
//
// The rules applied at every look:
//   - a layout the engine does not know is refused, the source is skipped, and what is held stays as it is;
//   - when a great part of what is held vanishes from a source at once, it is not dropped at once: that is
//     what a connector rebuilding its index looks like. It is held over, stays searchable, and is dropped
//     only when the source has stopped growing again for a good while. What comes back unchanged costs
//     nothing: its text is neither read nor put in again. (A listed folder or a mailbox that is no longer
//     covered is never held over: it is dropped at the same look.)
//   - what is dropped because of a list leaves the files of the index at once (the index is written anew
//     without it); ordinary deletions leave them within a day;
//   - on battery the taking in goes on until the battery is at 15%. Then it stops, also in the middle of a
//     look, until the Mac is plugged in (see power.rs). What is held goes on being searched;
//   - progress is saved as it goes, so that a stop in the middle (the Claude app closed, the Mac switched off)
//     loses nothing: the next start takes in only what is still missing.
//   - Tresorit: without a confirmed "do not index" list nothing new is taken; a document in a folder of that
//     list is not taken, and anything held on it is dropped; a text that does not match the length the catalog
//     records is left for the next look;
//   - Mail: without the hand-over table of Mail Files no mail is taken at all (a switch for the tests apart);
//     with it, a message is taken only when its mailbox is marked as covered there, and anything held on a
//     mailbox that is no longer covered is dropped.
use crate::config::Config;
use crate::mail::{self, Handover, MailIndex};
use crate::tresorit::{self, Confirmed, Seen, Text};
use crate::words::{text_number, Cutting, Words};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use tantivy::IndexWriter;

const RECORD_VERSION: u32 = 6;

/// What the engine holds on one document of Tresorit.
#[derive(Serialize, Deserialize, Clone)]
pub struct Held {
    /// The fingerprint (SHA-256) of its text: the same text is the same thing wherever it lies.
    pub fp: String,
    /// The fingerprint of its words alone, without spacing, punctuation and capitals: two texts that differ
    /// only in those are shown as one result.
    pub loose: String,
    pub size: u64,
    pub modified_ms: f64,
    pub chars: u64,
    pub recognised: bool,
    pub password: bool,
    pub partial: bool,
}

/// What the engine holds on one message of Mail.
#[derive(Serialize, Deserialize, Clone)]
pub struct MailHeld {
    /// The fingerprint of its subject and text. Empty when the message has neither.
    pub fp: String,
    /// The fingerprint of its words alone (see Held).
    pub loose: String,
    /// What the index of Mail Files said of it when it was taken, to notice that it has changed.
    pub stamp: String,
    /// When it was received, in seconds since 1970. 0 when not known.
    pub received: i64,
    pub subject: String,
    /// Its attachments that were read: (name, fingerprint of the text, fingerprint of its words alone).
    pub attachments: Vec<(String, String, String)>,
    /// From the hand-over table of Mail Files. Empty without it.
    pub sender_name: String,
    pub sender_address: String,
    /// Mail's own number of the mailbox it lies in. Its names are not kept with the message: they are read
    /// with the table of the mailboxes, so a rename in Mail costs nothing here.
    pub mailbox: i64,
    /// Its Message-ID from the hand-over table, to tell it from another message that is given its number later
    /// (since 0.1.19). Empty without the table, or when the message has none. Missing in a
    /// record of 0.1.18, which held no real mail.
    #[serde(default)]
    pub message_id: String,
}

/// The outcome of the last look at a source.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Look {
    pub when: String,
    /// The same moment in milliseconds since 1970 (for the file of progress). 0 in a record of 0.1.18.
    #[serde(default)]
    pub when_ms: u64,
    /// "taken", "absent", "unreadable", "refused", "held" (Tresorit: no confirmed list) or "no-table" (Mail).
    /// "postponed" is never a source's state: it is the line for the log when the clean-up of the engine's own
    /// index is left for a later look.
    pub state: String,
    /// The reason, for the user, when the source was not taken in.
    pub why: String,
    /// What was found, in a few words, when a layout was refused.
    pub layout: String,
    pub catalog_changed: String,
    pub readable: usize,
    pub not_readable: usize,
    pub kept_out: usize,
    pub newly_taken: usize,
    /// Of those newly taken in, the texts the engine did not hold yet. A move or a rename adds none.
    pub new_texts: usize,
    pub dropped: usize,
    /// Held although the source no longer lists them, because so many vanished at once (see above).
    pub held_over: usize,
    /// Until when, at the latest, unless the source grows again.
    pub held_until: String,
    pub waiting: usize,
    /// The first few that wait, each with its reason: places and reasons, never text.
    pub waiting_examples: Vec<(String, String)>,
    pub list: Vec<String>,
    pub list_when: String,
    /// What the source looked like, to notice cheaply that nothing has changed.
    pub seen: String,
    /// Not taken in at this look because the Mac is on its battery and the battery is at 15% or below.
    #[serde(default)]
    pub wait_power: usize,
    /// When this look began, in milliseconds since 1970: for the time left of a look under way (progress.rs).
    #[serde(default)]
    pub started_ms: u64,
    /// Dropped at this look because of a "do not index" list (a folder newly on it, a mailbox no longer covered).
    #[serde(default)]
    pub dropped_by_list: usize,
    /// This is the state saved in the middle of a look that has not come to its end.
    #[serde(default)]
    pub under_way: bool,
}

impl Look {
    fn wait(&mut self, place: String, why: String) {
        self.waiting += 1;
        if self.waiting_examples.len() < 5 {
            self.waiting_examples.push((place, why));
        }
    }
    /// The line for the access log.
    pub fn line(&self, source: &str) -> String {
        match self.state.as_str() {
            "taken" => {
                let over = if self.held_over > 0 { format!("; {} held over although {} no longer lists them", self.held_over, source) } else { String::new() };
                let power = if self.wait_power > 0 { format!("; {} wait for mains power", self.wait_power) } else { String::new() };
                format!("{} newly taken in, {} dropped, {} kept out by the \"do not index\" list, {} waiting for the next look; {} readable in {}; {} new text(s){}{}", self.newly_taken, self.dropped, self.kept_out, self.waiting, self.readable, source, self.new_texts, over, power)
            }
            "rebuilt" | "postponed" | "cleared" => self.why.clone(),
            _ => format!("not taken in: {}", self.why),
        }
    }
}

/// The watch kept while a great part of a source has vanished: since when, how much the source listed at
/// the last look, and when it last grew. All in milliseconds since 1970; `since` is 0 when nothing is held over.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Watch {
    pub since: u64,
    pub listed: usize,
    pub grew: u64,
}

#[derive(Serialize, Deserialize)]
pub struct Record {
    pub v: u32,
    pub docs: BTreeMap<String, Held>,
    pub last: Option<Look>,
    #[serde(default)]
    pub watch: Watch,
    /// When the index was last written anew without what had been taken out, in milliseconds since 1970, and
    /// whether anything has been taken out since.
    #[serde(default)]
    pub tidied: u64,
    #[serde(default)]
    pub untidy: bool,
    /// A clean-up failed after something was dropped because of a "do not index" list: it is due at every
    /// look until it is done, whatever the time set. Absent in a record of 0.2.0 and before.
    #[serde(default)]
    pub list_clean_up_owed: bool,
}

#[derive(Serialize, Deserialize)]
pub struct MailRecord {
    pub v: u32,
    pub messages: BTreeMap<i64, MailHeld>,
    pub last: Option<Look>,
    /// Whether the messages were taken with the hand-over table of Mail Files (sender, mailbox, account, list).
    pub with_table: bool,
    /// Every mailbox Mail Files named at the last look, with what it said of it.
    pub mailboxes: Vec<mail::Mailbox>,
    /// The mailboxes it marked as kept out, for the status report.
    pub kept_out: Vec<String>,
    /// The "do not index" list of Mail Files as it stood in its settings, and when it was last applied.
    pub list_shown: String,
    pub list_applied: String,
    #[serde(default)]
    pub watch: Watch,
    /// The messages held over at the last look: Mail Files no longer lists them, and so many vanished at
    /// once that they are kept for a while (see Watch). They are shown to no search ("keep, and do not
    /// show"): Mail's own numbers may have changed under them.
    #[serde(default)]
    pub held_over: BTreeSet<i64>,
    /// What the index of Mail Files looked like when a look last went through it to its end. While the index
    /// still looks like that, a search goes by this record and needs no copy of the index of its own. (Until
    /// 0.1.17 a search went by what the last look had seen, which a look under way, or one that holds mail
    /// over, leaves empty on purpose: every search then took a copy of the whole index.)
    #[serde(default)]
    pub read_stamp: String,
}

impl Record {
    fn empty() -> Record {
        Record { v: RECORD_VERSION, docs: BTreeMap::new(), last: None, watch: Watch::default(), tidied: 0, untidy: false, list_clean_up_owed: false }
    }
}

impl MailRecord {
    fn empty() -> MailRecord {
        MailRecord { v: RECORD_VERSION, messages: BTreeMap::new(), last: None, with_table: false, mailboxes: Vec::new(), kept_out: Vec::new(), list_shown: String::new(), list_applied: String::new(), watch: Watch::default(), held_over: BTreeSet::new(), read_stamp: String::new() }
    }
}

/// A source of documents whose text a reader has written in the layout of Tresorit Files (tresorit.rs).
struct DocSource {
    /// Where the catalog and the texts lie.
    index: PathBuf,
    /// Where the folders not to index come from.
    list: DocList,
    /// What the status says when there is no catalog at that place.
    absent: fn(&Path) -> String,
    /// The folders taken, where the settings name them: a document outside them is kept out, and anything held
    /// on it is dropped at once, as for a folder on the list.
    only: Option<Vec<String>>,
    /// This is Box: what is taken in is kept in the record of Box.
    boxed: bool,
}

enum DocList {
    /// The list the user confirmed in the window of Tresorit Files, beside its index. Without it nothing is taken.
    Confirmed,
    /// A list given in the engine's own settings.
    Given(Vec<String>),
}

impl DocSource {
    fn tresorit(cfg: &Config) -> DocSource {
        DocSource { index: cfg.tresorit_index.clone(), list: DocList::Confirmed, absent: |index| format!("No index of Tresorit Files was found at {}.", index.display()), only: None, boxed: false }
    }

    /// What the reader of Box files wrote into its own folder in the engine's folder (reader.rs).
    fn box_drive(cfg: &Config, data: &Path) -> DocSource {
        DocSource {
            index: crate::reader::folder(data),
            list: DocList::Given(cfg.box_not_indexed.clone()),
            absent: |_| "The reader of Box files has not written its catalog yet: it reads the folders of Box Drive in the background, a round at a time.".to_string(),
            only: if cfg.box_all() { None } else { Some(cfg.box_folders.clone()) },
            boxed: true,
        }
    }
}

pub struct Intake {
    dir: PathBuf,
    words_dir: PathBuf,
}

/// Where the word index lies in the engine's folder.
pub fn words_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("index").join("words")
}

fn stamp_of(file: &Path) -> String {
    match std::fs::metadata(file) {
        Ok(m) => {
            let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
            format!("{}:{}", t, m.len())
        }
        Err(_) => "none".to_string(),
    }
}

fn fingerprint(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{:02x}", b)).collect()
}

/// The fingerprint of the words of a text alone: its letters and digits in small letters, word by word, with
/// everything between two words (spaces, line ends, punctuation) counted as one space.
pub fn loose_fingerprint(text: &str) -> String {
    let mut words = String::new();
    let mut gap = false;
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            if gap && !words.is_empty() {
                words.push(' ');
            }
            gap = false;
            words.extend(ch.to_lowercase());
        } else {
            gap = true;
        }
    }
    fingerprint(&words)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Whether what has vanished from a source is to be held over for now. So many at once (at least twenty, and
/// more than half of what is held) is what a connector rebuilding its index looks like. From then on what is
/// missing is held while the source keeps growing again, and for `grace_ms` after it last grew, until
/// everything is back. Returns until when, or None to drop.
fn hold_over(watch: &mut Watch, held: usize, missing: usize, listed_now: usize, grace_ms: u64) -> Option<u64> {
    let now = now_ms();
    if missing == 0 {
        *watch = Watch::default();
        return None;
    }
    if watch.since == 0 {
        // The watch begins only when a great part vanishes at once. A few documents gone are simply gone.
        if missing < 20 || missing * 2 <= held {
            return None;
        }
        *watch = Watch { since: now, listed: listed_now, grew: now };
    } else if listed_now > watch.listed {
        // Once it has begun it goes on while the source grows again, however few are still missing: a
        // connector that has refilled most of its index has not finished refilling it.
        watch.grew = now;
    }
    watch.listed = listed_now;
    if now.saturating_sub(watch.grew) >= grace_ms {
        *watch = Watch::default();
        return None;
    }
    Some(watch.grew + grace_ms)
}

/// Every text a place still holds, in either source, by the number it is known by in the word index.
fn held_numbers(t: &Record, m: &MailRecord, b: &Record) -> BTreeSet<u64> {
    let mut all: BTreeSet<u64> = t.docs.values().chain(b.docs.values()).map(|h| text_number(&h.fp)).collect();
    for h in m.messages.values() {
        if !h.fp.is_empty() {
            all.insert(text_number(&h.fp));
        }
        all.extend(h.attachments.iter().map(|(_, fp, _)| text_number(fp)));
    }
    all
}

/// The files of Box whose text the reader's repair changed (reader 0.2.1, `repaired.json` in its folder:
/// {"v": 1, "paths": [...]}). None when there is no such file, or it cannot be understood.
fn repaired(index: &Path) -> BTreeSet<String> {
    let Ok(text) = std::fs::read_to_string(index.join("repaired.json")) else { return BTreeSet::new() };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return BTreeSet::new() };
    if v["v"] != 1 {
        return BTreeSet::new();
    }
    v["paths"].as_array().map(|a| a.iter().filter_map(|p| p.as_str()).map(str::to_string).collect()).unwrap_or_default()
}

/// The word index while one look is under way.
struct Session<'a> {
    words: &'a Words,
    writer: Option<IndexWriter>,
    cutting: Cutting,
    in_index: BTreeSet<u64>,
    /// The index and the records disagreed: both start empty and everything is taken in again.
    rebuilt: bool,
    since_commit: usize,
}

impl Session<'_> {
    fn writer(&mut self) -> Result<&IndexWriter, String> {
        if self.writer.is_none() {
            let w = self.words.writer()?;
            if self.rebuilt {
                self.words.clear(&w)?;
            }
            self.writer = Some(w);
        }
        Ok(self.writer.as_ref().unwrap())
    }

    /// Puts a text into the index, unless it is there already (the same text in a second place, or at a new
    /// place after a move or a rename). Says whether the text was new to the engine.
    fn put(&mut self, fp: &str, text: &str) -> Result<bool, String> {
        if self.in_index.contains(&text_number(fp)) {
            return Ok(false);
        }
        self.writer()?;
        self.words.put(self.writer.as_ref().unwrap(), &mut self.cutting, fp, text)?;
        self.in_index.insert(text_number(fp));
        self.since_commit += 1;
        Ok(true)
    }

    /// Progress is kept as it goes: true when the index has just been saved and the record may follow.
    fn checkpoint(&mut self) -> bool {
        if self.since_commit < 500 {
            return false;
        }
        self.since_commit = 0;
        self.writer.as_mut().map(|w| w.commit().is_ok()).unwrap_or(false)
    }
}

/// Whether the index is to be written anew at this look, without what was taken out: at once after anything
/// dropped because of a list (and at every look after that until it is done), and else once the time set has
/// passed since the last time.
fn clean_up_due(t: &Record, by_list: usize, now: u64, tidy_ms: u64) -> bool {
    t.untidy && (by_list > 0 || t.list_clean_up_owed || now.saturating_sub(t.tidied) >= tidy_ms)
}

/// What follows from the clean-up at the end of a look (the index written anew without what was taken out):
/// the record says it is done. When it fails, the look still stands: what was taken in was saved before the
/// clean-up began, so the source stays covered and the records are kept. The clean-up is still owed, is tried
/// again at a later look (the next one, when something was dropped because of a list), and the access log says
/// so in one line. Never a reason for the look to fail.
fn after_tidy(t: &mut Record, result: Result<(), String>, by_list: usize, out: &mut Vec<(&'static str, Look)>) -> Option<String> {
    match result {
        Ok(()) => {
            t.untidy = false;
            t.tidied = now_ms();
            t.list_clean_up_owed = false;
        }
        Err(why) => {
            t.list_clean_up_owed = t.list_clean_up_owed || by_list > 0;
            let why = format!("what was taken in is saved and searchable, but the index could not yet be written anew without what was taken out ({}); this is tried again at a later look", why);
            out.push(("the engine's own index", Look { when: crate::log::stamp(), when_ms: crate::progress::now_ms(), state: "postponed".to_string(), why, ..Default::default() }));
        }
    }
    None
}

impl Intake {
    pub fn new(data_dir: &Path) -> Intake {
        Intake { dir: data_dir.join("intake"), words_dir: words_dir(data_dir) }
    }

    /// The record of Tresorit as it is on disk. A record of another version, or one that cannot be understood,
    /// counts as none: it holds nothing that cannot be taken in again.
    pub fn load(&self) -> Record {
        let Ok(text) = std::fs::read_to_string(self.dir.join("tresorit.json")) else { return Record::empty() };
        match serde_json::from_str::<Record>(&text) {
            Ok(r) if r.v == RECORD_VERSION => r,
            _ => Record::empty(),
        }
    }

    /// The record of Box, in the same form as the record of Tresorit.
    pub fn load_box(&self) -> Record {
        let Ok(text) = std::fs::read_to_string(self.dir.join("box.json")) else { return Record::empty() };
        match serde_json::from_str::<Record>(&text) {
            Ok(r) if r.v == RECORD_VERSION => r,
            _ => Record::empty(),
        }
    }

    pub fn load_mail(&self) -> MailRecord {
        let Ok(text) = std::fs::read_to_string(self.dir.join("mail.json")) else { return MailRecord::empty() };
        match serde_json::from_str::<MailRecord>(&text) {
            Ok(r) if r.v == RECORD_VERSION => r,
            _ => MailRecord::empty(),
        }
    }

    /// Written whole under another name and then put in place, so that a copy reading it never sees half of it.
    fn save_as(&self, name: &str, json: String) -> std::io::Result<()> {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.dir)?;
        let tmp = self.dir.join(format!("{}.{}.tmp", name, std::process::id()));
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(json.as_bytes())?;
        drop(f);
        std::fs::rename(&tmp, self.dir.join(name))
    }
    fn save(&self, record: &Record) {
        if let Ok(json) = serde_json::to_string(record) {
            let _ = self.save_as("tresorit.json", json);
        }
        if let Some(data) = self.dir.parent() {
            crate::progress::note_tresorit(data, record);
        }
    }
    /// Says whether the record was really saved: the reader's copies are removed only then (clear_box_copies).
    fn save_box(&self, record: &Record) -> std::io::Result<()> {
        let saved = serde_json::to_string(record).map_err(std::io::Error::from).and_then(|json| self.save_as("box.json", json));
        if let Some(data) = self.dir.parent() {
            crate::progress::note_box(data, record);
        }
        saved
    }
    fn save_mail(&self, record: &MailRecord) {
        if let Ok(json) = serde_json::to_string(record) {
            let _ = self.save_as("mail.json", json);
        }
        if let Some(data) = self.dir.parent() {
            crate::progress::note_mail(data, record);
        }
    }

    /// Where a copy of the index of Mail Files is put while it is read. `who` keeps two uses apart.
    pub fn mail_copy_dir(&self, who: &str) -> PathBuf {
        self.dir.join(format!("mail-copy-{}", who))
    }

    /// One look at both sources. `stop` ends it early (the engine is closing): what was taken until then is
    /// kept. Returns the outcome for each source that was looked at; a source with nothing changed since the
    /// last look is left out.
    pub fn look(&self, cfg: &Config, stop: &dyn Fn() -> bool) -> Vec<(&'static str, Look)> {
        let mut t = self.load();
        let mut m = self.load_mail();
        let mut b = self.load_box();
        let words = match Words::open_or_make(&self.words_dir) {
            Ok(w) => w,
            Err(why) => {
                let look = Look { when: crate::log::stamp(), when_ms: crate::progress::now_ms(), state: "unreadable".to_string(), why: format!("The engine's own word index cannot be opened: {}", why), ..Default::default() };
                t.last = Some(look.clone());
                self.save(&t);
                return vec![("Tresorit Files", look)];
            }
        };
        // The word index and the records must tell the same story. A text that the index holds and no record
        // names is harmless: that is what a stop between the saving of the index and the saving of the record
        // leaves, and it is either named again by this look or taken out at its end. A text that a record
        // names and the index does not hold cannot be made good: then all start empty and everything is taken
        // in again (a first start with an index of an earlier build, or a folder tampered with).
        let in_index = match words.numbers() {
            Ok(n) => n,
            Err(why) => {
                let look = Look { when: crate::log::stamp(), when_ms: crate::progress::now_ms(), state: "unreadable".to_string(), why: format!("The engine's own word index cannot be read: {}", why), ..Default::default() };
                t.last = Some(look.clone());
                self.save(&t);
                return vec![("Tresorit Files", look)];
            }
        };
        let mut out: Vec<(&'static str, Look)> = Vec::new();
        let rebuilt = held_numbers(&t, &m, &b).iter().any(|n| !in_index.contains(n));
        if rebuilt {
            t = Record::empty();
            m = MailRecord::empty();
            b = Record::empty();
            out.push(("the engine's own index", Look { when: crate::log::stamp(), when_ms: crate::progress::now_ms(), state: "rebuilt".to_string(), why: "the word index and the engine's records did not tell the same story: all start empty and everything is taken in again".to_string(), ..Default::default() }));
        }
        let mut session = Session { words: &words, writer: None, cutting: Cutting::new(), in_index: if rebuilt { BTreeSet::new() } else { in_index }, rebuilt, since_commit: 0 };
        let looked_t = self.doc_pass(&mut t, &DocSource::tresorit(cfg), cfg, &mut session, stop);
        let looked_m = self.mail_pass(&mut m, cfg, &mut session, stop);
        // Box: what the reader wrote. Also with no folder named any more, so that what was held of Box is let go.
        // With "none" and nothing of Box held any more, there is nothing to look at: the reader's folder is removed
        // (clear_box_copies), and a look would only find its catalog missing.
        let box_source = self.dir.parent().map(|data| DocSource::box_drive(cfg, data));
        let looked_b = match &box_source {
            Some(source) if cfg.box_wanted() || !b.docs.is_empty() || (b.last.is_some() && !cfg.box_let_go) => self.doc_pass(&mut b, source, cfg, &mut session, stop),
            _ => None,
        };
        // A text that no place holds any more leaves the index: its words and the text itself.
        let held = held_numbers(&t, &m, &b);
        let orphans: Vec<u64> = session.in_index.iter().filter(|n| !held.contains(*n)).cloned().collect();
        let by_list = [&looked_t, &looked_m, &looked_b].iter().map(|l| l.as_ref().map(|l| l.dropped_by_list).unwrap_or(0)).sum::<usize>();
        let tidy_due = clean_up_due(&t, 0, now_ms(), cfg.tidy_ms);
        if looked_t.is_none() && looked_m.is_none() && looked_b.is_none() && !rebuilt && orphans.is_empty() && !tidy_due {
            // The record is as it was read from the disk: there was nothing to save.
            self.clear_box_copies(cfg, &b, Ok(()), &mut out);
            return out;
        }
        let mut failure: Option<String> = None;
        if !orphans.is_empty() || rebuilt || tidy_due {
            match session.writer() {
                Ok(w) => {
                    for number in &orphans {
                        words.remove(w, *number);
                    }
                }
                Err(why) => failure = Some(why),
            }
        }
        if !orphans.is_empty() {
            t.untidy = true;
        }
        if let Some(mut w) = session.writer.take() {
            if let Err(why) = w.commit() {
                failure = Some(why.to_string());
            }
            // What was taken out is still in the files of the index until the index is written anew. That is
            // done at once after anything dropped because of a list, and else within the time set.
            if failure.is_none() && clean_up_due(&t, by_list, now_ms(), cfg.tidy_ms) {
                failure = after_tidy(&mut t, words.tidy(w), by_list, &mut out);
            } else {
                let _ = w.wait_merging_threads();
            }
        }
        if let Some(why) = failure {
            // The index could not be saved: the records are left as they were, and the next look starts over.
            let look = Look { when: crate::log::stamp(), when_ms: crate::progress::now_ms(), state: "unreadable".to_string(), why: format!("The engine's own word index could not be saved: {}", why), ..Default::default() };
            let mut t = self.load();
            t.last = Some(look.clone());
            self.save(&t);
            return vec![("Tresorit Files", look)];
        }
        if let Some(look) = looked_t {
            t.last = Some(look.clone());
            out.push(("Tresorit Files", look));
        }
        if let Some(look) = looked_m {
            m.last = Some(look.clone());
            out.push(("Mail Files", look));
        }
        if let Some(look) = looked_b {
            b.last = Some(look.clone());
            out.push(("Box", look));
        }
        // The record of mail is saved first. The two cannot be saved in one piece, and a search in the instant
        // between them sees the one as new and the other as it was: that is harmless either way round.
        self.save_mail(&m);
        let saved = self.save_box(&b);
        self.save(&t);
        self.clear_box_copies(cfg, &b, saved, &mut out);
        out
    }

    /// "none" in "Box folders to take" (0.2.4): once nothing of Box is held any more, and the record saying so is
    /// saved, the reader's own folder in the engine's folder (its catalog and its copies of the texts) is removed
    /// as well, so that the engine keeps nothing of Box. Not before: a look that could not save its records leaves
    /// them as they were, and the next one still needs the reader's catalog to let go of what is held. No round
    /// of the reader runs with "none" (tools.rs), so nothing writes there meanwhile. A later setting that names
    /// Box folders again has them read afresh.
    fn clear_box_copies(&self, cfg: &Config, b: &Record, saved: std::io::Result<()>, out: &mut Vec<(&'static str, Look)>) {
        if !cfg.box_let_go || !b.docs.is_empty() {
            return;
        }
        let Some(data) = self.dir.parent() else { return };
        let folder = crate::reader::folder(data);
        if std::fs::symlink_metadata(&folder).is_err() {
            return;
        }
        let why = match saved.map(|_| std::fs::remove_dir_all(&folder)) {
            Err(e) => format!("the reader's copies of the texts are kept for now: the engine's record of Box could not be saved ({}): tried again at the next look", e),
            Ok(Ok(())) => "the reader's copies of the texts were removed from the engine's folder: the setting \"Box folders to take\" says \"none\"".to_string(),
            Ok(Err(e)) => format!("the reader's copies of the texts could not be removed from the engine's folder ({}): tried again at the next look", e),
        };
        out.push(("Box", Look { when: crate::log::stamp(), when_ms: crate::progress::now_ms(), state: "cleared".to_string(), why, ..Default::default() }));
    }

    fn doc_pass(&self, record: &mut Record, source: &DocSource, cfg: &Config, session: &mut Session, stop: &dyn Fn() -> bool) -> Option<Look> {
        let index: &Path = &source.index;
        let seen = match &source.list {
            DocList::Confirmed => format!("{}|{}", stamp_of(&index.join("catalog.json")), stamp_of(&index.join("not-indexed.confirmed.json"))),
            // For Box also the reader's list of the texts its repair changed (repaired.json, reader 0.2.1).
            DocList::Given(folders) => format!("{}|{}|{}{}", stamp_of(&index.join("catalog.json")), folders.join("\u{1f}"), source.only.as_ref().map(|f| f.join("\u{1f}")).unwrap_or_else(|| "\u{1f}\u{1f}all of Box Drive".to_string()), if source.boxed { format!("|{}", stamp_of(&index.join("repaired.json"))) } else { String::new() }),
        };
        let only = source.only.as_ref().map(|f| tresorit::folded(f));
        let outside = |path: &str| only.as_ref().map(|o| !tresorit::kept_out(o, path)).unwrap_or(false);
        if let Some(last) = &record.last {
            if !session.rebuilt && last.seen == seen && last.waiting == 0 {
                return None;
            }
        }
        let mut look = Look { when: crate::log::stamp(), when_ms: crate::progress::now_ms(), started_ms: crate::progress::now_ms(), seen, ..Default::default() };
        let catalog = match tresorit::read_catalog(index) {
            Seen::Absent => {
                look.state = "absent".to_string();
                look.why = (source.absent)(index);
                return Some(look);
            }
            Seen::Unreadable(why) => {
                look.state = "unreadable".to_string();
                look.why = why;
                return Some(look);
            }
            Seen::Refused(found, why) => {
                look.state = "refused".to_string();
                look.layout = found;
                look.why = why;
                return Some(look);
            }
            Seen::Catalog(c) => c,
        };
        look.catalog_changed = catalog.changed.map(crate::log::stamp_of_time).unwrap_or_default();
        look.readable = catalog.readable.len();
        look.not_readable = catalog.not_readable;
        let list = match &source.list {
            DocList::Confirmed => match tresorit::read_confirmed(index) {
                Confirmed::None => {
                    look.state = "held".to_string();
                    look.why = "No \"do not index\" list has been confirmed in Tresorit Files on this Mac yet (its window at the end of the self-check). Until then Tresorit Files reads nothing new into its index, and the engine takes nothing from it.".to_string();
                    return Some(look);
                }
                Confirmed::List { folders, when } => {
                    look.list = folders.clone();
                    look.list_when = when;
                    tresorit::folded(&folders)
                }
            },
            DocList::Given(folders) => {
                look.list = folders.clone();
                tresorit::folded(folders)
            }
        };
        look.state = "taken".to_string();
        let mut still_there: BTreeSet<&str> = BTreeSet::new();
        let mut stopped = false;
        // First what there is to do, then the doing: on battery, a great number at once waits for mains power.
        let mut to_do: Vec<&tresorit::Doc> = Vec::new();
        let repaired = if source.boxed { repaired(index) } else { BTreeSet::new() };
        for doc in &catalog.readable {
            if tresorit::kept_out(&list, &doc.path) || outside(&doc.path) {
                look.kept_out += 1;
                continue; // not marked as still there: anything held on it is dropped below
            }
            still_there.insert(&doc.path);
            if let Some(h) = record.docs.get(&doc.path) {
                if h.size == doc.size && h.modified_ms == doc.modified_ms && h.chars == doc.chars {
                    // The reader's repair (0.2.1) can put a text right at the same length, the entry unchanged: a
                    // file it names is taken in again when its text is not the one held.
                    let changed = repaired.contains(doc.path.as_str()) && matches!(tresorit::read_text(index, doc), Text::Ok(text) if fingerprint(&text) != h.fp);
                    if !changed {
                        continue;
                    }
                }
            }
            to_do.push(doc);
        }
        for (n, doc) in to_do.into_iter().enumerate() {
            // On battery the taking in goes on until the battery is at 15%, and stops there, also in the middle.
            if look.wait_power > 0 || (n % 25 == 0 && cfg.mind_battery && crate::power::state().low()) {
                look.wait_power += 1;
                continue;
            }
            if stopped || stop() {
                stopped = true;
                look.waiting += 1;
                continue;
            }
            let why = match tresorit::read_text(index, doc) {
                Text::Ok(text) => {
                    let fp = fingerprint(&text);
                    match session.put(&fp, &text) {
                        Ok(true) => look.new_texts += 1,
                        Ok(false) => {}
                        Err(why) => {
                            look.wait(doc.path.clone(), format!("it could not be put into the word index: {}", why));
                            continue;
                        }
                    }
                    record.docs.insert(doc.path.clone(), Held { fp, loose: loose_fingerprint(&text), size: doc.size, modified_ms: doc.modified_ms, chars: doc.chars, recognised: doc.recognised, password: doc.password, partial: doc.partial });
                    look.newly_taken += 1;
                    if session.checkpoint() {
                        // Progress is saved as it goes and shown in the status report.
                        record.last = Some(Look { under_way: true, seen: String::new(), ..look.clone() });
                        if source.boxed {
                            let _ = self.save_box(record);
                        } else {
                            self.save(record);
                        }
                    }
                    continue;
                }
                Text::Mismatch(have, want) => format!("the text on disk has {} characters and the catalog says {}", have, want),
                Text::Missing => "its text is not on disk yet".to_string(),
                Text::Unreadable(e) => format!("its text cannot be read: {}", e),
            };
            look.wait(doc.path.clone(), why);
        }
        // What now lies in a folder of the list is dropped, always and at once.
        let listed: Vec<String> = record.docs.keys().filter(|k| tresorit::kept_out(&list, k) || outside(k)).cloned().collect();
        for k in &listed {
            record.docs.remove(k);
        }
        // What is no longer a readable document in Tresorit Files is dropped too, unless so much has vanished at
        // once that Tresorit Files is more likely rebuilding its index: then it is held over.
        let missing: Vec<String> = record.docs.keys().filter(|k| !still_there.contains(k.as_str())).cloned().collect();
        look.dropped = listed.len();
        look.dropped_by_list = listed.len();
        match hold_over(&mut record.watch, record.docs.len(), missing.len(), catalog.readable.len(), cfg.hold_over_ms) {
            Some(until) => {
                look.held_over = missing.len();
                look.held_until = crate::log::stamp_of_time(std::time::UNIX_EPOCH + std::time::Duration::from_millis(until));
                look.seen = String::new(); // looked at again at every look, until they are back or let go
            }
            None => {
                look.dropped += missing.len();
                for k in missing {
                    record.docs.remove(&k);
                }
            }
        }
        if stopped || look.wait_power > 0 {
            look.seen = String::new(); // not complete: the next look goes through everything again
        }
        Some(look)
    }

    fn mail_pass(&self, record: &mut MailRecord, cfg: &Config, session: &mut Session, stop: &dyn Fn() -> bool) -> Option<Look> {
        let index = &cfg.mail_index;
        let seen = mail::source_stamp(index);
        if let Some(last) = &record.last {
            if !session.rebuilt && last.seen == seen && last.waiting == 0 {
                return None;
            }
        }
        let seen_at_start = seen.clone();
        let mut look = Look { when: crate::log::stamp(), when_ms: crate::progress::now_ms(), started_ms: crate::progress::now_ms(), seen, ..Default::default() };
        let opened = match MailIndex::open_copy(index, &self.mail_copy_dir("intake")) {
            mail::Seen::Absent => {
                look.state = "absent".to_string();
                look.why = format!("No index of Mail Files was found at {}.", index.display());
                return Some(look);
            }
            mail::Seen::Unreadable(why) => {
                look.state = "unreadable".to_string();
                look.why = why;
                look.seen = String::new();
                return Some(look);
            }
            mail::Seen::Refused(found, why) => {
                look.state = "refused".to_string();
                look.layout = found;
                look.why = why;
                return Some(look);
            }
            mail::Seen::Open(i) => i,
        };
        let with_table = match &opened.handover {
            Handover::Known => true,
            Handover::Other(v) => {
                look.state = "refused".to_string();
                look.layout = format!("hand-over version '{}'", v);
                look.why = format!("Mail Files provides its hand-over in version '{}'. This engine knows version '{}' only and guesses at nothing.", v, mail::HANDOVER);
                return Some(look);
            }
            Handover::None if !cfg.mail_without_table => {
                look.state = "no-table".to_string();
                look.why = "Mail Files does not provide its hand-over table yet. Without it the engine cannot know the sender, the mailbox or the account of a message, and cannot keep to the mail \"do not index\" list by itself. So it takes in no mail.".to_string();
                // Anything held from a time when the table was there cannot be vouched for any more.
                look.dropped = record.messages.len();
                look.dropped_by_list = record.messages.len();
                record.messages.clear();
                record.mailboxes.clear();
                record.held_over.clear();
                return Some(look);
            }
            Handover::None => false,
        };
        let problem = |look: &mut Look, why: String| {
            look.state = "unreadable".to_string();
            look.why = format!("The copy of the index of Mail Files could not be read: {}", why);
            look.seen = String::new();
        };
        let mailboxes: Vec<mail::Mailbox> = if with_table {
            match opened.mailboxes() {
                Ok(m) => m,
                Err(why) => {
                    problem(&mut look, why);
                    return Some(look);
                }
            }
        } else {
            Vec::new()
        };
        let covered: BTreeSet<i64> = mailboxes.iter().filter(|m| m.covered()).map(|m| m.number).collect();
        let rows = match opened.rows() {
            Ok(r) => r,
            Err(why) => {
                problem(&mut look, why);
                return Some(look);
            }
        };
        record.with_table = with_table;
        record.kept_out = mail::kept_out(&mailboxes);
        record.mailboxes = mailboxes;
        record.list_shown = opened.info("handover-list");
        record.list_applied = opened.info("handover-applied");
        let stamps: Vec<String> = rows.iter().map(|r| r.stamp.clone()).collect();
        let epoch = mail::epoch_of(&stamps);
        look.state = "taken".to_string();
        let mut still_there: BTreeSet<i64> = BTreeSet::new();
        let mut stopped = false;
        // First what there is to do, then the doing: on battery, a great number at once waits for mains power.
        let mut to_do: Vec<(&mail::Row, mail::Details, String)> = Vec::new();
        for row in &rows {
            if !row.readable {
                look.not_readable += 1;
                continue;
            }
            look.readable += 1;
            let place = format!("message #{}", row.id);
            let details = if with_table {
                match opened.details(row.id) {
                    Ok(Some(d)) => Some(d),
                    Ok(None) => {
                        look.wait(place, "Mail Files has not written its hand-over row yet".to_string());
                        continue;
                    }
                    Err(why) => {
                        look.wait(place, format!("its hand-over row cannot be read: {}", why));
                        continue;
                    }
                }
            } else {
                None
            };
            if let Some(d) = &details {
                if !covered.contains(&d.mailbox) {
                    look.kept_out += 1;
                    continue; // anything held on it is dropped below
                }
            }
            still_there.insert(row.id);
            let d = details.clone().unwrap_or_default();
            let stamp = format!("{}|{}|{}|{}|{}|{}|{}", row.stamp, if row.files { "1" } else { "" }, d.mailbox, d.received, d.sender_name, d.sender_address, d.message_id);
            if record.messages.get(&row.id).map(|h| h.stamp == stamp).unwrap_or(false) {
                continue;
            }
            to_do.push((row, d, stamp));
        }
        for (n, (row, d, stamp)) in to_do.into_iter().enumerate() {
            let place = format!("message #{}", row.id);
            if look.wait_power > 0 || (n % 25 == 0 && cfg.mind_battery && crate::power::state().low()) {
                look.wait_power += 1;
                continue;
            }
            if stopped || stop() {
                stopped = true;
                look.waiting += 1;
                continue;
            }
            let message = match opened.message(row.id) {
                Ok(Some(m)) => m,
                Ok(None) => {
                    look.wait(place, "its words are not in the index of Mail Files yet".to_string());
                    continue;
                }
                Err(why) => {
                    look.wait(place, format!("its words cannot be read: {}", why));
                    continue;
                }
            };
            let text = if message.subject.trim().is_empty() { message.body.clone() } else { format!("{}\n\n{}", message.subject.trim(), message.body) };
            let fp = if text.trim().is_empty() { String::new() } else { fingerprint(&text) };
            let loose = if fp.is_empty() { String::new() } else { loose_fingerprint(&text) };
            let mut failed: Option<String> = None;
            let mut new_texts = 0usize;
            if !fp.is_empty() {
                match session.put(&fp, &text) {
                    Ok(new) => new_texts += new as usize,
                    Err(why) => failed = Some(why),
                }
            }
            let mut attachments = Vec::new();
            for (name, body) in &message.attachments {
                if body.trim().is_empty() || failed.is_some() {
                    continue;
                }
                let afp = fingerprint(body);
                match session.put(&afp, body) {
                    Ok(new) => new_texts += new as usize,
                    Err(why) => failed = Some(why),
                }
                attachments.push((name.clone(), afp, loose_fingerprint(body)));
            }
            if let Some(why) = failed {
                look.wait(place, format!("it could not be put into the word index: {}", why));
                continue;
            }
            let received = if with_table { d.received } else { mail::received_of(&row.stamp, epoch) };
            look.new_texts += new_texts;
            record.messages.insert(row.id, MailHeld { fp, loose, stamp, received, subject: message.subject.trim().to_string(), attachments, sender_name: d.sender_name, sender_address: d.sender_address, mailbox: d.mailbox, message_id: d.message_id });
            look.newly_taken += 1;
            if session.checkpoint() {
                record.last = Some(Look { under_way: true, seen: String::new(), ..look.clone() });
                self.save_mail(record);
            }
        }
        // What lies in a mailbox that is no longer covered is dropped, always and at once.
        let listed: Vec<i64> = if with_table { record.messages.iter().filter(|(_, h)| !covered.contains(&h.mailbox)).map(|(k, _)| *k).collect() } else { Vec::new() };
        for k in &listed {
            record.messages.remove(k);
        }
        // What is no longer a readable message in Mail Files is dropped too, unless so much has vanished at once
        // that Mail Files is more likely rebuilding its index: then it is held over.
        let missing: Vec<i64> = record.messages.keys().filter(|k| !still_there.contains(k)).cloned().collect();
        look.dropped = listed.len();
        look.dropped_by_list = listed.len();
        match hold_over(&mut record.watch, record.messages.len(), missing.len(), look.readable, cfg.hold_over_ms) {
            Some(until) => {
                look.held_over = missing.len();
                look.held_until = crate::log::stamp_of_time(std::time::UNIX_EPOCH + std::time::Duration::from_millis(until));
                look.seen = String::new();
                record.held_over = missing.into_iter().collect();
            }
            None => {
                look.dropped += missing.len();
                for k in missing {
                    record.messages.remove(&k);
                }
                record.held_over.clear();
            }
        }
        if stopped || look.wait_power > 0 {
            look.seen = String::new();
            record.read_stamp = String::new();
        } else {
            // The record now says all the index said when this look began.
            record.read_stamp = mail::source_stamp(index).eq(&seen_at_start).then(|| seen_at_start.clone()).unwrap_or_default();
        }
        Some(look)
    }
}

pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// The lines of the status report about Box: what the reader of Box files has read, and what is taken in of it.
/// `owed`: a clean-up after a drop by a "do not index" list is still to come (kept in the record of Tresorit,
/// which keeps the state of the word index).
pub fn describe_box(record: &Record, owed: bool, cfg: &Config, read: Option<&crate::reader::State>) -> Vec<String> {
    let mut out = Vec::new();
    let missing = !cfg.box_let_go && !cfg.box_root.is_dir();
    if !cfg.box_wanted() && record.docs.is_empty() {
        if cfg.box_let_go {
            out.push("  Box files: not taken in. The setting \"Box folders to take\" says \"none\".".to_string());
        } else {
            out.push(format!("  Box files: not taken in. Box Drive was not found on this Mac ({}): nothing is read from Box until it is there.", cfg.box_root.display()));
        }
        return out;
    }
    if missing {
        out.push(format!("  Box files: BOX DRIVE NOT FOUND. Box Drive was not found on this Mac ({}): nothing new is read from Box until it is there again. What was taken in before is kept and still searched.", cfg.box_root.display()));
    }
    if let Some(until) = read.filter(|_| !missing).and_then(|r| r.held_while_empty()) {
        out.push(format!("  Box files: BOX DRIVE SHOWS NO FILE. Its folder is there ({}) but shows no file in the folders taken: Box Drive may be signed out. Nothing new is read from Box meanwhile. What was taken in before is kept and still searched, until {} if no file shows by then.", cfg.box_root.display(), until));
    }
    let reader_line = match (&cfg.box_reader, read) {
        (None, _) => "    The reader of Box files: none is set, so Box Drive is not read.".to_string(),
        (Some(p), _) if !p.is_file() => format!("    The reader of Box files: NOT FOUND at {}. Box Drive is not read.", p.display()),
        (Some(_), None) => "    The reader of Box files: no round has ended yet.".to_string(),
        (Some(_), Some(r)) => format!("    The reader of Box files {}, last round {}: {}.", r.reader, crate::log::stamp_of_time(std::time::UNIX_EPOCH + std::time::Duration::from_millis(r.when_ms as u64)), r.line()),
    };
    match &record.last {
        None => {
            out.push("  Box files: not looked at yet. The copy of the engine that does the background work takes in what the reader of Box files has written within a minute of its writing it.".to_string());
        }
        Some(last) if last.state != "taken" => {
            out.push(format!("  Box files: NOT COVERED. {}", last.why));
            out.push(format!("    Looked on {}.", last.when));
            if !record.docs.is_empty() {
                out.push(format!("    Held from earlier looks and left as it is: {} file(s).", thousands(record.docs.len() as u64)));
            }
        }
        Some(last) => {
            let chars: u64 = record.docs.values().map(|h| h.chars).sum();
            let recognised = record.docs.values().filter(|h| h.recognised).count();
            out.push(format!("  Box files: taken in as of {} (the reader of Box files last wrote its catalog on {}).", last.when, last.catalog_changed));
            if last.under_way {
                out.push("    A look is under way: more is being taken in. What is taken in so far can already be searched.".to_string());
            }
            out.push("    They can be searched by words.".to_string());
            out.push(format!("    Files read by the reader: {}. Taken in: {} ({} characters), of them {} read by text recognition.", thousands(last.readable.saturating_sub(last.kept_out) as u64), thousands(record.docs.len() as u64), thousands(chars), thousands(recognised as u64)));
            out.push(format!("    Waiting for the next look: {}.", thousands(last.waiting as u64)));
            // The first few, each with its reason, as for Tresorit and mail (0.2.6): places and reasons, never text.
            for (path, why) in &last.waiting_examples {
                out.push(format!("      {}: {}", path, why));
            }
            if last.wait_power > 0 {
                out.push(format!("    Waiting for mains power: {}.", thousands(last.wait_power as u64)));
            }
            if last.held_over > 0 {
                out.push(format!("    Held over although the reader no longer lists them: {}, until {} at the latest.", thousands(last.held_over as u64), last.held_until));
            }
        }
    }
    let taken = if cfg.box_all() { "all of Box Drive".to_string() } else if cfg.box_folders.is_empty() { "none".to_string() } else { cfg.box_folders.join("; ") };
    let beyond = if cfg.box_all() { "on that list" } else { "outside the folders taken or on that list" };
    out.push(format!("    Folders taken, inside Box Drive ({}): {}. Not to index: {}. {}", cfg.box_root.display(), taken, if cfg.box_not_indexed.is_empty() { "none".to_string() } else { cfg.box_not_indexed.join("; ") }, if owed { format!("Nothing is read of what lies {}. {}", beyond, LIST_CLEAN_UP_OWED) } else { format!("Nothing is held of what lies {}.", beyond) }));
    out.push(reader_line);
    if let Some(r) = read {
        // Places and reasons, never text, as for the files that wait (0.2.8).
        if r.stuck > 0 {
            let first = if r.stuck > r.stuck_examples.len() as u64 { format!(", the first {}", r.stuck_examples.len()) } else { String::new() };
            out.push(format!("    The Mac's text recognition did not answer for {} file(s){}:", thousands(r.stuck), first));
            for e in &r.stuck_examples {
                out.push(format!("      {}: {}", e.path, e.why));
            }
        }
        if r.online_only > 0 {
            out.push(format!("    {} file(s) in the folders taken are kept only online by Box Drive and were not read: the reader never makes Box Drive download a file. Marking the folders \"Make Available Offline\" in Finder brings them onto the disk.", thousands(r.online_only)));
        }
        if !r.left_out.is_empty() {
            let kinds: Vec<String> = r.left_out.iter().map(|(k, n)| format!("{} {}", thousands(*n), k)).collect();
            out.push(format!("    Left out as kinds that are not read: {}.", kinds.join(", ")));
        }
    }
    out
}

/// The lines of the status report about Tresorit, from the record.
pub fn describe_tresorit(record: &Record, index: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Some(last) = &record.last else {
        out.push("  Tresorit documents: not looked at yet. The copy of the engine that does the background work looks at the index of Tresorit Files within a minute of starting.".to_string());
        return out;
    };
    if last.state != "taken" {
        out.push(format!("  Tresorit documents: NOT COVERED. {}", last.why));
        out.push(format!("    Looked on {}, at {}.", last.when, index.display()));
        if !record.docs.is_empty() {
            out.push(format!("    Held from earlier looks and left as it is: {} document(s).", thousands(record.docs.len() as u64)));
        }
        return out;
    }
    let chars: u64 = record.docs.values().map(|h| h.chars).sum();
    let recognised = record.docs.values().filter(|h| h.recognised).count();
    let password = record.docs.values().filter(|h| h.password).count();
    out.push(format!("  Tresorit documents: taken in as of {} (Tresorit Files last changed its index on {}).", last.when, last.catalog_changed));
    if last.under_way {
        out.push("    A look is under way: more is being taken in. What is taken in so far can already be searched.".to_string());
    }
    out.push("    They can be searched by words.".to_string());
    out.push(format!("    Readable documents in Tresorit Files: {}. Taken in: {} ({} characters).", thousands(last.readable as u64), thousands(record.docs.len() as u64), thousands(chars)));
    out.push(format!("    Of those taken in: {} read by text recognition, {} opened with a password.", thousands(recognised as u64), thousands(password as u64)));
    out.push(format!("    Kept out by the \"do not index\" list: {}.", thousands(last.kept_out as u64)));
    out.push(format!("    Waiting for the next look: {}.", thousands(last.waiting as u64)));
    for (path, why) in &last.waiting_examples {
        out.push(format!("      {}: {}", path, why));
    }
    if last.wait_power > 0 {
        out.push(format!("    Waiting for mains power: {} document(s). The Mac is on its battery and the battery is at {}% or below: taking in has stopped until the Mac is plugged in. What is held goes on being searched.", thousands(last.wait_power as u64), crate::power::STOP_AT_PERCENT));
    }
    if last.held_over > 0 {
        out.push(format!("    Held over: {} document(s) that Tresorit Files no longer lists. So many at once looks like Tresorit Files rebuilding its index, so they stay searchable until {} at the latest, or longer while its index keeps growing again. What comes back unchanged is not read a second time.", thousands(last.held_over as u64), last.held_until));
    }
    out.push(format!("    Not readable in Tresorit Files, so not here either: {}.", thousands(last.not_readable as u64)));
    out
}

/// The lines of the status report about Mail, from the record.
pub fn describe_mail(record: &MailRecord, index: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Some(last) = &record.last else {
        out.push("  Mail: not looked at yet.".to_string());
        return out;
    };
    if last.state != "taken" {
        out.push(format!("  Mail: NOT COVERED. {}", last.why));
        out.push(format!("    Looked on {}, at {}.", last.when, index.display()));
        if last.state == "no-table" {
            out.push("    The hand-over table of Mail Files: NOT PRESENT.".to_string());
        }
        if !record.messages.is_empty() {
            out.push(format!("    Held from earlier looks and left as it is: {} message(s).", thousands(record.messages.len() as u64)));
        }
        return out;
    }
    let attachments: usize = record.messages.values().map(|h| h.attachments.len()).sum();
    out.push(format!("  Mail: taken in as of {}.", last.when));
    if last.under_way {
        out.push("    A look is under way: more is being taken in. What is taken in so far can already be searched.".to_string());
    }
    out.push("    It can be searched by words.".to_string());
    out.push(format!("    Readable messages in Mail Files: {}. Taken in: {}, with {} attachment(s) that Mail Files had read.", thousands(last.readable as u64), thousands(record.messages.len() as u64), thousands(attachments as u64)));
    if record.with_table {
        out.push("    The hand-over table of Mail Files: present. Sender, mailbox and account are known, and only mailboxes that Mail Files marks as covered are taken.".to_string());
        out.push(format!("    Kept out because their mailbox is not covered: {}.", thousands(last.kept_out as u64)));
    } else {
        out.push("    The hand-over table of Mail Files: NOT PRESENT. This mail was taken in under the switch that only the tests use. Sender, mailbox and account are not known, mail cannot be filtered by them, and NOTHING is kept out of it: the engine cannot keep to the mail \"do not index\" list by itself.".to_string());
    }
    out.push(format!("    Waiting for the next look: {}.", thousands(last.waiting as u64)));
    for (place, why) in &last.waiting_examples {
        out.push(format!("      {}: {}", place, why));
    }
    if last.wait_power > 0 {
        out.push(format!("    Waiting for mains power: {} message(s). The Mac is on its battery and the battery is at {}% or below: taking in has stopped until the Mac is plugged in. What is held goes on being searched.", thousands(last.wait_power as u64), crate::power::STOP_AT_PERCENT));
    }
    if last.held_over > 0 {
        out.push(format!("    Held over: {} message(s) that Mail Files no longer lists. So many at once looks like Mail Files rebuilding its index, so they are kept, and shown to no search, until {} at the latest, or longer while its index keeps growing again. One that Mail Files lists again is shown again; Mail may have given it a new number.", thousands(last.held_over as u64), last.held_until));
    }
    out.push(format!("    Not readable in Mail Files, so not here either: {}.", thousands(last.not_readable as u64)));
    out
}

/// Said in the status in place of "nothing is held" while a clean-up after a drop by a list is owed.
const LIST_CLEAN_UP_OWED: &str = "What was dropped because of a \"do not index\" list is shown by no search, but it is still in the files of the word index on this Mac: their clean-up failed and is to come at the next look.";

/// The lines of the status report on the "do not index" lists as the engine enforces them.
pub fn describe_lists(t: &Record, m: &MailRecord) -> Vec<String> {
    let mut out = Vec::new();
    let held = if t.list_clean_up_owed { LIST_CLEAN_UP_OWED } else { "Nothing is held on them." };
    out.push(match &t.last {
        Some(last) if last.state == "taken" => {
            let when = if last.list_when.is_empty() { String::new() } else { format!(" (confirmed in Tresorit Files on {})", last.list_when) };
            if last.list.is_empty() {
                format!("\"Do not index\" list as enforced, Tresorit: no Tresorit folder is on the list{}.", when)
            } else {
                format!("\"Do not index\" list as enforced, Tresorit folders{}: {}. {}", when, last.list.join("; "), held)
            }
        }
        // The index of Tresorit Files was not read at the last look, and documents are held from before: the
        // list cannot be followed for them, and no search shows them (explore.rs).
        Some(last) if !t.docs.is_empty() && last.state != "held" => format!("\"Do not index\" list as enforced, Tresorit: the index of Tresorit Files is not read at present. The {} document(s) held from before are shown by no search until it is read again.", t.docs.len()),
        Some(_) if !t.docs.is_empty() => format!("\"Do not index\" list as enforced, Tresorit: no confirmed list is found in Tresorit Files at present. The {} document(s) held from before are shown by no search until one is.", t.docs.len()),
        _ => "\"Do not index\" list as enforced, Tresorit: nothing is taken in, so nothing is held on any folder.".to_string(),
    });
    out.push(match &m.last {
        Some(last) if last.state == "taken" && m.with_table => {
            let applied = if m.list_applied.is_empty() { String::new() } else { format!(", as applied by Mail Files on {}", m.list_applied) };
            let shown = if m.list_shown.is_empty() { "no entry".to_string() } else { m.list_shown.clone() };
            let kept = if m.kept_out.is_empty() { "No mailbox is kept out.".to_string() } else { format!("Mailboxes kept out: {}. {}", m.kept_out.join("; "), held) };
            format!("\"Do not index\" list as enforced, Mail{}: {}. {}", applied, shown, kept)
        }
        Some(last) if last.state == "taken" => "\"Do not index\" list as enforced, Mail: NOT ENFORCED. Mail Files does not provide its hand-over table, and this mail was taken in under the switch that only the tests use.".to_string(),
        Some(_) if !m.messages.is_empty() => format!("\"Do not index\" list as enforced, Mail: the index of Mail Files is not read at present. The {} message(s) held from before are shown by no search until it is read again.", m.messages.len()),
        _ => "\"Do not index\" list as enforced, Mail: no mail is taken in, so nothing is held on any account or mailbox.".to_string(),
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn while_a_clean_up_after_a_drop_by_a_list_is_owed_the_status_does_not_say_nothing_is_held() {
        let taken = Look { state: "taken".to_string(), list: vec!["Made-up tresor/Old".to_string()], ..Default::default() };
        let mut t = Record::empty();
        t.last = Some(taken);
        t.untidy = true;
        let mut m = MailRecord::empty();
        m.last = Some(Look { state: "taken".to_string(), ..Default::default() });
        m.with_table = true;
        m.kept_out = vec!["Made-up account/Archive (on the list)".to_string()];
        let lines = describe_lists(&t, &m).join("\n");
        assert_eq!(lines.matches("Nothing is held on them.").count(), 2, "{}", lines);
        // The clean-up fails right after a drop by a list.
        after_tidy(&mut t, Err("made-up fault".into()), 2, &mut Vec::new());
        let lines = describe_lists(&t, &m).join("\n");
        assert!(!lines.contains("Nothing is held"), "{}", lines);
        assert_eq!(lines.matches("still in the files of the word index on this Mac").count(), 2, "{}", lines);
        assert!(lines.contains("next look"), "{}", lines);
        // Done: the status says again that nothing is held.
        after_tidy(&mut t, Ok(()), 0, &mut Vec::new());
        assert_eq!(describe_lists(&t, &m).join("\n").matches("Nothing is held on them.").count(), 2);
    }

    #[test]
    fn a_clean_up_that_fails_after_a_drop_by_a_list_stays_due_at_the_next_look() {
        let day = 86_400_000;
        let mut out = Vec::new();
        let mut t = Record::empty();
        t.untidy = true;
        t.tidied = now_ms();
        // A clean-up that fails with nothing dropped by a list waits for the time set, as before.
        after_tidy(&mut t, Err("made-up fault".into()), 0, &mut out);
        assert!(!clean_up_due(&t, 0, now_ms(), day), "without a drop by a list, the time set holds");
        // One that fails right after a drop by a list is due again at the next look, where no list drops anything
        // any more; and the record, saved and read again, still says so.
        after_tidy(&mut t, Err("made-up fault".into()), 3, &mut out);
        let mut t: Record = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert!(clean_up_due(&t, 0, now_ms(), day), "after a drop by a list, the clean-up stays due at the next look");
        // A failure at that next look, where no list dropped anything, leaves it due.
        after_tidy(&mut t, Err("made-up fault".into()), 0, &mut out);
        assert!(clean_up_due(&t, 0, now_ms(), day), "still due after a second failure");
        // Once it is done, the time set holds again for what is taken out later.
        after_tidy(&mut t, Ok(()), 0, &mut out);
        t.untidy = true;
        assert!(!clean_up_due(&t, 0, now_ms(), day), "done: the time set holds again");
    }

    #[test]
    fn a_clean_up_that_fails_leaves_the_look_standing_and_is_tried_again_at_a_later_look() {
        // Done: the record says so, and the look stands.
        let mut t = Record::empty();
        t.untidy = true;
        let mut out = Vec::new();
        assert!(after_tidy(&mut t, Ok(()), 0, &mut out).is_none());
        assert!(!t.untidy && t.tidied > 0 && out.is_empty());
        // Failed: what was taken in and saved stays, Tresorit stays covered, and the clean-up waits for a later look.
        let mut t = Record::empty();
        t.untidy = true;
        t.tidied = 1234;
        let mut out = Vec::new();
        assert!(after_tidy(&mut t, Err("made-up fault".into()), 0, &mut out).is_none(), "a failed clean-up must not fail the look");
        assert!(t.untidy && t.tidied == 1234, "the clean-up is still owed");
        assert_eq!(out.len(), 1, "one line for the access log");
        let (source, look) = &out[0];
        let line = look.line(source);
        assert!(look.state != "unreadable" && line.contains("made-up fault") && line.contains("saved") && line.contains("later look"), "{}", line);
    }

    #[test]
    fn the_fingerprint_of_the_words_alone_ignores_spacing_punctuation_and_capitals_and_nothing_else() {
        let a = loose_fingerprint("Laboratory report for batch 4711: moisture stayed within the limits.");
        assert_eq!(a, loose_fingerprint("LABORATORY REPORT\n\nfor batch 4711 -- moisture   stayed, within the limits"));
        assert_eq!(a, loose_fingerprint("  laboratory report for batch 4711 moisture stayed within the limits  "));
        assert_ne!(a, loose_fingerprint("Laboratory report for batch 4712: moisture stayed within the limits."), "another number is another text");
        assert_ne!(a, loose_fingerprint("Laboratory report for batch 4711: moisture stayed within limits."), "a word less is another text");
        assert_ne!(a, loose_fingerprint("Laboratoryreport for batch 4711: moisture stayed within the limits."), "two words run together are another text");
        assert_ne!(loose_fingerprint("Or\u{e7}amento"), loose_fingerprint("Orcamento"), "an accent is part of a word");
        assert_eq!(loose_fingerprint("OR\u{c7}AMENTO."), loose_fingerprint("or\u{e7}amento"));
    }

    #[test]
    fn what_vanishes_in_great_number_is_held_over_and_what_vanishes_in_small_number_is_not() {
        let hour = 3_600_000;
        // A few gone, or less than half: dropped at once.
        for (held, missing) in [(100, 0), (100, 19), (100, 50), (25, 12), (19, 19)] {
            assert!(hold_over(&mut Watch::default(), held, missing, 0, hour).is_none(), "{} of {}", missing, held);
        }
        // At least twenty and more than half: held over, and the watch begins.
        let mut watch = Watch::default();
        let until = hold_over(&mut watch, 100, 60, 40, hour).expect("held over");
        assert!(watch.since > 0 && watch.listed == 40 && until == watch.grew + hour);
        // The source grows again: the watch goes on from that moment.
        watch.grew -= 59 * 60_000;
        let before = watch.grew;
        assert!(hold_over(&mut watch, 100, 30, 70, hour).is_some());
        assert!(watch.grew > before && watch.listed == 70);
        // It stops growing, and the time is over: let go, and the watch ends.
        watch.grew -= hour + 1;
        assert!(hold_over(&mut watch, 100, 30, 70, hour).is_none());
        assert_eq!(watch.since, 0);
        // While the watch runs, a few still missing are held like many: the refilling is not over.
        let mut watch = Watch { since: now_ms(), listed: 90, grew: now_ms() };
        assert!(hold_over(&mut watch, 100, 3, 97, hour).is_some());
        // Everything is back: nothing is missing, and the watch ends.
        let mut watch = Watch { since: 5, listed: 10, grew: 5 };
        assert!(hold_over(&mut watch, 100, 0, 100, hour).is_none());
        assert_eq!(watch.since, 0);
    }
}
