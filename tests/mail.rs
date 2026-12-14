// Suite 5: the Mail bridge, and mail in the search. Each test builds a stand-in for the index of Mail Files in a
// made-up home folder (tests/common), starts the real program, and judges the status report, the engine's own
// record, the replies of the search and the stand-in afterwards. The stand-in must be exactly as the test left
// it, down to the helper file that every reader of a live database leaves its marks in: the engine works from a
// copy, in its own folder, and removes the copy when it has read it.
mod common;
use common::*;
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const FAST: [(&str, &str); 2] = [("DATASEARCH_LOOK_MS", "150"), ("DATASEARCH_LOCK_BEAT_MS", "100")];
const FAST_WITHOUT_TABLE: [(&str, &str); 3] = [("DATASEARCH_LOOK_MS", "150"), ("DATASEARCH_LOCK_BEAT_MS", "100"), ("DATASEARCH_MAIL_WITHOUT_TABLE", "for-the-tests-only")];

const AUG: i64 = 1785585600; // noon on 1 August 2026
const SEP: i64 = 1789041600; // noon on 10 September 2026
const OCT: i64 = 1791028800; // noon on 3 October 2026
const NOV: i64 = 1793534400; // noon on 1 November 2026

const REPORT: &str = "Laboratory report for batch 4711: moisture and particle size stayed within the agreed limits. Signed by the quality manager of Birch Labs.";

fn start(home: &Path, settings: &[(&str, &str)]) -> Copy {
    let mut copy = Copy::start(home, settings);
    copy.hello();
    copy
}

fn ask(copy: &mut Copy, args: serde_json::Value) -> String {
    let (text, is_error) = copy.call("datasearch_explore", args);
    assert!(!is_error, "{}", text);
    text
}

/// Four made-up messages, as Mail Files would have read them.
fn post(s: &MailStandin) {
    s.message(1201, &mail_stamp(OCT, 7), "ok", "Supply agreement renewal", "Dear Robin, the supply agreement with Alder Works renews itself at the end of the year unless we give notice. Shall we talk on Friday?", &[]);
    s.message(1202, &mail_stamp(SEP, 7), "ok", "Relat\u{f3}rio do laborat\u{f3}rio", "Segue em anexo o relat\u{f3}rio do laborat\u{f3}rio sobre o lote 4711. Cumprimentos, Marta", &[("report 4711.pdf", "read", REPORT), ("photo.heic", "absent", ""), ("locked.pdf", "protected", "")]);
    s.message(1203, &mail_stamp(AUG, 9), "ok", "", "A note without a subject about the kingfisher at the reservoir.", &[]);
    s.message(1204, &mail_stamp(NOV, 7), "absent", "", "", &[]);
    s.message(1205, &mail_stamp(NOV, 7), "failed", "", "", &[]);
}

#[test]
fn without_the_hand_over_table_of_mail_files_no_mail_is_taken() {
    let dir = scratch("mail-no-table");
    let home = dir.join("home");
    let s = MailStandin::new(&home);
    post(&s);
    let mut copy = start(&home, &FAST);
    let status = status_with(&mut copy, "Mail: NOT COVERED");
    assert!(status.contains("Mail: NOT COVERED. Mail Files does not provide its hand-over table yet. Without it the engine cannot know the sender, the mailbox or the account of a message, and cannot keep to the mail \"do not index\" list by itself. So it takes in no mail."), "{}", status);
    assert!(status.contains("The hand-over table of Mail Files: NOT PRESENT."), "{}", status);
    assert!(status.contains("\"Do not index\" list as enforced, Mail: no mail is taken in"), "{}", status);
    assert!(status.contains("Texts held in the word index: 0"), "{}", status);
    let data = home.join("RustDataSearch");
    assert_eq!(mail_record(&data)["messages"].as_object().unwrap().len(), 0);
    let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": "kingfisher", "source": "mail" }));
    assert!(is_error && reply.starts_with("Nothing was searched for \"kingfisher\": mail is not covered at this moment."), "{}", reply);
    assert!(reply.contains("Mail: NOT COVERED. Mail Files does not provide its hand-over table yet."), "{}", reply);
    let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": "kingfisher" }));
    assert!(is_error && reply.contains("neither Tresorit documents nor mail are covered at this moment"), "{}", reply);
    log_with(&mut copy, "| INTAKE   | Mail Files | not taken in: Mail Files does not provide its hand-over table yet.");
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
    // The copy the engine worked from is gone from its folder.
    let left: Vec<String> = listing(&data.join("intake")).into_iter().filter(|l| l.contains("search.sqlite")).collect();
    assert!(left.is_empty(), "{:?}", left);
}

#[test]
fn under_the_switch_of_the_tests_mail_is_found_by_words_and_days_and_the_reply_says_what_is_missing() {
    let dir = scratch("mail-switch");
    let home = dir.join("home");
    let s = MailStandin::new(&home);
    post(&s);
    let mut copy = start(&home, &FAST_WITHOUT_TABLE);
    let status = status_with(&mut copy, "Mail: taken in as of");
    assert!(status.contains("Readable messages in Mail Files: 3. Taken in: 3, with 1 attachment(s) that Mail Files had read."), "{}", status);
    assert!(status.contains("Not readable in Mail Files, so not here either: 2."), "{}", status);
    assert!(status.contains("The hand-over table of Mail Files: NOT PRESENT. This mail was taken in under the switch that only the tests use."), "{}", status);
    assert!(status.contains("NOTHING is kept out of it"), "{}", status);
    assert!(status.contains("\"Do not index\" list as enforced, Mail: NOT ENFORCED."), "{}", status);
    assert!(status.contains("Texts held in the word index: 4"), "three messages and one attachment: {}", status);

    // A message, found by its words and by other forms of them.
    let reply = ask(&mut copy, json!({ "query": "\"supply agreement\" renewing" }));
    assert_eq!(results(&reply), ["Mail: #1201 \"Supply agreement renewal\""], "{}", reply);
    let r = result_lines(&reply, "Mail: #1201");
    assert_eq!(r[1], "   Received 2026-10-03.", "the date is read from the stamp, which counts from 2001");
    assert!(r[2].starts_with("   Excerpt: Supply agreement renewal Dear Robin, the supply agreement with Alder Works renews itself"), "{}", r[2]);
    assert_eq!(r[3], "   To read it: mail_read_message {\"id\":1201}");
    assert_eq!(r.len(), 4, "{:?}", r);
    assert!(reply.contains("Mail as of ") && reply.contains("3 of 3 readable messages taken in. Mail Files provides no hand-over table: sender, account and mailbox are not known and NOTHING is kept out of this mail."), "{}", reply);
    assert!(reply.contains("Tresorit documents: NOT COVERED."), "{}", reply);

    // The words of an attachment: the result names the message and the attachment.
    let reply = ask(&mut copy, json!({ "query": "moisture particle" }));
    assert_eq!(results(&reply), ["Mail: #1202 \"Relat\u{f3}rio do laborat\u{f3}rio\", attachment \"report 4711.pdf\""], "{}", reply);
    let r = result_lines(&reply, "Mail: #1202");
    assert_eq!(r[1], "   Received 2026-09-10.");
    assert_eq!(r[3], "   To read it: mail_read_message {\"id\":1202}");
    assert_eq!(r[4], "   The words were found in the attachment named above. mail_read_message lists the attachments of the message.");
    // The message itself, in Portuguese, by another form of its words; and a message without a subject.
    // (The attachment, in English, comes second: "laboratorios" and "Laboratory" share a base form.)
    assert_eq!(results(&ask(&mut copy, json!({ "query": "relatorios laboratorios" })))[0], "Mail: #1202 \"Relat\u{f3}rio do laborat\u{f3}rio\"");
    assert_eq!(results(&ask(&mut copy, json!({ "query": "cumprimentos" }))), ["Mail: #1202 \"Relat\u{f3}rio do laborat\u{f3}rio\""]);
    assert_eq!(results(&ask(&mut copy, json!({ "query": "kingfisher" }))), ["Mail: #1203 \"(no subject)\""]);
    // "4711" is in the message and in its attachment: two texts, two results.
    assert_eq!(results(&ask(&mut copy, json!({ "query": "4711" }))).len(), 2);

    // Days.
    assert_eq!(results(&ask(&mut copy, json!({ "query": "4711 kingfisher agreement", "after": "2026-09-01", "before": "2026-10-01" }))).len(), 2, "the message of September and its attachment");
    assert_eq!(results(&ask(&mut copy, json!({ "query": "4711 kingfisher agreement", "before": "2026-09-01" }))), ["Mail: #1203 \"(no subject)\""]);
    // Sender, account and mailbox are not known without the table: asked for, they are refused with the reason.
    for filter in ["sender", "account", "mailbox"] {
        let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": "agreement", filter: "Work" }));
        assert!(is_error && reply.contains("are not known to the engine: Mail Files does not provide its hand-over table"), "{}: {}", filter, reply);
    }
    // A filter that belongs to documents finds no mail, and a filter of each kind together is refused.
    let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": "agreement", "file_type": "pdf" }));
    assert!(is_error && reply.contains("no Tresorit document is covered at this moment"), "{}", reply);
    let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": "agreement", "folder": "Alder Works UK", "sender": "marta" }));
    assert!(is_error && reply.contains("no single item can meet both"), "{}", reply);

    // The log names the message by its number, never by its subject or its words.
    let log = log_with(&mut copy, "| INTAKE   | Mail Files | 3 newly taken in, 0 dropped, 0 kept out by the \"do not index\" list, 0 waiting for the next look; 3 readable in Mail Files");
    assert!(log.contains("\"moisture particle\"; no filters; 1 result(s), 1 shown: Mail: #1202 attachment \"report 4711.pdf\""), "{}", log);
    assert!(!log.contains("Dear Robin") && !log.contains("renewal") && !log.contains("Relat"), "{}", log);

    // A message is moved in Mail: it gets a new number. The text is the same, so the index does not grow.
    s.remove(1203);
    s.message(1310, &mail_stamp(AUG, 12), "ok", "", "A note without a subject about the kingfisher at the reservoir.", &[]);
    wait_until("the moved message is found under its new number", 60, || results(&ask(&mut copy, json!({ "query": "kingfisher" }))) == ["Mail: #1310 \"(no subject)\""]);
    assert!(copy.status().contains("Texts held in the word index: 4"));
    // A message is deleted: its text and the text of its attachment leave the index.
    s.remove(1202);
    // (The engine saves its word index first and its record a moment after: the test waits for the record.)
    let status = status_with(&mut copy, "Taken in: 2, with 0 attachment(s)");
    assert!(status.contains("Texts held in the word index: 2"), "{}", status);
    let reply = ask(&mut copy, json!({ "query": "moisture laboratorio 4711" }));
    assert!(results(&reply).is_empty() && reply.contains("never proof"), "{}", reply);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
    let data = home.join("RustDataSearch");
    let raw = std::fs::read_to_string(data.join("intake").join("mail.json")).unwrap();
    assert!(!raw.contains("Dear Robin") && !raw.contains("kingfisher"), "the record holds numbers, subjects and fingerprints, never the text of a message");
    assert!(listing(&data.join("intake")).into_iter().all(|l| !l.contains("search.sqlite")), "the copy is gone from the engine's folder");
}

#[test]
fn any_format_of_the_mail_index_but_2_is_refused_and_documents_go_on_being_searched() {
    let dir = scratch("mail-refused");
    // (name, the format written, what else is done to the stand-in, what the status report must say)
    let cases: Vec<(&str, Option<&str>, &str, &str)> = vec![
        ("format-1", Some("1"), "", "Layouts refused: Mail Files, format '1'."),
        ("format-3", Some("3"), "", "Layouts refused: Mail Files, format '3'."),
        ("no-format", None, "", "Layouts refused: Mail Files, an index without a format."),
        ("no-attachment-texts", Some("2"), "DROP TABLE filetexts;", "Layouts refused: Mail Files, format '2' with a part of another shape."),
        ("docs-renamed", Some("2"), "ALTER TABLE docs RENAME COLUMN stamp TO mark;", "Layouts refused: Mail Files, format '2' with a part of another shape."),
        ("handover-2", Some("2"), "INSERT INTO info (key, value) VALUES ('handover', '2');", "Layouts refused: Mail Files, hand-over version '2'."),
        ("handover-1-without-its-tables", Some("2"), "INSERT INTO info (key, value) VALUES ('handover', '1');", "Layouts refused: Mail Files, hand-over version 1 with a part of another shape."),
    ];
    for (name, format, more, want) in &cases {
        let home = dir.join(format!("home-{}", name));
        let s = MailStandin::with_format(&home, *format);
        post(&s);
        if !more.is_empty() {
            s.run(more);
        }
        let t = Standin::new(&home);
        t.documents(&[("Alder Works UK/Notes/heron.txt", "A heron was seen at the reservoir.")]);
        t.confirm(&[]);
        let mut copy = start(&home, &FAST_WITHOUT_TABLE);
        let status = status_with(&mut copy, "Mail: NOT COVERED");
        assert!(status.contains(want), "{}: {}", name, status);
        assert!(status.contains("That source is skipped."), "{}", status);
        assert_eq!(mail_record(&home.join("RustDataSearch"))["messages"].as_object().unwrap().len(), 0, "{}: no mail was taken in", name);
        // The other source is not held back by it.
        status_with(&mut copy, "Tresorit documents: taken in as of");
        let reply = ask(&mut copy, json!({ "query": "heron kingfisher" }));
        assert_eq!(results(&reply), ["Tresorit: Alder Works UK/Notes/heron.txt"], "{}: {}", name, reply);
        assert!(reply.contains("Mail: NOT COVERED."), "{}", reply);
        assert_eq!(copy.stop(), 0);
        s.assert_untouched();
        t.assert_untouched();
    }
    // A file that is no database at all.
    let home = dir.join("home-garbage");
    std::fs::create_dir_all(home.join("MailFilesConnector").join("index")).unwrap();
    std::fs::write(home.join("MailFilesConnector").join("index").join("search.sqlite"), "this is not an index").unwrap();
    let before = exact_state(&home.join("MailFilesConnector"));
    let mut copy = start(&home, &FAST_WITHOUT_TABLE);
    let status = status_with(&mut copy, "Mail: NOT COVERED");
    assert!(status.contains("Layouts refused: Mail Files, "), "{}", status);
    assert_eq!(copy.stop(), 0);
    assert_eq!(exact_state(&home.join("MailFilesConnector")), before);
}

#[test]
fn with_the_hand_over_table_only_covered_mailboxes_are_taken_and_mail_is_filtered_by_sender_account_and_mailbox() {
    let dir = scratch("mail-table");
    let home = dir.join("home");
    let s = MailStandin::new(&home);
    post(&s);
    s.message(1206, "nonsense|1", "ok", "Old contract archive", "The supply agreement of 2019, kept in the archive.", &[]);
    s.message(1207, "nonsense|1", "ok", "From the old account", "An agreement that reached an account which is now switched off.", &[]);
    s.message(1208, "nonsense|1", "ok", "Nobody knows this mailbox", "An agreement in a mailbox that Mail Files does not name at all.", &[]);
    s.message(1209, "nonsense|1", "ok", "No row yet", "An agreement whose hand-over row has not been written yet.", &[]);
    s.handover("1");
    // Each mailbox under Mail's own number, each account under its identifier.
    s.mailbox(11, "ACCOUNT-WORK", "Work", "Inbox", "covered");
    s.mailbox(12, "ACCOUNT-WORK", "Work", "Clients/Alder", "covered");
    s.mailbox(13, "ACCOUNT-WORK", "Work", "Archive/2019", "not-indexed");
    s.mailbox(21, "ACCOUNT-OLD", "Old Account", "Inbox", "off");
    s.details(1201, OCT, "Jo\u{e3}o Almeida", "joao.almeida@alderworks.example", 12);
    s.details(1202, SEP, "Marta Reis", "marta@birchlabs.example", 11);
    s.details(1203, AUG, "", "notes@personal.example", 11);
    s.details(1206, AUG, "Jo\u{e3}o Almeida", "joao.almeida@alderworks.example", 13);
    s.details(1207, AUG, "Someone", "someone@old.example", 21);
    s.details(1208, AUG, "Someone", "someone@old.example", 99);
    let mut copy = start(&home, &[("DATASEARCH_LOOK_MS", "3600000"), ("DATASEARCH_LOCK_BEAT_MS", "100")]);
    let status = status_with(&mut copy, "Mail: taken in as of");
    assert!(status.contains("Readable messages in Mail Files: 7. Taken in: 3, with 1 attachment(s) that Mail Files had read."), "{}", status);
    assert!(status.contains("The hand-over table of Mail Files: present."), "{}", status);
    assert!(status.contains("Kept out because their mailbox is not covered: 3."), "a listed mailbox, an account switched off, and a mailbox that is not named at all: {}", status);
    assert!(status.contains("Waiting for the next look: 1.") && status.contains("message #1209: Mail Files has not written its hand-over row yet"), "{}", status);
    assert!(status.contains("\"Do not index\" list as enforced, Mail, as applied by Mail Files on 2026-11-27 09:00:00: Work/Archive/2019; Old Account. Mailboxes kept out: Old Account/Inbox (account switched off); Work/Archive/2019 (on the list). Nothing is held on them."), "{}", status);
    let data = home.join("RustDataSearch");
    let rec = mail_record(&data);
    let taken: Vec<&String> = rec["messages"].as_object().unwrap().keys().collect();
    assert_eq!(taken, ["1201", "1202", "1203"]);

    // Only the covered mailboxes are searched.
    let reply = ask(&mut copy, json!({ "query": "agreement" }));
    assert_eq!(results(&reply), ["Mail: #1201 \"Supply agreement renewal\""], "{}", reply);
    let r = result_lines(&reply, "Mail: #1201");
    assert_eq!(r[1], "   Received 2026-10-03.", "the date comes from the table, not from the stamp");
    assert_eq!(r[2], "   From Jo\u{e3}o Almeida <joao.almeida@alderworks.example>, in Work/Clients/Alder.");
    assert_eq!(r[4], "   To read it: mail_read_message {\"id\":1201}");
    assert!(reply.contains("3 of 7 readable messages taken in, 1 waiting. Mailboxes that Mail Files does not mark as covered are not covered here either."), "{}", reply);

    // Sender: a name, an address, a domain, whatever the capitals and accents.
    for sender in ["joao", "JO\u{c3}O ALMEIDA", "joao.almeida@alderworks.example", "alderworks.example"] {
        assert_eq!(results(&ask(&mut copy, json!({ "query": "agreement 4711 kingfisher", "sender": sender }))), ["Mail: #1201 \"Supply agreement renewal\""], "{}", sender);
    }
    assert_eq!(results(&ask(&mut copy, json!({ "query": "agreement 4711 kingfisher", "sender": "birchlabs" }))).len(), 2, "Marta's message and its attachment");
    assert!(results(&ask(&mut copy, json!({ "query": "agreement 4711 kingfisher", "sender": "nobody" }))).is_empty());
    // Account and mailbox.
    assert_eq!(results(&ask(&mut copy, json!({ "query": "agreement 4711 kingfisher", "account": "work" }))).len(), 4);
    assert!(results(&ask(&mut copy, json!({ "query": "agreement 4711 kingfisher", "account": "Old Account" }))).is_empty());
    assert_eq!(results(&ask(&mut copy, json!({ "query": "agreement 4711 kingfisher", "mailbox": "clients" }))), ["Mail: #1201 \"Supply agreement renewal\""], "a mailbox covers the mailboxes inside it");
    assert_eq!(results(&ask(&mut copy, json!({ "query": "agreement 4711 kingfisher", "mailbox": "Work/Clients/Alder" }))), ["Mail: #1201 \"Supply agreement renewal\""]);
    assert!(results(&ask(&mut copy, json!({ "query": "agreement 4711 kingfisher", "mailbox": "Client" }))).is_empty(), "a mailbox whose name only begins the same way is another mailbox");
    assert_eq!(results(&ask(&mut copy, json!({ "query": "agreement 4711 kingfisher", "mailbox": "inbox", "after": "2026-09-01" }))).len(), 2);
    let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": "agreement", "source": "tresorit", "sender": "joao" }));
    assert!(is_error && reply.contains("the source asked for is Tresorit"), "{}", reply);

    // A mailbox goes on the list. Mail Files marks it at the start of its next pass. This copy of the engine
    // looks at the source once an hour: it has not looked again, and still holds the message.
    s.mailbox(12, "ACCOUNT-WORK", "Work", "Clients/Alder", "not-indexed");
    let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": "\"supply agreement\"" }));
    assert!(!is_error && results(&reply).is_empty(), "a message in a mailbox that is no longer covered is never shown, whatever the engine still holds: {}", reply);
    assert!(!reply.contains("renews itself"), "{}", reply);
    assert!(mail_record(&data)["messages"]["1201"].is_object(), "the engine has indeed not looked again");
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();

    // A copy that does look again drops everything held on that mailbox, the text included.
    let mut copy = start(&home, &FAST);
    let status = status_with(&mut copy, "Taken in: 2, with 1 attachment(s)");
    assert!(status.contains("Texts held in the word index: 3"), "{}", status);
    assert!(mail_record(&data)["messages"]["1201"].is_null());
    assert!(!std::fs::read_to_string(data.join("intake").join("mail.json")).unwrap().contains("Supply agreement renewal"), "not even the subject is kept");
    // The hand-over disappears (Mail Files was put back to an earlier build): everything held on mail is dropped.
    s.run("DELETE FROM info WHERE key = 'handover';");
    let status = status_with(&mut copy, "Mail: NOT COVERED");
    assert!(status.contains("Texts held in the word index: 0"), "{}", status);
    assert_eq!(mail_record(&data)["messages"].as_object().unwrap().len(), 0);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn the_same_text_in_mail_and_in_tresorit_is_one_result_with_both_places() {
    let dir = scratch("mail-both");
    let home = dir.join("home");
    let t = Standin::new(&home);
    t.documents(&[("Birch Labs/Reports/report 4711.pdf", REPORT), ("Alder Works UK/Contracts/Supply agreement.docx", "The supply agreement with Alder Works runs until the end of the year.")]);
    t.confirm(&[]);
    let s = MailStandin::new(&home);
    post(&s);
    let mut copy = start(&home, &FAST_WITHOUT_TABLE);
    status_with(&mut copy, "Mail: taken in as of");
    let status = status_with(&mut copy, "Tresorit documents: taken in as of");
    assert!(status.contains("Texts held in the word index: 5"), "two documents, three messages and one attachment, of which one text is the same: {}", status);

    let reply = ask(&mut copy, json!({ "query": "moisture particle" }));
    assert!(reply.starts_with("1 result for"), "{}", reply);
    let r = result_lines(&reply, "Tresorit: Birch Labs/Reports/report 4711.pdf");
    assert_eq!(r[3], "   To read it: tresorit_read_file {\"path\":\"Birch Labs/Reports/report 4711.pdf\"}");
    assert_eq!(r[4], "   The same text is in 2 places. Also at:");
    assert_eq!(r[5], "     Mail: #1202 \"Relat\u{f3}rio do laborat\u{f3}rio\", attachment \"report 4711.pdf\" (received 2026-09-10)");
    // Asked of one source only, the result shows the place in that source, with its own next call.
    let reply = ask(&mut copy, json!({ "query": "moisture particle", "source": "mail" }));
    assert_eq!(results(&reply), ["Mail: #1202 \"Relat\u{f3}rio do laborat\u{f3}rio\", attachment \"report 4711.pdf\""]);
    assert!(!reply.contains("Also at") && reply.contains("mail_read_message {\"id\":1202}"), "{}", reply);
    assert_eq!(results(&ask(&mut copy, json!({ "query": "moisture particle", "source": "tresorit" }))), ["Tresorit: Birch Labs/Reports/report 4711.pdf"]);
    // One ranked list across both: documents and messages side by side.
    let both = results(&ask(&mut copy, json!({ "query": "supply agreement" })));
    assert!(both.contains(&"Tresorit: Alder Works UK/Contracts/Supply agreement.docx".to_string()) && both.contains(&"Mail: #1201 \"Supply agreement renewal\"".to_string()), "{:?}", both);
    // The document is removed from Tresorit: the text stays, because the message still holds it.
    t.documents(&[("Alder Works UK/Contracts/Supply agreement.docx", "The supply agreement with Alder Works runs until the end of the year.")]);
    status_with(&mut copy, "Readable documents in Tresorit Files: 1. Taken in: 1 (");
    assert_eq!(results(&ask(&mut copy, json!({ "query": "moisture particle" }))), ["Mail: #1202 \"Relat\u{f3}rio do laborat\u{f3}rio\", attachment \"report 4711.pdf\""]);
    assert!(copy.status().contains("Texts held in the word index: 5"));
    let (log, _) = copy.call("datasearch_access_log", json!({ "lines": 100 }));
    assert!(log.contains("\"moisture particle\"; no filters; 1 result(s), 1 shown: Tresorit: Birch Labs/Reports/report 4711.pdf; Mail: #1202 attachment \"report 4711.pdf\""), "{}", log);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

/// "Show nothing" (since 0.1.16): when the
/// engine can no longer read the index of a connector (a layout it does not know, a file that cannot be read,
/// no index at all), a search shows nothing from that source and says so. What the engine took in before is
/// kept, so that nothing has to be built again, and is shown again once the index is read again.
/// (Until 0.1.15 a search went on showing what was held, under a cover line that gave the date and the count
/// of the refused look as if all were well.)
#[test]
fn after_the_index_of_a_source_can_no_longer_be_read_a_search_shows_nothing_from_it_and_says_so() {
    let dir = scratch("mail-then-refused");
    let home = dir.join("home");
    let data = home.join("RustDataSearch");
    let m = MailStandin::new(&home);
    post(&m);
    let t = Standin::new(&home);
    let docs = [("Alder Works UK/Notes/heron.txt", "A heron was seen at the reservoir."), ("Alder Works UK/Notes/wagtail.txt", "A wagtail was seen at the weir.")];
    t.documents(&docs);
    t.confirm(&[]);
    let mut copy = start(&home, &FAST_WITHOUT_TABLE);
    status_with(&mut copy, "Mail: taken in as of");
    status_with(&mut copy, "Tresorit documents: taken in as of");
    // One question that both sources answer: "reservoir" stands in a document and in a message.
    let both = ["Tresorit: Alder Works UK/Notes/heron.txt".to_string(), "Mail: #1203 \"(no subject)\"".to_string()];
    let shown = |copy: &mut Copy| -> (Vec<String>, String) {
        let (reply, _) = copy.call("datasearch_explore", json!({ "query": "reservoir" }));
        let mut found = results(&reply);
        found.sort_by(|a, b| b.cmp(a));
        (found, reply)
    };
    let (found, reply) = shown(&mut copy);
    assert_eq!(found, both, "{}", reply);

    // ---- The index of Tresorit Files, in three ways that the engine cannot read it.
    let catalog = t.index.join("catalog.json");
    let good = std::fs::read_to_string(&catalog).unwrap();
    let later = good.replacen("\"v\":3", "\"v\":4", 1);
    assert_ne!(later, good, "the stand-in writes its version as the test expects");
    for (name, spoil) in [("a later version", Some(later.as_str())), ("not a catalog", Some("{ this is not a catalog")), ("gone", None)] {
        match spoil {
            Some(text) => t.write_catalog_raw(text),
            None => t.remove(&catalog),
        }
        let status = status_with(&mut copy, "Tresorit documents: NOT COVERED");
        assert!(status.contains("Held from earlier looks and left as it is: 2 document(s)."), "{}: {}", name, status);
        assert!(status.contains("\"Do not index\" list as enforced, Tresorit: the index of Tresorit Files is not read at present. The 2 document(s) held from before are shown by no search until it is read again."), "{}: {}", name, status);
        let (found, reply) = shown(&mut copy);
        assert_eq!(found, both[1..], "{}: nothing from Tresorit is shown, and mail goes on being shown: {}", name, reply);
        assert!(reply.contains("Tresorit documents: NOT COVERED. "), "{}: {}", name, reply);
        assert!(reply.contains("The engine keeps the 2 document(s) it took in before and shows none of them until it can read the index of Tresorit Files again."), "{}: {}", name, reply);
        assert!(!reply.contains("Tresorit documents as of"), "{}: no date and no count as if all were well: {}", name, reply);
        // Asked for documents alone, nothing is searched, and the reply says that and not "nothing found".
        let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": "reservoir", "source": "tresorit" }));
        assert!(is_error && reply.contains("NOT COVERED"), "{}: {}", name, reply);
        // The index is as it was again: shown again, and nothing was taken in anew.
        t.write_catalog_raw(&good);
        status_with(&mut copy, "Tresorit documents: taken in as of");
        let (found, reply) = shown(&mut copy);
        assert_eq!(found, both, "{}: {}", name, reply);
        let rec = record(&data);
        assert_eq!((rec["docs"].as_object().unwrap().len(), rec["last"]["newly_taken"].as_u64(), rec["last"]["new_texts"].as_u64()), (2, Some(0), Some(0)), "{}: what was held is still held, and no text was read again", name);
    }

    // ---- The index of Mail Files in a format the engine does not know.
    m.info("format", "3");
    let status = status_with(&mut copy, "Mail: NOT COVERED");
    assert!(status.contains("Held from earlier looks and left as it is: 3 message(s)."), "{}", status);
    assert!(status.contains("\"Do not index\" list as enforced, Mail: the index of Mail Files is not read at present. The 3 message(s) held from before are shown by no search until it is read again."), "{}", status);
    let (found, reply) = shown(&mut copy);
    assert_eq!(found, both[..1], "nothing from mail is shown, and documents go on being shown: {}", reply);
    assert!(reply.contains("Mail: NOT COVERED. ") && reply.contains("The engine keeps the 3 message(s) it took in before and shows none of them until it can read the index of Mail Files again."), "{}", reply);
    assert!(!reply.contains("Mail as of"), "{}", reply);
    m.info("format", "2");
    status_with(&mut copy, "Mail: taken in as of");
    let (found, reply) = shown(&mut copy);
    assert_eq!(found, both, "{}", reply);
    assert_eq!(copy.stop(), 0);
    m.assert_untouched();
    t.assert_untouched();
}

/// The hand-over table of Mail Files, since 0.1.16: a mailbox is known by Mail's own number and an account by its identifier, and the names are for
/// showing. So a mailbox or an account renamed in Mail costs the engine no message, and two accounts that
/// bear the same name stay two. (As first proposed, a mailbox was known by its two names: a rename would have
/// lost every message of that mailbox for good, and the Inboxes of two accounts of the same name were one.)
#[test]
fn a_renamed_mailbox_keeps_its_messages_and_two_accounts_with_the_same_name_stay_two() {
    let dir = scratch("mail-numbers");
    let home = dir.join("home");
    let data = home.join("RustDataSearch");
    let s = MailStandin::new(&home);
    post(&s);
    s.message(1210, &mail_stamp(NOV, 31), "ok", "From the other account", "An agreement that lies in the other account, which bears the same name.", &[]);
    s.handover("1");
    // Two accounts, both named "Work", each with an "Inbox". The first is covered, the second is on the list.
    s.mailbox(11, "ACCOUNT-WORK", "Work", "Inbox", "covered");
    s.mailbox(31, "ACCOUNT-OTHER", "Work", "Inbox", "not-indexed");
    s.details(1201, OCT, "Jo\u{e3}o Almeida", "joao.almeida@alderworks.example", 11);
    s.details(1202, SEP, "Marta Reis", "marta@birchlabs.example", 11);
    s.details(1203, AUG, "", "notes@personal.example", 11);
    s.details(1210, NOV, "Someone Else", "someone@other.example", 31);
    // This copy looks at its sources once an hour: after its first look it goes by what it holds.
    let mut copy = start(&home, &[("DATASEARCH_LOOK_MS", "3600000"), ("DATASEARCH_LOCK_BEAT_MS", "100")]);
    let status = status_with(&mut copy, "Mail: taken in as of");
    assert!(status.contains("Readable messages in Mail Files: 4. Taken in: 3, with 1 attachment(s) that Mail Files had read."), "{}", status);
    assert!(status.contains("Kept out because their mailbox is not covered: 1."), "the Inbox of the other account named Work: {}", status);
    assert!(status.contains("Mailboxes kept out: Work/Inbox (on the list). Nothing is held on them."), "{}", status);
    let held = |data: &Path| -> Vec<String> { mail_record(data)["messages"].as_object().unwrap().keys().cloned().collect() };
    assert_eq!(held(&data), ["1201", "1202", "1203"], "the message in the listed account was not taken, though its account and mailbox bear the names of a covered one");
    let reply = ask(&mut copy, json!({ "query": "agreement" }));
    assert_eq!(results(&reply), ["Mail: #1201 \"Supply agreement renewal\""], "{}", reply);
    assert_eq!(result_lines(&reply, "Mail: #1201")[2], "   From Jo\u{e3}o Almeida <joao.almeida@alderworks.example>, in Work/Inbox.");
    assert_eq!(results(&ask(&mut copy, json!({ "query": "agreement 4711 kingfisher", "account": "work" }))).len(), 4, "the three messages of the covered account and one attachment");

    // The user renames the mailbox and the account in Mail. Mail's number stays, so it is the same mailbox.
    // The very next search shows the new names, and the old name of the mailbox finds nothing any more.
    s.mailbox(11, "ACCOUNT-WORK", "Alder Works", "Incoming", "covered");
    let reply = ask(&mut copy, json!({ "query": "agreement" }));
    assert_eq!(results(&reply), ["Mail: #1201 \"Supply agreement renewal\""], "{}", reply);
    assert_eq!(result_lines(&reply, "Mail: #1201")[2], "   From Jo\u{e3}o Almeida <joao.almeida@alderworks.example>, in Alder Works/Incoming.");
    assert_eq!(results(&ask(&mut copy, json!({ "query": "agreement", "mailbox": "incoming" }))).len(), 1);
    assert_eq!(results(&ask(&mut copy, json!({ "query": "agreement", "account": "Alder Works" }))).len(), 1);
    assert!(results(&ask(&mut copy, json!({ "query": "agreement", "account": "work" }))).is_empty(), "no covered account bears that name any more");
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();

    // A copy that looks again keeps every message: nothing is dropped, nothing is taken in a second time.
    let mut copy = start(&home, &FAST);
    wait_until("the engine has read the mailboxes again", 60, || mail_record(&data)["mailboxes"].to_string().contains("Incoming"));
    status_with(&mut copy, "Mail: taken in as of");
    let rec = mail_record(&data);
    assert_eq!(held(&data), ["1201", "1202", "1203"]);
    assert_eq!((rec["last"]["newly_taken"].as_u64(), rec["last"]["new_texts"].as_u64(), rec["last"]["dropped"].as_u64()), (Some(0), Some(0), Some(0)), "a rename costs nothing: {}", rec["last"]);

    // The second account comes off the list: its message is taken in, under its own account.
    s.mailbox(31, "ACCOUNT-OTHER", "Work", "Inbox", "covered");
    status_with(&mut copy, "Taken in: 4, with 1 attachment(s)");
    let reply = ask(&mut copy, json!({ "query": "\"other account\"" }));
    assert_eq!(results(&reply), ["Mail: #1210 \"From the other account\""], "{}", reply);
    assert_eq!(result_lines(&reply, "Mail: #1210")[2], "   From Someone Else <someone@other.example>, in Work/Inbox.");
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

/// "Keep, and do not show" (since 0.1.18; a rule of the hand-over table of Mail
/// Files). When Mail rebuilds its own index, its numbers of messages and of mailboxes can change. A
/// message that Mail Files no longer lists is kept for up to two hours, so that the work done on it is not lost,
/// but no search shows it, by words or by meaning, not even as a further place of a text that is shown for
/// another reason. It is shown again only when Mail Files lists it again, under the number and the mailbox it
/// has then. Until 0.1.17 it was shown.
#[test]
fn a_message_mail_files_no_longer_lists_is_kept_and_shown_to_no_search_even_when_the_numbers_change() {
    let dir = scratch("mail-renumbered");
    let home = dir.join("home");
    let data = home.join("RustDataSearch");
    let s = MailStandin::new(&home);
    s.handover("1");
    s.mailbox(11, "ACCOUNT-WORK", "Work", "Inbox", "covered");
    s.mailbox(12, "ACCOUNT-WORK", "Work", "Private", "not-indexed");
    // Twenty-four messages, so that their vanishing at once is taken for Mail Files rebuilding its index.
    const AGREEMENT: &str = "The agreement ends.";
    let text = |n: i64| if n == 0 { AGREEMENT.to_string() } else { format!("A made-up note about the bird gannet{:02} and nothing else.", n) };
    let write = |id: i64, n: i64, mailbox: i64| {
        s.message(id, &mail_stamp(OCT + n, mailbox), "ok", &format!("Note {}", n), &text(n), &[]);
        s.details(id, OCT + n, "Someone", "someone@example.com", mailbox);
    };
    for n in 0..24 {
        write(1000 + n, n, 11);
    }
    let meaning = [("DATASEARCH_MEANING", "on"), ("DATASEARCH_TEST_MODEL", "stand-in-for-the-tests"), ("DATASEARCH_HOLD_OVER_MS", "3600000")];
    let found = |copy: &mut Copy, query: &str, mode: &str| results(&ask(copy, json!({ "query": query, "mode": mode })));

    // ---- One copy that looks at its sources once an hour: after its first look it goes by its record.
    let mut copy = start(&home, &[[("DATASEARCH_LOOK_MS", "3600000"), ("DATASEARCH_LOCK_BEAT_MS", "100")].as_slice(), &meaning].concat());
    status_with(&mut copy, "Mail: taken in as of");
    status_with(&mut copy, "The pass of the model is complete");
    assert_eq!(found(&mut copy, "agreement", "words"), ["Mail: #1000 \"Note 0\""]);
    // By meaning alone: no word of the question stands in it. (The stand-in for the model takes "contract" for
    // "agreement" and "terminates" for "ends".)
    assert!(found(&mut copy, "contract terminates", "words").is_empty());
    assert_eq!(found(&mut copy, "contract terminates", "words_and_meaning"), ["Mail: #1000 \"Note 0\""]);

    // Mail rebuilds its index and gives out new numbers. Mail Files empties its own index and begins reading
    // again: the message about the agreement now bears the number 2000, and the old number 1000 belongs to
    // another message, in a mailbox that is kept out. Only these two are back so far.
    s.run("DELETE FROM texts; DELETE FROM docs; DELETE FROM filetexts; DELETE FROM files; DELETE FROM handover_messages;");
    s.message(1000, &mail_stamp(NOV, 12), "ok", "Private matter", "A private note that stays out of every search.", &[]);
    s.details(1000, NOV, "Private", "private@example.com", 12);
    write(2000, 0, 11);
    // Before the engine has looked again, a search already shows nothing that Mail Files no longer lists: the
    // engine sees that the index of Mail Files has changed and reads which messages it lists.
    assert!(found(&mut copy, "gannet05", "words").is_empty(), "a message Mail Files no longer lists is not shown");
    let reply = ask(&mut copy, json!({ "query": "agreement", "mode": "words" }));
    assert!(!reply.contains("#1000") && !reply.contains("#2000"), "number 1000 is now another message, and 2000 has not been taken in yet: {}", reply);
    let reply = ask(&mut copy, json!({ "query": "contract terminates" }));
    assert!(!reply.contains("#1000"), "not by meaning either: {}", reply);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();

    // ---- A copy that looks again: the messages that vanished are held over, kept and not shown. (Held for an
    // hour after the index of Mail Files last grew, in this part of the test, so that a busy computer cannot
    // let the hold run out while the test looks at it; two hours in use.)
    let mut copy = start(&home, &[[("DATASEARCH_LOOK_MS", "150"), ("DATASEARCH_LOCK_BEAT_MS", "100")].as_slice(), &meaning].concat());
    // Twenty-four: the twenty-three not back yet, and the old message 1000, whose number now belongs to the
    // private message (which is kept out by its mailbox and not taken in).
    let status = status_with(&mut copy, "Held over: 24 message(s) that Mail Files no longer lists.");
    assert!(status.contains("Readable messages in Mail Files: 2.") && status.contains("Kept out because their mailbox is not covered: 1."), "{}", status);
    assert!(status.contains("they are kept, and shown to no search, until"), "{}", status);
    let rec = mail_record(&data);
    assert_eq!(rec["held_over"].as_array().map(|a| a.len()), Some(24), "{}", rec["held_over"]);
    assert!(rec["messages"]["1005"].is_object(), "a message held over is kept");
    assert!(rec["messages"]["1000"]["subject"] == "Note 0", "what is held under 1000 is the old message, not the private one");
    for n in [1, 5, 23] {
        assert!(found(&mut copy, &format!("gannet{:02}", n), "words").is_empty(), "held over, and shown to no search: gannet{:02}", n);
        assert!(found(&mut copy, &format!("gannet{:02}", n), "words_and_meaning").is_empty());
    }
    // The message about the agreement is shown under its new number, and under that one only.
    let reply = ask(&mut copy, json!({ "query": "contract terminates" }));
    assert_eq!(results(&reply), ["Mail: #2000 \"Note 0\""], "{}", reply);
    assert!(!reply.contains("The same text is in 2 places"), "the old place is not shown as a further place: {}", reply);
    let reply = ask(&mut copy, json!({ "query": "agreement", "mode": "words" }));
    assert_eq!(results(&reply), ["Mail: #2000 \"Note 0\""], "{}", reply);
    assert!(!reply.contains("Private matter") && !reply.contains("stays out"), "{}", reply);

    // Mail Files lists them again, under their new numbers: shown again, under the new numbers only, and
    // nothing went through the model twice. The old numbers stay held over, unseen, until the hold runs out.
    for n in 1..24 {
        write(3000 + n, n, 11);
    }
    status_with(&mut copy, "Readable messages in Mail Files: 25. Taken in: 48, with 0 attachment(s)");
    let reply = ask(&mut copy, json!({ "query": "gannet05", "mode": "words" }));
    assert_eq!(results(&reply), ["Mail: #3005 \"Note 5\""], "{}", reply);
    assert!(!reply.contains("#1005"), "the old number is not shown as a further place: {}", reply);
    assert_eq!(copy.stop(), 0);

    // ---- When the hold runs out, the old numbers are let go. (A copy that holds for one second.)
    let held_briefly = [("DATASEARCH_MEANING", "on"), ("DATASEARCH_TEST_MODEL", "stand-in-for-the-tests"), ("DATASEARCH_HOLD_OVER_MS", "1000")];
    let mut copy = start(&home, &[[("DATASEARCH_LOOK_MS", "150"), ("DATASEARCH_LOCK_BEAT_MS", "100")].as_slice(), &held_briefly].concat());
    let status = status_with(&mut copy, "Readable messages in Mail Files: 25. Taken in: 24, with 0 attachment(s)");
    assert!(!status.contains("Held over"), "{}", status);
    assert!(mail_record(&data)["messages"]["1000"].is_null(), "nothing of the old message 1000 stays under its old number");
    assert!(mail_record(&data)["held_over"].as_array().map(|a| a.is_empty()).unwrap_or(true));
    assert_eq!(found(&mut copy, "gannet05", "words"), ["Mail: #3005 \"Note 5\""]);
    let log = log_with(&mut copy, "the pass of the model stand-in-for-the-tests is complete");
    assert_eq!(log.matches("is under way:").count(), 1, "the pass ran once: the texts that came back under new numbers were not read again:\n{}", log);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

/// Since 0.1.19: mail moved or imported in bulk can carry one date received for a
/// whole mailbox. When Mail then gives out new numbers, a number can pass to another message of the same
/// mailbox, received in the same second, from the same sender. Date and mailbox, and the sender, then say
/// nothing: the Message-ID of the hand-over row tells the two apart, before the engine has looked again and
/// after. Until 0.1.18 the old text was shown under the number for good, and the new holder was never taken in.
#[test]
fn a_number_given_to_another_message_of_the_same_mailbox_and_second_is_told_apart_by_its_message_id() {
    let dir = scratch("mail-same-second");
    let home = dir.join("home");
    let s = MailStandin::new(&home);
    s.handover("1");
    s.mailbox(11, "ACCOUNT-WORK", "Work", "Inbox", "covered");
    // Twenty-four messages from one sender, all received in the same second.
    let note = |id: i64, n: i64| {
        let (subject, body) = if n == 0 { ("Note 0".to_string(), "The agreement ends.".to_string()) } else { (format!("Note {}", n), format!("A made-up note about the bird plover{:02} and nothing else.", n)) };
        s.message(id, &mail_stamp(OCT, 11), "ok", &subject, &body, &[]);
        s.details_with(id, OCT, "Someone", "someone@example.com", 11, &format!("<note-{}@example.com>", n));
    };
    for n in 0..24 {
        note(1000 + n, n);
    }
    let found = |copy: &mut Copy, query: &str| results(&ask(copy, json!({ "query": query, "mode": "words" })));

    // ---- One copy that looks at its sources once an hour: after its first look it goes by its record.
    let mut copy = start(&home, &[("DATASEARCH_LOOK_MS", "3600000"), ("DATASEARCH_LOCK_BEAT_MS", "100"), ("DATASEARCH_HOLD_OVER_MS", "3600000")]);
    status_with(&mut copy, "Taken in: 24, with 0 attachment(s)");
    assert_eq!(found(&mut copy, "agreement"), ["Mail: #1000 \"Note 0\""]);

    // Mail rebuilds its index: number 1000 now belongs to another message of the same mailbox, received in the
    // same second and sent by the same person, and the message about the agreement comes back as 2000.
    s.run("DELETE FROM texts; DELETE FROM docs; DELETE FROM filetexts; DELETE FROM files; DELETE FROM handover_messages;");
    s.message(1000, &mail_stamp(OCT, 11), "ok", "Lunch on Friday", "Shall we have lunch on Friday?", &[]);
    s.details_with(1000, OCT, "Someone", "someone@example.com", 11, "<lunch@example.com>");
    note(2000, 0);
    // Before the engine has looked again: the old text is not shown under a number that now opens another message.
    let reply = ask(&mut copy, json!({ "query": "agreement", "mode": "words" }));
    assert!(!reply.contains("#1000"), "number 1000 now opens the message about lunch: {}", reply);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();

    // ---- A copy that looks again: each message under the number it has now.
    let mut copy = start(&home, &[("DATASEARCH_LOOK_MS", "150"), ("DATASEARCH_LOCK_BEAT_MS", "100"), ("DATASEARCH_HOLD_OVER_MS", "3600000")]);
    status_with(&mut copy, "Held over: 23 message(s) that Mail Files no longer lists.");
    assert_eq!(found(&mut copy, "agreement"), ["Mail: #2000 \"Note 0\""]);
    assert_eq!(found(&mut copy, "lunch Friday"), ["Mail: #1000 \"Lunch on Friday\""], "the new holder of the number is taken in");
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

/// A search goes by the engine's record of mail while the index of Mail Files is as the last whole look saw
/// it, and takes no copy of that index of its own. Until 0.1.17 it went by what the last look had seen, which a
/// look under way, or one that holds mail over, leaves empty on purpose: then every search took a copy of the
/// whole index of Mail Files, which in real use can hold more than a hundred thousand messages. Shown here by making the
/// index unreadable after the look: a search that needs a copy cannot take one.
/// How many looks of mail, by any copy, have held the twenty over: one line each in the engine's log.
fn holding_looks(copy: &mut Copy) -> usize {
    let (log, _) = copy.call("datasearch_access_log", json!({ "lines": 500 }));
    log.matches("held over although Mail Files no longer lists them").count()
}

#[test]
fn while_mail_is_held_over_a_search_needs_no_copy_of_the_index_of_mail_files() {
    let dir = scratch("mail-no-copy");
    let home = dir.join("home");
    let s = MailStandin::new(&home);
    s.handover("1");
    s.mailbox(11, "ACCOUNT-WORK", "Work", "Inbox", "covered");
    for n in 0..24 {
        s.message(4000 + n, &mail_stamp(OCT + n, 11), "ok", &format!("Note {}", n), &format!("A made-up note about the bird shrike{:02} and nothing else.", n), &[]);
        s.details(4000 + n, OCT + n, "Someone", "someone@example.com", 11);
    }
    let mut copy = start(&home, &[("DATASEARCH_LOOK_MS", "150"), ("DATASEARCH_LOCK_BEAT_MS", "100"), ("DATASEARCH_HOLD_OVER_MS", "3600000")]);
    status_with(&mut copy, "Taken in: 24, with 0 attachment(s)");
    // Twenty vanish at once: they are held over.
    s.run("DELETE FROM docs WHERE id >= 4004; DELETE FROM texts WHERE rowid >= 4004; DELETE FROM handover_messages WHERE id >= 4004;");
    status_with(&mut copy, "Held over: 20 message(s) that Mail Files no longer lists.");
    let before = holding_looks(&mut copy);
    assert_eq!(copy.stop(), 0);
    // A copy that looks once an hour: its first look holds them over again, and then it goes by its record.
    let mut copy = start(&home, &[("DATASEARCH_LOOK_MS", "3600000"), ("DATASEARCH_LOCK_BEAT_MS", "100"), ("DATASEARCH_HOLD_OVER_MS", "3600000")]);
    status_with(&mut copy, "Held over: 20 message(s) that Mail Files no longer lists.");
    // The status says so at once, from the record the first copy left. The copy's own first look comes a moment
    // later and copies the index: wait for it, so that it cannot fall while the rights are away.
    wait_until("the copy's own first look has held the twenty over again", 60, || holding_looks(&mut copy) > before);
    assert_eq!(results(&ask(&mut copy, json!({ "query": "shrike02" }))), ["Mail: #4002 \"Note 2\""]);
    let files: Vec<std::path::PathBuf> = ["search.sqlite", "search.sqlite-wal"].iter().map(|f| s.index.join(f)).filter(|p| p.exists()).collect();
    let rights: Vec<u32> = files.iter().map(|p| mode(p)).collect();
    for p in &files {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "shrike02" }));
    for (p, r) in files.iter().zip(&rights) {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(*r)).unwrap();
    }
    assert_eq!(results(&reply), ["Mail: #4002 \"Note 2\""], "the search went by the record and needed no copy of the index: {}", reply);
    assert!(results(&ask(&mut copy, json!({ "query": "shrike09" }))).is_empty(), "and what is held over stays unseen");
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}
