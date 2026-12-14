// Suite 9: searching by words and meaning together, with one model for all the copies of the engine.
// Judged: a text found by its meaning where the words of the question do not stand in it; the two lists merged
// into one; names and codes still found by their words; the lists and the filters applied to what meaning
// finds; a copy that does not hold the model getting its question answered through files; another copy taking
// the model over when the first one stops; and the search going on by words, and saying so, when no answer
// comes in time.
//
// All but the last test use the stand-in for the model (src/pass.rs). The stand-in takes a few made-up groups
// of words for one and the same ("contract", "agreement", "contrato", "acordo"; "ends", "expires", "termina"),
// which lets a test ask in other words or in another language. The last test uses the real model, and says
// LEFT OUT where its files are not on the computer.
mod common;
use common::*;
use serde_json::{json, Value};
use std::path::Path;

const LOOK: (&str, &str) = ("DATASEARCH_LOOK_MS", "150");
const BEAT: (&str, &str) = ("DATASEARCH_LOCK_BEAT_MS", "100");
const ON: (&str, &str) = ("DATASEARCH_MEANING", "on");
const STAND_IN: (&str, &str) = ("DATASEARCH_TEST_MODEL", "stand-in-for-the-tests");

const ACORDO: &str = "Alder Works UK/Contratos/acordo.txt";
const RENEWAL: &str = "Alder Works UK/Contracts/renewal.txt";
const GARDEN: &str = "Personal/Notes/garden.txt";
const PRICES: &str = "Birch Labs/Finance/prices.xlsx";
const SHEET: &str = "Birch Labs/Safety/AB1150 sheet.txt";

fn start(home: &Path, more: &[(&str, &str)]) -> Copy {
    let mut settings = vec![LOOK, BEAT, ON, STAND_IN];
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

/// Five made-up documents. One says in Portuguese what the question will ask in English.
fn library(s: &Standin) {
    s.documents(&[
        (ACORDO, "O acordo termina."),
        (RENEWAL, "The contract expires in December."),
        (GARDEN, "Tomatoes and beans were planted in the garden."),
        (PRICES, "contract price list expires"),
        (SHEET, "Safety data sheet for product AB1150."),
    ]);
    s.confirm(&[]);
}

fn through(copy: &mut Copy, texts: usize) -> String {
    status_with(copy, &format!("The pass of the model is complete, as of")).lines().find(|l| l.contains("texts have been through it")).map(|l| assert!(l.contains(&format!("{} of {} texts", texts, texts)), "{}", l)).map(|_| String::new()).unwrap_or_default()
}

#[test]
fn a_text_is_found_by_its_meaning_and_the_two_lists_become_one() {
    let dir = scratch("ms-found");
    let home = dir.join("home");
    let s = Standin::new(&home);
    library(&s);
    let mut copy = start(&home, &[("DATASEARCH_TEST_MEANING_ALONE", "for-the-tests-only")]);
    status_with(&mut copy, "Taken in: 5 (");
    through(&mut copy, 4);

    let reply = ask(&mut copy, json!({ "query": "contract expires" }));
    assert!(reply.starts_with("3 results for \"contract expires\" (by words and meaning; no filters)."), "{}", reply);
    // The text with both words comes first: the words found it and the meaning found it, and it holds every
    // word of the question, so it has the points of both lists. Then two texts with points from one list each,
    // and the same number of them: the spreadsheet, which the words found (spreadsheets do not go through the
    // model), and the Portuguese text, which holds neither word and was found by its meaning alone. With equal
    // points the lists take turns. The words go first here, because the text they found first holds every
    // word of the question.
    assert_eq!(results(&reply), [format!("Tresorit: {}", RENEWAL), format!("Tresorit: {}", PRICES), format!("Tresorit: {}", ACORDO)], "{}", reply);
    // One more word in the question, which stands in no text. Now no text holds every word of the question:
    // meaning goes first, and the text that both lists found has the points of its better place only. So the
    // Portuguese text, the nearest by meaning, is first; then the first by words; then the text in both lists,
    // which is second in each.
    let reply = ask(&mut copy, json!({ "query": "contract expires soon" }));
    assert_eq!(results(&reply)[..3], [format!("Tresorit: {}", ACORDO), format!("Tresorit: {}", PRICES), format!("Tresorit: {}", RENEWAL)], "{}", reply);
    // Meaning brings as many texts as the list is to show, and no more. (Seen by meaning alone, the way of
    // searching that only the tests may ask for: two texts are near, and of a list of one the nearest is all.)
    let reply = ask(&mut copy, json!({ "query": "contract expires", "mode": "meaning_alone" }));
    assert!(reply.starts_with("2 results for \"contract expires\" (by meaning alone, for the tests; mode=meaning_alone)."), "{}", reply);
    let reply = ask(&mut copy, json!({ "query": "contract expires", "mode": "meaning_alone", "limit": 1 }));
    assert!(reply.starts_with("1 result for \"contract expires\" (by meaning alone, for the tests; mode=meaning_alone, limit=1)."), "{}", reply);
    assert_eq!(results(&reply), [format!("Tresorit: {}", ACORDO)]);
    let reply = ask(&mut copy, json!({ "query": "contract expires" }));
    let r = result_lines(&reply, &format!("Tresorit: {}", ACORDO));
    assert_eq!(r[2], "   Excerpt: O acordo termina.");
    assert_eq!(r[3], "   Found by its meaning: the words of the question do not stand in it.");
    assert_eq!(r[4], format!("   To read it: tresorit_read_file {{\"path\":\"{}\"}}", ACORDO));
    assert!(!result_lines(&reply, &format!("Tresorit: {}", RENEWAL)).join("\n").contains("Found by its meaning"), "a text that the words found carries no such line");
    assert!(reply.contains("Meaning: 4 of 4 texts have been through the model; the others, and 1 left to words alone by the rule, are found by their words only."), "the cover says how far meaning reaches: {}", reply);
    assert!(reply.contains("It cannot show that something does not exist."));

    // Asked for words alone: the Portuguese text is not found, and the reply says which way it searched.
    let reply = ask(&mut copy, json!({ "query": "contract expires", "mode": "words" }));
    assert!(reply.starts_with("2 results for \"contract expires\" (by words; mode=words)."), "{}", reply);
    assert_eq!(results(&reply), [format!("Tresorit: {}", PRICES), format!("Tresorit: {}", RENEWAL)], "by words alone the shorter text stands first");
    assert!(!reply.contains("Meaning:"), "{}", reply);
    // Asked for both by name: the same as asking for nothing.
    assert_eq!(results(&ask(&mut copy, json!({ "query": "contract expires", "mode": "words_and_meaning" }))).len(), 3);

    // A name or a code is found by its words, and nothing is added to it by a guess at its meaning.
    let reply = ask(&mut copy, json!({ "query": "AB1150" }));
    assert_eq!(results(&reply), [format!("Tresorit: {}", SHEET)], "{}", reply);
    assert!(!reply.contains("Found by its meaning"));
    // A question that nothing answers, by words or by meaning: nothing found, with the sentence on confirming.
    let reply = ask(&mut copy, json!({ "query": "xylophone orchestra" }));
    assert!(reply.starts_with("Nothing found for \"xylophone orchestra\" (by words and meaning; no filters)."), "{}", reply);
    assert!(reply.contains("never proof"));

    // The filters hold for what meaning finds as for what words find.
    assert_eq!(results(&ask(&mut copy, json!({ "query": "contract expires", "folder": "Alder Works UK/Contratos" }))), [format!("Tresorit: {}", ACORDO)]);
    assert_eq!(results(&ask(&mut copy, json!({ "query": "contract expires", "file_type": "xlsx" }))), [format!("Tresorit: {}", PRICES)]);
    let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": "contract expires", "source": "mail" }));
    assert!(is_error && reply.starts_with("Nothing was searched"), "{}", reply);

    // The log: the question, the way, the places. And no file of a question is left in the folder.
    let (log, _) = copy.call("datasearch_access_log", json!({ "lines": 100 }));
    assert!(log.contains(&format!("\"contract expires\"; no filters; 3 result(s), 3 shown (by words and meaning): Tresorit: {}; Tresorit: {}; Tresorit: {}", RENEWAL, PRICES, ACORDO)), "{}", log);
    let waiting = listing(&home.join("RustDataSearch").join("index").join("meaning").join("ask"));
    assert!(waiting.is_empty(), "every question and every answer was removed: {:?}", waiting);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn what_meaning_finds_is_held_back_by_the_do_not_index_list_at_the_moment_of_the_search() {
    let dir = scratch("ms-list");
    let home = dir.join("home");
    let s = Standin::new(&home);
    s.documents(&[("Alder Works UK/Vault/acordo.txt", "O acordo termina."), (RENEWAL, "The contract expires in December."), (GARDEN, "Tomatoes and beans were planted in the garden.")]);
    s.confirm(&[]);
    // This copy looks at the sources once, at its start, and then not again for an hour.
    let mut copy = start(&home, &[("DATASEARCH_LOOK_MS", "3600000")]);
    status_with(&mut copy, "3 of 3 texts have been through it");
    assert_eq!(results(&ask(&mut copy, json!({ "query": "contract expires" }))).len(), 2);
    // The folder goes on the list. The engine has not looked again: it still holds the text and its rows.
    s.confirm(&["Alder Works UK/Vault"]);
    let reply = ask(&mut copy, json!({ "query": "contract expires" }));
    assert_eq!(results(&reply), [format!("Tresorit: {}", RENEWAL)], "a text on the list is not shown, whichever way it would have been found: {}", reply);
    assert!(!reply.contains("acordo"), "{}", reply);
    assert!(rows_in(&home.join("RustDataSearch"), "stand-in-for-the-tests").unwrap().contains_key(&number_of("O acordo termina.")), "the engine has indeed not looked again");
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn a_copy_that_does_not_hold_the_model_gets_its_question_answered_and_another_takes_over_when_the_holder_stops() {
    let dir = scratch("ms-copies");
    let home = dir.join("home");
    let s = Standin::new(&home);
    library(&s);
    let mut copies: Vec<Copy> = (0..3).map(|_| start(&home, &[])).collect();
    status_with(&mut copies[0], "Taken in: 5 (");
    through(&mut copies[0], 4);
    let holder = (0..3).find(|i| copies[*i].status().contains("Background work: this copy is the one that does it.")).expect("one copy does the background work");
    let other = (holder + 1) % 3;
    // The copy that does not do the background work asks by meaning, and gets the Portuguese text.
    let reply = ask(&mut copies[other], json!({ "query": "contract expires" }));
    assert!(reply.contains("(by words and meaning; no filters)"), "{}", reply);
    assert_eq!(results(&reply)[2], format!("Tresorit: {}", ACORDO));
    // The model is in memory in one copy only, and the status report of each copy says which it is.
    let with_model: Vec<bool> = copies.iter_mut().map(|c| c.status().contains("It holds the model in memory now.")).collect();
    assert_eq!(with_model.iter().filter(|m| **m).count(), 1, "{:?}", with_model);
    assert!(with_model[holder], "it is the copy that does the background work");
    // A copy that asked and then stopped before it could fetch its answer: its question lies in the folder with
    // nobody waiting for it. (Made here by writing a question by hand.) The copy with the model answers it and
    // removes the question, so that it is not answered again and again.
    let folder = home.join("RustDataSearch").join("index").join("meaning").join("ask");
    std::fs::write(folder.join("left-behind.q"), "contract expires").unwrap();
    wait_until("the question left behind is answered and removed", 60, || folder.join("left-behind.a").exists() && !folder.join("left-behind.q").exists());
    assert_eq!(std::fs::metadata(folder.join("left-behind.a")).unwrap().len(), 384 * 4, "the answer is a row of 384 numbers");
    std::fs::remove_file(folder.join("left-behind.a")).unwrap();
    // All three give the same list in the same order.
    let lists: Vec<Vec<String>> = copies.iter_mut().map(|c| results(&ask(c, json!({ "query": "contract expires" })))).collect();
    assert!(lists.iter().all(|l| *l == lists[0]) && lists[0].len() == 3, "{:?}", lists);

    // The copy with the model is stopped abruptly. Another takes the work over, opens the model, and answers.
    let gone = copies.remove(holder);
    gone.kill();
    let asker = &mut copies[0];
    wait_until("another copy answers by meaning", 60, || ask(asker, json!({ "query": "contract expires" })).contains("(by words and meaning; no filters)"));
    assert_eq!(results(&ask(&mut copies[0], json!({ "query": "contract expires" })))[2], format!("Tresorit: {}", ACORDO));
    let with_model: Vec<bool> = copies.iter_mut().map(|c| c.status().contains("It holds the model in memory now.")).collect();
    assert_eq!(with_model.iter().filter(|m| **m).count(), 1, "again one copy holds the model: {:?}", with_model);
    for c in copies.drain(..) {
        assert_eq!(c.stop(), 0);
    }
    let waiting = listing(&home.join("RustDataSearch").join("index").join("meaning").join("ask"));
    assert!(waiting.is_empty(), "no question and no answer is left in the folder: {:?}", waiting);
    s.assert_untouched();
}

/// Holds a copy up (as a Mac under great strain would) or lets it go on.
/// A made-up text of thirty words that stand in no other text of the test, around one word given.
fn among_thirty_words(word: &str, n: usize) -> String {
    const PARTS: [&str; 12] = ["bra", "dol", "fen", "gim", "hur", "jat", "kel", "mov", "nup", "rix", "sab", "tuv"];
    let mut words: Vec<String> = (0..30).map(|j| format!("{}{}{}", PARTS[n % 12], PARTS[(n * 5 + j) % 12], PARTS[(j * 7 + n / 12) % 12])).collect();
    words.insert(15, word.to_string());
    words.join(" ")
}

/// Found before 0.1.16, by reading and with a probe: the two lists took turns place by
/// place, so of ten places shown at most five went to what the words had found, however many texts held the
/// word. For a name that stands in many documents (the commonest search there is), half of the first page
/// was texts that do not hold it, and a text at place six to ten by words was not shown at all: "both
/// together" was worse than "words alone", which the first rule of tests/quality.rs forbids.
#[test]
fn a_text_that_holds_every_word_of_the_question_is_never_below_one_that_holds_none_of_them() {
    let dir = scratch("ms-many");
    let home = dir.join("home");
    let s = Standin::new(&home);
    // Ten texts hold the word "invoice" among thirty other words each. Ten say "Fatura" and one word more: to
    // the stand-in for the model that is the same as "invoice", and they are much nearer to the question than
    // the long ones. Three texts hold a made-up name.
    let invoices: Vec<(String, String)> = (0..10).map(|n| (format!("Birch Labs/Invoices/invoice {:02}.txt", n + 1), among_thirty_words("invoice", n))).collect();
    const MORE: [&str; 10] = ["alfa", "beta", "gama", "delta", "zeta", "iota", "kapa", "lambda", "sigma", "omega"];
    let faturas: Vec<(String, String)> = (0..10).map(|n| (format!("Birch Labs/Faturas/fatura {:02}.txt", n + 1), format!("Fatura {}.", MORE[n]))).collect();
    let named: Vec<(String, String)> = (0..3).map(|n| (format!("Birch Labs/Customers/note {:02}.txt", n + 1), among_thirty_words("quillmere", 20 + n))).collect();
    let all: Vec<(&str, &str)> = invoices.iter().chain(&faturas).chain(&named).map(|(p, t)| (p.as_str(), t.as_str())).collect();
    s.documents(&all);
    s.confirm(&[]);
    let mut copy = start(&home, &[("DATASEARCH_TEST_MEANING_ALONE", "for-the-tests-only")]);
    status_with(&mut copy, "Taken in: 23 (");
    through(&mut copy, 23);
    let holds = |labels: &[String], folder: &str| labels.iter().filter(|l| l.contains(folder)).count();

    // By words alone: the ten that hold the word.
    let by_words = results(&ask(&mut copy, json!({ "query": "invoice", "mode": "words" })));
    assert_eq!((by_words.len(), holds(&by_words, "/Invoices/")), (10, 10), "{:?}", by_words);
    // By meaning alone (the way of the tests): the ten that do not hold it are the nearest.
    let by_meaning = results(&ask(&mut copy, json!({ "query": "invoice", "mode": "meaning_alone" })));
    assert_eq!(holds(&by_meaning, "/Faturas/"), 10, "{:?}", by_meaning);
    // Both together: the ten that hold the word, in the order of the words. Never fewer than words alone show.
    let reply = ask(&mut copy, json!({ "query": "invoice" }));
    assert!(reply.contains("(by words and meaning; no filters)"), "{}", reply);
    let both = results(&reply);
    assert_eq!(both, by_words, "both together show what words alone show, in the same order");
    // The page has no room for the ten texts found by meaning alone, and the reply says so: how many they
    // are, and how to see them. (Since 0.1.17. Before, "20 results ... The best 10 are shown" was all, and
    // nothing told Claude that the other ten were of another kind.)
    assert!(reply.starts_with("20 results for \"invoice\" (by words and meaning; no filters). The best 10 are shown.\nOf the 10 not shown, 10 were found by meaning alone: the words of the question do not stand in them. A larger \"limit\" shows them.\n"), "{}", reply);
    // By words alone nothing is held off, and nothing is said.
    assert!(!ask(&mut copy, json!({ "query": "invoice", "mode": "words", "limit": 4 })).contains("found by meaning alone"));
    // Twelve asked for: two of the ten found by meaning alone are on the page, eight are not.
    let reply = ask(&mut copy, json!({ "query": "invoice", "limit": 12 }));
    assert!(reply.contains("The best 12 are shown.\nOf the 8 not shown, 8 were found by meaning alone: the words of the question do not stand in them. A larger \"limit\" shows them.\n"), "{}", reply);
    // One alone held off: said of one. (Until 0.1.18 the line said "shows them".)
    let reply = ask(&mut copy, json!({ "query": "invoice", "limit": 19 }));
    assert!(reply.contains("The best 19 are shown.\nOf the 1 not shown, 1 was found by meaning alone: the words of the question do not stand in it. A larger \"limit\" shows it.\n"), "{}", reply);
    // The page holds them all: nothing is said.
    // With room for twenty, the ten found by meaning alone follow, each marked as such.
    let reply = ask(&mut copy, json!({ "query": "invoice", "limit": 20 }));
    let twenty = results(&reply);
    assert_eq!((twenty.len(), holds(&twenty[..10], "/Invoices/"), holds(&twenty[10..], "/Faturas/")), (20, 10, 10), "{:?}", twenty);
    assert_eq!(reply.matches("Found by its meaning: the words of the question do not stand in it.").count(), 10, "{}", reply);
    assert!(reply.starts_with("20 results for \"invoice\"") && !reply.contains("found by meaning alone"), "{}", reply);

    // A name that stands in three texts: those three first, and only then what meaning brings.
    let reply = ask(&mut copy, json!({ "query": "Quillmere" }));
    let found = results(&reply);
    assert_eq!(holds(&found[..3], "/Customers/"), 3, "{:?}", found);
    assert_eq!(holds(&found, "/Customers/"), 3);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

fn signal(copy: &Copy, which: i32) {
    assert_eq!(unsafe { libc::kill(copy.pid() as i32, which) }, 0);
}

#[test]
fn a_copy_that_was_held_up_and_lost_the_background_work_lets_the_model_go() {
    let dir = scratch("ms-held-up");
    let home = dir.join("home");
    let s = Standin::new(&home);
    library(&s);
    // A lock that is not renewed for three seconds counts as left behind.
    let stale = ("DATASEARCH_LOCK_STALE_MS", "3000");
    let mut first = start(&home, &[stale]);
    status_with(&mut first, "Background work: this copy is the one that does it.");
    through(&mut first, 4);
    assert!(first.status().contains("It holds the model in memory now."));
    let mut second = start(&home, &[stale]);
    assert!(!second.status().contains("It holds the model in memory now."));

    // The first copy is held up for longer than that. It is alive, but it does nothing.
    signal(&first, libc::SIGSTOP);
    status_with(&mut second, "Background work: this copy is the one that does it.");
    let reply = ask(&mut second, json!({ "query": "contract expires" }));
    assert!(reply.contains("(by words and meaning; no filters)"), "{}", reply);
    assert!(second.status().contains("It holds the model in memory now."));

    // It goes on. The work is no longer its own, and so it keeps no model: one copy holds it, not two.
    signal(&first, libc::SIGCONT);
    status_with(&mut first, "Background work: done by another copy of the engine");
    wait_until("the copy that lost the work lets the model go", 60, || !first.status().contains("It holds the model in memory now."));
    assert!(second.status().contains("It holds the model in memory now."));
    // And it still gets its questions answered, by the copy that holds the model now.
    let reply = ask(&mut first, json!({ "query": "contract expires" }));
    assert!(reply.contains("(by words and meaning; no filters)"), "{}", reply);
    assert_eq!(results(&reply)[2], format!("Tresorit: {}", ACORDO));
    assert!(!first.status().contains("It holds the model in memory now."));
    assert_eq!(first.stop(), 0);
    assert_eq!(second.stop(), 0);
    s.assert_untouched();
}

#[test]
fn when_no_answer_comes_in_time_the_search_goes_on_by_words_and_says_so() {
    let dir = scratch("ms-late");
    let home = dir.join("home");
    let s = Standin::new(&home);
    library(&s);
    // The stand-in takes three seconds for every text, and a copy waits three tenths of a second for its answer.
    let mut copy = start(&home, &[("DATASEARCH_TEST_MODEL_SLOW_MS", "3000"), ("DATASEARCH_ASK_WAIT_MS", "300")]);
    status_with(&mut copy, "Taken in: 5 (");
    // Asked before any text has been through the model: by words, and the reply says why.
    let reply = ask(&mut copy, json!({ "query": "contract expires" }));
    assert!(reply.contains("(by words only: no text has been through the model yet; no filters)") || reply.contains("(by words only: the pass of the model has not begun yet; no filters)") || reply.contains("did not answer within 0.3 seconds"), "{}", reply);
    assert_eq!(results(&reply), [format!("Tresorit: {}", PRICES), format!("Tresorit: {}", RENEWAL)], "what the words find is shown all the same: {}", reply);
    // Asked once a text has been through: the model is busy for seconds, and no answer comes in time.
    wait_until("the first text has been through the model", 60, || rows_in(&home.join("RustDataSearch"), "stand-in-for-the-tests").map(|r| !r.is_empty()).unwrap_or(false));
    let reply = ask(&mut copy, json!({ "query": "contract expires" }));
    assert!(reply.contains("(by words only: the copy of the engine that holds the model did not answer within 0.3 seconds (it may be busy); no filters)"), "{}", reply);
    assert_eq!(results(&reply), [format!("Tresorit: {}", PRICES), format!("Tresorit: {}", RENEWAL)]);
    assert!(!reply.contains("Found by its meaning"));
    let waiting: Vec<String> = listing(&home.join("RustDataSearch").join("index").join("meaning").join("ask")).into_iter().filter(|f| f.contains(".q")).collect();
    assert!(waiting.is_empty(), "the question that got no answer is taken back out of the folder: {:?}", waiting);
    copy.kill();
    s.assert_untouched();
}

#[test]
fn with_the_real_model_a_question_in_english_finds_a_text_in_portuguese() {
    let Some(model) = real_model(MODEL_IN_USE) else {
        eprintln!("LEFT OUT: the files of the model in use, {}, are not on this computer (looked in work/model). The search with the real model did not run.", MODEL_IN_USE);
        return;
    };
    let dir = scratch("ms-real");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let contrato = "Alder Works UK/Contratos/fornecimento.txt";
    s.documents(&[
        (contrato, "O contrato de fornecimento com a Alder Works termina no fim do ano e renova-se automaticamente, salvo aviso por escrito."),
        (GARDEN, "Tomatoes and beans were planted in the garden in spring, and the fence was painted green."),
        ("Birch Labs/Facturas/factura.txt", "La factura de Cedar Freight se pag\u{f3} con retraso porque el albar\u{e1}n no coincid\u{ed}a."),
    ]);
    s.confirm(&[]);
    let mut copy = Copy::start(&home, &[LOOK, BEAT, ON, ("DATASEARCH_MODEL_DIR", model.to_str().unwrap()), ("DATASEARCH_ASK_WAIT_MS", "60000")]);
    copy.hello();
    status_with(&mut copy, "3 of 3 texts have been through it");
    // Not one word of the question stands in the Portuguese text.
    let reply = ask(&mut copy, json!({ "query": "When does the supply agreement expire, and is it renewed?" }));
    assert!(reply.contains("(by words and meaning; no filters)"), "{}", reply);
    let found = results(&reply);
    assert_eq!(found.first(), Some(&format!("Tresorit: {}", contrato)), "the Portuguese contract comes first: {}", reply);
    assert!(result_lines(&reply, &format!("Tresorit: {}", contrato)).join("\n").contains("Found by its meaning: the words of the question do not stand in it."), "{}", reply);
    // By words alone the same question finds nothing of it.
    let reply = ask(&mut copy, json!({ "query": "When does the supply agreement expire, and is it renewed?", "mode": "words" }));
    assert!(!results(&reply).contains(&format!("Tresorit: {}", contrato)), "{}", reply);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

/// "Show nothing" (since 0.1.16): a source whose index the engine can no longer
/// read is shown by no search. That holds for what meaning would find as well as for what the words would.
#[test]
fn what_meaning_would_find_in_a_source_that_can_no_longer_be_read_is_not_shown() {
    let dir = scratch("ms-refused");
    let home = dir.join("home");
    let s = Standin::new(&home);
    library(&s);
    let mut copy = start(&home, &[]);
    status_with(&mut copy, "Taken in: 5 (");
    through(&mut copy, 4);
    // Found by its meaning alone: the Portuguese text holds neither word of the question.
    let reply = ask(&mut copy, json!({ "query": "agreement ends" }));
    assert_eq!(results(&reply).first().map(String::as_str), Some(format!("Tresorit: {}", ACORDO).as_str()), "{}", reply);
    // Tresorit Files now writes a catalog of a version the engine does not know.
    let catalog = s.index.join("catalog.json");
    let good = std::fs::read_to_string(&catalog).unwrap();
    s.write_catalog_raw(&good.replacen("\"v\":3", "\"v\":4", 1));
    status_with(&mut copy, "Tresorit documents: NOT COVERED");
    let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": "agreement ends" }));
    assert!(is_error && reply.contains("Tresorit documents: NOT COVERED.") && reply.contains("shows none of them"), "{}", reply);
    assert!(!reply.to_lowercase().contains("acordo") && !reply.contains("To read it"), "nothing of what is held is shown: {}", reply);
    // Read again: shown again, and no text went through the model a second time.
    s.write_catalog_raw(&good);
    status_with(&mut copy, "Tresorit documents: taken in as of");
    let reply = ask(&mut copy, json!({ "query": "agreement ends" }));
    assert_eq!(results(&reply).first().map(String::as_str), Some(format!("Tresorit: {}", ACORDO).as_str()), "{}", reply);
    assert_eq!(log_with(&mut copy, "the pass of the model").matches("is under way").count(), 1, "the pass ran once");
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}
