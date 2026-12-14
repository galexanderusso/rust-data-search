// Rust Data Search: one local, read-only search engine across the user's Tresorit documents and Apple Mail.
// This file only starts the engine. See connector/README.md for what the engine does and never does.
mod ask;
mod check;
mod config;
mod explore;
mod intake;
mod lock;
mod log;
mod mail;
mod meaning;
mod measure;
mod pass;
mod progress;
mod power;
mod reader;
mod rpc;
mod tools;
mod tresorit;
mod vectors;
mod words;

use std::sync::Arc;

fn main() {
    if std::env::args().skip(1).any(|a| a == "--version") {
        println!("{}", config::VERSION);
        return;
    }
    // Measuring the model is started by hand, never by the Claude app. See measure.rs.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(at) = args.iter().position(|a| a == "--measure-model") {
        let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
        let Some(dir) = args.get(at + 1) else {
            eprintln!("usage: rust-data-search --measure-model <folder of the model> [--passages 240] [--batches 1,8,32] [--hold 0]");
            std::process::exit(2);
        };
        let passages = value("--passages").and_then(|v| v.parse().ok()).unwrap_or(240);
        let batches: Vec<usize> = value("--batches").unwrap_or_else(|| "1,8,32".to_string()).split(',').filter_map(|b| b.trim().parse().ok()).collect();
        let hold = value("--hold").and_then(|v| v.parse().ok()).unwrap_or(0);
        if let Err(why) = measure::run(std::path::Path::new(dir), passages, &batches, hold) {
            eprintln!("The measuring stopped: {}", why);
            std::process::exit(1);
        }
        return;
    }
    if let Some(at) = args.iter().position(|a| a == "--measure-scan") {
        let Some(dir) = args.get(at + 1) else {
            eprintln!("usage: rust-data-search --measure-scan <a folder for the file of made-up rows> [--rows 100000,300000,1000000] [--numbers 384]");
            std::process::exit(2);
        };
        let rows: Vec<usize> = args.iter().position(|a| a == "--rows").and_then(|i| args.get(i + 1)).cloned().unwrap_or_else(|| "100000,300000,1000000".to_string()).split(',').filter_map(|b| b.trim().parse().ok()).collect();
        let numbers = args.iter().position(|a| a == "--numbers").and_then(|i| args.get(i + 1)).and_then(|n| n.parse().ok()).unwrap_or(384);
        if let Err(why) = measure::scan(std::path::Path::new(dir), &rows, numbers) {
            eprintln!("The measuring stopped: {}", why);
            std::process::exit(1);
        }
        return;
    }
    if let Some(at) = args.iter().position(|a| a == "--alike") {
        let (Some(dir), Some(question)) = (args.get(at + 1), args.get(at + 2)) else {
            eprintln!("usage: rust-data-search --alike <folder of the model> <question> <text> [<text> ...]");
            std::process::exit(2);
        };
        if let Err(why) = measure::alike_by_hand(std::path::Path::new(dir), question, &args[at + 3..]) {
            eprintln!("The measuring stopped: {}", why);
            std::process::exit(1);
        }
        return;
    }
    let engine = Arc::new(tools::Engine::new(config::Config::from_env()));
    let watcher = {
        let engine = Arc::clone(&engine);
        std::thread::spawn(move || engine.watch_worker_lock())
    };
    let worker = {
        let engine = Arc::clone(&engine);
        std::thread::spawn(move || engine.work())
    };
    let answerer = {
        let engine = Arc::clone(&engine);
        std::thread::spawn(move || engine.answer_questions())
    };
    let box_reader = {
        let engine = Arc::clone(&engine);
        std::thread::spawn(move || engine.read_box())
    };
    rpc::serve(&engine);
    engine.close();
    let _ = watcher.join();
    let _ = worker.join();
    let _ = answerer.join();
    let _ = box_reader.join();
}
