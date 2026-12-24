//! The whole way: Nihilo lays a device out and writes the files for the factory, or
//! KiCad does so from our project for it, and the device comes back. What came back
//! can be built like any other.

mod common;

use common::compare::{compiled, difference, keep, keep_files, other_error, other_text, rendered, text};
use common::devices::{design, sentinel, source};
use common::kicad::{SETTINGS, plot};
use common::scratch;
use nihilo_fab::{LayoutOptions, factory_files, kicad_project, layout};
use nihilo_ir::{Design, Layout};
use nihilo_lang::Registry;
use std::time::Instant;

type Files = Vec<(String, Vec<u8>)>;

fn laid_out(d: &Design) -> Option<Layout> {
    let l = match layout(d, &LayoutOptions { effort: 1, ..Default::default() }) {
        Ok(l) => Some(l).filter(|l| !factory_files(d, l).is_empty()),
        Err(e) if e.0.iter().any(|d| d.message.contains("not built yet")) => None,
        Err(e) => panic!("{}", rendered(&e)),
    };
    let Some(l) = l else {
        println!("nihilo-fab makes no boards yet: nothing compared");
        return None;
    };
    assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
    Some(l)
}

/// Reads files back and returns the device, or what differs. NIHILO_OUT names a
/// directory in which to leave the files and the project.
fn back(name: &str, old: &Design, l: &Layout, files: &Files) -> Result<Design, String> {
    keep_files(files, &format!("{name}-files"));
    let found = nihilo_decompile::decompile(files, &Registry::standard()).map_err(|e| rendered(&e))?;
    keep(&found, name);
    let new = compiled(&found);
    let told = || format!("{}\n{}\n{}", text(&found, "hw/main.nhl"), rendered(&found.notes), new.diags.render(&new.sources));
    let design = new.design.as_ref().ok_or_else(told)?;
    match difference(old, l, design).or_else(|| other_text(old, l, design)).or_else(|| other_error(old, design, &[])) {
        Some(what) => Err(format!("{what}\n{}", told())),
        None => Ok(design.clone()),
    }
}

/// Builds the device that came back, and reads the new files too.
fn once_more(name: &str, d: &Design) -> Result<(), String> {
    let l = laid_out(d).expect("there were files the first time");
    back(&format!("{name}-again"), d, &l, &factory_files(d, &l)).map(drop)
}

#[test]
fn the_sentinel() {
    let old = sentinel();
    let Some(l) = laid_out(&old) else { return };
    let new = back("sentinel", &old, &l, &factory_files(&old, &l)).unwrap_or_else(|e| panic!("{e}"));
    once_more("sentinel", &new).unwrap_or_else(|e| panic!("{e}"));
}

/// Texts of a single sign, which could be any line in the files of others.
#[test]
fn signs_beside_a_connector() {
    let source = r#"
use connector/header
use led/indicator
use passive

device Lamp {
    net VIN 5V
    net GND ground
    j: Header4
    j.P1 -- VIN
    j.P2 -- GND
    j.P3 -- VIN
    j.P4 -- GND
    VIN -- r: Res(1k) -- d: Led(green) -- GND
    board {
        size 30mm x 20mm
        text "+" near j.P1
        text "-" near j.P2
        text "1" at 25mm 16mm
    }
}
"#;
    let old = design(source);
    let Some(l) = laid_out(&old) else { return };
    assert_eq!(l.texts.iter().filter(|t| ["+", "-", "1"].contains(&t.text.as_str())).count(), 3, "{:?}", l.texts);
    back("signs", &old, &l, &factory_files(&old, &l)).unwrap_or_else(|e| panic!("{e}"));
}

/// Plots of KiCad, from the project that Nihilo writes for it. Its lists have no
/// part numbers, so ours go with them.
fn through_kicad(name: &str, old: &Design, l: &Layout, setting: usize) -> Option<Result<Design, String>> {
    let project = kicad_project(old, l);
    let dir = scratch(&format!("project-{name}-{}", SETTINGS[setting].0));
    for (file, data) in &project {
        std::fs::write(dir.join(file), data).unwrap();
    }
    let (board, _) = project.iter().find(|(n, _)| n.ends_with(".kicad_pcb"))?;
    let mut files = plot(&dir.join(board), setting)?;
    files.extend(factory_files(old, l).into_iter().filter(|(n, _)| n.ends_with("bom.csv")));
    Some(back(&format!("{name}-kicad"), old, l, &files))
}

#[test]
fn the_sentinel_through_kicad() {
    let old = sentinel();
    let Some(l) = laid_out(&old) else { return };
    match through_kicad("sentinel", &old, &l, 0) {
        None => println!("KiCad is not installed: nothing compared"),
        Some(result) => drop(result.unwrap_or_else(|e| panic!("{e}"))),
    }
}

/// Designators close to each other: in two directions, and nearly on one line.
#[test]
fn crowded_devices() {
    for seed in [12, 250] {
        let old = design(&source(seed));
        let Some(l) = laid_out(&old) else { return };
        let name = format!("crowded-{seed}");
        back(&name, &old, &l, &factory_files(&old, &l)).unwrap_or_else(|e| panic!("{e}"));
        match through_kicad(&name, &old, &l, 0) {
            None => println!("KiCad is not installed: nothing compared"),
            Some(result) => drop(result.unwrap_or_else(|e| panic!("{e}"))),
        }
    }
}

/// `cargo test --release -p nihilo-decompile --test factory -- --ignored --nocapture`;
/// NIHILO_SEEDS=10..20 picks devices.
#[test]
#[ignore = "takes minutes"]
fn many_devices() {
    let range = std::env::var("NIHILO_SEEDS").unwrap_or("0..40".into());
    let (from, to) = range.split_once("..").expect("from..to");
    let mut failed = 0;
    for seed in from.parse::<u64>().unwrap()..to.parse().unwrap() {
        let old = design(&source(seed));
        let Some(l) = laid_out(&old) else { return };
        let mut line = format!("device {seed}: {} parts, {} nets;", l.placements.len(), old.nets.len());
        let mut tell = |of: &str, result: Result<(), String>| {
            line += &format!(" {of} {};", if result.is_ok() { "same" } else { "DIFFER" });
            if let Err(e) = result {
                failed += 1;
                println!("--- device {seed}, {of}\n{e}\n---");
            }
        };
        let start = Instant::now();
        let own = back(&seed.to_string(), &old, &l, &factory_files(&old, &l));
        let took = start.elapsed();
        if let Ok(new) = &own {
            tell("those of the new board", once_more(&seed.to_string(), new));
        }
        tell("own files", own.map(drop));
        let setting = seed as usize % SETTINGS.len();
        if let Some(r) = through_kicad(&seed.to_string(), &old, &l, setting) {
            tell(&format!("KiCad's, {},", SETTINGS[setting].0), r.map(drop));
        }
        println!("{line} read in {took:.0?}");
    }
    assert_eq!(failed, 0, "{failed} sets of files came back different");
}
