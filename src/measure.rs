// Measuring the meaning model on this Mac: how many passages it reads per second and how much memory it takes.
// Started by hand, never by the Claude app:
//   rust-data-search --measure-model <folder of the model> [--passages 240] [--batches 1,8,32] [--hold 0]
// It works on made-up text in English, Portuguese and Spanish that it writes itself. It reads no document and
// no mail, writes no file, and prints its figures on the screen. (One other hand tool below, --measure-scan,
// writes one file of made-up rows into a folder named on its command line, and removes it.)
use crate::meaning::{alike, Kind, KnownModel, Model, IN_USE, KNOWN};
use crate::vectors::Store;
use std::path::Path;
use std::time::Instant;

/// A small source of numbers that gives the same made-up text at every run.
struct Dice(u64);
impl Dice {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % below
    }
}

const NAMES: [&str; 8] = ["Alder Works", "Birch Labs", "Cedar Freight", "Dunmore Mills", "Elm Street Partners", "Fairholt Minerals", "Garnet Supply", "Hollin Brothers"];
const ENGLISH: [&str; 12] = [
    "The supply agreement with {a} runs until the end of the year and renews itself unless one side gives notice in writing three months before.",
    "Invoice {n} from {a} was paid late because the delivery note did not match the quantity on the purchase order.",
    "Our solicitors advised that the limitation of liability in clause {k} would not hold if the damage was caused deliberately.",
    "The laboratory report shows that batch {n} stayed within the agreed limits for moisture and particle size.",
    "At the meeting {a} asked for a price reduction of {k} per cent in exchange for a longer commitment.",
    "The shipment left the warehouse on Tuesday and is expected at the port within {k} days, weather permitting.",
    "Please find attached the signed minutes of the board, together with the budget approved for the coming quarter.",
    "The landlord has agreed to repair the roof before winter, and the rent stays unchanged for another {k} months.",
    "We have not yet received an answer from {a} to our letter of claim, and the deadline expires next Friday.",
    "The safety data sheet for product {n} must be revised, because the classification of one ingredient has changed.",
    "The bank confirmed the transfer, but the amount credited was lower than expected because of the exchange rate.",
    "The trial at the customer's plant reduced dust by about {k} per cent compared with the product they use today.",
];
const PORTUGUESE: [&str; 12] = [
    "O contrato de fornecimento com a {a} termina no fim do ano e renova-se automaticamente, salvo aviso por escrito com tr\u{ea}s meses de anteced\u{ea}ncia.",
    "A fatura {n} da {a} foi paga com atraso porque a guia de remessa n\u{e3}o coincidia com a quantidade da ordem de compra.",
    "Os nossos advogados entendem que a limita\u{e7}\u{e3}o de responsabilidade da cl\u{e1}usula {k} n\u{e3}o se aplica se o dano for causado de prop\u{f3}sito.",
    "O relat\u{f3}rio do laborat\u{f3}rio mostra que o lote {n} ficou dentro dos limites acordados de humidade e de tamanho de part\u{ed}cula.",
    "Na reuni\u{e3}o, a {a} pediu uma redu\u{e7}\u{e3}o de pre\u{e7}o de {k} por cento em troca de um compromisso mais longo.",
    "A carga saiu do armaz\u{e9}m na ter\u{e7}a-feira e deve chegar ao porto dentro de {k} dias, se o tempo permitir.",
    "Segue em anexo a ata assinada do conselho, juntamente com o or\u{e7}amento aprovado para o pr\u{f3}ximo trimestre.",
    "O senhorio aceitou reparar o telhado antes do inverno, e a renda mant\u{e9}m-se igual por mais {k} meses.",
    "Ainda n\u{e3}o recebemos resposta da {a} \u{e0} nossa carta de reclama\u{e7}\u{e3}o, e o prazo termina na pr\u{f3}xima sexta-feira.",
    "A ficha de dados de seguran\u{e7}a do produto {n} tem de ser revista, porque a classifica\u{e7}\u{e3}o de um ingrediente mudou.",
    "O banco confirmou a transfer\u{ea}ncia, mas o valor creditado foi inferior ao esperado por causa da taxa de c\u{e2}mbio.",
    "O ensaio na f\u{e1}brica do cliente reduziu a poeira em cerca de {k} por cento em compara\u{e7}\u{e3}o com o produto usado hoje.",
];
const SPANISH: [&str; 12] = [
    "El contrato de suministro con {a} vence a fin de a\u{f1}o y se renueva solo, salvo aviso por escrito con tres meses de antelaci\u{f3}n.",
    "La factura {n} de {a} se pag\u{f3} con retraso porque el albar\u{e1}n no coincid\u{ed}a con la cantidad de la orden de compra.",
    "Nuestros abogados opinan que la limitaci\u{f3}n de responsabilidad de la cl\u{e1}usula {k} no vale si el da\u{f1}o se caus\u{f3} a prop\u{f3}sito.",
    "El informe del laboratorio muestra que el lote {n} se mantuvo dentro de los l\u{ed}mites acordados de humedad y tama\u{f1}o de part\u{ed}cula.",
    "En la reuni\u{f3}n, {a} pidi\u{f3} una rebaja de precio del {k} por ciento a cambio de un compromiso m\u{e1}s largo.",
    "El env\u{ed}o sali\u{f3} del almac\u{e9}n el martes y se espera en el puerto dentro de {k} d\u{ed}as, si el tiempo lo permite.",
    "Adjuntamos el acta firmada del consejo, junto con el presupuesto aprobado para el pr\u{f3}ximo trimestre.",
    "El propietario acept\u{f3} reparar el tejado antes del invierno, y el alquiler sigue igual durante otros {k} meses.",
    "Todav\u{ed}a no hemos recibido respuesta de {a} a nuestra carta de reclamaci\u{f3}n, y el plazo vence el pr\u{f3}ximo viernes.",
    "La ficha de datos de seguridad del producto {n} debe revisarse, porque cambi\u{f3} la clasificaci\u{f3}n de un ingrediente.",
    "El banco confirm\u{f3} la transferencia, pero el importe abonado fue menor de lo esperado por el tipo de cambio.",
    "La prueba en la planta del cliente redujo el polvo en cerca del {k} por ciento frente al producto que usan hoy.",
];

/// Made-up passages of about a thousand characters each, a third in each language.
pub fn made_up_passages(how_many: usize) -> Vec<String> {
    let mut dice = Dice(20261127);
    let mut out = Vec::with_capacity(how_many);
    for i in 0..how_many {
        let pool = match i % 3 {
            0 => &ENGLISH,
            1 => &PORTUGUESE,
            _ => &SPANISH,
        };
        let mut text = String::new();
        while text.chars().count() < 950 {
            let s = pool[dice.next(pool.len())]
                .replace("{a}", NAMES[dice.next(NAMES.len())])
                .replace("{n}", &format!("{}", 1000 + dice.next(9000)))
                .replace("{k}", &format!("{}", 2 + dice.next(28)));
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(&s);
        }
        out.push(text);
    }
    out
}

/// Which of the models the engine knows is expected in a folder: the one whose name the folder bears, and the
/// one in use in a folder of any other name. Whatever lies there is then checked by its fingerprints.
fn known_for(dir: &Path) -> Result<&'static KnownModel, String> {
    let name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    Ok(KNOWN.iter().copied().find(|k| k.name == name).unwrap_or(IN_USE))
}

fn peak_memory_mb() -> f64 {
    let usage = unsafe {
        let mut u: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut u);
        u
    };
    let raw = usage.ru_maxrss as f64;
    if cfg!(target_os = "macos") {
        raw / 1_048_576.0
    } else {
        raw / 1024.0
    }
}

/// How alike a question and each of some texts are, by the model. Started by hand:
///   rust-data-search --alike <folder of the model> <question> <text> [<text> ...]
/// Made-up texts only: what is typed here is printed on the screen and kept nowhere.
pub fn alike_by_hand(dir: &Path, question: &str, texts: &[String]) -> Result<(), String> {
    let model = Model::load(dir, known_for(dir)?)?;
    let q = model.embed(&[question.to_string()], Kind::Question)?;
    let rows = model.embed(texts, Kind::Passage)?;
    println!("question: {}", question);
    for (text, row) in texts.iter().zip(rows.iter()) {
        println!("  {:.3}  {}", alike(&q[0], row), text.chars().take(90).collect::<String>());
    }
    Ok(())
}

fn made_up_row(dice: &mut Dice, numbers: usize) -> Vec<f32> {
    let mut row: Vec<f32> = (0..numbers).map(|_| (dice.next(2001) as f32 - 1000.0) / 1000.0).collect();
    let length = row.iter().map(|x| x * x).sum::<f32>().sqrt().max(f32::MIN_POSITIVE);
    row.iter_mut().for_each(|x| *x /= length);
    row
}

/// How long the search by meaning takes to compare the row of a question with the rows of very many passages.
/// Started by hand:
///   rust-data-search --measure-scan <a folder for the file> [--rows 100000,300000,1000000] [--numbers 384]
/// It writes a file of made-up rows into the folder given (400 bytes a row of 384 numbers), measures, and
/// removes the file.
/// The rows are numbers drawn by chance: they stand for no text.
pub fn scan(dir: &Path, counts: &[usize], numbers: usize) -> Result<(), String> {
    const NAME: &str = "made-up-rows-for-measuring";
    println!("Measuring how long a question takes to be compared with the rows of many passages. The rows are made up, {} numbers each.", numbers);
    let file = dir.join(format!("{}.rows", NAME));
    for &count in counts {
        let _ = std::fs::remove_file(&file);
        let store = Store::new(dir, NAME, numbers);
        let (mut writer, _) = store.writer()?;
        let mut dice = Dice(20261127);
        let mut texts: std::collections::BTreeSet<u64> = Default::default();
        let mut written = 0usize;
        while written < count {
            // Texts of one to seven passages, four on average.
            let passages = (1 + dice.next(7)).min(count - written);
            let rows: Vec<Vec<f32>> = (0..passages).map(|_| made_up_row(&mut dice, numbers)).collect();
            let number = texts.len() as u64 * 7919 + 1;
            writer.add_text(number, &rows)?;
            texts.insert(number);
            written += passages;
        }
        writer.save()?;
        drop(writer);
        let megabytes = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0) as f64 / 1_048_576.0;
        let reader = store.reader()?.ok_or_else(|| "the file of made-up rows could not be read back".to_string())?;
        let mut times: Vec<f64> = Vec::new();
        for _ in 0..9 {
            let question = made_up_row(&mut dice, numbers);
            let started = Instant::now();
            // As in a search: each text is looked up, to see whether it may be shown at all.
            let near = reader.nearest(&question, 200, &|n| texts.contains(&n));
            times.push(started.elapsed().as_secs_f64() * 1000.0);
            if near.len() != 200.min(count) {
                return Err("the comparing gave fewer rows than it should".to_string());
            }
        }
        let first = times[0];
        let mut later: Vec<f64> = times[1..].to_vec();
        later.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        println!("  {} passages of {} texts ({:.0} MB on disk): the first comparison {:.0} ms, then half within {:.0} ms and the slowest {:.0} ms.", count, texts.len(), megabytes, first, later[later.len() / 2], later[later.len() - 1]);
        drop(reader);
        let _ = std::fs::remove_file(&file);
    }
    println!("Most memory used by this copy: {:.0} MB (this counts the part of the file it touched).", peak_memory_mb());
    Ok(())
}

pub fn run(dir: &Path, passages: usize, batches: &[usize], hold_seconds: u64) -> Result<(), String> {
    println!("Measuring the meaning model on made-up text. Nothing is read but the model, and nothing is written.");
    println!("Memory before the model is opened: {:.0} MB", peak_memory_mb());
    let started = Instant::now();
    let model = Model::load(dir, known_for(dir)?)?;
    println!("Model: {} ({} numbers per passage). Its three files are the expected ones, by their fingerprints.", model.name, model.dims);
    println!("Checked and opened in {:.1} seconds. Memory after opening: {:.0} MB", started.elapsed().as_secs_f64(), peak_memory_mb());

    // One question, to see that the model is at work at all: an English question for a Portuguese sentence.
    let question = vec!["When does the supply contract end, and how is it renewed?".to_string()];
    let candidates = vec![
        PORTUGUESE[0].replace("{a}", NAMES[0]),
        PORTUGUESE[5].replace("{k}", "9"),
        SPANISH[10].to_string(),
        ENGLISH[3].replace("{n}", "4711"),
    ];
    let q = model.embed(&question, Kind::Question)?;
    let c = model.embed(&candidates, Kind::Passage)?;
    let scores: Vec<f32> = c.iter().map(|row| alike(&q[0], row)).collect();
    println!("A first question in English against four sentences (the first, in Portuguese, is the answer): {}", scores.iter().map(|s| format!("{:.3}", s)).collect::<Vec<_>>().join("  "));

    let texts = made_up_passages(passages);
    let chars: usize = texts.iter().map(|t| t.chars().count()).sum();
    let pieces = model.pieces(&texts, Kind::Passage)?;
    let average = pieces.iter().sum::<usize>() as f64 / pieces.len().max(1) as f64;
    println!("Made-up passages: {} (English, Portuguese, Spanish), {:.0} characters and {:.0} pieces of words each on average, the longest {} pieces.", texts.len(), chars as f64 / texts.len().max(1) as f64, average, pieces.iter().max().unwrap_or(&0));
    for &batch in batches {
        let started = Instant::now();
        let mut done = 0usize;
        for group in texts.chunks(batch.max(1)) {
            done += model.embed(group, Kind::Passage)?.len();
        }
        let secs = started.elapsed().as_secs_f64();
        println!("  {} at a time: {} passages in {:.1} seconds = {:.1} passages per second. Memory so far: {:.0} MB", batch, done, secs, done as f64 / secs, peak_memory_mb());
    }
    println!("Most memory used by this copy: {:.0} MB (this counts the part of the model file it touched, which copies share).", peak_memory_mb());
    if hold_seconds > 0 {
        println!("Holding for {} seconds, process {}.", hold_seconds, std::process::id());
        std::thread::sleep(std::time::Duration::from_secs(hold_seconds));
    }
    Ok(())
}
