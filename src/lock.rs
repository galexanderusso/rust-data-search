// One worker across EVERY running copy of the engine.
//
// The Claude app starts several copies of the engine at once. Only one of them may do the background work
// (taking text in, and later the pass of the meaning model). The others use what it builds, which they pick up
// from disk. The copies never talk to each other: the lock is a small file in the engine's folder that names the
// copy holding it. A lock left behind by a copy that has stopped is recognised and cleared: either its process
// no longer exists, or it has stopped renewing the lock for a long time. (The same design as lib/lock.js of
// Tresorit Files.)
use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

pub enum Holder {
    Me,
    Other { pid: u32, since: String },
    Nobody,
}

pub struct WorkerLock {
    file: Option<PathBuf>,
    me: String,
    stale: Duration,
    holding: AtomicBool,
}

fn process_exists(pid: u32) -> bool {
    if pid == 0 || pid > i32::MAX as u32 {
        return false;
    }
    // Signal 0 sends nothing: it only asks whether the process is there.
    let r = unsafe { libc::kill(pid as libc::pid_t, 0) };
    r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

fn age(file: &PathBuf) -> Option<Duration> {
    let modified = fs::metadata(file).ok()?.modified().ok()?;
    Some(SystemTime::now().duration_since(modified).unwrap_or(Duration::ZERO))
}

/// What the lock file says: (process number, tag of the copy, since when).
fn read(file: &PathBuf) -> Option<(u32, String, String)> {
    let text = fs::read_to_string(file).ok()?;
    let mut parts = text.trim().splitn(3, ' ');
    let pid = parts.next()?.parse().ok()?;
    let tag = parts.next()?.to_string();
    let since = parts.next().unwrap_or("").to_string();
    Some((pid, tag, since))
}

impl WorkerLock {
    pub fn new(dir: Option<PathBuf>, stale_ms: u64) -> WorkerLock {
        let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        WorkerLock {
            file: dir.map(|d| d.join("worker.lock")),
            me: format!("{}.{:x}", std::process::id(), nanos),
            stale: Duration::from_millis(stale_ms),
            holding: AtomicBool::new(false),
        }
    }

    pub fn holding(&self) -> bool {
        self.holding.load(Ordering::SeqCst)
    }

    fn abandoned(&self, file: &PathBuf) -> bool {
        match read(file) {
            Some((pid, _, _)) => !process_exists(pid) || age(file).map(|a| a > self.stale).unwrap_or(false),
            // Created but never signed: a copy was stopped at that very instant.
            None => age(file).map(|a| a > Duration::from_millis(2000)).unwrap_or(false),
        }
    }

    /// Clears an abandoned lock. Only one copy at a time may do this (it holds the ".break" marker meanwhile),
    /// and it looks again before removing. Without that, two copies that both saw the same abandoned lock could
    /// each remove it: the second would remove the lock the first had just taken.
    fn clear_abandoned(&self, file: &PathBuf) {
        let breaker = PathBuf::from(format!("{}.break", file.display()));
        match fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&breaker) {
            Ok(_) => {
                if self.abandoned(file) {
                    let _ = fs::remove_file(file);
                }
                let _ = fs::remove_file(&breaker);
            }
            Err(_) => {
                // A marker left by a copy that was stopped at that very instant is removed after a few seconds.
                if age(&breaker).map(|a| a > Duration::from_millis(5000)).unwrap_or(false) {
                    let _ = fs::remove_file(&breaker);
                }
            }
        }
    }

    fn try_take(&self, file: &PathBuf) -> bool {
        match fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(file) {
            Ok(mut f) => {
                let line = format!("{} {} {}\n", std::process::id(), self.me, crate::log::stamp());
                f.write_all(line.as_bytes()).is_ok()
            }
            Err(_) => false,
        }
    }

    /// Takes the lock when it is free or abandoned, and renews it when this copy holds it.
    /// Returns true when this copy has just become the worker.
    pub fn tick(&self) -> bool {
        let Some(file) = self.file.as_ref() else { return false };
        if self.holding() {
            let mine = read(file).map(|(_, tag, _)| tag == self.me).unwrap_or(false);
            if mine {
                if let Ok(f) = fs::OpenOptions::new().write(true).open(file) {
                    let _ = f.set_modified(SystemTime::now());
                }
            } else {
                // This copy was held up for so long that another one took the work over. One worker is enough.
                self.holding.store(false, Ordering::SeqCst);
            }
            return false;
        }
        if file.exists() {
            if !self.abandoned(file) {
                return false;
            }
            self.clear_abandoned(file);
        }
        if self.try_take(file) {
            self.holding.store(true, Ordering::SeqCst);
            return true;
        }
        false
    }

    pub fn holder(&self) -> Holder {
        let Some(file) = self.file.as_ref() else { return Holder::Nobody };
        match read(file) {
            Some((_, tag, _)) if tag == self.me => Holder::Me,
            Some((pid, _, since)) => Holder::Other { pid, since },
            None => Holder::Nobody,
        }
    }

    /// Gives the lock back when this copy stops, so that another copy can take the work over at once.
    pub fn release(&self) {
        let Some(file) = self.file.as_ref() else { return };
        if self.holding.swap(false, Ordering::SeqCst) && read(file).map(|(_, tag, _)| tag == self.me).unwrap_or(false) {
            let _ = fs::remove_file(file);
        }
    }
}
