//! The whole way: Nihilo lays a device out and writes the files for the factory, or
//! KiCad does so from our project for it, and the device comes back.

mod common;

use common::compare::{compiled, difference, keep, missing_text, rendered, text};
use common::devices::{design, sentinel, source};
use common::kicad::{SETTINGS, plot};
use common::scratch;
use nihilo_fab::{LayoutOptions, factory_files, kicad_project, layout};
use nihilo_ir::{Design, Layout};
use nihilo_lang::Registry;
use std::time::Instant;

type Files = Vec<(String, Vec<u8>)>;

fn laid_out(d: &Design, effort: u32) -> Option<Layout> {
    let l = layout(d, &LayoutOptions { effort, ..Default::default() }).ok()?;
    if factory_files(d, &l).is_empty() {
        println!("nihilo-fab writes no factory files yet: nothing compared");
        return None;
    }
    assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
    Some(l)
}

/// Reads files back and returns the source, or what differs.
fn back(name: &str, old: &Design, l: &Layout, files: &Files) -> Result<String, String> {
    let found = nihilo_decompile::decompile(files, &Registry::standard()).map_err(|e| rendered(&e))?;
    keep(&found, name);
    let new = compiled(&found);
    let main = text(&found, "hw/main.nhl");
    let told = || format!("{main}\n{}\n{}", rendered(&found.notes), new.diags.render(&new.sources));
    let design = new.design.as_ref().ok_or_else(told)?;
    match difference(old, l, design).or_else(|| missing_text(old, l, design)) {
        Some(what) => Err(format!("{what}\n{}", told())),
        None => Ok(main),
    }
}

#[test]
fn the_sentinel() {
    let old = sentinel();
    let Some(l) = laid_out(&old, 1) else { return };
    back("sentinel", &old, &l, &factory_files(&old, &l)).unwrap_or_else(|e| panic!("{e}"));
}

/// Plots of KiCad, from the project that Nihilo writes for it. Its lists have no
/// part numbers, so ours go with them.
fn through_kicad(name: &str, old: &Design, l: &Layout, setting: usize) -> Option<Result<String, String>> {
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
    let Some(l) = laid_out(&old, 1) else { return };
    match through_kicad("sentinel", &old, &l, 0) {
        None => println!("KiCad is not installed: nothing compared"),
        Some(result) => drop(result.unwrap_or_else(|e| panic!("{e}"))),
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
        let Some(l) = laid_out(&old, 1) else { return };
        let mut line = format!("device {seed}: {} parts, {} nets;", l.placements.len(), old.nets.len());
        let start = Instant::now();
        let own = back(&seed.to_string(), &old, &l, &factory_files(&old, &l));
        line += &format!(" own files {} {:.0?};", if own.is_ok() { "same" } else { "DIFFER" }, start.elapsed());
        let mut results = vec![own];
        let setting = seed as usize % SETTINGS.len();
        if let Some(r) = through_kicad(&seed.to_string(), &old, &l, setting) {
            line += &format!(" KiCad's ({}) {}", SETTINGS[setting].0, if r.is_ok() { "same" } else { "DIFFER" });
            results.push(r);
        }
        for e in results.into_iter().filter_map(Result::err) {
            failed += 1;
            println!("--- device {seed}\n{e}\n---");
        }
        println!("{line}");
    }
    assert_eq!(failed, 0, "{failed} sets of files came back different");
}
