//! What is `loose` in the `scene` of a machine: it falls, stands, is gripped and carried, and a scenario says what it expects of it.

mod cli;

use cli::{Dir, nihilo};
use serde_json::Value;
use std::io::Write;
use std::process::{Command, Stdio};

/// A hand of two fingers on a lift, without motors: the scenario pulls at its joints.
const MACHINE: &str = r#"use board

machine Hand {
    brief "Two fingers on a lift"
    link post { box 20mm x 20mm x 500mm at 0mm 200mm 0mm; mass 5kg }
    link lift { box 160mm x 20mm x 20mm; mass 400g }
    link left { box 10mm x 20mm x 60mm at 0mm 0mm -80mm; mass 50g; FINGERL }
    link right { box 10mm x 20mm x 60mm at 0mm 0mm -80mm; mass 50g; FINGERR }
    joint up from post to lift { slide z; at 0mm 0mm 320mm; range -20mm..150mm; damping 100Ns/m }
    joint close_left from lift to left { slide x; at -60mm 0mm 0mm; range 0mm..40mm; damping 10Ns/m }
    joint close_right from lift to right { slide -1 0 0; at 60mm 0mm 0mm; range 0mm..40mm; damping 10Ns/m }
    board: Board { on post at 0mm 200mm 500mm; mass 4g; with s }
    SCENE
}
"#;

const LEFT: &str = "pad 2mm at 3mm -6mm -70mm; pad 2mm at 3mm 6mm -70mm; pad 2mm at 3mm -6mm -40mm; pad 2mm at 3mm 6mm -40mm";
const SCENE: &str = "scene {
        friction 0.5
        link table { box 400mm x 300mm x 20mm; at 0mm 0mm 180mm }
        link cup { cylinder 70mm x 95mm; mass 120g; loose at 0mm 0mm 200mm }
    }";

fn machine(fingers: bool, scene: &str, scenarios: &str) -> String {
    let (left, right) = if fingers { (LEFT.to_string(), LEFT.replace("at 3mm", "at -3mm")) } else { Default::default() };
    MACHINE.replace("FINGERL", &left).replace("FINGERR", &right).replace("SCENE", scene) + scenarios
}

fn project(name: &str, machine: &str) -> Dir {
    let dir = Dir::new(name);
    let write = |name: &str, text: &str| {
        let path = dir.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("nihilo.toml", "[machine]\nname = \"hand\"\nversion = \"0.1.0\"\n\n[machine.devices]\nboard = \"board\"\n");
    write("board/nihilo.toml", "[device]\nname = \"board\"\nversion = \"0.1.0\"\nhardware = \"hw/main.nhl\"\n");
    let board = "use passive, world/bench-supply\ndevice Board {\n    net GND ground\n    net VCC 3.3V\n    VCC -- r: Res(1k) -- GND\n    harness {\n        s: BenchSupply\n        s.P -- VCC\n        s.N -- GND\n    }\n}\n";
    write("board/hw/main.nhl", board);
    write("hw/main.nhl", machine);
    dir
}

fn played(name: &str, machine: &str, command: &str) -> (Value, Dir) {
    let dir = project(name, machine);
    (nihilo(&dir.0, &[command]), dir)
}

/// By scenario, whether each expectation held and what was seen.
fn checks(v: &Value, run: usize) -> Vec<(bool, String)> {
    let checks = v["result"]["runs"][run]["checks"].as_array().unwrap_or_else(|| panic!("{v:#}"));
    checks.iter().map(|c| (c["passed"].as_bool().unwrap(), c["measured"].as_str().unwrap().to_string())).collect()
}

fn said<'a>(v: &'a Value, code: &str) -> Vec<&'a str> {
    let all = v["diagnostics"].as_array().unwrap().iter().filter(|d| d["code"] == code);
    all.map(|d| d["message"].as_str().unwrap()).collect()
}

/// The fingers close with 3 N each, the lift takes 7 N more than it all weighs and rises with up to 70 mm/s.
const FETCHES: &str = "
scenario fetches for 2s {
    load up 4.905N
    load close_left 3N
    load close_right 3N
    at 800ms load up 13.08N
    expect left touches cup by 600ms
    expect left touches cup 2.7N..3.3N from 700ms
    expect cup touches table to 700ms
    expect cup never touches table from 1s
    expect height cup 199.9mm..200.1mm to 800ms
    expect height cup 260mm.. by 2s
    expect tilt cup ..1deg
    expect ahead cup -1mm..1mm
}
scenario pulls-too-little for 1.3s {
    load up 4.905N
    load close_left 700mN
    load close_right 700mN
    at 800ms load up 13.08N
    expect left touches cup by 800ms
    expect height cup 199mm..201mm
}
";

#[test]
fn a_hand_takes_a_cup_from_the_table() {
    let (v, dir) = played("things-fetches", &machine(true, SCENE, FETCHES), "sim");
    let all = [checks(&v, 0), checks(&v, 1)].concat();
    all.iter().for_each(|c| println!("{c:?}"));
    assert!(all.iter().all(|c| c.0) && all.len() == 10 && v["ok"] == true, "{v:#}");
    assert!(said(&v, "J026").is_empty(), "{v:#}");
    let table = std::fs::read_to_string(dir.0.join("build/sim/fetches/motion.csv")).unwrap();
    let (head, last) = (table.lines().next().unwrap(), table.lines().last().unwrap());
    let column = head.split(',').position(|c| c == "cup.z").unwrap_or_else(|| panic!("{head}"));
    assert!(last.split(',').nth(column).unwrap().parse::<f64>().unwrap() > 0.26, "{head}\n{last}");
}

#[test]
fn a_scenario_puts_pushes_and_watches_things() {
    // Pushed by 0.3 N at its foot it stays, by 1 N it slides, and pushed hard at its rim it tips: 120 g, friction 0.5, 0.59 N.
    let story = "
scenario pushed for 1s {
    place cup at 100mm 50mm 200mm turn z 30deg
    at 100ms push cup 300mN 0N 0N at 0mm 0mm 0mm for 300ms
    at 500ms push cup 0N -1N 0N at 0mm 0mm 0mm for 100ms
    expect ahead cup 99.9mm..100.1mm to 500ms
    expect aside cup ..45mm by 1s
    expect tilt cup ..1deg
}
scenario knocked for 1s {
    place cup at 0mm 80mm 200mm
    at 100ms push cup -1N 0N 0N at 0mm 0mm 95mm for 400ms
    expect tilt cup 80deg.. by 1s
}
";
    let (v, _) =
        played("things-pushed", &machine(true, &SCENE.replace("friction 0.5", "friction 0.5\n friction cup table 0.45"), story), "sim");
    let all = [checks(&v, 0), checks(&v, 1)].concat();
    all.iter().for_each(|c| println!("{c:?}"));
    assert!(all.iter().all(|c| c.0) && all.len() == 4, "{v:#}");
}

/// Fingers without pads go through the cup, and a plank lies on rails as on air: both are said, so that nobody believes the rest.
#[test]
fn what_passes_through_is_told() {
    let story = "\nscenario closes for 500ms { load close_left 3N }\n";
    let (v, _) = played("things-through", &machine(false, SCENE, story), "sim");
    let hits = said(&v, "J026");
    assert!(v["ok"] == false && hits.len() == 1 && hits[0].contains("left hits cup at"), "{v:#}");

    let rails = "scene {
        friction 0.5
        link one { box 10mm x 400mm x 20mm; at -80mm 0mm 0mm }
        link two { box 10mm x 400mm x 20mm; at 80mm 0mm 0mm }
        link plank { box 400mm x 60mm x 10mm; mass 200g; loose at 0mm 0mm 21mm }
    }";
    let (v, _) = played("things-rails", &machine(true, rails, "\nscenario lies for 300ms { }\n"), "sim");
    let hits = said(&v, "J026");
    assert!(v["ok"] == false && hits.iter().any(|h| h.contains("plank hits one at")), "{v:#}");
}

#[test]
fn check_says_what_cannot_be() {
    let first = |name: &str, fingers: bool, scene: &str, story: &str| {
        let (v, _) = played(name, &machine(fingers, scene, story), "check");
        let d = v["diagnostics"].as_array().unwrap().iter().find(|d| d["severity"] != "note" && d["code"] != "S001").cloned();
        d.map(|d| format!("{} {}", d["code"].as_str().unwrap(), d["message"].as_str().unwrap())).unwrap_or_else(|| format!("{v:#}"))
    };
    let cup = |more: &str| SCENE.replace("loose at 0mm 0mm 200mm", more);
    let story = |line: &str| format!("\nscenario s for 1s {{ {line} }}\n");
    for (i, (fingers, scene, line, wanted)) in [
        (true, cup("loose at 0mm 0mm 190mm"), "", "J047 cup and table stand in each other"),
        (true, cup("loose at 900mm 0mm 200mm"), "", "J046 there is nothing under `cup` at 200 mm"),
        (false, SCENE.into(), "", "J045 nothing of the machine can touch `cup`"),
        (true, cup("loose at 0mm 0mm 200mm; at 0mm 0mm 0mm"), "", "E031 `cup` stands at two places"),
        (true, cup("loose"), "", "E022 where is `cup` at the beginning?"),
        (true, cup("at 0mm 0mm 200mm"), "", "E020 `mass` says nothing about what no force moves"),
        (true, SCENE.replace("mass 120g; ", ""), "", "E022 nobody knows what `cup` weighs"),
        (true, SCENE.replace("friction 0.5", "friction 0.5; friction left table 0.3; friction table left 0.4"), "", "E041 this friction"),
        (true, SCENE.replace("friction 0.5", "friction 0.5; friction lift cup 0.3"), "", "E070 `lift` has no `pad`"),
        (true, SCENE.into(), "expect left touches right by 1s", "E070 `left` and `right` are both of the machine"),
        (true, SCENE.into(), "expect table touches cup never", "E021"),
        (true, SCENE.into(), "expect height table 1mm.. by 1s", "E070 nothing moves `table`"),
        (true, SCENE.into(), "expect left touches ground by 1s", "E040 there is no link `ground`"),
        (true, SCENE.into(), "place table at 0mm 0mm 0mm", "E070 only what is `loose`"),
        (true, SCENE.into(), "at 500ms { place cup at 0mm 0mm 0mm }", "E070 things are put somewhere before"),
    ]
    .into_iter()
    .enumerate()
    {
        let said = first(&format!("things-check-{i}"), fingers, &scene, &story(line));
        assert!(said.starts_with(wanted), "{i}: {said}");
    }
}

/// A program outside puts things somewhere, pushes them, and hears where they are and what touches what.
#[test]
fn a_program_moves_things() {
    let dir = project("things-step", &machine(true, SCENE, ""));
    let asks = [
        // Falls by a millimetre, and lies.
        r#"{"do":"touch","place":{"cup":{"at":[0.1,0.05,0.201],"turn":[1,0,0,0]}},"load":{"up":4.905}}"#,
        r#"{"do":"step","seconds":0.2}"#,
        // 1 N against a friction of 0.59 N.
        r#"{"do":"touch","push":{"cup":{"newtons":[0,-1,0],"at_mm":[0,0,0]}}}"#,
        r#"{"do":"step","seconds":0.1}"#,
        r#"{"do":"touch","place":{"cup":{"at":[0,0,0.2]}},"push":{"cup":{"newtons":[0,0,0],"at_mm":[0,0,0]}},"load":{"close_left":3,"close_right":3}}"#,
        r#"{"do":"step","seconds":0.5}"#,
        r#"{"do":"touch","place":{"cup":0.2}}"#,
        r#"{"do":"touch","place":{"cap":{"at":[0,0,0.2]}}}"#,
        r#"{"do":"touch","place":{"cup":{"at":[0,0,0.2],"turn":[0,0,0,0]}}}"#,
    ];
    let mut child = Command::new(env!("CARGO_BIN_EXE_nihilo"))
        .current_dir(&dir.0)
        .arg("step")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all((asks.join("\n") + "\n").as_bytes()).unwrap();
    let text = String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap();
    let said: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(said.len(), asks.len() + 1, "{text}");

    let has = |id: &str| said[0]["things"].as_array().unwrap().iter().any(|t| t["id"] == id);
    assert!(["thing cup", "place cup", "height cup", "touch left cup", "touch right cup"].iter().all(|id| has(id)), "{}", said[0]);
    assert!(!has("touch lift cup") && !has("place table"), "{}", said[0]);

    let at = |i: usize| [0, 1, 2].map(|k| said[i]["things"]["cup"]["at"][k].as_f64().unwrap());
    let presses = |i: usize, a: &str, b: &str| {
        let all = said[i]["touching"].as_array().unwrap();
        all.iter().filter(|t| t["of"] == serde_json::json!([a, b])).map(|t| t["newtons"].as_f64().unwrap()).sum::<f64>()
    };
    let near = |a: [f64; 3], b: [f64; 3], by: f64| assert!((0..3).all(|k| (a[k] - b[k]).abs() < by), "{a:?} {b:?}");
    // It is there at once, and then on the table with its weight.
    near(at(1), [0.1, 0.05, 0.201], 1e-9);
    near(at(2), [0.1, 0.05, 0.2], 2e-4);
    assert!((presses(2, "table", "cup") - 0.12 * 9.81).abs() < 0.02, "{}", said[2]);
    // s = a t^2 / 2 with a = (1 N - 0.5 m g) / m
    let slid = 0.5 * (1.0 / 0.12 - 0.5 * 9.81) * 0.01;
    near(at(4), [0.1, 0.05 - slid, 0.2], 6e-4);
    assert!((presses(6, "left", "cup") - 3.0).abs() < 0.3, "{}", said[6]);
    for (i, says) in [(7, "cup"), (8, "there is no thing `cap`"), (9, "turned by nothing")] {
        assert!(said[i]["error"][0]["message"].as_str().is_some_and(|m| m.contains(says)), "{}", said[i]);
    }
}
