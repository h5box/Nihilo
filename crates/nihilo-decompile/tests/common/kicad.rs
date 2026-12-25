//! KiCad's sample boards as a factory would get them, and what KiCad knows of them.

use super::scratch;
use nihilo_decompile::Board;
use nihilo_ir::Face;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A way to plot a board: its name, arguments of `gerbers`, `drill` and `pos`, and the
/// extension of the placement list.
type Setting = (&'static str, &'static [&'static str], &'static [&'static str], &'static [&'static str], &'static str);

pub const SETTINGS: [Setting; 5] = [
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

const DEMOS: &str = "/usr/share/kicad/demos";

/// Those of KiCad, or all below the directory that NIHILO_BOARDS names: boards that this repository may not hold.
pub fn boards() -> Vec<PathBuf> {
    below(std::env::var("NIHILO_BOARDS").unwrap_or(DEMOS.into()).into())
}

fn below(dir: PathBuf) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut dirs = vec![dir];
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

/// None without KiCad's samples.
pub fn demo(name: &str) -> Option<PathBuf> {
    let all = below(DEMOS.into());
    let found = all.iter().find(|p| p.file_stem().is_some_and(|s| s == name)).cloned();
    assert!(found.is_some() || all.is_empty(), "KiCad has no sample {name}");
    found
}

/// Files for the factory, by name. None without KiCad.
pub fn plot(board: &Path, setting: usize) -> Option<Vec<(String, Vec<u8>)>> {
    let (name, gerbers, drill, pos, extension) = SETTINGS[setting];
    let stem = board.file_stem().expect("a file").to_string_lossy().replace(' ', "_");
    // Tests that run side by side plot the same boards.
    static NUMBER: AtomicUsize = AtomicUsize::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let dir = scratch(&format!("kicad-{number}-{stem}-{name}"));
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
        for (i, layer) in Face::ALL.into_iter().enumerate() {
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

/// Pads that were not found, and pads found where KiCad has none.
pub fn pad_differences(board: &Board, truth: &Value) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut found: Vec<_> = board.pads().map(|(at, layer, _)| (at, layer, false)).collect();
    for p in truth["pads"].as_array().unwrap() {
        let pad = format!("{}.{}", p["ref"].as_str().unwrap(), p["num"].as_str().unwrap());
        let on = [p["layers"][0] == true, p["layers"][1] == true];
        if p["plated"] == false || !(on[0] || on[1]) {
            continue;
        }
        let through = p["drill"][0].as_f64().unwrap() > 0.0;
        let layer = if through { None } else { Some(if on[0] { Face::Top } else { Face::Bottom }) };
        let at = point(&p["at"]);
        let hit = found.iter_mut().find(|(q, l, _)| *l == layer && (q.0 - at.0).hypot(q.1 - at.1) < 0.03);
        match hit {
            Some(f) => f.2 = true,
            None => wrong.push(format!("{pad} at {at:?} was not found")),
        }
    }
    wrong.extend(found.iter().filter(|f| !f.2).map(|(at, layer, _)| format!("no pad of KiCad at {at:?}, {layer:?}")));
    wrong
}

/// How a board made from a recovered source compares with the old one.
#[derive(Default)]
pub struct Compared {
    /// Pads that would be joined to others or cut off from them.
    pub wrong: Vec<String>,
    /// How many pads of KiCad the source has not, or not in the same place: the middle
    /// of an odd shape is a matter of taste.
    pub gone: usize,
    /// Parts of KiCad that are one part of the source, with the same pads.
    pub whole: usize,
    /// Those that are not.
    pub divided: Vec<String>,
    /// Parts with pads on both sides, which became two.
    pub two_sided: usize,
    /// Pads with another number than they had.
    pub renamed: Vec<String>,
    /// Parts of the source that have the designator of a part of KiCad and its pads.
    pub right: Vec<String>,
    /// Those that have the designator, but not the pads.
    pub mistaken: Vec<String>,
}

/// How far the source has moved everything, for it counts from the corner of the
/// board: what most pairs of pads say.
fn shift(old: &[(f64, f64)], new: &[(f64, f64)]) -> (f64, f64) {
    let cell = |v: f64| (v / 0.02).round() as i64;
    let mut votes: BTreeMap<(i64, i64), Vec<(f64, f64)>> = BTreeMap::new();
    for d in old.iter().flat_map(|a| new.iter().map(move |b| (b.0 - a.0, b.1 - a.1))) {
        votes.entry((cell(d.0), cell(d.1))).or_default().push(d);
    }
    let most = votes.into_values().max_by_key(Vec::len).expect("there are pads");
    let mean = |of: fn(&(f64, f64)) -> f64| most.iter().map(of).sum::<f64>() / most.len() as f64;
    (mean(|d| d.0), mean(|d| d.1))
}

pub fn compared(design: &nihilo_ir::Design, truth: &Value) -> Compared {
    let new = super::compare::pads(design);
    let old: Vec<&Value> = truth["pads"].as_array().unwrap().iter().filter(|p| p["plated"] != false).collect();
    let by = shift(&old.iter().map(|p| point(&p["at"])).collect::<Vec<_>>(), &new.iter().map(|p| p.at).collect::<Vec<_>>());
    let mut out = Compared::default();
    let mut there: BTreeMap<usize, (String, String)> = BTreeMap::new();
    let mut back: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut of_part: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    for p in old {
        let owner = p["ref"].as_str().unwrap();
        let name = format!("{owner}.{}", p["num"].as_str().unwrap());
        let net = p["net"].as_str().unwrap();
        let net = if net.is_empty() { format!("pad {}", p["group"]) } else { net.to_string() };
        let same = |q: &super::compare::PadThere| {
            let there = |at: (f64, f64)| (q.at.0 - at.0 - by.0).hypot(q.at.1 - at.1 - by.1) < 0.03;
            (there(point(&p["at"])) || there(point(&p["middle"]))) && (0..2).any(|s| q.sides[s] && p["layers"][s] == true)
        };
        let Some(n) = new.iter().position(same) else {
            out.gone += 1;
            continue;
        };
        of_part.entry(owner).or_default().insert(n);
        let q = &new[n];
        // The language has no signs in the numbers of pads.
        let old_number = p["num"].as_str().unwrap().replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let called = |n: &super::compare::PadThere, number: &str| n.name.rsplit('.').next() == Some(number);
        // The registry has a word for the pad that takes the heat, others go on counting.
        let heat = called(q, "PAD") && !new.iter().any(|n| n.part == q.part && called(n, &old_number));
        if !old_number.is_empty() && !called(q, &old_number) && !heat {
            out.renamed.push(format!("{name} became {}", q.name));
        }
        // A pin that nothing else is on has no net in the source.
        let Some(found) = q.net else {
            back.entry(net).or_insert_with(|| (usize::MAX, name.clone()));
            continue;
        };
        let (other, first) = there.entry(found).or_insert_with(|| (net.clone(), name.clone()));
        if *other != net {
            out.wrong.push(format!("{name} ({net}) is joined to {first} ({other}) by {}", design.nets[found].name));
        }
        let (number, first) = back.entry(net.clone()).or_insert_with(|| (found, name.clone()));
        if *number != found {
            out.wrong.push(format!("{name}, which is {}, is cut off from {first}, both {net}", q.name));
        }
    }
    for (i, part) in design.parts.iter().enumerate() {
        let name = part.path.rsplit('.').next().unwrap_or_default().to_uppercase();
        let Some(pads) = of_part.get(name.as_str()) else { continue };
        let own: BTreeSet<usize> = (0..new.len()).filter(|n| new[*n].part == i).collect();
        if own == *pads {
            out.right.push(name);
            continue;
        }
        let at = |of: &BTreeSet<usize>| of.iter().take(3).map(|n| format!("{:.2}, {:.2}", new[*n].at.0, new[*n].at.1)).collect::<Vec<_>>();
        out.mistaken.push(format!("{name} should have pads at {} and has them at {}", at(pads).join("; "), at(&own).join("; ")));
    }
    let known: BTreeSet<usize> = of_part.values().flatten().copied().collect();
    for (owner, pads) in of_part {
        let parts: BTreeSet<usize> = pads.iter().map(|n| new[*n].part).collect();
        let all = known.iter().filter(|n| parts.contains(&new[**n].part)).count();
        let on = |sides: [bool; 2]| pads.iter().any(|n| new[*n].sides == sides);
        if all == pads.len() && parts.len() == 1 {
            out.whole += 1;
        } else if all == pads.len() && parts.len() == 2 && on([true, false]) && on([false, true]) {
            out.two_sided += 1;
        } else {
            let names: Vec<&str> = parts.iter().map(|p| design.parts[*p].path.as_str()).collect();
            out.divided.push(format!("{owner}: {} pads became {all} of {}", pads.len(), names.join(", ")));
        }
    }
    out
}
