// One model for all the copies of the engine.
//
// Only the copy that does the background work holds the model in memory. A copy that needs a question turned
// into its row of numbers does not open the model itself. It writes the question into a small file in the
// engine's own folder; the copy with the model writes the row into a file beside it; the asking copy reads the
// row and both files are removed. No connection of any kind is opened: the copies meet in a folder.
//
//   index/meaning/ask/<name>.q   the question, as text
//   index/meaning/ask/<name>.a   the answer: the row, four bytes a number
//   index/meaning/ask/<name>.e   or the reason why there is no answer, as text
// Each file is written whole under another name and then given its name, so that nobody reads half a file.
// The folder is for this user only. A question is the same text that goes into the access log.
//
// When no answer comes in time (the copy with the model is busy taking text in, or has just stopped and no
// other copy has taken its place yet), the asking copy searches by words alone and says so.
use crate::config::Config;
use crate::meaning::Kind;
use crate::pass::Slot;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

pub fn folder(data: &Path) -> PathBuf {
    data.join("index").join("meaning").join("ask")
}

fn write_whole(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = PathBuf::from(format!("{}.tmp", file.display()));
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
    f.write_all(bytes)?;
    drop(f);
    std::fs::rename(&tmp, file)
}

/// Asks the copy that holds the model for the row of a question. Waits up to `cfg.ask_wait_ms`.
pub fn ask(cfg: &Config, data: &Path, question: &str, numbers: usize) -> Result<Vec<f32>, String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = folder(data);
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(|e| format!("the folder for questions cannot be made: {}", e))?;
    let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let name = format!("{}-{}-{:x}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst), nanos);
    let (q, a, e) = (dir.join(format!("{}.q", name)), dir.join(format!("{}.a", name)), dir.join(format!("{}.e", name)));
    write_whole(&q, question.as_bytes()).map_err(|err| format!("the question could not be handed over: {}", err))?;
    let tidy = || {
        for f in [&q, &a, &e] {
            let _ = std::fs::remove_file(f);
        }
    };
    let started = Instant::now();
    loop {
        if let Ok(bytes) = std::fs::read(&a) {
            tidy();
            if bytes.len() != numbers * 4 {
                return Err("the answer of the copy that holds the model was not a row of the expected length".to_string());
            }
            return Ok(bytes.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect());
        }
        if let Ok(why) = std::fs::read_to_string(&e) {
            tidy();
            return Err(why);
        }
        if started.elapsed().as_millis() as u64 >= cfg.ask_wait_ms {
            tidy();
            let seconds = if cfg.ask_wait_ms % 1000 == 0 { format!("{}", cfg.ask_wait_ms / 1000) } else { format!("{:.1}", cfg.ask_wait_ms as f64 / 1000.0) };
            return Err(format!("the copy of the engine that holds the model did not answer within {} seconds (it may be busy)", seconds));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Answers the questions that wait in the folder. Called often by the copy that does the background work, and
/// by no other. Returns how many were answered.
pub fn serve(cfg: &Config, data: &Path, slot: &Mutex<Slot>) -> usize {
    let dir = folder(data);
    let Ok(entries) = std::fs::read_dir(&dir) else { return 0 };
    let mut waiting: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|x| x.to_str()) == Some("q") {
            waiting.push(path);
        } else if let Ok(meta) = entry.metadata() {
            // An answer that was never fetched, or half a file left by a stop: removed after a minute.
            let old = meta.modified().ok().and_then(|t| t.elapsed().ok()).map(|d| d > Duration::from_secs(60)).unwrap_or(false);
            if old {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    waiting.sort();
    let mut answered = 0;
    for q in waiting {
        let Ok(question) = std::fs::read_to_string(&q) else { continue };
        let row = slot.lock().unwrap_or_else(|e| e.into_inner()).rows(cfg, &[question], Kind::Question);
        let written = match row {
            Ok(rows) if rows.len() == 1 => {
                let bytes: Vec<u8> = rows[0].iter().flat_map(|x| x.to_le_bytes()).collect();
                write_whole(&q.with_extension("a"), &bytes)
            }
            Ok(_) => write_whole(&q.with_extension("e"), b"the model gave no row for the question"),
            Err(why) => write_whole(&q.with_extension("e"), why.as_bytes()),
        };
        let _ = std::fs::remove_file(&q);
        if written.is_ok() {
            answered += 1;
        }
    }
    answered
}
