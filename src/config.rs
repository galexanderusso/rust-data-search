// Settings: where the engine keeps its own files on this Mac, and the few timings the tests shorten.
//
// The engine's folder holds the index, the log and the model of this Mac. It must be on this Mac's own disk:
// a folder inside iCloud, inside another synced place or inside the Tresorit folder is refused, because the
// index gives back most of the text it was built from and the log holds the questions.
use std::fs;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct Config {
    /// The engine's folder, ready to use. None when it was refused or could not be made.
    pub data_dir: Option<PathBuf>,
    /// Why the folder is not used, in words for the user.
    pub refused: Option<String>,
    pub lock_beat_ms: u64,
    pub lock_stale_ms: u64,
    /// The index that Tresorit Files keeps: read, never written.
    pub tresorit_index: PathBuf,
    /// The index that Mail Files keeps: read, never written, and never opened where it lies.
    pub mail_index: PathBuf,
    /// Taking in mail although Mail Files does not provide its hand-over table. For the tests only: without
    /// the table the engine cannot keep to the mail "do not index" list. Never set in real use.
    pub mail_without_table: bool,
    /// For the tests alone: a search by meaning alone may be asked for, so that the three ways can be compared
    /// (tests/quality.rs). Not in the installer sheet, and never set in real use.
    pub test_meaning_alone: bool,
    /// How long documents or messages that vanish in great number at once are kept, in case the connector is
    /// rebuilding its index and they come back.
    pub hold_over_ms: u64,
    /// How long ordinary deletions may stay in the files of the index before it is written anew without them.
    /// (What is dropped because of a "do not index" list never waits.)
    pub tidy_ms: u64,
    /// Search by meaning: switched on unless the settings say otherwise. Off, the engine works fully on words.
    pub meaning: bool,
    /// The model in use, by its name: one of those the engine knows (meaning.rs). Left out, it is the model in
    /// use (meaning::IN_USE). Named otherwise, no model is used and the engine works on words. The
    /// setting is for measuring the other model, by hand and in the tests: it is not in the installer sheet.
    pub model_name: String,
    /// Where the three files of the model lie on this Mac. The engine never fetches them.
    pub model_dir: PathBuf,
    /// The stand-in for the model, and how slow it is to be. For the tests only: see pass.rs.
    pub toy_model: bool,
    pub toy_slow_ms: u64,
    /// How long a copy waits for the copy that holds the model to turn its question into numbers.
    pub ask_wait_ms: u64,
    /// How long the model stays in memory when nobody uses it.
    pub model_idle_ms: u64,
    /// How long the pass of the model works at a stretch before it lets the taking in have its turn.
    pub pass_stretch_ms: u64,
    /// How often the copy that does the background work looks at the sources.
    pub look_ms: u64,
    /// Box Drive's folder on this Mac. Read only by the reader of Box files, never by the engine itself.
    pub box_root: PathBuf,
    /// The folders of Box Drive to take in, by their names inside it. Empty: all of Box Drive is taken in, every
    /// folder and the files at its top (unless the setting says "none", below).
    pub box_folders: Vec<String>,
    /// The setting "Box folders to take" says "none", in any capitals: Box is not read, and everything held of it
    /// leaves the engine at its next look.
    pub box_let_go: bool,
    /// Folders inside those not to index: never read.
    pub box_not_indexed: Vec<String>,
    /// The reader of Box files: beside the engine's own program in the install. None where a test says "none".
    pub box_reader: Option<PathBuf>,
    /// How often the reader goes through the folders when it last found nothing more to read, and how long one
    /// round of it may read.
    pub box_every_ms: u64,
    pub box_round_s: u64,
    /// For the tests alone: the copy that does the background work starts no round of the reader, so that a test
    /// can write what a reader would have written. The self-check still tries the reader. Not in the installer
    /// sheet, and never set in real use.
    pub box_rounds: bool,
    /// Whether the engine waits for its self-check before it takes anything in or answers a search (check.rs).
    /// Always so, but for the trial copy that the self-check itself sets up on made-up texts.
    pub gate: bool,
    /// Whether a low battery stops the taking in. Always so, but for the trial copy of the self-check: its few
    /// made-up texts cost nothing, and the check must come to its end on a battery as well.
    pub mind_battery: bool,
    /// How long the copy that does the background work waits before it runs a self-check again that did not pass.
    pub check_again_ms: u64,
}

/// A setting as the Claude app hands it over: empty, or still holding the app's own placeholder, counts as not set.
fn clean(value: Option<String>) -> Option<String> {
    let v = value?.trim().to_string();
    if v.is_empty() || v.contains("${") {
        None
    } else {
        Some(v)
    }
}

impl Config {
    /// "Box folders to take" is empty and does not say "none": all of Box Drive is taken in.
    pub fn box_all(&self) -> bool {
        self.box_folders.is_empty() && !self.box_let_go
    }

    /// Box is to be read: folders are named, or all of Box Drive is taken and its folder is on this Mac. Whether
    /// that folder is there is the one thing the engine itself asks of Box Drive: it opens nothing in it.
    pub fn box_wanted(&self) -> bool {
        !self.box_folders.is_empty() || (self.box_all() && self.box_root.is_dir())
    }
}

/// A list of folders as the installer hands it over: names separated by ";", each inside Box Drive's folder.
fn folder_list(value: Option<String>) -> Vec<String> {
    clean(value).map(|v| v.split(';').map(|f| f.trim().trim_matches('/').to_string()).filter(|f| !f.is_empty()).collect()).unwrap_or_default()
}

fn number(name: &str, usual: u64) -> u64 {
    clean(std::env::var(name).ok()).and_then(|v| v.parse().ok()).filter(|n| *n > 0).unwrap_or(usual)
}

fn expand_home(value: &str, home: &Path) -> PathBuf {
    if value == "~" {
        home.to_path_buf()
    } else if let Some(rest) = value.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(value)
    }
}

/// The path with every link followed, as far as it exists. What does not exist yet is kept as written,
/// with "." and ".." taken out, so that a folder still to be made is judged by where it would really lie.
pub fn real_path(p: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                plain.pop();
            }
            other => plain.push(other.as_os_str()),
        }
    }
    let mut existing = plain.clone();
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(real) = fs::canonicalize(&existing) {
            let mut out = real;
            for part in rest.iter().rev() {
                out.push(part);
            }
            return out;
        }
        match existing.file_name() {
            Some(name) => {
                rest.push(name.to_os_string());
                existing.pop();
            }
            None => return plain,
        }
    }
}

fn inside(p: &Path, parent: &Path) -> bool {
    p == parent || p.starts_with(parent)
}

/// The synced place the folder lies in, if any, and what is to be said of that place.
fn synced_place(dir: &Path, home: &Path) -> Option<(PathBuf, &'static str)> {
    let real = real_path(dir);
    let places = [home.join("Library").join("Mobile Documents"), home.join("Library").join("CloudStorage"), home.join("Tresors")];
    // Documents and Desktop are on the Mac's own disk, and iCloud keeps both synced when its "Desktop &
    // Documents Folders" is switched on. Whether it is cannot be read reliably, so neither is used. (Since
    // 0.1.16.)
    let maybe = [home.join("Documents"), home.join("Desktop")];
    let always = places.iter().map(|p| (p, "which is synced to a cloud service"));
    let at_times = maybe.iter().map(|p| (p, "which iCloud keeps synced to a cloud service when its \"Desktop & Documents Folders\" is switched on"));
    for (place, what) in always.chain(at_times) {
        let real_place = real_path(place);
        if inside(&real, &real_place) || inside(&real, place) || inside(dir, place) {
            return Some((place.clone(), what));
        }
    }
    None
}

fn make_private_dir(dir: &Path) -> std::io::Result<()> {
    fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    // The folder is for this user only, also when it was there before with wider rights.
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
}

impl Config {
    pub fn from_env() -> Config {
        let home = clean(std::env::var("DATASEARCH_HOME_DIR").ok())
            .or_else(|| clean(std::env::var("HOME").ok()))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"));
        let usual = home.join("RustDataSearch");
        let asked_dir = match clean(std::env::var("DATASEARCH_DATA_DIR").ok()) {
            Some(v) => expand_home(&v, &home),
            None => usual,
        };
        let tresorit_data = match clean(std::env::var("DATASEARCH_TRESORIT_DATA_DIR").ok()) {
            Some(v) => expand_home(&v, &home),
            None => home.join("TresoritConnector"),
        };
        let mail_data = match clean(std::env::var("DATASEARCH_MAIL_DATA_DIR").ok()) {
            Some(v) => expand_home(&v, &home),
            None => home.join("MailFilesConnector"),
        };
        let model_name = clean(std::env::var("DATASEARCH_MODEL").ok()).unwrap_or_else(|| crate::meaning::IN_USE.name.to_string());
        // "none", in any capitals, as the whole setting: Box is let go (see box_let_go).
        let box_let_go = clean(std::env::var("DATASEARCH_BOX_FOLDERS").ok()).map(|v| v.eq_ignore_ascii_case("none")).unwrap_or(false);
        let mut cfg = Config {
            mail_index: mail_data.join("index"),
            mail_without_table: clean(std::env::var("DATASEARCH_MAIL_WITHOUT_TABLE").ok()).as_deref() == Some("for-the-tests-only"),
            test_meaning_alone: clean(std::env::var("DATASEARCH_TEST_MEANING_ALONE").ok()).as_deref() == Some("for-the-tests-only"),
            tresorit_index: tresorit_data.join("index"),
            meaning: !matches!(clean(std::env::var("DATASEARCH_MEANING").ok()).map(|v| v.to_lowercase()).as_deref(), Some("false") | Some("0") | Some("no") | Some("off")),
            model_dir: match clean(std::env::var("DATASEARCH_MODEL_DIR").ok()) {
                Some(v) => expand_home(&v, &home),
                None => asked_dir.join("model").join(&model_name),
            },
            model_name,
            toy_model: clean(std::env::var("DATASEARCH_TEST_MODEL").ok()).as_deref() == Some("stand-in-for-the-tests"),
            toy_slow_ms: clean(std::env::var("DATASEARCH_TEST_MODEL_SLOW_MS").ok()).and_then(|v| v.parse().ok()).unwrap_or(0),
            pass_stretch_ms: number("DATASEARCH_PASS_STRETCH_MS", 2_000),
            ask_wait_ms: number("DATASEARCH_ASK_WAIT_MS", 8_000),
            model_idle_ms: number("DATASEARCH_MODEL_IDLE_MS", 10 * 60 * 1000),
            look_ms: number("DATASEARCH_LOOK_MS", 60_000),
            box_root: match clean(std::env::var("DATASEARCH_BOX_ROOT").ok()) {
                Some(v) => expand_home(&v, &home),
                None => home.join("Library").join("CloudStorage").join("Box-Box"),
            },
            box_folders: if box_let_go { Vec::new() } else { folder_list(std::env::var("DATASEARCH_BOX_FOLDERS").ok()) },
            box_let_go,
            box_not_indexed: folder_list(std::env::var("DATASEARCH_BOX_NOT_INDEXED").ok()),
            box_reader: match clean(std::env::var("DATASEARCH_BOX_READER").ok()) {
                Some(v) if v == "none" => None,
                Some(v) => Some(expand_home(&v, &home)),
                None => std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(crate::reader::PROGRAM))),
            },
            box_every_ms: number("DATASEARCH_BOX_EVERY_MS", 10 * 60 * 1000),
            box_round_s: number("DATASEARCH_BOX_ROUND_S", 600),
            box_rounds: clean(std::env::var("DATASEARCH_TEST_NO_BOX_ROUNDS").ok()).as_deref() != Some("for-the-tests-only"),
            gate: true,
            mind_battery: true,
            check_again_ms: number("DATASEARCH_CHECK_AGAIN_MS", 10 * 60 * 1000),
            hold_over_ms: number("DATASEARCH_HOLD_OVER_MS", 2 * 60 * 60 * 1000),
            tidy_ms: number("DATASEARCH_TIDY_MS", 24 * 60 * 60 * 1000),
            data_dir: None,
            refused: None,
            lock_beat_ms: number("DATASEARCH_LOCK_BEAT_MS", 2000),
            lock_stale_ms: number("DATASEARCH_LOCK_STALE_MS", 120_000),
        };
        if !asked_dir.is_absolute() {
            cfg.refused = Some(format!("the engine's folder is set to \"{}\", which is not a full path. Set a full path in the settings, or leave the setting empty for a folder named RustDataSearch in the home folder.", asked_dir.display()));
            return cfg;
        }
        if let Some((place, what)) = synced_place(&asked_dir, &home) {
            cfg.refused = Some(format!("the engine's folder {} is inside {}, {}. The index and the log must stay on this Mac's own disk. Set another folder in the settings, or leave the setting empty for a folder named RustDataSearch in the home folder.", asked_dir.display(), place.display(), what));
            return cfg;
        }
        let made = make_private_dir(&asked_dir).and_then(|_| make_private_dir(&asked_dir.join("log")));
        match made {
            Ok(()) => cfg.data_dir = Some(asked_dir),
            Err(e) => cfg.refused = Some(format!("the engine's folder {} cannot be made or used: {}", asked_dir.display(), e)),
        }
        cfg
    }

    /// The settings of the trial copy that the self-check sets up inside the engine's own folder: every
    /// folder it knows lies under `sandbox`, it has no model, and it neither waits for a self-check nor minds
    /// the battery. The engine's own folder of the trial is made here.
    pub fn for_trial(&self, sandbox: &Path) -> std::io::Result<Config> {
        let data = sandbox.join("engine");
        make_private_dir(&data)?;
        make_private_dir(&data.join("log"))?;
        Ok(Config {
            data_dir: Some(data.clone()),
            refused: None,
            lock_beat_ms: self.lock_beat_ms,
            lock_stale_ms: self.lock_stale_ms,
            tresorit_index: sandbox.join("TresoritConnector").join("index"),
            mail_index: sandbox.join("MailFilesConnector").join("index"),
            mail_without_table: false,
            test_meaning_alone: false,
            hold_over_ms: self.hold_over_ms,
            tidy_ms: self.tidy_ms,
            meaning: false,
            model_name: self.model_name.clone(),
            model_dir: data.join("model"),
            toy_model: false,
            toy_slow_ms: 0,
            ask_wait_ms: self.ask_wait_ms,
            model_idle_ms: self.model_idle_ms,
            pass_stretch_ms: self.pass_stretch_ms,
            look_ms: self.look_ms,
            box_root: sandbox.join("Box-Box"),
            box_folders: vec![crate::check::BOX_FOLDER.to_string()],
            box_let_go: false,
            box_not_indexed: vec![crate::check::BOX_KEPT_OUT.to_string()],
            box_reader: self.box_reader.clone(),
            box_every_ms: self.box_every_ms,
            box_round_s: 120,
            box_rounds: false,
            gate: false,
            mind_battery: false,
            check_again_ms: self.check_again_ms,
        })
    }
}

