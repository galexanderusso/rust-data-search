// Suite 6: a text is known by its fingerprint. A renamed folder, a moved message or a connector rebuilding its
// index must not be read as "all deleted" and must not cost the engine the same work again; and texts that are
// the same in their words, with other spacing, punctuation or capitals, are one result with all their places.
mod common;
use common::*;
use serde_json::{json, Value};
use std::path::Path;

const LOOK: (&str, &str) = ("DATASEARCH_LOOK_MS", "150");
const BEAT: (&str, &str) = ("DATASEARCH_LOCK_BEAT_MS", "100");

fn start(home: &Path, more: &[(&str, &str)]) -> Copy {
    let mut settings = vec![LOOK, BEAT];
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

/// Twenty-four made-up documents in two folders, each with a word of its own.
fn library(folder_a: &str, folder_b: &str) -> Vec<(String, String)> {
    (0..24).map(|i| (format!("{}/note {:02}.txt", if i < 12 { folder_a } else { folder_b }, i), format!("Note number {} of the made-up library, about the bird wren{:02} and nothing else.", i, i))).collect()
}

fn write(s: &Standin, docs: &[(String, String)]) {
    let borrowed: Vec<(&str, &str)> = docs.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    s.documents(&borrowed);
}

fn intake_lines(log: &str) -> Vec<&str> {
    log.lines().filter(|l| l.contains("| INTAKE   | Tresorit Files |")).collect()
}

#[test]
fn a_renamed_folder_is_followed_and_no_text_is_put_in_a_second_time() {
    let dir = scratch("fp-rename");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let before = library("Alder Works UK/Projects", "Alder Works UK/Archive");
    write(&s, &before);
    s.confirm(&[]);
    let mut copy = start(&home, &[]);
    status_with(&mut copy, "Taken in: 24 (");
    log_with(&mut copy, "| 24 newly taken in, 0 dropped, 0 kept out by the \"do not index\" list, 0 waiting for the next look; 24 readable in Tresorit Files; 24 new text(s)");

    // Both folders are renamed in Tresorit: every path changes, no text does. Tresorit Files reads the documents
    // again under their new names and forgets the old names.
    let after = library("Alder Works UK/Projekte 2026", "Alder Works UK/Arquivo");
    for (path, _) in &before {
        s.remove(&s.text_file(path));
        s.remove(&s.text_file(path).with_extension("fold"));
    }
    write(&s, &after);
    let log = log_with(&mut copy, "| 24 newly taken in, 24 dropped, 0 kept out by the \"do not index\" list, 0 waiting for the next look; 24 readable in Tresorit Files; 0 new text(s)");
    assert!(!log.contains("held over"), "a rename is not mistaken for a connector rebuilding its index:\n{}", log);
    let status = copy.status();
    assert!(status.contains("Taken in: 24 (") && status.contains("Texts held in the word index: 24"), "{}", status);
    assert!(!status.contains("Held over"), "{}", status);
    assert_eq!(results(&ask(&mut copy, json!({ "query": "wren07" }))), ["Tresorit: Alder Works UK/Projekte 2026/note 07.txt"]);
    assert_eq!(results(&ask(&mut copy, json!({ "query": "wren20", "folder": "Alder Works UK/Arquivo" }))), ["Tresorit: Alder Works UK/Arquivo/note 20.txt"]);
    assert!(results(&ask(&mut copy, json!({ "query": "wren07", "folder": "Alder Works UK/Projects" }))).is_empty());
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn a_connector_rebuilding_its_index_is_not_read_as_all_deleted_and_costs_no_work_again() {
    let dir = scratch("fp-rebuild");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let docs = library("Alder Works UK/Projects", "Birch Labs/Notes");
    write(&s, &docs);
    s.confirm(&[]);
    // Held over for twenty seconds after the source last grew: long enough for a test on a busy computer.
    let mut copy = start(&home, &[("DATASEARCH_HOLD_OVER_MS", "20000")]);
    status_with(&mut copy, "Taken in: 24 (");

    // Tresorit Files starts to build its index again: its catalog is empty for a while. (The text files stay
    // where they are in this stand-in; the engine does not look at them while nothing has changed.)
    s.write_catalog(json!(3), &[]);
    let status = status_with(&mut copy, "Held over: 24 document(s) that Tresorit Files no longer lists.");
    assert!(status.contains("Readable documents in Tresorit Files: 0. Taken in: 24 ("), "{}", status);
    assert!(status.contains("Texts held in the word index: 24"), "{}", status);
    let reply = ask(&mut copy, json!({ "query": "wren05" }));
    assert_eq!(results(&reply), ["Tresorit: Alder Works UK/Projects/note 05.txt"], "what is held over stays searchable");
    assert!(reply.contains("24 of 0 readable documents taken in, 24 of them held over although Tresorit Files no longer lists them (it appears to be rebuilding its index)"), "the reply says so in its cover: {}", reply);
    log_with(&mut copy, "| 0 newly taken in, 0 dropped, 0 kept out by the \"do not index\" list, 0 waiting for the next look; 0 readable in Tresorit Files; 0 new text(s); 24 held over although Tresorit Files no longer lists them");

    // The catalog fills again, half first and then all of it, each entry as it was before.
    let entries: Vec<(&str, Value)> = docs.iter().map(|(p, t)| (p.as_str(), readable(t, json!({})))).collect();
    s.write_catalog(json!(3), &entries[..12]);
    status_with(&mut copy, "Held over: 12 document(s)");
    s.write_catalog(json!(3), &entries);
    let status = status_with(&mut copy, "Readable documents in Tresorit Files: 24. Taken in: 24 (");
    assert!(!status.contains("Held over"), "{}", status);
    // Not one document was read again, and not one text was put into the index again.
    let log = log_with(&mut copy, "24 readable in Tresorit Files; 0 new text(s)");
    let lines = intake_lines(&log);
    assert_eq!(lines.iter().filter(|l| !l.contains(" 0 newly taken in,")).count(), 1, "only the first look took anything in:\n{}", lines.join("\n"));
    assert!(lines.iter().all(|l| l.contains(", 0 dropped,")), "nothing was dropped at any look:\n{}", lines.join("\n"));

    // While documents are held over, a folder goes on the "do not index" list: what lies in it is dropped at once.
    s.write_catalog(json!(3), &[]);
    status_with(&mut copy, "Held over: 24 document(s)");
    s.confirm(&["birch labs/notes"]);
    let status = status_with(&mut copy, "Held over: 12 document(s)");
    assert!(status.contains("Taken in: 12 (") && status.contains("Texts held in the word index: 12"), "{}", status);
    assert!(results(&ask(&mut copy, json!({ "query": "wren20" }))).is_empty(), "nothing on the list is held over");
    assert_eq!(results(&ask(&mut copy, json!({ "query": "wren05" }))).len(), 1);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn what_stays_away_is_let_go_when_the_time_is_over_and_a_few_documents_gone_are_dropped_at_once() {
    let dir = scratch("fp-gone");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let docs = library("Alder Works UK/Projects", "Birch Labs/Notes");
    write(&s, &docs);
    s.confirm(&[]);
    let mut copy = start(&home, &[("DATASEARCH_HOLD_OVER_MS", "1200")]);
    status_with(&mut copy, "Taken in: 24 (");

    // One document is deleted in Tresorit: that is no rebuilding. It is dropped at the next look.
    let entries: Vec<(&str, Value)> = docs.iter().map(|(p, t)| (p.as_str(), readable(t, json!({})))).collect();
    s.write_catalog(json!(3), &entries[1..]);
    let status = status_with(&mut copy, "Taken in: 23 (");
    assert!(!status.contains("Held over"), "{}", status);
    assert!(results(&ask(&mut copy, json!({ "query": "wren00" }))).is_empty());

    // Twenty-one of the twenty-three are deleted in Tresorit, and they do not come back. They are held over for
    // the time set, and then let go, with their texts.
    s.write_catalog(json!(3), &entries[22..]);
    log_with(&mut copy, "21 held over although Tresorit Files no longer lists them");
    let status = status_with(&mut copy, "Taken in: 2 (");
    assert!(!status.contains("Held over") && status.contains("Texts held in the word index: 2"), "{}", status);
    log_with(&mut copy, "| 0 newly taken in, 21 dropped, 0 kept out");
    assert!(results(&ask(&mut copy, json!({ "query": "wren05" }))).is_empty());
    assert_eq!(results(&ask(&mut copy, json!({ "query": "wren23" }))).len(), 1);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn mail_files_rebuilding_its_index_is_not_read_as_all_mail_deleted() {
    let dir = scratch("fp-mail");
    let home = dir.join("home");
    let s = MailStandin::new(&home);
    let post = |s: &MailStandin, upto: i64| {
        for id in 0..upto {
            s.message(2000 + id, &mail_stamp(1791028800 + id * 60, 7), "ok", &format!("Note {}", id), &format!("A made-up message about the bird finch{:02} and nothing else.", id), &[]);
        }
    };
    post(&s, 22);
    let mut copy = start(&home, &[("DATASEARCH_HOLD_OVER_MS", "20000"), ("DATASEARCH_MAIL_WITHOUT_TABLE", "for-the-tests-only")]);
    status_with(&mut copy, "Taken in: 22, with 0 attachment(s)");
    // Mail Files empties its index and reads every message again, under the same numbers.
    s.run("DELETE FROM texts; DELETE FROM docs; DELETE FROM filetexts; DELETE FROM files;");
    let status = status_with(&mut copy, "Held over: 22 message(s) that Mail Files no longer lists.");
    assert!(status.contains("Texts held in the word index: 22"), "{}", status);
    // Held over, and shown to no search: Mail's own numbers may have changed under them ("keep, and do
    // not show"). Until 0.1.17 they were shown.
    assert!(results(&ask(&mut copy, json!({ "query": "finch09" }))).is_empty(), "a message held over is shown to no search");
    post(&s, 10);
    status_with(&mut copy, "Held over: 12 message(s)");
    assert_eq!(results(&ask(&mut copy, json!({ "query": "finch09" }))), ["Mail: #2009 \"Note 9\""], "listed again, it is shown again");
    assert!(results(&ask(&mut copy, json!({ "query": "finch15" }))).is_empty(), "still held over");
    post(&s, 22);
    let status = status_with(&mut copy, "Readable messages in Mail Files: 22. Taken in: 22, with 0 attachment(s)");
    assert!(!status.contains("Held over"), "{}", status);
    assert_eq!(results(&ask(&mut copy, json!({ "query": "finch15" }))), ["Mail: #2015 \"Note 15\""]);
    let log = log_with(&mut copy, "22 readable in Mail Files; 0 new text(s)");
    let lines: Vec<&str> = log.lines().filter(|l| l.contains("| INTAKE   | Mail Files |")).collect();
    assert_eq!(lines.iter().filter(|l| !l.contains(" 0 newly taken in,")).count(), 1, "only the first look took anything in:\n{}", lines.join("\n"));
    assert!(lines.iter().all(|l| l.contains(", 0 dropped,")), "{}", lines.join("\n"));
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn texts_that_differ_only_in_spacing_punctuation_and_capitals_are_one_result_with_all_their_places() {
    let dir = scratch("fp-words");
    let home = dir.join("home");
    let t = Standin::new(&home);
    let as_read_by_tresorit = "Laboratory report for batch 4711: moisture and particle size stayed within the agreed limits.\nSigned by the quality manager of Birch Labs.";
    let saved_again = "LABORATORY REPORT FOR BATCH 4711\n\nMoisture and particle size stayed within the agreed limits. Signed by the quality manager, of Birch Labs";
    let another_batch = "Laboratory report for batch 4712: moisture and particle size stayed within the agreed limits.\nSigned by the quality manager of Birch Labs.";
    let as_read_by_mail = "Laboratory report for batch 4711:  moisture and particle size stayed within the agreed limits.  Signed by the quality manager of Birch Labs.";
    t.documents(&[("Birch Labs/Reports/report 4711.pdf", as_read_by_tresorit), ("Birch Labs/Reports/old/REPORT 4711 (copy).txt", saved_again), ("Birch Labs/Reports/report 4712.pdf", another_batch)]);
    t.confirm(&[]);
    let m = MailStandin::new(&home);
    m.message(3001, &mail_stamp(1789041600, 7), "ok", "The report", "Attached, as promised.", &[("report 4711.pdf", "read", as_read_by_mail)]);
    let mut copy = start(&home, &[("DATASEARCH_MAIL_WITHOUT_TABLE", "for-the-tests-only")]);
    status_with(&mut copy, "Mail: taken in as of");
    let status = status_with(&mut copy, "Taken in: 3 (");
    assert!(status.contains("Texts held in the word index: 5"), "three documents, a message and its attachment: no two are the same sign for sign: {}", status);

    let reply = ask(&mut copy, json!({ "query": "moisture \"particle size\"" }));
    assert!(reply.starts_with("2 results for"), "the three copies of one report are one result, the other batch is another: {}", reply);
    let all = results(&reply);
    assert_eq!(all.len(), 2);
    assert!(all.contains(&"Tresorit: Birch Labs/Reports/report 4712.pdf".to_string()), "{:?}", all);
    let first = all.iter().find(|p| !p.contains("4712")).unwrap();
    let r = result_lines(&reply, first);
    let places: String = r.join("\n");
    assert!(places.contains("The same text is in 3 places. Also at:"), "{}", places);
    for place in ["Birch Labs/Reports/report 4711.pdf", "Birch Labs/Reports/old/REPORT 4711 (copy).txt", "Mail: #3001 \"The report\", attachment \"report 4711.pdf\""] {
        assert!(places.contains(place), "{} in:\n{}", place, places);
    }
    assert_eq!(places.matches("; the same words, with other spacing, punctuation or capitals)").count(), 2, "the two places whose text is not the same sign for sign say so:\n{}", places);
    // With a filter, only the places that meet it are shown, and the result stays one.
    let reply = ask(&mut copy, json!({ "query": "moisture 4711", "source": "mail" }));
    assert_eq!(results(&reply), ["Mail: #3001 \"The report\", attachment \"report 4711.pdf\""], "{}", reply);
    let reply = ask(&mut copy, json!({ "query": "moisture 4711", "file_type": "txt" }));
    assert_eq!(results(&reply), ["Tresorit: Birch Labs/Reports/old/REPORT 4711 (copy).txt"], "{}", reply);
    // The log names every place of a result.
    let (log, _) = copy.call("datasearch_access_log", json!({ "lines": 50 }));
    let line = log.lines().find(|l| l.contains("\"moisture \"particle size\"\"")).unwrap();
    assert!(line.contains("2 result(s), 2 shown") && line.contains("Mail: #3001 attachment \"report 4711.pdf\"") && line.contains("REPORT 4711 (copy).txt"), "{}", line);
    assert_eq!(copy.stop(), 0);
    t.assert_untouched();
    m.assert_untouched();
}
