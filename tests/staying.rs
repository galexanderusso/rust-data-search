// Suite 7: what stays and what goes. A text dropped because of a "do not index" list is in no file of the
// engine's folder afterwards; work that was stopped in the middle is taken up where it stood; four copies of the
// engine answer alike while one of them does the work; and on battery the taking in stops when the battery is at 15%.
mod common;
use common::*;
use serde_json::{json, Value};
use std::path::Path;
use std::time::{Duration, Instant};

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

/// A made-up text of about `chars` characters with a word of its own in the middle of it.
fn text_with(word: &str, n: usize, chars: usize) -> String {
    const FILL: [&str; 12] = ["ledger", "harbour", "committee", "valve", "meadow", "tariff", "granite", "relay", "orchard", "invoice", "summit", "lantern"];
    let mut out = String::new();
    let mut i = n * 7;
    while out.len() < chars / 2 {
        out.push_str(FILL[i % 12]);
        out.push(' ');
        i += 5;
    }
    out.push_str(&format!("The word of this text is {} and it stands here once more: {}. ", word, word));
    while out.len() < chars {
        out.push_str(FILL[i % 12]);
        out.push(' ');
        i += 7;
    }
    out
}

#[test]
fn what_is_dropped_because_of_a_do_not_index_list_is_in_no_file_of_the_engine_afterwards() {
    let dir = scratch("stay-disk");
    let home = dir.join("home");
    let t = Standin::new(&home);
    let docs = vec![
        ("Alder Works UK/Vault/keys.txt".to_string(), text_with("Quetzalcoatlus7391", 1, 4000)),
        ("Alder Works UK/Notes/a.txt".to_string(), text_with("Sparrowhawk1001", 2, 4000)),
        ("Alder Works UK/Notes/gone later.txt".to_string(), text_with("Pteranodon5512", 3, 4000)),
        ("Birch Labs/Notes/b.txt".to_string(), text_with("Nightjar1002", 4, 4000)),
    ];
    let write = |docs: &[(String, String)]| {
        let borrowed: Vec<(&str, &str)> = docs.iter().map(|(p, x)| (p.as_str(), x.as_str())).collect();
        t.documents(&borrowed);
    };
    write(&docs);
    t.confirm(&[]);
    let m = MailStandin::new(&home);
    m.message(4001, &mail_stamp(1791028800, 7), "ok", "Private", &text_with("Wkjq8848xzv", 5, 3000), &[("private.pdf", "read", &text_with("Ichthyornis4420", 6, 3000))]);
    m.message(4002, &mail_stamp(1791028800, 7), "ok", "Ordinary", &text_with("Goldcrest1003", 7, 3000), &[]);
    m.handover("1");
    m.mailbox(11, "ACCOUNT-WORK", "Work", "Inbox", "covered");
    m.mailbox(12, "ACCOUNT-WORK", "Work", "Private", "covered");
    m.details(4001, 1791028800, "A", "a@example.com", 12);
    m.details(4002, 1791028800, "B", "b@example.com", 11);
    // The index is tidied of ordinary deletions as soon as there are any, instead of once a day.
    let mut copy = start(&home, &[("DATASEARCH_TIDY_MS", "1")]);
    status_with(&mut copy, "Taken in: 4 (");
    status_with(&mut copy, "Taken in: 2, with 1 attachment(s)");
    let engine = home.join("RustDataSearch");
    // The test can see a text on disk at all: each word is found in the files of the index now. (The index
    // keeps its texts packed: a word is written out in full unless a piece of it was seen a little earlier,
    // and "Archaeopteryx" was once cut in two because "rcha" also stands in "orchard". So the word of the
    // message shares no piece with the words around it.)
    for word in ["Quetzalcoatlus7391", "Pteranodon5512", "Wkjq8848xzv", "Ichthyornis4420", "Sparrowhawk1001"] {
        assert!(on_disk(&engine.join("index"), word), "{} is in the files of the index while the engine holds it", word);
    }
    assert!(!on_disk(&engine.join("intake"), "Quetzalcoatlus7391") && !on_disk(&engine.join("log"), "Quetzalcoatlus7391"), "the records and the log never held a word of a text");

    // The folder goes on the list, and the mailbox is no longer covered.
    t.confirm(&["Alder Works UK/Vault"]);
    m.mailbox(12, "ACCOUNT-WORK", "Work", "Private", "not-indexed");
    status_with(&mut copy, "Taken in: 3 (");
    status_with(&mut copy, "Taken in: 1, with 0 attachment(s)");
    log_with(&mut copy, "| INTAKE   | Mail Files | 0 newly taken in, 1 dropped");
    for word in ["Quetzalcoatlus7391", "Wkjq8848xzv", "Ichthyornis4420"] {
        assert!(!on_disk(&engine, word), "{} is in no file of the engine's folder any more", word);
    }
    assert!(on_disk(&engine.join("index"), "Sparrowhawk1001") && on_disk(&engine.join("index"), "Goldcrest1003"), "what was not dropped is still there");
    assert_eq!(results(&ask(&mut copy, json!({ "query": "sparrowhawk1001 goldcrest1003" }))).len(), 2);
    assert!(results(&ask(&mut copy, json!({ "query": "quetzalcoatlus7391 wkjq8848xzv ichthyornis4420" }))).is_empty());

    // A document is deleted in Tresorit in the ordinary way: with the tidying set to "at once", it leaves the disk too.
    let rest: Vec<(String, String)> = docs.iter().filter(|(p, _)| !p.contains("gone later")).cloned().collect();
    t.remove(&t.text_file("Alder Works UK/Notes/gone later.txt"));
    t.remove(&t.text_file("Alder Works UK/Notes/gone later.txt").with_extension("fold"));
    write(&rest);
    status_with(&mut copy, "Readable documents in Tresorit Files: 3. Taken in: 2 (");
    log_with(&mut copy, "| INTAKE   | Tresorit Files | 0 newly taken in, 1 dropped");
    assert!(!on_disk(&engine, "Pteranodon5512"), "the deleted document is in no file of the engine's folder");
    assert_eq!(copy.stop(), 0);
    t.assert_untouched();
    m.assert_untouched();
}

/// The number after "Taken in: " in the lines of the status report about Tresorit.
fn taken_in(status: &str) -> Option<usize> {
    let line = status.lines().find(|l| l.contains("Readable documents in Tresorit Files:"))?;
    let after = line.split("Taken in: ").nth(1)?;
    after.split(' ').next()?.replace(',', "").parse().ok()
}

/// The number at the head of the last line of the access log about a look at Tresorit Files.
fn last_newly_taken(log: &str) -> usize {
    let line = log.lines().filter(|l| l.contains("| INTAKE   | Tresorit Files |") && l.contains("newly taken in")).last().expect("a line of a look");
    line.split("| Tresorit Files | ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap()
}

#[test]
fn work_stopped_in_the_middle_is_taken_up_where_it_stood_and_not_begun_again() {
    const DOCS: usize = 1600;
    for way in ["abruptly", "in the ordinary way"] {
        let mut proved = false;
        // The stop must fall in the middle of the taking in. If the computer is so fast that it has finished
        // before the test can stop it, the test tries again with longer documents.
        for chars in [3_000usize, 12_000, 40_000] {
            let dir = scratch(&format!("stay-resume-{}-{}", if way == "abruptly" { "kill" } else { "stop" }, chars));
            let home = dir.join("home");
            let s = Standin::new(&home);
            let docs: Vec<(String, String)> = (0..DOCS).map(|i| (format!("Alder Works UK/Bulk/{:02}/document {:04}.txt", i / 100, i), text_with(&format!("warbler{:04}", i), i, chars))).collect();
            let borrowed: Vec<(&str, &str)> = docs.iter().map(|(p, x)| (p.as_str(), x.as_str())).collect();
            s.documents(&borrowed);
            s.confirm(&[]);
            let mut copy = start(&home, &[]);
            let started = Instant::now();
            let mut seen = 0usize;
            while started.elapsed() < Duration::from_secs(120) {
                seen = taken_in(&copy.status()).unwrap_or(0);
                if seen >= 500 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            if seen == 0 || seen >= DOCS {
                copy.kill();
                continue; // not caught in the middle: longer documents
            }
            let data = home.join("RustDataSearch");
            if way == "abruptly" {
                copy.kill(); // as when the Mac loses power or the Claude app is quit by force
            } else {
                assert_eq!(copy.stop(), 0, "the engine ends when the Claude app closes it, also in the middle of its work");
            }
            let held = record(&data)["docs"].as_object().unwrap().len();
            assert!(held >= seen && held < DOCS, "what was taken in before the stop is kept ({} seen, {} held), and the work was not finished", seen, held);

            let mut copy = start(&home, &[]);
            let status = status_with(&mut copy, "Taken in: 1,600 (");
            assert!(status.contains("Texts held in the word index: 1,600"), "{}", status);
            // The line only the look after the stop can write: the stopped look's own line also says "1600 readable".
            let log = log_with(&mut copy, &format!("| Tresorit Files | {} newly taken in,", DOCS - held));
            let lines: Vec<&str> = log.lines().filter(|l| l.contains("| INTAKE   | Tresorit Files |") && l.contains("newly taken in")).collect();
            // The first look that ran to its end wrote its line: after an abrupt stop there is none from before.
            let after_the_stop = last_newly_taken(&log);
            assert_eq!(after_the_stop, DOCS - held, "after the stop only what was still missing was taken in ({} held before): {:?}", held, lines);
            assert!(!on_disk(&data.join("log"), "all start empty"), "nothing was begun again");
            for i in [0usize, 499, 500, 1599] {
                assert_eq!(results(&ask(&mut copy, json!({ "query": format!("warbler{:04}", i) }))).len(), 1, "document {} is found", i);
            }
            assert_eq!(copy.stop(), 0);
            s.assert_untouched();
            proved = true;
            break;
        }
        assert!(proved, "the taking in could not be stopped in the middle ({}), even with long documents: the test proves nothing on this computer", way);
    }
}

#[test]
fn four_copies_answer_alike_while_one_of_them_does_the_work() {
    let dir = scratch("stay-copies");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let docs: Vec<(String, String)> = (0..40).map(|i| (format!("Alder Works UK/Notes/note {:02}.txt", i), text_with(&format!("dunlin{:02}", i), i, 1500))).collect();
    let write = |docs: &[(String, String)]| {
        let borrowed: Vec<(&str, &str)> = docs.iter().map(|(p, x)| (p.as_str(), x.as_str())).collect();
        s.documents(&borrowed);
    };
    write(&docs);
    s.confirm(&[]);
    let mut copies: Vec<Copy> = (0..4).map(|_| start(&home, &[])).collect();
    status_with(&mut copies[0], "Taken in: 40 (");
    let workers = copies.iter_mut().map(|c| c.status()).filter(|st| st.contains("Background work: this copy is the one that does it.")).count();
    assert_eq!(workers, 1, "one copy does the work");
    let answers: Vec<Vec<String>> = copies.iter_mut().map(|c| results(&ask(c, json!({ "query": "dunlin07 dunlin31 ledger", "limit": 5 })))).collect();
    assert_eq!(answers[0].len(), 5);
    assert!(answers.iter().all(|a| *a == answers[0]), "the four copies give the same list in the same order: {:?}", answers);
    // The source changes: every copy sees it, whichever of them did the work.
    let mut more = docs.clone();
    more.push(("Alder Works UK/Notes/new.txt".to_string(), text_with("Redshank9000", 99, 1500)));
    write(&more);
    for c in copies.iter_mut() {
        wait_until("every copy finds the new document", 60, || results(&ask(c, json!({ "query": "redshank9000" }))) == ["Tresorit: Alder Works UK/Notes/new.txt"]);
    }
    let log = log_with(&mut copies[3], "| 1 newly taken in, 0 dropped");
    assert_eq!(log.matches("| WORKER   |").count(), 1, "the work did not change hands: {}", log);
    assert_eq!(log.matches("40 newly taken in").count(), 1, "the forty documents were taken in once, not once by each copy");
    for c in copies.drain(..) {
        assert_eq!(c.stop(), 0);
    }
    s.assert_untouched();
}

#[test]
fn on_battery_the_taking_in_goes_on_until_the_battery_is_at_15_per_cent_and_then_stops_and_says_so() {
    let dir = scratch("stay-power");
    let home = dir.join("home");
    let power = home.join("power");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(&power, "battery 80\n").unwrap();
    let s = Standin::new(&home);
    let mut docs: Vec<(String, String)> = (0..60).map(|i| (format!("Alder Works UK/Notes/note {:02}.txt", i), text_with(&format!("avocet{:02}", i), i, 800))).collect();
    let write = |docs: &[(String, String)]| {
        let borrowed: Vec<(&str, &str)> = docs.iter().map(|(p, x)| (p.as_str(), x.as_str())).collect();
        s.documents(&borrowed);
    };
    write(&docs);
    s.confirm(&[]);
    let m = MailStandin::new(&home);
    let post = |from: i64, to: i64| {
        for id in from..to {
            m.message(5000 + id, &mail_stamp(1791028800 + id, 7), "ok", &format!("Note {}", id), &text_with(&format!("plover{:02}", id), id as usize, 500), &[]);
        }
    };
    post(0, 55);
    let mut copy = start(&home, &[("DATASEARCH_POWER_FILE", power.to_str().unwrap()), ("DATASEARCH_MAIL_WITHOUT_TABLE", "for-the-tests-only")]);

    // On battery, well above 15%: everything is taken in, however much it is.
    let status = status_with(&mut copy, "Taken in: 60 (");
    assert!(status.contains("Power: the Mac is on its battery, at 80%. Taking in goes on until the battery is at 15%, and then stops until the Mac is plugged in."), "{}", status);
    status_with(&mut copy, "Taken in: 55, with 0 attachment(s)");
    assert!(!copy.status().contains("Waiting for mains power"));

    // The battery reaches 15%: what is new from now on is not taken in, and the engine says so wherever it speaks.
    std::fs::write(&power, "battery 15\n").unwrap();
    for i in 60..65 {
        docs.push((format!("Alder Works UK/Notes/note {:02}.txt", i), text_with(&format!("avocet{:02}", i), i, 800)));
    }
    write(&docs);
    post(55, 58);
    let status = status_with(&mut copy, "Waiting for mains power: 5 document(s).");
    assert!(status.contains("Readable documents in Tresorit Files: 65. Taken in: 60 ("), "{}", status);
    assert!(status.contains("Power: the Mac is on its battery, at 15%. TAKING IN HAS STOPPED until the Mac is plugged in, because the battery is at 15% or below. Searching goes on."), "{}", status);
    status_with(&mut copy, "Waiting for mains power: 3 message(s).");
    log_with(&mut copy, "| 0 newly taken in, 0 dropped, 0 kept out by the \"do not index\" list, 0 waiting for the next look; 65 readable in Tresorit Files; 0 new text(s); 5 wait for mains power");
    log_with(&mut copy, "| POWER    | (background) | the Mac is on its battery, at 15%: taking in has stopped until the Mac is plugged in");
    let reply = ask(&mut copy, json!({ "query": "avocet07 plover07 avocet62 plover56" }));
    assert_eq!(results(&reply).len(), 2, "what is held goes on being searched, and what waits is not found: {}", reply);
    assert!(reply.contains("5 more waiting for mains power (the battery is at 15% or below, so taking in has stopped: tell the user)"), "every reply says so in its cover: {}", reply);
    assert!(reply.contains("3 more waiting for mains power"), "{}", reply);
    // It stays stopped look after look, and the log says it once.
    std::thread::sleep(Duration::from_millis(800));
    let (log, _) = copy.call("datasearch_access_log", json!({ "lines": 500 }));
    assert_eq!(log.matches("| POWER    |").count(), 1, "{}", log);
    assert!(copy.status().contains("Taken in: 60 ("));

    // One per cent above the stopping point is not the stopping point.
    std::fs::write(&power, "battery 16\n").unwrap();
    status_with(&mut copy, "Taken in: 65 (");
    status_with(&mut copy, "Taken in: 58, with 0 attachment(s)");
    log_with(&mut copy, "| POWER    | (background) | the battery no longer holds the engine back: taking in goes on");
    assert!(!copy.status().contains("Waiting for mains power"));

    // Nearly empty, and then plugged in: the charge does not matter on mains power.
    std::fs::write(&power, "battery 4\n").unwrap();
    docs.push(("Alder Works UK/Notes/late.txt".to_string(), text_with("Stonechat7007", 700, 800)));
    write(&docs);
    status_with(&mut copy, "Waiting for mains power: 1 document(s).");
    std::fs::write(&power, "mains\n").unwrap();
    let status = status_with(&mut copy, "Taken in: 66 (");
    assert!(status.contains("Power: the Mac is on mains power."), "{}", status);
    assert_eq!(results(&ask(&mut copy, json!({ "query": "stonechat7007" }))).len(), 1);

    // A charge that cannot be read stops nothing: the engine does not guess that the battery is low.
    std::fs::write(&power, "battery\n").unwrap();
    docs.push(("Alder Works UK/Notes/later.txt".to_string(), text_with("Wheatear8008", 800, 800)));
    write(&docs);
    let status = status_with(&mut copy, "Taken in: 67 (");
    assert!(status.contains("Power: the Mac is on its battery, and its charge could not be read. Taking in goes on."), "{}", status);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
    m.assert_untouched();
}

#[test]
fn when_the_battery_reaches_15_per_cent_in_the_middle_of_a_look_the_taking_in_stops_there() {
    const DOCS: usize = 1600;
    let mut proved = false;
    // The battery must run down while the look is under way. If the computer is so fast that the look is over
    // before the test can let it run down, the test tries again with longer documents.
    for chars in [3_000usize, 12_000, 40_000] {
        let dir = scratch(&format!("stay-power-middle-{}", chars));
        let home = dir.join("home");
        let power = home.join("power");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(&power, "battery 60\n").unwrap();
        let s = Standin::new(&home);
        let docs: Vec<(String, String)> = (0..DOCS).map(|i| (format!("Alder Works UK/Bulk/{:02}/document {:04}.txt", i / 100, i), text_with(&format!("pipit{:04}", i), i, chars))).collect();
        let borrowed: Vec<(&str, &str)> = docs.iter().map(|(p, x)| (p.as_str(), x.as_str())).collect();
        s.documents(&borrowed);
        s.confirm(&[]);
        let mut copy = start(&home, &[("DATASEARCH_POWER_FILE", power.to_str().unwrap())]);
        let started = Instant::now();
        let mut seen = 0usize;
        while started.elapsed() < Duration::from_secs(120) {
            seen = taken_in(&copy.status()).unwrap_or(0);
            if seen >= 500 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if seen == 0 || seen >= DOCS {
            copy.kill();
            continue;
        }
        std::fs::write(&power, "battery 15\n").unwrap();
        let status = status_with(&mut copy, "Waiting for mains power: ");
        let held = taken_in(&status).unwrap();
        if held >= DOCS {
            copy.kill();
            continue; // the look was over before the battery ran down: longer documents
        }
        assert!(held >= seen, "what was taken in before the battery ran down is kept ({} seen, {} held)", seen, held);
        assert!(status.contains(&format!("Waiting for mains power: {} document(s).", intake_number(DOCS - held))), "everything that was still to do waits, and nothing else: {} held of {}:\n{}", held, DOCS, status);
        assert!(!status.contains("A look is under way"), "the look came to its end: {}", status);
        assert_eq!(results(&ask(&mut copy, json!({ "query": "pipit0000" }))).len(), 1, "what was taken in is searched");
        // Plugged in: the rest follows, and only the rest.
        std::fs::write(&power, "mains\n").unwrap();
        status_with(&mut copy, "Taken in: 1,600 (");
        // The line only the look after the plug went in can write: the looks on the battery also say "0 waiting
        // for the next look; 1600 readable".
        let log = log_with(&mut copy, &format!("| Tresorit Files | {} newly taken in,", DOCS - held));
        let taken: Vec<usize> = log.lines().filter(|l| l.contains("| INTAKE   | Tresorit Files |") && l.contains("newly taken in")).map(|l| l.split("| Tresorit Files | ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap()).filter(|n| *n > 0).collect();
        assert_eq!(taken, [held, DOCS - held], "two looks took something in: the one the battery stopped, and the one after the plug went in");
        assert_eq!(copy.stop(), 0);
        s.assert_untouched();
        proved = true;
        break;
    }
    assert!(proved, "the battery could not be made to run down in the middle of a look, even with long documents: the test proves nothing on this computer");
}

/// A number as the status report writes it.
fn intake_number(n: usize) -> String {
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

#[test]
fn an_index_ahead_of_its_record_is_made_good_and_an_index_behind_its_record_starts_empty() {
    let dir = scratch("stay-disagree");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let docs: Vec<(String, String)> = (0..30).map(|i| (format!("Alder Works UK/Notes/note {:02}.txt", i), text_with(&format!("curlew{:02}", i), i, 1200))).collect();
    let write = |docs: &[(String, String)]| {
        let borrowed: Vec<(&str, &str)> = docs.iter().map(|(p, x)| (p.as_str(), x.as_str())).collect();
        s.documents(&borrowed);
    };
    write(&docs);
    s.confirm(&[]);
    let data = home.join("RustDataSearch");
    let mut copy = start(&home, &[]);
    status_with(&mut copy, "Taken in: 30 (");
    assert_eq!(copy.stop(), 0);

    // 1. The state a stop leaves when it falls between the saving of the index and the saving of the record:
    // the index holds texts that the record does not name. Made here by taking ten documents out of the
    // record by hand. (Two of the ten are also taken out of Tresorit, so that nobody names their texts.)
    let file = data.join("intake").join("tresorit.json");
    let mut rec: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    for i in 0..10 {
        rec["docs"].as_object_mut().unwrap().remove(&format!("Alder Works UK/Notes/note {:02}.txt", i)).expect("the document was in the record");
    }
    rec["last"]["seen"] = json!("");
    std::fs::write(&file, rec.to_string()).unwrap();
    for i in 0..2 {
        s.remove(&s.text_file(&docs[i].0));
        s.remove(&s.text_file(&docs[i].0).with_extension("fold"));
    }
    write(&docs[2..]);
    let mut copy = start(&home, &[]);
    let log = log_with(&mut copy, "| 8 newly taken in, 0 dropped, 0 kept out by the \"do not index\" list, 0 waiting for the next look; 28 readable in Tresorit Files; 0 new text(s)");
    assert!(!log.contains("all start empty"), "an index that is ahead of its record is no reason to begin again:\n{}", log);
    let status = status_with(&mut copy, "Taken in: 28 (");
    assert!(status.contains("Texts held in the word index: 28"), "the two texts that nobody names any more were taken out: {}", status);
    assert_eq!(results(&ask(&mut copy, json!({ "query": "curlew05" }))).len(), 1);
    assert!(results(&ask(&mut copy, json!({ "query": "curlew00 curlew01" }))).is_empty());
    assert_eq!(copy.stop(), 0);

    // 2. The other way round cannot be made good: the record names texts that the index does not hold (here
    // the index is removed altogether). Then all start empty, the log says so, and everything is taken in again.
    std::fs::remove_dir_all(data.join("index")).unwrap();
    let mut copy = start(&home, &[]);
    let log = log_with(&mut copy, "| 28 newly taken in, 0 dropped, 0 kept out by the \"do not index\" list, 0 waiting for the next look; 28 readable in Tresorit Files; 28 new text(s)");
    assert!(log.contains("| INTAKE   | the engine's own index | the word index and the engine's records did not tell the same story: all start empty and everything is taken in again"), "{}", log);
    assert_eq!(results(&ask(&mut copy, json!({ "query": "curlew05 curlew29" }))).len(), 2);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}
