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
    // The torque that the joint tells at the end, when nothing moves any more: with the 0.78 of its gear it is what hangs on it.
    let carried = || -> f64 {
        let log = std::fs::read_to_string(arm.join("build/judge/shoulder/build/sim/seconds/bench/hub.txt")).unwrap();
        let told: Vec<f64> = log.lines().filter_map(|l| l.strip_prefix("181##1")).map(|l| byte_pair(l, 8)).collect();
        told[told.len() - 100..].iter().sum::<f64>() / 100.0
    };
    let watched = || -> f64 {
        let table = std::fs::read_to_string(arm.join("build/watch/flat/motion.csv")).unwrap();
        let at = table.lines().next().unwrap().split(',').position(|n| n == "shoulder.torque").unwrap();
        let row = table.lines().find(|l| l.starts_with("1.800000,")).unwrap();
        row.split(',').nth(at).unwrap().parse().unwrap()
    };
    let light = judged(true);
    assert!(light["beyond"].as_array().unwrap().is_empty() && number(&light["judged"]["radians"]) < 1f64.to_radians(), "{light:#}");
    assert!((carried() - watched()).abs() < 0.15, "{} {}", carried(), watched());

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

/// i16 in hundredths out of hexadecimal bytes, the lowest first.
fn byte_pair(hex: &str, at: usize) -> f64 {
    let byte = |i: usize| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
    f64::from(i16::from_le_bytes([byte(at), byte(at + 1)])) / 100.0
}
