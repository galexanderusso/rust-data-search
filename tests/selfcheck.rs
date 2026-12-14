// Suite 11: the self-check and its gate (the rule: no searching after an update until the
// self-check passes on that Mac).
// Judged: that the engine tries itself by itself at its first start, on made-up documents and mail in a folder
// of its own, and only then takes in and searches; that it leaves a mark, a report, and nothing else; that
// until the check has passed nothing is taken in and every search is refused and logged; that a mark of
// another version or of another computer does not count; that of several copies one runs the check and all
// wait for it; that it can be asked for through the status tool; and that it comes to its end on a battery.
mod common;
use common::*;
use serde_json::{json, Value};
use std::path::Path;

/// The checks of the self-check: on the Mac ten more, for the reader of Box files, which runs on the Mac only.
const CHECKS: usize = if cfg!(target_os = "macos") { 35 } else { 25 };

const LOOK: (&str, &str) = ("DATASEARCH_LOOK_MS", "150");
const BEAT: (&str, &str) = ("DATASEARCH_LOCK_BEAT_MS", "100");
const PASSED: &str = "Self-check: PASSED on this Mac for this version";

/// The made-up words that the self-check uses inside the engine. None of them may be left in the engine's folder.
const WORDS_OF_THE_CHECK: [&str; 5] = ["heronsbill4471", "quillwort9038", "marshwren5526", "siskinfield7715", "dunlinmere6620"];

fn library(s: &Standin) {
    s.documents(&[("Alder Works UK/Notes/wagtail.txt", "A wagtail was seen on the roof of the depot."), ("Alder Works UK/Notes/plover.txt", "The plover nests by the gravel pit.")]);
    s.confirm(&[]);
}

fn log_of(data: &Path) -> String {
    let dir = data.join("log");
    let mut all = String::new();
    for e in std::fs::read_dir(&dir).map(|d| d.flatten().collect::<Vec<_>>()).unwrap_or_default() {
        all.push_str(&std::fs::read_to_string(e.path()).unwrap_or_default());
    }
    all
}

/// This computer as the system names it: (its name, the version of the system, the kind of chip).
fn computer() -> (String, String, String) {
    let mut u: libc::utsname = unsafe { std::mem::zeroed() };
    assert_eq!(unsafe { libc::uname(&mut u) }, 0);
    let text = |field: &[libc::c_char]| unsafe { std::ffi::CStr::from_ptr(field.as_ptr()) }.to_string_lossy().to_string();
    (text(&u.nodename), text(&u.release), text(&u.machine))
}

/// This computer itself as the mark holds it, worked out here from the code of the engine as read: a
/// fingerprint of the identifier the system keeps for the machine, or of its name where there is none.
fn this_computer(name: &str) -> String {
    #[cfg(target_os = "macos")]
    let identifier: Option<Vec<u8>> = {
        let mut id = [0u8; 16];
        let wait = libc::timespec { tv_sec: 5, tv_nsec: 0 };
        (unsafe { libc::gethostuuid(id.as_mut_ptr(), &wait) } == 0 && id.iter().any(|b| *b != 0)).then(|| id.to_vec())
    };
    #[cfg(not(target_os = "macos"))]
    let identifier: Option<Vec<u8>> = std::fs::read_to_string("/etc/machine-id").ok().map(|t| t.trim().as_bytes().to_vec()).filter(|t| !t.is_empty());
    let mut from = b"Rust Data Search: the computer a self-check was passed on\n".to_vec();
    from.extend(identifier.unwrap_or_else(|| format!("by its name: {}", name).into_bytes()));
    sha256_hex(&from)[..32].to_string()
}

#[test]
fn at_its_first_start_the_engine_tries_itself_and_only_then_takes_in_and_searches() {
    let dir = scratch("check-first");
    let home = dir.join("home");
    let s = Standin::new(&home);
    library(&s);
    let data = home.join("RustDataSearch");
    let mut copy = Copy::start(&home, &[LOOK, BEAT]);
    copy.hello();
    let status = status_with(&mut copy, PASSED);
    assert!(status.contains("It is run again by itself after every update of the engine or of macOS."), "{}", status);
    status_with(&mut copy, "Taken in: 2 (");
    // In the log the check stands before the first look at the sources. (The log line of the look is written a
    // moment after its record, which the status report reads: it is waited for.)
    log_with(&mut copy, "| INTAKE   |");
    let log = log_of(&data);
    let lines: Vec<&str> = log.lines().collect();
    let checked = lines.iter().position(|l| l.contains("| CHECK    | (background) | self-check passed: ")).unwrap_or_else(|| panic!("the check is in the log:\n{}", log));
    let looked = lines.iter().position(|l| l.contains("| INTAKE   |")).unwrap_or_else(|| panic!("the first look is in the log:\n{}", log));
    assert!(checked < looked, "the engine tried itself before it took anything in:\n{}", log);
    assert!(lines[checked].contains("the engine takes in and answers searches from now on"), "{}", lines[checked]);

    // What it leaves: its mark, the outcome for the status report, one report, and nothing of its made-up texts.
    assert_eq!(mode(&data.join("self-check-passed.json")), 0o600);
    assert_eq!(mode(&data.join("self-check-last.json")), 0o600);
    assert_eq!(mode(&data.join("self-check")), 0o700);
    let left = listing(&data.join("self-check"));
    assert!(left.len() == 1 && left[0].starts_with("report-"), "one report, and no made-up library left behind: {:?}", left);
    let report = std::fs::read_to_string(data.join("self-check").join(left[0].split(' ').next().unwrap())).unwrap();
    assert!(report.contains(&format!("Rust Data Search {}: self-check on this computer (", env!("CARGO_PKG_VERSION"))), "{}", report);
    assert!(report.contains(&format!("RESULT: PASSED. {0} of {0} checks passed. Took ", CHECKS)), "{}", report);
    assert!(!report.contains("FAIL") && report.lines().filter(|l| l.starts_with("ok    ")).count() == CHECKS, "{}", report);
    assert!(report.contains("What was found on this Mac:") && report.contains("Tresorit Files: its index was found, in the layout the engine knows.") && report.contains("Mail Files: no index was found at"), "{}", report);
    assert!(report.contains("It changed nothing outside the engine's folder."));
    assert!(!report.contains(['\u{2014}', '\u{2015}']), "the report holds no long dash");
    for word in WORDS_OF_THE_CHECK {
        assert!(!on_disk(&data, word), "{} is in no file of the engine's folder", word);
    }
    let mark: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(data.join("self-check-passed.json")).unwrap()).unwrap();
    let (host, system, machine) = computer();
    assert_eq!(mark["computer"].as_str(), Some(this_computer(&host).as_str()), "the mark is tied to this computer itself");
    assert_eq!((mark["version"].as_str(), mark["host"].as_str(), mark["system"].as_str(), mark["machine"].as_str(), mark["checks"].as_u64()), (Some(env!("CARGO_PKG_VERSION")), Some(host.as_str()), Some(system.as_str()), Some(machine.as_str()), Some(CHECKS as u64)));

    // And now it searches.
    let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": "wagtail" }));
    assert!(!is_error && results(&reply) == ["Tresorit: Alder Works UK/Notes/wagtail.txt"], "{}", reply);
    assert_eq!(copy.stop(), 0);

    // A second start on the same Mac with the same version: the mark counts, and the check is not run again.
    let mut copy = Copy::start(&home, &[LOOK, BEAT]);
    copy.hello();
    status_with(&mut copy, PASSED);
    log_with(&mut copy, "does the background work from now on");
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(log_of(&data).matches("| CHECK    |").count(), 1, "{}", log_of(&data));
    let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": "plover" }));
    assert!(!is_error && results(&reply).len() == 1, "{}", reply);

    // Asked for through the status tool, it is run again by the copy that is asked, and its report is shown.
    let (shown, is_error) = copy.call("datasearch_status", json!({ "self_check": true }));
    assert!(!is_error && shown.starts_with(&format!("Rust Data Search {}: self-check on this computer (", env!("CARGO_PKG_VERSION"))), "{}", shown);
    assert!(shown.contains(&format!("RESULT: PASSED. {0} of {0} checks passed.", CHECKS)) && shown.contains("\n----\n") && shown.contains(PASSED), "{}", shown);
    assert!(shown.contains("Meaning: switched off in the settings."), "{}", shown);
    assert!(log_of(&data).contains("| CHECK    | datasearch_status | self-check passed: "), "{}", log_of(&data));
    // Checks that fall into the same second each leave a report of their own. (Found on Linux,
    // where a check takes a tenth of a second, that the report was named by the second alone, so that one
    // took the place of the other.) Three more in a row here: they cannot all fall into seconds of their own.
    let before = listing(&data.join("self-check")).len();
    for _ in 0..3 {
        let (shown, is_error) = copy.call("datasearch_status", json!({ "self_check": true }));
        assert!(!is_error && shown.contains(&format!("RESULT: PASSED. {0} of {0} checks passed.", CHECKS)), "{}", shown);
    }
    let reports = listing(&data.join("self-check"));
    assert_eq!(reports.len(), (before + 3).min(5), "every check left a report of its own, and nothing else: {:?}", reports);
    // The newest five are kept, and no more.
    for _ in 0..2 {
        copy.call("datasearch_status", json!({ "self_check": true }));
    }
    let reports = listing(&data.join("self-check"));
    assert!(reports.len() == 5 && reports.iter().all(|r| r.contains("report-")), "{:?}", reports);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn until_the_self_check_has_passed_nothing_is_taken_in_and_no_search_is_answered() {
    let dir = scratch("check-gate");
    let home = dir.join("home");
    let s = Standin::new(&home);
    library(&s);
    // Something is in the way: where the engine makes the folder for its trial, there is a file. (Made here by
    // hand: on a Mac it would be a disk that is full, or rights that are wrong.)
    let data = home.join("RustDataSearch");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("self-check"), "in the way").unwrap();
    let mut copy = Copy::start(&home, &[LOOK, BEAT]);
    copy.hello();
    let status = status_with(&mut copy, "Self-check: NOT PASSED on this Mac, on ");
    assert!(status.contains("the engine can write in its own folder (a folder for the trial could not be made in"), "{}", status);
    assert!(status.contains("UNTIL IT HAS PASSED THE ENGINE TAKES NOTHING IN AND ANSWERS NO SEARCH."), "{}", status);
    assert!(status.contains("To run it now, call datasearch_status with self_check set to true."), "{}", status);

    // Every search is refused, says why and where to go meanwhile, and is in the log.
    let ask = |copy: &mut Copy| copy.call("datasearch_explore", json!({ "query": "wagtail" }));
    let (reply, is_error) = ask(&mut copy);
    assert!(is_error && reply.starts_with("Nothing was searched: the self-check of the engine did not pass on this Mac ("), "{}", reply);
    assert!(reply.contains("the engine can write in its own folder") && reply.contains("tresorit_search_contents") && reply.contains("mail_search"), "{}", reply);
    assert!(log_of(&data).lines().any(|l| l.contains("| REFUSED  | datasearch_explore | \"wagtail\"; no filters; the self-check of the engine did not pass on this Mac")), "{}", log_of(&data));
    // Nothing was taken in: no record, no index, and the made-up word of the library is in no file but the log.
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert!(copy.status().contains("Tresorit documents: not looked at yet."), "{}", copy.status());
    assert!(!data.join("intake").exists() && !data.join("index").exists(), "{:?}", listing(&data));
    assert!(!log_of(&data).contains("| INTAKE   |"), "{}", log_of(&data));
    // The file of progress says so, so that a watcher can say why nothing moves (since 0.1.19).
    let progress = || -> Value { serde_json::from_str(&std::fs::read_to_string(data.join("progress.json")).unwrap_or_default()).unwrap_or(Value::Null) };
    wait_until("the file of progress says the self-check did not pass", 30, || progress()["self_check"] == "did not pass");

    // A mark does not count when it is of another version of the engine, or of another computer. The right
    // one does. (Written here by hand, to see that it is the mark that opens the gate, and which mark.)
    let (host, system, machine) = computer();
    let here = this_computer(&host);
    let mark_of = |version: &str, host: &str, computer: &str| json!({ "version": version, "host": host, "computer": computer, "system": system, "machine": machine, "when": "2026-11-27 10:00:00", "checks": 24 }).to_string();
    let mark = |version: &str, host: &str| mark_of(version, host, &here);
    // (Refused, and for this reason: a search is refused for other reasons too, such as nothing being taken in.)
    let shut = |copy: &mut Copy| {
        let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": "wagtail" }));
        is_error && reply.starts_with("Nothing was searched: the self-check of the engine")
    };
    std::fs::write(data.join("self-check-passed.json"), mark("0.0.1", &host)).unwrap();
    assert!(shut(&mut copy), "a mark of another version does not count");
    std::fs::write(data.join("self-check-passed.json"), mark_of(env!("CARGO_PKG_VERSION"), &host, "00112233445566778899aabbccddeeff")).unwrap();
    assert!(shut(&mut copy), "a mark of another computer does not count");
    // A mark as 0.1.15 left it, tied to the name alone, does not count either.
    std::fs::write(data.join("self-check-passed.json"), json!({ "version": env!("CARGO_PKG_VERSION"), "host": host, "system": system, "machine": machine, "when": "2026-11-27 10:00:00", "checks": 24 }).to_string()).unwrap();
    assert!(shut(&mut copy), "a mark that does not say which computer does not count");
    std::fs::write(data.join("self-check-passed.json"), mark(env!("CARGO_PKG_VERSION"), &host).replace(&system, "0.0.0-another-system")).unwrap();
    assert!(shut(&mut copy), "a mark made under another version of the system does not count");
    std::fs::write(data.join("self-check-passed.json"), "not a mark at all").unwrap();
    assert!(shut(&mut copy), "a file that is no mark does not count");
    assert!(copy.status().contains("Tresorit documents: not looked at yet."), "and nothing was taken in meanwhile");
    // The right mark opens the gate, and it is the computer that counts, not its name: a laptop takes
    // another name from one network to the next. (Until 0.1.15 the mark was tied to the name.)
    std::fs::write(data.join("self-check-passed.json"), mark(env!("CARGO_PKG_VERSION"), "the-same-mac-under-another-name.local")).unwrap();
    status_with(&mut copy, "Taken in: 2 (");
    let (reply, is_error) = ask(&mut copy);
    assert!(!is_error && results(&reply).len() == 1, "{}", reply);
    wait_until("the file of progress says the self-check passed", 30, || progress()["self_check"] == "passed");
    assert_eq!(copy.stop(), 0);

    // Without a mark again, and with the way clear: asked for through the status tool, the check passes, the
    // report says so, and the engine goes to work.
    // (The copy must not pass the check by itself before it is asked: the file stays in the way while it starts,
    // and it is told to wait an hour before it tries again.)
    std::fs::remove_file(data.join("self-check-passed.json")).unwrap();
    let mut copy = Copy::start(&home, &[LOOK, BEAT, ("DATASEARCH_CHECK_AGAIN_MS", "3600000")]);
    copy.hello();
    status_with(&mut copy, "Self-check: NOT PASSED on this Mac, on ");
    assert!(ask(&mut copy).1);
    std::fs::remove_file(data.join("self-check")).unwrap();
    let (shown, is_error) = copy.call("datasearch_status", json!({ "self_check": true }));
    assert!(!is_error && shown.contains(&format!("RESULT: PASSED. {0} of {0} checks passed.", CHECKS)) && shown.contains(PASSED), "{}", shown);
    let (reply, is_error) = ask(&mut copy);
    assert!(!is_error && results(&reply).len() == 1, "{}", reply);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn of_several_copies_one_tries_itself_and_all_of_them_wait_for_it() {
    let dir = scratch("check-copies");
    let home = dir.join("home");
    let s = Standin::new(&home);
    library(&s);
    let data = home.join("RustDataSearch");
    let mut copies: Vec<Copy> = (0..4).map(|_| Copy::start(&home, &[LOOK, BEAT])).collect();
    for c in copies.iter_mut() {
        c.hello();
    }
    for c in copies.iter_mut() {
        status_with(c, PASSED);
    }
    status_with(&mut copies[0], "Taken in: 2 (");
    for c in copies.iter_mut() {
        let (reply, is_error) = c.call("datasearch_explore", json!({ "query": "wagtail" }));
        assert!(!is_error && results(&reply).len() == 1, "{}", reply);
    }
    assert_eq!(log_of(&data).matches("| CHECK    | (background) | self-check passed: ").count(), 1, "one copy ran the check, and once:\n{}", log_of(&data));
    for c in copies {
        assert_eq!(c.stop(), 0);
    }
    assert_eq!(listing(&data.join("self-check")).len(), 1, "{:?}", listing(&data.join("self-check")));
    s.assert_untouched();
}

#[test]
fn the_self_check_comes_to_its_end_on_a_battery_that_is_nearly_empty() {
    let dir = scratch("check-battery");
    let home = dir.join("home");
    let s = Standin::new(&home);
    library(&s);
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("power-for-the-tests"), "battery 9\n").unwrap();
    let mut copy = Copy::start(&home, &[LOOK, BEAT]);
    copy.hello();
    // The check has passed, although nothing of the real sources is taken in while the battery is that low.
    let status = status_with(&mut copy, PASSED);
    assert!(status.contains("Power: the Mac is on its battery, at 9%. TAKING IN HAS STOPPED"), "{}", status);
    status_with(&mut copy, "Waiting for mains power: 2 document(s).");
    // Searching is not held back by the gate: the question is answered, with what is held (nothing yet).
    let (reply, _) = copy.call("datasearch_explore", json!({ "query": "wagtail" }));
    assert!(!reply.contains("self-check"), "{}", reply);
    std::fs::write(home.join("power-for-the-tests"), "mains\n").unwrap();
    status_with(&mut copy, "Taken in: 2 (");
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn with_the_model_in_use_the_self_check_opens_it_and_tries_it_on_a_made_up_question() {
    let Some(model) = real_model(MODEL_IN_USE) else {
        eprintln!("LEFT OUT: the files of the model in use, {}, are not on this computer (looked in work/model). The self-check with the real model did not run.", MODEL_IN_USE);
        return;
    };
    let dir = scratch("check-model");
    let home = dir.join("home");
    let s = Standin::new(&home);
    library(&s);
    let mut copy = Copy::start(&home, &[LOOK, BEAT, ("DATASEARCH_MEANING", "on"), ("DATASEARCH_MODEL_DIR", model.to_str().unwrap())]);
    copy.hello();
    status_with(&mut copy, PASSED);
    status_with(&mut copy, "Background work: this copy is the one that does it.");
    let (shown, is_error) = copy.call("datasearch_status", json!({ "self_check": true }));
    assert!(!is_error && shown.contains("RESULT: PASSED."), "{}", shown);
    assert!(shown.contains(&format!("Meaning: the model {} was opened. Its three files are the expected ones by their fingerprints, and it read a made-up question sensibly.", MODEL_IN_USE)), "{}", shown);
    assert_eq!(copy.stop(), 0);

    // A model that is not in place is no failure of the check: the engine works on words, and says so.
    let empty = dir.join("no-model-here");
    std::fs::create_dir_all(&empty).unwrap();
    let home = dir.join("home-without");
    let s2 = Standin::new(&home);
    library(&s2);
    let mut copy = Copy::start(&home, &[LOOK, BEAT, ("DATASEARCH_MEANING", "on"), ("DATASEARCH_MODEL_DIR", empty.to_str().unwrap())]);
    copy.hello();
    status_with(&mut copy, PASSED);
    status_with(&mut copy, "Background work: this copy is the one that does it.");
    let (shown, _) = copy.call("datasearch_status", json!({ "self_check": true }));
    assert!(shown.contains("RESULT: PASSED.") && shown.contains("Meaning: NOT IN USE.") && shown.contains("The engine searches by words alone."), "{}", shown);
    let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": "wagtail" }));
    assert!(!is_error && results(&reply).len() == 1, "{}", reply);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
    s2.assert_untouched();
}
