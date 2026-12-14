// Suite 4: searching by words. Made-up documents in English, Portuguese and Spanish go into a stand-in for the
// index of Tresorit Files; the real program takes them in and is asked questions as the Claude app would ask.
// Judged: what is found and in which order, word forms, exact phrases, the filters, the shape of every result
// (source, place, date, excerpt, next call, marks, all places of the same text), the statement of cover, the
// access log, and the "do not index" list applied again at the moment of the search.
mod common;
use common::*;
use serde_json::{json, Value};
use std::path::Path;

const FAST: [(&str, &str); 2] = [("DATASEARCH_LOOK_MS", "150"), ("DATASEARCH_LOCK_BEAT_MS", "100")];

const CONTRACT: &str = "Alder Works UK/Contracts/Supply agreement 2026.docx";
const CONTRATO: &str = "Alder Works UK/Contratos/Contrato de fornecimento.pdf";
const FACTURA: &str = "Birch Labs/Facturas/Factura 4711.pdf";
const FACTURA_COPY: &str = "Personal/Copies/Factura 4711 copy.pdf";
const MENTION: &str = "Birch Labs/Notes/agreement mention.txt";
const GARDEN: &str = "Personal/Notes/garden.txt";
const VAULT: &str = "Alder Works UK/Vault/secret agreement.txt";
const PRICES: &str = "Birch Labs/Finance/prices.xlsx";

fn long_contract() -> String {
    let filler = "This paragraph sets out definitions that matter to nobody outside the legal department. ";
    format!(
        "STARTMARK {}The supply agreement with Alder Works runs until 31 December 2026 and renews itself unless notice is given in writing. Either party may end the agreement for cause. {}ENDMARK",
        filler.repeat(70),
        filler.repeat(70)
    )
}

/// The made-up library: (path, text, date in milliseconds, further marks of the catalog entry).
fn library() -> Vec<(&'static str, String, f64, Value)> {
    vec![
        (CONTRACT, long_contract(), 1791028800000.0, json!({})),
        (CONTRATO, "O contrato de fornecimento com a Alder Works termina no fim do ano. Os contratos anteriores foram renovados sem altera\u{e7}\u{f5}es. Or\u{e7}amento em anexo.".to_string(), 1789041600000.0, json!({ "o": "done", "pg": 2, "n": "2 of 2 page(s) read by text recognition (OCR, Mac built-in); recognised text can contain errors" })),
        (FACTURA, "La factura 4711 de Cedar Freight se pag\u{f3} con retraso. Las facturas pendientes suman 12.500 euros.".to_string(), 1785585600000.0, json!({ "pw": 1 })),
        (FACTURA_COPY, "La factura 4711 de Cedar Freight se pag\u{f3} con retraso. Las facturas pendientes suman 12.500 euros.".to_string(), 1785672000000.0, json!({})),
        (MENTION, "We reached agreement on the supply of samples. A later note on supply follows next week.".to_string(), 1793534400000.0, json!({})),
        (GARDEN, "Tomatoes and beans were planted in the garden in spring.".to_string(), 1746446400000.0, json!({})),
        (VAULT, "A secret agreement kept in the vault, known as project heron.".to_string(), 1792497600000.0, json!({})),
        (PRICES, "Product AB1150 price 9.80 EUR per kg. Product CD2200 price 12.40 EUR per kg.".to_string(), 1789041600000.0, json!({ "tr": 1 })),
    ]
}

fn build(s: &Standin, docs: &[(&'static str, String, f64, Value)]) {
    let mut entries: Vec<(&str, Value)> = Vec::new();
    for (path, text, date, more) in docs {
        s.put_text(path, text);
        let mut e = readable(text, more.clone());
        e["m"] = json!(date);
        entries.push((path, e));
    }
    s.write_catalog(json!(3), &entries);
}

fn start(home: &Path, settings: &[(&str, &str)]) -> Copy {
    let mut copy = Copy::start(home, settings);
    copy.hello();
    copy
}

fn ask(copy: &mut Copy, args: Value) -> String {
    let (text, is_error) = copy.call("datasearch_explore", args);
    assert!(!is_error, "{}", text);
    text
}

/// The places of the results, in the order shown.
fn found(reply: &str) -> Vec<String> {
    reply.lines().filter_map(|l| l.trim_start().split_once(". Tresorit: ").filter(|(n, _)| n.chars().all(|c| c.is_ascii_digit()) && !l.starts_with(' ')).map(|(_, p)| p.to_string())).collect()
}

/// The lines of one result, by its place.
fn result_of<'a>(reply: &'a str, path: &str) -> Vec<&'a str> {
    let lines: Vec<&str> = reply.lines().collect();
    let at = lines.iter().position(|l| l.ends_with(&format!(". Tresorit: {}", path))).unwrap_or_else(|| panic!("no result for {} in:\n{}", path, reply));
    lines[at..].iter().take_while(|l| !l.is_empty()).cloned().collect()
}

#[test]
fn words_their_forms_and_exact_phrases_find_the_right_documents() {
    let dir = scratch("words-found");
    let home = dir.join("home");
    let s = Standin::new(&home);
    build(&s, &library());
    s.confirm(&[]);
    let mut copy = start(&home, &FAST);
    let status = status_with(&mut copy, "Taken in: 8 (");
    assert!(status.contains("They can be searched by words."), "{}", status);
    assert!(status.contains("Texts held in the word index: 7 (each text once"), "eight places hold seven different texts: {}", status);

    // Ranking: the document that answers most of the question comes first.
    let reply = ask(&mut copy, json!({ "query": "supply agreement renews notice" }));
    let order = found(&reply);
    assert_eq!(order[0], CONTRACT, "{}", reply);
    assert!(order.contains(&MENTION.to_string()), "a document with some of the words is in the list too");
    assert!(!order.contains(&GARDEN.to_string()));

    // Word forms, in each of the three languages, and whatever the capitals and accents.
    assert!(found(&ask(&mut copy, json!({ "query": "agreements" }))).contains(&CONTRACT.to_string()), "English: agreements finds agreement");
    assert_eq!(found(&ask(&mut copy, json!({ "query": "renewing" }))), [CONTRACT], "English: renewing finds renews");
    assert_eq!(found(&ask(&mut copy, json!({ "query": "tomato" }))), [GARDEN], "English: tomato finds Tomatoes");
    assert_eq!(found(&ask(&mut copy, json!({ "query": "contrato" }))), [CONTRATO], "Portuguese: contrato finds contrato and contratos");
    assert_eq!(found(&ask(&mut copy, json!({ "query": "renovado" }))), [CONTRATO], "Portuguese: renovado finds renovados");
    assert_eq!(found(&ask(&mut copy, json!({ "query": "ORCAMENTO" }))), [CONTRATO], "without the cedilla and in capitals");
    assert_eq!(found(&ask(&mut copy, json!({ "query": "altera\u{e7}\u{e3}o" }))), [CONTRATO], "Portuguese: the singular with its accents finds the plural");
    assert_eq!(found(&ask(&mut copy, json!({ "query": "ALTERACOES" }))), [CONTRATO], "a word typed without its accents is found as written");
    assert_eq!(found(&ask(&mut copy, json!({ "query": "factura pendiente" }))), [FACTURA], "Spanish: the same text in two places is one result");
    assert_eq!(found(&ask(&mut copy, json!({ "query": "pago" }))), [FACTURA], "Spanish: pago finds pag\u{f3}");
    // Names, numbers and codes are found as written.
    assert_eq!(found(&ask(&mut copy, json!({ "query": "ab1150" }))), [PRICES]);
    assert_eq!(found(&ask(&mut copy, json!({ "query": "4711" }))), [FACTURA]);
    assert_eq!(found(&ask(&mut copy, json!({ "query": "Cedar Freight" }))), [FACTURA]);

    // An exact phrase: the words together and in that order.
    assert_eq!(found(&ask(&mut copy, json!({ "query": "\"supply agreement\"" }))), [CONTRACT], "the note has both words, but not together");
    assert_eq!(found(&ask(&mut copy, json!({ "query": "\"agreement on the supply\"" }))), [MENTION]);
    assert_eq!(found(&ask(&mut copy, json!({ "query": "\"Supply  AGREEMENT\" notice" }))), [CONTRACT]);
    let none = ask(&mut copy, json!({ "query": "\"agreement supply\"" }));
    assert!(found(&none).is_empty(), "{}", none);
    assert!(none.starts_with("Nothing found for \"\"agreement supply\"\""), "{}", none);
    assert!(none.trim_end().ends_with("Nothing found here is never proof. Confirm with the exact search of the connector: tresorit_search_contents for documents, mail_search for mail."), "{}", none);
    assert!(none.contains("Cover: Tresorit documents as of"), "{}", none);

    // A question in plain language: its everyday words ("when", "does", "the", "and") do not drag in every
    // text that has them. The garden note has "and" and "in" and "the", and is not found.
    let plain = ask(&mut copy, json!({ "query": "When does the supply agreement end, and is it renewed in the meantime?" }));
    assert!(!found(&plain).contains(&GARDEN.to_string()), "{}", plain);
    assert!(found(&plain).contains(&CONTRACT.to_string()), "{}", plain);
    // Unless that is all the question holds.
    assert!(!found(&ask(&mut copy, json!({ "query": "in the" }))).is_empty());

    // A word that is nowhere.
    let none = ask(&mut copy, json!({ "query": "xylophone" }));
    assert!(none.starts_with("Nothing found for \"xylophone\" (by words; no filters)."), "{}", none);
    assert!(none.contains("never proof"));
    // Meaning asked for: said plainly that words were used.
    let reply = ask(&mut copy, json!({ "query": "tomato", "mode": "words_and_meaning" }));
    assert!(reply.contains("by words only: search by meaning is switched off in the settings"), "{}", reply);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn every_result_carries_its_place_date_excerpt_next_call_marks_and_all_its_places() {
    let dir = scratch("words-shape");
    let home = dir.join("home");
    let s = Standin::new(&home);
    build(&s, &library());
    s.confirm(&[]);
    let mut copy = start(&home, &FAST);
    status_with(&mut copy, "Taken in: 8 (");
    // (The cover of a reply speaks of both sources: the test waits until the engine has looked at both.)
    status_with(&mut copy, "Mail: NOT COVERED");

    let reply = ask(&mut copy, json!({ "query": "\"supply agreement\" renewing" }));
    assert!(reply.starts_with("1 result for \"\"supply agreement\" renewing\" (by words; no filters)."), "{}", reply);
    let r = result_of(&reply, CONTRACT);
    assert_eq!(r[0], format!("1. Tresorit: {}", CONTRACT));
    assert_eq!(r[1], "   Dated 2026-10-03.");
    let excerpt = r[2].strip_prefix("   Excerpt: ").expect("the third line is the excerpt");
    assert!(excerpt.contains("The supply agreement with Alder Works runs until 31 December 2026 and renews itself"), "the excerpt is cut around the place that answers the question: {}", excerpt);
    assert!(excerpt.starts_with("... ") && excerpt.ends_with(" ..."), "the text goes on at both ends, and the excerpt says so: {}", excerpt);
    let inner = excerpt.trim_start_matches("... ").trim_end_matches(" ...");
    assert!(inner.chars().count() <= 300, "at most 300 characters: {}", inner.chars().count());
    assert!(inner.chars().count() > 150);
    assert!(!inner.contains('\n'));
    assert_eq!(r[3], format!("   To read it: tresorit_read_file {{\"path\":\"{}\"}}", CONTRACT));
    assert_eq!(r.len(), 4, "an ordinary document carries no mark: {:?}", r);
    assert!(!reply.contains("STARTMARK") && !reply.contains("ENDMARK"), "never the whole text");
    assert!(reply.len() < 1500, "the reply stays short whatever the length of the document: {}", reply.len());
    assert!(reply.contains("\nCover: Tresorit documents as of "), "{}", reply);
    assert!(reply.contains("8 of 8 readable documents taken in. Folders on the \"do not index\" list are not covered. Mail: NOT COVERED. No index of Mail Files was found at"), "{}", reply);
    assert!(reply.contains("It cannot show that something does not exist. For exact wording, or to show that something is not there, use tresorit_search_contents or mail_search."), "{}", reply);

    // A short text is shown as it is, without dots.
    let reply = ask(&mut copy, json!({ "query": "tomato" }));
    assert_eq!(result_of(&reply, GARDEN)[2], "   Excerpt: Tomatoes and beans were planted in the garden in spring.");

    // The marks: text recognition with its warning, a password, a document read only in part.
    let reply = ask(&mut copy, json!({ "query": "fornecimento" }));
    let r = result_of(&reply, CONTRATO);
    assert_eq!(r[1], "   Dated 2026-09-10.");
    assert_eq!(r[4], "   Its text was read by text recognition and can contain errors: check figures, names and dates against the original.");
    assert_eq!(r.len(), 5);
    let reply = ask(&mut copy, json!({ "query": "ab1150" }));
    assert_eq!(result_of(&reply, PRICES)[4], "   Only part of this document could be read by Tresorit Files.");

    // The same text in two places: one result, with all its places and each mark of the place shown first.
    let reply = ask(&mut copy, json!({ "query": "facturas" }));
    assert!(reply.starts_with("1 result for"), "{}", reply);
    let r = result_of(&reply, FACTURA);
    assert_eq!(r[4], "   Its text comes from a document that was opened with a password in Tresorit Files.");
    assert_eq!(r[5], "   The same text is in 2 places. Also at:");
    assert_eq!(r[6], format!("     Tresorit: {} (dated 2026-08-02)", FACTURA_COPY));
    assert_eq!(r[3], format!("   To read it: tresorit_read_file {{\"path\":\"{}\"}}", FACTURA));

    // The access log: the question, the filters, how many, which places. Never an excerpt.
    let (log, _) = copy.call("datasearch_access_log", json!({}));
    assert!(log.contains(&format!("| SEARCH   | datasearch_explore | \"\"supply agreement\" renewing\"; no filters; 1 result(s), 1 shown: Tresorit: {}", CONTRACT)), "{}", log);
    assert!(log.contains(&format!("\"facturas\"; no filters; 1 result(s), 1 shown: Tresorit: {}; Tresorit: {}", FACTURA, FACTURA_COPY)), "{}", log);
    assert!(!log.contains("renews itself") && !log.contains("planted") && !log.contains("pendientes"), "no excerpt reaches the log:\n{}", log);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn the_filters_narrow_the_list_and_a_filter_that_makes_no_sense_is_refused() {
    let dir = scratch("words-filters");
    let home = dir.join("home");
    let s = Standin::new(&home);
    build(&s, &library());
    s.confirm(&[]);
    let mut copy = start(&home, &FAST);
    status_with(&mut copy, "Taken in: 8 (");
    let mut all = found(&ask(&mut copy, json!({ "query": "agreement" })));
    all.sort();
    assert_eq!(all, [CONTRACT, VAULT, MENTION], "{:?}", all);

    assert_eq!(found(&ask(&mut copy, json!({ "query": "agreement", "folder": "birch labs" }))), [MENTION], "a folder, compared as Tresorit Files compares names");
    assert_eq!(found(&ask(&mut copy, json!({ "query": "agreement", "folder": "/Alder Works UK/Contracts/" }))), [CONTRACT]);
    assert!(found(&ask(&mut copy, json!({ "query": "agreement", "folder": "Alder Works UK/Contract" }))).is_empty(), "a folder whose name only begins the same way is another folder");
    assert_eq!(found(&ask(&mut copy, json!({ "query": "agreement", "file_type": "DOCX" }))), [CONTRACT]);
    assert_eq!(found(&ask(&mut copy, json!({ "query": "agreement", "file_type": ".txt", "folder": "Birch Labs" }))), [MENTION]);
    let mut late = found(&ask(&mut copy, json!({ "query": "agreement", "after": "2026-10-15" })));
    late.sort();
    assert_eq!(late, [VAULT, MENTION]);
    assert_eq!(found(&ask(&mut copy, json!({ "query": "agreement", "before": "2026-10-15" }))), [CONTRACT]);
    assert_eq!(found(&ask(&mut copy, json!({ "query": "agreement", "after": "2026-10-15", "before": "2026-10-25" }))), [VAULT]);
    // The same text in two places, one of them inside the folder asked for: the result shows that place only.
    let reply = ask(&mut copy, json!({ "query": "factura", "folder": "Personal" }));
    assert_eq!(found(&reply), [FACTURA_COPY]);
    assert!(!reply.contains("Also at"), "{}", reply);

    let reply = ask(&mut copy, json!({ "query": "agreement", "limit": 1 }));
    assert!(reply.starts_with("3 results for \"agreement\" (by words; limit=1). The best 1 are shown."), "{}", reply);
    assert_eq!(found(&reply).len(), 1);

    // Mail is not covered yet, and the reply says so instead of looking in documents.
    let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": "agreement", "source": "mail" }));
    assert!(is_error && reply.starts_with("Nothing was searched for \"agreement\": mail is not covered at this moment."), "{}", reply);
    assert!(found(&reply).is_empty() && reply.contains("Mail: NOT COVERED."));
    assert_eq!(found(&ask(&mut copy, json!({ "query": "agreement", "source": "tresorit" }))).len(), 3);

    // Filters that make no sense are refused, with the reason, and the refusal is logged.
    for (args, want) in [
        (json!({ "query": "agreement", "after": "last week" }), "\"last week\" is not a day"),
        (json!({ "query": "agreement", "before": "2026-02-31" }), "\"2026-02-31\" is not a day"),
        (json!({ "query": "agreement", "limit": 0 }), "\"limit\" must be a whole number from 1 to 50"),
        (json!({ "query": "agreement", "limit": 500 }), "\"limit\" must be a whole number from 1 to 50"),
        (json!({ "query": "agreement", "mode": "magic" }), "\"magic\" is not a way of searching"),
        (json!({ "query": "agreement", "source": "everything" }), "\"everything\" is not a source"),
        (json!({ "query": "?!" }), "holds no word to look for"),
    ] {
        let (text, is_error) = copy.call("datasearch_explore", args.clone());
        assert!(is_error && text.contains(want), "{}: {}", args, text);
    }
    let (log, _) = copy.call("datasearch_access_log", json!({ "lines": 500 }));
    assert_eq!(log.matches("| REFUSED  | datasearch_explore |").count(), 8, "{}", log);
    assert!(log.contains("\"agreement\"; folder=birch labs; 1 result(s), 1 shown: Tresorit: Birch Labs/Notes/agreement mention.txt"), "{}", log);
    assert!(log.contains("\"agreement\"; source=mail; nothing was searched: mail is not covered at this moment"), "{}", log);
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn the_do_not_index_list_is_applied_again_at_the_moment_of_every_search() {
    let dir = scratch("words-list");
    let home = dir.join("home");
    let s = Standin::new(&home);
    build(&s, &library());
    s.confirm(&[]);
    // This copy looks at the source once, at its start, and then not again for an hour.
    let mut copy = start(&home, &[("DATASEARCH_LOOK_MS", "3600000"), ("DATASEARCH_LOCK_BEAT_MS", "100")]);
    status_with(&mut copy, "Taken in: 8 (");
    assert_eq!(found(&ask(&mut copy, json!({ "query": "heron" }))), [VAULT]);

    // The folder goes on the list. The engine has not looked again: it still holds the text.
    s.confirm(&["alder works uk/VAULT"]);
    let reply = ask(&mut copy, json!({ "query": "heron" }));
    assert!(found(&reply).is_empty() && reply.starts_with("Nothing found"), "a place on the list is never shown, whatever the engine still holds: {}", reply);
    assert!(!reply.contains("secret") && !reply.contains("Vault/"), "{}", reply);
    assert!(record(&home.join("RustDataSearch"))["docs"][VAULT].is_object(), "the engine has indeed not looked again");
    let mut left = found(&ask(&mut copy, json!({ "query": "agreement" })));
    left.sort();
    assert_eq!(left, [CONTRACT, MENTION]);

    // The confirmed list disappears altogether: nothing from Tresorit is shown, and the reply says why.
    s.remove(&s.index.join("not-indexed.confirmed.json"));
    let (reply, is_error) = copy.call("datasearch_explore", json!({ "query": "agreement" }));
    assert!(is_error && reply.starts_with("Nothing was searched for \"agreement\""), "{}", reply);
    assert!(found(&reply).is_empty(), "{}", reply);
    assert!(reply.contains("Cover: Tresorit documents: NOT COVERED. No confirmed \"do not index\" list is found in Tresorit Files at this moment, so nothing from Tresorit is shown."), "{}", reply);
    assert!(reply.contains("This is not an answer to the question."));
    assert_eq!(copy.stop(), 0);
    s.assert_untouched();
}

#[test]
fn the_index_follows_what_changes_and_a_second_copy_searches_what_the_first_built() {
    let dir = scratch("words-follow");
    let home = dir.join("home");
    let s = Standin::new(&home);
    let mut docs = library();
    build(&s, &docs);
    s.confirm(&[]);
    let mut worker = start(&home, &FAST);
    status_with(&mut worker, "Taken in: 8 (");
    // A second copy, as the Claude app starts them: it does no background work and searches the same index.
    let mut second = start(&home, &FAST);
    assert!(second.status().contains("Background work: done by another copy of the engine"));
    assert_eq!(found(&ask(&mut second, json!({ "query": "tomato" }))), [GARDEN]);
    assert_eq!(found(&ask(&mut second, json!({ "query": "\"supply agreement\"" }))), [CONTRACT]);

    // One document is rewritten, one is removed, one moves to another folder, one folder goes on the list.
    docs[4].1 = "The samples were returned. Nothing more was agreed about kingfishers.".to_string();
    docs[4].2 = 1793620800000.0;
    docs.retain(|d| d.0 != GARDEN);
    let moved = "Birch Labs/Archive/2026/Contrato de fornecimento.pdf";
    docs[1].0 = moved;
    build(&s, &docs);
    s.confirm(&["Alder Works UK/Vault"]);
    let status = status_with(&mut worker, "Taken in: 6 (");
    assert!(status.contains("Texts held in the word index: 5 (each text once"), "the removed text and the listed text have left the index: {}", status);
    assert_eq!(found(&ask(&mut second, json!({ "query": "kingfisher" }))), [MENTION], "the rewritten document is found by its new words");
    assert!(found(&ask(&mut second, json!({ "query": "\"agreement on the supply\"" }))).is_empty(), "and no longer by its old ones");
    assert!(found(&ask(&mut second, json!({ "query": "tomato" }))).is_empty(), "the removed document is gone");
    assert_eq!(found(&ask(&mut second, json!({ "query": "fornecimento" }))), [moved], "the moved document is found at its new place");
    assert!(found(&ask(&mut second, json!({ "query": "heron" }))).is_empty());
    // The folder comes off the list again: its text is taken in again and found.
    s.confirm(&[]);
    status_with(&mut worker, "Taken in: 7 (");
    assert_eq!(found(&ask(&mut second, json!({ "query": "heron" }))), [VAULT]);
    log_with(&mut worker, "| 1 newly taken in, 0 dropped, 0 kept out");
    assert_eq!(second.stop(), 0);
    assert_eq!(worker.stop(), 0);
    s.assert_untouched();
}
