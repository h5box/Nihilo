//! `nihilo watch --judge`: a program of its own, for `watch` measures how fast it is, and this one takes all cores.

mod cli;

use cli::{Dir, copied, nihilo};
use serde_json::Value;

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("no number: {v}"))
}

/// Laid flat its shoulder carries the arm. With 5 kg at the end it cannot, and the full joint says so as well: it was there on its own, with
/// its board, its firmware and what the arm did to it.
#[test]
fn the_full_joint_judges_the_second_that_was_watched() {
    let dir = Dir::new("watch-judge");
    let arm = copied(&dir, "arm6");
    let plan = "\n[plans.flat]\nseconds = 2.2\ngo = [{ at = 0.42, to = { shoulder = 88 } }]\n";
    let toml = std::fs::read_to_string(arm.join("watch.toml")).unwrap();
    std::fs::write(arm.join("watch.toml"), toml + plan).unwrap();
    let judged = |ok: bool| -> Value {
        let v = nihilo(&arm, &["watch", "flat", "--judge", "shoulder"]);
        assert_eq!(v["ok"], ok, "{v:#}");
        let one = &v["result"]["plans"][0];
        assert_eq!(one["judged"]["passed"], ok, "{one:#}");
        assert!(v["result"]["only"].as_str().unwrap().contains("Nothing here says that anything passes"), "{v:#}");
        one.clone()
    };
    // The torque that the joint tells in its last 0.2 s, and that of the watched one in the same time.
    let carried = || -> f64 {
        let log = std::fs::read_to_string(arm.join("build/judge/shoulder/build/sim/seconds/bench/hub.txt")).unwrap();
        let told: Vec<f64> = log.lines().filter_map(|l| l.strip_prefix("181##1")).map(|l| byte_pair(l, 8)).collect();
        told[told.len() - 100..].iter().sum::<f64>() / 100.0
    };
    let watched = |to: f64| -> f64 {
        let table = std::fs::read_to_string(arm.join("build/watch/flat/motion.csv")).unwrap();
        let mut lines = table.lines();
        let at = lines.next().unwrap().split(',').position(|n| n == "shoulder.torque").unwrap();
        let rows = lines.map(|l| l.split(',').map(|x| x.parse::<f64>().unwrap()).collect::<Vec<_>>());
        let last: Vec<f64> = rows.filter(|r| r[0] > to - 0.2 && r[0] <= to + 1e-9).map(|r| r[at]).collect();
        last.iter().sum::<f64>() / last.len() as f64
    };
    let light = judged(true);
    assert!(light["beyond"].as_array().unwrap().is_empty() && number(&light["judged"]["radians"]) < 1f64.to_radians(), "{light:#}");
    let watched = watched(number(&light["judged"]["to"]));
    assert!((carried() - watched).abs() < 0.15, "{} {watched}", carried());

    let source = std::fs::read_to_string(arm.join("hw/main.nhl")).unwrap();
    let heavy = source.replace("body Fore; mass 213g", "body Fore; mass 5000g");
    assert_ne!(heavy, source);
    std::fs::write(arm.join("hw/main.nhl"), heavy).unwrap();
    let heavy = judged(false);
    assert_eq!(heavy["beyond"][0]["joint"], "shoulder", "{heavy:#}");
    assert!((carried() + 8.0).abs() < 0.05, "{}", carried());

    // One that nobody has in full.
    let v = nihilo(&arm, &["watch", "flat", "--judge", "nod"]);
    assert!(v["ok"] == false && v.to_string().contains("B012"), "{v:#}");
}

/// Nobody has named a joint: the hardest pressed one is played. It sits behind 30:1 and has no board in the source, so the shaft of the joint
/// behind 15:1 goes the same way with half of the torque.
#[test]
fn the_hardest_pressed_joint_is_found_and_played_behind_another_gear() {
    let dir = Dir::new("watch-judge-any");
    let body = copied(&dir, "skeleton");
    let v = nihilo(&body, &["watch", "squat", "--judge"]);
    let one = &v["result"]["plans"][0]["judged"];
    assert!(v["ok"] == true && one["passed"] == true && number(&one["radians"]) < 1f64.to_radians(), "{v:#}");
    let name = one["joint"].as_str().unwrap();
    let table = std::fs::read_to_string(body.join("build/watch/squat/motion.csv")).unwrap();
    let mut lines = table.lines();
    let names: Vec<&str> = lines.next().unwrap().split(',').collect();
    let most = |of: &str, quantity: &str, rows: std::str::Lines<'_>| -> f64 {
        let at = names.iter().position(|n| *n == format!("{of}.{quantity}")).unwrap();
        rows.map(|l| l.split(',').nth(at).unwrap().parse::<f64>().unwrap().abs()).fold(0.0, f64::max)
    };
    // Its torque is the greatest of all that sit behind the same gear.
    let legs = ["hip_pitch", "knee", "ankle_pitch"].iter().flat_map(|j| ["left", "right"].map(|side| format!("{side}_{j}")));
    let greatest = legs.map(|j| most(&j, "torque", lines.clone())).fold(0.0, f64::max);
    assert!((most(name, "torque", lines.clone()) - greatest).abs() < 0.02 * greatest, "{name} {greatest}");
    let told = |file: &str, frame: &str| -> f64 {
        let log = std::fs::read_to_string(body.join(format!("build/judge/{name}/{file}"))).unwrap();
        log.lines().filter_map(|l| l.strip_prefix(frame)).map(|l| byte_pair(l, 8).abs()).fold(0.0, f64::max)
    };
    let half = told("build/sim/seconds/bench/hub.txt", "181##1");
    assert!((half - greatest / 2.0).abs() < 0.1 * greatest, "{half} {greatest}");
}

/// i16 in hundredths out of hexadecimal bytes, the lowest first.
fn byte_pair(hex: &str, at: usize) -> f64 {
    let byte = |i: usize| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
    f64::from(i16::from_le_bytes([byte(at), byte(at + 1)])) / 100.0
}
