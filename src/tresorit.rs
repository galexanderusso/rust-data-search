// The Tresorit bridge: reads the index that Tresorit Files keeps of the text of each document.
//
// Text flows one way only. The engine never opens Tresorit itself, and it never creates or changes a file in
// the connector's folder: every file here is opened for reading and nothing else.
//
// What is read (from the code of Tresorit Files 1.5.x, connector/server/lib/textindex.js and core/setup.js):
//   index/catalog.json                  {"v": 3, "entries": {"<path inside Tresorit>": {...}}}
//   index/text/<SHA-1 of the path>.txt  the whole text of one document
//   index/not-indexed.confirmed.json    {"folders": [...], "when": "...", "version": "..."}
// An entry carries: s (size of the file), m (its date of change, in milliseconds), st (state), c (length of the
// text), n (the note of Tresorit Files on how the text was read), pg (the number of pages, where known), pw (1
// when the text was opened with a password), tr (1 when only part of the document could be read). Whether a
// text counts as read by text recognition is taken from the note and the pages: see `mostly_recognised`.
//
// A layout the engine does not know is refused, never guessed at: any catalog version but 3, and any entry of
// a readable document that lacks what version 3 always has.
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use unicode_normalization::UnicodeNormalization;

pub const CATALOG_VERSION: i64 = 3;

/// One readable document as the catalog describes it.
#[derive(Clone)]
pub struct Doc {
    /// Its path inside Tresorit, starting with the tresor name. This is also the path for tresorit_read_file.
    pub path: String,
    pub size: u64,
    pub modified_ms: f64,
    /// The length of its text as the catalog records it.
    pub chars: u64,
    pub recognised: bool,
    pub password: bool,
    pub partial: bool,
}

pub struct Catalog {
    pub changed: Option<SystemTime>,
    pub readable: Vec<Doc>,
    /// Documents Tresorit Files could not read, or that still wait for text recognition there.
    pub not_readable: usize,
}

pub enum Seen {
    /// There is no catalog at that place.
    Absent,
    /// The catalog cannot be read at all (the reason, for the user).
    Unreadable(String),
    /// A layout this engine does not know: (what was found, in a few words; the reason, for the user).
    Refused(String, String),
    Catalog(Catalog),
}

fn whole_number(v: Option<&Value>) -> Option<u64> {
    let n = v?.as_f64()?;
    if n >= 0.0 && n.fract() == 0.0 && n < 9.0e15 {
        Some(n as u64)
    } else {
        None
    }
}

pub fn read_catalog(index: &Path) -> Seen {
    let file = index.join("catalog.json");
    let changed = std::fs::metadata(&file).ok().and_then(|m| m.modified().ok());
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Seen::Absent,
        Err(e) => return Seen::Unreadable(format!("{} cannot be read: {}", file.display(), e)),
    };
    let refused = |found: &str, why: String| Seen::Refused(found.to_string(), why);
    let raw: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(_) => return refused("a catalog that is not in the form of version 3", format!("{} is not a catalog in the form this engine knows.", file.display())),
    };
    let version = raw.get("v");
    if version.and_then(Value::as_f64) != Some(CATALOG_VERSION as f64) {
        let found = match version {
            Some(v) => format!("catalog version {}", v),
            None => "a catalog without a version".to_string(),
        };
        let why = format!("{} holds {}. This engine knows version {} only and guesses at nothing.", file.display(), found, CATALOG_VERSION);
        return Seen::Refused(found, why);
    }
    let Some(entries) = raw.get("entries").and_then(Value::as_object) else {
        return refused("a version 3 catalog without its list of documents", format!("{} says version 3 but holds no list of documents.", file.display()));
    };
    let mut readable = Vec::new();
    let mut not_readable = 0usize;
    for (path, e) in entries {
        let Some(state) = e.get("st").and_then(Value::as_str) else {
            return refused("a version 3 catalog with an entry of another shape", format!("{} says version 3, but the entry for \"{}\" has no state. The engine guesses at nothing.", file.display(), path));
        };
        if state != "ok" {
            not_readable += 1;
            continue;
        }
        let (Some(size), Some(chars), Some(modified)) = (whole_number(e.get("s")), whole_number(e.get("c")), e.get("m").and_then(Value::as_f64)) else {
            return refused("a version 3 catalog with an entry of another shape", format!("{} says version 3, but the entry for \"{}\" lacks its size, its date or the length of its text. The engine guesses at nothing.", file.display(), path));
        };
        let note = e.get("n").and_then(Value::as_str).unwrap_or("");
        let flag = |key: &str| e.get(key).map(|v| v.as_i64() == Some(1) || v.as_bool() == Some(true)).unwrap_or(false);
        readable.push(Doc {
            path: path.clone(),
            size,
            modified_ms: modified,
            chars,
            recognised: mostly_recognised(note, whole_number(e.get("pg"))),
            password: flag("pw"),
            partial: flag("tr"),
        });
    }
    readable.sort_by(|a, b| a.path.cmp(&b.path));
    Seen::Catalog(Catalog { changed, readable, not_readable })
}

/// Where Tresorit Files keeps the text of a document: named by the SHA-1 fingerprint of its path, the path
/// first brought to one spelling (NFC).
pub fn text_file(index: &Path, path: &str) -> PathBuf {
    let key: String = path.nfc().collect();
    let hex: String = Sha1::digest(key.as_bytes()).iter().map(|b| format!("{:02x}", b)).collect();
    index.join("text").join(format!("{}.txt", hex))
}

pub enum Text {
    Ok(String),
    /// The text on disk is not the one the catalog describes: (its length, the length recorded).
    /// Tresorit Files writes the text first and the catalog a few seconds later, so this heals by itself.
    Mismatch(u64, u64),
    Missing,
    Unreadable(String),
}

/// The length of a text as Tresorit Files counts it: the way JavaScript counts, where most emoji and some rare
/// letters count as two.
pub fn length_as_recorded(text: &str) -> u64 {
    text.encode_utf16().count() as u64
}

pub fn read_text(index: &Path, doc: &Doc) -> Text {
    let bytes = match std::fs::read(text_file(index, &doc.path)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Text::Missing,
        Err(e) => return Text::Unreadable(e.to_string()),
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return Text::Unreadable("it is not text".to_string());
    };
    let have = length_as_recorded(&text);
    if have != doc.chars {
        return Text::Mismatch(have, doc.chars);
    }
    Text::Ok(text)
}

/// The "do not index" list the user confirmed in the window of Tresorit Files on this Mac.
pub enum Confirmed {
    /// No list has been confirmed yet (or the file cannot be understood, which Tresorit Files treats the same
    /// way): Tresorit Files itself reads nothing new into its index, and the engine takes nothing from it.
    None,
    List { folders: Vec<String>, when: String },
}

pub fn read_confirmed(index: &Path) -> Confirmed {
    let Ok(text) = std::fs::read_to_string(index.join("not-indexed.confirmed.json")) else { return Confirmed::None };
    let Ok(raw) = serde_json::from_str::<Value>(&text) else { return Confirmed::None };
    let Some(list) = raw.get("folders").and_then(Value::as_array) else { return Confirmed::None };
    let mut folders = Vec::new();
    for f in list {
        let Some(name) = f.as_str() else { return Confirmed::None };
        let name = name.trim().trim_matches('/');
        if !name.is_empty() {
            folders.push(name.to_string());
        }
    }
    Confirmed::List { folders, when: raw.get("when").and_then(Value::as_str).unwrap_or("").to_string() }
}

/// The comparison Tresorit Files uses for the folders named in its settings (foldPlace in lib/paths.js):
/// capitals and accents do not matter, and every pair of spellings that a Mac's disk treats as one name counts
/// as one ("\u{df}" and "ss", the joined "fi", the two small Greek sigmas, and so on).
pub fn fold_place(s: &str) -> String {
    let mut f: String = s.nfd().collect();
    for _ in 0..4 {
        let n: String = f.to_uppercase().to_lowercase().nfd().collect();
        if n == f {
            break;
        }
        f = n;
    }
    f.chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).map(|c| if c == '\u{3c2}' { '\u{3c3}' } else { c }).collect()
}

/// The list, ready for comparing.
pub fn folded(folders: &[String]) -> Vec<String> {
    folders.iter().map(|f| fold_place(f)).collect()
}

/// Whether a path lies in one of the folders of the list (the folder itself or anything below it).
pub fn kept_out(folded_list: &[String], path: &str) -> bool {
    if folded_list.is_empty() {
        return false;
    }
    let f = fold_place(path);
    folded_list.iter().any(|b| f == *b || f.starts_with(&format!("{}/", b)))
}

/// Whether a document counts as read by text recognition: only when most of its pages were read that way,
/// which is more than half of them (since 0.1.16). A typed document with a few scanned pages is typed text: no warning on it as a whole, and it goes
/// through the model like any other. Until 0.1.15 one scanned page in fifty made the whole document count
/// as a scan.
///
/// It is read from the note of Tresorit Files, as Tresorit Files' own search reads it (tools/search.js), and
/// no longer from the mark "o", which is also "done" when recognition ran over the scanned pages of a typed
/// document and read nothing. The note takes three forms (core/setup.js, lib/extract-core.js, as read):
///   "3 of 50 page(s) read by text recognition (OCR, ...); recognised text can contain errors"
///      and, for a document with more scanned pages than Tresorit Files recognises (150), the tail
///      "; 300 further scanned page(s) beyond the 150-page limit were not read"
///   "...; 2 scanned page(s) read by text recognition"   (a document opened with a password: the pages are
///                                                        in the entry, as pg, when Tresorit Files knew them)
///   "...; its text is read by text recognition"         (a picture saved under a document's name)
/// Where the share of the pages cannot be worked out, the document counts as read by text recognition: the
/// warning is then kept, which is the careful side.
///
/// The pages that were not read at all are left out of the sum: they gave no text, so they are no part of
/// what the engine holds. A scan of 450 pages of which 150 were read is "150 of 450" in the note, and
/// every word of it came from recognition: 150 read of the 150 that gave text. (Until 0.1.16 it was counted
/// as 150 of 450, so a long scanned bundle lost its warning and went through the model.)
pub fn mostly_recognised(note: &str, pages: Option<u64>) -> bool {
    let Some(at) = note.find("read by text recognition") else {
        return false;
    };
    let before: Vec<&str> = note[..at].split_whitespace().collect();
    let number = |back: usize| before.len().checked_sub(back).and_then(|i| before[i].parse::<u64>().ok());
    let word = |back: usize| before.len().checked_sub(back).map(|i| before[i]);
    if word(1) != Some("page(s)") {
        return true;
    }
    let (read, of) = match (number(4), word(3), number(2)) {
        (Some(read), Some("of"), Some(all)) => (read, Some(all)),
        _ if word(2) == Some("scanned") => match number(3) {
            Some(read) => (read, pages),
            None => return true,
        },
        _ => return true,
    };
    // "; 300 further scanned page(s) beyond the 150-page limit were not read"
    let after: Vec<&str> = note[at..].split_whitespace().collect();
    let further = after.windows(4).find(|w| w[1] == "further" && w[2] == "scanned" && w[3] == "page(s)").and_then(|w| w[0].parse::<u64>().ok()).unwrap_or(0);
    match of {
        // More pages left unread than there are pages: the note is not as this engine knows it.
        Some(all) if all > further => read * 2 > all - further,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_counts_as_read_by_text_recognition_only_when_most_of_its_pages_were() {
        let ocr = |read: u64, all: u64| format!("{} of {} page(s) read by text recognition (OCR, Mac built-in); recognised text can contain errors", read, all);
        // One scanned page in a typed document of fifty: typed text.
        assert!(!mostly_recognised(&ocr(1, 50), Some(50)));
        // Exactly half is not most. One page more is.
        assert!(!mostly_recognised(&ocr(25, 50), Some(50)));
        assert!(mostly_recognised(&ocr(26, 50), Some(50)));
        // A scan through and through, and a picture saved under a document's name.
        assert!(mostly_recognised(&ocr(1, 1), Some(1)));
        assert!(mostly_recognised(&ocr(12, 12), None));
        assert!(mostly_recognised("a picture saved as .pdf; 1 of 1 page(s) read by text recognition (OCR, bundled engine); recognised text can contain errors", Some(1)));
        assert!(mostly_recognised("a picture saved as .pdf; its text is read by text recognition", Some(1)));
        // A scan with more pages than Tresorit Files recognises (150): the pages that were not read gave no
        // text, so every word held of it came from recognition. It is a scan, however long it is.
        let long = |read: u64, all: u64, further: u64| format!("{}; {} further scanned page(s) beyond the 150-page limit were not read", ocr(read, all), further);
        assert!(mostly_recognised(&long(150, 450, 300), Some(450)));
        assert!(mostly_recognised(&long(150, 151, 1), Some(151)));
        // A typed document of 500 pages with 200 scanned, 150 of them read and 50 beyond the limit: 150 read of
        // the 450 pages that gave text. Typed text.
        assert!(!mostly_recognised(&long(150, 500, 50), Some(500)));
        // Just over half of what gave text, and exactly half.
        assert!(mostly_recognised(&long(150, 349, 50), Some(349)));
        assert!(!mostly_recognised(&long(150, 350, 50), Some(350)));
        // A note that leaves more pages unread than the document has is not as the engine knows it: the warning is kept.
        assert!(mostly_recognised(&long(150, 200, 300), Some(200)));
        // Opened with a password: the note names the scanned pages read, the entry the pages in all.
        let secret = "opened with a password entered on this Mac on 2026-11-20; 2 scanned page(s) read by text recognition";
        assert!(!mostly_recognised(secret, Some(40)));
        assert!(mostly_recognised(secret, Some(3)));
        assert!(mostly_recognised(secret, None), "the share cannot be worked out: the warning is kept");
        // No note of recognition: not read by recognition, whatever else the entry says.
        assert!(!mostly_recognised("", Some(1)));
        assert!(!mostly_recognised("opened with a password entered on this Mac on 2026-11-20", Some(9)));
        assert!(!mostly_recognised("some scanned pages could not be recognised and are missing from this text", Some(9)));
    }

    /// The record of how Tresorit Files itself brings awkward names to one form (tools/make-fold-table.mjs).
    #[test]
    fn folder_names_are_compared_exactly_as_tresorit_files_compares_them() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("fold-table.json");
        let table: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        let rows = table.as_array().unwrap();
        assert!(rows.len() > 100);
        let mut wrong = Vec::new();
        for row in rows {
            let name = row["name"].as_str().unwrap();
            let want = row["place"].as_str().unwrap();
            let have = fold_place(name);
            if have != want {
                wrong.push(format!("{:?}: the engine says {:?}, Tresorit Files says {:?}", name, have, want));
            }
        }
        assert!(wrong.is_empty(), "{} of {} names differ:\n{}", wrong.len(), rows.len(), wrong.join("\n"));
    }

    #[test]
    fn a_folder_of_the_list_covers_itself_and_everything_below_it_and_nothing_else() {
        let list = folded(&["Alder Works UK/Vault".to_string(), "Personal/Stra\u{df}e".to_string()]);
        assert!(kept_out(&list, "Alder Works UK/Vault"));
        assert!(kept_out(&list, "alder works uk/VAULT/2026/Contract.pdf"));
        assert!(kept_out(&list, "PERSONAL/STRASSE/x.txt"));
        assert!(kept_out(&list, "Personal/Strasse"));
        assert!(!kept_out(&list, "Alder Works UK/Vaulted/b.pdf"), "a folder whose name only begins the same way is another folder");
        assert!(!kept_out(&list, "Alder Works UK"));
        assert!(!kept_out(&list, "Other/Alder Works UK/Vault/a.pdf"));
        assert!(!kept_out(&[], "anything"));
        assert!(!kept_out(&folded(&[String::new()]), "anything"));
    }

    #[test]
    fn the_length_of_a_text_is_counted_the_way_the_catalog_counts_it() {
        assert_eq!(length_as_recorded(""), 0);
        assert_eq!(length_as_recorded("ol\u{e1}"), 3);
        assert_eq!(length_as_recorded("ol\u{e1} \u{1f642}"), 6, "an emoji counts as two");
        assert_eq!(length_as_recorded("e\u{301}"), 2, "a letter and its separate accent count as two");
    }

    #[test]
    fn the_file_of_a_text_is_named_by_the_fingerprint_of_its_path() {
        let index = Path::new("/x/index");
        assert_eq!(text_file(index, "Alder Works UK/Vault/2026/Contract.pdf"), index.join("text").join("6b08c7387c6c7f344324fb2d37950bcec828d651.txt"));
        // The same path written with separate accents leads to the same file.
        let joined = "Personal/Caf\u{e9}/Or\u{e7}amento.pdf";
        let separate = "Personal/Cafe\u{301}/Orc\u{327}amento.pdf";
        assert_eq!(text_file(index, joined), index.join("text").join("e4885fd9702a04421d62fe0e01e81cbdc153fa57.txt"));
        assert_eq!(text_file(index, separate), text_file(index, joined));
    }
}
