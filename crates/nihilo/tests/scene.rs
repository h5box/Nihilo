//! What stands in the `scene` of a machine: it holds up pads, is hit by links, and hides things from cameras.

mod cli;

use cli::{Dir, nihilo};
use serde_json::Value;

/// A kilogram that falls along a post, without friction, from 300 mm on.
const MACHINE: &str = r#"use eye board

machine Drops {
    brief "A weight that falls onto a table"
    link post { box 10mm x 10mm x 400mm at -200mm 0mm 0mm; mass 1kg }
    link weight { box 40mm x 40mm x 40mm; mass 1kg; PAD }
    joint drop from post to weight { slide z; at 0mm 0mm 300mm; range -290mm..10mm }
    SCENE
    eye: Eye { on post at -190mm 0mm 320mm turn y 90deg turn x -90deg; mass 4g }
    board: Board { on post at -200mm 0mm 420mm; mass 4g; with s }
}

scenario falls for 1s {
    EXPECT
}
"#;

fn run(name: &str, [pad, scene, expect]: [&str; 3], command: &str) -> Value {
    played(name, &MACHINE.replace("PAD", pad).replace("SCENE", scene).replace("EXPECT", expect), command)
}

/// Without the post.
fn run_loose(name: &str, pads: &str, scene: &str, expect: &str) -> Value {
    let machine = format!(
        "use board\n\nmachine Falls {{\n    link weight {{ box 40mm x 40mm x 40mm; mass 1kg; {pads} }}\n    board: Board {{ on weight at 0mm 0mm 20mm; mass 1g; with s }}\n    {scene}\n}}\n\nscenario falls for 1s {{\n    {expect}\n}}\n"
    );
    played(name, &machine, "sim")
}

fn played(name: &str, machine: &str, command: &str) -> Value {
    let dir = Dir::new(name);
    let write = |name: &str, text: &str| {
        let path = dir.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("nihilo.toml", "[machine]\nname = \"drops\"\nversion = \"0.1.0\"\n\n[machine.devices]\neye = \"eye\"\nboard = \"board\"\n");
    write("eye/nihilo.toml", "[device]\nname = \"eye\"\nversion = \"0.1.0\"\nhardware = \"hw/main.nhl\"\n");
    write("eye/hw/main.nhl", "use sensor/camera-module-3\ndevice Eye {\n    net GND ground\n    eye: Camera3\n}\n");
    write("board/nihilo.toml", "[device]\nname = \"board\"\nversion = \"0.1.0\"\nhardware = \"hw/main.nhl\"\n");
    let board = "use passive, world/bench-supply\ndevice Board {\n    net GND ground\n    net VCC 3.3V\n    VCC -- r: Res(1k) -- GND\n    harness {\n        s: BenchSupply\n        s.P -- VCC\n        s.N -- GND\n    }\n}\n";
    write("board/hw/main.nhl", board);
    write("hw/main.nhl", machine);
    nihilo(&dir.0, &[command])
}

fn passed(v: &Value) -> Vec<bool> {
    let checks = v["result"]["runs"][0]["checks"].as_array().unwrap_or_else(|| panic!("{v:#}"));
    checks.iter().map(|c| c["passed"].as_bool().unwrap()).collect()
}

fn said<'a>(v: &'a Value, code: &str) -> Vec<&'a str> {
    let all = v["diagnostics"].as_array().unwrap().iter().filter(|d| d["code"] == code);
    all.map(|d| d["message"].as_str().unwrap()).collect()
}

const PAD: &str = "pad 5mm at 0mm 0mm 5mm";

#[test]
fn a_table_holds_up_what_has_a_pad() {
    // It falls 200 mm in the root of 2 h / g, 201.9 ms, and rests where the spring of 20 N/mm carries 9.81 N: 0.49 mm deep.
    let table = "scene { friction 0.6 stiffness 20kN/m; link table { box 300mm x 200mm x 20mm; at 0mm 0mm 80mm } }";
    let expect = "expect height weight 99.46mm..99.56mm from 900ms\n    expect height weight 100.1mm.. to 201.5ms\n    expect height weight ..99.9mm by 203ms";
    let v = run("scene-table", [PAD, table, expect], "sim");
    assert_eq!(passed(&v), [true; 3], "{v:#}");
    assert!(v["ok"] == true && said(&v, "J026").is_empty() && said(&v, "J045").is_empty(), "{v:#}");

    // On a slope of 30 degrees the middle of the ball is its radius over the cosine above the face, less what it sinks: the slide takes the
    // force across, so that the face bears m g over the cosine and it sinks by that over the cosine again. Friction, which would carry a part of the
    // weight, is left out here.
    let slope =
        "scene { friction 0 stiffness 20kN/m; link slope { box 300mm x 200mm x 20mm at 0mm 0mm -20mm; at 0mm 0mm 100mm turn y 30deg } }";
    let cos = 30f64.to_radians().cos();
    let rests = 100.0 + 5.0 / cos - 9.81 / 20.0 / cos / cos - 5.0;
    let expect = format!("expect height weight {:.3}mm..{:.3}mm from 900ms", rests - 0.05, rests + 0.05);
    let v = run("scene-slope", [PAD, slope, &expect], "sim");
    assert_eq!(passed(&v), [true], "{rests}: {v:#}");
}

#[test]
fn a_machine_that_nothing_holds_lands_on_it() {
    // The same weight, loose: 200 mm down in 201.9 ms, onto a table, onto a pole, or past it down to the ground.
    let run = |name: &str, scene: &str, expect: &str| {
        let feet = "pad 5mm at 15mm 15mm 5mm; pad 5mm at 15mm -15mm 5mm; pad 5mm at -15mm 15mm 5mm; pad 5mm at -15mm -15mm 5mm";
        let text = format!("loose at 0mm 0mm 300mm\n    ground friction 0.6 stiffness 5kN/m\n    scene {{ {scene} }}");
        let v = run_loose(name, feet, &text, expect);
        (passed(&v), said(&v, "J026").iter().map(|s| s.to_string()).collect::<Vec<_>>(), v)
    };
    let table = "link table { box 300mm x 200mm x 20mm; at 0mm 0mm 80mm }";
    let (held, hits, v) = run("scene-lands", table, "expect height weight 99.46mm..99.56mm from 900ms");
    assert!(held == [true] && hits.is_empty(), "{v:#}");
    let (held, hits, v) = run("scene-pole", "link pole { cylinder 60mm x 100mm }", "expect height weight 99.46mm..99.56mm from 900ms");
    assert!(held == [true] && hits.is_empty(), "{v:#}");
    // Its feet stand beside a thin one: nothing but pads touches, and that is told.
    let (held, hits, v) = run("scene-falls", "link pole { cylinder 20mm x 100mm }", "expect height weight -0.54mm..-0.44mm from 900ms");
    assert!(held == [true] && hits.len() == 1 && hits[0].contains("weight hits pole at 20"), "{v:#}");
}

#[test]
fn whoever_has_no_pad_goes_through_and_is_told() {
    let table = "scene { link table { box 300mm x 200mm x 20mm; at 0mm 0mm 80mm } }";
    let v = run("scene-through", ["", table, "expect height weight ..90mm by 1s"], "sim");
    assert_eq!(passed(&v), [true], "{v:#}");
    let hits = said(&v, "J026");
    assert!(v["ok"] == false && hits.len() == 1 && hits[0].contains("weight hits table at 20"), "{v:#}");

    let v = run("scene-check", ["", table, ""], "check");
    let touch = said(&v, "J045");
    assert!(touch.len() == 1 && touch[0].contains("`table`: no link has a `pad`"), "{v:#}");
    let reaches = said(&v, "J028");
    assert!(reaches.len() == 1 && reaches[0].contains("drop from -200.1mm on (weight and table)"), "{v:#}");

    // What no joint takes the machine to may stand there for the camera alone. Without one it has no use.
    let far = "scene { link cup { cylinder 70mm x 95mm; at 500mm 0mm 270mm } }";
    let v = run("scene-looked-at", ["", far, ""], "check");
    assert!(said(&v, "J045").is_empty() && said(&v, "J028").is_empty(), "{v:#}");
    let blind: String =
        MACHINE.lines().filter(|l| !l.contains("eye: Eye")).map(|l| l.replace("use eye board", "use board") + "\n").collect();
    let v = played("scene-blind", &blind.replace("PAD", "").replace("SCENE", far).replace("EXPECT", ""), "check");
    assert_eq!(said(&v, "J045").len(), 1, "{v:#}");
}

#[test]
fn a_camera_sees_the_scene_and_not_through_it() {
    let cup = "link cup { cylinder 70mm x 95mm; at 500mm 0mm 270mm }";
    let expect = "expect eye sees cup from 0ms to 10ms\n    expect eye sees cup by 500ms";
    // At first the weight hangs before it.
    let v = run("scene-seen", ["", &format!("scene {{ {cup} }}"), expect], "sim");
    assert_eq!(passed(&v), [false, true], "{v:#}");
    let wall = format!("scene {{ {cup}; link wall {{ box 10mm x 300mm x 600mm; at 300mm 0mm 0mm }} }}");
    let v = run("scene-hidden", ["", &wall, expect], "sim");
    assert_eq!(passed(&v), [false, false], "{v:#}");
    assert!(v.to_string().contains("wall stands before it"), "{v:#}");
}

#[test]
fn a_scene_says_only_what_it_can_keep() {
    let wrong = |name: &str, pad: &str, scene: &str| {
        let v = run(name, [pad, scene, ""], "check");
        let d = v["diagnostics"].as_array().unwrap().iter().find(|d| d["severity"] == "error").unwrap_or_else(|| panic!("{v:#}")).clone();
        (d["code"].as_str().unwrap().to_string(), d["message"].as_str().unwrap().to_string())
    };
    let (code, text) = wrong("scene-loose", "", "scene { link cup { cylinder 70mm x 95mm; mass 120g } }");
    assert!(code == "E020" && text.contains("`mass`"), "{text}");
    let (code, text) = wrong("scene-shape", "", "scene { link cup { at 0mm 0mm 0mm } }");
    assert!(code == "E022" && text.contains("what shape `cup` has"), "{code} {text}");
    let (code, _) = wrong("scene-twice", "", "scene { link weight { box 1mm x 1mm x 1mm } }");
    assert!(code == "E041", "{code}");
    let (_, text) = wrong("scene-holds", PAD, "scene { link table { box 300mm x 200mm x 20mm } }");
    assert!(text.contains("how well does the scene hold"), "{text}");
    let both = "scene { friction 0.6; link table { box 300mm x 200mm x 20mm } }\n    ground friction 0.8";
    let (code, text) = wrong("scene-both", PAD, both);
    assert!(code == "E070" && text.contains("both say"), "{text}");
}

/// Two boards of one kind, and what hangs on the bench of each has other ohms: 10 V over 1 k into 1 k, and into 3 k.
#[test]
fn a_unit_has_a_bench_of_its_own() {
    let dir = Dir::new("own-bench");
    let write = |name: &str, text: &str| {
        let path = dir.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("nihilo.toml", "[machine]\nname = \"two\"\nversion = \"0.1.0\"\n\n[machine.devices]\nboard = \"board\"\n");
    write("board/nihilo.toml", "[device]\nname = \"board\"\nversion = \"0.1.0\"\nhardware = \"hw/main.nhl\"\n");
    let load = "package \"1.0.0\"\npart Load {\n    class harness\n    param ohms resistance\n    pin 1 A passive\n    pin 2 B passive\n    model { resistor r A B ohms ohms }\n}\n";
    write("board/packages/my/load/package.nhl", load);
    let board = "use passive, world/bench-supply, my/load\ndevice Board {\n    net GND ground\n    net VCC 10V\n    net OUT\n    VCC -- r: Res(1k) -- OUT\n    harness {\n        s: BenchSupply\n        s.P -- VCC\n        s.N -- GND\n        load: Load(1k)\n        load.A -- OUT\n        load.B -- GND\n    }\n}\n";
    write("board/hw/main.nhl", board);
    let machine = r#"use board
machine Two {
    link base { box 100mm x 100mm x 10mm; mass 1kg }
    a: Board { on base at 0mm 0mm 10mm; mass 4g; set s.volts 10V }
    b: Board { on base at 30mm 0mm 10mm; mass 4g; with load(ohms: 3k); set s.volts 10V }
}
scenario stands for 10ms {
    expect volts a/OUT 4.99V..5.01V from 5ms
    expect volts b/OUT 7.49V..7.51V from 5ms
}
"#;
    write("hw/main.nhl", machine);
    let v = nihilo(&dir.0, &["sim"]);
    assert_eq!(passed(&v), [true; 2], "{v:#}");
}
