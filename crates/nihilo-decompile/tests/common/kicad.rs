//! KiCad's sample boards as a factory would get them, and what KiCad knows of them.

use super::scratch;
use nihilo_decompile::Board;
use nihilo_ir::Layer;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Ways to plot a board: arguments of `gerbers`, `drill` and `pos`, and the extension
/// of the placement list.
pub const SETTINGS: [(&str, &[&str], &[&str], &[&str], &str); 5] = [
    ("default", &[], &[], &["--format", "csv", "--units", "mm"], "csv"),
    (
        "inch",
        &["--no-x2", "--no-netlist", "--no-protel-ext", "--precision", "5"],
        &["-u", "in", "--excellon-zeros-format", "suppressleading"],
        &["--units", "in"],
        "pos",
    ),
    (
        "no-macros",
        &["--no-x2", "--no-netlist", "--disable-aperture-macros"],
        &["--excellon-separate-th", "--excellon-zeros-format", "suppresstrailing", "--excellon-oval-format", "route"],
        &["--format", "csv", "--units", "in"],
        "csv",
    ),
    ("gerber-drill", &["--no-netlist"], &["--format", "gerber"], &["--format", "csv", "--units", "mm"], "csv"),
    (
        "bare",
        &["--no-x2", "--no-netlist", "--subtract-soldermask"],
        &["-u", "in", "--excellon-zeros-format", "keep", "--excellon-min-header", "--excellon-separate-th"],
        &["--format", "csv", "--units", "mm", "--bottom-negate-x"],
        "csv",
    ),
];

pub fn demos() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut dirs = vec![PathBuf::from("/usr/share/kicad/demos")];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten() {
            let path = entry.expect("the directory is readable").path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "kicad_pcb") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

pub fn demo(name: &str) -> Option<PathBuf> {
    demos().into_iter().find(|p| p.file_stem().is_some_and(|s| s == name))
}

/// Files for the factory, by name. None without KiCad.
pub fn plot(board: &Path, setting: usize) -> Option<Vec<(String, Vec<u8>)>> {
    let (name, gerbers, drill, pos, extension) = SETTINGS[setting];
    let stem = board.file_stem().expect("a file").to_string_lossy().replace(' ', "_");
    let dir = scratch(&format!("kicad-{stem}-{name}"));
    let folder = format!("{}/", dir.display());
    let list = dir.join(format!("{stem}-pos.{extension}"));
    let list = list.to_string_lossy();
    for (kind, options, out) in [("gerbers", gerbers, folder.as_str()), ("drill", drill, &folder), ("pos", pos, &list)] {
        let run = Command::new("kicad-cli").args(["pcb", "export", kind]).args(options).args(["-o", out]).arg(board).output().ok()?;
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    }
    Some(read(&dir))
}

pub fn read(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir).expect("the directory is there").map(|e| e.unwrap().path()).collect();
    paths.sort();
    paths.iter().map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read(p).unwrap())).collect()
}

/// Pads, parts and nets as KiCad's own module lists them.
pub fn truth(board: &Path) -> Option<Value> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/scripts/kicad_pads.py");
    let python = std::env::var("NIHILO_KICAD_PYTHON").unwrap_or_else(|_| "/usr/bin/python3".into());
    let out = Command::new(python).arg(script).arg(board).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() || text.trim() == "missing" {
        return None;
    }
    // The module prints warnings of its own.
    serde_json::from_str(text.lines().last()?).ok()
}

pub fn point(v: &Value) -> (f64, f64) {
    (v[0].as_f64().unwrap(), v[1].as_f64().unwrap())
}

/// Where the nets of a board differ from those KiCad knows, pad by pad.
pub fn differences(board: &Board, truth: &Value) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut names: BTreeMap<usize, (String, String)> = BTreeMap::new();
    let mut numbers: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for p in truth["pads"].as_array().unwrap() {
        let pad = format!("{}.{}", p["ref"].as_str().unwrap(), p["num"].as_str().unwrap());
        let net = p["net"].as_str().unwrap();
        // A pad without a net is one of its own.
        let net = if net.is_empty() { format!("pad {}", p["group"]) } else { net.to_string() };
        for (i, layer) in Layer::ALL.into_iter().enumerate() {
            if p["layers"][i] != true || p["plated"] == false {
                continue;
            }
            let Some(found) = board.net_at(layer, point(&p["at"])) else {
                wrong.push(format!("{pad} has no copper on its {layer:?} side"));
                continue;
            };
            let (name, before) = names.entry(found).or_insert_with(|| (net.clone(), pad.clone()));
            if *name != net {
                wrong.push(format!("{pad} ({net}) is joined to {before} ({name})"));
            }
            let (number, before) = numbers.entry(net.clone()).or_insert_with(|| (found, pad.clone()));
            if *number != found {
                wrong.push(format!("{pad} is cut off from {before}, both {net}"));
            }
        }
    }
    wrong
}
