//! `nihilo mcp`: the commands as tools of the Model Context Protocol, over
//! standard input and output, one JSON message per line.
//!
//! Two generations of the protocol are served. Since 2026-07-28 every request
//! names its version and nothing is remembered between requests; clients older
//! than that open with `initialize`.

use crate::{Command, Context, Effect, Outcome};
use nihilo_ir::base64;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const MODERN: &str = "2026-07-28";
/// Newest first.
const LEGACY: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "Nihilo turns a text project into a working device: circuit, board, enclosure and \
firmware, simulated together and written out for the factory. Read `explain` with what=\"workflow\" first, then \
what=\"language\". Start an empty directory with `init`, bring parts in with `add`, edit hw/main.nhl and fw/*.c, and \
run `check` after every edit. Several devices with cables, joints and motors between them are a machine, a project of its \
own with [machine] in its nihilo.toml: `check`, `sim`, `fab` and `view` take it as a whole.";

const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;
const INTERNAL_ERROR: i32 = -32603;
const UNSUPPORTED_VERSION: i32 = -32022;

struct Error {
    code: i32,
    message: String,
    data: Value,
}

fn error(code: i32, message: impl Into<String>) -> Error {
    Error { code, message: message.into(), data: Value::Null }
}

#[derive(Clone, Copy, PartialEq)]
enum Era {
    Modern,
    Legacy,
}

struct Server {
    dir: PathBuf,
    out: Mutex<Box<dyn Write + Send>>,
    /// Tool calls under way, by request id.
    running: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// Calls that edit source files take turns.
    source: Mutex<()>,
    /// Their threads, but for those that had ended when the last one began.
    calls: Mutex<Vec<JoinHandle<()>>>,
    /// An answer could not be written.
    gone: AtomicBool,
}

/// Between two looks whether the last calls are through.
const NAP: Duration = Duration::from_millis(20);

/// Whether nobody can read our answers any more. Where the system does not tell, the next answer does.
fn unread() -> bool {
    #[cfg(unix)]
    {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let out = std::io::stdout();
        let mut ends = [PollFd::new(&out, PollFlags::OUT)];
        let now = Timespec { tv_sec: 0, tv_nsec: 0 };
        poll(&mut ends, Some(&now)).is_ok() && ends[0].revents().intersects(PollFlags::ERR | PollFlags::HUP)
    }
    #[cfg(not(unix))]
    false
}

/// Serves until standard input ends and all is answered that was asked before.
pub fn serve(dir: PathBuf) {
    let server = Arc::new(Server {
        dir,
        out: Mutex::new(Box::new(std::io::stdout())),
        running: Mutex::default(),
        source: Mutex::default(),
        calls: Mutex::default(),
        gone: AtomicBool::new(false),
    });
    let mut initialized = false;
    for line in std::io::stdin().lock().split(b'\n') {
        let Ok(line) = line else { break };
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        match serde_json::from_slice::<Value>(&line) {
            // Version 2025-03-26 let clients send several at once. Each gets its own answer.
            Ok(Value::Array(batch)) if !batch.is_empty() => batch.into_iter().for_each(|m| server.receive(m, &mut initialized)),
            Ok(message) => server.receive(message, &mut initialized),
            Err(e) => server.reply(Value::Null, Err(error(PARSE_ERROR, format!("not a JSON message: {e}")))),
        }
    }
    let through = || server.calls.lock().unwrap().iter().all(JoinHandle::is_finished);
    while !through() && !server.gone.load(Ordering::Relaxed) && !unread() {
        std::thread::sleep(NAP);
    }
    // What still runs runs for nobody. Simulations notice when their input ends with ours.
    for cancel in server.running.lock().unwrap().values() {
        cancel.store(true, Ordering::Relaxed);
    }
}

impl Server {
    fn receive(self: &Arc<Self>, message: Value, initialized: &mut bool) {
        let id = message.get("id").cloned();
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            // Answers to us would be answers to questions we never ask.
            if id.is_none() || !(message.get("result").is_some() || message.get("error").is_some()) {
                self.reply(id.unwrap_or_default(), Err(error(INVALID_REQUEST, "a message needs a `method`")));
            }
            return;
        };
        let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
        let Some(id) = id else {
            if method == "notifications/cancelled"
                && let Some(cancel) = self.running.lock().unwrap().get(&params["requestId"].to_string())
            {
                cancel.store(true, Ordering::Relaxed);
            }
            return;
        };
        if !(id.is_string() || id.is_number()) {
            return self.reply(Value::Null, Err(error(INVALID_REQUEST, "`id` must be a string or a number")));
        }

        if method == "initialize" {
            *initialized = true;
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            let version = LEGACY.iter().find(|v| **v == asked).unwrap_or(&LEGACY[0]);
            let result = json!({
                "protocolVersion": version,
                "capabilities": { "tools": {} },
                "serverInfo": identity(),
                "instructions": INSTRUCTIONS,
            });
            return self.reply(id, Ok(result));
        }
        let era = match era(&params, *initialized) {
            Ok(e) => e,
            Err(e) => return self.reply(id, Err(e)),
        };
        match method {
            "server/discover" => {
                let versions: Vec<&str> = std::iter::once(MODERN).chain(LEGACY.iter().copied()).collect();
                let result = json!({
                    "supportedVersions": versions,
                    "capabilities": { "tools": {} },
                    "instructions": INSTRUCTIONS,
                });
                self.reply(id, Ok(cacheable(finish(result, era), era)));
            }
            "ping" => self.reply(id, Ok(finish(json!({}), era))),
            "tools/list" => self.reply(id, Ok(cacheable(finish(json!({ "tools": tools() }), era), era))),
            "tools/call" => self.call(id, params, era),
            _ => self.reply(id, Err(error(METHOD_NOT_FOUND, format!("unknown method: {method}")))),
        }
    }

    /// Runs a command in its own thread, so that others can be started, asked
    /// about or cancelled meanwhile.
    fn call(self: &Arc<Self>, id: Value, params: Value, era: Era) {
        let name = params["name"].as_str().unwrap_or_default().to_string();
        let mut args = match params.get("arguments") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(m)) => m.clone(),
            Some(_) => return self.reply(id, Err(error(INVALID_PARAMS, "`arguments` must be an object"))),
        };
        let wrong = |e: String| {
            let content = json!([{ "type": "text", "text": format!("wrong arguments for `{name}`: {e}") }]);
            finish(json!({ "content": content, "isError": true }), era)
        };
        // Not arguments of the command itself, as on the command line.
        let dir = match args.remove("dir") {
            None | Some(Value::Null) => self.dir.clone(),
            Some(Value::String(d)) => self.dir.join(d),
            Some(other) => return self.reply(id, Ok(wrong(format!("`dir` is a path, not {other}")))),
        };
        let as_json = args.remove("json").is_some_and(|v| v == true);
        let command = match Command::parse(&name, args.into()) {
            None => return self.reply(id, Err(error(INVALID_PARAMS, format!("Unknown tool: {name}")))),
            Some(Err(e)) => return self.reply(id, Ok(wrong(e.to_string()))),
            Some(Ok(c)) => c,
        };
        let token = params["_meta"].get("progressToken").cloned();
        let cancel = Arc::new(AtomicBool::new(false));
        let key = id.to_string();
        match self.running.lock().unwrap().entry(key.clone()) {
            // Nobody could tell the answers apart, nor which of them to cancel.
            Entry::Occupied(_) => return self.reply(id, Err(error(INVALID_REQUEST, "a request with this `id` is still running"))),
            Entry::Vacant(free) => free.insert(cancel.clone()),
        };

        let server = Arc::clone(self);
        let (asked, listed) = (id.clone(), key.clone());
        let started = std::thread::Builder::new().spawn(move || {
            let mut told = (0u64, None::<Instant>);
            let mut progress = |what: &str| {
                let Some(token) = &token else { return };
                let recent = told.1.is_some_and(|t| t.elapsed() < Duration::from_millis(200));
                if !recent && !cancel.load(Ordering::Relaxed) {
                    told = (told.0 + 1, Some(Instant::now()));
                    let params = json!({ "progressToken": token, "progress": told.0, "message": what });
                    server.send(&json!({ "jsonrpc": "2.0", "method": "notifications/progress", "params": params }));
                }
            };
            let edits = Command::all().iter().any(|(n, effect, _)| *n == name && *effect == Effect::Source);
            let turn = edits.then(|| server.source.lock().unwrap());
            let mut ctx = Context { dir, progress: &mut progress, cancel: cancel.clone() };
            // A bug in one command must not take the server down with it.
            let run = std::panic::AssertUnwindSafe(|| command.run(&mut ctx));
            let result = std::panic::catch_unwind(run).map_or_else(
                |_| json!({ "content": [{ "type": "text", "text": "nihilo itself failed; its log is on standard error" }], "isError": true }),
                |outcome| tool_result(&outcome, &name, as_json),
            );
            drop(turn);
            server.running.lock().unwrap().remove(&key);
            if !cancel.load(Ordering::Relaxed) {
                server.reply(id, Ok(finish(result, era)));
            }
        });
        match started {
            Ok(call) => {
                let mut calls = self.calls.lock().unwrap();
                calls.retain(|c| !c.is_finished());
                calls.push(call);
            }
            Err(e) => {
                self.running.lock().unwrap().remove(&listed);
                self.reply(asked, Err(error(INTERNAL_ERROR, format!("too much is running at once: {e}"))));
            }
        }
    }

    fn reply(&self, id: Value, result: Result<Value, Error>) {
        self.send(&match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(e) => {
                let mut error = json!({ "code": e.code, "message": e.message });
                if !e.data.is_null() {
                    error["data"] = e.data;
                }
                json!({ "jsonrpc": "2.0", "id": id, "error": error })
            }
        });
    }

    fn send(&self, message: &Value) {
        let mut out = self.out.lock().unwrap();
        // If nobody reads any more, the input ends soon as well, and then nothing is waited for.
        if writeln!(out, "{message}").and_then(|()| out.flush()).is_err() {
            self.gone.store(true, Ordering::Relaxed);
        }
    }
}

/// Which rules a request is to be answered by.
fn era(params: &Value, initialized: bool) -> Result<Era, Error> {
    let meta = &params["_meta"];
    match meta["io.modelcontextprotocol/protocolVersion"].as_str() {
        Some(MODERN) if !meta["io.modelcontextprotocol/clientCapabilities"].is_object() => {
            Err(error(INVALID_PARAMS, "`_meta` lacks io.modelcontextprotocol/clientCapabilities"))
        }
        Some(MODERN) => Ok(Era::Modern),
        Some(v) if LEGACY.contains(&v) => Ok(Era::Legacy),
        Some(v) => {
            let supported: Vec<&str> = std::iter::once(MODERN).chain(LEGACY.iter().copied()).collect();
            let data = json!({ "supported": supported, "requested": v });
            Err(Error { data, ..error(UNSUPPORTED_VERSION, "Unsupported protocol version") })
        }
        None if initialized => Ok(Era::Legacy),
        None => Err(error(INVALID_PARAMS, "`_meta` lacks io.modelcontextprotocol/protocolVersion; older clients begin with `initialize`")),
    }
}

fn identity() -> Value {
    json!({ "name": "nihilo", "title": "Nihilo", "version": env!("CARGO_PKG_VERSION") })
}

/// Adds what every modern result carries.
fn finish(mut result: Value, era: Era) -> Value {
    if era == Era::Modern {
        result["resultType"] = "complete".into();
        result["_meta"] = json!({ "io.modelcontextprotocol/serverInfo": identity() });
    }
    result
}

/// For answers that only change with the program.
fn cacheable(mut result: Value, era: Era) -> Value {
    if era == Era::Modern {
        result["ttlMs"] = 3_600_000.into();
        result["cacheScope"] = "public".into();
    }
    result
}

fn tool_result(o: &Outcome, name: &str, as_json: bool) -> Value {
    let with_images = |text: String| {
        let images = o.images.iter().map(|(_, png)| json!({ "type": "image", "data": base64::encode(png), "mimeType": "image/png" }));
        std::iter::once(json!({ "type": "text", "text": text })).chain(images).collect::<Vec<_>>()
    };
    if as_json {
        let v = o.json(name);
        return json!({ "content": with_images(v.to_string()), "structuredContent": v, "isError": !o.ok() });
    }
    let mut text = o.render();
    if text.is_empty() {
        text = "ok\n".into();
    }
    json!({ "content": with_images(text), "isError": !o.ok() })
}

fn tools() -> Vec<Value> {
    use clap::Subcommand as _;
    let cli = Command::augment_subcommands(clap::Command::new("nihilo"));
    let about = |name: &str| cli.find_subcommand(name).and_then(|c| c.get_about()).map(ToString::to_string);
    let tool = |(name, effect, schema): (&str, Effect, schemars::Schema)| {
        let mut schema = Value::from(schema);
        let s = schema.as_object_mut().expect("arguments are a struct");
        s.remove("$schema");
        s.remove("title");
        let properties = s.entry("properties").or_insert_with(|| json!({}));
        properties["dir"] = json!({
            "type": "string",
            "description": "Project directory, or any below it; the one the server was started in by default",
        });
        properties["json"] = json!({
            "type": "boolean",
            "default": false,
            "description": "Return everything as one JSON object instead of text",
        });
        json!({
            "name": name,
            "description": about(name),
            "inputSchema": schema,
            "annotations": {
                "readOnlyHint": effect == Effect::None,
                "destructiveHint": false,
                "idempotentHint": effect != Effect::Source,
                "openWorldHint": false,
            },
        })
    };
    Command::all().into_iter().map(tool).collect()
}
