//! A skin that somebody else has drawn, around the lever of the examples: `check` says what is wrong with it, and where.

#[path = "../../nihilo-solid/tests/common/skin.rs"]
mod skin;

use nihilo_ir::solid::Pose;
use nihilo_solid::Mesh;
use serde_json::Value;
use skin::{Shell, stl};
use std::path::{Path, PathBuf};
use std::process::Command;

const SOLIDS: &str = r#"
solid Left { file "skins/left.stl" in mm; material "PLA"; made printed }
solid Right { file "skins/right.stl" in mm; material "PLA"; made printed }
solid Core { material "PLA"; made printed; box block 108mm x 20mm x 60mm }
solid Horn { material "PLA"; made printed; box block 6mm x 6mm x 40mm }
assembly Stand {
    put Core at 0mm -20mm 20mm
    put Left from y glued
    put Right from back y glued
    put Horn at 0mm 0mm 125mm glued
    skin Left Right shows Horn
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
        let dir = Dir(std::env::temp_dir().join(format!("nihilo-skin-{name}-{}", std::process::id())));
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lever");
        for device in ["hub", "tip"] {
            for file in ["nihilo.toml", "hw/main.nhl", "fw/main.c"] {
                dir.write(&format!("{device}/{file}"), &std::fs::read(source.join(device).join(file)).unwrap());
            }
        }
        dir.write("nihilo.toml", &std::fs::read(source.join("nihilo.toml")).unwrap());
        let lever = std::fs::read_to_string(source.join("hw/main.nhl")).unwrap();
        let lever = lever
            .replace("use tip\n", &format!("use tip\n{SOLIDS}"))
            .replace(
                "link stand { box 80mm x 80mm x 60mm; material PETG }",
                "link stand { body Stand; mass 200g; centre 0mm 0mm 50mm; inertia 1e-3kgm2 1e-3kgm2 1e-3kgm2 }",
            )
            .replace("at 0mm -40mm 30mm turn x 90deg", "at 0mm 25mm 40mm");
        assert!(lever.contains("body Stand") && lever.contains("at 0mm 25mm 40mm"));
        dir.write("hw/main.nhl", lever.as_bytes());
        dir
    }
    fn write(&self, file: &str, bytes: &[u8]) {
        let path = self.0.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    fn run(&self, command: &str) -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).args(["--json", command]).current_dir(&self.0).output().unwrap();
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
    }
    /// What `check` finds that belongs to the skin.
    fn found(&self, skin: &[Mesh; 2]) -> Vec<String> {
        for (name, mesh) in ["left", "right"].iter().zip(skin) {
            self.write(&format!("skins/{name}.stl"), &stl(mesh));
        }
        let v = self.run("check");
        let ours = |d: &&Value| d["severity"] == "error" || d["code"].as_str().is_some_and(|c| c.starts_with('M'));
        let one = |d: &Value| format!("{} {}", d["code"].as_str().unwrap(), d["message"].as_str().unwrap());
        v["diagnostics"].as_array().unwrap().iter().filter(ours).filter(|d| d["severity"] != "note").map(one).collect()
    }
}

fn good() -> Shell {
    Shell { open_deg: 15.0, ..Shell::default() }
}

fn halves(shell: &Shell) -> [Mesh; 2] {
    [true, false].map(|left| Shell { half: Some(left), columns: shell.columns / 2, ..*shell }.mesh())
}

fn moved(by: [f64; 3]) -> [Mesh; 2] {
    halves(&good()).map(|m| m.placed(&Pose::at(by[0], by[1], by[2])))
}

fn scaled(by: f64) -> [Mesh; 2] {
    halves(&good()).map(|m| Mesh { corners: m.corners.iter().map(|c| c.map(|v| v * by)).collect(), triangles: m.triangles })
}

#[test]
fn a_good_skin_passes_and_comes_out_as_it_went_in() {
    let dir = Dir::new("good");
    let skin = halves(&good());
    assert_eq!(dir.found(&skin), [""; 0]);
    let v = dir.run("solids");
    assert_eq!(v["ok"], true, "{v:#}");
    let written: Vec<&str> = v["result"]["files"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(written.contains(&"build/solids/Left.stl") && !written.contains(&"build/solids/Left.step"), "{written:?}");
    assert_eq!(std::fs::read(dir.0.join("build/solids/Left.stl")).unwrap(), stl(&skin[0]));
    let sheet = std::fs::read_to_string(dir.0.join("build/solids/machine.md")).unwrap();
    assert!(sheet.contains("Nor has it Left, Right: their files are triangles"), "{sheet}");

    // The same skin, and nobody has said that the horn may be seen.
    let main = std::fs::read_to_string(dir.0.join("hw/main.nhl")).unwrap();
    dir.write("hw/main.nhl", main.replace(" shows Horn", "").as_bytes());
    let found = dir.found(&skin);
    assert!(found.len() == 1 && found[0].starts_with("M017 Stand: Horn sticks out of the skin by at least 25.0 mm"), "{found:#?}");
}

#[test]
fn spoilt_copies_are_refused_where_they_are_wrong() {
    let dir = Dir::new("spoilt");
    let said = |skin: [Mesh; 2], codes: &[&str], words: &[&str]| {
        let found = dir.found(&skin);
        let hit = |f: &String| codes.iter().any(|c| f.starts_with(c)) && words.iter().all(|w| f.contains(w));
        assert!(found.iter().any(hit), "{codes:?} {words:?}: {found:#?}");
    };
    said(scaled(0.001), &["M016"], &["skins/left.stl", "unit is wrong"]);
    let mut torn = halves(&good());
    torn[1].triangles.drain(400..405);
    said(torn, &["M016"], &["skins/right.stl is not closed"]);
    said(halves(&Shell { wall_mm: 0.5, ..good() }), &["M006"], &["Left has a wall of 0.4"]);
    said(scaled(0.9), &["M009", "M017"], &["Core"]);
    said(scaled(0.7), &["M017"], &["Core"]);
    said(moved([5.0, 0.0, 0.0]), &["M009", "M017"], &["Core"]);
    said(moved([30.0, 0.0, 0.0]), &["M017"], &["Core sticks out"]);
    said(moved([0.0, -22.0, 0.0]), &["M017"], &["the board of hub sticks out"]);
    said(moved([0.0, -14.0, 0.0]), &["M009"], &["the board of hub is", "deep in Left"]);
}
