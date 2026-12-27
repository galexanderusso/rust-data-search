// The search tool: one ranked list across documents and mail, with for each result its source, its place, its
// date, a short excerpt and the exact next call to read it through the connector it belongs to. Never a whole
// text.
//
// Every reply states its cover, and a reply of "nothing found" ends by saying to confirm with the exact search
// of the connector. When nothing that was asked for is covered, the reply says that nothing was searched: the
// two are never mistaken for each other. Every search and every refusal is written to the access log: the
// question, the filters, how many results and which places. Never the excerpts.
//
// Two texts that differ only in spacing, punctuation and capitals (the same document read by two connectors,
// or a copy saved with other line ends) are one result, with all their places.
//
// The "do not index" lists are applied here once more, at every search, as they are on disk at that moment:
// a document in a listed folder, or a message in a mailbox that Mail Files no longer marks as covered, is never
// shown, whatever the engine still holds on it.
use crate::intake::{self, Held, Intake, MailHeld, MailRecord, Record};
use crate::mail::{self, Handover, MailIndex};
use crate::tools::{Engine, Reply, EXPLORE};
use crate::tresorit::{self, Confirmed};
use crate::pass;
use crate::vectors;
use crate::words::{self, Cutting, Question, Words};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

struct Filters {
    source: String,
    after: Option<(String, f64)>,
    before: Option<(String, f64)>,
    folder: Option<String>,
    file_type: Option<String>,
    sender: Option<String>,
    account: Option<String>,
    mailbox: Option<String>,
    limit: usize,
    /// As written to the log.
    shown: String,
}

impl Filters {
    fn for_documents_only(&self) -> bool {
        self.folder.is_some() || self.file_type.is_some()
    }
    fn for_mail_only(&self) -> bool {
        self.sender.is_some() || self.account.is_some() || self.mailbox.is_some()
    }
}

fn text_arg(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// The way of searching that only the tests may ask for, and only with their switch (config.rs).
const MEANING_ALONE: &str = "meaning_alone";

fn read_filters(args: &Value, meaning_alone_allowed: bool) -> Result<Filters, String> {
    let mut shown: Vec<String> = Vec::new();
    let mode = text_arg(args, "mode");
    if let Some(m) = &mode {
        if m != "words" && m != "words_and_meaning" && !(meaning_alone_allowed && m == MEANING_ALONE) {
            return Err(format!("\"{}\" is not a way of searching. Use \"words\" or \"words_and_meaning\", or leave it out.", m));
        }
        shown.push(format!("mode={}", m));
    }
    let source = text_arg(args, "source").unwrap_or_else(|| "all".to_string());
    if !["all", "tresorit", "mail", "box"].contains(&source.as_str()) {
        return Err(format!("\"{}\" is not a source. Use \"all\", \"tresorit\", \"mail\" or \"box\".", source));
    }
    if args.get("source").is_some() {
        shown.push(format!("source={}", source));
    }
    let mut day = |key: &str| -> Result<Option<(String, f64)>, String> {
        match text_arg(args, key) {
            None => Ok(None),
            Some(d) => match crate::log::start_of_day_ms(&d) {
                Some(ms) => {
                    shown.push(format!("{}={}", key, d));
                    Ok(Some((d, ms)))
                }
                None => Err(format!("\"{}\" is not a day. Give \"{}\" as YYYY-MM-DD, for example 2026-09-01.", d, key)),
            },
        }
    };
    let after = day("after")?;
    let before = day("before")?;
    let mut named = |key: &str, value: Option<String>| -> Option<String> {
        if let Some(v) = &value {
            shown.push(format!("{}={}", key, v));
        }
        value
    };
    let folder = named("folder", text_arg(args, "folder").map(|f| f.trim_matches('/').to_string()).filter(|f| !f.is_empty()));
    let file_type = named("file_type", text_arg(args, "file_type").map(|t| t.trim_start_matches('.').to_lowercase()).filter(|t| !t.is_empty()));
    let sender = named("sender", text_arg(args, "sender"));
    let account = named("account", text_arg(args, "account"));
    let mailbox = named("mailbox", text_arg(args, "mailbox").map(|f| f.trim_matches('/').to_string()).filter(|f| !f.is_empty()));
    let limit = match args.get("limit") {
        None => 10,
        Some(v) => match v.as_i64() {
            Some(n) if (1..=MOST_RESULTS as i64).contains(&n) => {
                shown.push(format!("limit={}", n));
                n as usize
            }
            _ => return Err(format!("\"limit\" must be a whole number from 1 to {}.", MOST_RESULTS)),
        },
    };
    let f = Filters { source, after, before, folder, file_type, sender, account, mailbox, limit, shown: if shown.is_empty() { "no filters".to_string() } else { shown.join(", ") } };
    if f.for_documents_only() && f.for_mail_only() {
        return Err("A folder or a file type belongs to documents, and a sender, an account or a mailbox belongs to mail: no single item can meet both. Ask twice, once for each.".to_string());
    }
    if f.for_documents_only() && f.source == "mail" {
        return Err("A folder or a file type belongs to documents, and the source asked for is mail.".to_string());
    }
    if f.for_mail_only() && f.source == "tresorit" {
        return Err("A sender, an account or a mailbox belongs to mail, and the source asked for is Tresorit.".to_string());
    }
    if f.for_mail_only() && f.source == "box" {
        return Err("A sender, an account or a mailbox belongs to mail, and the source asked for is Box.".to_string());
    }
    Ok(f)
}

fn ending_of(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[dot + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// One place that holds a text.
enum Place<'a> {
    Document(&'a String, &'a Held),
    /// A file of Box, by its path inside Box Drive's folder, as the reader of Box files read it.
    BoxFile(&'a String, &'a Held),
    /// A message: its number, what is held on it, and the name of the attachment when the text is an attachment.
    Message(i64, &'a MailHeld, Option<&'a str>),
}

impl Place<'_> {
    fn label(&self) -> String {
        match self {
            Place::Document(path, _) => format!("Tresorit: {}", path),
            Place::BoxFile(path, _) => format!("Box: {}", path),
            Place::Message(id, held, None) => format!("Mail: #{} \"{}\"", id, if held.subject.is_empty() { "(no subject)" } else { &held.subject }),
            Place::Message(id, held, Some(name)) => format!("Mail: #{} \"{}\", attachment \"{}\"", id, if held.subject.is_empty() { "(no subject)" } else { &held.subject }, name),
        }
    }
    /// As written to the log: where, without the subject.
    fn short(&self) -> String {
        match self {
            Place::Document(path, _) => format!("Tresorit: {}", path),
            Place::BoxFile(path, _) => format!("Box: {}", path),
            Place::Message(id, _, None) => format!("Mail: #{}", id),
            Place::Message(id, _, Some(name)) => format!("Mail: #{} attachment \"{}\"", id, name),
        }
    }
    fn dated(&self) -> String {
        match self {
            Place::Document(_, held) | Place::BoxFile(_, held) => format!("dated {}", crate::log::day_of_ms(held.modified_ms)),
            Place::Message(_, held, _) if held.received > 0 => format!("received {}", crate::log::day_of_ms(held.received as f64 * 1000.0)),
            Place::Message(..) => "date not known".to_string(),
        }
    }
    fn date_ms(&self) -> Option<f64> {
        match self {
            Place::Document(_, held) | Place::BoxFile(_, held) => Some(held.modified_ms),
            Place::Message(_, held, _) if held.received > 0 => Some(held.received as f64 * 1000.0),
            Place::Message(..) => None,
        }
    }
}

/// What Mail Files says at this moment: the mailboxes it marks as covered, each under Mail's own number with
/// the names it has now, and the messages it lists. From the record when the index of Mail Files has not
/// changed since the engine last looked; else read again from a fresh copy, so that a mailbox that has just
/// gone on the list is held back at once, a renamed one shows under its new name, and a message that Mail
/// Files no longer lists is not shown before the engine has looked again.
struct MailNow {
    /// None when it cannot be known.
    covered: Option<BTreeMap<i64, mail::Mailbox>>,
    /// The messages Mail Files lists now, each with what its index says of it (date received and mailbox) and
    /// the Message-ID of its hand-over row (None when it has no row yet, or without the table), when the index
    /// has changed since the last look. None: the record knows (see `held_over`).
    listed: Option<BTreeMap<i64, (String, Option<String>)>>,
}

fn mail_now(engine: &Engine, intake: &Intake, record: &MailRecord) -> MailNow {
    let unknown = MailNow { covered: None, listed: None };
    let Some(last) = record.last.as_ref() else { return unknown };
    let covered_of = |all: Vec<mail::Mailbox>| all.into_iter().filter(|m| m.covered()).map(|m| (m.number, m)).collect::<BTreeMap<_, _>>();
    if !record.read_stamp.is_empty() && record.read_stamp == mail::source_stamp(&engine.cfg.mail_index) && last.state == "taken" {
        return MailNow { covered: record.with_table.then(|| covered_of(record.mailboxes.clone())), listed: None };
    }
    match MailIndex::open_copy(&engine.cfg.mail_index, &intake.mail_copy_dir(&format!("search-{}", std::process::id()))) {
        mail::Seen::Open(index) => {
            let ids = if index.handover == Handover::Known { index.message_ids().ok() } else { None };
            let listed = index.rows().ok().map(|rows| rows.into_iter().filter(|r| r.readable).map(|r| (r.id, (r.stamp, ids.as_ref().and_then(|i| i.get(&r.id).cloned())))).collect());
            let covered = if !record.with_table {
                None
            } else if index.handover == Handover::Known {
                index.mailboxes().ok().map(covered_of)
            } else {
                None
            };
            MailNow { covered, listed }
        }
        _ => unknown,
    }
}

/// The file of rows and the row of the question, or the reason why meaning cannot be used for this search.
fn question_row(engine: &Engine, data: &std::path::Path, query: &str) -> Result<(vectors::Reader, Vec<f32>), String> {
    let progress = pass::load_progress(data).ok_or_else(|| "the pass of the model has not begun yet".to_string())?;
    match progress.state.as_str() {
        "off" => return Err("search by meaning is switched off in the settings".to_string()),
        "no model" => return Err(format!("the model is not in use ({})", progress.why)),
        _ => {}
    }
    let reader = pass::store_for(&engine.cfg, data).reader()?.filter(|r| !r.is_empty()).ok_or_else(|| "no text has been through the model yet".to_string())?;
    let row = crate::ask::ask(&engine.cfg, data, query, pass::model_in_use(&engine.cfg).1)?;
    Ok((reader, row))
}

/// The most results one reply shows, whatever "limit" asks for.
const MOST_RESULTS: usize = 50;
const NOT_PROOF: &str = "This is a ranked list from an index that lags behind. It cannot show that something does not exist.";
const CONFIRM: &str = "Nothing found here is never proof. Confirm with the exact search of the connector: tresorit_search_contents for documents, mail_search for mail.";
/// Said after any of the exact searches, where Box is covered or named: then Box is named too. Without it the
/// wording is the wording of 0.1.19. Mac Files (from 1.1.0) reads in Box Drive and finds by name, but does not
/// search inside files (0.2.5).
const BOX_EXACT: &str = "For Box, Mac Files has no search inside files: look for the file by its name with macfiles_find (in: \"Box Drive\") and read it. Where the Box connector is connected, its search_files_keyword is the exact search.";

pub fn explore(engine: &Engine, args: &Value) -> Reply {
    let refusal = |text: String| Reply { text, is_error: true };
    if let Some(why) = engine.cfg.refused.as_ref() {
        return refusal(format!("Rust Data Search is not working on this Mac: {}", why));
    }
    let Some(data) = engine.cfg.data_dir.as_ref() else {
        return refusal("Rust Data Search is not working on this Mac: it has no folder of its own.".to_string());
    };
    let query = args.get("query").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let filters = match read_filters(args, engine.cfg.test_meaning_alone) {
        Ok(f) => f,
        Err(why) => {
            engine.log.log("REFUSED", EXPLORE, &format!("\"{}\"; {}", query, why));
            return refusal(why);
        }
    };
    if query.is_empty() {
        engine.log.log("REFUSED", EXPLORE, &format!("no question was given; {}", filters.shown));
        return refusal("No question was given. Say in plain words what to look for.".to_string());
    }
    let mut cutting = Cutting::new();
    let question = Question::read(&mut cutting, &query);
    if question.is_empty() {
        engine.log.log("REFUSED", EXPLORE, &format!("\"{}\"; {}; the question holds no word to look for", query, filters.shown));
        return refusal(format!("The question \"{}\" holds no word to look for. Say in plain words what to look for.", query));
    }
    // The rule: no searching until the self-check has passed on this Mac for this version.
    if let Some(why) = crate::check::shut(&engine.cfg, data) {
        engine.log.log("REFUSED", EXPLORE, &format!("\"{}\"; {}; {}", query, filters.shown, why));
        return refusal(format!("Nothing was searched: {}. Call datasearch_status to see where it stands, or with self_check set to true to run it now. Until it has passed, use tresorit_search_contents or mail_search.", why));
    }

    let intake = Intake::new(data);
    let record: Record = intake.load();
    let mail_record: MailRecord = intake.load_mail();
    let words = Words::open(&intake::words_dir(data)).ok().flatten();

    // ---- Tresorit: the list as it is on disk at this moment. Without a confirmed list the engine cannot know
    // what to keep out, so it shows nothing from Tresorit.
    let list = match tresorit::read_confirmed(&engine.cfg.tresorit_index) {
        Confirmed::List { folders, .. } => Some(tresorit::folded(&folders)),
        Confirmed::None => None,
    };
    // A source whose index the engine could not read at its last look is shown by no search ("that source is
    // skipped", "Show nothing"). What the
    // engine took in before is kept, and is shown again once the index is read again. Until 0.1.15 it went on
    // being shown, under a cover line that gave the date and the count of the look that had failed.
    let read_at_last_look = |last: &Option<crate::intake::Look>| last.as_ref().map(|l| l.state == "taken").unwrap_or(false);
    let not_read = |last: &crate::intake::Look| matches!(last.state.as_str(), "refused" | "unreadable" | "absent");
    let documents_usable = list.is_some() && !record.docs.is_empty() && words.is_some() && read_at_last_look(&record.last);
    let documents_why_not = match &record.last {
        _ if documents_usable => String::new(),
        None => "The engine has not looked at the index of Tresorit Files yet.".to_string(),
        Some(last) if !record.docs.is_empty() && not_read(last) => format!("{} The engine keeps the {} document(s) it took in before and shows none of them until it can read the index of Tresorit Files again.", last.why, record.docs.len()),
        Some(last) if record.docs.is_empty() && last.state != "taken" && last.state != "held" => last.why.clone(),
        Some(_) if list.is_none() => "No confirmed \"do not index\" list is found in Tresorit Files at this moment, so nothing from Tresorit is shown.".to_string(),
        Some(last) if last.state != "taken" => last.why.clone(),
        Some(_) => "Nothing has been taken in from Tresorit Files yet.".to_string(),
    };

    // ---- Box: what the reader of Box files wrote, under the folders the settings name now. A file outside them,
    // or in a folder on the Box "do not index" list, is never shown, whatever is held of it.
    let box_record: Record = intake.load_box();
    // Box is in play when it is to be read, or when files taken in before are held and the setting does not say
    // "none" (Box Drive's folder may have gone from this Mac: what is held is kept and still searched).
    let box_all = engine.cfg.box_all();
    let box_missing = !engine.cfg.box_let_go && !engine.cfg.box_root.is_dir();
    let box_named = engine.cfg.box_wanted() || (!engine.cfg.box_let_go && !box_record.docs.is_empty());
    let box_list = tresorit::folded(&engine.cfg.box_not_indexed);
    let box_taken = tresorit::folded(&engine.cfg.box_folders);
    let box_usable = box_named && !box_record.docs.is_empty() && words.is_some() && read_at_last_look(&box_record.last);
    let box_why_not = match &box_record.last {
        _ if box_usable => String::new(),
        _ if engine.cfg.box_let_go => "The setting \"Box folders to take\" says \"none\".".to_string(),
        _ if !box_named => format!("Box Drive was not found on this Mac ({}).", engine.cfg.box_root.display()),
        None => "The engine has not looked at what the reader of Box files wrote yet.".to_string(),
        Some(last) if !box_record.docs.is_empty() && not_read(last) => format!("{} The engine keeps the {} file(s) it took in before and shows none of them until it can read what the reader wrote again.", last.why, box_record.docs.len()),
        Some(last) if last.state != "taken" => last.why.clone(),
        Some(_) => "Nothing has been taken in from Box yet: the reader of Box files reads its folders in the background, a round at a time.".to_string(),
    };

    // ---- Mail: the mailboxes Mail Files marks as covered at this moment. When that cannot be known, no mail
    // is shown. (Mail taken in under the switch of the tests has no table and nothing is kept out of it.)
    let now = if mail_record.messages.is_empty() { MailNow { covered: None, listed: None } } else { mail_now(engine, &intake, &mail_record) };
    let covered = now.covered;
    let mail_usable = !mail_record.messages.is_empty() && words.is_some() && (covered.is_some() || !mail_record.with_table) && read_at_last_look(&mail_record.last);
    let mail_why_not = match &mail_record.last {
        _ if mail_usable => String::new(),
        None => "The engine has not looked at the index of Mail Files yet.".to_string(),
        Some(last) if !mail_record.messages.is_empty() && not_read(last) => format!("{} The engine keeps the {} message(s) it took in before and shows none of them until it can read the index of Mail Files again.", last.why, mail_record.messages.len()),
        Some(last) if last.state != "taken" => last.why.clone(),
        Some(_) if mail_record.messages.is_empty() => "No message has been taken in from Mail Files.".to_string(),
        Some(_) => "The mailboxes that Mail Files covers cannot be read at this moment, so no mail is shown.".to_string(),
    };
    if filters.for_mail_only() && mail_usable && !mail_record.with_table {
        let why = "The sender, the account and the mailbox of a message are not known to the engine: Mail Files does not provide its hand-over table. Ask without them, or use mail_search.".to_string();
        engine.log.log("REFUSED", EXPLORE, &format!("\"{}\"; {}; {}", query, filters.shown, why));
        return refusal(why);
    }

    let mut cover_line = String::from("Cover: ");
    cover_line.push_str(&match (&record.last, documents_usable) {
        (Some(last), true) => {
            let mut s = format!("Tresorit documents as of {}: {} of {} readable documents taken in", last.when, record.docs.len(), last.readable);
            if last.waiting > 0 {
                s.push_str(&format!(", {} waiting", last.waiting));
            }
            if last.held_over > 0 {
                s.push_str(&format!(", {} of them held over although Tresorit Files no longer lists them (it appears to be rebuilding its index)", last.held_over));
            }
            if last.wait_power > 0 {
                s.push_str(&format!(", {} more waiting for mains power (the battery is at {}% or below, so taking in has stopped: tell the user)", last.wait_power, crate::power::STOP_AT_PERCENT));
            }
            s.push_str(". Folders on the \"do not index\" list are not covered");
            if !last.list.is_empty() {
                s.push_str(&format!(" ({})", last.list.join("; ")));
            }
            s.push('.');
            s
        }
        _ => format!("Tresorit documents: NOT COVERED. {}", documents_why_not),
    });
    cover_line.push(' ');
    cover_line.push_str(&match (&mail_record.last, mail_usable) {
        (Some(last), true) => {
            let mut s = format!("Mail as of {}: {} of {} readable messages taken in", last.when, mail_record.messages.len(), last.readable);
            if last.waiting > 0 {
                s.push_str(&format!(", {} waiting", last.waiting));
            }
            if last.held_over > 0 {
                s.push_str(&format!(", {} of them held over although Mail Files no longer lists them (it appears to be rebuilding its index): they are shown to no search until Mail Files lists them again", last.held_over));
            }
            if last.wait_power > 0 {
                s.push_str(&format!(", {} more waiting for mains power (the battery is at {}% or below, so taking in has stopped: tell the user)", last.wait_power, crate::power::STOP_AT_PERCENT));
            }
            if mail_record.with_table {
                s.push_str(". Mailboxes that Mail Files does not mark as covered are not covered here either.");
            } else {
                s.push_str(". Mail Files provides no hand-over table: sender, account and mailbox are not known and NOTHING is kept out of this mail.");
            }
            s
        }
        _ => format!("Mail: NOT COVERED. {}", mail_why_not),
    });
    if box_named || !box_record.docs.is_empty() {
        cover_line.push(' ');
        cover_line.push_str(&match (&box_record.last, box_usable) {
            (Some(last), true) => {
                let mut s = format!("Box files as of {}: {} of {} readable files taken in", last.when, box_record.docs.len(), last.readable.saturating_sub(last.kept_out));
                if last.waiting > 0 {
                    s.push_str(&format!(", {} waiting", last.waiting));
                }
                if last.held_over > 0 {
                    s.push_str(&format!(", {} of them held over although the reader no longer lists them", last.held_over));
                }
                if let Some(r) = crate::reader::state(data) {
                    if r.to_read > 0 {
                        s.push_str(&format!(", {} more still to be read by the reader of Box files", r.to_read));
                    }
                    if r.wait_mains > 0 {
                        s.push_str(&format!(", {} more waiting for mains power for their text recognition", r.wait_mains));
                    }
                }
                if box_all {
                    s.push_str(". All of Box Drive is covered");
                } else {
                    s.push_str(&format!(". Only the folders named in the settings are covered ({})", engine.cfg.box_folders.join("; ")));
                }
                if !engine.cfg.box_not_indexed.is_empty() {
                    s.push_str(&format!(", and not those on the Box \"do not index\" list ({})", engine.cfg.box_not_indexed.join("; ")));
                }
                if box_missing {
                    s.push_str(&format!(". Box Drive was not found on this Mac ({}): nothing new is read from Box, and the files taken in before are kept and searched. Tell the user", engine.cfg.box_root.display()));
                } else if let Some(until) = crate::reader::state(data).and_then(|r| r.held_while_empty()) {
                    s.push_str(&format!(". Box Drive's folder is there but shows no file (it may be signed out): nothing new is read from Box, and the files taken in before are kept and searched until {}. Tell the user", until));
                }
                s.push('.');
                s
            }
            _ => format!("Box: NOT COVERED. {}", box_why_not),
        });
    }

    // When nothing that was asked for is covered, nothing is searched, and the reply says that and not
    // "nothing found": the two must never be mistaken for each other.
    let search_documents = documents_usable && (filters.source == "all" || filters.source == "tresorit") && !filters.for_mail_only();
    let search_mail = mail_usable && (filters.source == "all" || filters.source == "mail") && !filters.for_documents_only();
    let search_box = box_usable && (filters.source == "all" || filters.source == "box") && !filters.for_mail_only();
    if !search_documents && !search_mail && !search_box {
        let why = match filters.source.as_str() {
            "mail" => "mail is not covered at this moment",
            "tresorit" => "no Tresorit document is covered at this moment",
            "box" => "no Box file is covered at this moment",
            _ if filters.for_mail_only() => "mail is not covered at this moment",
            _ if filters.for_documents_only() && box_named => "no Tresorit document and no Box file is covered at this moment",
            _ if filters.for_documents_only() => "no Tresorit document is covered at this moment",
            _ if box_named => "none of Tresorit documents, mail and Box files is covered at this moment",
            _ => "neither Tresorit documents nor mail are covered at this moment",
        };
        engine.log.log("REFUSED", EXPLORE, &format!("\"{}\"; {}; nothing was searched: {}", query, filters.shown, why));
        return refusal(format!("Nothing was searched for \"{}\": {}.\n{}\nThis is not an answer to the question. Use the exact search of the connector instead: tresorit_search_contents for documents, mail_search for mail.{}", query, why, cover_line, if box_named { format!(" {}", BOX_EXACT) } else { String::new() }));
    }

    // Where each text lies: the number it is known by in the index, and every place that holds it.
    // And for each text the fingerprint of its words alone, by which texts that differ only in spacing,
    // punctuation and capitals are known to be one.
    let mut places: BTreeMap<u64, Vec<Place>> = BTreeMap::new();
    let mut words_alone: BTreeMap<u64, &str> = BTreeMap::new();
    if search_documents {
        for (path, held) in &record.docs {
            let number = words::text_number(&held.fp);
            places.entry(number).or_default().push(Place::Document(path, held));
            words_alone.insert(number, &held.loose);
        }
    }
    if search_box {
        for (path, held) in &box_record.docs {
            let number = words::text_number(&held.fp);
            places.entry(number).or_default().push(Place::BoxFile(path, held));
            words_alone.insert(number, &held.loose);
        }
    }
    if search_mail {
        for (id, held) in &mail_record.messages {
            // A message Mail Files no longer lists is shown to no search, not even as a further place of a text
            // that is shown for another reason, and is counted nowhere: Mail's own numbers may have changed
            // under it, and its number may now belong to another message or another mailbox ("keep, and do
            // not show"). It is kept, and shown again once Mail
            // Files lists it again. Until 0.1.17 it was shown for the two hours it was held over.
            // Before the engine has looked again, a number Mail Files lists may belong to another message by now:
            // the message held is shown only when the index still says of that number what it said when the
            // message was taken in (its date received and its mailbox), and, when the message has a Message-ID,
            // when the hand-over row of that number still names it: two messages of one mailbox can share a
            // second (since 0.1.19).
            let not_the_same = |(stamp, id): &(String, Option<String>)| !held.stamp.starts_with(&format!("{}|", stamp)) || (!held.message_id.is_empty() && id.as_deref() != Some(held.message_id.as_str()));
            if mail_record.held_over.contains(id) || now.listed.as_ref().map(|l| l.get(id).map(not_the_same).unwrap_or(true)).unwrap_or(false) {
                continue;
            }
            if !held.fp.is_empty() {
                let number = words::text_number(&held.fp);
                places.entry(number).or_default().push(Place::Message(*id, held, None));
                words_alone.insert(number, &held.loose);
            }
            for (name, fp, loose) in &held.attachments {
                let number = words::text_number(fp);
                places.entry(number).or_default().push(Place::Message(*id, held, Some(name)));
                words_alone.insert(number, loose);
            }
        }
    }
    let folder = filters.folder.as_ref().map(|f| tresorit::fold_place(f));
    let sender = filters.sender.as_ref().map(|s| mail::fold(s));
    let account = filters.account.as_ref().map(|s| mail::fold(s));
    let mailbox = filters.mailbox.as_ref().map(|s| mail::fold(s));
    let allowed = |place: &Place| -> bool {
        let in_days = |ms: Option<f64>| -> bool {
            if filters.after.is_none() && filters.before.is_none() {
                return true;
            }
            let Some(ms) = ms else { return false }; // an item without a date meets no question about days
            filters.after.as_ref().map(|(_, a)| ms >= *a).unwrap_or(true) && filters.before.as_ref().map(|(_, b)| ms < *b).unwrap_or(true)
        };
        match place {
            Place::Document(path, _) => {
                if let Some(list) = &list {
                    if tresorit::kept_out(list, path) {
                        return false;
                    }
                }
                if let Some(f) = &folder {
                    if !tresorit::kept_out(std::slice::from_ref(f), path) {
                        return false;
                    }
                }
                if let Some(t) = &filters.file_type {
                    if ending_of(path) != *t {
                        return false;
                    }
                }
                in_days(place.date_ms())
            }
            Place::BoxFile(path, _) => {
                if tresorit::kept_out(&box_list, path) || (!box_all && !tresorit::kept_out(&box_taken, path)) {
                    return false;
                }
                if let Some(f) = &folder {
                    if !tresorit::kept_out(std::slice::from_ref(f), path) {
                        return false;
                    }
                }
                if let Some(t) = &filters.file_type {
                    if ending_of(path) != *t {
                        return false;
                    }
                }
                in_days(place.date_ms())
            }
            Place::Message(_, held, _) => {
                // Without the table (the switch of the tests) nothing is known of the mailbox, and nothing
                // of it is asked: the filters by account and mailbox are refused further up.
                let lies_in = covered.as_ref().and_then(|c| c.get(&held.mailbox));
                if covered.is_some() && lies_in.is_none() {
                    return false;
                }
                let (account_name, mailbox_name) = lies_in.map(|m| (m.account.as_str(), m.mailbox.as_str())).unwrap_or(("", ""));
                if let Some(s) = &sender {
                    if !mail::fold(&format!("{} {}", held.sender_name, held.sender_address)).contains(s.as_str()) {
                        return false;
                    }
                }
                if let Some(a) = &account {
                    if mail::fold(account_name) != *a {
                        return false;
                    }
                }
                if let Some(m) = &mailbox {
                    let inside = |full: String| full == *m || full.starts_with(&format!("{}/", m));
                    if !inside(mail::fold(mailbox_name)) && !inside(mail::fold(&format!("{}/{}", account_name, mailbox_name))) {
                        return false;
                    }
                }
                in_days(place.date_ms())
            }
        }
    };

    // The places of a text that may be shown under the lists and the filters. A text with none is not shown.
    let shown_places = |number: u64| -> Vec<&Place> { places.get(&number).map(|all| all.iter().filter(|p| allowed(p)).collect()).unwrap_or_default() };

    // ---- By words.
    let index = words.as_ref().unwrap();
    let asked = text_arg(args, "mode");
    let alone = asked.as_deref() == Some(MEANING_ALONE);
    let hits = match index.refresh().and_then(|_| index.search(&question)) {
        Ok(_) if alone => Vec::new(), // for the tests alone: what the words find is left out
        Ok(h) => h,
        Err(why) => {
            engine.log.log("ERROR", EXPLORE, &format!("\"{}\"; {}; the word index could not be searched: {}", query, filters.shown, why));
            return refusal(format!("The word index could not be searched: {}\n{}\nNothing was searched, so this is not an answer to the question. Use tresorit_search_contents or mail_search.", why, cover_line));
        }
    };

    // ---- By meaning, always together with words: meaning alone is weak on names, numbers and codes. The row of
    // the question comes from the one copy of the engine that holds the model (ask.rs). When meaning cannot be
    // used, the search goes on by words and the reply says why.
    let mut near: Vec<vectors::Near> = Vec::new();
    let mut by_meaning = false;
    let how: String = if asked.as_deref() == Some("words") {
        "by words".to_string()
    } else if !engine.cfg.meaning {
        if alone {
            "by meaning alone, for the tests, and meaning could not be used: search by meaning is switched off in the settings".to_string()
        } else if asked.is_some() {
            "by words only: search by meaning is switched off in the settings".to_string()
        } else {
            "by words".to_string()
        }
    } else {
        match question_row(engine, data, &query) {
            Ok((reader, row)) => {
                let floor = pass::found_by_meaning(&engine.cfg);
                near = reader.nearest(&row, (filters.limit * 20).max(200), &|n| !shown_places(n).is_empty());
                near.retain(|n| n.alike >= floor);
                by_meaning = true;
                if alone { "by meaning alone, for the tests".to_string() } else { "by words and meaning".to_string() }
            }
            Err(why) if alone => format!("by meaning alone, for the tests, and meaning could not be used: {}", why),
            Err(why) => format!("by words only: {}", why),
        }
    };
    if by_meaning {
        if let Some(p) = pass::load_progress(data) {
            cover_line.push_str(&format!(" Meaning: {} of {} texts have been through the model{}; the others, and {} left to words alone by the rule, are found by their words only.", p.gone, p.to_go, if p.state == "complete" { String::new() } else { format!(" (the pass is {})", p.state) }, p.words_alone));
        }
    }

    // ---- The two lists become one. A text gets points for its place in a list: one divided by sixty plus the
    // place. Meaning brings the few texts nearest to the question, as many as the list is to show and no more
    // (pass::found_by_meaning says why).
    // - The two lists take turns, and the one with the better claim goes first: the words, when the text they
    //   found first holds every word of the question (a name, a code, a question in the words of its text);
    //   meaning otherwise (a question in other words or in another language, where the words have found a
    //   text that shares a word or two with it).
    // - A text that is in both lists and holds every word of the question gets the points of both places, and
    //   so stands above what only one list found. A text in both lists that shares only some of the words
    //   stands where the better of its two places puts it. (Measured with the 58 questions of
    //   tests/quality.rs: when such a text got the points of both, a shared word or two put it above the right
    //   text, which in another language shares no word at all. The right text was then first in 26 of 52
    //   questions. As it is now: in 40.)
    // - When the words go first, a text that holds every word of the question is never placed below a text
    //   that does not: those texts stand first, in the order of their points, and the turns are taken by the
    //   rest. (Until 0.1.15 the two lists took turns place by place throughout. So of ten places at most five
    //   went to what the words had found, however many texts held the word, and both together could show
    //   fewer texts that hold the word than words alone, which the rule of tests/quality.rs forbids. Found
    //   by reading. Measured with tests/quality.rs on words that stand in 24 long texts each: with the
    //   real model a name or a code lost nothing, because the model itself brings the texts that hold it;
    //   an ordinary word lost two places of ten.)
    struct Found<'a> {
        number: u64,
        points: f64,
        place_by_words: usize,
        place_by_meaning: usize,
        hit: Option<words::Hit>,
        passage: u32,
        here: Vec<&'a Place<'a>>,
        /// The words found it, and its best passage holds every word of the question.
        holds: bool,
    }
    let mut found: Vec<Found> = Vec::new();
    let mut at: BTreeMap<u64, usize> = BTreeMap::new();
    for hit in hits {
        let here = shown_places(hit.text_number);
        if here.is_empty() {
            continue;
        }
        let place = found.len() + 1;
        at.insert(hit.text_number, found.len());
        found.push(Found { number: hit.text_number, points: 1.0 / (60.0 + place as f64), place_by_words: place, place_by_meaning: usize::MAX, hit: Some(hit), passage: 0, here, holds: false });
    }
    let mut holds_every_word = |f: &Found| -> bool { f.hit.as_ref().and_then(|hit| index.best_passage(hit)).map(|(passage, _, _)| words::holds_every_word(&mut cutting, &passage, &question)).unwrap_or(false) };
    // Asked of the texts that can reach the page: the first by words, three times as many as the list is to
    // show (texts that are the same in their words are folded into one result further down, so more than the
    // list are looked at). Each asking reads the text's best passage, so it is not asked of every text found.
    for i in 0..found.len().min((filters.limit * 3).max(30)) {
        found[i].holds = holds_every_word(&found[i]);
    }
    let words_first = found.first().map(|f| f.holds).unwrap_or(true);
    let mut place_by_meaning = 0usize;
    let mut seen_by_meaning: BTreeSet<u64> = BTreeSet::new();
    for n in &near {
        if !seen_by_meaning.insert(n.text_number) {
            continue; // a further passage of a text already counted
        }
        if place_by_meaning == filters.limit {
            break;
        }
        place_by_meaning += 1;
        let points = 1.0 / (60.0 + place_by_meaning as f64);
        match at.get(&n.text_number) {
            Some(i) => {
                if !found[*i].holds {
                    found[*i].holds = holds_every_word(&found[*i]);
                }
                found[*i].points = if found[*i].holds { found[*i].points + points } else { found[*i].points.max(points) };
                found[*i].place_by_meaning = place_by_meaning;
            }
            None => {
                at.insert(n.text_number, found.len());
                found.push(Found { number: n.text_number, points, place_by_words: usize::MAX, place_by_meaning, hit: None, passage: n.passage, here: shown_places(n.text_number), holds: false });
            }
        }
    }
    found.sort_by(|a, b| {
        let in_front = (words_first && b.holds).cmp(&(words_first && a.holds));
        let by_points = in_front.then(b.points.partial_cmp(&a.points).unwrap_or(std::cmp::Ordering::Equal));
        let (by_words, by_meaning) = (a.place_by_words.cmp(&b.place_by_words), a.place_by_meaning.cmp(&b.place_by_meaning));
        by_points.then(if words_first { by_words.then(by_meaning) } else { by_meaning.then(by_words) })
    });

    // Each result: the text found first (it gives the excerpt), and every place that holds it. A place is
    // marked when its text is not the same sign for sign, only the same in its words.
    let mut results: Vec<(Found, Vec<(&Place, bool)>)> = Vec::new();
    let mut by_words: BTreeMap<&str, usize> = BTreeMap::new();
    for mut f in found {
        let here: Vec<&Place> = std::mem::take(&mut f.here);
        let key = words_alone.get(&f.number).copied().unwrap_or("");
        match by_words.get(key).filter(|_| !key.is_empty()) {
            Some(at) => results[*at].1.extend(here.into_iter().map(|p| (p, true))),
            None => {
                by_words.insert(key, results.len());
                results.push((f, here.into_iter().map(|p| (p, false)).collect()));
            }
        }
    }
    let total = results.len();
    // Texts found by their meaning alone that the page has no room for. Since 0.1.16 the texts that hold every
    // word of the question stand first, so with ten or more of those a text that says the same in other words
    // or in another language is not on the page. The reply says how many such texts there are, so that
    // nobody takes the page for all there is of that kind. (Since 0.1.17. The order of the results is as it
    // was: only the words of the reply changed.)
    let held_off = if by_meaning && !alone { results.iter().skip(filters.limit).filter(|(f, _)| f.hit.is_none()).count() } else { 0 };
    results.truncate(filters.limit);

    let mut out: Vec<String> = Vec::new();
    let mut logged: Vec<String> = Vec::new();
    if results.is_empty() {
        out.push(format!("Nothing found for \"{}\" ({}; {}).", query, how, filters.shown));
    } else if total > results.len() {
        out.push(format!("{} results for \"{}\" ({}; {}). The best {} are shown.", total, query, how, filters.shown, results.len()));
        if held_off > 0 {
            let how_to_see = match (filters.limit < MOST_RESULTS, held_off == 1) {
                (true, true) => "A larger \"limit\" shows it.",
                (true, false) => "A larger \"limit\" shows them.",
                (false, true) => "It lies beyond what one reply can show.",
                (false, false) => "They lie beyond what one reply can show.",
            };
            out.push(format!("Of the {} not shown, {} {} found by meaning alone: the words of the question do not stand in {}. {}", total - results.len(), held_off, if held_off == 1 { "was" } else { "were" }, if held_off == 1 { "it" } else { "them" }, how_to_see));
        }
    } else {
        out.push(format!("{} result{} for \"{}\" ({}; {}).", total, if total == 1 { "" } else { "s" }, query, how, filters.shown));
    }
    for (n, (text, here)) in results.iter().enumerate() {
        let first = here[0].0;
        logged.push(first.short());
        out.push(String::new());
        out.push(format!("{}. {}", n + 1, first.label()));
        let dated = first.dated();
        out.push(format!("   {}{}.", dated[..1].to_uppercase(), &dated[1..]));
        if let Place::Message(_, held, _) = first {
            if mail_record.with_table {
                let who = if held.sender_name.is_empty() { held.sender_address.clone() } else { format!("{} <{}>", held.sender_name, held.sender_address) };
                // Under the names the account and the mailbox bear now.
                match covered.as_ref().and_then(|c| c.get(&held.mailbox)) {
                    Some(m) => out.push(format!("   From {}, in {}/{}.", who, m.account, m.mailbox)),
                    None => out.push(format!("   From {}.", who)),
                }
            }
        }
        let (passage, before, after) = match &text.hit {
            Some(hit) => index.best_passage(hit),
            None => index.passage(text.number, text.passage),
        }
        .unwrap_or_default();
        out.push(format!("   Excerpt: {}", words::excerpt(&mut cutting, &passage, &question, before, after)));
        if text.hit.is_none() {
            out.push("   Found by its meaning: the words of the question do not stand in it.".to_string());
        }
        match first {
            Place::Document(path, held) => {
                out.push(format!("   To read it: tresorit_read_file {}", serde_json::json!({ "path": path })));
                if held.recognised {
                    out.push("   Its text was read by text recognition and can contain errors: check figures, names and dates against the original.".to_string());
                }
                if held.password {
                    out.push("   Its text comes from a document that was opened with a password in Tresorit Files.".to_string());
                }
                if held.partial {
                    out.push("   Only part of this document could be read by Tresorit Files.".to_string());
                }
            }
            Place::BoxFile(path, held) => {
                let (folder, name) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
                // Mac Files shows the paths of Box Drive as "Box Drive/..." and reads them from its 1.1.0 on.
                out.push(format!("   To read it: macfiles_read {}", serde_json::json!({ "path": format!("Box Drive/{}", path) })));
                out.push(format!("   Where Mac Files is older than 1.1.0 or not installed, through the Box connector: search_files_keyword {}, take the file whose folder is \"{}\", then get_file_content with its file ID.", serde_json::json!({ "query": name }), folder));
                if held.recognised {
                    out.push("   Its text was read by text recognition and can contain errors: check figures, names and dates against the original.".to_string());
                }
                if held.partial {
                    out.push("   Only part of this file could be read by the reader of Box files.".to_string());
                }
            }
            Place::Message(id, _, attachment) => {
                out.push(format!("   To read it: mail_read_message {}", serde_json::json!({ "id": id })));
                if attachment.is_some() {
                    out.push("   The words were found in the attachment named above. mail_read_message lists the attachments of the message.".to_string());
                }
            }
        }
        if here.len() > 1 {
            out.push(format!("   The same text is in {} places. Also at:", here.len()));
            for (p, words_only) in here.iter().skip(1) {
                out.push(format!("     {} ({}{})", p.label(), p.dated(), if *words_only { "; the same words, with other spacing, punctuation or capitals" } else { "" }));
                logged.push(p.short());
            }
        }
    }
    out.push(String::new());
    out.push(cover_line);
    if results.is_empty() {
        out.push(if box_named { format!("{} {}", CONFIRM, BOX_EXACT) } else { CONFIRM.to_string() });
    } else if box_named {
        out.push(format!("{} For exact wording, or to show that something is not there, use tresorit_search_contents or mail_search. {}", NOT_PROOF, BOX_EXACT));
    } else {
        out.push(format!("{} For exact wording, or to show that something is not there, use tresorit_search_contents or mail_search.", NOT_PROOF));
    }
    let places_shown = if logged.is_empty() { String::new() } else { format!(": {}", logged.join("; ")) };
    engine.log.log("SEARCH", EXPLORE, &format!("\"{}\"; {}; {} result(s), {} shown{}{}", query, filters.shown, total, results.len(), if by_meaning { " (by words and meaning)" } else { "" }, places_shown));
    Reply { text: out.join("\n"), is_error: false }
}
