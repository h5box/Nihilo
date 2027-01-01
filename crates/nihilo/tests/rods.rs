//! Two motors move a foot by two rods: `examples/two-legs/ankles`, with its boards, its bus and its program.

mod cli;

use cli::{Dir, copy, nihilo};
use serde_json::Value;
use std::path::{Path, PathBuf};

const GO: &str = "range -20deg..20deg; torque 3Nm; speed 4.9rad/s; drive board/servo1.OUT";

fn ankles(name: &str, change: impl Fn(String) -> String) -> (Dir, PathBuf) {
    let dir = Dir::new(name);
    let legs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/two-legs");
    copy(&legs.join("board"), &dir.0.join("board"));
    copy(&legs.join("ankles"), &dir.0.join("ankles"));
    let main = dir.0.join("ankles/hw/main.nhl");
    let old = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, change(old)).unwrap();
    let ankles = dir.0.join("ankles");
    (dir, ankles)
}

fn said<'a>(v: &'a Value, code: &str) -> Vec<&'a str> {
    let all = v["diagnostics"].as_array().unwrap().iter().filter(|d| d["code"] == code);
    all.map(|d| d["message"].as_str().unwrap()).collect()
}

/// Its scenarios hold what the geometry of crank, rod and foot says: a pitch of 15 degrees, a roll of asin(24 / 35 x sin 15 deg).
#[test]
fn feet_go_where_their_cranks_send_them() {
    let (_dir, at) = ankles("rods-ankles", |s| s);
    let v = nihilo(&at, &["sim"]);
    let runs = v["result"]["runs"].as_array().unwrap();
    assert!(v["ok"] == true && runs.len() == 3 && runs.iter().all(|r| r["passed"] == true), "{v:#}");
}

#[test]
fn what_rods_do_not_allow() {
    // Both cranks somewhere and the foot level: the rods of 100 mm are 24 mm x sin 10 deg too long or too short.
    let (_torn, dir) = ankles("rods-torn", |s| {
        s + "scenario torn for 100ms {\npose left_out 10deg\npose left_in 10deg\npose left_pitch 0deg\npose left_roll 0deg\n}\n"
    });
    let v = nihilo(&dir, &["sim", "torn"]);
    let all = said(&v, "J048");
    assert!(matches!(&all[..], [one] if one.contains("`torn`") && one.contains("`left_out` is 4.")), "{v:#}");

    // A foot that hardly moves holds the rod, and that the crank.
    let (_wide, wide) = ankles("rods-wide", |s| {
        assert!(s.contains(GO));
        s.replace("pose left_pitch 12deg", "pose left_pitch 2deg")
            .replace("-40deg..40deg", "-5deg..5deg")
            .replace("-30deg..30deg", "-3deg..3deg")
            .replacen(GO, &GO.replace("20deg", "60deg"), 1)
    });
    let v = nihilo(&wide, &["check"]);
    let all = said(&v, "J048");
    let out = all.iter().filter(|d| d.starts_with("left_out cannot go to "));
    // 24 mm x sin(crank) = 24 mm x sin 5 + 35 mm x sin 3, about: 9.5 deg.
    assert!(out.clone().count() == 2 && out.clone().all(|d| d.contains("from 9.") || d.contains("from -9.")), "{all:#?}");

    // Nobody gets an answer out of joints that are calculated one by one.
    assert!(
        said(&nihilo(&dir, &["sim", "--quick"]), "B010").iter().all(|d| d.contains("ties joints together") || d.contains("watched.json"))
    );
}
