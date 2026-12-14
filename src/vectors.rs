// The numbers of meaning: for each passage of a text that went through the model, a row of numbers, kept in one
// plain file in the engine's own folder.
//
// The file is written by one copy of the engine (the one that does the background work) and read by every copy.
// A reader does not load it: it lays the file over its memory, and the Mac keeps one copy of it for all the
// copies of the engine. A search reads through all of it, which is exact and needs no further library.
//
// The form of the file:
//   a head of 16 bytes: the sign "RDSVEC01", how many numbers a row has, how long a record is
//   then records of the same length, text after text:
//     the number the text is known by (8 bytes), the number of the passage (4), a factor (4), the row (one
//     byte per number: each number is kept as a whole number from -127 to 127, to be multiplied by the factor)
//   after the passages of a text, one closing record (passage number 4,294,967,295) that says the text is whole.
// A text is written in one piece. If the engine is stopped in the middle of that, the text has no closing
// record: at the next start the file is cut back to the last closing record, and that text is done again.
//
// A text that the engine no longer holds is taken out by writing the file anew without it. Until then its rows
// are never used: a search shows only what the engine's records name.
use memmap2::Mmap;
use std::collections::BTreeSet;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const SIGN: &[u8; 8] = b"RDSVEC01";
const HEAD: usize = 16;
const CLOSING: u32 = u32::MAX;

pub struct Store {
    file: PathBuf,
    dims: usize,
}

fn record_len(dims: usize) -> usize {
    16 + dims
}

/// One row as it is kept: a factor and one small whole number per number of the row.
fn pack(row: &[f32]) -> (f32, Vec<u8>) {
    let largest = row.iter().fold(0f32, |m, x| m.max(x.abs()));
    if largest == 0.0 || !largest.is_finite() {
        return (0.0, vec![0u8; row.len()]);
    }
    let factor = largest / 127.0;
    (factor, row.iter().map(|x| ((x / factor).round().clamp(-127.0, 127.0) as i8) as u8).collect())
}

impl Store {
    /// The file for one model. Another model has another file: rows of two models cannot be compared.
    pub fn new(dir: &Path, model: &str, dims: usize) -> Store {
        Store { file: dir.join(format!("{}.rows", model)), dims }
    }

    #[cfg(test)]
    pub fn path(&self) -> &Path {
        &self.file
    }

    fn head(&self) -> Vec<u8> {
        let mut h = Vec::with_capacity(HEAD);
        h.extend_from_slice(SIGN);
        h.extend_from_slice(&(self.dims as u32).to_le_bytes());
        h.extend_from_slice(&(record_len(self.dims) as u32).to_le_bytes());
        h
    }

    /// Opens the file for the one copy that writes it: makes it when it is not there, checks its head, and cuts
    /// it back to the last text that is whole. Returns the writer and the texts that are whole in the file.
    pub fn writer(&self) -> Result<(Writer, BTreeSet<u64>), String> {
        if let Some(dir) = self.file.parent() {
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(|e| e.to_string())?;
        }
        let mut f = OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(&self.file).map_err(|e| e.to_string())?;
        let len = f.metadata().map_err(|e| e.to_string())?.len() as usize;
        let mut head = vec![0u8; HEAD];
        let known = len >= HEAD && f.read_exact(&mut head).is_ok() && head == self.head();
        if !known {
            // A new file, or a file of another make: it holds nothing that the model cannot work out again.
            f.set_len(0).map_err(|e| e.to_string())?;
            f.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
            f.write_all(&self.head()).map_err(|e| e.to_string())?;
            return Ok((Writer { f, dims: self.dims }, BTreeSet::new()));
        }
        let rec = record_len(self.dims);
        let mut whole: BTreeSet<u64> = BTreeSet::new();
        let mut good_end = HEAD;
        let mut at = HEAD;
        let mut buf = vec![0u8; 12];
        while at + rec <= len {
            f.seek(SeekFrom::Start(at as u64)).map_err(|e| e.to_string())?;
            f.read_exact(&mut buf).map_err(|e| e.to_string())?;
            at += rec;
            if u32::from_le_bytes(buf[8..12].try_into().unwrap()) == CLOSING {
                whole.insert(u64::from_le_bytes(buf[0..8].try_into().unwrap()));
                good_end = at;
            }
        }
        if good_end != len {
            f.set_len(good_end as u64).map_err(|e| e.to_string())?;
        }
        f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
        Ok((Writer { f, dims: self.dims }, whole))
    }

    /// Lays the file over memory for reading. None when there is no file yet.
    pub fn reader(&self) -> Result<Option<Reader>, String> {
        let f = match File::open(&self.file) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        let meta = f.metadata().map_err(|e| e.to_string())?;
        if (meta.len() as usize) < HEAD {
            return Ok(None);
        }
        // The file is only ever added to, or replaced as a whole under its name: what is laid over memory
        // here stays as it is for as long as this reader lives.
        let map = unsafe { Mmap::map(&f) }.map_err(|e| e.to_string())?;
        if map[..HEAD] != self.head()[..] {
            return Ok(None);
        }
        Ok(Some(Reader { map, dims: self.dims }))
    }

    /// What the file looks like now, to notice that it has grown or was replaced.
    #[cfg(test)]
    pub fn stamp(&self) -> String {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(&self.file).map(|m| format!("{}:{}:{}", m.ino(), m.len(), m.mtime_nsec())).unwrap_or_default()
    }

    /// Writes the file anew with only the texts that are to be kept, and puts it in place of the old one.
    /// Returns how many texts were taken out. The old file is gone from the folder when this returns.
    pub fn keep_only(&self, keep: &dyn Fn(u64) -> bool) -> Result<usize, String> {
        let Some(reader) = self.reader()? else { return Ok(0) };
        let rec = record_len(self.dims);
        let tmp = PathBuf::from(format!("{}.{}.tmp", self.file.display(), std::process::id()));
        let mut out = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp).map_err(|e| e.to_string())?;
        out.write_all(&self.head()).map_err(|e| e.to_string())?;
        let mut removed: BTreeSet<u64> = BTreeSet::new();
        let body = &reader.map[HEAD..];
        for record in body.chunks_exact(rec) {
            let number = u64::from_le_bytes(record[0..8].try_into().unwrap());
            if keep(number) {
                out.write_all(record).map_err(|e| e.to_string())?;
            } else {
                removed.insert(number);
            }
        }
        out.sync_all().map_err(|e| e.to_string())?;
        drop(out);
        drop(reader);
        std::fs::rename(&tmp, &self.file).map_err(|e| e.to_string())?;
        Ok(removed.len())
    }
}

pub struct Writer {
    f: File,
    dims: usize,
}

impl Writer {
    /// Adds a text with the rows of its passages, in one piece, closed by the record that says it is whole.
    pub fn add_text(&mut self, number: u64, rows: &[Vec<f32>]) -> Result<(), String> {
        let mut block: Vec<u8> = Vec::with_capacity((rows.len() + 1) * record_len(self.dims));
        for (n, row) in rows.iter().enumerate() {
            if row.len() != self.dims {
                return Err(format!("a row of {} numbers where {} are expected", row.len(), self.dims));
            }
            let (factor, small) = pack(row);
            block.extend_from_slice(&number.to_le_bytes());
            block.extend_from_slice(&(n as u32).to_le_bytes());
            block.extend_from_slice(&factor.to_le_bytes());
            block.extend_from_slice(&small);
        }
        block.extend_from_slice(&number.to_le_bytes());
        block.extend_from_slice(&CLOSING.to_le_bytes());
        block.extend_from_slice(&(rows.len() as f32).to_le_bytes());
        block.extend(std::iter::repeat(0u8).take(self.dims));
        self.f.write_all(&block).map_err(|e| e.to_string())
    }

    /// Makes sure what was added is on the disk.
    pub fn save(&mut self) -> Result<(), String> {
        self.f.sync_data().map_err(|e| e.to_string())
    }
}

pub struct Reader {
    map: Mmap,
    dims: usize,
}

/// One passage found by its meaning.
pub struct Near {
    pub alike: f32,
    pub text_number: u64,
    pub passage: u32,
}

impl Reader {
    /// Whether the file holds no row at all.
    pub fn is_empty(&self) -> bool {
        self.map.len() <= HEAD
    }

    /// The texts that have a row in the file, by the numbers they are known by.
    pub fn texts(&self) -> BTreeSet<u64> {
        self.map[HEAD..].chunks_exact(record_len(self.dims)).map(|record| u64::from_le_bytes(record[0..8].try_into().unwrap())).collect()
    }

    /// How many passages the file holds, and of how many texts.
    pub fn counts(&self) -> (usize, usize) {
        let rec = record_len(self.dims);
        let (mut passages, mut texts) = (0usize, 0usize);
        for record in self.map[HEAD..].chunks_exact(rec) {
            if u32::from_le_bytes(record[8..12].try_into().unwrap()) == CLOSING {
                texts += 1;
            } else {
                passages += 1;
            }
        }
        (passages, texts)
    }

    /// The passages whose rows lie closest to the row of a question, the closest first. `wanted` says which
    /// texts may be shown at all: the rows of any other text are passed over.
    pub fn nearest(&self, question: &[f32], most: usize, wanted: &dyn Fn(u64) -> bool) -> Vec<Near> {
        let rec = record_len(self.dims);
        let mut found: Vec<Near> = Vec::new();
        let mut current: Option<(u64, bool)> = None;
        for record in self.map[HEAD..].chunks_exact(rec) {
            let passage = u32::from_le_bytes(record[8..12].try_into().unwrap());
            if passage == CLOSING {
                continue;
            }
            let number = u64::from_le_bytes(record[0..8].try_into().unwrap());
            let ok = match current {
                Some((n, ok)) if n == number => ok,
                _ => {
                    let ok = wanted(number);
                    current = Some((number, ok));
                    ok
                }
            };
            if !ok {
                continue;
            }
            let factor = f32::from_le_bytes(record[12..16].try_into().unwrap());
            let mut sum = 0f32;
            for (q, v) in question.iter().zip(record[16..].iter()) {
                sum += q * (*v as i8) as f32;
            }
            found.push(Near { alike: sum * factor, text_number: number, passage });
        }
        found.sort_by(|a, b| b.alike.partial_cmp(&a.alike).unwrap_or(std::cmp::Ordering::Equal).then(a.text_number.cmp(&b.text_number)).then(a.passage.cmp(&b.passage)));
        found.truncate(most);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn fresh(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("work").join("tests").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn row(dims: usize, at: usize, more: usize) -> Vec<f32> {
        let mut r = vec![0.0f32; dims];
        r[at] = 0.8;
        r[more] = 0.6;
        r
    }

    #[test]
    fn rows_are_kept_found_again_cut_back_after_a_stop_and_taken_out_for_good() {
        let dir = fresh("unit-rows");
        let store = Store::new(&dir, "made-up", 8);
        assert!(store.reader().unwrap().is_none(), "no file yet");
        let (mut w, whole) = store.writer().unwrap();
        assert!(whole.is_empty());
        w.add_text(11, &[row(8, 0, 1), row(8, 2, 3)]).unwrap();
        w.add_text(22, &[row(8, 4, 5)]).unwrap();
        w.add_text(33, &[]).unwrap();
        w.save().unwrap();
        assert!(w.add_text(44, &[vec![1.0; 3]]).is_err(), "a row of another length is refused");
        drop(w);
        assert_eq!(std::fs::metadata(store.path()).unwrap().permissions().mode() & 0o777, 0o600);

        let r = store.reader().unwrap().unwrap();
        assert_eq!(r.counts(), (3, 3), "three passages of three texts, one of them a text without passages");
        let near = r.nearest(&row(8, 2, 3), 10, &|_| true);
        assert_eq!((near[0].text_number, near[0].passage), (11, 1), "the passage with the same row comes first");
        assert!((near[0].alike - 1.0).abs() < 0.02, "and is as alike as can be: {}", near[0].alike);
        assert!(near[1].alike.abs() < 0.02, "a passage with nothing in common is not alike at all: {}", near[1].alike);
        assert_eq!(r.nearest(&row(8, 2, 3), 10, &|n| n != 11).len(), 1, "the rows of a text that may not be shown are passed over");
        assert_eq!(r.nearest(&row(8, 2, 3), 1, &|_| true).len(), 1);
        drop(r);

        // The engine is stopped in the middle of writing a text: half a text is at the end of the file.
        let whole_len = std::fs::metadata(store.path()).unwrap().len();
        let mut f = OpenOptions::new().append(true).open(store.path()).unwrap();
        let mut half = Vec::new();
        half.extend_from_slice(&55u64.to_le_bytes());
        half.extend_from_slice(&0u32.to_le_bytes());
        half.extend_from_slice(&1.0f32.to_le_bytes());
        half.extend_from_slice(&[1u8; 8]);
        half.extend_from_slice(&55u64.to_le_bytes()); // and a record that is itself cut off
        f.write_all(&half).unwrap();
        drop(f);
        let (mut w, whole) = store.writer().unwrap();
        assert_eq!(whole.into_iter().collect::<Vec<_>>(), [11, 22, 33], "the half text is not counted as done");
        assert_eq!(std::fs::metadata(store.path()).unwrap().len(), whole_len, "and the file is cut back to the last whole text");
        w.add_text(55, &[row(8, 6, 7)]).unwrap();
        drop(w);
        assert_eq!(store.reader().unwrap().unwrap().counts(), (4, 4));

        // A text is taken out: the file is written anew without it, and nothing of it is left in the folder.
        let before = store.stamp();
        assert_eq!(store.keep_only(&|n| n != 11).unwrap(), 1);
        assert_ne!(store.stamp(), before, "a reader can see that the file was replaced");
        let r = store.reader().unwrap().unwrap();
        assert_eq!(r.counts(), (2, 3));
        assert!(r.nearest(&row(8, 2, 3), 10, &|_| true).iter().all(|n| n.text_number != 11));
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(names, ["made-up.rows"], "no other file is left behind");
        let (_, whole) = store.writer().unwrap();
        assert_eq!(whole.into_iter().collect::<Vec<_>>(), [22, 33, 55]);

        // A file of another make (other rows, or not this kind of file at all) is begun anew.
        let other = Store::new(&dir, "made-up", 4);
        assert!(other.reader().unwrap().is_none());
        let (_, whole) = other.writer().unwrap();
        assert!(whole.is_empty());
        assert_eq!(std::fs::metadata(other.path()).unwrap().len(), 16);
    }

    #[test]
    fn a_row_keeps_its_direction_when_it_is_packed_into_small_numbers() {
        let dims = 384;
        let mut a: Vec<f32> = (0..dims).map(|i| ((i * 37 % 101) as f32 - 50.0) / 600.0).collect();
        let length = a.iter().map(|x| x * x).sum::<f32>().sqrt();
        a.iter_mut().for_each(|x| *x /= length);
        let (factor, small) = pack(&a);
        let back: Vec<f32> = small.iter().map(|b| (*b as i8) as f32 * factor).collect();
        let alike: f32 = a.iter().zip(back.iter()).map(|(x, y)| x * y).sum();
        assert!(alike > 0.999, "packed and unpacked, the row points the same way: {}", alike);
        assert_eq!(pack(&vec![0.0; 4]), (0.0, vec![0u8; 4]));
    }
}
