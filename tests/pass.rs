// Suite 8: the pass of the meaning model. The copy of the engine that does the background work puts the texts
// through the model and keeps the rows of numbers that come out. Judged: which texts go through and which are
// left to words alone, the file of rows, taking the pass up after a stop, the rows of a listed text leaving the
// file at once, the battery, and the engine working fully on words with meaning switched off or no model there.
//
// All but the last test use a stand-in for the model (src/pass.rs): it turns a text into a row by its words
// alone and knows nothing of meaning. That tests everything around the model on any computer. The last test
// uses the real model, and says LEFT OUT where its files are not on the computer.
mod common;
use common::*;
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LOOK: (&str, &str) = ("DATASEARCH_LOOK_MS", "150");
const BEAT: (&str, &str) = ("DATASEARCH_LOCK_BEAT_MS", "100");
const ON: (&str, &str) = ("DATASEARCH_MEANING", "on");
const STAND_IN: (&str, &str) = ("DATASEARCH_TEST_MODEL", "stand-in-for-the-tests");
const MODEL: &str = "stand-in-for-the-tests";

fn start(home: &Path, more: &[(&str, &str)]) -> Copy {
    let mut settings = vec![LOOK, BEAT, ON, STAND_IN];
    settings.extend_from_slice(more);
    let mut copy = Copy::start(home, &settings);
    copy.hello();
    copy
}

fn ask(copy: &mut Copy, args: Value) -> String {
    let (text, is_error) = copy.call("datasearch_explore", args);
    assert!(!is_error, "{}", text);
    text
}

/// A made-up text of running words, of about `chars` characters, with a word of its own.
fn prose(word: &str, n: usize, chars: usize) -> String {
    const FILL: [&str; 10] = ["The committee met on Tuesday.", "Nothing was decided about the harbour.", "A letter went to the landlord.", "The valve was replaced in spring.", "Rain delayed the delivery again.", "The auditor asked for the ledger.", "Samples were sent to the laboratory.", "The meadow flooded in March.", "A new tariff applies from June.", "The lantern on the pier was repaired."];
    let mut out = format!("This text is about {}. ", word);
    let mut i = n;
    while out.len() < chars {
        out.push_str(FILL[i % 10]);
        out.push(' ');
        i += 3;
    }
    out
}

fn documents(s: &Standin, docs: &[(String, String, Value)]) {
    let mut entries: Vec<(&str, Value)> = Vec::new();
    for (path, text, more) in docs {
        s.put_text(path, text);
        entries.push((path, readable(text, more.clone())));
    }
    s.write_catalog(json!(3), &entries);
}

#[test]
fn running_text_goes_through_the_model_and_spreadsheets_and_recognised_text_are_left_to_words() {
    let dir = scratch("pass-rule");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let agreement = prose("wagtail", 1, 2600);
    let prices = "Product AB1150 price 9.80 EUR per kg. Product CD2200 price 12.40 EUR per kg.".to_string();
    let invoice = "[page 1]\nINVOICE 4711\nTotal due 1,250.00".to_string();
    let garden = prose("fieldfare", 2, 300);
    let stock = "Stock of AB1150: 400 kg in warehouse 2. Stock of CD2200: 150 kg in warehouse 5.".to_string();
    documents(
        &s,
        &[
            ("Alder Works UK/Contracts/agreement.docx".to_string(), agreement.clone(), json!({})),
            ("Alder Works UK/Finance/prices.xlsx".to_string(), prices.clone(), json!({})),
            ("Alder Works UK/Finance/stock.xlsx".to_string(), stock.clone(), json!({})),
            ("Alder Works UK/Scans/invoice.pdf".to_string(), invoice.clone(), json!({ "o": "done", "pg": 1, "n": "1 of 1 page(s) read by text recognition (OCR, Mac built-in); recognised text can contain errors" })),
            ("Personal/Notes/garden.txt".to_string(), garden.clone(), json!({})),
            // The same texts as the two spreadsheets, kept as plain text files too: one of the places of each
            // says "through". One copy stands before its spreadsheet in the order of names and one after, so
            // that it cannot be the place looked at last that decides.
            ("Personal/Copies/prices as text.txt".to_string(), prices.clone(), json!({})),
            ("Alder Works UK/Finance/a copy of the stock.txt".to_string(), stock.clone(), json!({})),
        ],
    );
    s.confirm(&[]);
    let m = MailStandin::new(&home);
    let body = prose("redstart", 3, 400);
    let report = prose("whinchat", 4, 500);
    let table = "Batch;Moisture;Size\n4711;0.4;12\n4712;0.5;11".to_string();
    m.message(6001, &mail_stamp(1791028800, 7), "ok", "The report", &body, &[("report.pdf", "read", &report), ("table.csv", "read", &table)]);
    let mut copy = start(&home, &[("DATASEARCH_MAIL_WITHOUT_TABLE", "for-the-tests-only")]);
    let status = status_with(&mut copy, "The pass of the model is complete");
    assert!(status.contains("Meaning: A STAND-IN FOR THE MODEL THAT ONLY THE TESTS USE (it knows nothing of meaning)."), "{}", status);
    assert!(status.contains("6 of 6 texts have been through it (8 passages)."), "the agreement has three passages, the others one each: {}", status);
    assert!(status.contains("Left to words alone by the rule (spreadsheets, and text read by text recognition): 2 text(s)."), "{}", status);
    assert!(status.contains("Texts held in the word index: 8"), "{}", status);

    let data = home.join("RustDataSearch");
    let rows = rows_in(&data, MODEL).expect("the file of rows is there");
    let message_text = format!("The report\n\n{}", body);
    let want: Vec<(u64, usize)> = vec![(number_of(&agreement), 3), (number_of(&prices), 1), (number_of(&stock), 1), (number_of(&garden), 1), (number_of(&message_text), 1), (number_of(&report), 1)];
    assert_eq!(rows.len(), want.len(), "six texts have rows: {:?}", rows);
    for (number, passages) in want {
        assert_eq!(rows.get(&number), Some(&(passages, 1)), "a text has a row for each of its passages and is closed once");
    }
    assert!(!rows.contains_key(&number_of(&invoice)) && !rows.contains_key(&number_of(&table)), "the recognised text and the table have none");
    let file = data.join("index").join("meaning").join(format!("{}.rows", MODEL));
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(std::fs::metadata(file.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
    let log = log_with(&mut copy, "| MEANING  | (background) | the pass of the model stand-in-for-the-tests is complete: 6 text(s), 8 passage(s)");
    assert!(log.contains("the pass of the model stand-in-for-the-tests is under way:"), "{}", log);
    assert!(!on_disk(&data.join("log"), "wagtail") && !on_disk(&data.join("intake"), "wagtail"), "neither the log nor the records hold a word of a text");

    // What was left to words alone is found by its words like everything else.
    assert_eq!(results(&ask(&mut copy, json!({ "query": "invoice 4711" })))[0], "Tresorit: Alder Works UK/Scans/invoice.pdf");
    assert_eq!(results(&ask(&mut copy, json!({ "query": "wagtail" }))), ["Tresorit: Alder Works UK/Contracts/agreement.docx"]);

    // A document is added and one is renamed: the new one goes through the model, the renamed one does not go again.
    let later = prose("dotterel", 5, 300);
    documents(
        &s,
        &[
            ("Alder Works UK/Contracts/2026/agreement signed.docx".to_string(), agreement.clone(), json!({})),
            ("Alder Works UK/Finance/prices.xlsx".to_string(), prices.clone(), json!({})),
            ("Alder Works UK/Finance/stock.xlsx".to_string(), stock.clone(), json!({})),
            ("Alder Works UK/Finance/a copy of the stock.txt".to_string(), stock.clone(), json!({})),
            ("Alder Works UK/Scans/invoice.pdf".to_string(), invoice.clone(), json!({ "o": "done", "pg": 1, "n": "1 of 1 page(s) read by text recognition (OCR, Mac built-in); recognised text can contain errors" })),
            ("Personal/Notes/garden.txt".to_string(), garden.clone(), json!({})),
            ("Personal/Copies/prices as text.txt".to_string(), prices.clone(), json!({})),
            ("Personal/Notes/later.txt".to_string(), later.clone(), json!({})),
        ],
    );
    status_with(&mut copy, "7 of 7 texts have been through it (9 passages).");
    let rows = rows_in(&data, MODEL).unwrap();
    assert_eq!(rows.get(&number_of(&agreement)), Some(&(3, 1)), "the renamed text is in the file once, as before");
    assert_eq!(rows.get(&number_of(&later)), Some(&(1, 1)));
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
    m.assert_untouched();
}

/// Since 0.1.16, a document counts as read by text recognition only when most of
/// its pages were read that way, which is more than half. A typed document with a few scanned pages is typed
/// text: it goes through the model, and carries no warning as a whole. (Until 0.1.15 one scanned page in
/// fifty made the whole document a scan, and the stand-ins of the tests marked a scan by "o" alone, which
/// Tresorit Files also sets when recognition ran and read nothing.)
#[test]
fn a_typed_document_with_a_few_scanned_pages_goes_through_the_model_and_a_scan_does_not() {
    let dir = scratch("pass-share");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let note = |read: usize, all: usize| json!({ "o": "done", "pg": all, "n": format!("{} of {} page(s) read by text recognition (OCR, Mac built-in); recognised text can contain errors", read, all) });
    let scan = prose("dunnock", 1, 300);
    let mostly = prose("linnet", 2, 300);
    let handbook = prose("pipit", 3, 300);
    let half = prose("twite", 4, 300);
    let minutes = prose("serin", 5, 300);
    let bundle = prose("brambling", 6, 300);
    documents(
        &s,
        &[
            ("Alder Works UK/Scans/scan.pdf".to_string(), scan.clone(), note(3, 3)),
            ("Alder Works UK/Scans/mostly scanned.pdf".to_string(), mostly.clone(), note(26, 50)),
            // A scan of 450 pages, of which Tresorit Files recognises the first 150 and no more. The 300 pages
            // it did not read gave no text: every word held of this document came from recognition.
            ("Alder Works UK/Scans/long bundle.pdf".to_string(), bundle.clone(), json!({ "o": "done", "pg": 450, "n": "150 of 450 page(s) read by text recognition (OCR, Mac built-in); recognised text can contain errors; 300 further scanned page(s) beyond the 150-page limit were not read" })),
            ("Alder Works UK/Handbook/handbook.pdf".to_string(), handbook.clone(), note(1, 50)),
            ("Alder Works UK/Handbook/half and half.pdf".to_string(), half.clone(), note(25, 50)),
            // Recognition ran over its scanned pages and read nothing: the note is the one it had before.
            ("Alder Works UK/Minutes/minutes.pdf".to_string(), minutes.clone(), json!({ "o": "done", "pg": 12 })),
        ],
    );
    s.confirm(&[]);
    let mut copy = start(&home, &[]);
    let status = status_with(&mut copy, "3 of 3 texts have been through it (3 passages).");
    assert!(status.contains("Left to words alone by the rule (spreadsheets, and text read by text recognition): 3 text(s)."), "{}", status);
    assert!(status.contains("Of those taken in: 3 read by text recognition, 0 opened with a password."), "{}", status);
    let rows = rows_in(&home.join("RustDataSearch"), MODEL).expect("the file of rows is there");
    for (name, text, through) in [("the scan", &scan, false), ("150 of 450 pages, the others not read", &bundle, false), ("26 of 50 pages", &mostly, false), ("1 of 50 pages", &handbook, true), ("25 of 50 pages", &half, true), ("nothing read by recognition", &minutes, true)] {
        assert_eq!(rows.contains_key(&number_of(text)), through, "{}", name);
    }
    // The warning stands on the scans, and on nothing else.
    const WARNING: &str = "Its text was read by text recognition and can contain errors";
    for (word, warned) in [("dunnock", true), ("linnet", true), ("brambling", true), ("pipit", false), ("twite", false), ("serin", false)] {
        let reply = ask(&mut copy, json!({ "query": word, "mode": "words" }));
        assert_eq!(results(&reply).len(), 1, "{}", reply);
        assert_eq!(reply.contains(WARNING), warned, "{}: {}", word, reply);
    }
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

/// How many texts the status report says have been through the model.
fn gone(status: &str) -> Option<usize> {
    // "... : 12 of 300 texts have been through it (...)"
    let line = status.lines().find(|l| l.contains("texts have been through it"))?;
    let before: Vec<&str> = line.split(" texts have been through it").next()?.split_whitespace().collect();
    before.get(before.len().checked_sub(3)?)?.replace(',', "").parse().ok()
}

fn library(s: &Standin, how_many: usize) -> Vec<String> {
    let docs: Vec<(String, String, Value)> = (0..how_many).map(|i| (format!("Alder Works UK/Notes/{:02}/note {:03}.txt", i / 100, i), prose(&format!("siskin{:03}", i), i, 300), json!({}))).collect();
    documents(s, &docs);
    docs.into_iter().map(|d| d.1).collect()
}

#[test]
fn the_pass_is_taken_up_where_it_stood_after_a_stop_and_no_text_goes_through_twice() {
    for way in ["abruptly", "in the ordinary way"] {
        let dir = scratch(&format!("pass-resume-{}", if way == "abruptly" { "kill" } else { "stop" }));
        let home = dir.join("home");
        let s = Standin::new(&home);
        let texts = library(&s, 300);
        s.confirm(&[]);
        // The stand-in takes eight thousandths of a second for a passage, so that the pass lasts long enough
        // to be stopped in the middle, and it hands over to the taking in every tenth of a second.
        let slow = [("DATASEARCH_TEST_MODEL_SLOW_MS", "8"), ("DATASEARCH_PASS_STRETCH_MS", "100")];
        let mut copy = start(&home, &slow);
        let started = Instant::now();
        let mut seen = 0usize;
        while started.elapsed() < Duration::from_secs(120) {
            seen = gone(&copy.status()).unwrap_or(0);
            if seen >= 40 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(seen >= 40 && seen < 300, "the pass was caught in the middle ({} of 300)", seen);
        if way == "abruptly" {
            copy.kill();
        } else {
            assert_eq!(copy.stop(), 0, "the engine ends when the Claude app closes it, also in the middle of the pass");
        }
        let data = home.join("RustDataSearch");
        let before = rows_in(&data, MODEL).expect("the file of rows is there");
        let whole_before = before.values().filter(|(_, closed)| *closed == 1).count();
        assert!(whole_before >= seen && whole_before < 300, "what went through before the stop is kept ({} seen, {} whole)", seen, whole_before);

        let mut copy = start(&home, &slow);
        status_with(&mut copy, "300 of 300 texts have been through it (300 passages).");
        let log = log_with(&mut copy, "is complete: 300 text(s), 300 passage(s)");
        let after_the_stop = log.lines().filter(|l| l.contains("is under way:")).last().unwrap();
        assert!(after_the_stop.ends_with(&format!("is under way: {} text(s) to go through it", 300 - whole_before)), "after the stop only what was still missing went through ({} were whole): {}", whole_before, after_the_stop);
        let rows = rows_in(&data, MODEL).unwrap();
        assert_eq!(rows.len(), 300);
        for text in &texts {
            assert_eq!(rows.get(&number_of(text)), Some(&(1, 1)), "every text is in the file once, whole, and no text twice");
        }
        assert_eq!(copy.stop(), 0);
        s.assert_untouched();
    }
}

#[test]
fn the_rows_of_a_text_dropped_because_of_a_list_leave_the_file_at_once() {
    let dir = scratch("pass-list");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let vault = prose("Qvxj7391zwk", 1, 2400);
    let open = prose("linnet", 2, 300);
    documents(&s, &[("Alder Works UK/Vault/keys.txt".to_string(), vault.clone(), json!({})), ("Alder Works UK/Notes/a.txt".to_string(), open.clone(), json!({}))]);
    s.confirm(&[]);
    let m = MailStandin::new(&home);
    let private = prose("Zkwq8848vxj", 3, 400);
    let ordinary = prose("twite", 4, 400);
    m.message(7001, &mail_stamp(1791028800, 7), "ok", "Private", &private, &[]);
    m.message(7002, &mail_stamp(1791028800, 7), "ok", "Ordinary", &ordinary, &[]);
    m.handover("1");
    m.mailbox(11, "ACCOUNT-WORK", "Work", "Inbox", "covered");
    m.mailbox(12, "ACCOUNT-WORK", "Work", "Private", "covered");
    m.details(7001, 1791028800, "A", "a@example.com", 12);
    m.details(7002, 1791028800, "B", "b@example.com", 11);
    let mut copy = start(&home, &[]);
    status_with(&mut copy, "4 of 4 texts have been through it (6 passages).");
    let data = home.join("RustDataSearch");
    let private_text = format!("Private\n\n{}", private);
    let rows = rows_in(&data, MODEL).unwrap();
    assert_eq!(rows.get(&number_of(&vault)), Some(&(3, 1)));
    assert!(rows.contains_key(&number_of(&private_text)));

    // The folder goes on the list, and the mailbox is no longer covered.
    s.confirm(&["Alder Works UK/Vault"]);
    m.mailbox(12, "ACCOUNT-WORK", "Work", "Private", "not-indexed");
    status_with(&mut copy, "2 of 2 texts have been through it (2 passages).");
    let rows = rows_in(&data, MODEL).unwrap();
    assert!(!rows.contains_key(&number_of(&vault)) && !rows.contains_key(&number_of(&private_text)), "the rows of what was dropped are in the file no more: {:?}", rows);
    assert_eq!(rows.len(), 2);
    assert!(rows.contains_key(&number_of(&open)));
    let names: Vec<String> = std::fs::read_dir(data.join("index").join("meaning")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    assert_eq!(names, [format!("{}.rows", MODEL)], "and no older file of rows is left lying in the folder");
    log_with(&mut copy, "| MEANING  | (background) | the numbers of meaning of ");
    for word in ["Qvxj7391zwk", "Zkwq8848vxj"] {
        assert!(!on_disk(&data, word), "{} is in no file of the engine's folder", word);
    }
    assert_eq!(copy.stop(), 0);

    // Search by meaning is switched off in the settings. The rows that are there stay, for the day it is
    // switched on again. They are kept to the lists all the same: another folder goes on the list, and the
    // rows of its text leave the file at once, although no model is in use.
    let mut copy = start(&home, &[("DATASEARCH_MEANING", "off")]);
    status_with(&mut copy, "Meaning: switched off in the settings.");
    assert!(rows_in(&data, MODEL).unwrap().contains_key(&number_of(&open)), "switching meaning off removes no rows");
    s.confirm(&["Alder Works UK/Vault", "Alder Works UK/Notes"]);
    wait_until("the rows of the text listed while meaning is off leave the file", 60, || !rows_in(&data, MODEL).unwrap().contains_key(&number_of(&open)));
    assert_eq!(rows_in(&data, MODEL).unwrap().len(), 1, "the row of the message that is still covered stays");
    assert!(!on_disk(&data, "linnet"), "linnet is in no file of the engine's folder");
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
    m.assert_untouched();
}

#[test]
fn on_a_battery_at_15_per_cent_the_pass_stops_and_goes_on_when_the_mac_is_plugged_in() {
    let dir = scratch("pass-power");
    let home = dir.join("home");
    let power = home.join("power");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(&power, "battery 70\n").unwrap();
    let s = Standin::new(&home);
    library(&s, 300);
    s.confirm(&[]);
    let mut copy = start(&home, &[("DATASEARCH_POWER_FILE", power.to_str().unwrap()), ("DATASEARCH_TEST_MODEL_SLOW_MS", "8"), ("DATASEARCH_PASS_STRETCH_MS", "100")]);
    // On battery, well above 15%: the pass runs.
    let started = Instant::now();
    while gone(&copy.status()).unwrap_or(0) < 30 {
        assert!(started.elapsed() < Duration::from_secs(120), "the pass runs on battery above 15%");
        std::thread::sleep(Duration::from_millis(10));
    }
    std::fs::write(&power, "battery 15\n").unwrap();
    let status = status_with(&mut copy, "The pass of the model HAS STOPPED until the Mac is plugged in, because the battery is at 15% or below");
    let stopped_at = gone(&status).unwrap();
    assert!(stopped_at < 300, "{}", status);
    log_with(&mut copy, "| MEANING  | (background) | the pass of the model stopped: the battery is at 15% or below;");
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(gone(&copy.status()), Some(stopped_at), "nothing more goes through while the battery is low");
    let (log, _) = copy.call("datasearch_access_log", json!({ "lines": 500 }));
    assert_eq!(log.matches("the pass of the model stopped").count(), 1, "the log says it once:\n{}", log);
    // Searching goes on meanwhile.
    assert_eq!(results(&ask(&mut copy, json!({ "query": "siskin250" }))).len(), 1);
    std::fs::write(&power, "mains\n").unwrap();
    status_with(&mut copy, "300 of 300 texts have been through it (300 passages).");
    let rows = rows_in(&home.join("RustDataSearch"), MODEL).unwrap();
    assert!(rows.len() == 300 && rows.values().all(|r| *r == (1, 1)), "every text once, whole");
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn the_rows_of_another_model_are_removed_and_a_model_the_engine_does_not_know_is_not_used() {
    let dir = scratch("pass-other-model");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let text = prose("dunlin", 1, 300);
    documents(&s, &[("Alder Works UK/Notes/a.txt".to_string(), text.clone(), json!({}))]);
    s.confirm(&[]);
    // A file of rows of some other model lies in the engine's folder, as after a change of model.
    let data = home.join("RustDataSearch");
    let meaning = data.join("index").join("meaning");
    std::fs::create_dir_all(&meaning).unwrap();
    std::fs::write(meaning.join("some-other-model.rows"), b"rows of a model that is no longer the one in use").unwrap();
    let mut copy = start(&home, &[]);
    status_with(&mut copy, "1 of 1 texts have been through it (1 passages).");
    let names = || -> Vec<String> { listing(&meaning).into_iter().filter(|n| n.contains(".rows")).collect() };
    assert_eq!(names().len(), 1, "one file of rows, the one of the model in use: {:?}", names());
    assert!(names()[0].contains(MODEL), "{:?}", names());
    log_with(&mut copy, "| MEANING  | (background) | the numbers of meaning of another model than the one in use were removed (some-other-model.rows)");
    assert_eq!(copy.stop(), 0);

    // The settings name a model that the engine does not know: none is opened, the report says which it
    // knows, the search goes on by words, and the rows of the model used before are gone.
    let mut copy = Copy::start(&home, &[LOOK, BEAT, ON, ("DATASEARCH_MODEL", "a-model-of-my-own")]);
    copy.hello();
    let status = status_with(&mut copy, "the settings name the model \"a-model-of-my-own\", and the engine knows only multilingual-e5-small and multilingual-e5-base");
    assert!(status.contains("The engine searches by words alone."), "{}", status);
    assert!(names().iter().all(|n| !n.contains(MODEL)), "{:?}", names());
    let reply = ask(&mut copy, json!({ "query": "dunlin" }));
    assert!(reply.starts_with("1 result for \"dunlin\" (by words only: the model is not in use"), "{}", reply);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn with_meaning_switched_off_or_no_model_there_the_engine_works_fully_on_words() {
    let dir = scratch("pass-without");
    // (name, the settings, what the status report must say)
    let empty: PathBuf = dir.join("no-model-here");
    std::fs::create_dir_all(&empty).unwrap();
    let wrong: PathBuf = dir.join("wrong-model-here");
    std::fs::create_dir_all(&wrong).unwrap();
    for name in ["config.json", "tokenizer.json", "model.safetensors"] {
        std::fs::write(wrong.join(name), "{}").unwrap();
    }
    let cases: Vec<(&str, Vec<(&str, &str)>, &str)> = vec![
        ("off", vec![("DATASEARCH_MEANING", "off")], "Meaning: switched off in the settings. The engine searches by words alone. No model is in use."),
        ("off-as-the-app-writes-it", vec![("DATASEARCH_MEANING", "false")], "Meaning: switched off in the settings."),
        ("no-model", vec![("DATASEARCH_MEANING", "on"), ("DATASEARCH_MODEL_DIR", empty.to_str().unwrap())], "Meaning: NOT IN USE. the model file"),
        ("wrong-model", vec![("DATASEARCH_MEANING", "on"), ("DATASEARCH_MODEL_DIR", wrong.to_str().unwrap())], "is not the one expected"),
    ];
    for (name, settings, want) in &cases {
        let home = dir.join(format!("home-{}", name));
        let s = Standin::new(&home);
        library(&s, 12);
        s.confirm(&[]);
        let mut all = vec![LOOK, BEAT];
        all.extend_from_slice(settings);
        let mut copy = Copy::start(&home, &all);
        copy.hello();
        status_with(&mut copy, "Taken in: 12 (");
        let status = status_with(&mut copy, want);
        if name.contains("model") {
            assert!(status.contains("The engine searches by words alone. The model is looked for in"), "{}: {}", name, status);
            // It is said once in the log, not at every turn of the work.
            std::thread::sleep(Duration::from_millis(600));
            let log = log_with(&mut copy, "| MEANING  | (background) | the pass of the model cannot run:");
            assert_eq!(log.matches("the pass of the model cannot run").count(), 1, "{}", log);
        }
        let data = home.join("RustDataSearch");
        assert!(rows_in(&data, MODEL).is_none() && rows_in(&data, MODEL_IN_USE).map(|r| r.is_empty()).unwrap_or(true), "{}: nothing went through any model", name);
        if name.starts_with("off") {
            assert!(!data.join("index").join("meaning").exists(), "{}: with meaning switched off the engine makes no file for its numbers at all", name);
        }
        // Words work in full.
        assert_eq!(results(&ask(&mut copy, json!({ "query": "siskin007" }))), ["Tresorit: Alder Works UK/Notes/00/note 007.txt"], "{}", name);
        assert_eq!(results(&ask(&mut copy, json!({ "query": "\"decided about the harbour\"", "limit": 3 }))).len(), 3, "{}", name);
        assert_eq!(copy.stop(), 0);
        s.assert_untouched();
    }
}

#[test]
fn the_real_model_reads_what_the_engine_took_in() {
    let Some(model) = real_model(MODEL_IN_USE) else {
        eprintln!("LEFT OUT: the files of the model in use, {}, are not on this computer (looked in work/model). The pass with the real model did not run.", MODEL_IN_USE);
        return;
    };
    let dir = scratch("pass-real");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let contract = "O contrato de fornecimento com a Alder Works termina no fim do ano e renova-se automaticamente.".to_string();
    let garden = "Tomatoes and beans were planted in the garden in spring.".to_string();
    documents(&s, &[("Alder Works UK/Contratos/contrato.txt".to_string(), contract.clone(), json!({})), ("Personal/Notes/garden.txt".to_string(), garden.clone(), json!({}))]);
    s.confirm(&[]);
    let mut copy = Copy::start(&home, &[LOOK, BEAT, ON, ("DATASEARCH_MODEL_DIR", model.to_str().unwrap())]);
    copy.hello();
    let status = status_with(&mut copy, "2 of 2 texts have been through it (2 passages).");
    // No setting names the model: the engine takes the one in use.
    assert!(status.contains("Meaning: model multilingual-e5-base, its three files checked by their fingerprints."), "{}", status);
    assert!(!status.contains("STAND-IN"));
    let rows = rows_in(&home.join("RustDataSearch"), MODEL_IN_USE).expect("the file of rows of the real model");
    assert_eq!(rows.get(&number_of(&contract)), Some(&(1, 1)));
    assert_eq!(rows.get(&number_of(&garden)), Some(&(1, 1)));
    assert!(rows_in(&home.join("RustDataSearch"), MODEL).is_none(), "the stand-in was not used");
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

/// The installer does not carry the model, and its folder is copied into the engine's folder by hand, once on
/// each Mac. So the engine must say where it looks,
/// find the files there with no setting naming the place, need no restart for it, and leave the files as they
/// were put.
#[test]
fn the_model_put_by_hand_into_the_engines_folder_is_found_there_without_a_restart() {
    let Some(model) = real_model(MODEL_IN_USE) else {
        eprintln!("LEFT OUT: the files of the model in use, {}, are not on this computer (looked in work/model). Putting the model into the engine's folder by hand was not tried.", MODEL_IN_USE);
        return;
    };
    let dir = scratch("pass-by-hand");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let contract = "O contrato de fornecimento com a Alder Works termina no fim do ano e renova-se automaticamente.".to_string();
    let garden = "Tomatoes and beans were planted in the garden in spring.".to_string();
    let harbour = "The harbour board met on Tuesday and decided to dredge the north basin before winter.".to_string();
    let mut docs = vec![("Alder Works UK/Contratos/contrato.txt".to_string(), contract.clone(), json!({})), ("Personal/Notes/garden.txt".to_string(), garden.clone(), json!({}))];
    documents(&s, &docs);
    s.confirm(&[]);
    // Meaning is on, and no setting says where the model is: as in real use.
    let mut copy = Copy::start(&home, &[LOOK, BEAT, ON]);
    copy.hello();
    status_with(&mut copy, "Taken in: 2 (");
    let status = status_with(&mut copy, "Meaning: NOT IN USE.");
    let place = home.join("RustDataSearch").join("model").join(MODEL_IN_USE);
    assert!(status.contains(&format!("The engine searches by words alone. The model is looked for in {}.", place.display())), "{}", status);
    assert_eq!(results(&ask(&mut copy, json!({ "query": "tomatoes" }))), ["Tresorit: Personal/Notes/garden.txt"]);

    // The folder is copied in by hand while the engine runs.
    std::fs::create_dir_all(&place).unwrap();
    for name in ["config.json", "tokenizer.json", "model.safetensors"] {
        std::fs::copy(model.join(name), place.join(name)).unwrap();
    }
    let put = exact_state(&place);
    // The engine looks again when something changes in what it reads, and at the latest after a minute. Here
    // a document arrives.
    docs.push(("Personal/Notes/harbour.txt".to_string(), harbour.clone(), json!({})));
    documents(&s, &docs);
    s.confirm(&[]);
    let status = status_with(&mut copy, "3 of 3 texts have been through it (3 passages).");
    assert!(status.contains("Meaning: model multilingual-e5-base, its three files checked by their fingerprints."), "{}", status);
    let rows = rows_in(&home.join("RustDataSearch"), MODEL_IN_USE).expect("the file of rows of the real model");
    for text in [&contract, &garden, &harbour] {
        assert_eq!(rows.get(&number_of(text)), Some(&(1, 1)));
    }
    // A question in English finds the Portuguese text, which shares no word with it.
    let found = results(&ask(&mut copy, json!({ "query": "when does the supply agreement end", "mode": "words_and_meaning" })));
    assert_eq!(found.first().map(String::as_str), Some("Tresorit: Alder Works UK/Contratos/contrato.txt"), "{:?}", found);
    assert_eq!(copy.stop(), 0);
    assert_eq!(exact_state(&place), put, "the engine left the files of the model as they were put");
    s.assert_untouched();
    // The copy is a gigabyte: it does not stay in the scratch folder.
    std::fs::remove_dir_all(home.join("RustDataSearch").join("model")).unwrap();
}

/// A check of the tests' own reading of the file of rows (tests/common, `rows_in`). The engine makes the file
/// and writes its head a moment later, and its own reader takes a file that has no head yet for "not there
/// yet" (src/vectors.rs). The tests' reader insisted on the head at once, and once in many runs it looked in
/// that very moment: a test failed in the check before a commit on 28 November 2026, with nothing wrong in
/// the engine. A file that is only just made is now read by the tests as the engine reads it.
#[test]
fn the_tests_read_a_file_of_rows_that_is_only_just_made_as_not_there_yet() {
    let dir = scratch("pass-just-made");
    let data = dir.join("home").join("RustDataSearch");
    let folder = data.join("index").join("meaning");
    std::fs::create_dir_all(&folder).unwrap();
    assert!(rows_in(&data, MODEL).is_none(), "no file");
    std::fs::write(folder.join(format!("{}.rows", MODEL)), b"").unwrap();
    assert!(rows_in(&data, MODEL).is_none(), "made, and nothing written into it yet");
    // With its head and no row, it is there and empty.
    let mut head = b"RDSVEC01".to_vec();
    head.extend_from_slice(&384u32.to_le_bytes());
    head.extend_from_slice(&(16u32 + 384).to_le_bytes());
    std::fs::write(folder.join(format!("{}.rows", MODEL)), &head).unwrap();
    assert_eq!(rows_in(&data, MODEL).map(|r| r.len()), Some(0));
}

/// The file of progress (since 0.1.18: four separate
/// bars, Tresorit words, Tresorit meaning, mail words, mail meaning, each with its own expected end, for a
/// watcher outside the engine). Its layout is version 1 and is described in src/progress.rs.
#[test]
fn the_file_of_progress_holds_the_four_passes_and_nothing_of_any_text() {
    let dir = scratch("pass-progress");
    let home = dir.join("home");
    let data = home.join("RustDataSearch");
    let s = Standin::new(&home);
    let docs: Vec<(String, String, Value)> = (0..6).map(|n| (format!("Alder Works UK/Notes/note {:02}.txt", n), prose("dipper", 30 + n, 300), json!({}))).collect();
    documents(&s, &docs);
    s.confirm(&[]);
    let m = MailStandin::new(&home);
    for n in 0..3 {
        m.message(5100 + n, &mail_stamp(1791028800, 7), "ok", &format!("Note {}", n), &prose("ouzel", 40 + n as usize, 300), &[]);
    }
    // The stand-in for the model takes half a second for each text, so that the pass is seen under way; the
    // times of the file are shortened (written at least every second, at most every 100 ms, an estimate at once).
    let mut copy = start(&home, &[("DATASEARCH_MAIL_WITHOUT_TABLE", "for-the-tests-only"), ("DATASEARCH_TEST_MODEL_SLOW_MS", "500"), ("DATASEARCH_TEST_PROGRESS_MS", "1000,100,0")]);
    let read = || -> Value { serde_json::from_str(&std::fs::read_to_string(data.join("progress.json")).unwrap_or_default()).unwrap_or(Value::Null) };
    let pass = |f: &Value, i: usize| f["passes"][i].clone();
    let mut file = Value::Null;
    wait_until("the file shows the model at work", 60, || {
        file = read();
        pass(&file, 1)["state"] == "under way" && pass(&file, 1)["done"].as_u64().unwrap_or(0) > 0
    });
    // Version 2 since 0.2.0: with no folder of Box named in the settings, it holds the four passes of version 1.
    assert_eq!((file["v"].as_u64(), file["engine"].as_str(), file["process"].as_u64()), (Some(2), Some(env!("CARGO_PKG_VERSION")), Some(copy.pid() as u64)), "{}", file);
    assert_eq!(file["passes"].as_array().map(|p| p.len()), Some(4), "{}", file);
    let order: Vec<(String, String)> = (0..4).map(|i| (pass(&file, i)["what"].as_str().unwrap().to_string(), pass(&file, i)["source"].as_str().unwrap().to_string())).collect();
    assert_eq!(order, [("words", "tresorit"), ("meaning", "tresorit"), ("words", "mail"), ("meaning", "mail")].map(|(a, b)| (a.to_string(), b.to_string())));
    let words = pass(&file, 0);
    assert_eq!((words["state"].as_str(), words["done"].as_u64(), words["of"].as_u64(), words["percent"].as_u64(), words["unit"].as_str()), (Some("complete"), Some(6), Some(6), Some(100), Some("documents")), "{}", words);
    assert_eq!((pass(&file, 2)["state"].as_str(), pass(&file, 2)["of"].as_u64(), pass(&file, 2)["unit"].as_str()), (Some("complete"), Some(3), Some("messages")));
    let meaning = pass(&file, 1);
    assert_eq!((meaning["of"].as_u64(), meaning["unit"].as_str(), meaning["estimating"].as_bool()), (Some(6), Some("texts"), Some(false)), "{}", meaning);
    assert!(meaning["started"].is_string() && meaning["seconds_left"].is_u64() && meaning["expected_end"].is_string(), "{}", meaning);
    // The times also as numbers, which no change of the clock makes ambiguous (since 0.1.19),
    // and whether the self-check has passed.
    let (written, end, as_of) = (file["written_ms"].as_u64().unwrap(), meaning["expected_end_ms"].as_u64(), meaning["as_of_ms"].as_u64());
    assert!(end.map(|e| e.abs_diff(written + meaning["seconds_left"].as_u64().unwrap() * 1000) < 2_000).unwrap_or(false), "{}", meaning);
    assert!(as_of.map(|t| t <= written && t + 60_000 > written).unwrap_or(false), "{}", meaning);
    assert!(words["as_of_ms"].is_u64(), "{}", words);
    assert_eq!(file["self_check"], "passed", "{}", file);
    assert_eq!(pass(&file, 3)["of"].as_u64(), Some(3), "the three messages go through the model, counted for mail");
    // The status report shows the four bars.
    let status = copy.status();
    for name in ["Tresorit, words:", "Tresorit, meaning:", "Mail, words:", "Mail, meaning:"] {
        assert!(status.contains(&format!("  {}", name)), "{}: {}", name, status);
    }
    assert!(status.contains("Progress (also in progress.json in the engine's folder, for a bar outside it):") && status.contains("ready: 6 of 6 documents"), "{}", status);
    // When all is done: every pass complete, nothing under way, no time left.
    wait_until("the file shows the model done", 60, || {
        file = read();
        pass(&file, 1)["state"] == "complete" && pass(&file, 3)["state"] == "complete"
    });
    for i in 0..4 {
        let p = pass(&file, i);
        assert!(p["percent"] == 100 && p["started"].is_null() && p["seconds_left"].is_null() && p["expected_end"].is_null() && p["expected_end_ms"].is_null() && p["as_of_ms"].is_u64(), "{}", p);
    }
    // While the engine runs it writes the file again now and then, also with nothing to do: its age tells a
    // watcher whether the engine is still at work.
    let first = file["written_ms"].as_u64().unwrap();
    wait_until("the file is written again", 10, || read()["written_ms"].as_u64().unwrap_or(0) > first);
    // The file is for this user only, put in place whole, and holds no text and no name of any document.
    assert_eq!(mode(&data.join("progress.json")), 0o600);
    assert!(listing(&data).iter().all(|l| !l.contains(".tmp")), "{:?}", listing(&data));
    let text = std::fs::read_to_string(data.join("progress.json")).unwrap();
    assert!(!text.contains("dipper") && !text.contains("ouzel") && !text.contains("Alder Works") && !text.contains("note 0"), "{}", text);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
    m.assert_untouched();

    // A source that cannot be read: its two bars say "not covered", and why.
    let home = dir.join("home-no-mail");
    let s = Standin::new(&home);
    documents(&s, &docs[..2]);
    s.confirm(&[]);
    let mut copy = start(&home, &[("DATASEARCH_TEST_PROGRESS_MS", "1000,100,0")]);
    let data = home.join("RustDataSearch");
    let mut file = Value::Null;
    wait_until("the file shows the documents taken in", 60, || {
        file = serde_json::from_str(&std::fs::read_to_string(data.join("progress.json")).unwrap_or_default()).unwrap_or(Value::Null);
        file["passes"][0]["state"] == "complete" && file["passes"][2]["state"] == "not covered"
    });
    for i in [2, 3] {
        let p = &file["passes"][i];
        assert!(p["state"] == "not covered" && p["why"].as_str().unwrap_or("").starts_with("No index of Mail Files was found"), "{}", p);
    }
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

/// Since 0.1.19 (seen with 0.1.17 in real use): when another copy of the
/// engine takes the background work over, the pass of the model goes on with its own figures: the count of very
/// long texts cut short, the speed, and when the work under way began. Until 0.1.18 the copy that took over
/// began them again, so the status said 1 very long text instead of 170, and a watcher saw "estimating" again
/// for ten minutes.
#[test]
fn a_copy_that_takes_the_work_over_goes_on_with_the_figures_of_the_pass() {
    let dir = scratch("pass-takeover");
    let home = dir.join("home");
    let data = home.join("RustDataSearch");
    let s = Standin::new(&home);
    // One very long text (more than 300 passages), and a few short ones.
    let mut docs: Vec<(String, String, Value)> = vec![("Alder Works UK/Notes/very long.txt".to_string(), prose("dunlin", 1, 360_000), json!({}))];
    docs.extend((0..3).map(|n| (format!("Alder Works UK/Notes/note {:02}.txt", n), prose(&format!("dunlin{:02}", n), n, 300), json!({}))));
    documents(&s, &docs);
    s.confirm(&[]);
    let meaning = || -> Value { serde_json::from_str(&std::fs::read_to_string(data.join("intake").join("meaning.json")).unwrap_or_default()).unwrap_or(Value::Null) };
    // A copy with a quick stand-in for the model reads them all.
    let mut quick = start(&home, &[]);
    wait_until("the pass is complete, with one very long text cut short", 120, || meaning()["state"] == "complete");
    assert_eq!(meaning()["cut_short"], 1, "{}", meaning());
    assert_eq!(quick.stop(), 0);
    // More comes in, and another copy, with a slow stand-in (400 ms a passage), is at work on it when it stops.
    let more: Vec<(String, String, Value)> = (0..30).map(|n| (format!("Alder Works UK/Later/note {:02}.txt", n), prose(&format!("knot{:02}", n), n, 300), json!({}))).collect();
    documents(&s, &[docs.clone(), more].concat());
    s.confirm(&[]);
    let slow = [("DATASEARCH_TEST_MODEL_SLOW_MS", "400")];
    let mut first = start(&home, &slow);
    wait_until("that copy is at work on what came in", 60, || meaning()["state"] == "under way" && meaning()["gone"].as_u64().unwrap_or(0) > 5);
    assert_eq!(first.stop(), 0);
    let before = meaning();
    assert!(before["state"] == "under way" && before["started_ms"].as_u64().unwrap_or(0) > 0 && before["rate"].as_f64().unwrap_or(0.0) > 0.0, "{}", before);

    // Another copy takes the work over and goes on.
    let mut second = start(&home, &slow);
    wait_until("the second copy goes on with the pass", 60, || meaning()["gone"].as_u64() > before["gone"].as_u64());
    let after = meaning();
    assert_eq!(after["state"], "under way", "{}", after);
    assert_eq!(after["cut_short"], 1, "the very long text is still counted: {}", after);
    assert_eq!(after["started_ms"], before["started_ms"], "the work under way began when it began: {}", after);
    status_with(&mut second, "Of 1 very long text(s) only the first 300 passages went through the model.");
    assert_eq!(second.stop(), 0);
    s.assert_untouched();
}

/// Installing a new build over the one installed must not lose the model's work: a first pass of the model can
/// run for hours. The build
/// before is started on a made-up library, stopped in the middle of its pass, and this build is started in its
/// place on the same folder, as the Claude app does after an update. This build tries itself first (its mark is
/// for its own version), then takes up the pass where it stood: nothing is taken in anew, and no text goes
/// through the model twice.
#[test]
fn an_update_over_the_build_before_keeps_what_was_taken_in_and_the_work_of_the_model() {
    let Some(earlier) = earlier_program() else {
        eprintln!("LEFT OUT: no program of the build before was found (DATASEARCH_TEST_EARLIER_PROGRAM, or work/earlier/rust-data-search). An update over it was not tried.");
        return;
    };
    let out = std::process::Command::new(&earlier).arg("--version").env_clear().output().unwrap();
    let before_version = String::from_utf8_lossy(&out.stdout).trim().to_string();
    assert_ne!(before_version, env!("CARGO_PKG_VERSION"), "the program of the build before is another build");
    let dir = scratch("pass-update");
    let home = dir.join("home");
    let data = home.join("RustDataSearch");
    let s = Standin::new(&home);
    let texts = library(&s, 300);
    s.confirm(&[]);
    let slow = [LOOK, BEAT, ON, STAND_IN, ("DATASEARCH_TEST_MODEL_SLOW_MS", "8"), ("DATASEARCH_PASS_STRETCH_MS", "100")];

    let mut copy = Copy::start_program(&earlier, &home, &slow);
    copy.hello();
    let started = Instant::now();
    let mut seen = 0usize;
    while started.elapsed() < Duration::from_secs(120) {
        seen = gone(&copy.status()).unwrap_or(0);
        if seen >= 40 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(seen >= 40 && seen < 300, "the pass of the build before was caught in the middle ({} of 300)", seen);
    assert_eq!(copy.stop(), 0);
    let rows_before = rows_in(&data, MODEL).expect("the file of rows is there");
    let whole_before = rows_before.values().filter(|(_, closed)| *closed == 1).count();
    let taken_before = record(&data)["docs"].as_object().unwrap().len();
    assert_eq!(taken_before, 300);

    // The update: this build in its place, on the same folder.
    let mut copy = start(&home, &[("DATASEARCH_TEST_MODEL_SLOW_MS", "8"), ("DATASEARCH_PASS_STRETCH_MS", "100")]);
    let status = status_with(&mut copy, "300 of 300 texts have been through it (300 passages).");
    assert!(status.starts_with(&format!("Rust Data Search {}", env!("CARGO_PKG_VERSION"))), "{}", status);
    assert!(status.contains(&format!("Self-check: PASSED on this Mac for this version")), "this build tried itself before it took the work up: {}", status);
    let log = log_with(&mut copy, "is complete: 300 text(s), 300 passage(s)");
    // What the log says from the moment this build took the background work over.
    let marker = format!("this copy (process {}) does the background work from now on", copy.pid());
    let after: Vec<&str> = log.lines().skip_while(|l| !l.contains(&marker)).collect();
    assert!(!after.is_empty(), "{}", log);
    let after_the_update = log.lines().filter(|l| l.contains("is under way:")).last().unwrap();
    assert!(after_the_update.ends_with(&format!("is under way: {} text(s) to go through it", 300 - whole_before)), "after the update only what was still missing went through ({} were whole): {}", whole_before, after_the_update);
    assert!(after.iter().filter(|l| l.contains("| INTAKE   |")).all(|l| l.contains(" 0 newly taken in,") || !l.contains("newly taken in")), "nothing was taken in anew:\n{}", after.join("\n"));
    assert!(!log.contains("did not tell the same story"), "the word index was not built again:\n{}", log);
    let rows = rows_in(&data, MODEL).unwrap();
    assert_eq!(rows.len(), 300);
    for text in &texts {
        assert_eq!(rows.get(&number_of(text)), Some(&(1, 1)), "every text is in the file once, whole, and no text twice");
    }
    assert_eq!(record(&data)["docs"].as_object().unwrap().len(), 300);
    let progress: Value = serde_json::from_str(&std::fs::read_to_string(data.join("progress.json")).unwrap()).unwrap();
    assert_eq!(progress["passes"][1]["state"], "complete", "{}", progress);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
    eprintln!("NOTE: an update over {} was tried: {} of 300 texts had been through the model before it, and the rest went through after it.", before_version, whole_before);
}

#[test]
fn a_newcomer_goes_through_the_model_before_the_rest_of_a_long_pass() {
    // Since 0.2.0: a text that arrives while a long pass is under
    // way is read before the rest of it, whatever its source, so that a new document is not held back for hours
    // behind a first pass over Box. Here the long pass is three hundred notes in Tresorit, at thirty thousandths of
    // a second a passage (about nine seconds in all); the newcomer arrives when some forty have gone through.
    let dir = scratch("pass-newcomer");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let mut docs: Vec<(String, String, Value)> = (0..300).map(|i| (format!("Alder Works UK/Notes/{:02}/note {:03}.txt", i / 100, i), prose(&format!("siskin{:03}", i), i, 300), json!({}))).collect();
    documents(&s, &docs);
    s.confirm(&[]);
    let mut copy = start(&home, &[("DATASEARCH_TEST_MODEL_SLOW_MS", "30"), ("DATASEARCH_PASS_STRETCH_MS", "100")]);
    let started = Instant::now();
    let mut seen = 0usize;
    while started.elapsed() < Duration::from_secs(120) {
        seen = gone(&copy.status()).unwrap_or(0);
        if seen >= 40 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(seen >= 40 && seen < 200, "the pass was caught in the middle ({} of 300)", seen);
    let newcomer = prose("godwitmarsh7351", 7, 300);
    docs.push(("Alder Works UK/New/arrived just now.txt".to_string(), newcomer.clone(), json!({})));
    documents(&s, &docs);
    let data = home.join("RustDataSearch");
    let mut held_then = 0usize;
    wait_until("the newcomer has its rows of meaning", 120, || {
        let rows = rows_in(&data, MODEL).unwrap_or_default();
        held_then = rows.len();
        rows.contains_key(&number_of(&newcomer))
    });
    assert!(held_then < 250, "the newcomer went through before the rest of the pass: {} texts had rows when it did, of 301", held_then);
    status_with(&mut copy, "301 of 301 texts have been through it");
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}
