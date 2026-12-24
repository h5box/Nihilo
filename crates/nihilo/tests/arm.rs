//! The control board of the robot arm with the arm on it: `examples/arm-driver`.

mod cli;

use cli::{Dir, nihilo};
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{PoisonError, RwLock, RwLockReadGuard};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Held by all who may share the cores, and by nobody while a program outside waits for an answer
/// by the clock on the wall.
static CORES: RwLock<()> = RwLock::new(());

fn shared() -> RwLockReadGuard<'static, ()> {
    CORES.read().unwrap_or_else(PoisonError::into_inner)
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let to = to.join(e.file_name());
        match e.file_type().unwrap().is_dir() {
            _ if e.file_name() == "build" => {}
            true => copy(&e.path(), &to),
            false => drop(std::fs::copy(e.path(), to).unwrap()),
        }
    }
}

fn has(python: &str, module: &str) -> bool {
    let there = Command::new(python).args(["-c", &format!("import {module}")]).output();
    there.is_ok_and(|o| o.status.success())
}

fn arm(name: &str) -> Dir {
    let dir = Dir::new(name);
    copy(&Path::new(ROOT).join("examples/arm-driver"), &dir.0);
    dir
}

/// Whatever is done to it: blocked, cut off, turned round, too little, too much, a short circuit.
#[test]
fn keeps_what_it_promises() {
    let _cores = shared();
    let dir = arm("arm-promises");
    let v = nihilo(&dir.0, &["sim"]);
    assert_eq!(v["ok"], true, "{v:#}");
    assert_eq!(v["diagnostics"].as_array().unwrap().iter().filter(|d| d["severity"] != "note").count(), 0, "{v:#}");
}

/// The board that joins three joints on CAN to three servos: all six arrive together, and the stop cuts both
/// supplies.
#[test]
fn the_hub_moves_six_and_stops_them() {
    let dir = Dir::new("arm-hub");
    copy(&Path::new(ROOT).join("examples/arm6/hub"), &dir.0);
    let v = nihilo(&dir.0, &["sim"]);
    assert_eq!(v["ok"], true, "{v:#}");
}

/// Two servos with the same number, as they come out of the box. It is no scenario of the device: the
/// servos fight each other, and no board helps their levels.
#[test]
fn two_servos_with_one_number() {
    let _cores = shared();
    let dir = arm("arm-twins");
    let path = dir.0.join("hw/main.nhl");
    let source = std::fs::read_to_string(&path).unwrap();
    let twin = "        plug: Contact
        plug.A -- TWIN; plug.B -- VSERVO
        supply: Mains
";
    let more = "
scenario twins for 2s {
    at 0s set supply.volts 12V
    at 1s set pc.go 1
    expect pc \"servo 4 is silent\" by 1100ms
    expect pc never \"round\"
}

// The second one is plugged in while the arm moves.
scenario twin-joins for 3s {
    at 0s set plug.closed 0
    at 0s set supply.volts 12V
    at 1s set pc.go 1
    at 1500ms set plug.closed 1
    expect pc \"board holding: servo 4 garbled answers\" by 2500ms
}
";
    let changed = source
        .replacen(
            "    net SERVO\n",
            "    net SERVO\n    net TWIN 12V\n    twin: Sts3215C018(id: 4)\n    twin.VCC -- TWIN; twin.GND -- GND; twin.SIGNAL -- SERVO\n",
            1,
        )
        .replacen("        supply: Mains\n", twin, 1);
    assert_eq!(changed.lines().count(), source.lines().count() + 5);
    std::fs::write(&path, changed + more).unwrap();
    let v = nihilo(&dir.0, &["sim", "twins", "twin-joins"]);
    assert_eq!(v["ok"], true, "{v:#}");
}

/// A program of others that knows nothing of all this.
fn lerobot(what: &str) {
    let python = std::env::var("NIHILO_LEROBOT").unwrap_or("python3".into());
    if !has(&python, "lerobot.motors") {
        println!("skipped: no Python with lerobot (set NIHILO_LEROBOT, see tools/lerobot.txt)");
        return;
    }
    let _alone = CORES.write().unwrap_or_else(PoisonError::into_inner);
    let dir = arm(&format!("arm-lerobot-{what}"));
    let script = Path::new(ROOT).join("crates/nihilo/tests/arm_lerobot.py");
    let out = Command::new(python).arg(script).arg(what).arg(env!("CARGO_BIN_EXE_nihilo")).arg(&dir.0).output().unwrap();
    println!("{}", String::from_utf8_lossy(&out.stdout));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn lerobot_moves_it() {
    lerobot("goals");
}

/// The steps of examples/arm-driver/README.md: `lerobot-calibrate`, then a program with LeRobot's own robot.
#[test]
fn lerobot_calibrates_it() {
    lerobot("readme");
}

/// Firmware, bus, supply, servos and bodies here; there the same goals, servos written down by somebody
/// who measured real ones, and MuJoCo's bodies.
#[test]
fn moves_as_in_mujoco() {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    if !has(&python, "mujoco") {
        println!("not compared: `{python}` has no mujoco (NIHILO_PYTHON names another interpreter)");
        return;
    }
    let _cores = shared();
    let dir = arm("arm-mujoco");
    let v = nihilo(&dir.0, &["sim", "path"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let said = |part: &str, start: &str, unit: f64| -> Vec<Value> {
        let text = std::fs::read_to_string(dir.0.join(format!("build/sim/path/{part}.txt"))).unwrap();
        let rows = text.lines().filter_map(|l| l.strip_prefix(start)).map(|l| l.split(' ').map(|x| x.parse::<f64>().unwrap()));
        rows.map(|mut r| json!([r.next().unwrap(), r.map(|x| (x * unit).to_radians()).collect::<Vec<_>>()])).collect()
    };
    let mut goals = said("pc", "goals ", 360.0 / 4096.0);
    for g in goals.iter_mut().flat_map(|g| g[1].as_array_mut().unwrap()) {
        *g = json!(g.as_f64().unwrap() - std::f64::consts::PI); // step 2048 is the middle
    }
    let seen = said("arm", "", 1.0);
    assert!(goals.len() > 190 && seen.len() > 400, "{} goals, {} looks", goals.len(), seen.len());

    let project = nihilo_lang::Project::load(&dir.0).unwrap();
    let design = nihilo_lang::compile(&project).design.unwrap();
    let servo = &design.parts[design.part_by_path("pan").unwrap()].params;
    let servo: serde_json::Map<String, Value> = servo.iter().map(|(n, q)| (n.clone(), json!(q.value))).collect();
    let asked = json!({"servo": servo, "volts": 11.97, "goals": goals, "seen": seen}).to_string();
    let mut child = Command::new(python)
        .arg(Path::new(ROOT).join("crates/nihilo/tests/arm_referee.py"))
        .arg(Path::new(ROOT).join("crates/nihilo-motion/models/so101.xml"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(asked.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let apart: Vec<[f64; 6]> = serde_json::from_slice(&out.stdout).unwrap();
    for (i, joint) in ["pan", "lift", "elbow", "wrist", "roll", "gripper"].iter().enumerate() {
        let most = apart.iter().map(|row| row[i]).fold(0.0, f64::max);
        let mean = apart.iter().map(|row| row[i]).sum::<f64>() / apart.len() as f64;
        let way = seen.iter().map(|r| r[1][i].as_f64().unwrap().to_degrees());
        let (low, high) = way.fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
        println!("{joint}: went from {low:.1} to {high:.1} deg, {mean:.3} deg apart on the average, {most:.3} deg at most");
        assert!(high - low > 30.0 && most < 0.5, "{joint}");
    }
}

/// A loop that was tuned in MuJoCo, on the same bodies with these servos, and on the whole arm. docs/CONTROLLER.md has all of it.
#[test]
fn a_controller_from_mujoco_on_the_whole_arm() {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    if !has(&python, "mujoco") || !has(&python, "gymnasium") {
        println!("not compared: `{python}` lacks mujoco or gymnasium (NIHILO_PYTHON names another interpreter)");
        return;
    }
    let dir = arm("arm-controller");
    let project = nihilo_lang::Project::load(&dir.0).unwrap();
    let design = nihilo_lang::compile(&project).design.unwrap();
    let servo = &design.parts[design.part_by_path("pan").unwrap()].params;
    let servo: serde_json::Map<String, Value> = servo.iter().map(|(n, q)| (n.clone(), json!(q.value))).collect();
    let arms = ["menagerie", "servos", "whole"];
    let runs: Vec<Value> =
        [("seen", 0.4), ("told", 0.07), ("told", 0.2)].iter().flat_map(|(s, g)| arms.map(|a| json!([s, g, a]))).collect();
    let mut child = Command::new(python)
        .arg("-B") // no compiled files beside the sources
        .arg(Path::new(ROOT).join("crates/nihilo/tests/arm_controller.py"))
        .arg(env!("CARGO_BIN_EXE_nihilo"))
        .arg(&dir.0)
        .arg(Path::new(ROOT).join("crates/nihilo-motion/models/so101.xml"))
        .env("PYTHONPATH", Path::new(ROOT).join("python"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(json!({"servo": servo, "runs": runs}).to_string().as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    println!("{text}");
    let rows: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let [seen_ideal, seen_servos, seen_whole, told_ideal, told_servos, told_whole, fast_ideal, fast_servos, fast_whole] = &rows[..] else {
        panic!("{text}")
    };
    let reached = |r: &Value| r["reached"].as_u64().unwrap();
    let end = |r: &Value| r["end_mm"].as_f64().unwrap();

    // Steps from the angles that were read leave out what the servos give way under the weight.
    assert_eq!([reached(seen_ideal), reached(seen_servos), reached(seen_whole)], [8, 0, 0]);
    assert!(end(seen_whole) > 50.0 && (end(seen_whole) - end(seen_servos)).abs() < 3.0);
    // Steps from the last order make up for it. The electronics cost little beside the servo.
    assert_eq!([reached(told_ideal), reached(told_servos), reached(told_whole)], [8, 8, 8]);
    assert!((end(told_whole) - end(told_servos)).abs() < 1.0);
    // Three times as fast it is still good on ideal joints, and swings here.
    assert!(reached(fast_ideal) == 8 && reached(fast_servos) < 4 && reached(fast_whole) < 4);
    for r in [seen_whole, told_whole] {
        assert!(r["lost"] == 0 && r["garbled"] == 0 && r["longest_wait_ms"].as_f64().unwrap() < 8.0, "{r}");
        assert!(r["lowest_volts"].as_f64().unwrap() > 11.8, "{r}");
    }
}
