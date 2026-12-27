//! `nihilo watch` on the arm and on the made-up body of 32 joints.

mod cli;

use cli::{Dir, nihilo};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

/// `project` with what it takes from the directories beside it, without what was built there.
fn copied(dir: &Dir, project: &str) -> PathBuf {
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap().map(|e| e.unwrap()) {
            let (at, name) = (e.path(), e.file_name());
            if at.is_dir() && name != "build" {
                copy(&at, &to.join(name));
            } else if at.is_file() {
                std::fs::copy(&at, to.join(name)).unwrap();
            }
        }
    }
    for p in [project, "joint24"] {
        copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(p), &dir.0.join(p));
    }
    dir.0.join(project)
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("no number: {v}"))
}

#[test]
fn the_arm_moves_faster_than_the_clock_and_says_that_it_proves_nothing() {
    let dir = Dir::new("watch-arm");
    let arm = copied(&dir, "arm6");
    let v = nihilo(&arm, &["watch"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let plan = &v["result"]["plans"][0];
    assert!(plan["plan"] == "move" && plan["unsolved"] == 0 && number(&plan["pace"]) > 2.0, "{v:#}");
    assert!(plan["beyond"].as_array().unwrap().is_empty(), "{plan:#}");
    let read = |file: &str| std::fs::read_to_string(arm.join("build/watch").join(file)).unwrap();
    for said in [v["result"]["only"].as_str().unwrap(), &read("move/film.html"), &read("watch.json")] {
        assert!(said.contains("Only to be looked at"), "{}", &said[..said.len().min(300)]);
    }
    let still: Value = serde_json::from_str(&read("watch.json")).unwrap();
    let apart = number(&still["joints"][0]["apart"]).to_degrees();
    assert!(
        (0.1..1.0).contains(&apart)
            && still["joints"][3]["apart"].is_null()
            && still["joints"][2]["fed_by_cable"] == true
            && still["joints"][3]["stops"] == false,
        "{still:#}"
    );

    // It gets where `move` of its source wants it, and is told what is far from it.
    let way = read("move/motion.csv");
    let row = way.lines().find(|l| l.starts_with("1.190000")).unwrap();
    let cells: Vec<f64> = row.split(',').map(|x| x.parse().unwrap()).collect();
    for (joint, to) in [20.0, 25.0, -30.0, 20.0, 15.0, 30.0].into_iter().enumerate() {
        let at = cells[1 + 3 * joint].to_degrees();
        assert!((at - to).abs() < 0.5, "joint {joint} at {at} instead of {to}");
    }
    // The same again gives the same bytes, and is nowhere from itself.
    std::fs::write(arm.join("before.csv"), &way).unwrap();
    let v = nihilo(&arm, &["watch", "move", "--against", "before.csv"]);
    assert_eq!(read("move/motion.csv"), way);
    assert!(number(&v["result"]["plans"][0]["against"]["metres"]) < 1e-5, "{v:#}");
    // A tenth of a degree at the shoulder is some 0.6 mm at the hand, and is seen.
    let turned = way.lines().enumerate().map(|(i, l)| {
        let mut cells: Vec<String> = l.split(',').map(String::from).collect();
        if i > 0 {
            cells[4] = format!("{:.6}", cells[4].parse::<f64>().unwrap() + 0.1f64.to_radians());
        }
        cells.join(",") + "\n"
    });
    std::fs::write(arm.join("turned.csv"), turned.collect::<String>()).unwrap();
    let v = nihilo(&arm, &["watch", "move", "--against", "turned.csv"]);
    let against = &v["result"]["plans"][0]["against"];
    let far = number(&against["metres"]);
    assert!(against["link"] == "grip" && (0.0004..0.0008).contains(&far), "{against:#}");
    assert!((number(&against["joints"]["shoulder"]).to_degrees() - 0.1).abs() < 1e-3, "{against:#}");
}

/// The page brings the machine as WebAssembly: it moves as the one that this computer runs, step by step.
#[test]
fn the_page_has_the_same_machine() {
    if Command::new("node").arg("--version").output().is_err() {
        println!("node is not installed: nobody has played the page");
        return;
    }
    let dir = Dir::new("watch-page");
    for (project, plan) in [("arm6", "move"), ("skeleton", "squat")] {
        let at = copied(&dir, project);
        let v = nihilo(&at, &["watch", "--words", "words.zh.csv"]);
        assert!(v["ok"] == true && !v["diagnostics"].to_string().contains("M020"), "{v:#}");
        let play = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/watch/play.mjs");
        let out = Command::new("node").arg(play).arg(at.join("build/watch/machine.html")).arg(plan).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let told: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(told["only"], v["result"]["only"]);
        println!("{project}: {:.0} times as fast as the clock in node", number(&told["pace"]));
        let way = std::fs::read_to_string(at.join("build/watch").join(plan).join("motion.csv")).unwrap();
        let mut lines = way.lines();
        let names = lines.next().unwrap().split(',').enumerate();
        let angles: Vec<usize> = names.filter(|(_, n)| n.ends_with(".angle")).map(|(i, _)| i).collect();
        let rows = told["rows"].as_array().unwrap();
        let native: Vec<Vec<f64>> = lines.map(|l| l.split(',').map(|x| x.parse().unwrap()).collect()).collect();
        assert!(!angles.is_empty() && native.len() == rows.len(), "{} {}", native.len(), rows.len());
        let mut far = 0f64;
        for (ours, page) in native.iter().zip(rows) {
            assert!((ours[0] - number(&page[0])).abs() < 1e-5, "{} {}", ours[0], page[0]);
            for (k, i) in angles.iter().enumerate() {
                far = far.max((ours[*i] - number(&page[1 + k])).abs());
            }
        }
        println!("{project}: {far:e} rad apart");
        // Six digits stand in the table, and seven in a row of the page.
        assert!(far < 1e-5, "{project}: {far}");
    }
}

/// Whoever pulls at the arm on the page, sends a joint somewhere or stops it sees it do that.
#[test]
fn hands_on_the_page() {
    let ask = "require('fs').accessSync(require('playwright').chromium.executablePath())";
    if !Command::new("node").args(["-e", ask]).output().is_ok_and(|o| o.status.success()) {
        println!("node, Playwright or its Chromium is not installed: nobody has touched the page");
        return;
    }
    let dir = Dir::new("watch-hands");
    let arm = copied(&dir, "arm6");
    // The table of the example has all that the page says out of the source.
    let v = nihilo(&arm, &["watch", "--words", "words.zh.csv"]);
    assert!(v["ok"] == true && v["diagnostics"].as_array().unwrap().is_empty(), "{v:#}");
    let hands = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/watch/hands.mjs");
    let out = Command::new("node").arg(hands).arg(arm.join("build/watch/machine.html")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let problems: Vec<String> = serde_json::from_slice(&out.stdout).unwrap();
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn a_body_of_32_joints_keeps_on_its_feet_twice_as_fast_as_the_clock() {
    let dir = Dir::new("watch-skeleton");
    let body = copied(&dir, "skeleton");
    let v = nihilo(&body, &["watch"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let plan = &v["result"]["plans"][0];
    println!("{} times as fast as the clock", plan["pace"]);
    assert!(number(&plan["pace"]) > 2.0 && plan["unsolved"] == 0, "{plan:#}");
    let way = std::fs::read_to_string(body.join("build/watch/squat/motion.csv")).unwrap();
    let names: Vec<&str> = way.lines().next().unwrap().split(',').collect();
    assert_eq!(names.iter().filter(|n| n.ends_with(".angle")).count(), 32);
    let z = names.iter().position(|n| *n == "base.z").unwrap();
    let height = |t: &str| way.lines().find(|l| l.starts_with(t)).unwrap().split(',').nth(z).unwrap().parse::<f64>().unwrap();
    // Two bones of 320 mm, each leaning by 20 degrees: that is how far it goes down.
    let down = 0.64 * (1.0 - 20f64.to_radians().cos());
    assert!((height("0.400000") - height("2.900000") - down).abs() < 0.003, "{} {down}", height("2.900000"));
    assert!((height("9.900000") - height("0.400000")).abs() < 0.002, "it stands again");

    // Nobody has compared the full joint behind twice its gear, and the page says so.
    let still: Value = serde_json::from_str(&std::fs::read_to_string(body.join("build/watch/watch.json")).unwrap()).unwrap();
    let apart = |name: &str| still["joints"].as_array().unwrap().iter().find(|j| j["name"] == name).unwrap()["apart"].is_null();
    assert!(apart("left_knee") && !apart("left_elbow"));

    // An arm that is thrown up faster than its numbers were made for: named, with its second and the way back to the full joint.
    assert!(plan["beyond"].as_array().unwrap().is_empty(), "{plan:#}");
    let toml = std::fs::read_to_string(body.join("watch.toml")).unwrap();
    std::fs::write(
        body.join("watch.toml"),
        toml.replace("speed = 2\n", "speed = 4.5\nfast = 6\n")
            .replace("acceleration = 8", "acceleration = 40")
            .replace("jerk = 100", "jerk = 1000"),
    )
    .unwrap();
    let v = nihilo(&body, &["watch"]);
    let plan = &v["result"]["plans"][0];
    let b = &plan["beyond"][0];
    let fast = b["beyond"].as_array().unwrap().iter().find(|x| x["what"] == "speed").unwrap_or_else(|| panic!("{plan:#}"));
    let most = number(&fast["most"]);
    let seconds = std::fs::read_to_string(body.join(b["seconds"].as_str().unwrap())).unwrap();
    let mut lines = seconds.lines();
    let names: Vec<&str> = lines.next().unwrap().split(',').collect();
    let rows: Vec<Vec<f64>> = lines.map(|l| l.split(',').map(|x| x.parse().unwrap()).collect()).collect();
    assert!(rows.len() == 2001 && (rows[1000][0] - most).abs() < 1e-6, "{} {most}", rows.len());
    let within = number(&still["joints"].as_array().unwrap().iter().find(|j| j["name"] == b["joint"]).unwrap()["within"]["speed"]);
    let speed = names.iter().position(|n| *n == "speed").unwrap();
    let fastest = rows.iter().map(|r| r[speed].abs()).fold(0.0, f64::max);
    assert!((fastest / within - number(&fast["times"])).abs() < 1e-3, "{fastest}");
}

/// Let go on its toes it falls on its face and lies on the floor, not in it.
#[test]
fn whoever_falls_lies_on_the_floor() {
    let dir = Dir::new("watch-fall");
    let body = copied(&dir, "skeleton");
    let toml = std::fs::read_to_string(body.join("watch.toml")).unwrap();
    let (kinds, _) = toml.split_once("# Down on its knees").unwrap();
    let fall =
        "[plans.fall]\nseconds = 5\nstart = { left_ankle_pitch = 12, right_ankle_pitch = 12 }\nstop = [{ at = 0.3, pressed = true }]\n";
    std::fs::write(body.join("watch.toml"), format!("{kinds}{fall}")).unwrap();
    let v = nihilo(&body, &["watch"]);
    let plan = &v["result"]["plans"][0];
    assert!(v["ok"] == true && number(&plan["pace"]) > 1.0 && plan["unsolved"] == 0, "{v:#}");
    let way = std::fs::read_to_string(body.join("build/watch/fall/motion.csv")).unwrap();
    let names: Vec<&str> = way.lines().next().unwrap().split(',').collect();
    let base = names.iter().position(|n| *n == "base.x").unwrap();
    let last: Vec<f64> = way.lines().last().unwrap().split(',').map(|x| x.parse().unwrap()).collect();
    let [_, _, z, w, x, y, q] = last[base..base + 7] else { panic!("{names:?}") };
    // The balls of its pelvis have a radius of 50 mm.
    assert!((0.045..0.3).contains(&z), "its pelvis is {z} m above the floor");
    // Where its z axis points: it lies.
    assert!((w * w + q * q - x * x - y * y).abs() < 0.5, "{last:?}");
}

#[test]
fn what_is_wrong_in_the_plan_is_said() {
    let dir = Dir::new("watch-wrong");
    let arm = copied(&dir, "arm6");
    let (plan, numbers) = (arm.join("watch.toml"), arm.join("hub/watched.json"));
    let (good, good_numbers) = (std::fs::read_to_string(&plan).unwrap(), std::fs::read_to_string(&numbers).unwrap());
    let said = |v: &Value| -> (String, String) {
        let d = &v["diagnostics"].as_array().unwrap().iter().find(|d| d["severity"] == "error").unwrap_or_else(|| panic!("{v:#}"));
        (d["code"].as_str().unwrap().into(), d["message"].as_str().unwrap().into())
    };
    for (old, new, code, word) in [
        ("roll = \"wrist\"", "", "B010", "`roll`"),
        ("roll = \"wrist\"", "roll = \"writs\"", "B010", "`writs`"),
        ("roll = \"wrist\"", "roll = \"wrist\"\nrol = \"wrist\"", "B010", "`rol`"),
        ("elbow = -30", "elbow = -130", "B010", "range"),
        ("kp = 120", "", "B010", "`kp`"),
        ("kp = 120", "kp = -1", "B010", "`drive`"),
        ("speed = 1.2", "speed = 1.2\nkp = 3", "B010", "`wrist`"),
        ("bus = \"joints\"", "bus = \"joint\"", "B010", "bus joint"),
        ("every = 0.002", "every = 0", "B010", "`every`"),
        ("every = 0.002", "evry = 0.002", "B010", "evry"),
        ("weight = true", "motor = { ratio = 1, rotor = 1, efficiency = 1 }", "B010", "`drive`"),
        ("hub/watched.json", "hub/watcher.json", "B010", "hub/watcher.json"),
        ("at = 1.2", "at = 0.2", "B010", "order"),
    ] {
        assert!(good.contains(old), "{old}");
        std::fs::write(&plan, good.replace(old, new)).unwrap();
        let (c, message) = said(&nihilo(&arm, &["watch"]));
        assert!(c == code && message.contains(word), "{new}: {c} {message}");
    }
    std::fs::write(&plan, &good).unwrap();
    std::fs::write(&numbers, good_numbers.replace("\"copper\"", "\"cooper\"")).unwrap();
    assert_eq!(said(&nihilo(&arm, &["watch"])).0, "B011");
    std::fs::write(&numbers, good_numbers).unwrap();
    assert!(said(&nihilo(&arm, &["watch", "mov"])).1.contains("mov"));
    assert_eq!(said(&nihilo(&arm, &["watch", "--against", "x.csv"])).0, "T002");
    std::fs::remove_file(&plan).unwrap();
    assert_eq!(said(&nihilo(&arm, &["watch"])).0, "B010");
    assert_eq!(said(&nihilo(&arm.join("hub"), &["watch"])).0, "E002");
}
