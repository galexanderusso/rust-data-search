// Suite 10: how well the search finds things, on made-up texts with known answers.
//
// The texts and the questions are in tests/fixtures/quality-set.json: 78 short made-up texts in English,
// Portuguese and Spanish on twelve subjects, three long documents with one paragraph that matters in the
// middle, and 58 questions of five kinds:
//   the same words      the question uses words of the text it looks for
//   other words         the same language, said otherwise
//   another language    the question in one language, the text in another
//   a name or a code    and another text holds a name or a code that is nearly the same
//   nothing there       no text answers the question
// Around them lie 108 texts made of the made-up sentences of src/measure.rs, on other subjects.
//
// Every question is asked in three ways: by words alone, by meaning alone (which only the tests may ask for,
// see DATASEARCH_TEST_MEANING_ALONE in src/config.rs) and by both together, as the engine searches when
// nobody says otherwise. A way finds the answer when the right text stands among the first ten it shows.
//
// The first test runs everywhere: words alone, no model. The others use a real model and say LEFT OUT where
// its files are not on the computer. They print what they measured and keep it in work/quality/.
mod common;
use common::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

const LOOK: (&str, &str) = ("DATASEARCH_LOOK_MS", "150");
const BEAT: (&str, &str) = ("DATASEARCH_LOCK_BEAT_MS", "100");
const ALONE: (&str, &str) = ("DATASEARCH_TEST_MEANING_ALONE", "for-the-tests-only");

const SAME: &str = "the same words";
const OTHER: &str = "other words";
const CROSS: &str = "another language";
const CODE: &str = "a name or a code";
const NONE: &str = "nothing there";
const KINDS: [&str; 5] = [SAME, OTHER, CROSS, CODE, NONE];

const WORDS: usize = 0;
const MEANING: usize = 1;
const BOTH: usize = 2;
const WAYS: [(&str, &str); 3] = [("words", "words alone"), ("meaning_alone", "meaning alone"), ("words_and_meaning", "both together")];

/// A small source of numbers that gives the same made-up texts at every run and on every computer.
struct Dice(u64);
impl Dice {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % below
    }
}

fn set() -> Value {
    serde_json::from_str(&std::fs::read_to_string(project().join("tests").join("fixtures").join("quality-set.json")).unwrap()).unwrap()
}

fn s(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_else(|| panic!("\"{}\" is missing in {}", key, v)).to_string()
}

struct Doc {
    id: String,
    path: String,
    text: String,
}

struct Question {
    kind: String,
    language: String,
    question: String,
    right: Vec<String>,
}

fn questions(set: &Value, which: &str) -> Vec<Question> {
    set[which].as_array().unwrap().iter().map(|q| Question { kind: s(q, "kind"), language: s(q, "language"), question: s(q, "question"), right: q["right"].as_array().unwrap().iter().map(|r| r.as_str().unwrap().to_string()).collect() }).collect()
}

fn filler_sentence(set: &Value, language: &str, dice: &mut Dice) -> String {
    let pool = set["filler"][language].as_array().unwrap();
    let names = set["filler"]["names"].as_array().unwrap();
    let sentence = pool[dice.next(pool.len())].as_str().unwrap();
    let name = names[dice.next(names.len())].as_str().unwrap();
    sentence.replace("{a}", name).replace("{n}", &format!("{}", 1000 + dice.next(9000))).replace("{k}", &format!("{}", 2 + dice.next(28)))
}

/// What a sign is taken for when a scanned page is read badly.
fn taken_for(c: char) -> &'static str {
    match c {
        'l' => "1",
        'i' => "l",
        'o' => "0",
        'e' => "c",
        'a' => "o",
        'n' => "h",
        'm' => "rn",
        'u' => "v",
        's' => "5",
        't' => "f",
        'h' => "b",
        'r' => "n",
        'g' => "q",
        'c' => "e",
        'd' => "cl",
        '0' => "O",
        '1' => "l",
        '5' => "S",
        '8' => "B",
        '\u{e1}' | '\u{e0}' | '\u{e2}' | '\u{e3}' => "a",
        '\u{e9}' | '\u{ea}' => "e",
        '\u{ed}' => "i",
        '\u{f3}' | '\u{f4}' | '\u{f5}' => "o",
        '\u{fa}' => "u",
        '\u{e7}' => "c",
        '\u{f1}' => "n",
        _ => "",
    }
}

/// A text as text recognition would give it from a poor scan: of a thousand letters and digits, so many are
/// read wrongly (taken for a sign that looks alike, not read at all, or followed by a gap that is not there).
fn spoiled(text: &str, per_thousand: usize, dice: &mut Dice) -> String {
    if per_thousand == 0 {
        return text.to_string();
    }
    let mut out = String::new();
    for c in text.chars() {
        if !c.is_alphanumeric() || dice.next(1000) >= per_thousand {
            out.push(c);
            continue;
        }
        match dice.next(10) {
            0 | 1 => {}
            2 | 3 => {
                out.push(c);
                out.push(' ');
            }
            _ => out.push_str(taken_for(c)),
        }
    }
    out
}

fn archive(language: &str) -> &'static str {
    match language {
        "en" => "Alder Works UK/Archive",
        "pt" => "Alder Works Brasil/Arquivo",
        _ => "Alder Works Chile/Archivo",
    }
}

/// The made-up library. `per_thousand` spoils the texts that hold the answers as a poor scan would. `sheets`
/// adds the six made-up sheets under that ending (".xlsx" leaves them to words alone by the rule of the engine;
/// ".txt" lets them go through the model, to see what that would bring).
fn library(set: &Value, per_thousand: usize, sheets: Option<&str>) -> Vec<Doc> {
    let mut docs: Vec<Doc> = Vec::new();
    let mut dice = Dice(20261127);
    for t in set["texts"].as_array().unwrap() {
        docs.push(Doc { id: s(t, "id"), path: s(t, "path"), text: spoiled(&s(t, "text"), per_thousand, &mut dice) });
    }
    for t in set["long"].as_array().unwrap() {
        let language = s(t, "language");
        let mut parts: Vec<String> = (0..9).map(|_| filler_sentence(set, &language, &mut dice)).collect();
        parts.push(spoiled(&s(t, "text"), per_thousand, &mut dice));
        parts.extend((0..9).map(|_| filler_sentence(set, &language, &mut dice)));
        docs.push(Doc { id: s(t, "id"), path: s(t, "path"), text: parts.join("\n\n") });
    }
    for language in ["en", "pt", "es"] {
        for i in 0..36 {
            let text: Vec<String> = (0..3).map(|_| filler_sentence(set, language, &mut dice)).collect();
            docs.push(Doc { id: "(filler)".to_string(), path: format!("{}/{}-{:02}.txt", archive(language), language, i + 1), text: text.join(" ") });
        }
    }
    if let Some(ending) = sheets {
        for sheet in set["sheets"].as_array().unwrap() {
            let mut lines = vec![s(sheet, "head")];
            for row in sheet["rows"].as_array().unwrap() {
                let row = row.as_str().unwrap();
                // Each row, and four more like it with other figures: a sheet is mostly figures.
                for shift in 0..5u32 {
                    lines.push(row.chars().map(|c| c.to_digit(10).map(|d| char::from_digit((d + shift) % 10, 10).unwrap()).unwrap_or(c)).collect());
                }
            }
            docs.push(Doc { id: s(sheet, "id"), path: format!("{}{}", s(sheet, "path"), ending), text: lines.join("\n") });
        }
    }
    let paths: BTreeSet<&str> = docs.iter().map(|d| d.path.as_str()).collect();
    assert_eq!(paths.len(), docs.len(), "every made-up document has a path of its own");
    docs
}

struct Answer {
    /// The texts shown, by what they are called in the set, the first ten at most.
    shown: Vec<String>,
    /// How many the engine says it found in all.
    found: usize,
    how: String,
    ms: f64,
}

impl Answer {
    /// The place of the first right text among those shown, counted from one.
    fn place(&self, right: &[String]) -> Option<usize> {
        self.shown.iter().position(|id| right.contains(id)).map(|p| p + 1)
    }
}

fn ask(copy: &mut Copy, ids: &BTreeMap<String, String>, question: &str, way: usize) -> Answer {
    let started = Instant::now();
    let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": question, "mode": WAYS[way].0 }));
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    assert!(!is_error, "{}", reply);
    let first = reply.lines().next().unwrap_or("").to_string();
    let found = if first.starts_with("Nothing found") { 0 } else { first.split(' ').next().and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("the first line says how many were found: {}", first)) };
    let how = first.rsplit_once(" (").map(|(_, h)| h.split(';').next().unwrap_or("").to_string()).unwrap_or_default();
    let shown = results(&reply).iter().map(|label| ids.get(label).cloned().unwrap_or_else(|| panic!("a result that the test did not write: {}", label))).collect();
    Answer { shown, found, how, ms }
}

struct Round {
    /// For each question asked, the answer by each of the three ways.
    answers: Vec<Vec<Answer>>,
    texts_through: usize,
    passages: usize,
    seconds_for_the_pass: f64,
    /// What the engine says of its own memory at the end, in its status report.
    memory: String,
}

/// Writes the library as Tresorit Files would hold it, starts the engine on it with the real model, waits
/// until every text is taken in and has been through the model, and asks the questions in the three ways.
fn round(name: &str, docs: &[Doc], asked: &[&Question], model: &Path) -> Round {
    let model_name = model.file_name().unwrap().to_str().unwrap();
    let dir = scratch(name);
    let home = dir.join("home");
    let standin = Standin::new(&home);
    let pairs: Vec<(&str, &str)> = docs.iter().map(|d| (d.path.as_str(), d.text.as_str())).collect();
    standin.documents(&pairs);
    standin.confirm(&[]);
    let ids: BTreeMap<String, String> = docs.iter().map(|d| (format!("Tresorit: {}", d.path), d.id.clone())).collect();
    let through = docs.iter().filter(|d| !d.path.ends_with(".xlsx")).count();
    let started = Instant::now();
    let mut copy = Copy::start(&home, &[LOOK, BEAT, ALONE, ("DATASEARCH_MEANING", "on"), ("DATASEARCH_MODEL", model_name), ("DATASEARCH_MODEL_DIR", model.to_str().unwrap()), ("DATASEARCH_ASK_WAIT_MS", "120000")]);
    copy.hello();
    let done = format!("{} of {} texts have been through it", through, through);
    let mut status = String::new();
    wait_until("every text has been through the model", 3600, || {
        status = copy.status();
        status.contains("The pass of the model is complete") && status.contains(&done)
    });
    let seconds_for_the_pass = started.elapsed().as_secs_f64();
    assert!(status.contains(&format!("Taken in: {} (", docs.len())), "{}", status);
    let passages = rows_in(&home.join("RustDataSearch"), model_name).expect("the file of rows is there").values().map(|(p, _)| *p).sum();
    let mut answers: Vec<Vec<Answer>> = Vec::new();
    for q in asked {
        let three: Vec<Answer> = (0..3).map(|way| ask(&mut copy, &ids, &q.question, way)).collect();
        // A measurement in which meaning could not be used is no measurement.
        assert_eq!(three[WORDS].how, "by words", "{}", q.question);
        assert_eq!(three[MEANING].how, "by meaning alone, for the tests", "{}", q.question);
        assert_eq!(three[BOTH].how, "by words and meaning", "{}", q.question);
        answers.push(three);
    }
    let memory = copy.status().lines().find(|l| l.contains("Most memory it has used so far")).map(|l| l.trim().to_string()).unwrap_or_default();
    assert_eq!(copy.stop(), 0);
    standin.assert_untouched();
    Round { answers, texts_through: through, passages, seconds_for_the_pass, memory }
}

const SMALL: &str = OTHER_MODEL;
const BASE: &str = MODEL_IN_USE;

fn keep(name: &str, report: &str) {
    eprintln!("{}", report);
    let dir = project().join("work").join("quality");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{}.txt", name)), report).unwrap();
}

/// Of the questions of one kind: how many, and for how many the right text stood first, among the first
/// three, and among the first ten.
fn counts(asked: &[&Question], answers: &[Vec<Answer>], kind: Option<&str>, way: usize) -> (usize, usize, usize, usize) {
    let mut c = (0, 0, 0, 0);
    for (q, a) in asked.iter().zip(answers) {
        if q.right.is_empty() || kind.map(|k| k != q.kind).unwrap_or(false) {
            continue;
        }
        c.0 += 1;
        if let Some(place) = a[way].place(&q.right) {
            c.1 += (place == 1) as usize;
            c.2 += (place <= 3) as usize;
            c.3 += 1;
        }
    }
    c
}

/// Of the questions for which words alone do not show the right text among the first ten: how many there are,
/// and in how many of them both together show it among the first ten, and among the first three.
fn beyond_words(asked: &[&Question], answers: &[Vec<Answer>]) -> (usize, usize, usize) {
    let mut c = (0, 0, 0);
    for (q, a) in asked.iter().zip(answers) {
        if q.right.is_empty() || a[WORDS].place(&q.right).is_some() {
            continue;
        }
        c.0 += 1;
        if let Some(place) = a[BOTH].place(&q.right) {
            c.1 += 1;
            c.2 += (place <= 3) as usize;
        }
    }
    c
}

/// What a set of questions must show. Returns what it does not.
/// The first rule: both together are never worse than words alone. The figures in the last rule are first
/// values, not fixed pass marks.
fn judged(name: &str, asked: &[&Question], answers: &[Vec<Answer>]) -> Vec<String> {
    let mut wrong: Vec<String> = Vec::new();
    for (q, a) in asked.iter().zip(answers) {
        // A right text that words alone show among the first ten is among the first ten of both together.
        if let (Some(w), None) = (a[WORDS].place(&q.right), a[BOTH].place(&q.right)) {
            wrong.push(format!("{}: \"{}\": words alone show the right text at place {}, both together not among the first ten", name, q.question, w));
        }
        // A name or a code is found by its word, and what meaning adds does not push it from the first place.
        if q.kind == CODE && a[BOTH].place(&q.right) != Some(1) {
            wrong.push(format!("{}: \"{}\": the right text is not first by both together, which show {:?}", name, q.question, a[BOTH].shown));
        }
        // Meaning brings the nearest few, as many as the list is to show, and no more.
        if a[MEANING].found > 10 {
            wrong.push(format!("{}: \"{}\": meaning alone found {} texts for a list of ten", name, q.question, a[MEANING].found));
        }
    }
    // Both together put the right text first at least as often as the better of the two ways alone.
    let first = |way: usize| counts(asked, answers, None, way).1;
    if first(BOTH) < first(WORDS).max(first(MEANING)) {
        wrong.push(format!("{}: the right text is first in {} questions by both together, in {} by words alone and in {} by meaning alone", name, first(BOTH), first(WORDS), first(MEANING)));
    }
    // Of what words alone miss, both together show three quarters among the first ten, and six in ten among
    // the first three.
    let (missed, ten, three) = beyond_words(asked, answers);
    if ten * 4 < missed * 3 || three * 10 < missed * 6 {
        wrong.push(format!("{}: of {} questions that words alone miss, both together show the right text among the first ten in {} and among the first three in {}", name, missed, ten, three));
    }
    wrong
}

fn table(asked: &[&Question], answers: &[Vec<Answer>], kinds: &[&str]) -> Vec<String> {
    let mut out = vec![format!("{:<20} {:>9}   {:<15} {:>6} {:>12} {:>10}", "kind of question", "questions", "way", "first", "first three", "first ten")];
    for kind in kinds.iter().map(|k| Some(*k)).chain([None]) {
        for (way, (_, name)) in WAYS.iter().enumerate() {
            let (n, first, three, ten) = counts(asked, answers, kind, way);
            if n > 0 {
                out.push(format!("{:<20} {:>9}   {:<15} {:>6} {:>12} {:>10}", if way == 0 { kind.unwrap_or("all with an answer") } else { "" }, if way == 0 { n.to_string() } else { String::new() }, name, first, three, ten));
            }
        }
    }
    out
}

#[test]
fn the_set_is_sound_and_words_alone_find_what_words_can_find() {
    let set = set();
    let all = questions(&set, "questions");
    let aside = questions(&set, "kept_aside");
    let docs = library(&set, 0, Some(".xlsx"));
    assert_eq!((docs.len(), all.len(), aside.len()), (78 + 3 + 108 + 6, 58, 24));
    let known: BTreeSet<&str> = docs.iter().map(|d| d.id.as_str()).collect();
    for q in all.iter().chain(&aside) {
        assert!(KINDS.contains(&q.kind.as_str()) && ["en", "pt", "es"].contains(&q.language.as_str()), "{}", q.question);
        assert!(q.right.iter().all(|r| known.contains(r.as_str())), "{}", q.question);
        assert_eq!(q.right.is_empty(), q.kind == NONE, "{}", q.question);
    }
    let per_kind: Vec<usize> = KINDS.iter().map(|k| all.iter().filter(|q| q.kind == *k).count()).collect();
    assert_eq!(per_kind, [6, 18, 16, 12, 6]);
    // A spoiled text is the same at every run, and is spoiled.
    let (a, b) = (library(&set, 60, None), library(&set, 60, None));
    assert!(a.iter().zip(&b).all(|(x, y)| x.text == y.text) && a[0].text != docs[0].text);

    let dir = scratch("quality-words");
    let home = dir.join("home");
    let standin = Standin::new(&home);
    let pairs: Vec<(&str, &str)> = docs.iter().map(|d| (d.path.as_str(), d.text.as_str())).collect();
    standin.documents(&pairs);
    standin.confirm(&[]);
    let ids: BTreeMap<String, String> = docs.iter().map(|d| (format!("Tresorit: {}", d.path), d.id.clone())).collect();

    // Meaning alone is for the tests: without their switch the engine does not know that way of searching.
    let mut plain = Copy::start(&home, &[LOOK, BEAT]);
    plain.hello();
    status_with(&mut plain, &format!("Taken in: {} (", docs.len()));
    let (reply, is_error) = plain.call("datasearch_explore", json!({ "query": "annual leave", "mode": "meaning_alone" }));
    assert!(is_error && reply.contains("\"meaning_alone\" is not a way of searching. Use \"words\" or \"words_and_meaning\", or leave it out."), "{}", reply);
    assert_eq!(plain.stop(), 0);

    // With the switch, and meaning switched off: it says that it could not be used, and shows nothing.
    let mut copy = Copy::start(&home, &[LOOK, BEAT, ALONE]);
    copy.hello();
    status_with(&mut copy, &format!("Taken in: {} (", docs.len()));
    let alone = ask(&mut copy, &ids, "annual leave", MEANING);
    assert!(alone.shown.is_empty() && alone.how == "by meaning alone, for the tests, and meaning could not be used: search by meaning is switched off in the settings", "{}", alone.how);

    // By words alone: a question in the words of its text, and a name or a code, put the right text first.
    // A name or a code that is nowhere finds nothing.
    for q in all.iter().chain(&aside) {
        let a = ask(&mut copy, &ids, &q.question, WORDS);
        assert_eq!(a.how, "by words");
        match q.kind.as_str() {
            SAME | CODE => assert_eq!(a.place(&q.right), Some(1), "\"{}\" shows {:?}", q.question, a.shown),
            NONE if q.question == "ZX-99417" || q.question == "Oswin Tarrant" => assert!(a.shown.is_empty(), "\"{}\" shows {:?}", q.question, a.shown),
            _ => {}
        }
    }
    assert_eq!(copy.stop(), 0);
    standin.assert_untouched();
}

// With the model in use, multilingual-e5-base.
#[test]
fn with_the_model_in_use_the_questions_are_asked_in_the_three_ways() {
    three_ways(BASE);
}

// The same with the other model the engine knows, multilingual-e5-small, which was measured first.
#[test]
fn with_the_other_model_the_questions_are_asked_in_the_three_ways() {
    three_ways(SMALL);
}

fn three_ways(model_name: &str) {
    let Some(model) = real_model(model_name) else {
        eprintln!("LEFT OUT: the files of the model {} are not on this computer (looked in work/model/{}). How well the search finds things with it was not measured.", model_name, model_name);
        return;
    };
    let set = set();
    let all = questions(&set, "questions");
    let aside = questions(&set, "kept_aside");
    let docs = library(&set, 0, Some(".xlsx"));
    // One library and one pass of the model for both sets of questions.
    let together: Vec<&Question> = all.iter().chain(&aside).collect();
    let mut r = round(&format!("quality-three-ways-{}", model_name), &docs, &together, &model);
    let answers_aside = r.answers.split_off(all.len());
    let asked: Vec<&Question> = all.iter().collect();
    let asked_aside: Vec<&Question> = aside.iter().collect();

    let mut out: Vec<String> = Vec::new();
    out.push(format!("Model: {}.", model_name));
    out.push(format!("Made-up library: {} documents, {} of them through the model ({} passages). {} questions.", docs.len(), r.texts_through, r.passages, asked.len()));
    out.push(format!("From the start of the engine until every text had been through the model: {:.1} seconds.", r.seconds_for_the_pass));
    out.push(format!("At the end: {}", r.memory));
    out.push(String::new());
    out.push("In how many questions the right text stood first, among the first three, among the first ten:".to_string());
    out.extend(table(&asked, &r.answers, &KINDS[..4]));

    // What words alone miss, and what both together find of it.
    let missed: Vec<usize> = (0..asked.len()).filter(|i| !asked[*i].right.is_empty() && r.answers[*i][WORDS].place(&asked[*i].right).is_none()).collect();
    let recovered: Vec<usize> = missed.iter().cloned().filter(|i| r.answers[*i][BOTH].place(&asked[*i].right).is_some()).collect();
    let recovered_high = recovered.iter().filter(|i| r.answers[**i][BOTH].place(&asked[**i].right).unwrap() <= 3).count();
    out.push(String::new());
    out.push(format!("Words alone miss the right text in {} questions. Both together find it in {} of these ({} among the first three).", missed.len(), recovered.len(), recovered_high));
    for i in &missed {
        let q = asked[*i];
        out.push(format!("  [{}, {}] \"{}\": meaning alone {}, both together {}", q.kind, q.language, q.question, place_in_words(r.answers[*i][MEANING].place(&q.right)), place_in_words(r.answers[*i][BOTH].place(&q.right))));
    }

    // Where both together are worse than words alone.
    let mut lost: Vec<String> = Vec::new();
    let mut lower: Vec<String> = Vec::new();
    for (q, a) in asked.iter().zip(&r.answers) {
        match (a[WORDS].place(&q.right), a[BOTH].place(&q.right)) {
            (Some(w), None) => lost.push(format!("  [{}] \"{}\": by words at place {}, by both not among the first ten", q.kind, q.question, w)),
            (Some(w), Some(b)) if b > w => lower.push(format!("  [{}] \"{}\": by words at place {}, by both at place {} (shown before it: {})", q.kind, q.question, w, b, a[BOTH].shown[..b - 1].join(", "))),
            _ => {}
        }
    }
    out.push(String::new());
    out.push(format!("Both together lose a right text that words alone show among the first ten: {} times.", lost.len()));
    out.extend(lost.iter().cloned());
    out.push(format!("Both together show the right text lower than words alone do: {} times.", lower.len()));
    out.extend(lower.iter().cloned());

    // Questions that nothing answers: how much is shown all the same.
    out.push(String::new());
    out.push("Questions that no text answers, and how many texts each way says it found:".to_string());
    for (q, a) in asked.iter().zip(&r.answers).filter(|(q, _)| q.kind == NONE) {
        out.push(format!("  \"{}\": words alone {}, meaning alone {}, both together {}", q.question, a[WORDS].found, a[MEANING].found, a[BOTH].found));
    }
    let shown_per_question: Vec<f64> = (0..3).map(|way| r.answers.iter().map(|a| a[way].found as f64).sum::<f64>() / asked.len() as f64).collect();
    out.push(format!("Texts found per question, on average over all {} questions: words alone {:.1}, meaning alone {:.1}, both together {:.1}.", asked.len(), shown_per_question[WORDS], shown_per_question[MEANING], shown_per_question[BOTH]));

    out.push(String::new());
    out.push("Time for one search, as the test saw it from asking to the reply (this small library):".to_string());
    for (way, (_, name)) in WAYS.iter().enumerate() {
        let mut ms: Vec<f64> = r.answers.iter().map(|a| a[way].ms).collect();
        ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
        out.push(format!("  {:<15} half of the searches within {:.0} ms, the slowest {:.0} ms", name, ms[ms.len() / 2], ms[ms.len() - 1]));
    }
    // The second set: written after the rule for merging the two lists was settled on the first, asked once.
    out.push(String::new());
    out.push(format!("A second set of {} questions, written after the rule was settled on the first set, and asked once:", asked_aside.len()));
    out.extend(table(&asked_aside, &answers_aside, &KINDS[..4]));
    let (missed_aside, ten, three) = beyond_words(&asked_aside, &answers_aside);
    out.push(format!("Words alone miss the right text in {} of these questions. Both together find it in {} of them ({} among the first three).", missed_aside, ten, three));
    for (q, a) in asked_aside.iter().zip(&answers_aside) {
        if a[BOTH].place(&q.right).map(|p| p > 3).unwrap_or(true) {
            out.push(format!("  [{}, {}] \"{}\": words alone {}, meaning alone {}, both together {}", q.kind, q.language, q.question, place_in_words(a[WORDS].place(&q.right)), place_in_words(a[MEANING].place(&q.right)), place_in_words(a[BOTH].place(&q.right))));
        }
    }
    keep(&format!("three-ways-{}", model_name), &out.join("\n"));

    let mut wrong = judged("the first set", &asked, &r.answers);
    wrong.extend(judged("the second set", &asked_aside, &answers_aside));
    // A question that is far from everything gets no result by meaning (the floor of pass::found_by_meaning).
    // Seen with the first model only: the floor of the second is set further below its right texts, and lets
    // this question through.
    let far = asked.iter().position(|q| q.question == "who won the football match on Saturday").unwrap();
    if model_name == SMALL && r.answers[far][MEANING].found != 0 {
        wrong.push(format!("a question that is far from every text got {} results by meaning", r.answers[far][MEANING].found));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn place_in_words(place: Option<usize>) -> String {
    match place {
        Some(p) => format!("at place {}", p),
        None => "not among the first ten".to_string(),
    }
}

// A measurement with nothing to pass or fail: it prints what it measured and keeps it in work/quality/.
#[test]
fn with_the_model_in_use_poorly_read_text_and_sheets_are_measured() {
    let Some(model) = real_model(BASE) else {
        eprintln!("LEFT OUT: the files of the model in use, {}, are not on this computer (looked in work/model). What poorly read text and sheets gain from the model was not measured.", BASE);
        return;
    };
    let set = set();
    let all = questions(&set, "questions");
    let mut out: Vec<String> = Vec::new();

    // ---- Text as a poor scan gives it. The questions in other words and in another language, against the same
    // texts read well, and read with 2, 6 and 12 signs in a hundred wrong.
    let asked: Vec<&Question> = all.iter().filter(|q| q.kind == OTHER || q.kind == CROSS).collect();
    out.push(format!("Text read by text recognition. {} questions (in other words, and in another language).", asked.len()));
    out.push("In how many the right text stood among the first ten (and among the first three):".to_string());
    out.push(format!("{:<34} {:>14} {:>15} {:>15}", "the texts with the answers", "words alone", "meaning alone", "both together"));
    let mut example = String::new();
    for per_thousand in [0usize, 20, 60, 120] {
        let docs = library(&set, per_thousand, None);
        if per_thousand == 60 {
            example = docs[0].text.clone();
        }
        let r = round(&format!("quality-scan-{}", per_thousand), &docs, &asked, &model);
        let cell = |way: usize| {
            let (_, _, three, ten) = counts(&asked, &r.answers, None, way);
            format!("{} ({})", ten, three)
        };
        let name = if per_thousand == 0 { "read well".to_string() } else { format!("{} signs in a hundred read wrongly", per_thousand / 10) };
        out.push(format!("{:<34} {:>14} {:>15} {:>15}", name, cell(WORDS), cell(MEANING), cell(BOTH)));
    }
    out.push(format!("One text with 6 signs in a hundred read wrongly: {}", example));

    // ---- Sheets. The six made-up sheets, given an ending that lets them go through the model, each asked for
    // in plain words that are not in its cells.
    let sheets: Vec<Question> = set["sheets"].as_array().unwrap().iter().map(|sh| Question { kind: "a sheet".to_string(), language: s(sh, "language"), question: s(sh, "question"), right: vec![s(sh, "id")] }).collect();
    let asked: Vec<&Question> = sheets.iter().collect();
    let docs = library(&set, 0, Some(".txt"));
    let without = library(&set, 0, None);
    let r = round("quality-sheets", &docs, &asked, &model);
    let chars: usize = docs.iter().filter(|d| d.id.starts_with("S-")).map(|d| d.text.chars().count()).sum();
    out.push(String::new());
    out.push(format!("Sheets. Six made-up sheets of {} rows each ({} characters together), put through the model for this measurement.", 41, chars));
    out.push(format!("They add {} texts to the {} others. Each asked for in plain words that are not in its cells:", docs.len() - without.len(), without.len()));
    for (q, a) in asked.iter().zip(&r.answers) {
        out.push(format!("  \"{}\": words alone {}, meaning alone {}, both together {}", q.question, place_in_words(a[WORDS].place(&q.right)), place_in_words(a[MEANING].place(&q.right)), place_in_words(a[BOTH].place(&q.right))));
    }
    keep("poorly-read-text-and-sheets", &out.join("\n"));
}

/// The made-up texts for one word that stands in many texts (see "many_about" in the set): those that hold it,
/// called "holds:<word>", and, for an ordinary word, those that say the same in another language without
/// it, called "says:<word>".
fn many_texts(set: &Value, entry: &Value, dice: &mut Dice) -> Vec<Doc> {
    let word = s(entry, "word");
    let folder: String = word.chars().filter(|c| c.is_alphanumeric()).collect();
    let mut docs: Vec<Doc> = Vec::new();
    let with: Vec<(String, String)> = entry["with"].as_object().unwrap().iter().map(|(l, t)| (l.clone(), t.as_str().unwrap().to_string())).collect();
    let without: Vec<(String, String)> = entry["without"].as_object().unwrap().iter().map(|(l, t)| (l.clone(), t.as_str().unwrap().to_string())).collect();
    for (group, id, sentences, how_many) in [("with", "holds", &with, 24usize), ("without", "says", &without, 12usize)] {
        if sentences.is_empty() {
            continue;
        }
        for n in 0..how_many {
            // The word stands once, in the middle of a long text: twelve other sentences around its own.
            let (language, sentence) = &sentences[n % sentences.len()];
            let mut text: Vec<String> = (0..6).map(|_| filler_sentence(set, language, dice)).collect();
            text.push(sentence.clone());
            text.extend((0..6).map(|_| filler_sentence(set, language, dice)));
            docs.push(Doc { id: format!("{}:{}", id, word), path: format!("{}/Many/{}/{} {}-{:02}.txt", archive(language), folder, group, language, n + 1), text: text.join(" ") });
        }
    }
    docs
}

/// What the 82 questions could not show (since 0.1.16): a word that stands in many texts. For
/// each such word, how many of the first ten results hold it, by each of the three ways. The first rule
/// is that both together are never worse than words alone, and here that is held to: a failure of the
/// test, not a line in a report.
/// As measured on 28 November 2026 with the model in use. With the lists taking turns place by place (until
/// 0.1.15): the two names and the code ten of ten by all three ways, because the model itself brings the
/// texts that hold a rare word; "timetable" ten by words alone and eight by both together, and the test
/// failed. With the rule of 0.1.16: ten of ten for all five words. The 82 questions gave the same figures
/// before and after, with both models.
#[test]
fn with_the_model_in_use_a_word_that_stands_in_many_texts_is_measured() {
    let Some(model) = real_model(BASE) else {
        eprintln!("LEFT OUT: the files of the model in use, {}, are not on this computer (looked in work/model). What becomes of a word that stands in many texts was not measured.", BASE);
        return;
    };
    let set = set();
    let mut docs = library(&set, 0, None);
    let before = docs.len();
    let mut dice = Dice(20261128);
    let entries: Vec<&Value> = set["many"].as_array().unwrap().iter().collect();
    for e in &entries {
        docs.extend(many_texts(&set, e, &mut dice));
    }
    let asked_owned: Vec<Question> = entries.iter().map(|e| Question { kind: s(e, "what"), language: "en".to_string(), question: s(e, "word"), right: vec![format!("holds:{}", s(e, "word"))] }).collect();
    let asked: Vec<&Question> = asked_owned.iter().collect();
    let r = round("quality-many", &docs, &asked, &model);
    let mut out = vec![
        format!("A word that stands in many texts. {} made-up texts beside the {} of the set; each word stands in 24 of them.", docs.len() - before, before),
        "Of the first ten results, how many hold the word (and, for an ordinary word, how many say the same in another language without it):".to_string(),
        format!("{:<14} {:<17} {:<26} {:>12} {:>14} {:>14}", "the word", "what it is", "", "words alone", "meaning alone", "both together"),
    ];
    let mut worse: Vec<String> = Vec::new();
    for (e, (q, a)) in entries.iter().zip(asked.iter().zip(&r.answers)) {
        let says = format!("says:{}", q.question);
        let cell = |way: usize| {
            let holds = a[way].shown.iter().filter(|id| q.right.contains(id)).count();
            let same = a[way].shown.iter().filter(|id| **id == says).count();
            if e["without"].as_object().unwrap().is_empty() { format!("{}", holds) } else { format!("{} ({})", holds, same) }
        };
        let used = if e["shaped"].as_bool().unwrap() { "looked at for the rule" } else { "kept aside, asked after" };
        out.push(format!("{:<14} {:<17} {:<26} {:>12} {:>14} {:>14}", q.question, q.kind, used, cell(WORDS), cell(MEANING), cell(BOTH)));
        let holds = |way: usize| a[way].shown.iter().filter(|id| q.right.contains(id)).count();
        if holds(BOTH) < holds(WORDS) {
            worse.push(format!("\"{}\": {} by words alone, {} by both together", q.question, holds(WORDS), holds(BOTH)));
        }
    }
    out.push(String::new());
    out.push(if worse.is_empty() { "Both together show a text that holds the word wherever words alone show one: for every word.".to_string() } else { format!("BOTH TOGETHER SHOW FEWER TEXTS THAT HOLD THE WORD THAN WORDS ALONE: {}", worse.join("; ")) });
    keep("a-word-in-many-texts", &out.join("\n"));
    assert!(worse.is_empty(), "both together are worse than words alone (the first rule): {}", worse.join("; "));
}
