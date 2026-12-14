// Suite 2: the meaning model. The model is loaded from a folder on this computer and checked by its
// fingerprints before use. The first test needs no model. The others need the files of a real model, which
// are not part of the project (449 MB and 1.13 GB): each looks for them in a folder that bears the model's
// name, in work/model or in the folder named in DATASEARCH_TEST_MODELS_DIR, and says so plainly when they are
// not there.
use std::path::{Path, PathBuf};
use std::process::Command;

fn program() -> PathBuf {
    match std::env::var("DATASEARCH_TEST_PROGRAM") {
        Ok(p) if !p.trim().is_empty() => PathBuf::from(p),
        _ => PathBuf::from(env!("CARGO_BIN_EXE_rust-data-search")),
    }
}

fn project() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The home folder given to the measuring is under work/ and no other (as `under_work` in tests/common).
fn under_work(home: &Path) {
    let work = std::fs::canonicalize(project().join("work")).unwrap_or_else(|_| project().join("work"));
    let real = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    assert!(real.starts_with(&work), "the measuring is started with the home folder {}, which is not under {}", real.display(), work.display());
}

fn scratch(name: &str) -> PathBuf {
    let dir = project().join("work").join("tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("home")).unwrap();
    std::fs::canonicalize(&dir).unwrap()
}

fn real_model(name: &str) -> Option<PathBuf> {
    let models = match std::env::var("DATASEARCH_TEST_MODELS_DIR") {
        Ok(p) if !p.trim().is_empty() => PathBuf::from(p),
        _ => project().join("work").join("model"),
    };
    let dir = models.join(name);
    dir.join("model.safetensors").exists().then_some(dir)
}

/// Runs the measuring on a model folder: (exit code, what it printed, what it complained of).
fn measure(home: &Path, model: &Path, more: &[&str]) -> (i32, String, String) {
    under_work(home);
    let out = Command::new(program()).arg("--measure-model").arg(model).args(more).env_clear().env("HOME", home).env("DATASEARCH_HOME_DIR", home).output().unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
}

#[test]
fn a_model_file_with_another_fingerprint_is_refused() {
    let dir = scratch("model-refused");
    let model = dir.join("model");
    std::fs::create_dir_all(&model).unwrap();
    // No files at all.
    let (code, _, err) = measure(&dir.join("home"), &model, &[]);
    assert_eq!(code, 1);
    assert!(err.contains("config.json") && err.contains("cannot be read"), "{}", err);
    // Files of the right names with other contents.
    for name in ["config.json", "tokenizer.json", "model.safetensors"] {
        std::fs::write(model.join(name), "{}").unwrap();
    }
    let (code, out, err) = measure(&dir.join("home"), &model, &[]);
    assert_eq!(code, 1);
    assert!(err.contains("is not the one expected") && err.contains("The model is not used"), "{}", err);
    assert!(!out.contains("passages per second"), "nothing is measured with a model that was refused");
    assert!(!dir.join("home").join("RustDataSearch").exists(), "measuring makes no folder and writes no file");
}

// The second model the engine knows. It is built otherwise inside than the first, and is opened by another
// part of the library.
#[test]
fn the_second_model_reads_text_in_three_languages() {
    let Some(real) = real_model("multilingual-e5-base") else {
        eprintln!("LEFT OUT: the files of the model multilingual-e5-base are not on this computer (looked in work/model/multilingual-e5-base). The test of that model did not run.");
        return;
    };
    let dir = scratch("model-real-second");
    let (code, out, err) = measure(&dir.join("home"), &real, &["--passages", "9", "--batches", "3"]);
    assert_eq!(code, 0, "{}\n{}", out, err);
    assert!(out.contains("Model: multilingual-e5-base (768 numbers per passage). Its three files are the expected ones"), "{}", out);
    assert!(out.contains("9 passages in") && out.contains("passages per second"), "{}", out);
    let line = out.lines().find(|l| l.starts_with("A first question in English")).expect("the line of the first question");
    let scores: Vec<f32> = line.rsplit("): ").next().unwrap().split_whitespace().map(|s| s.parse().unwrap()).collect();
    assert!(scores.len() == 4 && scores[1..].iter().all(|s| *s < scores[0]), "the Portuguese answer comes first for the English question: {:?}", scores);
    // The files of one model in a folder that bears the name of the other: refused.
    let other = dir.join("multilingual-e5-small");
    std::fs::create_dir_all(&other).unwrap();
    for name in ["config.json", "tokenizer.json", "model.safetensors"] {
        std::os::unix::fs::symlink(real.join(name), other.join(name)).unwrap();
    }
    let (code, _, err) = measure(&dir.join("home"), &other, &[]);
    assert_eq!(code, 1);
    assert!(err.contains("is not the one expected"), "{}", err);
    assert!(!dir.join("home").join("RustDataSearch").exists());
}

#[test]
fn the_real_model_reads_text_in_three_languages() {
    let Some(real) = real_model("multilingual-e5-small") else {
        eprintln!("LEFT OUT: the files of the model multilingual-e5-small are not on this computer (looked in work/model/multilingual-e5-small). The test of that model did not run.");
        return;
    };
    let dir = scratch("model-real");
    let (code, out, err) = measure(&dir.join("home"), &real, &["--passages", "9", "--batches", "3"]);
    assert_eq!(code, 0, "{}\n{}", out, err);
    assert!(out.contains("Its three files are the expected ones"), "{}", out);
    assert!(out.contains("9 passages in") && out.contains("passages per second"), "{}", out);
    // An English question against four sentences, of which the first, in Portuguese, is the answer.
    let line = out.lines().find(|l| l.starts_with("A first question in English")).expect("the line of the first question");
    let scores: Vec<f32> = line.rsplit("): ").next().unwrap().split_whitespace().map(|s| s.parse().unwrap()).collect();
    assert_eq!(scores.len(), 4);
    assert!(scores[1..].iter().all(|s| *s < scores[0]), "the Portuguese answer comes first for the English question: {:?}", scores);
    assert!(scores.iter().all(|s| *s > -1.01 && *s < 1.01));

    // The real files with one sign changed in the smallest of them: refused, and the file is named.
    let changed = dir.join("changed");
    std::fs::create_dir_all(&changed).unwrap();
    for name in ["tokenizer.json", "model.safetensors"] {
        std::os::unix::fs::symlink(real.join(name), changed.join(name)).unwrap();
    }
    std::fs::write(changed.join("config.json"), std::fs::read_to_string(real.join("config.json")).unwrap() + " ").unwrap();
    let (code, _, err) = measure(&dir.join("home"), &changed, &[]);
    assert_eq!(code, 1);
    assert!(err.contains("config.json is not the one expected"), "{}", err);
    assert!(!dir.join("home").join("RustDataSearch").exists());
}
