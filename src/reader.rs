// The reader of Box files (since 0.2.0): a program of this project, made
// with Apple's own tools (reader/ in the project), carried beside the engine's own program in the install.
//
// The copy of the engine that does the background work starts it now and then, one round at a time, and waits
// for it: the reader goes through the folders of Box Drive it is given, reads what is new or changed, and writes
// the text into its own folder in the engine's folder (`box`), in the layout Tresorit Files gives its own index.
// The engine then takes that in at its next look, as it takes in the index of Tresorit Files (intake.rs). The
// engine never opens a Box file itself.
//
// This is the second of the two places where the engine starts another program (the first is the Mac's power
// tool, power.rs). It starts this one program only, at the place the settings give, with its arguments named one
// by one: nothing passes through a shell. When the engine stops, or another copy takes the work over, the round
// is ended at once; what the reader had written until then is kept, and the next round goes on from there.
use crate::config::Config;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// The name of the reader's program, beside the engine's own in the install.
pub const PROGRAM: &str = "rust-data-search-reader";

/// The reader's own folder in the engine's folder: its catalog, its texts, its memory and the state of its round.
pub fn folder(data: &Path) -> PathBuf {
    data.join("box")
}

/// The state of the reader's last round, as it wrote it (reader/Sources/Core.swift, RoundState).
#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct State {
    pub v: u32,
    pub reader: String,
    pub when_ms: f64,
    /// "reading", "done", "stopped", "no-box", or "empty" (reader 0.2.3): Box Drive's folder is there but shows no
    /// file, and what was read before is held until `held_until_ms`.
    pub state: String,
    pub why: String,
    pub files: u64,
    pub read: u64,
    pub to_read: u64,
    pub wait_mains: u64,
    pub online_only: u64,
    pub little_text: u64,
    pub not_read: u64,
    pub left_out: BTreeMap<String, u64>,
    /// The repair once after the update from a reader before 0.2.1: "under way", "done" in the round it ended, and
    /// empty when there is none or it ended before. With how many files were read again, how many came out with
    /// another text, and how many are left.
    pub repair: String,
    pub repair_read: u64,
    pub repair_changed: u64,
    pub repair_left: u64,
    /// The files the Mac's text recognition did not answer for (reader 0.2.3): how many, and the first five by name,
    /// each with its reason.
    pub stuck: u64,
    pub stuck_examples: Vec<Stuck>,
    pub held_until_ms: f64,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct Stuck {
    pub path: String,
    pub why: String,
}

pub fn state(data: &Path) -> Option<State> {
    let text = std::fs::read_to_string(folder(data).join("state.json")).ok()?;
    serde_json::from_str::<State>(&text).ok().filter(|s| s.v == 1)
}

impl State {
    /// Until when what was read is held while Box Drive shows no file, for the status and the cover of a search. None
    /// when it shows files.
    pub fn held_while_empty(&self) -> Option<String> {
        (self.state == "empty").then(|| crate::log::stamp_of_time(std::time::UNIX_EPOCH + Duration::from_millis(self.held_until_ms as u64)))
    }
    /// The line for the access log.
    pub fn line(&self) -> String {
        if self.state == "no-box" || self.state == "empty" {
            return format!("not read: {}", self.why);
        }
        let mut parts = vec![format!("{} files in the folders taken, {} read", self.files, self.read)];
        match self.repair.as_str() {
            "under way" => parts.push(format!("the repair after the update: {} file(s) read again so far, {} with another text, {} still to read again", self.repair_read, self.repair_changed, self.repair_left)),
            "done" => parts.push(format!("the repair after the update is done: {} file(s) read again, {} with another text", self.repair_read, self.repair_changed)),
            _ => {}
        }
        if self.to_read > 0 {
            parts.push(format!("{} waiting for the next round", self.to_read));
        }
        if self.wait_mains > 0 {
            parts.push(format!("{} wait for mains power (text recognition)", self.wait_mains));
        }
        if self.online_only > 0 {
            parts.push(format!("{} kept only online and not read", self.online_only));
        }
        if self.little_text > 0 {
            parts.push(format!("{} picture(s) with almost no text left out", self.little_text));
        }
        if self.not_read > 0 {
            parts.push(format!("{} could not be read", self.not_read));
        }
        let left: u64 = self.left_out.values().sum();
        if left > 0 {
            parts.push(format!("{} of kinds that are not read", left));
        }
        parts.join(", ")
    }
}

/// One round of the reader. `recognise`: whether text may be recognised (on mains power only). `stop` ends the
/// round at once. Returns the state the reader wrote, or why the round could not be run.
pub fn round(cfg: &Config, data: &Path, recognise: bool, stop: &dyn Fn() -> bool) -> Result<State, String> {
    let Some(program) = cfg.box_reader.as_ref() else { return Err("no reader of Box files is set".to_string()) };
    if !program.is_file() {
        return Err(format!("the reader of Box files is not at {}", program.display()));
    }
    let mut args: Vec<String> = vec!["--root".into(), cfg.box_root.display().to_string()];
    // All of Box Drive: the reader is given its folder itself, as the one folder to take.
    let take = if cfg.box_folders.is_empty() { vec![".".to_string()] } else { cfg.box_folders.clone() };
    for f in take {
        args.push("--take".into());
        args.push(f);
    }
    for f in &cfg.box_not_indexed {
        args.push("--keep-out".into());
        args.push(f.clone());
    }
    args.extend(["--out".into(), folder(data).display().to_string(), "--recognise".into(), if recognise { "yes" } else { "no" }.into(), "--for".into(), cfg.box_round_s.to_string()]);
    let mut child = Command::new(program).args(&args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|e| format!("the reader of Box files could not be started: {}", e))?;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let mut said = String::new();
                    if let Some(mut err) = child.stderr.take() {
                        use std::io::Read;
                        let _ = err.read_to_string(&mut said);
                    }
                    return Err(format!("the reader of Box files ended with a fault: {}", said.trim()));
                }
                break;
            }
            Ok(None) => {}
            Err(e) => return Err(format!("the reader of Box files could not be followed: {}", e)),
        }
        if stop() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("the round was ended: the engine is stopping, or another copy took the work over".to_string());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    state(data).ok_or_else(|| "the reader of Box files left no state of its round".to_string())
}
