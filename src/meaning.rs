// The meaning part: a multilingual model that turns a passage of text into a row of numbers, so that texts
// that say the same thing in other words, or in another language, lie close together.
//
// The model is three files in a folder on this Mac. The engine never fetches them: they are put in place by
// the installer or by hand, and each is checked by its fingerprint before every use. A file that differs is
// refused, and the engine goes on with words alone.
//
// The model file is opened as a mapping of the file, not read into memory. Every copy of the engine that opens
// it shares the same pages of the Mac's memory.
use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::bert::{BertModel, Config as BertConfig, DTYPE};
use candle_transformers::models::xlm_roberta::{Config as XlmConfig, XLMRobertaModel};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;
use tokenizers::{PaddingParams, PaddingStrategy, Tokenizer, TruncationParams};

/// How a model is built inside. The two kinds keep their numbers in differently made files, and each is
/// opened by its own part of the library.
#[derive(Clone, Copy, PartialEq)]
pub enum Build {
    Bert,
    XlmRoberta,
}

/// A model the engine knows: its files by name and fingerprint (SHA-256).
pub struct KnownModel {
    pub name: &'static str,
    pub files: [(&'static str, &'static str); 3],
    /// How many numbers one passage becomes.
    pub dims: usize,
    /// The most pieces of words the model reads at a time. What is beyond is cut off.
    pub max_pieces: usize,
    pub build: Build,
    /// Below this, a text does not count as found by its meaning, however few texts are nearer (see
    /// pass::found_by_meaning). Each model has its own scale, so each has its own figure.
    pub floor: f32,
}

/// multilingual-e5-small, as published by its makers (revision 614241f6 of intfloat/multilingual-e5-small).
pub const E5_SMALL: KnownModel = KnownModel {
    name: "multilingual-e5-small",
    files: [
        ("config.json", "69137736cab8b8903a07fe8afaafdda25aac55415a12a55d1bffa9f581abf959"),
        ("tokenizer.json", "0b44a9d7b51c3c62626640cda0e2c2f70fdacdc25bbbd68038369d14ebdf4c39"),
        ("model.safetensors", "1a55775f53449dac10a2bcbc312469fac40b96d53198c407081a831f81c98477"),
    ],
    dims: 384,
    max_pieces: 512,
    build: Build::Bert,
    floor: 0.765,
};

/// multilingual-e5-base, as published by its makers (intfloat/multilingual-e5-base). The
/// fingerprints of the two large files are the ones its makers' site gives for them.
pub const E5_BASE: KnownModel = KnownModel {
    name: "multilingual-e5-base",
    files: [
        ("config.json", "9dab198f24c8c0879e481cf7822005d5ecbceedbacb390ffafa594e28d31bac4"),
        ("tokenizer.json", "62c24cdc13d4c9952d63718d6c9fa4c287974249e16b7ade6d5a85e7bbb75626"),
        ("model.safetensors", "a18a44fad1d0b46ded15928144138cff1135d5cc8233bdd90be5f18822de09a7"),
    ],
    dims: 768,
    max_pieces: 512,
    build: Build::XlmRoberta,
    // Of the right texts measured with this model (76 made-up questions), the lowest lay
    // at 0.750. The nearest text to a question that nothing answered lay at 0.74 to 0.80.
    floor: 0.72,
};

/// The model the engine uses unless the settings name the other, chosen with the two measured side by side:
/// it puts the right text first more often, and reads half as fast.
pub const IN_USE: &KnownModel = &E5_BASE;

/// Every model the engine knows. It opens no other.
pub const KNOWN: [&KnownModel; 2] = [&E5_SMALL, &E5_BASE];

pub fn known(name: &str) -> Option<&'static KnownModel> {
    KNOWN.iter().copied().find(|k| k.name == name)
}

/// The fingerprint (SHA-256) of a file, read through from start to end.
pub fn fingerprint(file: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(file)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect())
}

/// What a text is to the model. Its makers trained it with these two words in front, and say that results
/// get worse without them.
#[derive(Clone, Copy)]
pub enum Kind {
    Question,
    Passage,
}

enum Net {
    Bert(BertModel),
    XlmRoberta(XLMRobertaModel),
}

pub struct Model {
    pub name: &'static str,
    pub dims: usize,
    tokenizer: Tokenizer,
    net: Net,
    device: Device,
}

impl Model {
    /// Checks the three files by their fingerprints and opens the model. Nothing is opened when one differs.
    pub fn load(dir: &Path, known: &KnownModel) -> Result<Model, String> {
        for (name, want) in known.files.iter() {
            let file = dir.join(name);
            let have = fingerprint(&file).map_err(|e| format!("the model file {} cannot be read: {}", file.display(), e))?;
            if have != *want {
                return Err(format!("the model file {} is not the one expected: its fingerprint is {}, and it must be {}. The model is not used.", file.display(), have, want));
            }
        }
        let described = std::fs::read_to_string(dir.join("config.json")).map_err(|e| e.to_string())?;
        let mut tokenizer = Tokenizer::from_file(dir.join("tokenizer.json")).map_err(|e| format!("the model's way of cutting text cannot be loaded: {}", e))?;
        let pad_id = tokenizer.token_to_id("<pad>").unwrap_or(1);
        tokenizer
            .with_truncation(Some(TruncationParams { max_length: known.max_pieces, ..Default::default() }))
            .map_err(|e| e.to_string())?
            .with_padding(Some(PaddingParams { strategy: PaddingStrategy::BatchLongest, pad_id, pad_token: "<pad>".to_string(), ..Default::default() }));
        let device = Device::Cpu;
        // The file is mapped, not read: it must not change while the engine runs. It lies in the engine's own
        // folder, and its fingerprint was checked a moment ago.
        let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[dir.join("model.safetensors")], DTYPE, &device) }.map_err(|e| format!("the model file cannot be opened: {}", e))?;
        let net = match known.build {
            Build::Bert => {
                let config: BertConfig = serde_json::from_str(&described).map_err(|e| format!("the model's description cannot be understood: {}", e))?;
                Net::Bert(BertModel::load(vb, &config).map_err(|e| format!("the model cannot be put together from its file: {}", e))?)
            }
            Build::XlmRoberta => {
                let config: XlmConfig = serde_json::from_str(&described).map_err(|e| format!("the model's description cannot be understood: {}", e))?;
                Net::XlmRoberta(XLMRobertaModel::new(&config, vb).map_err(|e| format!("the model cannot be put together from its file: {}", e))?)
            }
        };
        Ok(Model { name: known.name, dims: known.dims, tokenizer, net, device })
    }

    /// One made-up question against two made-up sentences, to see that the model that was opened reads at
    /// all: an English question, its answer in Portuguese, and a sentence about something else. The answer
    /// must lie nearer to the question, and every row must be of length 1. This is a look for gross damage (a
    /// model put together wrongly gives rows of numbers all the same). It is no measure of how well the
    /// model finds things: tests/quality.rs is.
    pub fn reads_sensibly(&self) -> Result<(), String> {
        let question = vec!["When does the supply contract end, and how is it renewed?".to_string()];
        let sentences = vec![
            "O contrato de fornecimento com a Alder Works termina no fim do ano e renova-se automaticamente, salvo aviso por escrito.".to_string(),
            "Tomatoes and beans were planted in the garden in spring, and the fence was painted green.".to_string(),
        ];
        let q = self.embed(&question, Kind::Question)?;
        let s = self.embed(&sentences, Kind::Passage)?;
        let whole = |row: &Vec<f32>| row.len() == self.dims && row.iter().all(|x| x.is_finite()) && (row.iter().map(|x| x * x).sum::<f32>().sqrt() - 1.0).abs() < 0.01;
        if q.len() != 1 || s.len() != 2 || !whole(&q[0]) || !s.iter().all(whole) {
            return Err("the model was opened, but what it makes of a made-up question is not a row of numbers as it should be. The model is not used.".to_string());
        }
        let (answer, other) = (alike(&q[0], &s[0]), alike(&q[0], &s[1]));
        if answer <= other {
            return Err(format!("the model was opened, but it does not read a made-up question sensibly (it finds a sentence about a garden as near to a question about a contract as the answer: {:.3} and {:.3}). The model is not used.", other, answer));
        }
        Ok(())
    }

    /// How many pieces of words the model sees in each text (after cutting off what is beyond its reach).
    pub fn pieces(&self, texts: &[String], kind: Kind) -> Result<Vec<usize>, String> {
        let lead = match kind {
            Kind::Question => "query: ",
            Kind::Passage => "passage: ",
        };
        let inputs: Vec<String> = texts.iter().map(|t| format!("{}{}", lead, t)).collect();
        let enc = self.tokenizer.encode_batch(inputs, true).map_err(|e| e.to_string())?;
        Ok(enc.iter().map(|e| e.get_attention_mask().iter().filter(|m| **m == 1).count()).collect())
    }

    /// Turns each text into its row of numbers (of length 1, so that two rows are compared by multiplying
    /// them number by number and adding up).
    pub fn embed(&self, texts: &[String], kind: Kind) -> Result<Vec<Vec<f32>>, String> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let lead = match kind {
            Kind::Question => "query: ",
            Kind::Passage => "passage: ",
        };
        let inputs: Vec<String> = texts.iter().map(|t| format!("{}{}", lead, t)).collect();
        let enc = self.tokenizer.encode_batch(inputs, true).map_err(|e| e.to_string())?;
        let rows = enc.len();
        let width = enc[0].len();
        let mut ids: Vec<u32> = Vec::with_capacity(rows * width);
        let mut mask: Vec<u32> = Vec::with_capacity(rows * width);
        for e in &enc {
            ids.extend_from_slice(e.get_ids());
            mask.extend_from_slice(e.get_attention_mask());
        }
        let run = || -> candle_core::Result<Vec<Vec<f32>>> {
            let ids = Tensor::from_vec(ids, (rows, width), &self.device)?;
            let mask = Tensor::from_vec(mask, (rows, width), &self.device)?;
            let types = ids.zeros_like()?;
            let out = match &self.net {
                Net::Bert(net) => net.forward(&ids, &types, Some(&mask))?,
                Net::XlmRoberta(net) => net.forward(&ids, &mask, &types, None, None, None)?,
            };
            // The row of a text is the average over its pieces, leaving out the filling at the end.
            let mask = mask.to_dtype(DType::F32)?.unsqueeze(2)?;
            let sum = out.broadcast_mul(&mask)?.sum(1)?;
            let count = mask.sum(1)?;
            let mean = sum.broadcast_div(&count)?;
            let length = mean.sqr()?.sum_keepdim(1)?.sqrt()?;
            mean.broadcast_div(&length)?.to_vec2::<f32>()
        };
        run().map_err(|e| format!("the model could not read the text: {}", e))
    }
}

/// How alike two rows of numbers are: 1 for the same direction, 0 for nothing in common.
pub fn alike(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}
