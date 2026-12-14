// The Mail bridge: reads the index that Mail Files keeps of the text of each message and of its attachments.
//
// The live index is never opened. An instant copy is taken into the engine's own folder, as Mail Files itself
// does with Mail's index (takeCopy in its lib/store.js), and the copy is read. In the connector's folder the
// engine only reads two files, and creates nothing.
//
// What is read (from the code of Mail Files 1.0.0-rc.5, connector/server/lib/textindex.js):
//   index/search.sqlite, format '2':
//     info(key, value)                       the format of the index
//     docs(id, stamp, state, files)          one row per message; stamp is "date received|mailbox number"
//     texts(subject, people, body, files)    the words of each message, under the same number
//     files(id, msg, part, name, state, ...) one row per attachment of a kind that is read
//     filetexts(body)                        the words of each attachment that was read
// And, when Mail Files provides it, its hand-over table (a mailbox by Mail's number, an account by its
// identifier):
//     handover_messages, handover_mailboxes, and info 'handover' = '1'.
//
// Any format but '2' is refused, and so is a hand-over of a version the engine does not know.
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

pub const FORMAT: &str = "2";
pub const HANDOVER: &str = "1";

/// What the index and its journal look like right now: to notice cheaply that Mail Files has written to them.
pub fn source_stamp(index: &Path) -> String {
    let one = |p: PathBuf| match std::fs::metadata(&p) {
        Ok(m) => format!("{}:{}:{}:{}", m.len(), m.mtime(), m.mtime_nsec(), m.ino()),
        Err(_) => "none".to_string(),
    };
    format!("{}|{}", one(index.join("search.sqlite")), one(index.join("search.sqlite-wal")))
}

fn wal_head(file: &Path) -> String {
    use std::io::Read;
    let mut buf = [0u8; 32];
    match std::fs::File::open(file).and_then(|mut f| f.read(&mut buf)) {
        Ok(n) => buf[..n].iter().map(|b| format!("{:02x}", b)).collect(),
        Err(_) => "none".to_string(),
    }
}

fn copy_private(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::copy(from, to)?; // on a Mac's own disk this is an instant copy that shares the space
    std::fs::set_permissions(to, std::fs::Permissions::from_mode(0o600))
}

/// A private copy of a database that another program is using: the main file and its journal of recent
/// changes, taken while checking that neither was rewritten in the meantime. The original is only read.
fn take_copy(source: &Path, target: &Path) -> Result<bool, String> {
    let name = |p: &Path, more: &str| PathBuf::from(format!("{}{}", p.display(), more));
    let wal = name(source, "-wal");
    for attempt in 1..=6u64 {
        let stat = |p: &Path| std::fs::metadata(p).map(|m| format!("{}:{}:{}:{}", m.len(), m.mtime(), m.mtime_nsec(), m.ino())).unwrap_or_else(|_| "none".to_string());
        let before = (stat(source), wal_head(&wal));
        if before.0 == "none" {
            return Ok(false);
        }
        for f in [target.to_path_buf(), name(target, "-wal"), name(target, "-shm")] {
            let _ = std::fs::remove_file(f);
        }
        copy_private(source, target).map_err(|e| format!("the index of Mail Files could not be copied: {}", e))?;
        let has_wal = match copy_private(&wal, &name(target, "-wal")) {
            Ok(()) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(format!("the journal of the index of Mail Files could not be copied: {}", e)),
        };
        let after = (stat(source), wal_head(&wal));
        // The main file unchanged and the journal not started afresh: the two copies belong together.
        if before == after && (has_wal || after.1 == "none") {
            return Ok(true);
        }
        std::thread::sleep(std::time::Duration::from_millis(40 * attempt));
    }
    Err("Mail Files was writing to its index the whole time, so a clean copy could not be taken. The engine tries again at its next look.".to_string())
}

/// The hand-over table, as found in the copy.
#[derive(Clone, PartialEq)]
pub enum Handover {
    /// Mail Files does not provide it (yet).
    None,
    /// Provided, in the version the engine knows.
    Known,
    /// Provided in another version: refused.
    Other(String),
}

pub struct MailIndex {
    conn: Connection,
    dir: PathBuf,
    pub handover: Handover,
}

pub enum Seen {
    Absent,
    Unreadable(String),
    /// A layout this engine does not know: (what was found, in a few words; the reason, for the user).
    Refused(String, String),
    Open(MailIndex),
}

/// One message as the index of Mail Files describes it.
pub struct Row {
    pub id: i64,
    pub stamp: String,
    /// Whether Mail Files has looked at its attachments.
    pub files: bool,
    pub readable: bool,
}

pub struct Message {
    pub subject: String,
    pub body: String,
    /// The attachments that were read: (name, text).
    pub attachments: Vec<(String, String)>,
}

#[derive(Clone, Default)]
pub struct Details {
    pub received: i64,
    pub sender_name: String,
    pub sender_address: String,
    /// Mail's own number of the mailbox the message lies in.
    pub mailbox: i64,
    /// The message's own Message-ID, as the hand-over table gives it. It stays with the message when Mail gives
    /// it a new number, so it tells two messages apart that share a mailbox and a second. Empty when the
    /// message has none.
    pub message_id: String,
}

/// One mailbox as Mail Files hands it over. A mailbox is known by Mail's own number and an account by Mail's
/// own identifier: both stay when the user renames them. The two names are for showing and for the user's
/// filter, and are read fresh with the table. (Since 0.1.16: as first
/// planned, a mailbox was known by the two names, so a renamed mailbox lost all
/// its messages for good, and two accounts with the same name were one.)
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Mailbox {
    pub number: i64,
    pub account_id: String,
    pub account: String,
    pub mailbox: String,
    /// 'covered', 'not-indexed' (on the user's list) or 'off' (account switched off).
    pub state: String,
}

impl Mailbox {
    pub fn covered(&self) -> bool {
        self.state == "covered"
    }
}

/// The mailboxes kept out, for the status report: "account/mailbox (why)".
pub fn kept_out(mailboxes: &[Mailbox]) -> Vec<String> {
    mailboxes.iter().filter(|m| !m.covered()).map(|m| format!("{}/{} ({})", m.account, m.mailbox, if m.state == "off" { "account switched off" } else { "on the list" })).collect()
}

impl MailIndex {
    /// Takes a fresh copy of the index of Mail Files into `copy_dir` (in the engine's own folder) and opens it.
    pub fn open_copy(index: &Path, copy_dir: &Path) -> Seen {
        if let Err(e) = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(copy_dir) {
            return Seen::Unreadable(format!("the engine's folder for the copy cannot be made: {}", e));
        }
        let target = copy_dir.join("search.sqlite");
        match take_copy(&index.join("search.sqlite"), &target) {
            Ok(true) => {}
            Ok(false) => return Seen::Absent,
            Err(why) => return Seen::Unreadable(why),
        }
        let refused = |found: &str, why: String| Seen::Refused(found.to_string(), why);
        let conn = match Connection::open(&target) {
            Ok(c) => c,
            Err(e) => return refused("a file that is not an index of Mail Files", format!("The copy of the index of Mail Files cannot be opened: {}", e)),
        };
        let _ = conn.pragma_update(None, "query_only", 1);
        let format: Result<String, _> = conn.query_row("SELECT value FROM info WHERE key = 'format'", [], |r| r.get(0));
        match format {
            Ok(f) if f == FORMAT => {}
            Ok(f) => return Seen::Refused(format!("format '{}'", f), format!("The index of Mail Files is of format '{}'. This engine knows format '{}' only and guesses at nothing.", f, FORMAT)),
            Err(_) => return refused("an index without a format", "The index of Mail Files does not say which format it is. The engine guesses at nothing.".to_string()),
        }
        // The parts the engine reads must be there in the shape it knows.
        for probe in [
            "SELECT id, stamp, state, files FROM docs LIMIT 0",
            "SELECT rowid, subject, people, body, files FROM texts LIMIT 0",
            "SELECT id, msg, name, state FROM files LIMIT 0",
            "SELECT rowid, body FROM filetexts LIMIT 0",
        ] {
            if let Err(e) = conn.prepare(probe) {
                return refused("format '2' with a part of another shape", format!("The index of Mail Files says format '2', but a part of it is not as this engine knows it ({}). The engine guesses at nothing.", e));
            }
        }
        let handover = match conn.query_row("SELECT value FROM info WHERE key = 'handover'", [], |r| r.get::<_, String>(0)) {
            Err(_) => Handover::None,
            Ok(v) if v == HANDOVER => {
                for probe in ["SELECT id, received, sent, sender_name, sender_address, recipients, mailbox, message_id, thread FROM handover_messages LIMIT 0", "SELECT number, account_id, account, mailbox, kind, state FROM handover_mailboxes LIMIT 0"] {
                    if let Err(e) = conn.prepare(probe) {
                        return refused("hand-over version 1 with a part of another shape", format!("Mail Files says it provides hand-over version 1, but a part of it is not as this engine knows it ({}). The engine guesses at nothing.", e));
                    }
                }
                Handover::Known
            }
            Ok(v) => Handover::Other(v),
        };
        Seen::Open(MailIndex { conn, dir: copy_dir.to_path_buf(), handover })
    }

    /// Every message in the index, by its number.
    pub fn rows(&self) -> Result<Vec<Row>, String> {
        let mut st = self.conn.prepare("SELECT id, stamp, state, files FROM docs ORDER BY id").map_err(|e| e.to_string())?;
        let rows = st.query_map([], |r| Ok(Row { id: r.get(0)?, stamp: r.get(1)?, readable: r.get::<_, String>(2)? == "ok", files: r.get::<_, String>(3)? == "1" })).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    /// The words of one message and of its attachments. None when the index holds no words for it.
    pub fn message(&self, id: i64) -> Result<Option<Message>, String> {
        let found = self.conn.query_row("SELECT subject, body FROM texts WHERE rowid = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)));
        let (subject, body) = match found {
            Ok(v) => v,
            Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        let mut st = self.conn.prepare("SELECT f.name, t.body FROM files f JOIN filetexts t ON t.rowid = f.id WHERE f.msg = ?1 AND f.state = 'read' ORDER BY f.id").map_err(|e| e.to_string())?;
        let attachments = st.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map_err(|e| e.to_string())?.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
        Ok(Some(Message { subject, body, attachments }))
    }

    /// The row of the hand-over for one message.
    pub fn details(&self, id: i64) -> Result<Option<Details>, String> {
        let found = self.conn.query_row("SELECT received, sender_name, sender_address, mailbox, message_id FROM handover_messages WHERE id = ?1", [id], |r| {
            Ok(Details { received: r.get(0)?, sender_name: r.get(1)?, sender_address: r.get(2)?, mailbox: r.get(3)?, message_id: r.get(4)? })
        });
        match found {
            Ok(d) => Ok(Some(d)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    /// The Message-ID of every message that has its hand-over row, by its number.
    pub fn message_ids(&self) -> Result<BTreeMap<i64, String>, String> {
        let mut st = self.conn.prepare("SELECT id, message_id FROM handover_messages").map_err(|e| e.to_string())?;
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(|e| e.to_string())?;
        rows.collect::<Result<BTreeMap<_, _>, _>>().map_err(|e| e.to_string())
    }

    /// Every mailbox Mail Files names at this moment, with what became of it. A message is taken, and shown,
    /// only when the number of its mailbox stands here with the state 'covered': every other mailbox, and
    /// every mailbox that is not named at all, is kept out.
    pub fn mailboxes(&self) -> Result<Vec<Mailbox>, String> {
        let mut st = self.conn.prepare("SELECT number, account_id, account, mailbox, state FROM handover_mailboxes ORDER BY account, mailbox, number").map_err(|e| e.to_string())?;
        let rows = st.query_map([], |r| Ok(Mailbox { number: r.get(0)?, account_id: r.get(1)?, account: r.get(2)?, mailbox: r.get(3)?, state: r.get(4)? })).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn info(&self, key: &str) -> String {
        self.conn.query_row("SELECT value FROM info WHERE key = ?1", [key], |r| r.get::<_, String>(0)).unwrap_or_default()
    }
}

impl Drop for MailIndex {
    /// The copy holds the text of the mail. It is removed as soon as it has been read.
    fn drop(&mut self) {
        for name in ["search.sqlite", "search.sqlite-wal", "search.sqlite-shm"] {
            let _ = std::fs::remove_file(self.dir.join(name));
        }
    }
}

/// The date of a message from its stamp, in seconds since 1970. Mail counts from 1970 on some versions and
/// from 2001 on others; Mail Files tells which by the majority of all messages, and so does the engine, by the
/// same rule (lib/store.js, readLayout). Returns the seconds to add to a stamp's number.
pub fn epoch_of(stamps: &[String]) -> i64 {
    let (mut from1970, mut from2001) = (0u64, 0u64);
    for s in stamps {
        if let Some(n) = s.split('|').next().and_then(|n| n.parse::<f64>().ok()) {
            if (1_000_000_000.0..4_102_444_800.0).contains(&n) {
                from1970 += 1;
            } else if n > 0.0 && n < 1_000_000_000.0 {
                from2001 += 1;
            }
        }
    }
    if from2001 > from1970 {
        978_307_200
    } else {
        0
    }
}

/// The date in a stamp, in seconds since 1970, or 0 when the stamp holds none.
pub fn received_of(stamp: &str, epoch: i64) -> i64 {
    let Some(n) = stamp.split('|').next().and_then(|n| n.parse::<f64>().ok()) else { return 0 };
    let secs = n as i64 + epoch;
    if n > -(epoch as f64) && secs < 4_102_444_800 && secs > 0 {
        secs
    } else {
        0
    }
}

/// The comparison Mail Files uses for names (fold in lib/store.js): capitals and accents do not matter.
pub fn fold(s: &str) -> String {
    s.nfkd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect::<String>().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The record of how Mail Files itself brings awkward names to one form (tools/make-fold-table.mjs).
    #[test]
    fn names_are_compared_exactly_as_mail_files_compares_them() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("fold-table.json");
        let table: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        let rows = table.as_array().unwrap();
        let mut wrong = Vec::new();
        for row in rows {
            let name = row["name"].as_str().unwrap();
            let want = row["mail"].as_str().unwrap();
            if fold(name) != want {
                wrong.push(format!("{:?}: the engine says {:?}, Mail Files says {:?}", name, fold(name), want));
            }
        }
        assert!(wrong.is_empty(), "{} of {} names differ:\n{}", wrong.len(), rows.len(), wrong.join("\n"));
    }

    #[test]
    fn the_date_of_a_message_is_read_from_its_stamp_by_the_rule_of_mail_files() {
        // Counted from 2001, as Mail does on current versions: 27 November 2026 at noon is 817,473,600.
        let from2001: Vec<String> = vec!["817473600|12".to_string(), "817387200.5|3".to_string(), "0|3".to_string()];
        assert_eq!(epoch_of(&from2001), 978_307_200);
        assert_eq!(received_of("817473600|12", 978_307_200), 1_795_780_800);
        assert_eq!(received_of("0|3", 978_307_200), 978_307_200, "the first moment of 2001 is a date like any other, as in Mail Files");
        // Counted from 1970.
        let from1970: Vec<String> = vec!["1795780800|12".to_string(), "1795694400|3".to_string()];
        assert_eq!(epoch_of(&from1970), 0);
        assert_eq!(received_of("1795780800|12", 0), 1_795_780_800);
        assert_eq!(received_of("not a number|4", 0), 0);
        assert_eq!(received_of("", 0), 0);
        assert_eq!(received_of("99999999999|1", 0), 0, "a date beyond the year 2100 is no date");
        assert_eq!(epoch_of(&[]), 0);
    }
}
