//! The tool that mjbots ships with its motor controller moteus, on the controller of
//! crates/nihilo-native/tests/moteus.rs. Tool and firmware are as their maker publishes them, and neither knows of the
//! simulation. `NIHILO_MOTEUS` names an interpreter that has what tools/moteus.txt lists.

#[path = "../../nihilo-native/tests/moteus/bench.rs"]
mod bench;
mod cli;

use cli::Dir;
use serde_json::Value;
use std::path::Path;
use std::process::Command;

/// What moteus_tool.py says, if everything for it is there.
fn tool(what: &str) -> Option<String> {
    let python = std::env::var("NIHILO_MOTEUS").unwrap_or("python3".into());
    if !Command::new(&python).args(["-c", "import moteus.moteus_tool"]).output().is_ok_and(|o| o.status.success()) {
        println!("skipped: no Python with moteus (set NIHILO_MOTEUS, see tools/moteus.txt)");
        return None;
    }
    if !bench::fetched() {
        return None;
    }
    let dir = Dir::new(&format!("moteus-{what}"));
    let (device, own) = (dir.0.join("device"), dir.0.join("own"));
    bench::prepare(&device);
    std::fs::create_dir(&own).unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/moteus_tool.py");
    let mut command = Command::new(python);
    command.current_dir(&own).env("MOTEUS_CAL_DIR", &own).env("HOME", &own).arg(script);
    let out = command.arg(what).arg(env!("CARGO_BIN_EXE_nihilo")).arg(&device).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{said}\n{}", String::from_utf8_lossy(&out.stderr));
    Some(said)
}

/// The commit is that of the release 1.2.1.
#[test]
fn its_tool_finds_the_controller() {
    let Some(said) = tool("info") else { return };
    let v: Value = serde_json::from_str(&said).unwrap_or_else(|e| panic!("{e}: {said}"));
    assert_eq!(v["git_hash"], "715c18c2271eaca9989261c4d1ab18bf4f3758d0", "{v:#}");
    assert_eq!(v["git_dirty"], false);
}

/// It measures the motor that registry/motor/brushless describes, and the controller turns with what it has kept in
/// its flash while the supply was away.
#[test]
#[ignore = "takes ten minutes and more"]
fn its_tool_calibrates_the_motor() {
    let Some(said) = tool("calibrate") else { return };
    let v: Value = serde_json::from_str(said.lines().last().unwrap()).unwrap_or_else(|e| panic!("{e}: {said}"));
    let near = |what: &str, is: f64, by: f64| {
        let found = v.pointer(what).and_then(Value::as_f64).unwrap_or_else(|| panic!("no {what} in {v:#}"));
        assert!((found - is).abs() < by, "{what}: {found} is not {is}, {v:#}");
    };
    near("/report/calibration/poles", 14.0, 0.1);
    near("/report/kv", 304.0, 0.01 * 304.0);
    // The winding, one transistor of 13 mohm at 25 °C and a shunt that carries the current half of the time.
    let ohms = 0.047 + 0.0135 + 0.0005;
    near("/report/winding_resistance", ohms, 0.08 * ohms);
    // It turns the voltage round every n periods of 1/30000 s and takes the steepest climb it finds. That is less than
    // the true one: a new voltage comes half a period late, so of n steps the first has as much of the old one and
    // counts for nothing, and the resistance bends the climb.
    let found = |n: f64| {
        let x = n / 30000.0 * ohms / (2.0 * 28.6e-6);
        28.6e-6 / ((n - 1.0) / n * x.tanh() / x)
    };
    let henries = [2.0, 3.0, 4.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 24.0, 32.0].into_iter().map(found).fold(1.0, f64::min);
    near("/report/inductance", henries, 0.02 * henries);

    near("/motor.poles", 14.0, 0.1);
    near("/motor.Kv", v["report"]["kv"].as_f64().unwrap(), 0.01);
    near("/turns/velocity", 5.0, 0.4);
    near("/turns/fault", 0.0, 0.1);
}
