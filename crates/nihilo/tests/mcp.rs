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

#[test]
fn a_failed_tool_call_sets_is_error() {
    let mut c = Client::new("is-error");
    assert_eq!(c.call(1, "init", json!({ "name": "gadget" }))["isError"], false);
    let main = c.dir.join("hw/main.nhl");
    let orig = std::fs::read_to_string(&main).unwrap();

    // A failing simulation (device errors, not a refused call) must report isError: true.
    let broken_sim = orig.replace("0.9Hz..1.1Hz", "9Hz..11Hz");
    assert_ne!(broken_sim, orig);
    std::fs::write(&main, &broken_sim).unwrap();
    let sim_text = c.call(2, "sim", json!({}));
    assert_eq!(sim_text["isError"], true, "failed sim (text): {sim_text}");
    let sim_json = c.call(3, "sim", json!({ "json": true }));
    assert_eq!(sim_json["structuredContent"]["ok"], false, "{sim_json}");
    assert_eq!(sim_json["isError"], true, "failed sim (json): {sim_json}");

    // A failing check (syntax/electrical error) must also report isError: true.
    std::fs::write(&main, "device Broken { broken\n").unwrap();
    let chk_text = c.call(4, "check", json!({}));
    assert_eq!(chk_text["isError"], true, "failed check (text): {chk_text}");
    let chk_json = c.call(5, "check", json!({ "json": true }));
    assert_eq!(chk_json["structuredContent"]["ok"], false, "{chk_json}");
    assert_eq!(chk_json["isError"], true, "failed check (json): {chk_json}");
}

#[test]
fn pipelined_calls_are_answered_before_eof_exit() {
    let dir = std::env::temp_dir().join(format!("nihilo-mcp-{}-eof", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_nihilo"))
        .arg("mcp")
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        for (id, what) in [(1, "C013"), (2, "C014"), (3, "C015")] {
            let req = json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "tools/call",
                "params": modern(json!({ "name": "explain", "arguments": { "what": what } })),
            });
            writeln!(stdin, "{req}").unwrap();
        }
        // Close stdin immediately after writing all requests.
    }
    let out = child.wait_with_output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "{:?}", out.status);
    let stdout = String::from_utf8(out.stdout).unwrap();
    let mut ids: Vec<u64> = stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str::<Value>(l).unwrap_or_else(|e| panic!("{e}: {l}")))
        .map(|v| {
            assert_eq!(v["result"]["isError"], false, "{v}");
            v["id"].as_u64().unwrap()
        })
        .collect();
    ids.sort();
    assert_eq!(ids, vec![1, 2, 3], "stdout was:\n{stdout}");
}

#[test]
fn mcp_enforces_option_constraints() {
    let mut c = Client::new("constraints");
    assert_eq!(c.call(1, "init", json!({ "name": "gadget" }))["isError"], false);

    let zero_count = c.call(2, "parts", json!({ "what": "mcu", "count": 0 }));
    assert_eq!(zero_count["isError"], true, "parts count=0 must fail: {zero_count}");

    let zero_rounds = c.call(3, "faults", json!({ "list": true, "rounds": 0 }));
    assert_eq!(zero_rounds["isError"], true, "faults rounds=0 must fail: {zero_rounds}");

    let high_rounds = c.call(4, "faults", json!({ "list": true, "rounds": 99 }));
    assert_eq!(high_rounds["isError"], true, "faults rounds=99 must fail: {high_rounds}");

    let both_sim = c.call(5, "sim", json!({ "exact": true, "fine": true }));
    assert_eq!(both_sim["isError"], true, "sim exact+fine must fail: {both_sim}");

    let keep_no_rec = c.call(6, "replay", json!({ "keep": true }));
    assert_eq!(keep_no_rec["isError"], true, "replay keep without record must fail: {keep_no_rec}");
    assert!(keep_no_rec["content"][0]["text"].as_str().unwrap().contains("E004"), "{keep_no_rec}");
}
