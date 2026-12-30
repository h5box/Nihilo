//! `expect head/eye sees cup by 2s` of a machine, held against triangles that can be drawn on paper.

mod cli;

use cli::{Dir, nihilo};
use serde_json::Value;

/// A camera that looks along +x with +z up, and a cup that turns about it at 400 mm, faster and faster: it begins at the right, beyond the edge.
const MACHINE: &str = r#"use eye board

machine Watches {
    brief "A camera and a cup that comes round"
    link stand { box 10mm x 10mm x 100mm at 0mm 0mm 50mm; mass 1kg }
    link cup { box 40mm x 40mm x 40mm at 400mm 0mm 0mm; mass 100g }
    joint round from stand to cup { hinge z; at 0mm 0mm 297.531mm; endless }
    // WALL
    eye: Eye { on stand at 0mm 0mm 300mm turn y 90deg turn x -90deg; mass 4g }
    board: Board { on stand at 0mm 0mm -20mm; mass 4g; with s }
}

scenario comes for 700ms {
    pose round -90deg
    at 0s load round 100mNm
    // EXPECT
}
"#;

fn run(name: &str, wall: &str, expects: &str) -> Value {
    let dir = Dir::new(name);
    let write = |name: &str, bytes: &[u8]| {
        let path = dir.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    write("nihilo.toml", b"[machine]\nname = \"watches\"\nversion = \"0.1.0\"\n\n[machine.devices]\neye = \"eye\"\nboard = \"board\"\n");
    write("eye/nihilo.toml", b"[device]\nname = \"eye\"\nversion = \"0.1.0\"\nhardware = \"hw/main.nhl\"\n");
    write("eye/hw/main.nhl", b"use sensor/camera-module-3\ndevice Eye {\n    net GND ground\n    eye: Camera3\n}\n");
    write("board/nihilo.toml", b"[device]\nname = \"board\"\nversion = \"0.1.0\"\nhardware = \"hw/main.nhl\"\n");
    let board = b"use passive, world/bench-supply\ndevice Board {\n    net GND ground\n    net VCC 3.3V\n    VCC -- r: Res(1k) -- GND\n    harness {\n        s: BenchSupply\n        s.P -- VCC\n        s.N -- GND\n    }\n}\n";
    write("board/hw/main.nhl", board);
    write("hw/main.nhl", MACHINE.replace("// WALL", wall).replace("// EXPECT", expects).as_bytes());
    nihilo(&dir.0, &["sim"])
}

/// s until the cup is where its middle is seen `slope` beside the way that the camera looks, for each millimetre ahead: evenly faster from rest.
fn comes_to(slope: f64) -> f64 {
    // The glass is 6.98 mm ahead of the axis.
    let beside = |angle: f64| 400.0 * angle.sin() / (400.0 * angle.cos() - 6.98);
    let (mut low, mut high) = (0.0_f64, 80f64.to_radians());
    for _ in 0..60 {
        let middle = f64::midpoint(low, high);
        if beside(middle) > slope { high = middle } else { low = middle }
    }
    // Of a cube about an axis beside it, kg m2.
    let inertia = 0.1 * (0.4 * 0.4 + 0.04 * 0.04 / 6.0);
    (2.0 * (90f64.to_radians() - low) * inertia / 0.1).sqrt()
}

fn check(v: &Value, i: usize) -> (bool, f64, String) {
    let c = &v["result"]["runs"][0]["checks"][i];
    let at = c["at"].as_f64().unwrap_or(f64::NAN);
    (c["passed"].as_bool().unwrap_or_else(|| panic!("{v:#}")), at, c["measured"].as_str().unwrap().into())
}

#[test]
fn a_camera_sees_what_is_in_its_picture_and_has_nothing_before_it() {
    let expects = "expect eye sees cup by 700ms\n    expect eye/eye sees cup by 300ms\n    expect eye sees cup from 600ms to 700ms\n    \
                   expect eye/eye sees cup from 400ms to 700ms";
    let v = run("sees", "", expects);
    // The maker says 66 degrees across.
    let (passed, at, _) = check(&v, 0);
    let enters = comes_to(33f64.to_radians().tan());
    assert!(passed && (at - enters).abs() < 0.002, "{at} {enters}: {v:#}");
    let (passed, _, told) = check(&v, 1);
    assert!(!passed && told.contains("cup is beyond the right edge") || told.contains("behind"), "{told}");
    assert!(enters < 0.6 && check(&v, 2).0, "{v:#}");
    let (passed, _, told) = check(&v, 3);
    assert!(!passed && told.starts_with("from 400ms on cup is beyond the right edge"), "{told}");
    assert!(v["ok"] == false);

    // A wall 200 mm ahead leaves the way free from 20 mm beside the middle on. Its far face is 201 mm ahead.
    let wall = "link wall { box 2mm x 300mm x 200mm at 200mm -170mm 300mm; mass 100g }\n    joint foot from stand to wall { fixed }";
    let v = run("sees-wall", wall, "expect eye/eye sees cup by 700ms\n    expect eye/eye sees cup from 580ms to 700ms");
    let (passed, at, _) = check(&v, 0);
    let clear = comes_to(20.0 / (201.0 - 6.98));
    assert!(passed && clear > enters + 0.02 && (at - clear).abs() < 0.002, "{at} {clear}: {v:#}");
    let (passed, _, told) = check(&v, 1);
    assert!(!passed && told.contains("wall stands before it"), "{told}");
}

#[test]
fn whoever_has_no_lens_sees_nothing() {
    let v = run("sees-not", "", "expect board/r sees cup by 700ms");
    let d = &v["diagnostics"][0];
    assert!(d["code"] == "E070" && d["message"].as_str().unwrap().contains("board/r sees nothing"), "{v:#}");
    let v = run("sees-not", "", "expect eye/eye sees cups by 700ms");
    assert!(v["diagnostics"][0]["message"].as_str().unwrap().contains("cups"), "{v:#}");
    let v = run("sees-not", "", "expect board sees cup by 700ms");
    assert!(v["diagnostics"][0]["message"].as_str().unwrap().contains("no part of it has a `lens`"), "{v:#}");
}
