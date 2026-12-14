// The pass of the meaning model: the copy of the engine that does the background work puts the texts through
// the model, passage by passage, and keeps the rows of numbers that come out (vectors.rs).
//
// The engine works fully without it. The pass runs beside the taking in, a little at a time, so that the engine
// can be used from the first minute: what has been through the model is searched by meaning, the rest by words.
//
// What goes through the model, and what is left to words alone:
//   - documents of running text and the text of messages go through;
//   - spreadsheets do not (rows of figures and names: meaning adds little, and they are long);
//   - text that Tresorit Files read by text recognition does not (it holds reading errors);
//   - Box files go through, those read by text recognition included (much of Box is
//     scans and pictures, and a picture with almost no text in it is left
//     out by the reader of Box files already); spreadsheets do not, as elsewhere;
//   - a text that lies in several places goes through when any one of its places says so;
//   - of a very long text, the first 300 passages go through (about 300,000 characters).
// A text is known by its fingerprint: a move, a rename or a connector rebuilding its index costs no model work.
//
// Newcomers first (since 0.2.0): a text that arrives while a long pass is under way is
// read before the rest of that pass, whatever its source, so that a new document or message is not held back
// for hours behind a first pass over Box.
//
// The rows of a text that the engine no longer holds are taken out of the file: at once when the text was
// dropped because of a "do not index" list, within a day otherwise.
//
// On battery the pass goes on until the battery is at 15%, and stops there until the Mac is plugged in.
use crate::config::Config;
use crate::intake::{self, Intake, MailRecord, Record};
use crate::meaning::{known, Kind, Model, IN_USE, KNOWN};
use crate::vectors::{Store, Writer};
use crate::words::{text_number, Cutting, Words};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

/// A pass left by another copy less than this long ago is taken over as it stands, with the moment its work began
/// (`Pass::take_over`). Longer ago, the engine was stopped in between, and the work begins again.
const TAKEN_OVER_WITHIN_MS: u64 = 10 * 60_000;

/// Of a very long text, this many passages go through the model.
pub const MOST_PASSAGES: usize = 300;
/// Endings of file names that are spreadsheets.
const SPREADSHEETS: [&str; 8] = ["xlsx", "xls", "xlsm", "xlsb", "csv", "tsv", "ods", "numbers"];
/// The stand-in for the model that the tests use (see `toy_row`).
pub const TOY: &str = "stand-in-for-the-tests";

fn ending_of(name: &str) -> String {
    let name = name.rsplit('/').next().unwrap_or(name);
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[dot + 1..].to_lowercase(),
        _ => String::new(),
    }
}

fn is_spreadsheet(name: &str) -> bool {
    SPREADSHEETS.contains(&ending_of(name).as_str())
}

/// For every text the engine holds: which sources hold it (1 Tresorit, 2 mail, 4 Box, added together). For the
/// progress of each source (progress.rs): a text that goes through the model counts for every source that holds it.
pub fn sources_of(t: &Record, m: &MailRecord, b: &Record) -> BTreeMap<u64, u8> {
    let mut all: BTreeMap<u64, u8> = BTreeMap::new();
    for held in t.docs.values() {
        *all.entry(text_number(&held.fp)).or_insert(0) |= 1;
    }
    for held in b.docs.values() {
        *all.entry(text_number(&held.fp)).or_insert(0) |= 4;
    }
    for held in m.messages.values() {
        if !held.fp.is_empty() {
            *all.entry(text_number(&held.fp)).or_insert(0) |= 2;
        }
        for (_, fp, _) in &held.attachments {
            *all.entry(text_number(fp)).or_insert(0) |= 2;
        }
    }
    all
}

/// For every text the engine holds: whether it goes through the model (true) or is left to words alone.
pub fn the_rule(t: &Record, m: &MailRecord, b: &Record) -> BTreeMap<u64, bool> {
    let mut all: BTreeMap<u64, bool> = BTreeMap::new();
    let mut say = |fp: &str, through: bool| {
        let e = all.entry(text_number(fp)).or_insert(false);
        *e = *e || through;
    };
    for (path, held) in &t.docs {
        say(&held.fp, !held.recognised && !is_spreadsheet(path));
    }
    for path in b.docs.keys() {
        say(&b.docs[path].fp, !is_spreadsheet(path));
    }
    for held in m.messages.values() {
        if !held.fp.is_empty() {
            say(&held.fp, true);
        }
        for (name, fp, _) in &held.attachments {
            say(fp, !is_spreadsheet(name));
        }
    }
    all
}

/// A stand-in for the model, for the tests of everything around the model: where the rows are kept, stopping
/// and going on, the lists, the battery, several copies. It turns a text into a row by its words alone (each
/// word adds to one of the 384 numbers), so two texts with the same words get the same row. It knows nothing of
/// meaning. It is used only when a test asks for it by name, and the status report then says so in capitals.
pub fn toy_row(cutting: &mut Cutting, text: &str) -> Vec<f32> {
    // A few groups of words that the stand-in takes for one and the same, across the three languages. They let a
    // test ask in other words, or in another language, and see the engine find the text by what the stand-in
    // calls its meaning. The real model needs no such list.
    const SAME: [(&str, &[&str]); 5] = [
        ("=contract", &["contract", "agreement", "contrato", "acordo"]),
        ("=ends", &["ends", "expires", "terminates", "termina", "vence"]),
        ("=invoice", &["invoice", "bill", "fatura", "factura"]),
        ("=late", &["late", "overdue", "atraso", "retraso"]),
        ("=supplier", &["supplier", "vendor", "fornecedor", "proveedor"]),
    ];
    let mut row = vec![0f32; 384];
    for token in cutting.plain(text) {
        let word = SAME.iter().find(|(_, words)| words.contains(&token.text.as_str())).map(|(group, _)| *group).unwrap_or(token.text.as_str());
        let mut h: u64 = 0xcbf29ce484222325;
        for b in word.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        row[(h % 384) as usize] += if (h >> 40) & 1 == 0 { 1.0 } else { -1.0 };
    }
    let length = row.iter().map(|x| x * x).sum::<f32>().sqrt();
    if length > 0.0 {
        row.iter_mut().for_each(|x| *x /= length);
    }
    row
}

enum Reads {
    Model(Box<Model>),
    Toy(Cutting, u64),
}

impl Reads {
    fn rows(&mut self, texts: &[String], kind: Kind) -> Result<Vec<Vec<f32>>, String> {
        match self {
            Reads::Model(model) => model.embed(texts, kind),
            Reads::Toy(cutting, slow_ms) => {
                if *slow_ms > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(*slow_ms * texts.len() as u64));
                }
                Ok(texts.iter().map(|t| toy_row(cutting, t)).collect())
            }
        }
    }
}

/// The model in memory. There is one of these in a copy of the engine, and only the copy that does the
/// background work ever opens the model in it: for the pass, and to answer the questions of the other copies
/// (ask.rs). So the model is in memory once, however many copies the Claude app has started.
pub struct Slot {
    reads: Option<Reads>,
    /// After the model could not be opened, it is not tried again before this moment.
    not_before: Option<Instant>,
    last_used: Instant,
}

impl Slot {
    pub fn new() -> Slot {
        Slot { reads: None, not_before: None, last_used: Instant::now() }
    }

    /// Opens the model when it is not open. Ok(true) when it has just been opened. Err(None) when it could not
    /// be opened a moment ago and is not tried again yet; Err(Some(why)) when it cannot be opened.
    pub fn open(&mut self, cfg: &Config) -> Result<bool, Option<String>> {
        if self.reads.is_some() {
            return Ok(false);
        }
        if self.not_before.map(|t| Instant::now() < t).unwrap_or(false) {
            return Err(None);
        }
        if cfg.toy_model {
            self.reads = Some(Reads::Toy(Cutting::new(), cfg.toy_slow_ms));
        } else {
            // Checked by its fingerprints, opened, and tried on one made-up question, every time it is opened.
            let opened = match known(&cfg.model_name) {
                Some(model) => Model::load(&cfg.model_dir, model).and_then(|m| m.reads_sensibly().map(|_| m)),
                None => Err(format!("the settings name the model \"{}\", and the engine knows only {}", cfg.model_name, KNOWN.iter().map(|k| k.name).collect::<Vec<_>>().join(" and "))),
            };
            match opened {
                Ok(model) => self.reads = Some(Reads::Model(Box::new(model))),
                Err(why) => {
                    // Looked for again in a minute, and whenever the sources change: not at every turn.
                    self.not_before = Some(Instant::now() + std::time::Duration::from_secs(60));
                    return Err(Some(why));
                }
            }
        }
        self.last_used = Instant::now();
        Ok(true)
    }

    /// Turns texts into rows, opening the model first when needed.
    pub fn rows(&mut self, cfg: &Config, texts: &[String], kind: Kind) -> Result<Vec<Vec<f32>>, String> {
        self.open(cfg).map_err(|why| why.unwrap_or_else(|| "the model could not be opened a moment ago".to_string()))?;
        self.last_used = Instant::now();
        self.reads.as_mut().unwrap().rows(texts, kind)
    }

    /// Something changed: a model that could not be opened is looked for again.
    pub fn look_again(&mut self) {
        self.not_before = None;
    }

    /// Lets the model go from memory.
    pub fn let_go(&mut self) {
        self.reads = None;
    }

    /// Lets the model go when nobody has used it for a while.
    pub fn let_go_if_idle(&mut self, idle_ms: u64) {
        if self.reads.is_some() && self.last_used.elapsed().as_millis() as u64 >= idle_ms {
            self.reads = None;
        }
    }

    pub fn open_now(&self) -> bool {
        self.reads.is_some()
    }
}

/// When a text counts as found by meaning: it is among the few texts nearest to the question (as many as the
/// list is to show, see explore.rs), and at least as alike to the question as the floor given here.
///
/// Why "the nearest few" and not a figure for how alike. With this model, how alike two texts are runs in a
/// narrow band, and the band moves with the question. Measured with the 58 made-up
/// questions of tests/quality.rs against 195 made-up texts: the text most alike to a question scored 0.80 to
/// 0.92, and the twentieth still 0.75 to 0.85. A question that no text answered had its nearest text at 0.75
/// to 0.83. So no figure parts right from wrong. The place does: the right text was among the ten nearest in
/// 47 of 52 questions. (The rule before this one, a floor and a window of 0.09 below the best, let 86 texts of
/// 189 through for the average question.)
///
/// The floor is kept as a last guard: of all right texts measured, none lay below 0.785. It leaves a question
/// that is far from everything without results by meaning.
pub fn found_by_meaning(cfg: &Config) -> f32 {
    if cfg.toy_model {
        0.30
    } else {
        known(&cfg.model_name).unwrap_or(IN_USE).floor
    }
}

/// The name of the model in use, and how many numbers a row has.
pub fn model_in_use(cfg: &Config) -> (&'static str, usize) {
    if cfg.toy_model {
        (TOY, 384)
    } else {
        // Named a model the engine does not know, none is opened, and the rows of none are read or written.
        let model = known(&cfg.model_name).unwrap_or(IN_USE);
        (model.name, model.dims)
    }
}

fn join_lines(first: Option<String>, second: Option<String>) -> Option<String> {
    match (first, second) {
        (Some(a), Some(b)) => Some(format!("{}; {}", a, b)),
        (a, b) => a.or(b),
    }
}

/// Removes the files of rows of every model but the one in use. Rows of two models cannot be compared, so a
/// file of another model is of no use to any search. Left lying, it would go on holding the numbers of texts
/// that are later put on a "do not index" list, with nobody keeping it to the lists.
/// Returns the names of the files removed.
fn remove_rows_of_other_models(cfg: &Config, data: &Path) -> Vec<String> {
    let keep = format!("{}.rows", model_in_use(cfg).0);
    let mut removed = Vec::new();
    let Ok(entries) = std::fs::read_dir(data.join("index").join("meaning")) else { return removed };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".rows") && name != keep && entry.file_type().map(|t| t.is_file()).unwrap_or(false) && std::fs::remove_file(entry.path()).is_ok() {
            removed.push(name);
        }
    }
    removed.sort();
    removed
}

pub fn store_for(cfg: &Config, data: &Path) -> Store {
    let (name, dims) = model_in_use(cfg);
    Store::new(&data.join("index").join("meaning"), name, dims)
}

/// The part of one source in the pass: how many of its texts go through the model, how many have, and how many
/// texts of the queue are still to be read before the last of its texts is (the queue holds the texts of both
/// sources, in one order).
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub struct Share {
    pub to_go: usize,
    pub gone: usize,
    pub until: usize,
}

impl Share {
    fn of(bit: u8, through: &[u64], queue: &VecDeque<u64>, sources: &BTreeMap<u64, u8>) -> Share {
        let has = |n: &u64| sources.get(n).map(|s| s & bit != 0).unwrap_or(false);
        let to_go = through.iter().filter(|n| has(n)).count();
        let queued = queue.iter().filter(|n| has(n)).count();
        let until = queue.iter().rposition(|n| has(n)).map(|p| p + 1).unwrap_or(0);
        Share { to_go, gone: to_go - queued, until }
    }
}

/// How far the pass has come. Saved in the engine's folder, so that every copy can report it.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq)]
pub struct Progress {
    pub when: String,
    /// The same moment in milliseconds since 1970 (for the file of progress). 0 in a record of 0.1.18.
    #[serde(default)]
    pub when_ms: u64,
    /// "off", "no model", "under way", "complete", "waiting for mains power" or "problem".
    pub state: String,
    pub why: String,
    pub model: String,
    /// Texts that go through the model by the rule, and how many of them have.
    pub to_go: usize,
    pub gone: usize,
    pub passages: usize,
    /// Texts left to words alone by the rule.
    pub words_alone: usize,
    /// Texts of which only the first passages went through.
    pub cut_short: usize,
    /// Passages a second, over the last stretch of work.
    pub rate: f64,
    /// The part of each source (progress.rs).
    #[serde(default)]
    pub tresorit: Share,
    #[serde(default)]
    pub mail: Share,
    #[serde(default)]
    pub r#box: Share,
    /// When the work under way began, in milliseconds since 1970; 0 when nothing is under way.
    #[serde(default)]
    pub started_ms: u64,
}

pub fn load_progress(data: &Path) -> Option<Progress> {
    serde_json::from_str(&std::fs::read_to_string(data.join("intake").join("meaning.json")).ok()?).ok()
}

pub struct Pass {
    data: PathBuf,
    writer: Option<Writer>,
    /// The texts that are whole in the file of rows.
    whole: BTreeSet<u64>,
    queue: VecDeque<u64>,
    planned: bool,
    progress: Progress,
    tidied_ms: u64,
    passages_in_file: usize,
    /// Which sources hold each text in the queue (see `sources_of`).
    sources: BTreeMap<u64, u8>,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl Pass {
    pub fn new(data: &Path) -> Pass {
        Pass { data: data.to_path_buf(), writer: None, whole: BTreeSet::new(), queue: VecDeque::new(), planned: false, progress: Progress::default(), tidied_ms: now_ms(), passages_in_file: 0, sources: BTreeMap::new() }
    }

    fn report(&mut self, next: Progress) {
        if next == self.progress {
            return;
        }
        self.progress = next;
        crate::progress::note_model(&self.data, &self.progress);
        let dir = self.data.join("intake");
        let tmp = dir.join(format!("meaning.json.{}.tmp", std::process::id()));
        if let Ok(json) = serde_json::to_string(&self.progress) {
            let written = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp).and_then(|mut f| f.write_all(json.as_bytes()));
            if written.is_ok() {
                let _ = std::fs::rename(&tmp, dir.join("meaning.json"));
            }
        }
    }

    /// At this copy's first plan: the figures of the pass as the copy before left them, when it was the same
    /// model. The count of very long texts cut short and the speed go on; the work under way began when it
    /// began, unless the record is older than a pause of the engine (then the work begins again now, and the
    /// time left is worked out afresh). (Until 0.1.19 a copy that took the work over
    /// began these figures again.)
    fn take_over(&mut self, model: &str) {
        let Some(before) = load_progress(&self.data).filter(|p| p.model == model && p.state != "off") else { return };
        self.progress.cut_short = before.cut_short;
        self.progress.rate = before.rate;
        if before.started_ms > 0 && now_ms().saturating_sub(before.when_ms) < TAKEN_OVER_WITHIN_MS {
            self.progress.started_ms = before.started_ms;
        }
    }

    fn state(&mut self, state: &str, why: &str) {
        let next = Progress { when: crate::log::stamp(), when_ms: crate::progress::now_ms(), state: state.to_string(), why: why.to_string(), ..self.progress.clone() };
        if next.state != self.progress.state || next.why != self.progress.why {
            self.report(next);
        }
    }

    /// Works out anew what there is to do. Called after every look at the sources that changed something.
    /// `by_list` says that something was dropped because of a "do not index" list at that look.
    pub fn plan(&mut self, cfg: &Config, slot: &Mutex<Slot>, by_list: bool) -> Option<String> {
        slot.lock().unwrap_or_else(|e| e.into_inner()).look_again(); // something changed: the model is looked for again
        let (model, _) = model_in_use(cfg);
        if !self.planned {
            self.take_over(model);
        }
        self.planned = true;
        let intake = Intake::new(&self.data);
        let (t, m, b) = (intake.load(), intake.load_mail(), intake.load_box());
        let rule = the_rule(&t, &m, &b);
        self.sources = sources_of(&t, &m, &b);
        let store = store_for(cfg, &self.data);
        let others = remove_rows_of_other_models(cfg, &self.data);
        let others: Option<String> = (!others.is_empty()).then(|| format!("the numbers of meaning of another model than the one in use were removed ({})", others.join(", ")));
        if !cfg.meaning {
            self.queue.clear();
            self.writer = None;
            slot.lock().unwrap_or_else(|e| e.into_inner()).let_go();
            // Switched off, the rows that are there stay for the day meaning is switched on again: they cost
            // hours to make. They are kept to the lists all the same. A text that is put on a "do not index"
            // list loses everything the engine holds of it, its numbers of meaning included, whether or not
            // meaning is in use. That needs no model.
            let mut line = None;
            if by_list || now_ms().saturating_sub(self.tidied_ms) >= cfg.tidy_ms {
                let stale = store.reader().ok().flatten().map(|r| r.texts().iter().any(|n| rule.get(n) != Some(&true))).unwrap_or(false);
                if stale {
                    match store.keep_only(&|n| rule.get(&n) == Some(&true)) {
                        Ok(removed) => {
                            self.tidied_ms = now_ms();
                            line = Some(format!("the numbers of meaning of {} text(s) that the engine no longer holds were taken out of their file", removed));
                        }
                        Err(why) => {
                            self.state("problem", &format!("The file for the numbers of meaning could not be written anew: {}", why));
                            return None;
                        }
                    }
                }
            }
            self.report(Progress { when: crate::log::stamp(), when_ms: crate::progress::now_ms(), state: "off".to_string(), model: String::new(), ..Default::default() });
            return join_lines(others, line);
        }
        if self.writer.is_none() {
            match store.writer() {
                Ok((w, whole)) => {
                    self.writer = Some(w);
                    self.whole = whole;
                    self.passages_in_file = store.reader().ok().flatten().map(|r| r.counts().0).unwrap_or(0);
                }
                Err(why) => {
                    self.state("problem", &format!("The file for the numbers of meaning cannot be opened: {}", why));
                    return None;
                }
            }
        }
        // Rows of texts that the engine no longer holds, or that the rule now leaves to words alone.
        let mut line = None;
        let stale = self.whole.iter().filter(|n| rule.get(n) != Some(&true)).count();
        if stale > 0 && (by_list || now_ms().saturating_sub(self.tidied_ms) >= cfg.tidy_ms) {
            self.writer = None;
            match store.keep_only(&|n| rule.get(&n) == Some(&true)) {
                Ok(removed) => {
                    self.tidied_ms = now_ms();
                    line = Some(format!("the numbers of meaning of {} text(s) that the engine no longer holds were taken out of their file", removed));
                }
                Err(why) => {
                    self.state("problem", &format!("The file for the numbers of meaning could not be written anew: {}", why));
                    return None;
                }
            }
            match store.writer() {
                Ok((w, whole)) => {
                    self.writer = Some(w);
                    self.whole = whole;
                    self.passages_in_file = store.reader().ok().flatten().map(|r| r.counts().0).unwrap_or(0);
                }
                Err(why) => {
                    self.state("problem", &format!("The file for the numbers of meaning cannot be opened: {}", why));
                    return None;
                }
            }
        }
        let through: Vec<u64> = rule.iter().filter(|(_, t)| **t).map(|(n, _)| *n).collect();
        let waiting: BTreeSet<u64> = through.iter().filter(|n| !self.whole.contains(n)).cloned().collect();
        // Newcomers first: what was not waiting at the last plan goes before what still waits from it, which
        // keeps its order. At the first plan nothing is a newcomer.
        let before: Vec<u64> = std::mem::take(&mut self.queue).into_iter().filter(|n| waiting.contains(n)).collect();
        let had: BTreeSet<u64> = before.iter().cloned().collect();
        let newcomers: Vec<u64> = if had.is_empty() { Vec::new() } else { waiting.iter().filter(|n| !had.contains(n)).cloned().collect() };
        let rest: Vec<u64> = if had.is_empty() { waiting.iter().cloned().collect() } else { before };
        self.queue = newcomers.into_iter().chain(rest).collect();
        let gone = through.len() - self.queue.len();
        let state = if self.queue.is_empty() { "complete" } else { "under way" };
        // The work under way began when the queue last went from empty to full; a new plan while it is under
        // way does not begin it again.
        let started_ms = match (state, self.progress.started_ms) {
            ("complete", _) => 0,
            (_, 0) => crate::progress::now_ms(),
            (_, before) => before,
        };
        let (tresorit, mail, r#box) = (Share::of(1, &through, &self.queue, &self.sources), Share::of(2, &through, &self.queue, &self.sources), Share::of(4, &through, &self.queue, &self.sources));
        self.report(Progress { when: crate::log::stamp(), when_ms: crate::progress::now_ms(), state: state.to_string(), why: String::new(), model: model.to_string(), to_go: through.len(), gone, passages: self.passages_in_file, words_alone: rule.len() - through.len(), cut_short: self.progress.cut_short, rate: self.progress.rate, tresorit, mail, r#box, started_ms });
        join_lines(others, line)
    }

    pub fn has_work(&self) -> bool {
        !self.planned || !self.queue.is_empty()
    }

    /// Does a stretch of the work: up to `cfg.pass_stretch_ms`, or until `stop` says so. Returns the lines for
    /// the access log: when the pass has begun, come to its end, or stopped for a reason.
    pub fn stretch(&mut self, cfg: &Config, slot: &Mutex<Slot>, stop: &dyn Fn() -> bool) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(line) = self.stretch_one(cfg, slot, stop, &mut lines) {
            lines.push(line);
        }
        lines
    }

    fn stretch_one(&mut self, cfg: &Config, slot: &Mutex<Slot>, stop: &dyn Fn() -> bool, begun: &mut Vec<String>) -> Option<String> {
        if !cfg.meaning || self.queue.is_empty() {
            return None;
        }
        if crate::power::state().low() {
            let was = self.progress.state.clone();
            self.state("waiting for mains power", "");
            return (was != "waiting for mains power").then(|| format!("the pass of the model stopped: the battery is at {}% or below; {} text(s) wait until the Mac is plugged in", crate::power::STOP_AT_PERCENT, self.queue.len()));
        }
        let mut line: Option<String> = None;
        match slot.lock().unwrap_or_else(|e| e.into_inner()).open(cfg) {
            Ok(true) => begun.push(format!("the pass of the model {} is under way: {} text(s) to go through it", self.progress.model, self.queue.len())),
            Ok(false) => {
                if self.progress.state != "under way" {
                    begun.push(format!("the pass of the model {} is under way: {} text(s) to go through it", self.progress.model, self.queue.len()));
                }
            }
            Err(None) => return None,
            Err(Some(why)) => {
                let was = self.progress.why.clone();
                self.state("no model", &why);
                return (was != why).then(|| format!("the pass of the model cannot run: {}", why));
            }
        }
        let words = match Words::open(&intake::words_dir(&self.data)) {
            Ok(Some(w)) => w,
            _ => return line,
        };
        if words.refresh().is_err() {
            return line;
        }
        let started = Instant::now();
        let mut passages_done = 0usize;
        let mut next = self.progress.clone();
        next.state = "under way".to_string();
        next.why = String::new();
        while let Some(number) = self.queue.front().cloned() {
            if stop() || started.elapsed().as_millis() as u64 >= cfg.pass_stretch_ms || crate::power::state().low() {
                break;
            }
            let Ok(mut pieces) = words.passages_of(number) else { break };
            if pieces.len() > MOST_PASSAGES {
                pieces.truncate(MOST_PASSAGES);
                next.cut_short += 1;
            }
            let mut rows: Vec<Vec<f32>> = Vec::with_capacity(pieces.len());
            let mut failed = None;
            for group in pieces.chunks(4) {
                if stop() {
                    failed = Some(String::new());
                    break;
                }
                // The model is taken for one small group of passages at a time, so that a question of another
                // copy never waits long for it.
                let read = slot.lock().unwrap_or_else(|e| e.into_inner()).rows(cfg, group, Kind::Passage);
                match read {
                    Ok(r) => rows.extend(r),
                    Err(why) => {
                        failed = Some(why);
                        break;
                    }
                }
            }
            match failed {
                Some(why) if why.is_empty() => break, // the engine is closing: this text is done at the next start
                Some(why) => {
                    self.state("problem", &format!("The model could not read a text: {}", why));
                    self.queue.pop_front();
                    next.tresorit.until = next.tresorit.until.saturating_sub(1);
                    next.mail.until = next.mail.until.saturating_sub(1);
                    next.r#box.until = next.r#box.until.saturating_sub(1);
                    continue;
                }
                None => {}
            }
            let Some(writer) = self.writer.as_mut() else { break };
            if let Err(why) = writer.add_text(number, &rows) {
                self.state("problem", &format!("The numbers of meaning could not be written: {}", why));
                break;
            }
            passages_done += rows.len();
            self.passages_in_file += rows.len();
            self.whole.insert(number);
            self.queue.pop_front();
            next.gone += 1;
            let held_by = self.sources.get(&number).copied().unwrap_or(0);
            for (bit, share) in [(1u8, &mut next.tresorit), (2u8, &mut next.mail), (4u8, &mut next.r#box)] {
                if held_by & bit != 0 {
                    share.gone = (share.gone + 1).min(share.to_go);
                }
                share.until = share.until.saturating_sub(1);
            }
        }
        if let Some(writer) = self.writer.as_mut() {
            let _ = writer.save();
        }
        let secs = started.elapsed().as_secs_f64();
        if passages_done > 0 && secs > 0.0 {
            next.rate = passages_done as f64 / secs;
        }
        next.passages = self.passages_in_file;
        next.when = crate::log::stamp();
        next.when_ms = crate::progress::now_ms();
        if self.queue.is_empty() {
            next.state = "complete".to_string();
            next.started_ms = 0;
            line = Some(format!("the pass of the model {} is complete: {} text(s), {} passage(s)", next.model, next.gone, next.passages));
            // The model stays in memory for the questions of the search, and is let go when nobody has used it
            // for a while (tools.rs).
        }
        self.report(next);
        line
    }
}

/// The lines of the status report about meaning.
pub fn describe(cfg: &Config, data: Option<&Path>) -> Vec<String> {
    let mut out = Vec::new();
    if !cfg.meaning {
        out.push("Meaning: switched off in the settings. The engine searches by words alone. No model is in use.".to_string());
        return out;
    }
    let Some(p) = data.and_then(load_progress) else {
        out.push("Meaning: switched on. The pass of the model has not begun yet.".to_string());
        return out;
    };
    let thousands = |n: usize| intake::thousands(n as u64);
    let model = if p.model == TOY { "A STAND-IN FOR THE MODEL THAT ONLY THE TESTS USE (it knows nothing of meaning)".to_string() } else { format!("model {}, its three files checked by their fingerprints", p.model) };
    match p.state.as_str() {
        "off" => out.push("Meaning: switched off in the settings. The engine searches by words alone. No model is in use.".to_string()),
        "no model" => {
            out.push(format!("Meaning: NOT IN USE. {}", p.why));
            out.push(format!("  The engine searches by words alone. The model is looked for in {}.", cfg.model_dir.display()));
        }
        state => {
            out.push(format!("Meaning: {}.", model));
            out.push(match state {
                "complete" => format!("  The pass of the model is complete, as of {}: {} of {} texts have been through it ({} passages).", p.when, thousands(p.gone), thousands(p.to_go), thousands(p.passages)),
                "waiting for mains power" => format!("  The pass of the model HAS STOPPED until the Mac is plugged in, because the battery is at {}% or below: {} of {} texts have been through it ({} passages).", crate::power::STOP_AT_PERCENT, thousands(p.gone), thousands(p.to_go), thousands(p.passages)),
                "problem" => format!("  The pass of the model met a problem: {} So far {} of {} texts have been through it ({} passages).", p.why, thousands(p.gone), thousands(p.to_go), thousands(p.passages)),
                _ => {
                    let left = p.to_go.saturating_sub(p.gone);
                    let speed = if p.rate > 0.0 { format!(", at about {:.0} passages a second", p.rate) } else { String::new() };
                    format!("  The pass of the model is under way, as of {}: {} of {} texts have been through it ({} passages){}. {} to go.", p.when, thousands(p.gone), thousands(p.to_go), thousands(p.passages), speed, thousands(left))
                }
            });
            out.push(format!("  Left to words alone by the rule (spreadsheets, and text read by text recognition): {} text(s).", thousands(p.words_alone)));
            if p.cut_short > 0 {
                out.push(format!("  Of {} very long text(s) only the first {} passages went through the model.", thousands(p.cut_short), MOST_PASSAGES));
            }
            out.push("  The model is in memory in one copy of the engine only, the one that does the background work. The other copies hand it their questions through files in the engine's folder.".to_string());
        }
    }
    out
}
