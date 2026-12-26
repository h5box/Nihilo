//! The operator's script `test/test.py`, played through a terminal by a program that
//! answers like the person at the jig (`operator/play.py`). Behind it lie simulated
//! boards: what the meters show and what the board says is computed here.
//!
//! The plans are those of `node`, `socket` and `can` in `crates/nihilo-lab/tests/plan`, kept in
//! `operator/plan.json`, `operator/usb.json` and `operator/can.json`; `cargo test -p nihilo --test operator -- --ignored`
//! makes them anew.

use nihilo_ir::*;
use nihilo_lab::plan::bench::{Bench, Reading, Room, Stand};
use nihilo_lab::plan::{faults, passes};
use nihilo_lab::{Watch, coverage, sheet, test_plan};
use nihilo_lang::{Project, compile};
use nihilo_native::{Firmware, build_firmware};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

fn here(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

/// One that talks through an adapter, one that has its serial port over USB, and one on a CAN bus.
const DEVICES: [(&str, &str); 3] =
    [("node", "tests/operator/plan.json"), ("socket", "tests/operator/usb.json"), ("can", "tests/operator/can.json")];

fn device(name: &str) -> (Project, Design, Vec<Firmware>) {
    let p = Project::load(&here("../nihilo-lab/tests/plan").join(name)).unwrap();
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{:?}", c.diags));
    let f = build_firmware(&p, &d).unwrap();
    (p, d, f)
}

/// What the person at the jig gets to see of one board, up to the step it fails.
fn board(p: &Project, d: &Design, f: &[Firmware], plan: &TestPlan, fault: Option<Fault>, name: &str) -> Value {
    let design = fault.map_or_else(|| d.clone(), |f| faults::damaged(d, f));
    let stand = Stand::new(p, &design, plan, f).unwrap();
    let mut bench = Bench::new(&stand, &stand.design, Room::USUAL).unwrap();
    let mut readings = Vec::new();
    let mut failed = None;
    for (i, step) in plan.steps.iter().enumerate() {
        let r = bench.step(&step.action);
        let absent = fault.is_some_and(|f| faults::absent(&step.action, f));
        readings.push(if absent { json!({ "seen": false }) } else { shown(&step.action, &r) });
        if absent || !passes(&step.action, &r) {
            failed = Some(i);
            break;
        }
    }
    json!({ "name": name, "step": failed, "readings": readings })
}

fn shown(action: &TestAction, r: &Reading) -> Value {
    match r {
        Reading::Number(v) => json!({ "number": v }),
        Reading::Text { line, .. } => json!({ "line": line }),
        // The line stands between backticks.
        Reading::Wrong(why) => json!({ "line": why.split('`').nth(1) }),
        Reading::Seen(seen) => json!({ "seen": seen.iter().all(|s| s.0) }),
        Reading::Done => json!({ "done": true }),
        Reading::Refused(_) => json!({ "done": false }),
        Reading::Overload(_) | Reading::Lost(_) => panic!("take another fault: {action:?} reads {r:?}"),
    }
}

/// The good board, and for each step that finds something the first board it finds.
fn boards(p: &Project, d: &Design, f: &[Firmware], plan: &TestPlan, sheet: &Value) -> Vec<Value> {
    let mut all = vec![board(p, d, f, plan, None, "a good board")];
    let mut seen = Vec::new();
    for known in sheet["faults"].as_array().unwrap() {
        // A supply in its limit shows no reading that a meter could.
        if seen.contains(&known["step"]) || known["reads"].as_str().is_some_and(|r| r.contains("the supply runs into its limit")) {
            continue;
        }
        seen.push(known["step"].clone());
        let bad = board(p, d, f, plan, Some(fault(d, known)), &known.to_string());
        assert_eq!(bad["step"], known["step"], "{known}: the stored plan is out of date");
        all.push(bad);
    }
    all
}

/// The mistake that the plan names.
fn fault(d: &Design, known: &Value) -> Fault {
    let part = |key: &str| {
        let path = known[key].as_str().and_then(|name| name.split(['(', ')']).nth(1)).unwrap();
        d.part_by_path(path).unwrap()
    };
    let pin = |key: &str| {
        let part = part(key);
        let name = known[key].as_str().and_then(|name| name.split(") ").nth(1)).unwrap();
        PinRef { part, pin: d.def(part).pins.iter().position(|p| p.name == name).unwrap() }
    };
    match known["kind"].as_str().unwrap() {
        "missing" => Fault::Missing { part: part("part") },
        "reversed" => Fault::Reversed { part: part("part") },
        "open" => Fault::Open { pin: pin("pin") },
        "bridge" => Fault::Bridge { a: pin("a"), b: pin("b") },
        other => panic!("no such mistake: {other}"),
    }
}

#[test]
fn an_operator_at_the_jig() {
    played(DEVICES[0], &[]);
}

/// The port comes with the firmware, and a board without its data lines has none.
#[test]
fn a_board_with_its_own_port() {
    played(DEVICES[1], &["every_board"]);
}

/// The commands go out in their beat, through an adapter that speaks slcan.
#[test]
fn a_board_on_a_can_bus() {
    played(DEVICES[2], &["every_board"]);
}

/// Everything in `play.py`, or only what `tests` names.
fn played((name, file): (&str, &str), tests: &[&str]) {
    let text = std::fs::read_to_string(here(file)).unwrap();
    let sheet: Value = serde_json::from_str(&text).unwrap();
    let plan: TestPlan = serde_json::from_str(&text).unwrap();
    let (p, d, f) = device(name);
    let boards = boards(&p, &d, &f, &plan, &sheet);
    assert!(boards.len() > 4, "only {} boards", boards.len());
    assert_eq!(boards[0]["step"], Value::Null, "a good board fails: the stored plan is out of date");

    let dir = std::env::temp_dir().join(format!("nihilo-operator-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("plan.json"), &text).unwrap();
    std::fs::write(dir.join("boards.json"), serde_json::to_vec_pretty(&boards).unwrap()).unwrap();
    let Ok(out) =
        Command::new("python3").arg(here("tests/operator/play.py")).arg(&dir).args(tests).env("PYTHONDONTWRITEBYTECODE", "1").output()
    else {
        println!("Python is not installed: nobody plays the operator");
        return;
    };
    let text = |b: &[u8]| String::from_utf8_lossy(b).to_string();
    println!("{}", text(&out.stdout));
    assert!(out.status.success(), "{}\nthe boards are in {}", text(&out.stderr), dir.display());
    std::fs::remove_dir_all(dir).unwrap();
}

/// What the script does with ports, pieces of lines and lists that no terminal shows.
#[test]
fn parts_of_the_script() {
    let mut python = Command::new("python3");
    let Ok(out) = python.arg(here("tests/operator/parts.py")).env("PYTHONDONTWRITEBYTECODE", "1").output() else {
        println!("Python is not installed: nobody looks at the script");
        return;
    };
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

/// Makes the plans in `operator`, or that of `DEVICE`.
#[test]
#[ignore = "a tool, not a test"]
fn write_the_plans() {
    let only = std::env::var("DEVICE").ok();
    for (name, file) in DEVICES.into_iter().filter(|(name, _)| only.as_ref().is_none_or(|only| only == name)) {
        write_the_plan(name, file);
    }
}

fn write_the_plan(name: &str, file: &str) {
    let (p, d, f) = device(name);
    let mut placements = Vec::new();
    for layer in Face::ALL {
        let (mut x, mut y, mut high) = (1.0, 1.0, 0.0f64);
        for (part, _) in d.real_parts().filter(|(id, _)| d.is_below(*id) == (layer == Face::Bottom)) {
            let c = d.footprint(part).courtyard;
            // The contacts of a jig need 2.4 mm from middle to middle.
            let air = if d.def(part).class == PartClass::TestPoint { 0.5 } else { 0.1 };
            if x + c.width() > d.board.width_mm {
                (x, y, high) = (1.0, y + high, 0.0);
            }
            let left = if layer == Face::Bottom { c.x1 } else { -c.x0 };
            placements.push(Placement { part, x_mm: x + left, y_mm: y - c.y0, rot_deg: 0.0, face: layer });
            x += c.width() + air;
            high = high.max(c.height() + air);
        }
    }
    placements.sort_by_key(|p| p.part);
    let l = Layout { placements, ..Layout::default() };
    let mut say = |_: &str| {};
    let mut w = Watch { progress: &mut say, cancel: &AtomicBool::new(false) };
    let plan = test_plan(&p, &d, &l, &f, &mut w).unwrap();
    let c = coverage(&p, &d, &l, &plan, &f, &mut w).unwrap();
    let text = serde_json::to_string_pretty(&sheet(&d, &l, &plan, &c)).unwrap();
    std::fs::write(here(file), text + "\n").unwrap();
}
