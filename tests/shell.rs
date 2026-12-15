// Suite 1: the shell of the engine. Each test starts the real program on made-up folders under work/ and judges
// its replies and the files on disk. Nothing here touches a real folder: every copy gets a made-up home folder,
// and its own settings and nothing else from the environment. The helpers are in tests/common.
mod common;
use common::*;
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

const LONG_DASHES: [char; 2] = ['\u{2014}', '\u{2015}'];

#[test]
fn it_introduces_itself_and_offers_the_three_tools_word_for_word() {
    let dir = scratch("introduces");
    let mut copy = Copy::start(&dir.join("home"), &[]);
    let hello = copy.hello();
    assert_eq!(hello["protocolVersion"], json!("2025-06-18"));
    assert_eq!(hello["serverInfo"]["name"], json!("rust-data-search"));
    assert_eq!(hello["serverInfo"]["version"], json!(env!("CARGO_PKG_VERSION")));
    let instructions = hello["instructions"].as_str().unwrap();
    for word in ["tresorit_search_contents", "mail_search", "tresorit_read_file", "mail_read_message", "macfiles_read", "macfiles_find", "never proof"] {
        assert!(instructions.contains(word), "the instructions name {}", word);
    }
    let tools = copy.request("tools/list", json!({}))["result"]["tools"].clone();
    let names: Vec<&str> = tools.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["datasearch_explore", "datasearch_status", "datasearch_access_log"]);
    for t in tools.as_array().unwrap() {
        assert_eq!(t["annotations"]["readOnlyHint"], json!(true), "every tool is read only");
    }

    // The tool list and the instructions are compared word for word with the recorded ones. A change of wording
    // made on purpose is recorded with: sh tools/check.sh record
    let now = serde_json::to_string_pretty(&json!({ "instructions": instructions, "tools": tools })).unwrap() + "\n";
    let recorded = project().join("tools").join("expected").join("tool-list.json");
    if std::env::var("DATASEARCH_RECORD").is_ok() {
        std::fs::write(&recorded, &now).unwrap();
    }
    let before = std::fs::read_to_string(&recorded).expect("tools/expected/tool-list.json exists");
    assert!(before == now, "the tool list or the instructions differ from the recorded wording (tools/expected/tool-list.json)");

    // An app that asks for a revision of the protocol the engine does not know is offered the newest it knows.
    let mut other = Copy::start(&dir.join("home"), &[]);
    let reply = other.request("initialize", json!({ "protocolVersion": "1999-01-01", "capabilities": {}, "clientInfo": { "name": "suite", "version": "0" } }));
    assert_eq!(reply["result"]["protocolVersion"], json!("2025-11-25"));
    assert_eq!(copy.stop(), 0);
    assert_eq!(other.stop(), 0);
}

#[test]
fn the_installer_sheet_agrees_with_the_program() {
    let manifest: Value = serde_json::from_str(&std::fs::read_to_string(project().join("connector").join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["version"], json!(env!("CARGO_PKG_VERSION")), "the version in connector/manifest.json");
    assert_eq!(manifest["server"]["type"], json!("binary"));
    let dir = scratch("sheet");
    let mut copy = Copy::start(&dir.join("home"), &[]);
    copy.hello();
    let tools = copy.request("tools/list", json!({}))["result"]["tools"].clone();
    let offered: Vec<&str> = tools.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    let listed: Vec<&str> = manifest["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(offered, listed, "the tools named in connector/manifest.json are the tools the program offers");
    // Box (since 0.2.0): the two settings reach the program. "Box folders to take" has no value of its own (since
    // 0.2.2): left empty, all of Box Drive is read (since 0.2.3), and "none" reads nothing of Box.
    let env = &manifest["server"]["mcp_config"]["env"];
    assert_eq!((env["DATASEARCH_BOX_FOLDERS"].as_str(), env["DATASEARCH_BOX_NOT_INDEXED"].as_str()), (Some("${user_config.box_folders}"), Some("${user_config.box_not_indexed}")), "{}", env);
    let settings = &manifest["user_config"];
    assert_eq!((settings["box_folders"]["type"].as_str(), settings["box_folders"].get("default")), (Some("string"), None), "{}", settings);
    assert_eq!(manifest["license"], json!("MIT"), "the licence, as in the installer sheet of the other connectors");
    assert_eq!((settings["box_not_indexed"]["type"].as_str(), settings["box_not_indexed"]["default"].as_str()), (Some("string"), Some("")), "{}", settings);
    let out = Command::new(program()).arg("--version").env_clear().output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), env!("CARGO_PKG_VERSION"));
}

#[test]
fn the_folder_is_made_in_the_home_folder_and_is_for_this_user_only() {
    let dir = scratch("folder");
    let home = dir.join("home");
    let mut copy = Copy::start(&home, &[]);
    copy.hello();
    let status = status_with(&mut copy, "Self-check: PASSED on this Mac for this version");
    let folder = home.join("RustDataSearch");
    assert!(status.contains(&format!("Rust Data Search {}", env!("CARGO_PKG_VERSION"))));
    assert!(status.contains(&format!("Engine folder: {}", folder.display())), "{}", status);
    assert!(status.contains("This build searches by words and by meaning, and tries itself before it does (step 9 of the build)"));
    assert!(status.contains("Power: the Mac is on mains power."));
    assert!(status.contains("Not covered by any search of this engine: every Tresorit folder on the \"do not index\" list, every mailbox that Mail Files does not mark as covered, and all mail while Mail Files provides no hand-over table."));
    assert_eq!(mode(&folder), 0o700);
    assert_eq!(mode(&folder.join("log")), 0o700);
    assert_eq!(copy.stop(), 0);

    // A setting the Claude app left unfilled counts as not set, and "~" stands for the home folder.
    let mut copy = Copy::start(&home, &[("DATASEARCH_DATA_DIR", "${user_config.data_folder}")]);
    copy.hello();
    assert!(copy.status().contains(&format!("Engine folder: {}", folder.display())));
    assert_eq!(copy.stop(), 0);
    let mut copy = Copy::start(&home, &[("DATASEARCH_DATA_DIR", "~/Elsewhere/Engine")]);
    copy.hello();
    assert!(copy.status().contains(&format!("Engine folder: {}", home.join("Elsewhere").join("Engine").display())));
    assert_eq!(copy.stop(), 0);

    // A folder that was there before with wider rights is closed to others.
    let wide = dir.join("wide");
    std::fs::create_dir_all(&wide).unwrap();
    std::fs::set_permissions(&wide, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut copy = Copy::start(&home, &[("DATASEARCH_DATA_DIR", wide.to_str().unwrap())]);
    copy.hello();
    copy.status();
    assert_eq!(mode(&wide), 0o700);
    assert_eq!(copy.stop(), 0);
}

#[test]
fn a_search_is_refused_and_the_refusal_is_logged_without_any_excerpt() {
    let dir = scratch("refusal");
    let home = dir.join("home");
    let data = dir.join("engine");
    let mut copy = Copy::start(&home, &[("DATASEARCH_DATA_DIR", data.to_str().unwrap())]);
    copy.hello();
    // The self-check and the first look at the sources write their lines by themselves: wait for them, so that
    // the lines can be counted.
    wait_until("the first look at both sources is in the log", 60, || copy.call("datasearch_access_log", json!({})).0.matches("| INTAKE   |").count() == 2);
    let (text, is_error) = copy.call("datasearch_explore", json!({ "query": "the dispute with\nAlder Works since September", "source": "mail", "after": "2026-09-01", "limit": 5 }));
    assert!(is_error, "when nothing is covered the question is refused: that is not the same as nothing found");
    assert!(text.starts_with("Nothing was searched for"), "{}", text);
    assert!(text.contains("mail is not covered at this moment"), "{}", text);
    assert!(text.contains("tresorit_search_contents") && text.contains("mail_search"), "the refusal names the connectors' exact search");
    assert!(text.contains("Cover: Tresorit documents: NOT COVERED") && text.contains("Mail: NOT COVERED. No index of Mail Files was found at"), "the refusal states the cover: {}", text);
    assert!(text.contains("This is not an answer to the question."));
    // The same without naming a source: there is no index of Tresorit Files in this made-up home folder.
    let (text, is_error) = copy.call("datasearch_explore", json!({ "query": "heron" }));
    assert!(is_error && text.contains("neither Tresorit documents nor mail are covered at this moment"), "{}", text);
    assert!(text.contains("No index of Tresorit Files was found at"), "{}", text);
    let (text, is_error) = copy.call("datasearch_explore", json!({ "query": "   " }));
    assert!(is_error && text.contains("No question was given"));

    let month = std::fs::read_dir(data.join("log")).unwrap().flatten().map(|e| e.path()).find(|p| p.file_name().unwrap().to_str().unwrap().starts_with("access-")).expect("a log file");
    assert_eq!(mode(&month), 0o600, "the log holds the questions: it is for this user only");
    let log = std::fs::read_to_string(&month).unwrap();
    let refused: Vec<&str> = log.lines().filter(|l| l.contains("| REFUSED  | datasearch_explore |")).collect();
    assert_eq!(refused.len(), 3, "{}", log);
    assert!(refused[0].contains("\"the dispute with Alder Works since September\""), "the question is in the log, on one line: {}", refused[0]);
    assert!(refused[0].contains("source=mail, after=2026-09-01, limit=5"), "the filters are in the log: {}", refused[0]);
    assert!(refused[0].contains("nothing was searched: mail is not covered at this moment"), "{}", refused[0]);
    for line in log.lines() {
        let b = line.as_bytes();
        assert!(b.len() > 22 && b[4] == b'-' && b[10] == b' ' && &line[19..22] == " | ", "every line begins with the date and the time: {}", line);
    }

    let (shown, is_error) = copy.call("datasearch_access_log", json!({ "lines": 1 }));
    assert!(!is_error);
    assert!(shown.contains("(1 of 7 lines, the newest last)"), "{}", shown);
    assert!(shown.lines().last().unwrap().contains("no question was given"));
    let (shown, _) = copy.call("datasearch_access_log", json!({}));
    assert!(shown.contains("Alder Works"));
    let (shown, is_error) = copy.call("datasearch_access_log", json!({ "month": "1999-01" }));
    assert!(!is_error && shown.contains("holds no lines"));
    let (shown, is_error) = copy.call("datasearch_access_log", json!({ "month": "../../x" }));
    assert!(is_error && shown.contains("is not a month"));
    // Looking at the status or at the log is not itself written to the log.
    assert_eq!(std::fs::read_to_string(&month).unwrap().lines().count(), 7);
    assert_eq!(copy.stop(), 0);
}

#[test]
fn a_folder_in_icloud_in_a_synced_place_or_in_tresorit_is_refused() {
    let dir = scratch("synced");
    let home = dir.join("home");
    // Documents and Desktop as well: iCloud keeps both synced when its "Desktop & Documents Folders" is on.
    let places = [home.join("Library").join("Mobile Documents"), home.join("Library").join("CloudStorage"), home.join("Tresors"), home.join("Documents"), home.join("Desktop")];
    for place in &places {
        std::fs::create_dir_all(place).unwrap();
    }
    // Also reached through a link from an innocent-looking name.
    let link = home.join("Looks Local");
    std::os::unix::fs::symlink(&places[0], &link).unwrap();
    let asked = [places[0].join("Engine"), places[1].join("Drive").join("Engine"), places[2].join("Personal").join("Engine"), link.join("Engine"), home.join("a").join("..").join("Tresors").join("Engine"), places[3].join("Engine"), places[4].join("Work").join("Engine")];
    let before = listing(&home);
    for folder in &asked {
        let mut copy = Copy::start(&home, &[("DATASEARCH_DATA_DIR", folder.to_str().unwrap())]);
        copy.hello();
        let status = copy.status();
        assert!(status.contains("Engine folder: NOT IN USE"), "{}: {}", folder.display(), status);
        assert!(status.contains("synced to a cloud service"), "{}", status);
        let (text, is_error) = copy.call("datasearch_explore", json!({ "query": "anything" }));
        assert!(is_error && text.contains("is not working on this Mac"), "{}", text);
        let (text, is_error) = copy.call("datasearch_access_log", json!({}));
        assert!(is_error && text.contains("is not working on this Mac"), "{}", text);
        assert_eq!(copy.stop(), 0);
    }
    assert_eq!(listing(&home), before, "nothing was made in a refused place, nor anywhere else in the home folder");

    let mut copy = Copy::start(&home, &[("DATASEARCH_DATA_DIR", "not/a/full/path")]);
    copy.hello();
    assert!(copy.status().contains("is not a full path"));
    assert_eq!(copy.stop(), 0);
    assert_eq!(listing(&home), before);
}

#[test]
fn of_several_copies_one_does_the_background_work_and_another_takes_over_when_it_stops() {
    let dir = scratch("copies");
    let home = dir.join("home");
    let data = dir.join("engine");
    let settings = [("DATASEARCH_DATA_DIR", data.to_str().unwrap()), ("DATASEARCH_LOCK_BEAT_MS", "100"), ("DATASEARCH_LOCK_STALE_MS", "60000")];
    let mut copies: Vec<Copy> = (0..4).map(|_| Copy::start(&home, &settings)).collect();
    for c in copies.iter_mut() {
        c.hello();
    }
    let lock = data.join("worker.lock");
    wait_until("one copy takes the lock", 60, || lock.exists() && std::fs::read_to_string(&lock).map(|t| t.ends_with('\n')).unwrap_or(false));
    std::thread::sleep(Duration::from_millis(400));
    let workers: Vec<usize> = (0..4).filter(|i| copies[*i].status().contains("this copy is the one that does it")).collect();
    assert_eq!(workers.len(), 1, "exactly one copy does the background work");
    let worker_pid = copies[workers[0]].pid();
    for (i, c) in copies.iter_mut().enumerate() {
        if i != workers[0] {
            assert!(c.status().contains(&format!("done by another copy of the engine (process {},", worker_pid)));
        }
    }
    assert_eq!(mode(&lock), 0o600);

    // The worker is stopped abruptly. Its lock stays behind, and one of the others clears it and takes over.
    let worker = copies.remove(workers[0]);
    worker.kill();
    assert!(lock.exists(), "a copy stopped abruptly leaves its lock behind");
    wait_until("another copy takes the work over", 60, || std::fs::read_to_string(&lock).map(|t| !t.starts_with(&format!("{} ", worker_pid)) && t.ends_with('\n')).unwrap_or(false));
    std::thread::sleep(Duration::from_millis(400));
    let workers: Vec<usize> = (0..3).filter(|i| copies[*i].status().contains("this copy is the one that does it")).collect();
    assert_eq!(workers.len(), 1, "again exactly one copy does the background work");

    // The new worker stops in the ordinary way: it gives the lock back, and one of the two left takes it.
    let second_pid = copies[workers[0]].pid();
    let second = copies.remove(workers[0]);
    assert_eq!(second.stop(), 0);
    wait_until("the next copy takes the work over", 60, || std::fs::read_to_string(&lock).map(|t| !t.starts_with(&format!("{} ", second_pid)) && t.ends_with('\n')).unwrap_or(false));
    // Of the two left, the one that is not the worker stops first, so that no further taking over follows.
    std::thread::sleep(Duration::from_millis(400));
    let third = (0..2).find(|i| copies[*i].status().contains("this copy is the one that does it")).expect("one of the two left is the worker");
    let idle = copies.remove(1 - third);
    assert_eq!(idle.stop(), 0);
    assert!(lock.exists(), "a copy that is not the worker leaves the lock alone when it stops");
    for c in copies.drain(..) {
        assert_eq!(c.stop(), 0);
    }
    assert!(!lock.exists(), "when every copy has stopped in the ordinary way no lock is left");
    let log: String = std::fs::read_dir(data.join("log")).unwrap().flatten().map(|e| std::fs::read_to_string(e.path()).unwrap()).collect();
    assert_eq!(log.lines().filter(|l| l.contains("| WORKER   |")).count(), 3, "each taking over is one line in the log:\n{}", log);
    assert!(!data.join("worker.lock.break").exists());
}

#[test]
fn a_lock_left_behind_is_cleared_and_a_lock_in_use_is_respected() {
    let dir = scratch("locks");
    let home = dir.join("home");
    let me = std::process::id();

    // 1. Left by a process that no longer exists: taken at once.
    let data = dir.join("gone");
    std::fs::create_dir_all(&data).unwrap();
    let mut gone = Command::new(program()).arg("--version").env_clear().stdout(Stdio::null()).spawn().unwrap();
    let gone_pid = gone.id();
    gone.wait().unwrap();
    std::fs::write(data.join("worker.lock"), format!("{} left.behind 2026-01-01 00:00:00\n", gone_pid)).unwrap();
    let mut copy = Copy::start(&home, &[("DATASEARCH_DATA_DIR", data.to_str().unwrap()), ("DATASEARCH_LOCK_BEAT_MS", "100")]);
    copy.hello();
    wait_until("the lock of a process that is gone is taken", 60, || std::fs::read_to_string(data.join("worker.lock")).map(|t| t.starts_with(&format!("{} ", copy.pid()))).unwrap_or(false));
    assert!(copy.status().contains("this copy is the one that does it"));
    assert_eq!(copy.stop(), 0);

    // 2. Held by a process that is alive and renews it: respected, and left exactly as it is.
    let data = dir.join("held");
    std::fs::create_dir_all(&data).unwrap();
    let held = format!("{} someone.else 2026-01-01 00:00:00\n", me);
    std::fs::write(data.join("worker.lock"), &held).unwrap();
    let mut copy = Copy::start(&home, &[("DATASEARCH_DATA_DIR", data.to_str().unwrap()), ("DATASEARCH_LOCK_BEAT_MS", "100"), ("DATASEARCH_LOCK_STALE_MS", "60000")]);
    copy.hello();
    std::thread::sleep(Duration::from_millis(700));
    assert!(copy.status().contains(&format!("done by another copy of the engine (process {}, since 2026-01-01 00:00:00)", me)));
    assert_eq!(std::fs::read_to_string(data.join("worker.lock")).unwrap(), held);
    assert_eq!(copy.stop(), 0);
    assert_eq!(std::fs::read_to_string(data.join("worker.lock")).unwrap(), held, "a copy that stops never removes a lock that is not its own");

    // 3. Held by a process that is alive but has not renewed it for a long time: taken over.
    let data = dir.join("stale");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("worker.lock"), &held).unwrap();
    let old = SystemTime::now() - Duration::from_secs(600);
    std::fs::OpenOptions::new().write(true).open(data.join("worker.lock")).unwrap().set_modified(old).unwrap();
    let mut copy = Copy::start(&home, &[("DATASEARCH_DATA_DIR", data.to_str().unwrap()), ("DATASEARCH_LOCK_BEAT_MS", "100"), ("DATASEARCH_LOCK_STALE_MS", "5000")]);
    copy.hello();
    wait_until("a lock not renewed for a long time is taken over", 60, || std::fs::read_to_string(data.join("worker.lock")).map(|t| t.starts_with(&format!("{} ", copy.pid()))).unwrap_or(false));
    assert_eq!(copy.stop(), 0);
}

#[test]
fn a_message_that_makes_no_sense_gets_an_error_and_the_engine_goes_on() {
    let dir = scratch("nonsense");
    let mut copy = Copy::start(&dir.join("home"), &[]);
    copy.hello();
    copy.send_line("this is not a message");
    let reply = copy.read_message();
    assert_eq!(reply["error"]["code"], json!(-32700));
    assert_eq!(reply["id"], Value::Null);
    copy.send_line("[]");
    assert_eq!(copy.read_message()["error"]["code"], json!(-32600));
    copy.send_line("42");
    assert_eq!(copy.read_message()["error"]["code"], json!(-32600));
    assert_eq!(copy.request("resources/list", json!({}))["error"]["code"], json!(-32601));
    assert_eq!(copy.request("tools/call", json!({ "name": "datasearch_delete_everything", "arguments": {} }))["error"]["code"], json!(-32602));
    // Arguments of the wrong kind do no harm.
    let (text, is_error) = copy.call("datasearch_explore", json!({ "query": 12, "limit": "many" }));
    assert!(is_error && text.contains("\"limit\" must be a whole number"), "{}", text);
    let (text, is_error) = copy.call("datasearch_explore", json!({ "query": 12 }));
    assert!(is_error && text.contains("No question was given"), "{}", text);
    let (_, is_error) = copy.call("datasearch_access_log", json!({ "lines": -5, "month": 7 }));
    assert!(!is_error);
    // Two questions in one line are answered in one line.
    copy.send_line(&json!([{ "jsonrpc": "2.0", "id": "a", "method": "ping" }, { "jsonrpc": "2.0", "method": "notifications/cancelled" }, { "jsonrpc": "2.0", "id": "b", "method": "ping" }]).to_string());
    let both = copy.read_message();
    assert_eq!(both.as_array().unwrap().len(), 2);
    assert_eq!(copy.request("ping", json!({}))["result"], json!({}));
    assert_eq!(copy.stop(), 0);
}

#[test]
fn nothing_is_written_outside_the_engine_folder_and_no_reply_holds_a_long_dash() {
    let dir = scratch("outside");
    let home = dir.join("home");
    std::fs::create_dir_all(home.join("TresoritConnector").join("index")).unwrap();
    std::fs::write(home.join("TresoritConnector").join("index").join("catalog.json"), "{\"v\":3,\"entries\":{}}").unwrap();
    std::fs::create_dir_all(home.join("MailFilesConnector").join("index")).unwrap();
    std::fs::write(home.join("MailFilesConnector").join("index").join("search.sqlite"), "stand-in").unwrap();
    // A stand-in for the Tresorit folder and for Mail's own folder, where they lie on a Mac: the engine has
    // no business in either, and must leave both exactly as they are.
    std::fs::create_dir_all(home.join("Tresors").join("Household Papers")).unwrap();
    std::fs::write(home.join("Tresors").join("Household Papers").join("made-up.txt"), "a made-up document").unwrap();
    std::fs::create_dir_all(home.join("Library").join("Mail").join("V10")).unwrap();
    std::fs::write(home.join("Library").join("Mail").join("V10").join("made-up.emlx"), "a made-up message").unwrap();
    let before = listing(&home);
    let before_exact: Vec<String> = [exact_state(&home.join("Tresors")), exact_state(&home.join("Library"))].concat();
    let mut copy = Copy::start(&home, &[]);
    let hello = copy.hello();
    let mut texts = vec![hello["instructions"].as_str().unwrap().to_string(), copy.request("tools/list", json!({}))["result"]["tools"].to_string()];
    texts.push(copy.status());
    texts.push(copy.call("datasearch_status", json!({ "self_check": true })).0);
    texts.push(copy.call("datasearch_explore", json!({ "query": "anything at all" })).0);
    texts.push(copy.call("datasearch_explore", json!({})).0);
    texts.push(copy.call("datasearch_access_log", json!({})).0);
    texts.push(copy.call("datasearch_access_log", json!({ "month": "x" })).0);
    // The stand-in index of Tresorit Files has no confirmed list: the engine looks at it and takes nothing.
    texts.push(status_with(&mut copy, "Tresorit documents: NOT COVERED"));
    assert_eq!(copy.stop(), 0);
    for t in &texts {
        assert!(!t.contains(LONG_DASHES), "a reply holds a long dash: {}", t);
    }
    let after: Vec<String> = listing(&home).into_iter().filter(|l| !l.starts_with("RustDataSearch/")).collect();
    assert_eq!(after, before, "outside its own folder the engine made and changed nothing");
    assert_eq!([exact_state(&home.join("Tresors")), exact_state(&home.join("Library"))].concat(), before_exact, "the Tresorit folder and Mail's folder are as they were, to the date and the fingerprint of every file");
    let own: Vec<String> = listing(&home.join("RustDataSearch")).into_iter().filter(|l| l.ends_with('/') && l.matches('/').count() == 1).collect();
    assert_eq!(own, ["index/", "intake/", "log/", "self-check/"], "its own folder holds the word index, the record of what it took in, the log, and the reports of its self-check");
}
