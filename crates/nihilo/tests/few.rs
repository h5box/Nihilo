//! The machine that a page brings, of joints that are a few numbers each: the arm and the made-up body of 32 joints.

mod cli;

use cli::{Dir, copied, driven, nihilo};
use serde_json::Value;
use std::path::Path;
use std::process::Command;

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("no number: {v}"))
}

/// Makes the page and plays it. None without Node.
fn played(at: &Path, scenario: &str) -> Option<Value> {
    let v = nihilo(at, &["view", "--page"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let told = driven(at, scenario, None)?;
    println!("{scenario}: {:.0} times as fast as the clock in node", number(&told["pace"]));
    assert_eq!(told["ended"], scenario);
    Some(told)
}

/// What stands in the row of this moment.
fn row(told: &Value, at: f64) -> Vec<f64> {
    let rows = told["rows"].as_array().unwrap();
    let row = rows.iter().find(|r| (number(&r[0]) - at).abs() < 1e-6).unwrap_or_else(|| panic!("nothing at {at} s"));
    row.as_array().unwrap().iter().map(number).collect()
}

#[test]
fn the_arm_gets_where_it_is_sent() {
    let dir = Dir::new("few-arm");
    let arm = copied(&dir, "arm6");
    let Some(told) = played(&arm, "move") else { return };
    assert!(number(&told["pace"]) > 2.0 && told["beyond"].as_array().unwrap().is_empty(), "{} {}", told["pace"], told["beyond"]);
    let cells = row(&told, 1.19);
    for (joint, to) in [20.0, 25.0, -30.0, 20.0, 15.0, 30.0].into_iter().enumerate() {
        let at = cells[1 + joint].to_degrees();
        assert!((at - to).abs() < 0.5, "joint {joint} at {at} instead of {to}");
    }
    // How far each is from its joint in full stands with its numbers. A servo: less than a step of its encoder.
    let apart = |i: usize| number(&told["joints"][i]["apart"]).to_degrees();
    assert!((0.1..1.0).contains(&apart(0)) && (0.01..360.0 / 4096.0).contains(&apart(3)), "{} {}", apart(0), apart(3));
    assert!(told["joints"][2]["fed_by_cable"] == true && told["joints"][3]["stops"] == false, "{:#}", told["joints"]);
}

#[test]
fn a_body_of_32_joints_keeps_on_its_feet_twice_as_fast_as_the_clock() {
    let dir = Dir::new("few-skeleton");
    let body = copied(&dir, "skeleton");
    let Some(told) = played(&body, "squat") else { return };
    assert!(number(&told["pace"]) > 2.0 && told["count"] == 32 && told["beyond"].as_array().unwrap().is_empty(), "{}", told["pace"]);
    let height = |t: f64| row(&told, t)[1 + 32 + 2];
    // Two bones of 320 mm, each leaning by 20 degrees: that is how far it goes down.
    let down = 0.64 * (1.0 - 20f64.to_radians().cos());
    assert!((height(0.4) - height(2.9) - down).abs() < 0.003, "{} {down}", height(2.9));
    assert!((height(9.9) - height(0.4)).abs() < 0.002, "it stands again");

    // Nobody has compared the full joint behind twice its gear, and the page says so.
    let joints = told["joints"].as_array().unwrap();
    let apart = |name: &str| joints.iter().find(|j| j["name"] == name).unwrap()["apart"].is_null();
    assert!(apart("left_knee") && !apart("left_elbow"));

    // An arm that is thrown up faster than its numbers were made for is named.
    let toml = std::fs::read_to_string(body.join("joints.toml")).unwrap();
    let faster = toml.replace("speed = 1.5\n", "speed = 4.5\nfast = 6\n");
    let faster = faster.replace("acceleration = 8", "acceleration = 40").replace("jerk = 100", "jerk = 1000");
    std::fs::write(body.join("joints.toml"), faster).unwrap();
    let told = played(&body, "squat").unwrap();
    let beyond = told["beyond"].as_array().unwrap();
    assert!(
        !beyond.is_empty() && beyond.contains(&told["joints"][number(&told["first"]["joint"]) as usize]["name"]),
        "{} {}",
        told["beyond"],
        told["first"]
    );
}

/// Let go on its toes it falls on its face and lies on the floor, not in it.
#[test]
fn whoever_falls_lies_on_the_floor() {
    let dir = Dir::new("few-fall");
    let body = copied(&dir, "skeleton");
    let main = body.join("hw/main.nhl");
    let source = std::fs::read_to_string(&main).unwrap();
    let (machine, _) = source.split_once("// Down on its knees").unwrap();
    let fall = "scenario fall for 5s {\n    pose left_ankle_pitch 12deg\n    pose right_ankle_pitch 12deg\n    at 300ms stop\n}\n";
    std::fs::write(&main, format!("{machine}{fall}")).unwrap();
    let Some(told) = played(&body, "fall") else { return };
    assert!(number(&told["pace"]) > 1.0, "{}", told["pace"]);
    let last = row(&told, 5.0);
    let [_, _, z, w, x, y, q] = last[33..] else { panic!("{last:?}") };
    // The balls of its pelvis have a radius of 50 mm.
    assert!((0.045..0.3).contains(&z), "its pelvis is {z} m above the floor");
    // Where its z axis points: it lies.
    assert!((w * w + q * q - x * x - y * y).abs() < 0.5, "{last:?}");
}

/// Whoever pulls at the arm on the page, sends a joint somewhere or stops it sees it do that.
#[test]
fn hands_on_the_page() {
    let ask = "require('fs').accessSync(require('playwright').chromium.executablePath())";
    if !Command::new("node").args(["-e", ask]).output().is_ok_and(|o| o.status.success()) {
        println!("node, Playwright or its Chromium is not installed: nobody has touched the page");
        return;
    }
    let dir = Dir::new("few-hands");
    let arm = copied(&dir, "arm6");
    // The table of the example has all that the page says out of the source.
    let v = nihilo(&arm, &["view", "--page", "--words", "words.zh.csv"]);
    assert!(v["ok"] == true && !v["diagnostics"].to_string().contains("M020"), "{v:#}");
    let hands = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/own/hands.mjs");
    let out = Command::new("node").arg(hands).arg(arm.join("build/page.html")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let problems: Vec<String> = serde_json::from_slice(&out.stdout).unwrap();
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn what_is_wrong_in_the_plan_is_said() {
    let dir = Dir::new("few-wrong");
    let arm = copied(&dir, "arm6");
    let (plan, numbers) = (arm.join("joints.toml"), arm.join("hub/servo.json"));
    let (good, good_numbers) = (std::fs::read_to_string(&plan).unwrap(), std::fs::read_to_string(&numbers).unwrap());
    let said = || -> (String, String) {
        let v = nihilo(&arm, &["view", "--page"]);
        let d = &v["diagnostics"].as_array().unwrap().iter().find(|d| d["severity"] == "error").unwrap_or_else(|| panic!("{v:#}"));
        (d["code"].as_str().unwrap().into(), d["message"].as_str().unwrap().into())
    };
    for (old, new, code, word) in [
        ("roll = \"wrist\"", "", "B010", "`roll`"),
        ("roll = \"wrist\"", "roll = \"writs\"", "B010", "`writs`"),
        ("roll = \"wrist\"", "roll = \"wrist\"\nrol = \"wrist\"", "B010", "`rol`"),
        ("kp = 120", "", "B010", "`kp`"),
        ("kp = 120", "kp = -1", "B010", "`drive`"),
        ("speed = 1.2", "speed = 1.2\nkp = 3", "B010", "`wrist`"),
        ("bus = \"joints\"", "bus = \"joint\"", "B010", "bus joint"),
        ("every = 0.002", "every = 0", "B010", "`every`"),
        ("every = 0.002", "evry = 0.002", "B010", "evry"),
        ("weight = true", "motor = { ratio = 1, rotor = 1, efficiency = 1 }", "B010", "`drive`"),
        ("hub/servo.json", "hub/servos.json", "B010", "hub/servos.json"),
        ("volts = 12", "volts = 0", "B010", "`wrist`"),
        ("late = 0.00035", "late = 0.02", "B005", "`nod`"),
    ] {
        assert!(good.contains(old), "{old}");
        std::fs::write(&plan, good.replace(old, new)).unwrap();
        let (c, message) = said();
        assert!(c == code && message.contains(word), "{new}: {c} {message}");
    }
    std::fs::write(&plan, &good).unwrap();
    assert!(good_numbers.contains("\"ohms\""));
    std::fs::write(&numbers, good_numbers.replace("\"ohms\"", "\"ohm\"")).unwrap();
    assert_eq!(said().0, "B011");
    std::fs::write(&numbers, good_numbers).unwrap();
    std::fs::rename(&plan, arm.join("watch.toml")).unwrap();
    assert!(said().1.contains("`watch.toml` is called joints.toml now"));
}
