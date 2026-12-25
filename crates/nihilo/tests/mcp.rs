//! The server as clients of both protocol generations meet it.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Client {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
    dir: PathBuf,
}

impl Client {
    fn new(name: &str) -> Client {
        let dir = std::env::temp_dir().join(format!("nihilo-mcp-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_nihilo"))
            .arg("mcp")
            .current_dir(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take();
        let output = BufReader::new(child.stdout.take().unwrap());
        Client { child, input, output, dir }
    }
    fn send(&mut self, line: &str) {
        writeln!(self.input.as_mut().unwrap(), "{line}").unwrap();
    }
    fn receive(&mut self) -> Value {
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"))
    }
    fn ask(&mut self, id: u32, method: &str, params: Value) -> Value {
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string());
        let answer = self.receive();
        assert_eq!(answer["id"], id, "{answer}");
        answer
    }
    /// A tool call as clients since 2026-07-28 make it.
    fn call(&mut self, id: u32, tool: &str, arguments: Value) -> Value {
        self.ask(id, "tools/call", modern(json!({ "name": tool, "arguments": arguments })))["result"].clone()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // Closing the input is how a client says goodbye.
        self.input = None;
        assert!(self.child.wait().unwrap().success());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn modern(mut params: Value) -> Value {
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    params
}

#[test]
fn a_modern_client_builds_a_device() {
    let mut c = Client::new("modern");
    let about = c.ask(1, "server/discover", modern(json!({})));
    assert_eq!(about["result"]["supportedVersions"][0], "2026-07-28");
    assert_eq!(about["result"]["resultType"], "complete");

    let list = c.ask(2, "tools/list", modern(json!({})));
    let tools = list["result"]["tools"].as_array().unwrap();
    for t in tools {
        assert!(t["description"].as_str().is_some_and(|d| d.len() > 20), "{t}");
        assert_eq!(t["inputSchema"]["type"], "object");
        assert_eq!(t["inputSchema"]["properties"]["dir"]["type"], "string");
    }
    assert!(tools.iter().any(|t| t["name"] == "check"));

    let refused = c.call(3, "check", json!({}));
    assert_eq!(refused["isError"], true, "there is no project yet");
    assert_eq!(c.call(4, "init", json!({ "name": "gadget" }))["isError"], false);
    assert_eq!(c.call(5, "add", json!({ "packages": ["sensor/sht40"], "name": "env" }))["isError"], false);
    let checked = c.call(6, "check", json!({ "netlist": true, "json": true }));
    let result = &checked["structuredContent"];
    assert_eq!(result["ok"], true, "{result:#}");
    assert!(result["result"]["netlist"]["parts"].as_array().unwrap().iter().any(|p| p["path"] == "env"));
    // The same as text, for clients that know nothing else.
    let text: Value = serde_json::from_str(checked["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(&text, result);
}

#[test]
fn no_call_lands_in_another_project() {
    let mut c = Client::new("directories");
    assert_eq!(c.call(1, "init", json!({ "path": "one" }))["isError"], false);
    assert_eq!(c.call(2, "check", json!({ "dir": "one/hw" }))["isError"], false);
    for dir in [json!("one/../two"), json!("one/typo"), json!(["one"]), json!(2)] {
        let answer = c.call(3, "check", json!({ "dir": dir }));
        assert_eq!(answer["isError"], true, "{dir}: {answer}");
    }
}

/// A machine is checked, played and given up like a device.
#[test]
fn a_machine_of_two_devices() {
    let mut c = Client::new("machine");
    let lever = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lever");
    for file in
        ["nihilo.toml", "hub/nihilo.toml", "hub/hw/main.nhl", "hub/fw/main.c", "tip/nihilo.toml", "tip/hw/main.nhl", "tip/fw/main.c"]
    {
        std::fs::create_dir_all(c.dir.join(file).parent().unwrap()).unwrap();
        std::fs::copy(lever.join(file), c.dir.join(file)).unwrap();
    }
    let source = std::fs::read_to_string(lever.join("hw/main.nhl")).unwrap();
    std::fs::create_dir_all(c.dir.join("hw")).unwrap();
    std::fs::write(c.dir.join("hw/main.nhl"), source + "\nscenario patient for 3600s { expect rest by 3500s }\n").unwrap();
    let checked = c.call(1, "check", json!({ "json": true }));
    assert_eq!(checked["structuredContent"]["ok"], true, "{checked}");
    let played = c.call(2, "sim", json!({ "scenarios": ["falls"], "json": true }));
    let run = &played["structuredContent"]["result"]["runs"][0];
    assert_eq!((&run["passed"], &run["joints"][0]["joint"]), (&json!(true), &json!("pivot")), "{played}");

    // An hour that nobody waits for: it tells how far it is, and ends soon after it is given up.
    let mut params = modern(json!({ "name": "sim", "arguments": { "scenarios": ["patient"] } }));
    params["_meta"]["progressToken"] = json!("p");
    c.send(&json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": params }).to_string());
    let told =
        std::iter::repeat_with(|| c.receive()).find(|m| m["params"]["message"].as_str().is_none_or(|m| m.starts_with("patient "))).unwrap();
    assert!(told["params"]["message"].as_str().is_some_and(|m| m.ends_with(" of 3600.0 s")), "{told}");
    c.send(&json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 3 } }).to_string());
    let since = std::time::Instant::now();
    // Its number is free as soon as nothing runs any more.
    while c.ask(3, "tools/call", modern(json!({ "name": "explain", "arguments": { "what": "J020" } })))["error"]["code"] == -32600 {
        assert!(since.elapsed().as_secs() < 30, "it goes on");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// With two answers to one question nobody knows which is which, nor what a cancellation
/// means.
#[test]
fn a_number_is_used_once_at_a_time() {
    let mut c = Client::new("twice");
    assert_eq!(c.call(1, "init", json!({ "name": "gadget" }))["isError"], false);
    let sim = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": modern(json!({ "name": "sim" })) }).to_string();
    c.send(&sim);
    c.send(&sim);
    let (first, second) = (c.receive(), c.receive());
    assert_eq!((&first["id"], &first["error"]["code"]), (&json!(2), &json!(-32600)), "{first}");
    assert_eq!((&second["id"], second["result"].is_object()), (&json!(2), true), "{second}");
    // Free again.
    assert!(c.ask(2, "tools/call", modern(json!({ "name": "check" })))["result"].is_object());
}

#[test]
fn mistakes_are_answered_as_the_protocol_wants() {
    let mut c = Client::new("mistakes");
    c.send("not json");
    assert_eq!(c.receive()["error"]["code"], -32700);
    assert_eq!(c.ask(1, "tools/list", json!({}))["error"]["code"], -32602, "no version named");
    let old = json!({ "_meta": { "io.modelcontextprotocol/protocolVersion": "1900-01-01" } });
    let answer = c.ask(2, "tools/list", old);
    assert_eq!(answer["error"]["code"], -32022);
    assert!(answer["error"]["data"]["supported"].as_array().unwrap().contains(&json!("2026-07-28")));
    assert_eq!(c.ask(3, "tools/call", modern(json!({ "name": "nope" })))["error"]["code"], -32602);
    assert_eq!(c.ask(4, "resources/list", modern(json!({})))["error"]["code"], -32601);
    let wrong = c.call(5, "check", json!({ "netlst": true }));
    assert_eq!(wrong["isError"], true);
    assert!(wrong["content"][0]["text"].as_str().unwrap().contains("netlist"), "names what it knows: {wrong}");
}

#[test]
fn an_older_client_starts_with_a_handshake() {
    let mut c = Client::new("legacy");
    let hello = json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } });
    assert_eq!(c.ask(1, "initialize", hello)["result"]["protocolVersion"], "2025-06-18");
    c.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string());
    assert_eq!(c.ask(2, "ping", json!({}))["result"], json!({}));
    let answer = c.ask(3, "tools/call", json!({ "name": "explain", "arguments": { "what": "C013" } }));
    assert_eq!(answer["result"]["isError"], false);
    assert!(answer["result"].get("resultType").is_none());
    // Several at once, as version 2025-03-26 had it.
    let ping = |id: u32| json!({ "jsonrpc": "2.0", "id": id, "method": "ping" });
    c.send(&json!([ping(4), ping(5)]).to_string());
    assert_eq!([c.receive()["id"].clone(), c.receive()["id"].clone()], [4, 5]);
}

/// MCP, "Tool Execution Errors": what the command line ends with 1 for is an error here as well.
#[test]
fn a_device_that_fails_is_an_error() {
    let mut c = Client::new("fails");
    assert_eq!(c.call(1, "init", json!({ "name": "gadget" }))["isError"], false);
    let source = c.dir.join("hw/main.nhl");
    let good = std::fs::read_to_string(&source).unwrap();
    std::fs::write(&source, format!("{good}\nscenario wrong for 10ms {{ expect volts V3V3 7V..8V from 5ms }}\n")).unwrap();
    for as_json in [false, true] {
        let played = c.call(2, "sim", json!({ "scenarios": ["wrong"], "json": as_json }));
        assert_eq!(played["isError"], true, "{played}");
        // And still says what happened.
        assert!(played["content"][0]["text"].as_str().unwrap().contains("wrong"), "{played}");
    }
    std::fs::write(&source, format!("{good}\nscenario wrong for 10ms {{ expect volts NOWHERE 7V..8V }}\n")).unwrap();
    for (tool, args) in [("check", json!({})), ("firmware", json!({})), ("faults", json!({})), ("fab", json!({})), ("view", json!({}))] {
        let answer = c.call(3, tool, args);
        assert_eq!(answer["isError"], true, "{tool}: {answer}");
    }
}

/// What was asked before the input ended is answered before the program goes.
#[test]
fn the_last_questions_are_answered() {
    let mut c = Client::new("last");
    assert_eq!(c.call(1, "init", json!({ "name": "gadget" }))["isError"], false);
    for (id, tool, args) in [(2, "sim", json!({})), (3, "parts", json!({ "what": "mcu" })), (4, "explain", json!({ "what": "C013" }))] {
        c.send(
            &json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": modern(json!({ "name": tool, "arguments": args })) })
                .to_string(),
        );
    }
    c.input = None;
    let mut ids: Vec<Value> =
        (0..3).map(|_| c.receive()).map(|m| if m["result"]["isError"] == false { m["id"].clone() } else { m }).collect();
    ids.sort_by_key(Value::as_u64);
    assert_eq!(ids, [2, 3, 4]);
    let mut rest = String::new();
    c.output.read_line(&mut rest).unwrap();
    assert_eq!(rest, "", "and nothing else");
}

/// But for an answer that nobody can read it does not wait.
#[cfg(unix)]
#[test]
fn nobody_is_left() {
    let mut c = Client::new("left");
    assert_eq!(c.call(1, "init", json!({ "name": "gadget" }))["isError"], false);
    let source = c.dir.join("hw/main.nhl");
    let long = std::fs::read_to_string(&source).unwrap() + "\nscenario patient for 36000s { expect volts V3V3 0V..5V }\n";
    std::fs::write(&source, long).unwrap();
    let sim = json!({ "name": "sim", "arguments": { "scenarios": ["patient"] } });
    c.send(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": modern(sim) }).to_string());
    std::thread::sleep(std::time::Duration::from_secs(1));
    c.input = None;
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert!(c.child.try_wait().unwrap().is_none(), "somebody may still read");
    let silent = Command::new("true").stdout(Stdio::piped()).spawn().unwrap().stdout.unwrap();
    drop(std::mem::replace(&mut c.output, BufReader::new(silent)));
    let since = std::time::Instant::now();
    while c.child.try_wait().unwrap().is_none() {
        assert!(since.elapsed().as_secs() < 20, "it goes on for nobody");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// An argument that the command line refuses is refused here, and in its words.
#[test]
fn arguments_as_on_the_command_line() {
    let mut c = Client::new("arguments");
    assert_eq!(c.call(1, "init", json!({ "name": "gadget" }))["isError"], false);
    for (tool, args, why) in [
        ("parts", json!({ "what": "mcu", "count": 0 }), "--count"),
        ("faults", json!({ "rounds": 0 }), "--rounds"),
        ("faults", json!({ "rounds": 99, "list": true }), "--rounds"),
        ("sim", json!({ "exact": true, "fine": true }), "cannot be used with"),
        ("replay", json!({ "keep": true }), "<RECORD>"),
        ("replay", json!({ "start": 1 }), "<RECORD>"),
        ("decompile", json!({ "files": [], "out": "board" }), "FILES"),
    ] {
        let answer = c.call(2, tool, args.clone());
        assert_eq!(answer["isError"], true, "{tool} {args}: {answer}");
        let text = answer["content"][0]["text"].as_str().unwrap();
        assert!(text.starts_with(&format!("wrong arguments for `{tool}`: ")) && text.contains(why), "{tool} {args}: {text}");
    }
    // What it takes is taken: a switch that is off, a value with a minus or a blank in front, a choice of two words.
    for (tool, args) in [
        ("parts", json!({ "what": "mcu", "count": 1 })),
        ("parts", json!({ "what": "-40C mcu" })),
        ("faults", json!({ "rounds": 3, "list": true })),
        ("sim", json!({ "exact": true, "fine": false, "wave": ["V3V3"], "wrap": 5 })),
        ("init", json!({ "path": "--one", "from": "battery" })),
    ] {
        let answer = c.call(3, tool, args.clone());
        assert!(!answer["content"][0]["text"].as_str().unwrap().contains("wrong arguments"), "{tool} {args}: {answer}");
    }
}
