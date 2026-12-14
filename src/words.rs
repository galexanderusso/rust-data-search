// The word index: every text the engine holds, kept once, with its words ranked by relevance.
//
// A text is known by the fingerprint of the text. Where it lies (one place or several) is not kept here but in
// the engine's record of what it took in, so that a move or a rename costs nothing here.
//
// A long text is kept as a row of passages of about a thousand characters, each cut at the end of a sentence
// or of a word. A passage is what is ranked: a long contract is judged by its best passage, not watered down
// by its length, and the excerpt is cut from that passage. Put end to end, the passages are the text, kept
// once. (The passages are also what the meaning model will read, in a later step of the build.)
//
// Each passage is kept in three forms:
//   text  the text itself, compressed, to cut the excerpt from. Never handed out whole.
//   body  its words as written, without capitals and accents, with their positions (for exact phrases).
//   stem  its words brought to their base form by the rules of English, of Portuguese and of Spanish, all
//         three side by side. So "agreements", "contratos" and "facturas" are found by "agreement",
//         "contrato" and "factura", in a text of any of the three languages or of several at once, without
//         the engine having to guess the language of a text.
//
// The index lives in the engine's own folder. One copy of the engine writes it (the one that does the
// background work); every copy reads it by opening the same files.
use std::collections::{BTreeSet, HashSet};
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;
use tantivy::collector::{Count, DocSetCollector, TopDocs};
use tantivy::query::{BooleanQuery, BoostQuery, Occur, PhraseQuery, Query, TermQuery};
use tantivy::schema::{Field, IndexRecordOption, Schema, TextFieldIndexing, TextOptions, Value, FAST, INDEXED, STRING};
use tantivy::tokenizer::{AsciiFoldingFilter, Language, LowerCaser, PreTokenizedString, RemoveLongFilter, SimpleTokenizer, Stemmer, TextAnalyzer, Token};
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, TantivyDocument, Term};

/// The longest excerpt a result may carry, in characters.
pub const EXCERPT_CHARS: usize = 300;
/// About how long a passage is, in characters. A text up to a fifth longer stays in one piece.
pub const PASSAGE_CHARS: usize = 1000;

/// Cuts a text into its passages. Put end to end they are the text again, sign for sign.
pub fn passages(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    loop {
        if rest.chars().count() <= PASSAGE_CHARS + PASSAGE_CHARS / 5 {
            if !rest.is_empty() || out.is_empty() {
                out.push(rest);
            }
            return out;
        }
        // The cut: after the last end of a sentence in the last fifth of the passage, else after the last
        // space or line end there, else at the full length.
        let limit = rest.char_indices().nth(PASSAGE_CHARS).map(|(i, _)| i).unwrap_or(rest.len());
        let from = rest.char_indices().nth(PASSAGE_CHARS - PASSAGE_CHARS / 5).map(|(i, _)| i).unwrap_or(0);
        let window = &rest[from..limit];
        // (the space after the full stop stays with the sentence it ends, so that the next passage begins with a word)
        let sentence = window
            .char_indices()
            .filter_map(|(i, c)| {
                let after = i + c.len_utf8();
                let next = window[after..].chars().next()?;
                (matches!(c, '.' | '!' | '?' | '\n') && next.is_whitespace()).then_some(after + next.len_utf8())
            })
            .last();
        let space = window.char_indices().filter(|(_, c)| c.is_whitespace()).map(|(i, c)| i + c.len_utf8()).last();
        let cut = from + sentence.or(space).unwrap_or(window.len());
        out.push(&rest[..cut]);
        rest = &rest[cut..];
    }
}

/// The number a text is known by inside the index: the first sixteen signs of its fingerprint, as a number.
pub fn text_number(fp: &str) -> u64 {
    u64::from_str_radix(fp.get(..16).unwrap_or("0"), 16).unwrap_or(0)
}

/// How text is cut into words. The same cutting is used for the texts, for the questions and for the excerpts.
pub struct Cutting {
    plain: TextAnalyzer,
    stems: [TextAnalyzer; 3],
}

fn run(analyzer: &mut TextAnalyzer, text: &str) -> Vec<Token> {
    let mut stream = analyzer.token_stream(text);
    let mut out = Vec::new();
    while stream.advance() {
        out.push(stream.token().clone());
    }
    out
}

impl Cutting {
    pub fn new() -> Cutting {
        let plain = TextAnalyzer::builder(SimpleTokenizer::default()).filter(RemoveLongFilter::limit(40)).filter(LowerCaser).filter(AsciiFoldingFilter).build();
        let stem = |language| TextAnalyzer::builder(SimpleTokenizer::default()).filter(RemoveLongFilter::limit(40)).filter(LowerCaser).filter(Stemmer::new(language)).filter(AsciiFoldingFilter).build();
        Cutting { plain, stems: [stem(Language::English), stem(Language::Portuguese), stem(Language::Spanish)] }
    }

    /// The words as written, without capitals and accents, each with its place in the text.
    pub fn plain(&mut self, text: &str) -> Vec<Token> {
        run(&mut self.plain, text)
    }

    /// The base forms of the words: for each word up to three (one per language), the same ones left out.
    pub fn stems(&mut self, text: &str) -> Vec<Token> {
        let mut all: Vec<Token> = Vec::new();
        for analyzer in self.stems.iter_mut() {
            all.extend(run(analyzer, text));
        }
        all.sort_by(|a, b| a.position.cmp(&b.position).then_with(|| a.text.cmp(&b.text)));
        all.dedup_by(|a, b| a.position == b.position && a.text == b.text);
        all
    }
}

/// Everyday words of English, Portuguese and Spanish (in the form the index keeps: small letters, no accents).
/// They are left out of a question, never out of a text: every word of every text stays in the index, and a
/// phrase in quotes is searched with all its words.
const EVERYDAY: &[&str] = &[
    "a", "about", "all", "an", "and", "any", "are", "as", "at", "be", "been", "but", "by", "can", "could", "did", "do", "does", "for", "from", "had", "has", "have", "he", "her", "here", "his", "how", "i", "if", "in", "into", "is", "it", "its",
    "no", "not", "of", "on", "or", "our", "she", "so", "some", "than", "that", "the", "their", "then", "there", "these", "they", "this", "those", "to", "was", "we", "were", "what", "when", "where", "which", "who", "why", "will", "with", "would",
    "you", "your", "ao", "aos", "as", "com", "como", "da", "das", "de", "do", "dos", "e", "em", "essa", "esse", "esta", "este", "foi", "isso", "isto", "mais", "mas", "na", "nas", "nao", "nos", "o", "os", "ou", "para", "por", "qual", "quando", "que",
    "quem", "se", "sem", "ser", "sao", "seu", "sua", "um", "uma", "onde", "al", "con", "cual", "cuando", "del", "donde", "el", "en", "es", "eso", "esto", "fue", "la", "las", "le", "lo", "los", "mas", "pero", "quien", "sin", "son", "su", "un",
    "una", "y", "esta", "este", "nuestro", "nosso", "se", "si", "ya", "ha", "han",
];

/// A question as the engine understands it.
pub struct Question {
    /// The words as written (for the "body" form), the ones of exact phrases included.
    pub plain: BTreeSet<String>,
    /// Their base forms.
    pub stems: BTreeSet<String>,
    /// Each exact phrase, as its words in order.
    pub phrases: Vec<Vec<String>>,
    /// Each word of the question with its own base forms (none for a word of an exact phrase).
    pub each: Vec<(String, Vec<String>)>,
}

impl Question {
    /// "Words in quotes" are an exact phrase. Everything else is single words, without the everyday words
    /// (see EVERYDAY): a question in plain language is asked with them, and they say nothing about what is
    /// looked for. A question made of everyday words alone is searched as it stands.
    pub fn read(cutting: &mut Cutting, query: &str) -> Question {
        let mut q = Question::read_with(cutting, query, true);
        if q.is_empty() {
            q = Question::read_with(cutting, query, false);
        }
        q
    }

    fn read_with(cutting: &mut Cutting, query: &str, without_everyday: bool) -> Question {
        let mut q = Question { plain: BTreeSet::new(), stems: BTreeSet::new(), phrases: Vec::new(), each: Vec::new() };
        for (i, part) in query.split('"').enumerate() {
            let quoted = i % 2 == 1;
            if quoted {
                // the words of a phrase must stand as written: no base forms for them, and none left out
                let words: Vec<String> = cutting.plain(part).into_iter().map(|t| t.text).collect();
                if !words.is_empty() {
                    q.phrases.push(words.clone());
                }
                q.each.extend(words.iter().map(|w| (w.clone(), Vec::new())));
                q.plain.extend(words);
                continue;
            }
            let kept: Vec<Token> = cutting.plain(part).into_iter().filter(|t| !(without_everyday && EVERYDAY.contains(&t.text.as_str()))).collect();
            let places: BTreeSet<usize> = kept.iter().map(|t| t.position).collect();
            let stems: Vec<Token> = cutting.stems(part).into_iter().filter(|t| places.contains(&t.position)).collect();
            for t in &kept {
                q.each.push((t.text.clone(), stems.iter().filter(|s| s.position == t.position).map(|s| s.text.clone()).collect()));
            }
            q.stems.extend(stems.into_iter().map(|t| t.text));
            q.plain.extend(kept.into_iter().map(|t| t.text));
        }
        q
    }

    pub fn is_empty(&self) -> bool {
        self.plain.is_empty()
    }
}

struct Fields {
    fp: Field,
    tid: Field,
    first: Field,
    text: Field,
    body: Field,
    stem: Field,
}

pub struct Words {
    index: Index,
    reader: IndexReader,
    fields: Fields,
}

/// One text found: the number it is known by, and its passage that answers the question best.
pub struct Hit {
    pub text_number: u64,
    best: tantivy::DocAddress,
}

fn schema() -> Schema {
    let mut b = Schema::builder();
    b.add_text_field("fp", STRING);
    b.add_text_field("first", STRING);
    b.add_u64_field("tid", INDEXED | FAST);
    b.add_u64_field("n", FAST);
    b.add_u64_field("of", FAST);
    b.add_text_field("text", TextOptions::default().set_stored());
    b.add_text_field("body", TextOptions::default().set_indexing_options(TextFieldIndexing::default().set_tokenizer("raw").set_index_option(IndexRecordOption::WithFreqsAndPositions)));
    b.add_text_field("stem", TextOptions::default().set_indexing_options(TextFieldIndexing::default().set_tokenizer("raw").set_index_option(IndexRecordOption::WithFreqs)));
    b.build()
}

impl Words {
    fn from_index(index: Index) -> Result<Words, String> {
        let s = index.schema();
        let field = |name: &str| s.get_field(name).map_err(|_| format!("the word index is of another make (no part named {})", name));
        for name in ["n", "of"] {
            field(name)?;
        }
        if !s.get_field_entry(field("tid")?).is_indexed() {
            return Err("the word index is of another make (it cannot take a text out by its number)".to_string());
        }
        let fields = Fields { fp: field("fp")?, tid: field("tid")?, first: field("first")?, text: field("text")?, body: field("body")?, stem: field("stem")? };
        let reader = index.reader_builder().reload_policy(ReloadPolicy::Manual).try_into().map_err(|e: tantivy::TantivyError| e.to_string())?;
        Ok(Words { index, reader, fields })
    }

    /// Opens the index for reading. None when there is none yet.
    pub fn open(dir: &Path) -> Result<Option<Words>, String> {
        if !dir.join("meta.json").exists() {
            return Ok(None);
        }
        Index::open_in_dir(dir).map_err(|e| e.to_string()).and_then(Words::from_index).map(Some)
    }

    /// Opens the index, or makes an empty one. For the copy that writes. An index of another make (from an
    /// earlier build of the engine) is removed and made anew: it holds nothing that cannot be taken in again.
    pub fn open_or_make(dir: &Path) -> Result<Words, String> {
        match Words::open(dir) {
            Ok(Some(w)) => return Ok(w),
            Ok(None) => {}
            Err(_) => std::fs::remove_dir_all(dir).map_err(|e| e.to_string())?,
        }
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(|e| e.to_string())?;
        Index::create_in_dir(dir, schema()).map_err(|e| e.to_string()).and_then(Words::from_index)
    }

    /// The one writer. One thread and a modest share of memory: the index is built beside the user's own work.
    pub fn writer(&self) -> Result<IndexWriter, String> {
        self.index.writer_with_num_threads(1, 100_000_000).map_err(|e| e.to_string())
    }

    /// Puts a text in, under its fingerprint, passage by passage. A text already there under that fingerprint is
    /// replaced.
    pub fn put(&self, writer: &IndexWriter, cutting: &mut Cutting, fp: &str, text: &str) -> Result<(), String> {
        writer.delete_term(Term::from_field_text(self.fields.fp, fp));
        let schema = self.index.schema();
        let (tid, n, of) = (schema.get_field("tid").unwrap(), schema.get_field("n").unwrap(), schema.get_field("of").unwrap());
        let pieces = passages(text);
        for (i, piece) in pieces.iter().enumerate() {
            let mut doc = TantivyDocument::default();
            doc.add_text(self.fields.fp, fp);
            if i == 0 {
                doc.add_text(self.fields.first, "1");
            }
            doc.add_u64(tid, text_number(fp));
            doc.add_u64(n, i as u64);
            doc.add_u64(of, pieces.len() as u64);
            doc.add_text(self.fields.text, piece);
            // For exact phrases, the words of a passage run on a little into the next one, so that a phrase
            // that happens to straddle a cut is still found. The text itself is kept once.
            let mut body = cutting.plain(piece);
            if let Some(next) = pieces.get(i + 1) {
                let last = body.last().map(|t| t.position + 1).unwrap_or(0);
                let end = next.char_indices().nth(120).map(|(at, _)| at).unwrap_or(next.len());
                for mut t in cutting.plain(&next[..end]).into_iter().take(12) {
                    t.position += last;
                    t.offset_from += piece.len();
                    t.offset_to += piece.len();
                    body.push(t);
                }
            }
            doc.add_pre_tokenized_text(self.fields.body, PreTokenizedString { text: String::new(), tokens: body });
            doc.add_pre_tokenized_text(self.fields.stem, PreTokenizedString { text: String::new(), tokens: cutting.stems(piece) });
            writer.add_document(doc).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Takes a text out by the number it is known by: its words, and the text itself.
    pub fn remove(&self, writer: &IndexWriter, number: u64) {
        writer.delete_term(Term::from_field_u64(self.fields.tid, number));
    }

    /// The number of every text the index holds.
    pub fn numbers(&self) -> Result<BTreeSet<u64>, String> {
        self.refresh()?;
        let searcher = self.reader.searcher();
        let mut out = BTreeSet::new();
        for segment in searcher.segment_readers() {
            let column = segment.fast_fields().u64("tid").map_err(|e| e.to_string())?;
            for doc in segment.doc_ids_alive() {
                if let Some(number) = column.first(doc) {
                    out.insert(number);
                }
            }
        }
        Ok(out)
    }

    /// One passage of a text: (its text, whether the text begins before it, whether the text goes on after it).
    /// For the excerpt of a text that was found by its meaning.
    pub fn passage(&self, number: u64, n: u32) -> Option<(String, bool, bool)> {
        let pieces = self.passages_of(number).ok()?;
        let text = pieces.get(n as usize)?.clone();
        Some((text, n > 0, (n as usize) + 1 < pieces.len()))
    }

    /// The passages of a text, in their order, as they are kept. For the pass of the meaning model.
    pub fn passages_of(&self, number: u64) -> Result<Vec<String>, String> {
        let searcher = self.reader.searcher();
        let query = TermQuery::new(Term::from_field_u64(self.fields.tid, number), IndexRecordOption::Basic);
        let found = searcher.search(&query, &DocSetCollector).map_err(|e| e.to_string())?;
        let mut pieces: Vec<(u64, String)> = Vec::with_capacity(found.len());
        for address in found {
            let n = searcher.segment_reader(address.segment_ord).fast_fields().u64("n").map_err(|e| e.to_string())?.first(address.doc_id).unwrap_or(0);
            let doc: TantivyDocument = searcher.doc(address).map_err(|e| e.to_string())?;
            pieces.push((n, doc.get_first(self.fields.text).and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()));
        }
        pieces.sort_by_key(|p| p.0);
        Ok(pieces.into_iter().map(|p| p.1).collect())
    }

    /// Writes the index anew without anything that was taken out, and removes the files it was in before.
    /// Taking a text out only marks it as gone: until this is done, its words and the text itself are still
    /// in the files on disk. So this follows at once on anything dropped because of a "do not index" list.
    /// It takes the writer over, and ends with it: the writer has finished all its merging when this returns.
    /// The library may be merging some pieces by itself when this begins (it starts that after a commit), and a
    /// second merge of the same pieces would find them gone at its end (seen in use, before 0.2.1). So every
    /// merge under way is let finish first, and the index is written anew by a fresh writer that merges nothing
    /// by itself.
    pub fn tidy(&self, writer: IndexWriter) -> Result<(), String> {
        writer.wait_merging_threads().map_err(|e| e.to_string())?;
        let mut writer = self.writer()?;
        writer.set_merge_policy(Box::new(tantivy::indexer::NoMergePolicy));
        let done = (|| {
            self.refresh()?;
            let segments = self.index.searchable_segment_ids().map_err(|e| e.to_string())?;
            if !segments.is_empty() {
                writer.merge(&segments).wait().map_err(|e| e.to_string())?;
            }
            self.refresh()?;
            writer.garbage_collect_files().wait().map_err(|e| e.to_string())?;
            Ok(())
        })();
        let _ = writer.wait_merging_threads();
        done
    }

    pub fn clear(&self, writer: &IndexWriter) -> Result<(), String> {
        writer.delete_all_documents().map(|_| ()).map_err(|e| e.to_string())
    }

    /// Looks at the index as it is on disk now (another copy may have written to it).
    pub fn refresh(&self) -> Result<(), String> {
        self.reader.reload().map_err(|e| e.to_string())
    }

    /// How many texts the index holds (each once, however many passages it has).
    pub fn count(&self) -> u64 {
        let query = TermQuery::new(Term::from_field_text(self.fields.first, "1"), IndexRecordOption::Basic);
        self.reader.searcher().search(&query, &Count).unwrap_or(0) as u64
    }

    /// Every text that answers the question, the best first.
    pub fn search(&self, q: &Question) -> Result<Vec<Hit>, String> {
        let mut parts: Vec<(Occur, Box<dyn Query>)> = Vec::new();
        for phrase in &q.phrases {
            let terms: Vec<Term> = phrase.iter().map(|w| Term::from_field_text(self.fields.body, w)).collect();
            let query: Box<dyn Query> = if terms.len() == 1 { Box::new(TermQuery::new(terms[0].clone(), IndexRecordOption::WithFreqs)) } else { Box::new(PhraseQuery::new(terms)) };
            parts.push((Occur::Must, Box::new(BoostQuery::new(query, 3.0))));
        }
        // A word as written counts for more than a word that only shares its base form.
        for w in &q.plain {
            parts.push((Occur::Should, Box::new(BoostQuery::new(Box::new(TermQuery::new(Term::from_field_text(self.fields.body, w), IndexRecordOption::WithFreqs)), 2.0))));
        }
        for w in &q.stems {
            parts.push((Occur::Should, Box::new(TermQuery::new(Term::from_field_text(self.fields.stem, w), IndexRecordOption::WithFreqs))));
        }
        if parts.is_empty() {
            return Ok(Vec::new());
        }
        let searcher = self.reader.searcher();
        let most = (searcher.num_docs() as usize).max(1);
        let found = searcher.search(&BooleanQuery::new(parts), &TopDocs::with_limit(most).order_by_score()).map_err(|e| e.to_string())?;
        // Passages come back best first. A text stands where its best passage stands.
        let mut columns = Vec::new();
        for segment in searcher.segment_readers() {
            columns.push(segment.fast_fields().u64("tid").map_err(|e| e.to_string())?);
        }
        let mut seen: HashSet<u64> = HashSet::new();
        let mut out = Vec::new();
        for (_score, address) in found {
            let Some(number) = columns[address.segment_ord as usize].first(address.doc_id) else { continue };
            if seen.insert(number) {
                out.push(Hit { text_number: number, best: address });
            }
        }
        Ok(out)
    }

    /// The passage of a text that answered the question best: (its text, whether the text begins before it,
    /// whether the text goes on after it). Used to cut the excerpt, and for nothing else.
    pub fn best_passage(&self, hit: &Hit) -> Option<(String, bool, bool)> {
        let searcher = self.reader.searcher();
        let doc: TantivyDocument = searcher.doc(hit.best).ok()?;
        let text = doc.get_first(self.fields.text).and_then(|v| v.as_str().map(str::to_string))?;
        let fast = searcher.segment_reader(hit.best.segment_ord).fast_fields();
        let n = fast.u64("n").ok()?.first(hit.best.doc_id)?;
        let of = fast.u64("of").ok()?.first(hit.best.doc_id)?;
        Some((text, n > 0, n + 1 < of))
    }
}

/// Whether every word of the question stands in this passage, as written or by one of its base forms.
pub fn holds_every_word(cutting: &mut Cutting, passage: &str, q: &Question) -> bool {
    let plain: HashSet<String> = cutting.plain(passage).into_iter().map(|t| t.text).collect();
    let stems: HashSet<String> = cutting.stems(passage).into_iter().map(|t| t.text).collect();
    !q.each.is_empty() && q.each.iter().all(|(word, forms)| plain.contains(word) || forms.iter().any(|f| stems.contains(f)))
}

/// A short excerpt of a passage around the place that answers the question best: at most EXCERPT_CHARS
/// characters, on one line, with "..." where the text goes on (inside the passage, or before or after it).
/// Never the whole of a text that is longer than that.
pub fn excerpt(cutting: &mut Cutting, text: &str, q: &Question, more_before: bool, more_after: bool) -> String {
    let plain = cutting.plain(text);
    // Where the question is met: (where it begins, where it ends, which word or phrase of the question).
    let mut met: Vec<(usize, usize, String)> = Vec::new();
    for (pi, phrase) in q.phrases.iter().enumerate() {
        if phrase.is_empty() || plain.len() < phrase.len() {
            continue;
        }
        for i in 0..=(plain.len() - phrase.len()) {
            let fits = phrase.iter().enumerate().all(|(k, w)| plain[i + k].text == *w && plain[i + k].position == plain[i].position + k);
            if fits {
                met.push((plain[i].offset_from, plain[i + phrase.len() - 1].offset_to, format!("phrase {}", pi)));
            }
        }
    }
    let phrase_words: HashSet<&String> = q.phrases.iter().flatten().collect();
    for t in &plain {
        if q.plain.contains(&t.text) && !phrase_words.contains(&t.text) {
            met.push((t.offset_from, t.offset_to, t.text.clone()));
        }
    }
    if !q.stems.is_empty() {
        for t in cutting.stems(text) {
            if q.stems.contains(&t.text) {
                met.push((t.offset_from, t.offset_to, format!("form {}", t.text)));
            }
        }
    }
    met.sort();
    // The window that meets the most different words of the question (a phrase counts for three), the earliest
    // such window winning. Measured in bytes here, and cut to whole characters below.
    let reach = EXCERPT_CHARS.saturating_sub(80);
    let mut best = (0usize, 0usize);
    for (i, (from, _, _)) in met.iter().enumerate() {
        let mut kinds: HashSet<&String> = HashSet::new();
        let mut weight = 0usize;
        for (f2, t2, kind) in met[i..].iter() {
            if *f2 > from + reach || *t2 > from + reach {
                break;
            }
            if kinds.insert(kind) {
                weight += if kind.starts_with("phrase ") { 3 } else { 1 };
            }
        }
        if weight > best.0 {
            best = (weight, *from);
        }
    }
    let anchor = best.1;
    // Begin a little before the place, at the start of a word.
    let mut start = anchor.saturating_sub(60);
    while start > 0 && !text.is_char_boundary(start) {
        start -= 1;
    }
    if start > 0 {
        match text[start..anchor].find(char::is_whitespace) {
            Some(gap) => start += gap,
            None => start = anchor,
        }
    }
    let mut out = String::new();
    let mut count = 0usize;
    let mut gap = false;
    let mut cut_at_end = false;
    for ch in text[start..].chars() {
        if ch.is_whitespace() || ch.is_control() {
            gap = !out.is_empty();
            continue;
        }
        if count + (gap as usize) + 1 > EXCERPT_CHARS {
            cut_at_end = true;
            break;
        }
        if gap {
            out.push(' ');
            count += 1;
            gap = false;
        }
        out.push(ch);
        count += 1;
    }
    if cut_at_end {
        // end at the end of a word, when there is one not too far back
        if let Some(space) = out.rfind(' ') {
            if out.len() - space < 40 {
                out.truncate(space);
            }
        }
    }
    format!("{}{}{}", if start > 0 || more_before { "... " } else { "" }, out, if cut_at_end || more_after { " ..." } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passages_put_end_to_end_are_the_text_again() {
        let sentence = "The quick brown fox jumps over the lazy dog near S\u{e3}o Paulo \u{1f642}. ";
        for text in [String::new(), "short".to_string(), sentence.repeat(3), sentence.repeat(200), "x".repeat(5000), format!("{}\n\n{}", sentence.repeat(30), "word ".repeat(900))] {
            let pieces = passages(&text);
            assert_eq!(pieces.concat(), text);
            assert!(!pieces.is_empty());
            for p in &pieces {
                assert!(p.chars().count() <= PASSAGE_CHARS + PASSAGE_CHARS / 5, "no passage is longer than a fifth over the usual length");
            }
            if text.chars().count() > 3 * PASSAGE_CHARS {
                assert!(pieces.len() >= 3);
                assert!(pieces[..pieces.len() - 1].iter().all(|p| p.chars().count() >= PASSAGE_CHARS - PASSAGE_CHARS / 5 - 1), "no passage but the last is much shorter");
            }
        }
        // A passage ends at the end of a sentence when there is one near.
        let long = sentence.repeat(200);
        let pieces = passages(&long);
        assert!(pieces[0].ends_with(". "), "{:?}", &pieces[0][pieces[0].len() - 20..]);
    }

    #[test]
    fn a_question_is_read_into_words_base_forms_and_phrases() {
        let mut c = Cutting::new();
        let q = Question::read(&mut c, "Contratos renewed \"Supply  Agreement\" \"4711\"");
        assert!(q.plain.contains("contratos") && q.plain.contains("renewed") && q.plain.contains("supply") && q.plain.contains("4711"));
        assert!(q.stems.contains("contrat"), "the Portuguese base form: {:?}", q.stems);
        assert!(q.stems.contains("renew"), "the English base form: {:?}", q.stems);
        assert_eq!(q.phrases, vec![vec!["supply".to_string(), "agreement".to_string()], vec!["4711".to_string()]]);
        assert!(!q.stems.contains("suppli"), "the words of an exact phrase stand as written");
        assert!(Question::read(&mut c, " ?! ").is_empty());
    }

    #[test]
    fn everyday_words_are_left_out_of_a_question_and_never_out_of_a_phrase() {
        let mut c = Cutting::new();
        let q = Question::read(&mut c, "When does the supply agreement with Alder Works expire, and is it renewed?");
        let words: Vec<&str> = q.plain.iter().map(String::as_str).collect();
        assert_eq!(words, ["agreement", "alder", "expire", "renewed", "supply", "works"], "the words that say what is looked for");
        assert!(!q.stems.contains("the") && !q.stems.contains("and"), "{:?}", q.stems);
        // In Portuguese and in Spanish, with and without accents.
        let q = Question::read(&mut c, "Quando \u{e9} que o contrato com a Alder Works termina? \u{bf}Y cu\u{e1}ndo se paga la factura?");
        let words: Vec<&str> = q.plain.iter().map(String::as_str).collect();
        assert_eq!(words, ["alder", "contrato", "factura", "paga", "termina", "works"], "{:?}", words);
        // In quotes every word counts, the everyday ones too.
        let q = Question::read(&mut c, "\"agreement on the supply\" of samples");
        assert_eq!(q.phrases, vec![vec!["agreement".to_string(), "on".to_string(), "the".to_string(), "supply".to_string()]]);
        assert!(q.plain.contains("the") && q.plain.contains("samples") && !q.plain.contains("of"));
        // A question of everyday words alone is searched as it stands.
        let q = Question::read(&mut c, "to be or not to be");
        assert!(q.plain.contains("be") && q.plain.contains("not") && !q.is_empty());
    }

    #[test]
    fn a_passage_holds_every_word_of_a_question_or_it_does_not() {
        let mut c = Cutting::new();
        let passage = "The supply agreements with Alder Works were renewed in December. Policy HL-208831 stays as it is.";
        let holds = |c: &mut Cutting, question: &str| {
            let q = Question::read(c, question);
            holds_every_word(c, passage, &q)
        };
        assert!(holds(&mut c, "supply agreement"), "a word counts by its base form too");
        assert!(holds(&mut c, "When was the agreement with Alder Works renewed?"), "everyday words do not count");
        assert!(holds(&mut c, "HL-208831"));
        assert!(!holds(&mut c, "HL-208813"), "a code that is nearly the same is not the same");
        assert!(!holds(&mut c, "supply agreement cancelled"), "one word of the question is missing");
        assert!(holds(&mut c, "\"renewed in December\""));
        assert!(!holds(&mut c, "\"supply agreement\""), "a word of an exact phrase counts as written only");
        let empty = Question::read_with(&mut c, "", true);
        assert!(!holds_every_word(&mut c, passage, &empty), "a question without words holds nowhere");
    }

    #[test]
    fn an_excerpt_is_short_and_lies_around_the_place_that_answers() {
        let mut c = Cutting::new();
        let text = format!("{}The heron was seen at the reservoir on Tuesday. {}", "Nothing of note here. ".repeat(20), "Nothing of note there. ".repeat(20));
        let q = Question::read(&mut c, "herons reservoir");
        let e = excerpt(&mut c, &text, &q, false, false);
        assert!(e.contains("The heron was seen at the reservoir on Tuesday."), "{}", e);
        assert!(e.starts_with("... ") && e.ends_with(" ..."));
        assert!(e.chars().count() <= EXCERPT_CHARS + 8);
        assert_eq!(excerpt(&mut c, "A  short\n text.", &q, false, false), "A short text.");
        assert_eq!(excerpt(&mut c, "A short text.", &q, true, true), "... A short text. ...");
    }
}

#[cfg(test)]
mod index_tests {
    use super::*;

    fn fresh(name: &str) -> std::path::PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("work").join("tests").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn an_exact_phrase_that_straddles_the_cut_between_two_passages_is_found() {
        // A text built so that the cut falls between "purple" and "heron".
        let mut text = "word ".repeat(198);
        text.push_str("purple heron seen today. ");
        text.push_str(&"more ".repeat(300));
        let pieces = passages(&text);
        assert!(pieces[0].ends_with("purple ") && pieces[1].starts_with("heron "), "the test text is cut where it was meant to be: {:?} | {:?}", &pieces[0][pieces[0].len() - 12..], &pieces[1][..12]);

        let words = Words::open_or_make(&fresh("unit-straddle")).unwrap();
        let mut cutting = Cutting::new();
        let mut writer = words.writer().unwrap();
        let fp = "00000000000000aa".repeat(4);
        words.put(&writer, &mut cutting, &fp, &text).unwrap();
        words.put(&writer, &mut cutting, &"00000000000000bb".repeat(4), "A heron, and elsewhere something purple.").unwrap();
        writer.commit().unwrap();
        words.refresh().unwrap();
        assert_eq!(words.count(), 2, "two texts, however many passages");
        let hits = words.search(&Question::read(&mut cutting, "\"purple heron\"")).unwrap();
        assert_eq!(hits.iter().map(|h| h.text_number).collect::<Vec<_>>(), [text_number(&fp)], "found in the long text, and not in the text that has the two words apart");
        let (passage, before, after) = words.best_passage(&hits[0]).unwrap();
        assert!(passage.ends_with("purple ") && !before && after);

        // Putting the same text in again replaces it, and taking it out removes every passage of it.
        words.put(&writer, &mut cutting, &fp, &text).unwrap();
        writer.commit().unwrap();
        words.refresh().unwrap();
        assert_eq!(words.count(), 2);
        words.remove(&writer, text_number(&fp));
        writer.commit().unwrap();
        words.refresh().unwrap();
        assert_eq!(words.count(), 1);
        assert!(words.search(&Question::read(&mut cutting, "word")).unwrap().is_empty());
        assert_eq!(std::fs::metadata(fresh_path("unit-straddle")).unwrap().permissions().mode() & 0o777, 0o700);
    }

    #[test]
    fn the_index_is_written_anew_even_while_the_library_is_merging_on_its_own() {
        // Seen in use before 0.2.1: after a commit the library may start merging some pieces
        // of the index by itself, and the clean-up then merged all of them while that merge was under way.
        // Whichever merge ended second found its pieces gone ("The segments that were merged could not be found
        // in the SegmentManager"). Here a merge of four of the five pieces is under way, as the library starts one by itself,
        // when the clean-up begins.
        let mut cutting = Cutting::new();
        let long = |i: u64| format!("made up text {} about sandpipers and kestrels. {}", i, (0..12000).map(|w| format!("word{} ", (w * 7 + i) % 5000)).collect::<String>());
        for round in 0..6u64 {
            let words = Words::open_or_make(&fresh(&format!("unit-tidy-while-merging-{}", round))).unwrap();
            let mut writer = words.writer().unwrap();
            writer.set_merge_policy(Box::new(tantivy::indexer::NoMergePolicy));
            let fp = |i: u64| format!("{:016x}", 1000 * round + i + 1).repeat(4);
            for i in 0..6u64 {
                words.put(&writer, &mut cutting, &fp(i), &long(i)).unwrap();
                writer.commit().unwrap();
            }
            words.remove(&writer, text_number(&fp(0)));
            writer.commit().unwrap();
            let pieces = words.index.searchable_segment_ids().unwrap();
            assert_eq!(pieces.len(), 5, "round {}: five pieces, one for each text still held", round);
            let _under_way = writer.merge(&pieces[..4]);
            words.tidy(writer).unwrap_or_else(|why| panic!("round {}: the clean-up failed: {}", round, why));
            words.refresh().unwrap();
            assert_eq!(words.count(), 5, "round {}: every text but the one taken out", round);
            assert_eq!(words.index.searchable_segment_ids().unwrap().len(), 1, "round {}: written anew as one piece", round);
        }
    }

    fn fresh_path(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("work").join("tests").join(name)
    }
    use std::os::unix::fs::PermissionsExt;
}
