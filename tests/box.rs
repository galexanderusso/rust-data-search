// Box as the third source (0.2.0): the engine takes in what the reader of Box files wrote into its own folder in
// the engine's folder, in the layout of Tresorit Files. In these tests the engine starts no round of the reader
// (DATASEARCH_TEST_NO_BOX_ROUNDS; its self-check still tries the reader): each test writes what a reader would have written, and the guard at its end checks that the engine
// changed nothing there. The last test runs the real reader on made-up files, on the Mac only.
mod common;
use common::*;
use serde_json::json;

const TAKE: &str = "Shared Library";
/// What the engine says of the exact search for Box, wherever it names the exact searches.
const BOX_EXACT: &str = "For Box, Mac Files has no search inside files: look for the file by its name with macfiles_find (in: \"Box Drive\") and read it. Where the Box connector is connected, its search_files_keyword is the exact search.";

fn box_standin(home: &std::path::Path) -> Standin {
    Standin::at(home.join("RustDataSearch").join("box"))
}

fn settings<'a>(extra: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut s = vec![("DATASEARCH_BOX_FOLDERS", TAKE), ("DATASEARCH_TEST_NO_BOX_ROUNDS", "for-the-tests-only"), ("DATASEARCH_LOOK_MS", "300")];
    s.extend_from_slice(extra);
    s
}

#[test]
fn box_files_are_taken_in_and_found_with_the_way_to_open_them() {
    let dir = scratch("box-taken-in");
    let home = dir.join("home");
    let b = box_standin(&home);
    let a = format!("{}/Supply/terms.pdf", TAKE);
    let s = format!("{}/Scans/label.png", TAKE);
    b.put_text(&a, "The made-up supply terms mention the word whimbrelcrest4402 twice: whimbrelcrest4402.");
    b.put_text(&s, "A made-up label read by text recognition: ploverbank8830.");
    b.write_catalog(json!(3), &[
        (&a, readable("The made-up supply terms mention the word whimbrelcrest4402 twice: whimbrelcrest4402.", json!({}))),
        (&s, readable("A made-up label read by text recognition: ploverbank8830.", json!({ "n": "1 of 1 page(s) read by text recognition (OCR, Mac built-in); recognised text can contain errors", "pg": 1 }))),
        (&format!("{}/site/app.js", TAKE), json!({ "s": 10, "m": 1795000000000.0f64, "st": "left-out" })),
    ]);
    let mut copy = Copy::start(&home, &settings(&[]));
    copy.hello();
    let log = log_with(&mut copy, "| Box | 2 newly taken in,");
    assert!(log.contains("2 readable in Box"), "{}", log);
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "whimbrelcrest4402" }));
    let found = results(&reply);
    assert_eq!(found, [format!("Box: {}", a)], "{}", reply);
    let lines = result_lines(&reply, "Box: ").join("\n");
    // Mac Files first, with the exact call (0.2.5); the Box connector for a Mac where Mac Files cannot read Box.
    let call = format!("To read it: macfiles_read {{\"path\":\"Box Drive/{}\"}}", a);
    let first = lines.find(&call).unwrap_or_else(|| panic!("the way to open it through Mac Files: {}", lines));
    let second = lines.find("search_files_keyword {\"query\":\"terms.pdf\"}").unwrap_or_else(|| panic!("the way to open it through the Box connector: {}", lines));
    assert!(first < second && lines.contains("get_file_content"), "Mac Files comes first: {}", lines);
    assert!(reply.trim_end().ends_with(&format!("use tresorit_search_contents or mail_search. {}", BOX_EXACT)), "{}", reply);
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "nosuchmadeupword2093" }));
    assert!(results(&reply).is_empty() && reply.contains("Nothing found here is never proof.") && reply.trim_end().ends_with(&format!("mail_search for mail. {}", BOX_EXACT)), "{}", reply);
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "ploverbank8830" }));
    assert!(reply.contains("text recognition"), "a text read by text recognition says so: {}", reply);
    let status = status_with(&mut copy, "Box");
    assert!(status.contains("Taken in: 2") || status.contains("2 files"), "{}", status);
    copy.stop();
    b.assert_untouched();
}

#[test]
fn what_lies_outside_the_folders_taken_or_on_the_box_list_is_never_taken_and_a_folder_newly_listed_is_dropped() {
    let dir = scratch("box-lists");
    let home = dir.join("home");
    let data = home.join("RustDataSearch");
    let b = box_standin(&home);
    let files = [
        (format!("{}/Supply/terms.txt", TAKE), "Made-up terms with the word redshankfold5521."),
        (format!("{}/Notes/plan.txt", TAKE), "A made-up plan with the word stonechatmere4108."),
        (format!("{}/Private/salary.txt", TAKE), "A made-up private text with the word garganeylea7734."),
        ("Other folder/outside.txt".to_string(), "A made-up text outside the folders taken: yellowhammer9055."),
    ];
    for (path, text) in &files {
        b.put_text(path, text);
    }
    b.write_catalog(json!(3), &files.iter().map(|(p, t)| (p.as_str(), readable(t, json!({})))).collect::<Vec<_>>());
    let private = format!("{}/Private", TAKE);
    let mut copy = Copy::start(&home, &settings(&[("DATASEARCH_BOX_NOT_INDEXED", &private)]));
    copy.hello();
    let log = log_with(&mut copy, "| Box | 2 newly taken in,");
    assert!(log.contains("2 kept out by the \"do not index\" list"), "the folder on the list and the folder not taken: {}", log);
    for word in ["garganeylea7734", "yellowhammer9055"] {
        let (reply, _) = copy.call("datasearch_explore", json!({ "query": word }));
        assert!(results(&reply).is_empty(), "{}: {}", word, reply);
        assert!(!on_disk(&data.join("index"), word) && !on_disk(&data.join("intake"), word), "nothing of {} is kept by the engine", word);
    }
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "redshankfold5521" }));
    assert_eq!(results(&reply), [format!("Box: {}/Supply/terms.txt", TAKE)], "{}", reply);
    assert!(reply.contains(&format!("not those on the Box \"do not index\" list ({})", private)), "the cover says what is not covered: {}", reply);
    copy.stop();
    // A second folder is put on the list: everything held of it goes at the next look.
    let listed = format!("{};{}/Supply", private, TAKE);
    let mut copy = Copy::start(&home, &settings(&[("DATASEARCH_BOX_NOT_INDEXED", &listed)]));
    copy.hello();
    log_with(&mut copy, "| Box | 0 newly taken in, 1 dropped,");
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "redshankfold5521" }));
    assert!(results(&reply).is_empty(), "{}", reply);
    assert!(!on_disk(&data.join("index"), "redshankfold5521") && !on_disk(&data.join("intake"), "redshankfold5521"), "nothing of the folder newly listed is kept by the engine");
    copy.stop();
    b.assert_untouched();
}

/// A Box file that waits is named in the status, with its reason, as for Tresorit and mail (0.2.6): places and
/// reasons, never text.
#[test]
fn the_box_files_that_wait_are_named_in_the_status_with_their_reason() {
    let dir = scratch("box-waiting-named");
    let home = dir.join("home");
    let b = box_standin(&home);
    let fine = format!("{}/Notes/fine.txt", TAKE);
    let ahead = format!("{}/Notes/ahead.txt", TAKE);
    let (ok, short) = ("A made-up text in order: the word garganeyford6604.", "A made-up text the catalog is ahead of by one: smewcroft2217.");
    b.put_text(&fine, ok);
    b.put_text(&ahead, short);
    let mut long = readable(short, json!({}));
    long["c"] = json!(short.encode_utf16().count() + 1);
    b.write_catalog(json!(3), &[(fine.as_str(), readable(ok, json!({}))), (ahead.as_str(), long)]);
    let mut copy = Copy::start(&home, &settings(&[]));
    copy.hello();
    log_with(&mut copy, "| Box | 1 newly taken in,");
    let status = status_with(&mut copy, "Waiting for the next look: 1.");
    let box_part = &status[status.find("  Box files:").unwrap()..];
    assert!(box_part.contains(&format!("      {}: the text on disk has {} characters and the catalog says {}", ahead, short.encode_utf16().count(), short.encode_utf16().count() + 1)), "{}", status);
    assert!(!status.contains("smewcroft2217"), "no text is shown: {}", status);
    copy.stop();
    b.assert_untouched();
}

/// The repair of the reader 0.2.1 can put a text right without changing its size, date or length in the catalog:
/// the engine takes in again the files the reader names in repaired.json, and only those whose text changed.
#[test]
fn a_text_the_reader_repaired_is_taken_in_again_although_its_catalog_entry_is_the_same() {
    let dir = scratch("box-repaired");
    let home = dir.join("home");
    let b = box_standin(&home);
    let copied = format!("{}/Repair/copied.txt", TAKE);
    let kept = format!("{}/Repair/kept.txt", TAKE);
    let (wrong, right) = ("A made-up text of one length, the word bramblingcove3047.", "A made-up text of one length, the word hawfinchvales5813.");
    let other = "A made-up text that the repair left as it was: wheatearholt2651.";
    assert_eq!(wrong.len(), right.len());
    b.put_text(&copied, wrong);
    b.put_text(&kept, other);
    b.write_catalog(json!(3), &[(copied.as_str(), readable(wrong, json!({}))), (kept.as_str(), readable(other, json!({})))]);
    let mut copy = Copy::start(&home, &settings(&[]));
    copy.hello();
    log_with(&mut copy, "| Box | 2 newly taken in,");
    // The repair: one text put right at the same length, the catalog as it was, and both files named for the engine.
    b.put_text(&copied, right);
    b.put_raw(&b.index.join("repaired.json"), json!({ "v": 1, "paths": [copied, kept] }).to_string().as_bytes());
    log_with(&mut copy, "| Box | 1 newly taken in,");
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "hawfinchvales5813" }));
    assert_eq!(results(&reply), [format!("Box: {}", copied)], "{}", reply);
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "bramblingcove3047" }));
    assert!(results(&reply).is_empty(), "the wrong text is gone: {}", reply);
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "wheatearholt2651" }));
    assert_eq!(results(&reply), [format!("Box: {}", kept)], "{}", reply);
    copy.stop();
    b.assert_untouched();
}

/// The counts of the reader's repair after the update (reader 0.2.1) are in its line, in the status as in the log.
/// No round is run: the reader is named by a made-up file, and the state of its round is written by the test.
#[test]
fn the_counts_of_the_readers_repair_are_in_its_line() {
    let dir = scratch("box-repair-line");
    let reader = dir.join("made-up-reader");
    std::fs::write(&reader, "not a program").unwrap();
    let home = dir.join("home");
    let b = box_standin(&home);
    let note = format!("{}/Notes/note.txt", TAKE);
    let text = "A made-up note, the word shagbarrow4426.";
    b.put_text(&note, text);
    b.write_catalog(json!(3), &[(note.as_str(), readable(text, json!({})))]);
    let state = |repair: &str, left: u64| json!({ "v": 1, "reader": "0.2.1", "when_ms": 1795000000000.0f64, "state": "done", "why": "", "files": 1, "read": 1, "to_read": 0, "wait_mains": 0, "online_only": 0, "little_text": 0, "not_read": 0, "left_out": {}, "repair": repair, "repair_read": 190, "repair_changed": 2, "repair_left": left }).to_string();
    b.put_raw(&b.index.join("state.json"), state("under way", 5).as_bytes());
    let mut copy = Copy::start(&home, &settings(&[("DATASEARCH_BOX_READER", reader.to_str().unwrap())]));
    copy.hello();
    status_with(&mut copy, "1 files in the folders taken, 1 read, the repair after the update: 190 file(s) read again so far, 2 with another text, 5 still to read again.");
    b.put_raw(&b.index.join("state.json"), state("done", 0).as_bytes());
    status_with(&mut copy, "1 files in the folders taken, 1 read, the repair after the update is done: 190 file(s) read again, 2 with another text.");
    copy.stop();
    b.assert_untouched();
}

/// The Box files the Mac's text recognition does not answer for are named in the status, the first five, with the
/// reader's reason (0.2.8): places and reasons, never text. No round is run: the state is written by the test.
#[test]
fn the_box_files_without_an_answer_are_named_in_the_status_and_do_not_hold_back_the_bar() {
    let dir = scratch("box-stuck-named");
    let home = dir.join("home");
    let b = box_standin(&home);
    let note = format!("{}/Notes/note.txt", TAKE);
    let text = "A made-up note, the word brentgoosefold7315.";
    b.put_text(&note, text);
    let stuck: Vec<String> = (1..=5).map(|i| format!("{}/Pictures/silent {}.png", TAKE, i)).collect();
    let mut entries = vec![(note.as_str(), readable(text, json!({})))];
    entries.extend(stuck.iter().map(|p| (p.as_str(), json!({ "s": 10, "m": 1795000000000.0f64, "st": "no-answer" }))));
    b.write_catalog(json!(3), &entries);
    let examples: Vec<_> = stuck.iter().map(|p| json!({ "path": p, "why": "the made-up reason of the reader" })).collect();
    b.put_raw(&b.index.join("state.json"), json!({ "v": 1, "reader": "0.2.3", "when_ms": 1795000000000.0f64, "state": "done", "why": "", "files": 8, "read": 1, "to_read": 0, "wait_mains": 0, "online_only": 0, "little_text": 0, "not_read": 7, "left_out": {}, "stuck": 7, "stuck_examples": examples }).to_string().as_bytes());
    let mut copy = Copy::start(&home, &settings(&[]));
    copy.hello();
    log_with(&mut copy, "| Box | 1 newly taken in,");
    let status = status_with(&mut copy, "The Mac's text recognition did not answer for 7 file(s), the first 5:");
    for p in &stuck {
        assert!(status.contains(&format!("      {}: the made-up reason of the reader", p)), "{}", status);
    }
    let bar = status.lines().find(|l| l.contains("Box, words:")).unwrap_or_else(|| panic!("the bar of Box: {}", status));
    assert!(bar.contains("100%"), "they hold nothing back: {}", bar);
    copy.stop();
    b.assert_untouched();
}

#[test]
fn the_same_text_in_tresorit_and_in_box_is_one_result_with_both_places_and_the_source_filter_holds() {
    let dir = scratch("box-and-tresorit");
    let home = dir.join("home");
    let t = Standin::new(&home);
    let b = box_standin(&home);
    let text = "A made-up price list that lies in both places: the word corncrakebay6610.";
    t.put_text("Company/Prices/list.txt", text);
    t.write_catalog(json!(3), &[("Company/Prices/list.txt", readable(text, json!({})))]);
    t.confirm(&[]);
    let in_box = format!("{}/Prices/list.txt", TAKE);
    b.put_text(&in_box, text);
    b.write_catalog(json!(3), &[(in_box.as_str(), readable(text, json!({})))]);
    let mut copy = Copy::start(&home, &settings(&[]));
    copy.hello();
    log_with(&mut copy, "| Box | 1 newly taken in,");
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "corncrakebay6610" }));
    assert_eq!(results(&reply).len(), 1, "{}", reply);
    assert!(reply.contains("The same text is in 2 places") && reply.contains("Tresorit: Company/Prices/list.txt") && reply.contains(&format!("Box: {}", in_box)), "{}", reply);
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "corncrakebay6610", "source": "box" }));
    assert_eq!(results(&reply), [format!("Box: {}", in_box)], "{}", reply);
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "corncrakebay6610", "source": "tresorit" }));
    assert_eq!(results(&reply), ["Tresorit: Company/Prices/list.txt"], "{}", reply);
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "corncrakebay6610", "folder": format!("{}/Prices", TAKE) }));
    assert_eq!(results(&reply), [format!("Box: {}", in_box)], "the folder filter holds for Box as well: {}", reply);
    let (reply, refused) = copy.call("datasearch_explore", json!({ "query": "corncrakebay6610", "source": "box", "sender": "someone" }));
    assert!(refused && reply.contains("the source asked for is Box"), "{}", reply);
    copy.stop();
    t.assert_untouched();
    b.assert_untouched();
}

#[test]
fn the_file_of_progress_holds_box_words_and_meaning_and_recognised_box_text_goes_through_the_model() {
    let dir = scratch("box-progress");
    let home = dir.join("home");
    let data = home.join("RustDataSearch");
    let b = box_standin(&home);
    let plain = format!("{}/Notes/plain.txt", TAKE);
    let scan = format!("{}/Scans/scan.pdf", TAKE);
    let sheet = format!("{}/Prices/sheet.xlsx", TAKE);
    let texts = [(plain.clone(), "A made-up plain note about the supply of acid."), (scan.clone(), "A made-up scan read by text recognition, about a delivery."), (sheet.clone(), "Price 12 14 16 18")];
    for (p, t) in &texts {
        b.put_text(p, t);
    }
    let note = "1 of 1 page(s) read by text recognition (OCR, Mac built-in); recognised text can contain errors";
    b.write_catalog(json!(3), &[(plain.as_str(), readable(texts[0].1, json!({}))), (scan.as_str(), readable(texts[1].1, json!({ "n": note, "pg": 1 }))), (sheet.as_str(), readable(texts[2].1, json!({})))]);
    // What the reader says of its round: five files still to read, two waiting for mains power.
    b.put_raw(&b.index.join("state.json"), br#"{"v":1,"reader":"0.2.0","when_ms":1796000000000,"state":"stopped","why":"the time of the round was up","files":10,"read":3,"to_read":5,"wait_mains":2,"online_only":0,"little_text":0,"not_read":0,"left_out":{}}"#);
    let mut copy = Copy::start(&home, &settings(&[("DATASEARCH_MEANING", "on"), ("DATASEARCH_TEST_MODEL", "stand-in-for-the-tests")]));
    copy.hello();
    log_with(&mut copy, "| Box | 3 newly taken in,");
    let read = || -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(data.join("progress.json")).unwrap_or_default()).unwrap_or(serde_json::Value::Null) };
    let mut file = serde_json::Value::Null;
    wait_until("the file of progress shows Box", 60, || {
        file = read();
        file["passes"].as_array().map(|p| p.len()) == Some(6) && file["passes"][5]["state"] == "complete"
    });
    assert_eq!(file["v"].as_u64(), Some(2), "{}", file);
    let order: Vec<(String, String)> = (0..6).map(|i| (file["passes"][i]["what"].as_str().unwrap().to_string(), file["passes"][i]["source"].as_str().unwrap().to_string())).collect();
    assert_eq!(order, [("words", "tresorit"), ("meaning", "tresorit"), ("words", "mail"), ("meaning", "mail"), ("words", "box"), ("meaning", "box")].map(|(a, b)| (a.to_string(), b.to_string())));
    let words = &file["passes"][4];
    assert_eq!((words["done"].as_u64(), words["of"].as_u64(), words["unit"].as_str(), words["state"].as_str()), (Some(3), Some(10), Some("files"), Some("under way")), "what the reader has still to read counts in the Box words: {}", words);
    let meaning = &file["passes"][5];
    assert_eq!((meaning["done"].as_u64(), meaning["of"].as_u64()), (Some(2), Some(2)), "the plain note and the recognised scan go through the model, the spreadsheet does not: {}", meaning);
    let rows = rows_in(&data, "stand-in-for-the-tests").unwrap_or_default();
    assert!(rows.contains_key(&number_of(texts[1].1)), "the recognised Box text has its rows of meaning");
    let status = copy.status();
    assert!(status.contains("Box files: taken in as of") && status.contains("Box, words:") && status.contains("Box, meaning:"), "{}", status);
    copy.stop();
    b.assert_untouched();
}

/// The settings with "Box folders to take" as given and a made-up Box Drive's folder at `root`: no round of the
/// reader, each test writes what a reader would have written.
fn settings_with<'a>(folders: &'a str, root: &'a str, extra: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut s = vec![("DATASEARCH_BOX_FOLDERS", folders), ("DATASEARCH_BOX_ROOT", root), ("DATASEARCH_TEST_NO_BOX_ROUNDS", "for-the-tests-only"), ("DATASEARCH_LOOK_MS", "300")];
    s.extend_from_slice(extra);
    s
}

/// Made-up files across all of a made-up Box Drive: in a folder, in another folder, at its very top, and in a
/// folder that some tests put on the list not to index.
const ALL: [(&str, &str); 4] = [
    ("Shared Library/Notes/plan.txt", "A made-up plan with the word godwitmarsh4417."),
    ("Projects/Kiln/report.txt", "A made-up report with the word ouzelridge8823."),
    ("top-note.txt", "A made-up file at the top of Box Drive: wagtailheath5096."),
    ("Projects/Private/pay.txt", "A made-up private text: shrikewold3362."),
];

/// A made-up Box Drive's folder (empty: the stand-in stands for what the reader writes) and the reader's catalog
/// of the files given.
fn all_of_box(dir: &std::path::Path, home: &std::path::Path, files: &[(&str, &str)]) -> (std::path::PathBuf, Standin) {
    let root = dir.join("Box-Box");
    std::fs::create_dir_all(&root).unwrap();
    let b = box_standin(home);
    for (path, text) in files {
        b.put_text(path, text);
    }
    b.write_catalog(json!(3), &files.iter().map(|(p, t)| (*p, readable(t, json!({})))).collect::<Vec<_>>());
    (root, b)
}

/// Every line of the engine's access log so far.
fn log_of(data: &std::path::Path) -> String {
    let mut out = String::new();
    if let Ok(entries) = std::fs::read_dir(data.join("log")) {
        for e in entries.flatten() {
            out.push_str(&std::fs::read_to_string(e.path()).unwrap_or_default());
        }
    }
    out
}

fn word_of(text: &str) -> &str {
    text.trim_end_matches('.').rsplit(' ').next().unwrap()
}

#[test]
fn an_empty_box_setting_takes_in_all_of_box_drive_files_at_its_top_included() {
    let dir = scratch("box-all");
    let home = dir.join("home");
    let (root, b) = all_of_box(&dir, &home, &ALL);
    let root = root.to_str().unwrap();
    // Empty, as the Claude app hands it over when it holds no value, and as an unfilled field of the installer.
    for (i, empty) in ["", "${user_config.box_folders}"].into_iter().enumerate() {
        let mut copy = Copy::start(&home, &settings_with(empty, root, &[]));
        copy.hello();
        if i == 0 {
            let log = log_with(&mut copy, "| Box | 4 newly taken in,");
            assert!(log.contains("0 kept out"), "{}", log);
        }
        for (path, text) in ALL {
            let (reply, _) = copy.call("datasearch_explore", json!({ "query": word_of(text) }));
            assert_eq!(results(&reply), [format!("Box: {}", path)], "{}", reply);
            assert!(reply.contains("All of Box Drive is covered"), "the cover says so: {}", reply);
        }
        let status = status_with(&mut copy, "all of Box Drive");
        assert!(status.contains("Taken in: 4"), "{}", status);
        copy.stop();
    }
    b.assert_untouched();
}

#[test]
fn the_box_list_not_to_index_holds_when_all_of_box_drive_is_taken() {
    let dir = scratch("box-all-list");
    let home = dir.join("home");
    let data = home.join("RustDataSearch");
    let (root, b) = all_of_box(&dir, &home, &ALL);
    let root = root.to_str().unwrap();
    let mut copy = Copy::start(&home, &settings_with("", root, &[("DATASEARCH_BOX_NOT_INDEXED", "Projects/Private")]));
    copy.hello();
    let log = log_with(&mut copy, "| Box | 3 newly taken in,");
    assert!(log.contains("1 kept out by the \"do not index\" list"), "{}", log);
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "shrikewold3362" }));
    assert!(results(&reply).is_empty(), "{}", reply);
    assert!(reply.contains("not those on the Box \"do not index\" list (Projects/Private)"), "{}", reply);
    assert!(!on_disk(&data.join("index"), "shrikewold3362") && !on_disk(&data.join("intake"), "shrikewold3362"), "nothing of the folder on the list is kept by the engine");
    copy.stop();
    // A folder newly put on the list: everything held of it goes at the next look, the rest stays.
    let mut copy = Copy::start(&home, &settings_with("", root, &[("DATASEARCH_BOX_NOT_INDEXED", "Projects/Private; Shared Library")]));
    copy.hello();
    log_with(&mut copy, "| Box | 0 newly taken in, 1 dropped,");
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "godwitmarsh4417" }));
    assert!(results(&reply).is_empty(), "{}", reply);
    for word in ["ouzelridge8823", "wagtailheath5096"] {
        let (reply, _) = copy.call("datasearch_explore", json!({ "query": word }));
        assert_eq!(results(&reply).len(), 1, "{}", reply);
    }
    copy.stop();
    b.assert_untouched();
}

#[test]
fn none_in_any_capitals_reads_nothing_of_box_lets_go_what_was_held_and_removes_the_readers_copies() {
    let dir = scratch("box-all-none");
    let home = dir.join("home");
    let (root, b) = all_of_box(&dir, &home, &ALL);
    let root = root.to_str().unwrap();
    let mut copy = Copy::start(&home, &settings_with("", root, &[]));
    copy.hello();
    log_with(&mut copy, "| Box | 4 newly taken in,");
    copy.stop();
    // A newcomer meanwhile, and then "NONE": nothing is taken in, and everything held of Box leaves the engine.
    let mut files = ALL.to_vec();
    files.push(("Projects/Kiln/later.txt", "A made-up newcomer: whinchatdale7140."));
    b.put_text(files[4].0, files[4].1);
    b.write_catalog(json!(3), &files.iter().map(|(p, t)| (*p, readable(t, json!({})))).collect::<Vec<_>>());
    let mut copy = Copy::start(&home, &settings_with("NONE", root, &[]));
    copy.hello();
    log_with(&mut copy, "| Box | 0 newly taken in, 4 dropped,");
    for (_, text) in &files {
        let (reply, _) = copy.call("datasearch_explore", json!({ "query": word_of(text) }));
        assert!(results(&reply).is_empty(), "{}", reply);
    }
    // The reader's own copies of the texts, in its folder in the engine's folder, go as well (0.2.4): with "none"
    // the engine keeps nothing of Box. (The stand-in for that folder is therefore not left as the test wrote it.)
    log_with(&mut copy, "| Box | the reader's copies of the texts were removed from the engine's folder");
    status_with(&mut copy, "Box files: not taken in. The setting \"Box folders to take\" says \"none\".");
    copy.stop();
    let data = home.join("RustDataSearch");
    assert!(std::fs::symlink_metadata(data.join("box")).is_err(), "the reader's folder in the engine's folder is removed");
    for (_, text) in &files {
        assert!(!on_disk(&data.join("intake"), word_of(text)), "nothing of {} is kept in the engine's records", word_of(text));
    }
}

/// With "none", the reader's copies go only once the record saying that nothing of Box is held has really been
/// saved (0.2.5). Removed before that, the next look would find files in the old record and no catalog, and would
/// never let them go. The saving is made to fail by a folder where the engine writes the record first, which holds
/// on every computer, also for a user who may write anywhere.
#[test]
fn none_keeps_the_readers_copies_until_the_record_of_box_is_saved() {
    let dir = scratch("box-none-not-saved");
    let home = dir.join("home");
    let data = home.join("RustDataSearch");
    let t = Standin::new(&home);
    let b = box_standin(&home);
    // The same text in both places, so that the word index still holds it when Box lets it go.
    let text = "A made-up price list that lies in both places: the word dunlinmarsh9052.";
    t.put_text("Company/Prices/list.txt", text);
    t.write_catalog(json!(3), &[("Company/Prices/list.txt", readable(text, json!({})))]);
    t.confirm(&[]);
    let in_box = format!("{}/Prices/boxed-list.txt", TAKE);
    b.put_text(&in_box, text);
    b.write_catalog(json!(3), &[(in_box.as_str(), readable(text, json!({})))]);
    let mut first = Copy::start(&home, &settings(&[]));
    first.hello();
    log_with(&mut first, "| Box | 1 newly taken in,");
    // The second copy, with "none", takes over the work only when the first is gone: the folder is there by then.
    let mut none = settings(&[]);
    none[0].1 = "none";
    let mut second = Copy::start(&home, &none);
    second.hello();
    let in_the_way = data.join("intake").join(format!("box.json.{}.tmp", second.pid()));
    std::fs::create_dir(&in_the_way).unwrap();
    first.stop();
    log_with(&mut second, "| Box | 0 newly taken in, 1 dropped,");
    log_with(&mut second, "| Box | the reader's copies of the texts are kept for now: the engine's record of Box could not be saved");
    assert!(data.join("box").join("catalog.json").exists(), "the reader's catalog is still there");
    // Once the record can be saved, the file is let go for good, and then the copies go.
    std::fs::remove_dir(&in_the_way).unwrap();
    log_with(&mut second, "| Box | the reader's copies of the texts were removed from the engine's folder");
    assert!(std::fs::symlink_metadata(data.join("box")).is_err(), "the reader's folder in the engine's folder is removed");
    assert!(!on_disk(&data.join("intake"), "boxed-list"), "the saved record names nothing of Box");
    let (reply, _) = second.call("datasearch_explore", json!({ "query": "dunlinmarsh9052" }));
    assert_eq!(results(&reply), ["Tresorit: Company/Prices/list.txt"], "{}", reply);
    second.stop();
    t.assert_untouched();
}

#[test]
fn named_box_folders_take_only_those_folders_and_what_lies_elsewhere_is_let_go() {
    let dir = scratch("box-all-named");
    let home = dir.join("home");
    let (root, b) = all_of_box(&dir, &home, &ALL);
    let root = root.to_str().unwrap();
    let mut copy = Copy::start(&home, &settings_with("", root, &[]));
    copy.hello();
    log_with(&mut copy, "| Box | 4 newly taken in,");
    copy.stop();
    let mut copy = Copy::start(&home, &settings_with("Shared Library; Projects/Kiln", root, &[]));
    copy.hello();
    log_with(&mut copy, "| Box | 0 newly taken in, 2 dropped,");
    for (path, text) in ALL {
        let (reply, _) = copy.call("datasearch_explore", json!({ "query": word_of(text) }));
        let named = path.starts_with("Shared Library/") || path.starts_with("Projects/Kiln/");
        assert_eq!(results(&reply).len(), named as usize, "{}: {}", path, reply);
        if named {
            assert!(reply.contains("Only the folders named in the settings are covered (Shared Library; Projects/Kiln)"), "{}", reply);
        }
    }
    copy.stop();
    b.assert_untouched();
}

/// The update from a version where only some folders were taken (or the setting was left empty and waited): what
/// is held is neither dropped nor taken in again, and the rest of Box Drive is taken in.
#[test]
fn after_an_update_to_an_empty_setting_what_was_held_is_kept_and_the_rest_of_box_drive_is_taken_in() {
    let dir = scratch("box-all-update");
    let home = dir.join("home");
    let (root, b) = all_of_box(&dir, &home, &ALL);
    let root = root.to_str().unwrap();
    let mut copy = Copy::start(&home, &settings_with("Shared Library", root, &[]));
    copy.hello();
    log_with(&mut copy, "| Box | 1 newly taken in,");
    copy.stop();
    let mut copy = Copy::start(&home, &settings_with("", root, &[]));
    copy.hello();
    let log = log_with(&mut copy, "| Box | 3 newly taken in, 0 dropped,");
    assert!(log.contains("3 new text(s)"), "{}", log);
    for (path, text) in ALL {
        let (reply, _) = copy.call("datasearch_explore", json!({ "query": word_of(text) }));
        assert_eq!(results(&reply), [format!("Box: {}", path)], "{}", reply);
    }
    copy.stop();
    b.assert_untouched();
}

#[test]
fn with_box_drive_missing_nothing_is_read_and_nothing_held_is_lost() {
    // A Mac without Box Drive: nothing of Box comes into play, and the status says why.
    let dir = scratch("box-all-missing");
    let fresh = dir.join("fresh");
    let missing = dir.join("no-Box-Box");
    let mut copy = Copy::start(&fresh, &settings_with("", missing.to_str().unwrap(), &[]));
    copy.hello();
    let status = status_with(&mut copy, "Box Drive was not found on this Mac");
    assert!(status.contains("Box files: not taken in."), "{}", status);
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "anything" }));
    assert!(!reply.contains("Box"), "no word of Box in the cover where Box is not in play: {}", reply);
    copy.stop();
    assert!(!log_of(&fresh.join("RustDataSearch")).contains("| Box |"), "{}", log_of(&fresh.join("RustDataSearch")));

    // Box Drive was there and goes: what is held stays and is still found, and the status and the cover say so.
    let home = dir.join("home");
    let (root, b) = all_of_box(&dir, &home, &ALL);
    let mut copy = Copy::start(&home, &settings_with("", root.to_str().unwrap(), &[]));
    copy.hello();
    log_with(&mut copy, "| Box | 4 newly taken in,");
    copy.stop();
    std::fs::remove_dir(&root).unwrap();
    let mut copy = Copy::start(&home, &settings_with("", root.to_str().unwrap(), &[]));
    copy.hello();
    let status = status_with(&mut copy, "BOX DRIVE NOT FOUND");
    assert!(status.contains("Taken in: 4"), "{}", status);
    for (path, text) in ALL {
        let (reply, _) = copy.call("datasearch_explore", json!({ "query": word_of(text) }));
        assert_eq!(results(&reply), [format!("Box: {}", path)], "{}", reply);
        assert!(reply.contains("Box Drive was not found on this Mac"), "{}", reply);
    }
    copy.stop();
    let log = log_of(&home.join("RustDataSearch"));
    assert!(!log.contains("4 dropped") && log.matches("| Box | 4 newly taken in,").count() == 1, "nothing held is dropped, nor taken in again: {}", log);
    b.assert_untouched();
}

/// Every file under a folder with its size, its date and its bytes: to see that nothing there was changed.
fn snapshot(root: &std::path::Path) -> Vec<(String, u64, std::time::SystemTime, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                stack.push(path.clone());
            }
            let bytes = if meta.is_file() { std::fs::read(&path).unwrap() } else { Vec::new() };
            out.push((path.strip_prefix(root).unwrap().display().to_string(), meta.len(), meta.modified().unwrap(), bytes));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[test]
fn the_real_reader_reads_a_made_up_box_drive_in_the_background_and_changes_nothing_there() {
    // The Mac only: the reader of Box files is made with Apple's tools. Elsewhere the test says so and ends.
    if !cfg!(target_os = "macos") {
        eprintln!("LEFT OUT: the reader of Box files runs on the Mac only.");
        return;
    }
    let dir = scratch("box-real-reader");
    let home = dir.join("home");
    let root = dir.join("Box-Box");
    let take = root.join(TAKE);
    std::fs::create_dir_all(take.join("Notes")).unwrap();
    std::fs::create_dir_all(take.join("Scans")).unwrap();
    std::fs::create_dir_all(take.join("Kept out")).unwrap();
    std::fs::create_dir_all(root.join("Elsewhere")).unwrap();
    std::fs::write(take.join("Notes/supply.txt"), "A made-up note on the supply of drums: curlewfen6624.").unwrap();
    std::fs::copy(project().join("src/self-check-scan.png"), take.join("Scans/scan.png")).unwrap();
    std::fs::write(take.join("Kept out/secret.txt"), "A made-up secret that must not be taken: dunlinmoor3391.").unwrap();
    std::fs::write(root.join("Elsewhere/outside.txt"), "A made-up file outside the folders taken: turnstoneshoal5508.").unwrap();
    let before = snapshot(&root);
    let kept_out = format!("{}/Kept out", TAKE);
    let mut copy = Copy::start(&home, &[("DATASEARCH_BOX_ROOT", root.to_str().unwrap()), ("DATASEARCH_BOX_FOLDERS", TAKE), ("DATASEARCH_BOX_NOT_INDEXED", kept_out.as_str()), ("DATASEARCH_LOOK_MS", "300")]);
    copy.hello();
    let log = log_with(&mut copy, "| Box | 2 files in the folders taken, 2 read");
    assert!(!log.contains("dunlinmoor3391") && !log.contains("turnstoneshoal5508"), "{}", log);
    log_with(&mut copy, "| Box | 2 newly taken in,");
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "curlewfen6624" }));
    assert_eq!(results(&reply), [format!("Box: {}/Notes/supply.txt", TAKE)], "{}", reply);
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "sandpiper" }));
    assert_eq!(results(&reply), [format!("Box: {}/Scans/scan.png", TAKE)], "the scan was read by text recognition: {}", reply);
    assert!(reply.contains("text recognition"), "{}", reply);
    for word in ["dunlinmoor3391", "turnstoneshoal5508"] {
        let (reply, _) = copy.call("datasearch_explore", json!({ "query": word }));
        assert!(results(&reply).is_empty(), "what is kept out or outside the folders taken is never found: {}", reply);
    }
    let status = status_with(&mut copy, "The reader of Box files 0.2.3, last round");
    assert!(status.contains("Box files: taken in as of"), "{}", status);
    copy.stop();
    assert!(before == snapshot(&root), "the reader and the engine changed nothing in the made-up Box Drive");
    // What the reader keeps of what it read lies in the engine's folder only, and holds nothing of what was kept out.
    let theirs = home.join("RustDataSearch").join("box");
    let catalog = std::fs::read_to_string(theirs.join("catalog.json")).unwrap();
    assert!(!catalog.contains("Kept out") && !catalog.contains("Elsewhere"), "{}", catalog);
}

/// Signed out, Box Drive can show its folder with nothing in it: what is held of Box stays and is still found, and the
/// status and the cover of a search say so (0.2.8). Two files only: fewer than the engine's own hold-over looks at.
#[test]
fn a_box_drive_that_shows_no_file_loses_nothing_that_is_held_and_the_status_says_so() {
    if !cfg!(target_os = "macos") {
        eprintln!("LEFT OUT: the reader of Box files runs on the Mac only.");
        return;
    }
    let dir = scratch("box-shows-nothing");
    let home = dir.join("home");
    let root = dir.join("Box-Box");
    std::fs::create_dir_all(root.join("Notes")).unwrap();
    let files = [("Notes/supply.txt", "A made-up note on the supply of drums: gadwallbrook4471."), ("top.txt", "A made-up file at the top: scoterledge9026.")];
    for (path, text) in files {
        std::fs::write(root.join(path), text).unwrap();
    }
    let mut copy = Copy::start(&home, &[("DATASEARCH_BOX_ROOT", root.to_str().unwrap()), ("DATASEARCH_BOX_FOLDERS", ""), ("DATASEARCH_LOOK_MS", "300"), ("DATASEARCH_BOX_EVERY_MS", "500"), ("DATASEARCH_HOLD_OVER_MS", "1")]);
    copy.hello();
    log_with(&mut copy, "| Box | 2 newly taken in,");
    std::fs::rename(root.join("Notes"), dir.join("Notes aside")).unwrap();
    std::fs::rename(root.join("top.txt"), dir.join("top aside.txt")).unwrap();
    let log = log_with(&mut copy, "| Box | not read: Box Drive's folder is there but shows no file in the folders taken");
    assert!(!log.contains("2 dropped"), "{}", log);
    let status = status_with(&mut copy, "BOX DRIVE SHOWS NO FILE.");
    assert!(status.contains("What was taken in before is kept and still searched, until ") && status.contains("Taken in: 2"), "{}", status);
    for (path, text) in files {
        let (reply, _) = copy.call("datasearch_explore", json!({ "query": word_of(text) }));
        assert_eq!(results(&reply), [format!("Box: {}", path)], "{}", reply);
        assert!(reply.contains("Box Drive's folder is there but shows no file"), "the cover says so: {}", reply);
    }
    // The files are back: nothing was lost, and nothing is said of it any more.
    std::fs::rename(dir.join("Notes aside"), root.join("Notes")).unwrap();
    std::fs::rename(dir.join("top aside.txt"), root.join("top.txt")).unwrap();
    wait_until("the reader sees the files again", 30, || !copy.status().contains("BOX DRIVE SHOWS NO FILE."));
    assert!(copy.status().contains("Taken in: 2"));
    copy.stop();
    let log = log_of(&home.join("RustDataSearch"));
    assert!(!log.contains("2 dropped") && log.matches("| Box | 2 newly taken in,").count() == 1, "nothing was let go, nor taken in again: {}", log);
}

#[test]
fn the_real_reader_reads_all_of_a_made_up_box_drive_when_the_setting_is_empty() {
    if !cfg!(target_os = "macos") {
        eprintln!("LEFT OUT: the reader of Box files runs on the Mac only.");
        return;
    }
    let dir = scratch("box-real-reader-all");
    let home = dir.join("home");
    let root = dir.join("Box-Box");
    std::fs::create_dir_all(root.join("Shared Library/Notes")).unwrap();
    std::fs::create_dir_all(root.join("Elsewhere/Kept out")).unwrap();
    std::fs::write(root.join("Shared Library/Notes/supply.txt"), "A made-up note on the supply of drums: curlewfen6624.").unwrap();
    std::fs::write(root.join("Elsewhere/outside.txt"), "A made-up file in another folder: turnstoneshoal5508.").unwrap();
    std::fs::write(root.join("top.txt"), "A made-up file at the top of Box Drive: dotterelhaugh7713.").unwrap();
    std::fs::write(root.join("Elsewhere/Kept out/secret.txt"), "A made-up secret that must not be taken: dunlinmoor3391.").unwrap();
    let before = snapshot(&root);
    let mut copy = Copy::start(&home, &[("DATASEARCH_BOX_ROOT", root.to_str().unwrap()), ("DATASEARCH_BOX_FOLDERS", ""), ("DATASEARCH_BOX_NOT_INDEXED", "Elsewhere/Kept out"), ("DATASEARCH_LOOK_MS", "300")]);
    copy.hello();
    log_with(&mut copy, "| Box | 3 files in the folders taken, 3 read");
    log_with(&mut copy, "| Box | 3 newly taken in,");
    for (word, path) in [("curlewfen6624", "Shared Library/Notes/supply.txt"), ("turnstoneshoal5508", "Elsewhere/outside.txt"), ("dotterelhaugh7713", "top.txt")] {
        let (reply, _) = copy.call("datasearch_explore", json!({ "query": word }));
        assert_eq!(results(&reply), [format!("Box: {}", path)], "{}", reply);
    }
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "dunlinmoor3391" }));
    assert!(results(&reply).is_empty(), "{}", reply);
    copy.stop();
    assert!(before == snapshot(&root), "the reader and the engine changed nothing in the made-up Box Drive");
    let catalog = std::fs::read_to_string(home.join("RustDataSearch").join("box").join("catalog.json")).unwrap();
    assert!(!catalog.contains("Kept out") && !catalog.contains("./"), "{}", catalog);
}
