// The conversation with the Claude app: one message per line on the standard input, one reply per line on the
// standard output (the Model Context Protocol over standard input and output). Nothing else is ever written to
// the standard output. There is no other way in or out of the engine: it opens no connection of any kind.
use crate::config::VERSION;
use crate::tools::{self, Engine};
use serde_json::{json, Value};
use std::io::{BufRead, Write};

/// The revisions of the protocol this engine knows, the newest first.
const PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// Answers one message. None for a notification, which gets no reply.
fn handle(engine: &Engine, msg: &Value) -> Option<Value> {
    let Some(obj) = msg.as_object() else {
        return Some(error(Value::Null, -32600, "Invalid request: a message must be an object"));
    };
    let id = obj.get("id").cloned();
    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        // A reply to something this engine never asked, or a message without a method.
        return match id {
            Some(id) if obj.contains_key("result") || obj.contains_key("error") => {
                let _ = id;
                None
            }
            Some(id) => Some(error(id, -32600, "Invalid request: no method")),
            None => None,
        };
    };
    let id = id?; // without an id it is a notification: nothing is answered
    let params = obj.get("params").cloned().unwrap_or(Value::Null);
    Some(match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or("");
            let version = if PROTOCOLS.contains(&asked) { asked } else { PROTOCOLS[0] };
            result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "rust-data-search", "title": "Rust Data Search", "version": VERSION },
                    "instructions": tools::INSTRUCTIONS
                }),
            )
        }
        "ping" => result(id, json!({})),
        "tools/list" => result(id, json!({ "tools": tools::tool_list() })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let empty = json!({});
            let args = params.get("arguments").filter(|a| a.is_object()).unwrap_or(&empty);
            match engine.call(name, args) {
                Some(reply) => result(id, json!({ "content": [{ "type": "text", "text": reply.text }], "isError": reply.is_error })),
                None => error(id, -32602, &format!("Unknown tool: {}", name)),
            }
        }
        _ => error(id, -32601, &format!("Method not found: {}", method)),
    })
}

/// Reads messages until the Claude app closes the input, which is how it tells the engine to stop.
pub fn serve(engine: &Engine) {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(line) {
            Err(_) => Some(error(Value::Null, -32700, "Parse error: the line is not a message")),
            Ok(Value::Array(items)) => {
                if items.is_empty() {
                    Some(error(Value::Null, -32600, "Invalid request: an empty list"))
                } else {
                    let replies: Vec<Value> = items.iter().filter_map(|m| handle(engine, m)).collect();
                    if replies.is_empty() {
                        None
                    } else {
                        Some(Value::Array(replies))
                    }
                }
            }
            Ok(msg) => handle(engine, &msg),
        };
        if let Some(reply) = reply {
            let mut out = stdout.lock();
            if writeln!(out, "{}", reply).is_err() || out.flush().is_err() {
                break; // the Claude app is gone
            }
        }
    }
}
