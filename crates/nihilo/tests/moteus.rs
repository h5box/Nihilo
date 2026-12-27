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

/// The winding, one transistor of 13 mohm at 25 °C and a shunt that carries the current half of the time.
const OHMS: f64 = 0.047 + 0.0135 + 0.0005;

/// What the tool takes for the 28.6 uH of the winding when it turns the voltage round every n periods of 1/30000 s. It adds up how far
/// the current gets from one turn to the next as its converter sees it, but a new voltage comes half a period after that reading. So the
/// current, which climbs to a share tanh(n t / 2 tau) of volts over ohms and back, is read half a period before it is at its end. In
/// that last half it climbs slowly and then falls fast, against its own drop at the resistance, so the period does not count for
/// nothing.
fn henries_found(n: f64) -> f64 {
    let (period, tau) = (1.0 / 30000.0, 28.6e-6 / OHMS);
    let end = (n * period / 2.0 / tau).tanh();
    let read = 1.0 - (1.0 + end) * (-(n - 0.5) * period / tau).exp();
    OHMS * n * period / (2.0 * read)
}

/// The commit is that of the release 1.2.1.
#[test]
fn its_tool_finds_the_controller() {
    let Some(said) = tool("info") else { return };
    let v: Value = serde_json::from_str(&said).unwrap_or_else(|e| panic!("{e}: {said}"));
    assert_eq!(v["git_hash"], "715c18c2271eaca9989261c4d1ab18bf4f3758d0", "{v:#}");
    assert_eq!(v["git_dirty"], false);
}

/// One step of the calibration, which takes half an hour as a whole: how far the current gets says when a new width of the pulses begins
/// to count, to a tenth of a period.
#[test]
fn a_new_voltage_comes_half_a_period_late() {
    let Some(said) = tool("inductance") else { return };
    let v: Value = serde_json::from_str(said.lines().last().unwrap()).unwrap_or_else(|e| panic!("{e}: {said}"));
    for n in [8, 12] {
        let (found, is) = (v[n.to_string()].as_f64().unwrap(), henries_found(f64::from(n)));
        println!("{n} periods: {:.3} uH for {:.3} uH", found * 1e6, is * 1e6);
        assert!((found - is).abs() < 0.02 * is, "{n} periods: {found} for {is}");
    }
}

/// It measures the motor that registry/motor/brushless describes, and the controller turns with what it has kept in
/// its flash while the supply was away.
#[test]
#[ignore = "takes half an hour"]
fn its_tool_calibrates_the_motor() {
    let Some(said) = tool("calibrate") else { return };
    let v: Value = serde_json::from_str(said.lines().last().unwrap()).unwrap_or_else(|e| panic!("{e}: {said}"));
    let near = |what: &str, is: f64, by: f64| {
        let found = v.pointer(what).and_then(Value::as_f64).unwrap_or_else(|| panic!("no {what} in {v:#}"));
        assert!((found - is).abs() < by, "{what}: {found} is not {is}, {said}");
    };
    near("/report/calibration/poles", 14.0, 0.1);
    // Kv is 60 s over sqrt(3) times the volts for a turn in a second, 2 pi 1.5^-1 kt by induction and what the drag that
    // grows with the speed loses at the resistance. The tool takes five readings of the speed at each of three voltages,
    // and the error of the encoder, half of what its datasheet allows, makes the speed swing: that is up to 1 %.
    let volts = std::f64::consts::TAU * 0.0273 / 1.5 + 0.0001469 / 0.0273 * 0.061;
    let kv = 60.0 / (3f64.sqrt() * volts);
    near("/report/kv", kv, 0.012 * kv);
    // The winding, one transistor of 13 mohm at 25 °C and a shunt that carries the current half of the time.
    let ohms = OHMS;
    near("/report/winding_resistance", ohms, 0.08 * ohms);
    let henries = [2.0, 3.0, 4.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 24.0, 32.0].into_iter().map(henries_found).fold(1.0, f64::min);
    // It takes the steepest climb that it finds.
    near("/report/inductance", henries, 0.02 * henries);

    near("/motor.poles", 14.0, 0.1);
    near("/motor.Kv", v["report"]["kv"].as_f64().unwrap(), 0.01);
    near("/turns/velocity", 5.0, 0.4);
    near("/turns/fault", 0.0, 0.1);
}
