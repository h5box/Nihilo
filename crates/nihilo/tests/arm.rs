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

fn arm_of(project: &str, name: &str) -> Dir {
    let dir = Dir::new(name);
    copy(&Path::new(ROOT).join(project), &dir.0);
    dir
}

fn arm(name: &str) -> Dir {
    arm_of("examples/arm-driver", name)
}

/// Whatever is done to it: blocked, cut off, turned round, too little, too much, a short circuit.
#[test]
fn keeps_what_it_promises() {
    let _cores = shared();
    let dir = arm("arm-promises");
    let v = nihilo(&dir.0, &["sim"]);
    assert_eq!(v["ok"], true, "{v:#}");
    // Nothing is to be said about it.
    let told: Vec<&Value> = v["diagnostics"].as_array().unwrap().iter().filter(|d| d["severity"] != "note").collect();
    assert!(told.is_empty(), "{v:#}");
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

/// Firmware that makes outputs of the pins with which it only has to look: the button still cuts the servos off, and the
/// monitor still opens the switch when they are shorted.
#[test]
fn no_pin_holds_the_stop() {
    let _cores = shared();
    for (project, source, press, first) in [
        ("examples/arm-driver", "supply.volts 12V", "estop.closed 0", ""),
        ("examples/arm6/hub", "source.volts 24V", "estop.pressed 1", "    at 60ms set estop.pressed 1\n    at 80ms set estop.pressed 0\n"),
    ] {
        let play = |name: &str, act: &str, change: &dyn Fn(String) -> String| {
            let dir = arm_of(project, &format!("{name}-{}", project.rsplit('/').next().unwrap()));
            let path = dir.0.join("hw/main.nhl");
            let more = format!(
                "\nscenario held for 1800ms {{\n    set {source}\n{first}    at 1400ms set {act}\n    \
                 expect volts VSERVO 11V..13V from 1300ms to 1400ms\n    expect volts VSERVO ..4V from 1700ms\n}}\n"
            );
            std::fs::write(&path, std::fs::read_to_string(&path).unwrap() + &more).unwrap();
            let main = dir.0.join("fw/main.c");
            let text = std::fs::read_to_string(&main).unwrap();
            let changed = change(text.clone());
            assert_ne!(changed, text);
            std::fs::write(&main, changed).unwrap();
            let v = nihilo(&dir.0, &["sim", "held"]);
            let held = &v["result"]["runs"][0];
            assert_eq!(held["passed"], true, "{project}, {act}: {:#}", held["checks"]);
        };
        play("arm-held-stop", press, &|text| {
            let pins = "int main(void) {
    hal_init();
    static const uint8_t PINS[] = {BOARD_CHAIN, BOARD_PERMITTED, BOARD_SUPPLY};
    for (int i = 0; i < 3; i++) {
        hal_pin_mode(PINS[i], HAL_OUT);
        hal_pin_write(PINS[i], 1);
    }
    for (;;)
        hal_delay_us(10000);
}
";
            // The board with a second switch keeps that open until its firmware says otherwise.
            let arms = "    hal_init();\n    hal_pin_mode(BOARD_DISARM, HAL_OUT);\n    hal_pin_write(BOARD_DISARM, 0);\n";
            let pins = if text.contains("BOARD_DISARM") { pins.replace("    hal_init();\n", arms) } else { pins.into() };
            text[..text.find("int main(void) {").unwrap()].to_string() + &pins
        });
        play("arm-held-alert", "accident.shorted 1", &|text| {
            let look = "hal_pin_mode(BOARD_PERMITTED, HAL_IN);";
            text.replacen(look, "hal_pin_mode(BOARD_PERMITTED, HAL_OUT);\n    hal_pin_write(BOARD_PERMITTED, 1);", 1)
        });
    }
}

/// The 3.3 V are dead and no servo helps: the stop empties the servos' supply all the same. With a supply that is gone and
/// a computer that feeds the board, too.
#[test]
fn the_stop_empties_without_logic() {
    let _cores = shared();
    let dir = arm("arm-empties");
    let path = dir.0.join("hw/main.nhl");
    let source = std::fs::read_to_string(&path).unwrap();
    let stuck = "        stuck.A -- monitor.SCL; stuck.B -- GND\n";
    let dead = source
        .replace(".VCC -- VSERVO", ".VCC -- VIN")
        .replace(stuck, &format!("{stuck}        dead: Touch\n        dead.A -- V3V3; dead.B -- GND\n"));
    assert_eq!(dead.matches(".VCC -- VIN").count(), 6);
    let story = |name: &str, act: &str| {
        format!(
            "\nscenario {name} for 2s {{\n    at 0s set supply.volts 12V\n    at 1s set {act}\n    at 1500ms set estop.closed 0\n    \
             expect volts VSERVO 11V..13V from 800ms to 999ms\n    expect volts VSERVO ..4V from 1700ms\n}}\n"
        )
    };
    let more = story("no-logic", "dead.closed 1") + &story("no-supply", "supply.volts 0V");
    std::fs::write(&path, dead + &more).unwrap();
    let v = nihilo(&dir.0, &["sim", "no-logic", "no-supply"]);
    let runs = v["result"]["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 2, "{v:#}");
    assert!(runs.iter().all(|r| r["passed"] == true), "{v:#}");
}

/// The hub numbers a servo as it comes out of the box, and says where its middle is, over the real wire: its own words
/// come back on it.
#[test]
fn a_servo_from_the_box_gets_its_number() {
    let dir = arm_of("examples/arm6/hub", "arm-number");
    let path = dir.0.join("hw/main.nhl");
    let source = std::fs::read_to_string(&path).unwrap();
    let boxed = source.replace("Sts3215C018(id: 6)", "Sts3215C018(id: 1, angle: 20)");
    let alone: Vec<&str> = boxed.lines().filter(|l| !["w4", "w5"].iter().any(|w| l.trim_start().starts_with(w))).collect();
    assert_eq!(alone.len() + 4, source.lines().count());
    let more = "
scenario numbered for 1300ms {
    set source.volts 24V
    at 60ms set estop.pressed 1
    at 80ms set estop.pressed 0
    at 400ms send pc \"middle 6\\n\"
    expect pc \"no: the servo does not say what it was told: once more\" by 600ms
    at 600ms send pc \"servo 6\\n\"
    at 800ms send pc \"middle 6\\n\"
    at 1000ms send pc \"where\\n\"
    expect pc \"ok off ? ? ? ? ? 0.\" by 1100ms
    at 1100ms send pc \"power\\n\"
    expect pc never \"understood\"
}
";
    std::fs::write(&path, alone.join("\n") + more).unwrap();
    let v = nihilo(&dir.0, &["sim", "numbered"]);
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

/// The same beside a page that people look at: `nihilo dev --ports`.
#[test]
fn lerobot_moves_it_beside_the_page() {
    lerobot("page");
}

/// The steps of examples/arm-driver/README.md: `lerobot-calibrate`, then a program with LeRobot's own robot.
#[test]
fn lerobot_calibrates_it() {
    lerobot("readme");
}

/// The whole way from the goals of a program to the angles of the joints, and the fall without a supply, against
/// MuJoCo's bodies on the servo of BAM, whose authors have measured real ones, with their own coupling of the two.
#[test]
fn moves_as_in_mujoco() {
    let python = std::env::var("NIHILO_LEROBOT").unwrap_or("python3".into());
    if !has(&python, "mujoco, bam.mujoco") {
        println!("not compared: `{python}` has no mujoco and bam (set NIHILO_LEROBOT, see tools/lerobot.txt)");
        return;
    }
    let _cores = shared();
    let dir = arm("arm-mujoco");
    let v = nihilo(&dir.0, &["sim", "path", "stops"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let still = arm_of("registry/world/so101/test", "arm-drops");
    let v = nihilo(&still.0, &["sim", "drops"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let said = |dir: &Dir, scenario: &str, part: &str, start: &str, unit: f64| -> Vec<Value> {
        let text = std::fs::read_to_string(dir.0.join(format!("build/sim/{scenario}/{part}.txt"))).unwrap();
        let rows = text.lines().filter_map(|l| l.strip_prefix(start)).map(|l| l.split(' ').map(|x| x.parse::<f64>().unwrap()));
        rows.map(|mut r| json!([r.next().unwrap(), r.map(|x| (x * unit).to_radians()).collect::<Vec<_>>()])).collect()
    };
    let mut goals = said(&dir, "path", "pc", "goals ", 360.0 / 4096.0);
    for g in goals.iter_mut().flat_map(|g| g[1].as_array_mut().unwrap()) {
        *g = json!(g.as_f64().unwrap() - std::f64::consts::PI); // step 2048 is the middle
    }
    let (seen, falls) = (said(&dir, "path", "arm", "", 1.0), said(&dir, "stops", "arm", "", 1.0));
    let drops = said(&still, "drops", "raised", "", 1.0);
    assert!(goals.len() > 190 && seen.len() > 400, "{} goals, {} looks", goals.len(), seen.len());

    let project = nihilo_lang::Project::load(&dir.0).unwrap();
    let design = nihilo_lang::compile(&project).design.unwrap();
    let gear = design.parts[design.part_by_path("pan").unwrap()].params["gear"].value;
    let asked = json!({"gear": gear, "volts": 11.97, "goals": goals, "seen": seen, "falls": falls, "drops": drops}).to_string();
    let mut child = Command::new(python)
        .arg(Path::new(ROOT).join("crates/nihilo/tests/arm_referee.py"))
        .arg(Path::new(ROOT).join("crates/nihilo-motion/models/so101.xml"))
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(asked.as_bytes()).unwrap();
    assert!(child.wait().unwrap().success());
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
    // Three times as fast it is still good on ideal joints, and swings here. How many goals are reached and how far off the end
    // is are chaotic then: 10 urad more at the start change them. That it goes to and fro does not change.
    let swing = |r: &Value| r["swing_mm"].as_f64().unwrap();
    let beyond = |r: &Value| r["beyond_mm"].as_f64().unwrap();
    for calm in [told_ideal, told_servos, told_whole, fast_ideal] {
        assert!(swing(calm) < 2.0 && beyond(calm) < 30.0, "{calm}");
    }
    assert_eq!(reached(fast_ideal), 8);
    for r in [fast_servos, fast_whole] {
        assert!(swing(r) > 15.0 && swing(r) > 20.0 * swing(fast_ideal) && beyond(r) > 50.0 && reached(r) < 8, "{r}");
    }
    for r in [seen_whole, told_whole] {
        assert!(r["lost"] == 0 && r["garbled"] == 0 && r["longest_wait_ms"].as_f64().unwrap() < 8.0, "{r}");
        assert!(r["lowest_volts"].as_f64().unwrap() > 11.8, "{r}");
    }
}
