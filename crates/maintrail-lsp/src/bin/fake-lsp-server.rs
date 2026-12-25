//! A scripted stdio language server for tests: answers `initialize`,
//! `textDocument/definition` and `textDocument/implementation` from a JSON
//! script, and can misbehave (hang, crash) on cue.
//!
//! Usage: `fake-lsp-server <script.json>`, or `fake-lsp-server --version`
//! (which fails when a file named `broken` sits next to the executable).
//! The script:
//!
//! ```json
//! {
//!   "progress": true,
//!   "definitions": { "src/main.rs:0:12": [{ "path": "src/main.rs", "line": 3, "character": 3 }] },
//!   "implementations": { "src/main.rs:1:7": [ ... ] },
//!   "hangDefinitions": false,
//!   "crashAfterDefinitions": 2,
//!   "record": "C:/tmp/received.json",
//!   "recordOpened": "C:/tmp/opened.txt",
//!   "loadOnOpen": 300
//! }
//! ```
//!
//! Keys are `path:line:character` (0-based) of the request position,
//! `path` relative to the workspace root. Location paths are relative to
//! the root too (`../elsewhere.rs` lands outside it). A key with no entry
//! answers `null`. `record` names a file the `initialize` params are
//! written to; `recordOpened` one that gets a `path languageId` line per
//! opened document. With `loadOnOpen` (ms), the first opened document
//! starts a project load (progress begin, then end that much later), and
//! definitions asked during it answer `null`, as tsserver's do.

use lsp_types::Url;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

fn main() {
    let script_path = std::env::args()
        .nth(1)
        .expect("usage: fake-lsp-server <script.json>");
    if script_path == "--version" {
        // A `broken` file next to the executable makes it fail like a rustup
        // proxy whose component is not installed.
        let exe = std::env::current_exe().unwrap();
        if exe.with_file_name("record-probe").exists() {
            std::fs::write(exe.with_file_name("probed"), "").unwrap();
        }
        if exe.with_file_name("broken").exists() {
            eprintln!("error: Unknown binary in official toolchain");
            std::process::exit(1);
        }
        println!("fake-lsp-server 1.0");
        return;
    }
    let script: Value =
        serde_json::from_str(&std::fs::read_to_string(script_path).expect("readable script"))
            .expect("JSON script");
    if let Some(path) = script["recordStart"].as_str() {
        std::fs::write(path, "").unwrap();
    }
    let mut input = BufReader::new(std::io::stdin().lock());
    // Not locked for good: the loading thread writes too.
    let mut out = std::io::stdout();
    let mut loaded_at: Option<std::time::Instant> = None;
    let mut root = PathBuf::new();
    let mut definitions = 0usize;
    let mut type_definitions = 0usize;

    while let Some(msg) = read_message(&mut input) {
        let method = msg["method"].as_str().unwrap_or_default();
        let id = msg.get("id").cloned();
        if let Some(record) = script["recordMethods"].as_str()
            && !method.is_empty()
        {
            append_line(record, method);
        }
        if let Some(record) = script["recordRequests"].as_str()
            && method.starts_with("textDocument/")
            && method != "textDocument/didOpen"
            && method != "textDocument/didClose"
        {
            let key = position_key(&root, &msg["params"]);
            append_line(record, &format!("{method} {key}"));
        }
        match method {
            "workspace/didChangeConfiguration" => {
                if let Some(path) = script["recordSettings"].as_str() {
                    std::fs::write(path, msg["params"]["settings"].to_string()).unwrap();
                }
            }
            "initialize" => {
                root = msg["params"]["rootUri"]
                    .as_str()
                    .and_then(|u| Url::parse(u).ok())
                    .and_then(|u| u.to_file_path().ok())
                    .unwrap_or_default();
                if let Some(record) = script["record"].as_str() {
                    std::fs::write(record, msg["params"].to_string()).unwrap();
                }
                if let Some(err) = script["initializeError"].as_str() {
                    send(
                        &mut out,
                        json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "error": { "code": -32000, "message": err }
                        }),
                    );
                    continue;
                }
                reply(
                    &mut out,
                    id,
                    json!({
                        "capabilities": {
                            "definitionProvider": true,
                            "implementationProvider": true,
                            "typeDefinitionProvider": true,
                            "hoverProvider": true
                        }
                    }),
                );
            }
            "initialized" if script["progress"].as_bool() == Some(true) => {
                for value in [
                    json!({ "kind": "begin", "title": "Indexing", "percentage": 0 }),
                    json!({ "kind": "report", "percentage": 50 }),
                    json!({ "kind": "end" }),
                ] {
                    notify(
                        &mut out,
                        "$/progress",
                        json!({ "token": "fake/indexing", "value": value }),
                    );
                }
            }
            "textDocument/definition"
            | "textDocument/implementation"
            | "textDocument/typeDefinition" => {
                let is_definition = method == "textDocument/definition";
                let is_type_definition = method == "textDocument/typeDefinition";
                if is_definition {
                    definitions += 1;
                    if script["crashAfterDefinitions"].as_u64() == Some(definitions as u64 - 1) {
                        std::process::exit(3);
                    }
                    if script["hangDefinitions"].as_bool() == Some(true) {
                        continue;
                    }
                }
                if is_type_definition {
                    type_definitions += 1;
                    if script["crashAfterTypeDefinitions"].as_u64()
                        == Some(type_definitions as u64 - 1)
                    {
                        std::process::exit(3);
                    }
                    if script["hangTypeDefinitions"].as_bool() == Some(true) {
                        continue;
                    }
                }
                let table = if is_definition {
                    "definitions"
                } else if is_type_definition {
                    "typeDefinitions"
                } else {
                    "implementations"
                };
                let key = position_key(&root, &msg["params"]);
                let loading = loaded_at.is_some_and(|t| std::time::Instant::now() < t);
                let answer = match script[table].get(&key) {
                    _ if loading => Value::Null,
                    Some(Value::Array(locs)) => {
                        Value::Array(locs.iter().map(|l| location(&root, l)).collect())
                    }
                    _ => Value::Null,
                };
                reply(&mut out, id, answer);
            }
            "textDocument/hover" => {
                if script["crashOnHover"].as_bool() == Some(true) {
                    std::process::exit(3);
                }
                let key = position_key(&root, &msg["params"]);
                let loading = loaded_at.is_some_and(|t| std::time::Instant::now() < t);
                let answer = match script["hovers"].get(&key) {
                    _ if loading => Value::Null,
                    Some(Value::String(s)) => json!({
                        "contents": { "kind": "markdown", "value": s }
                    }),
                    Some(other) => other.clone(),
                    None => Value::Null,
                };
                reply(&mut out, id, answer);
            }
            "textDocument/didOpen" => {
                if let Some(ms) = script["loadOnOpen"].as_u64()
                    && loaded_at.is_none()
                {
                    let load = std::time::Duration::from_millis(ms);
                    loaded_at = Some(std::time::Instant::now() + load);
                    let progress = |value| json!({ "token": "fake/load", "value": value });
                    notify(
                        &mut out,
                        "$/progress",
                        progress(json!({ "kind": "begin", "title": "Loading" })),
                    );
                    std::thread::spawn(move || {
                        std::thread::sleep(load);
                        notify(
                            &mut std::io::stdout(),
                            "$/progress",
                            progress(json!({ "kind": "end" })),
                        );
                    });
                }
                if let Some(record) = script["recordOpened"].as_str() {
                    let doc = &msg["params"]["textDocument"];
                    let key = position_key(&root, &json!({ "textDocument": doc, "position": {} }));
                    let path = key.split(':').next().unwrap_or_default().to_string();
                    let language_id = doc["languageId"].as_str().unwrap_or_default();
                    let line = format!(
                        "{path} {language_id}
"
                    );
                    let mut file = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(record)
                        .unwrap();
                    file.write_all(line.as_bytes()).unwrap();
                }
            }
            "shutdown" => reply(&mut out, id, Value::Null),
            "exit" => std::process::exit(0),
            _ if id.is_some() && msg.get("method").is_some() => reply(&mut out, id, Value::Null),
            _ => {}
        }
    }
}

/// `path:line:character` of a text-document position request.
fn position_key(root: &std::path::Path, params: &Value) -> String {
    let path = params["textDocument"]["uri"]
        .as_str()
        .and_then(|u| Url::parse(u).ok())
        .and_then(|u| u.to_file_path().ok())
        .unwrap_or_default();
    let rel = path.strip_prefix(root).unwrap_or(&path);
    let rel = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    let pos = &params["position"];
    format!("{rel}:{}:{}", pos["line"], pos["character"])
}

fn location(root: &std::path::Path, loc: &Value) -> Value {
    let path = root.join(loc["path"].as_str().unwrap());
    let pos = json!({ "line": loc["line"], "character": loc["character"] });
    json!({
        "uri": Url::from_file_path(path).unwrap().to_string(),
        "range": { "start": pos, "end": pos }
    })
}

fn read_message(input: &mut impl BufRead) -> Option<Value> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(n) = line.strip_prefix("Content-Length:") {
            length = n.trim().parse().ok();
        }
    }
    let mut body = vec![0; length?];
    input.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

fn send(out: &mut impl Write, msg: Value) {
    let body = msg.to_string();
    write!(out, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    out.flush().unwrap();
}

fn reply(out: &mut impl Write, id: Option<Value>, result: Value) {
    send(out, json!({ "jsonrpc": "2.0", "id": id, "result": result }));
}

fn append_line(path: &str, line: &str) {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    writeln!(file, "{line}").unwrap();
}

fn notify(out: &mut impl Write, method: &str, params: Value) {
    send(
        out,
        json!({ "jsonrpc": "2.0", "method": method, "params": params }),
    );
}
