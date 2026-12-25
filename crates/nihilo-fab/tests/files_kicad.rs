//! The board files against those KiCad plots from the project that is written beside
//! them: two authors who get from the same layout to the same factory.

mod files;

use files::*;
use nihilo_ir::*;
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;

const LAYERS: &str = "F.Cu,B.Cu,F.Mask,B.Mask,F.Paste,B.Paste,F.Silkscreen,B.Silkscreen,Edge.Cuts";

/// Writes both, has KiCad plot its own and compares. None if a program is missing.
fn compare(d: &Design, l: &Layout) -> Option<Value> {
    let name = nihilo_fab::file_name(d);
    let dir = scratch(&format!("kicad-{name}"));
    write(&dir, d, l);
    for (file, data) in nihilo_fab::kicad_project(d, l) {
        std::fs::write(dir.join(file), data).unwrap();
    }
    let theirs = dir.join("theirs");
    std::fs::create_dir(&theirs).unwrap();
    let plot = |options: &[&str]| {
        let mut run = Command::new("kicad-cli");
        run.args(["pcb", "export"])
            .args(options)
            .arg("-o")
            .arg(format!("{}/", theirs.display()))
            .arg(dir.join(format!("{name}.kicad_pcb")));
        let out = run.output().ok()?;
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        Some(())
    };
    plot(&["gerbers", "--use-drill-file-origin", "-l", LAYERS])?;
    plot(&["drill", "--drill-origin", "plot", "--excellon-separate-th"])?;
    let size = [d.board.width_mm, d.board.height_mm, 0.02].map(|v| v.to_string());
    let gerber = dir.join("gerber");
    let args: [&Path; 6] = [&gerber, &theirs, name.as_ref(), size[0].as_ref(), size[1].as_ref(), size[2].as_ref()];
    Some(serde_json::from_str(&python("plots.py", &args)?).unwrap())
}

#[test]
fn plotted_by_kicad() {
    for (d, l) in [sentinel_board(), lantern_board(), cooled_board()] {
        let Some(seen) = compare(d, l) else {
            eprintln!("KiCad or gerbonara is not installed: nothing compared");
            return;
        };
        for (part, is) in seen.as_object().unwrap() {
            // Along round edges of the mask KiCad draws chords, up to 1 um inside ours.
            assert!(is.get("pixels").is_none_or(|p| p[1] == 0), "{} {part}: {is}", d.name);
            // Bare copper is a pad of a footprint of its own to KiCad, and of no part to us.
            let face = [("GTL", Face::Top), ("GBL", Face::Bottom)].into_iter().find(|(name, _)| part == name).map(|(_, face)| face);
            let spots: Vec<(usize, &Spot)> = l.spots.iter().enumerate().filter(|(_, s)| Some(s.face) == face).collect();
            for (side, pins) in [("only ours", false), ("only theirs", true)] {
                let mut rest: Vec<Value> = is.get(side).and_then(Value::as_array).cloned().unwrap_or_default();
                for (i, s) in &spots {
                    let pin = if pins { json!([format!("P{}", i + 1), "1"]) } else { json!(["-"]) };
                    let flash = |f: &Value| {
                        let at = |k: usize| f[1][k].as_f64().unwrap();
                        f[0][0] == json!(["TestPad"])
                            && f[0][1].as_array().unwrap().iter().zip(pin.as_array().unwrap()).all(|(a, b)| a == b)
                            && f[0][2] == json!([d.nets[s.net].name])
                            && (at(0) - s.x_mm).abs() < 1e-3
                            && (at(1) - s.y_mm).abs() < 1e-3
                    };
                    let found = rest.iter().position(flash);
                    rest.remove(found.unwrap_or_else(|| panic!("{} {part}, {side}: no {pin} at {s:?} among {rest:?}", d.name)));
                }
                assert_eq!(rest, Vec::<Value>::new(), "{} {part}, {side}", d.name);
            }
        }
        let count = |part: &str, what: &str| seen[part][what].as_u64().unwrap();
        assert!(count("PTH", "holes") > 10 && count("NPTH", "holes") >= 4 && count("GTL", "flashes") > 30, "{seen}");
    }
}
