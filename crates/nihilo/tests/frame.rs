//! A machine whose links are solids: `solids` puts them where the joints say, and tells how they go together.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;

// 20 x 20 x 50 mm of PLA are 24.8 g; the lever is 60 x 10 x 5 mm without its eye.
const MACHINE: &str = r#"
solid Post { material "PLA"; box body 20mm x 20mm x 50mm; hole pin 3.3mm in body.top depth 12mm }
solid Lever { material "PLA"; box bar from -10mm -5mm 0mm to 50mm 5mm 5mm; hole eye 4.5mm in bar.top through at 0mm 0mm }
solid Washer { bought "washer 5.3 x 10" 0.4g; cylinder ring 10mm x 1mm; cut cylinder bore 5.3mm x 1mm }
assembly Foot { put Post; put Washer at 0mm 0mm 50mm glued }
assembly Whole {
    put Foot as foot
    put Lever at 0mm 0mm 51mm turn z 90deg
    screws pivot "M4" 16mm in Lever.eye
}
machine Swing {
    body Whole
    link foot { body Foot; mass 24.7g; centre 0mm 0mm 25.4mm; inertia 6.03e-6kgm2 6.03e-6kgm2 1.66e-6kgm2 }
    link lever { body Lever; mass 3.62g; centre 20.5mm 0mm 2.5mm; inertia 3.8e-8kgm2 1.07e-6kgm2 1.09e-6kgm2 }
    joint swing from foot to lever { hinge z; at 0mm 0mm 51mm turn z 90deg; range -30deg..30deg }
}
"#;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Dir {
    fn new(name: &str) -> Dir {
        let dir = Dir(std::env::temp_dir().join(format!("nihilo-frame-{name}-{}", std::process::id())));
        std::fs::create_dir_all(dir.0.join("hw")).unwrap();
        std::fs::write(dir.0.join("nihilo.toml"), "[machine]\nname = \"swing\"\n").unwrap();
        dir
    }
    fn run(&self, source: &str, command: &str) -> Value {
        std::fs::write(self.0.join("hw/main.nhl"), source).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).args(["--json", command]).current_dir(&self.0).output().unwrap();
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
    }
    fn codes(&self, source: &str) -> Vec<String> {
        let v = self.run(source, "solids");
        let one =
            |d: &Value| format!("{} {} {}", d["code"].as_str().unwrap(), d["message"].as_str().unwrap(), d["help"].as_str().unwrap_or(""));
        v["diagnostics"].as_array().unwrap().iter().filter(|d| d["severity"] != "note").map(one).collect()
    }
}

/// What OpenCASCADE reads in a file. None without it.
fn read(file: &Path) -> Option<Value> {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or_else(|_| "python3".into());
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nihilo-solid/tests/step.py");
    let out = Command::new(python).arg(script).arg(file).output().ok()?;
    let text = String::from_utf8(out.stdout).unwrap();
    if text.trim() == "missing" || text.is_empty() {
        eprintln!("skipped: OpenCASCADE is not installed");
        return None;
    }
    Some(serde_json::from_str::<Value>(&text).unwrap()[0].clone())
}

#[test]
fn the_links_stand_where_the_joints_say() {
    let dir = Dir::new("stand");
    let v = dir.run(MACHINE, "solids");
    let loud: Vec<&Value> = v["diagnostics"].as_array().unwrap().iter().filter(|d| d["severity"] != "note").collect();
    assert!(loud.is_empty(), "{loud:#?}");
    let files: Vec<&str> = v["result"]["files"].as_array().unwrap().iter().map(|f| f.as_str().unwrap()).collect();
    for name in ["Post.step", "Post.stl", "Lever.step", "Lever.stl", "machine.step", "machine.md"] {
        assert!(files.contains(&format!("build/solids/{name}").as_str()), "{files:?}");
    }
    let at = dir.0.join("build/solids");
    let sheet = std::fs::read_to_string(at.join("machine.md")).unwrap();
    for line in ["| 1 | Post | printed, PLA | 20.0 x 20.0 x 50.0 |", "| 1 | washer 5.3 x 10 |", "| 1 | screw M4 x 16 ISO 4762 8.8 |"] {
        assert!(sheet.contains(line), "{sheet}");
    }
    // The foot is put together before the whole.
    assert!(sheet.find("### Foot").unwrap() < sheet.find("### Whole").unwrap());

    let first = std::fs::read(at.join("machine.step")).unwrap();
    if let Some(r) = read(&at.join("machine.step")) {
        assert_eq!((&r["valid"], &r["solids"]), (&json!(true), &json!(3)));
        let tau = std::f64::consts::TAU;
        let disc = |d: f64, h: f64| tau / 8.0 * d * d * h;
        let volume = 20_000.0 - disc(3.3, 12.0) + 3000.0 - disc(4.5, 5.0) + disc(10.0, 1.0) - disc(5.3, 1.0);
        assert!((r["volume"].as_f64().unwrap() - volume).abs() < 1e-3, "{r}");
        // The lever points along y, for the joint turns it by 90 degrees.
        let corners = [-10.0, -10.0, 0.0, 10.0, 50.0, 56.0];
        for (i, want) in corners.iter().enumerate() {
            assert!((r["box"][i].as_f64().unwrap() - want).abs() < 1e-5, "{r}");
        }
    }
    dir.run(MACHINE, "solids");
    assert!(std::fs::read(at.join("machine.step")).unwrap() == first, "the same source gives another file");
}

/// A board says itself what it is screwed down with.
#[test]
fn a_board_brings_its_screws() {
    let dir = Dir::new("board");
    let board = |name: &str, screws: &str| {
        let text = format!(
            "use passive\ndevice {name} {{\n    net GND ground\n    net V 3.3V\n    V -- r: Res(10k) -- GND\n    \
             board {{ size 30mm x 20mm; {screws} }}\n}}\n"
        );
        let at = dir.0.join(name.to_lowercase());
        std::fs::create_dir_all(at.join("hw")).unwrap();
        std::fs::write(at.join("nihilo.toml"), format!("[device]\nname = \"{}\"\n", name.to_lowercase())).unwrap();
        std::fs::write(at.join("hw/main.nhl"), text).unwrap();
    };
    board("Held", "screws \"M2.5\" inset 3.5mm");
    board("Loose", "");
    let source = format!("use held loose\n{MACHINE}").replace(
        "    joint swing",
        "    a: Held { on foot at 0mm 0mm 10mm; mass 5g }\n    b: Loose { on foot at 0mm 0mm 30mm; mass 5g }\n    joint swing",
    );
    let v = dir.run(&source, "solids");
    let at = dir.0.join("build/solids/machine.md");
    let sheet = std::fs::read_to_string(at).unwrap_or_else(|e| panic!("{e} {v:#}"));
    for line in [
        "| a | held | foot | 0 0 10 | 4 screws M2.5 |",
        "- Fix `a` to `foot` with 4 screws M2.5, as long as what lies below asks.",
        "- Fix `b` to `foot`, which has no holes for screws.",
    ] {
        assert!(sheet.contains(line), "{line}\n{sheet}\n{:#}", v["diagnostics"]);
    }
}

/// Whoever orders gets the files of the links, too.
#[test]
fn a_package_has_the_links() {
    let dir = Dir::new("package");
    let v = dir.run(MACHINE, "fab");
    assert_eq!(v["ok"], true, "{v:#}");
    let at = dir.0.join("build/fab");
    for name in ["Post.step", "Lever.stl", "machine.step", "machine.md"] {
        assert!(at.join("mechanics").join(name).is_file(), "{name}: {v:#}");
    }
    let order = std::fs::read_to_string(at.join("order.md")).unwrap();
    assert!(order.contains("mechanics/machine.md") && !order.contains("No drawing of them"), "{order}");
    // The links of a source that has changed are not those of the package.
    let v = dir.run(&MACHINE.replace("box bar from -10mm", "box bar from -11mm"), "deploy");
    assert_eq!(v["ok"], false, "{v:#}");
}

#[test]
fn what_does_not_fit_together_is_told() {
    let dir = Dir::new("wrong");
    let said = |from: &str, to: &str, code: &str, text: &str| {
        assert!(MACHINE.contains(from), "{from}");
        let codes = dir.codes(&MACHINE.replacen(from, to, 1));
        assert!(codes.len() == 1 && codes[0].starts_with(code) && codes[0].contains(text), "{codes:#?}");
    };
    said("mass 24.7g", "mass 30g", "J018", "mass 25g; centre 0mm 0mm 25.");
    said("centre 20.5mm", "centre 2.5mm", "J018", "link lever");
    said("at 0mm 0mm 51mm turn z 90deg; range", "at 0mm 0mm 53mm turn z 90deg; range", "J019", "Lever of link lever stands 2.0 mm from");
    said("at 0mm 0mm 51mm turn z 90deg; range", "at 0mm 0mm 51mm; range", "J019", "Lever of link lever stands");
    said("body Lever; ", "", "J019", "Whole has 1 Lever that no link has");
    said("body Foot; ", "body Fot; ", "E040", "Foot");
    said(
        "body Lever; mass 3.62g; centre 20.5mm 0mm 2.5mm; inertia 3.8e-8kgm2 1.07e-6kgm2 1.09e-6kgm2",
        "body Lever",
        "E022",
        "`nihilo solids` tells",
    );
    // A machine without solids is told how to say what it is made of.
    let plain = "machine Swing { link foot { box 20mm x 20mm x 50mm; material steel } }";
    let v = dir.run(plain, "solids");
    assert!(v["diagnostics"].as_array().unwrap().is_empty() && v["result"].is_null(), "{v:#}");
}
