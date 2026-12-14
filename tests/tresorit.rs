// Suite 3: the Tresorit bridge. Each test builds a stand-in for the index of Tresorit Files in a made-up home
// folder (tests/common), starts the real program, and judges the status report, the engine's own record and
// the stand-in folder afterwards. The stand-in must be exactly as it was: the engine reads there and nothing else.
mod common;
use common::*;
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const FAST: [(&str, &str); 2] = [("DATASEARCH_LOOK_MS", "150"), ("DATASEARCH_LOCK_BEAT_MS", "100")];

fn start(home: &Path) -> Copy {
    let mut copy = Copy::start(home, &FAST);
    copy.hello();
    copy
}

fn set_rights(dir: &Path, folders: u32, files: u32) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            set_rights(&p, folders, files);
        } else {
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(files)).unwrap();
        }
    }
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(folders)).unwrap();
}

#[test]
fn documents_are_taken_in_and_the_connector_folder_is_left_exactly_as_it_was() {
    let dir = scratch("tresorit-taken");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let plain = "The supply agreement with Alder Works runs until the end of the year. zebrafinch";
    let accents = "O contrato de fornecimento com a Alder Works termina no fim do ano. Or\u{e7}amento em anexo.";
    let emoji = "Thanks \u{1f642} see you in S\u{e3}o Paulo \u{1f44d}\u{1f3fd}";
    let scanned = "[page 1]\nINVOICE 4711\nTotal due 1,250.00";
    let secret = "Opened with a password: account schedule for Birch Labs.";
    let part = "Only the first sheets of this workbook could be read.";
    let texts = [
        ("Alder Works UK/Contracts/Supply agreement.docx", plain),
        ("Alder Works UK/Contratos/Or\u{e7}amento 2026.pdf", accents),
        ("Personal/Notes/chat.txt", emoji),
        ("Alder Works UK/Scans/invoice 4711.pdf", scanned),
        ("Birch Labs/Finance/schedule.pdf", secret),
        ("Birch Labs/Finance/big.xlsx", part),
    ];
    for (p, t) in texts {
        s.put_text(p, t);
    }
    s.write_catalog(
        json!(3),
        &[
            (texts[0].0, readable(plain, json!({}))),
            // A typed document of three pages, one of them scanned: typed text (most of its pages are not scanned).
            (texts[1].0, readable(accents, json!({ "o": "done", "pg": 3, "n": "1 of 3 page(s) read by text recognition (OCR, Mac built-in); recognised text can contain errors" }))),
            (texts[2].0, readable(emoji, json!({}))),
            (texts[3].0, readable(scanned, json!({ "o": "done", "pg": 1, "n": "1 of 1 page(s) read by text recognition (OCR, Mac built-in); recognised text can contain errors" }))),
            (texts[4].0, readable(secret, json!({ "pw": 1, "n": "opened with a password entered on this Mac on 2026-11-20; 2 scanned page(s) read by text recognition" }))),
            (texts[5].0, readable(part, json!({ "tr": 1 }))),
            ("Alder Works UK/empty.pdf", json!({ "s": 10, "m": 1.0, "st": "empty", "c": 0, "n": "no text found in the file" })),
            ("Alder Works UK/locked.pdf", json!({ "s": 10, "m": 1.0, "st": "error", "c": 0, "n": "password-protected" })),
            ("Alder Works UK/photo.heic", json!({ "s": 10, "m": 1.0, "st": "unsupported", "c": 0, "n": "" })),
            ("Alder Works UK/Scans/waiting.pdf", json!({ "s": 10, "m": 1.0, "st": "scan", "c": 9, "n": "scanned PDF", "o": "pending", "op": [1] })),
        ],
    );
    s.confirm(&[]);
    // The engine needs no right to write there: the whole stand-in is closed to writing for the test.
    set_rights(&s.index, 0o555, 0o444);
    let before = exact_state(&home.join("TresoritConnector"));

    let mut copy = start(&home);
    let status = status_with(&mut copy, "Tresorit documents: taken in as of");
    let unchanged = exact_state(&home.join("TresoritConnector")) == before;
    set_rights(&s.index, 0o755, 0o644);
    assert!(unchanged, "the stand-in for the connector's folder is exactly as it was");

    let chars: usize = texts.iter().map(|(_, t)| t.encode_utf16().count()).sum();
    assert!(status.contains(&format!("Readable documents in Tresorit Files: 6. Taken in: 6 ({} characters).", chars)), "{}", status);
    assert!(status.contains("Of those taken in: 2 read by text recognition, 1 opened with a password."), "{}", status);
    assert!(status.contains("Kept out by the \"do not index\" list: 0."));
    assert!(status.contains("Waiting for the next look: 0."));
    assert!(status.contains("Not readable in Tresorit Files, so not here either: 4."));
    assert!(status.contains("They can be searched by words."));
    assert!(status.contains("Texts held in the word index: 6 (each text once"), "{}", status);
    assert!(status.contains("no Tresorit folder is on the list (confirmed in Tresorit Files on 2026-11-24 09:15:00)"), "{}", status);
    assert!(status.contains("Layouts refused: none."));

    // The engine's own record: each text known by its fingerprint, the marks carried over, and no text in it.
    let data = home.join("RustDataSearch");
    let rec = record(&data);
    for (p, t) in texts {
        assert_eq!(rec["docs"][p]["fp"], json!(sha256_hex(t.as_bytes())), "{}", p);
        assert_eq!(rec["docs"][p]["chars"], json!(t.encode_utf16().count()));
    }
    assert_eq!(rec["docs"].as_object().unwrap().len(), 6);
    assert_eq!(rec["docs"][texts[3].0]["recognised"], json!(true));
    assert_eq!(rec["docs"][texts[1].0]["recognised"], json!(false), "one scanned page of three does not make the document a scan");
    assert_eq!(rec["docs"][texts[4].0]["password"], json!(true));
    assert_eq!(rec["docs"][texts[4].0]["recognised"], json!(true));
    assert_eq!(rec["docs"][texts[5].0]["partial"], json!(true));
    assert_eq!(rec["docs"][texts[0].0]["password"], json!(false));
    let raw = std::fs::read_to_string(data.join("intake").join("tresorit.json")).unwrap();
    assert!(!raw.contains("zebrafinch") && !raw.contains("INVOICE"), "the record holds places and fingerprints, never text");
    assert_eq!(std::fs::metadata(data.join("intake").join("tresorit.json")).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(std::fs::metadata(data.join("intake")).unwrap().permissions().mode() & 0o777, 0o700);

    let log = log_with(&mut copy, "| INTAKE   | Tresorit Files | 6 newly taken in, 0 dropped, 0 kept out by the \"do not index\" list, 0 waiting for the next look; 6 readable in Tresorit Files");
    log_with(&mut copy, "| INTAKE   | Mail Files | not taken in: No index of Mail Files was found at");
    assert!(!log.contains("zebrafinch"));
    // With nothing changed, further looks take nothing and write no further line.
    std::thread::sleep(std::time::Duration::from_millis(700));
    let (log, _) = copy.call("datasearch_access_log", json!({}));
    assert_eq!(log.matches("| INTAKE   | Tresorit Files |").count(), 1, "{}", log);
    assert_eq!(log.matches("| INTAKE   | Mail Files | not taken in: No index of Mail Files was found at").count(), 1, "{}", log);
    assert_eq!(copy.stop(), 0);
    assert_eq!(exact_state(&home.join("TresoritConnector")).len(), before.len());
    s.assert_untouched();
}

#[test]
fn any_catalog_but_version_3_is_refused_and_nothing_is_guessed() {
    let dir = scratch("tresorit-refused");
    let text = "A text that must not be taken in from a catalog the engine does not know.";
    let good = readable(text, json!({}));
    let cases: Vec<(&str, String, &str)> = vec![
        ("v2", json!({ "v": 2, "entries": { "A/a.txt": good } }).to_string(), "Layouts refused: Tresorit Files, catalog version 2."),
        ("v4", json!({ "v": 4, "entries": { "A/a.txt": good } }).to_string(), "Layouts refused: Tresorit Files, catalog version 4."),
        ("text3", json!({ "v": "3", "entries": { "A/a.txt": good } }).to_string(), "Layouts refused: Tresorit Files, catalog version \"3\"."),
        ("none", json!({ "entries": { "A/a.txt": good } }).to_string(), "Layouts refused: Tresorit Files, a catalog without a version."),
        ("garbage", "this is not a catalog".to_string(), "Layouts refused: Tresorit Files, a catalog that is not in the form of version 3."),
        ("list", json!([3, { "A/a.txt": good }]).to_string(), "Layouts refused: Tresorit Files, a catalog without a version."),
        ("no-entries", json!({ "v": 3, "docs": { "A/a.txt": good } }).to_string(), "Layouts refused: Tresorit Files, a version 3 catalog without its list of documents."),
        ("no-state", json!({ "v": 3, "entries": { "A/a.txt": { "s": 1, "m": 1, "c": 2 } } }).to_string(), "Layouts refused: Tresorit Files, a version 3 catalog with an entry of another shape."),
        ("no-length", json!({ "v": 3, "entries": { "A/a.txt": { "s": 1, "m": 1, "st": "ok" } } }).to_string(), "Layouts refused: Tresorit Files, a version 3 catalog with an entry of another shape."),
        ("length-as-text", json!({ "v": 3, "entries": { "A/a.txt": { "s": 1, "m": 1, "st": "ok", "c": "73" } } }).to_string(), "Layouts refused: Tresorit Files, a version 3 catalog with an entry of another shape."),
    ];
    for (name, catalog, want) in &cases {
        let home = dir.join(format!("home-{}", name));
        let s = Standin::new(&home);
        s.put_text("A/a.txt", text);
        s.write_catalog_raw(catalog);
        s.confirm(&[]);
        let before = exact_state(&home.join("TresoritConnector"));
        let mut copy = start(&home);
        let status = status_with(&mut copy, "Tresorit documents: NOT COVERED");
        assert!(status.contains(want), "{}: {}", name, status);
        assert!(status.contains("That source is skipped."), "{}", status);
        assert!(status.contains("guesses at nothing") || status.contains("not a catalog in the form this engine knows") || status.contains("holds no list of documents"), "{}: {}", name, status);
        assert_eq!(record(&home.join("RustDataSearch"))["docs"].as_object().unwrap().len(), 0, "{}: nothing was taken in", name);
        log_with(&mut copy, "| INTAKE   | Tresorit Files | not taken in:");
        assert_eq!(copy.stop(), 0);
        assert_eq!(exact_state(&home.join("TresoritConnector")), before, "{}: the stand-in is exactly as it was", name);
        s.assert_untouched();
    }

    // No index at all: not covered, and said so.
    let home = dir.join("home-absent");
    std::fs::create_dir_all(&home).unwrap();
    let mut copy = start(&home);
    let status = status_with(&mut copy, "Tresorit documents: NOT COVERED");
    assert!(status.contains("No index of Tresorit Files was found at"), "{}", status);
    assert!(status.contains("Layouts refused: none."));
    assert_eq!(copy.stop(), 0);
    assert!(!home.join("TresoritConnector").exists(), "the engine never makes the connector's folder");

    // A catalog that was known and then is not (the connector was updated): the source is skipped, and what
    // was held is neither added to nor thrown away.
    let home = dir.join("home-then");
    let s = Standin::new(&home);
    s.documents(&[("A/a.txt", text), ("A/b.txt", "A second text.")]);
    s.confirm(&[]);
    let mut copy = start(&home);
    status_with(&mut copy, "Taken in: 2 (");
    s.put_text("A/c.txt", "A third text, under a catalog of a later version.");
    s.write_catalog(json!(4), &[("A/a.txt", good.clone()), ("A/c.txt", readable("A third text, under a catalog of a later version.", json!({})))]);
    let status = status_with(&mut copy, "Tresorit documents: NOT COVERED");
    assert!(status.contains("Held from earlier looks and left as it is: 2 document(s)."), "{}", status);
    let rec = record(&home.join("RustDataSearch"));
    assert!(rec["docs"]["A/b.txt"].is_object() && rec["docs"]["A/c.txt"].is_null());
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn a_text_that_does_not_match_its_catalog_entry_is_left_for_the_next_look() {
    let dir = scratch("tresorit-mismatch");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let (a, b, c, d) = ("This one is in order.", "The catalog is ahead of this text by two characters.", "The text of this one is not on disk yet.", "x");
    s.put_text("A/in order.txt", a);
    s.put_text("A/ahead.txt", b);
    s.put_raw(&s.text_file("A/not text.txt"), &[0xffu8, 0xfe, 0x00, 0x41]);
    let mut ahead = readable(b, json!({}));
    ahead["c"] = json!(b.encode_utf16().count() + 2);
    let entries = vec![("A/in order.txt", readable(a, json!({}))), ("A/ahead.txt", ahead), ("A/missing.txt", readable(c, json!({}))), ("A/not text.txt", readable(d, json!({})))];
    s.write_catalog(json!(3), &entries);
    s.confirm(&[]);
    let mut copy = start(&home);
    let status = status_with(&mut copy, "Waiting for the next look: 3.");
    assert!(status.contains("Readable documents in Tresorit Files: 4. Taken in: 1 ("), "{}", status);
    assert!(status.contains(&format!("A/ahead.txt: the text on disk has {} characters and the catalog says {}", b.encode_utf16().count(), b.encode_utf16().count() + 2)), "{}", status);
    assert!(status.contains("A/missing.txt: its text is not on disk yet"), "{}", status);
    assert!(status.contains("A/not text.txt: its text cannot be read"), "{}", status);
    let rec = record(&home.join("RustDataSearch"));
    assert!(rec["docs"]["A/in order.txt"].is_object());
    assert!(rec["docs"]["A/ahead.txt"].is_null() && rec["docs"]["A/missing.txt"].is_null() && rec["docs"]["A/not text.txt"].is_null());

    // The connector catches up: the catalog now describes the text, and the missing text is written.
    s.put_text("A/missing.txt", c);
    let fixed = vec![("A/in order.txt", readable(a, json!({}))), ("A/ahead.txt", readable(b, json!({}))), ("A/missing.txt", readable(c, json!({}))), ("A/not text.txt", readable(d, json!({})))];
    s.write_catalog(json!(3), &fixed);
    let status = status_with(&mut copy, "Waiting for the next look: 1.");
    assert!(status.contains("Taken in: 3 ("), "{}", status);
    let rec = record(&home.join("RustDataSearch"));
    assert_eq!(rec["docs"]["A/ahead.txt"]["fp"], json!(sha256_hex(b.as_bytes())));
    assert_eq!(rec["docs"]["A/missing.txt"]["fp"], json!(sha256_hex(c.as_bytes())));

    // A document changes in Tresorit: the record follows it. One is removed: it is dropped.
    let a2 = "This one is in order, and has been rewritten since.";
    s.put_text("A/in order.txt", a2);
    let mut changed = readable(a2, json!({}));
    changed["m"] = json!(1795000999000.0f64);
    s.write_catalog(json!(3), &[("A/in order.txt", changed), ("A/ahead.txt", readable(b, json!({})))]);
    status_with(&mut copy, "Readable documents in Tresorit Files: 2. Taken in: 2 (");
    let rec = record(&home.join("RustDataSearch"));
    assert_eq!(rec["docs"]["A/in order.txt"]["fp"], json!(sha256_hex(a2.as_bytes())));
    assert!(rec["docs"]["A/missing.txt"].is_null(), "a document that is gone from Tresorit Files is dropped");
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn without_a_confirmed_do_not_index_list_nothing_is_taken() {
    let dir = scratch("tresorit-unconfirmed");
    let unconfirmed: Vec<(&str, Option<String>)> = vec![
        ("no-file", None),
        ("garbage", Some("not a list".to_string())),
        ("no-folders", Some(json!({ "when": "2026-11-24 09:15:00" }).to_string())),
        ("folders-not-a-list", Some(json!({ "folders": "Personal/Secrets" }).to_string())),
        ("a-number-in-it", Some(json!({ "folders": ["Personal/Secrets", 7] }).to_string())),
    ];
    for (name, content) in &unconfirmed {
        let home = dir.join(format!("home-{}", name));
        let s = Standin::new(&home);
        s.documents(&[("Personal/Secrets/keys.txt", "A text that must stay out."), ("Personal/Notes/a.txt", "An ordinary note.")]);
        if let Some(c) = content {
            s.put_raw(&s.index.join("not-indexed.confirmed.json"), c.as_bytes());
        }
        let mut copy = start(&home);
        let status = status_with(&mut copy, "Tresorit documents: NOT COVERED");
        assert!(status.contains("No \"do not index\" list has been confirmed in Tresorit Files on this Mac yet"), "{}: {}", name, status);
        assert_eq!(record(&home.join("RustDataSearch"))["docs"].as_object().unwrap().len(), 0, "{}", name);
        if *name == "no-file" {
            // The user confirms the list in the connector's window: the engine follows at its next look.
            s.confirm(&["Personal/Secrets"]);
            let status = status_with(&mut copy, "Taken in: 1 (");
            assert!(status.contains("Kept out by the \"do not index\" list: 1."), "{}", status);
            assert!(status.contains("Tresorit folders (confirmed in Tresorit Files on 2026-11-24 09:15:00): Personal/Secrets."), "{}", status);
            assert!(record(&home.join("RustDataSearch"))["docs"]["Personal/Secrets/keys.txt"].is_null());
        }
        assert_eq!(copy.stop(), 0);
        s.assert_untouched();
    }
}

#[test]
fn a_folder_put_on_the_list_loses_everything_the_engine_held_on_it() {
    let dir = scratch("tresorit-list");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let docs = [
        ("Alder Works UK/Vault/2026/a.pdf", "In the vault."),
        ("Alder Works UK/Vaulted/b.pdf", "Beside the vault, in a folder whose name only begins the same way."),
        ("Personal/Stra\u{df}e/Geheim/c.txt", "Written with a sharp s."),
        ("Personal/Caf\u{e9}/d.txt", "Written with an accent."),
        ("Personal/Open/e.txt", "Nobody keeps this one out."),
    ];
    s.documents(&docs);
    s.confirm(&[]);
    let mut copy = start(&home);
    status_with(&mut copy, "Taken in: 5 (");
    let data = home.join("RustDataSearch");
    let held = std::fs::read_to_string(data.join("intake").join("tresorit.json")).unwrap();
    assert!(held.contains(&sha256_hex(docs[0].1.as_bytes())));

    // The list as a user would type it: other capitals, no accent, "ss" for the sharp s, a stray slash.
    s.confirm(&["alder works uk/VAULT", "/Personal/STRASSE/geheim/", "personal/cafe"]);
    let status = status_with(&mut copy, "Kept out by the \"do not index\" list: 3.");
    assert!(status.contains("Readable documents in Tresorit Files: 5. Taken in: 2 ("), "{}", status);
    assert!(status.contains("alder works uk/VAULT; Personal/STRASSE/geheim; personal/cafe. Nothing is held on them."), "{}", status);
    let rec = record(&data);
    let left: Vec<&String> = rec["docs"].as_object().unwrap().keys().collect();
    assert_eq!(left, ["Alder Works UK/Vaulted/b.pdf", "Personal/Open/e.txt"]);
    let held = std::fs::read_to_string(data.join("intake").join("tresorit.json")).unwrap();
    for (_, text) in [docs[0], docs[2], docs[3]] {
        assert!(!held.contains(&sha256_hex(text.as_bytes())), "not even the fingerprint of a text on the list is kept");
    }
    log_with(&mut copy, "| 0 newly taken in, 3 dropped, 3 kept out by the \"do not index\" list");

    // Taken off the list again (the user said yes in the connector's window): it comes back.
    s.confirm(&["personal/cafe"]);
    status_with(&mut copy, "Taken in: 4 (");
    assert_eq!(copy.stop(), 0);
    let _: Value = record(&data);
    s.assert_untouched();
}
