//! A list without places, as there is for boards that were soldered by hand. What is
//! printed beside pads tells which part they are for, and some parts fit only once.

mod common;

use common::compare::{compiled, difference_of_pads, keep, place, rendered};
use common::devices::{design, sentinel, source};
use common::factory::{Labels, PLAIN, Style, files};
use common::layout::{Wish, lay_out, real};
use nihilo_decompile::{Recovered, decompile};
use nihilo_ir::{Design, Layer, Layout, Placement};
use nihilo_lang::Registry;
use std::collections::BTreeMap;

type Files = Vec<(String, Vec<u8>)>;

/// The files of a board without a placement list and without names in the drawings.
fn given(old: &Design, layout: &Layout) -> Files {
    let mut all = files(old, layout, &Style { labels: Labels::None, ..PLAIN });
    all.retain(|(n, _)| !n.ends_with("cpl.csv"));
    all
}

fn read(name: &str, files: &Files) -> Recovered {
    let found = decompile(files, &Registry::standard()).unwrap_or_else(|e| panic!("{name}: {}", rendered(&e)));
    keep(&found, name);
    found
}

fn told(found: &Recovered, code: &str) -> Vec<String> {
    found.notes.0.iter().filter(|d| d.code == code).map(|d| d.message.clone()).collect()
}

fn boards() -> Vec<(String, Design, Layout)> {
    let wish = |seed| Wish { seed, odd_angles: false, both_sides: seed % 2 == 1, pour: seed % 2 == 0, screws: true };
    let others = (1..).map(|seed| (format!("unplaced-{seed}"), design(&source(seed)), seed));
    let all = std::iter::once(("unplaced-sentinel".to_string(), sentinel(), 4)).chain(others);
    let all = all.map(|(name, d, seed)| {
        let (old, layout) = lay_out(d, &wish(seed));
        (name, old, layout)
    });
    // From below, the holes of a header look the same: the reader says so (D014) and
    // takes it for one on top.
    let header = |d: &Design, p: &Placement| d.def(p.part).package == "connector/header";
    all.filter(|(_, d, l)| !l.placements.iter().any(|p| p.layer == Layer::Bottom && header(d, p))).take(4).collect()
}

#[test]
fn designators_beside_the_pads() {
    for (name, old, layout) in boards() {
        let found = read(&name, &given(&old, &layout));
        let new = compiled(&found);
        let new = new.design.unwrap_or_else(|| panic!("{name}: {}", new.diags.render(&new.sources)));
        assert_eq!(difference_of_pads(&old, &layout, &new), None, "{name}\n{}", rendered(&found.notes));
        assert_eq!(told(&found, "D010"), Vec::<String>::new(), "{name}");
        // Nobody has to look for what made the reader so sure.
        assert!(!told(&found, "D022").is_empty(), "{name}\n{}", rendered(&found.notes));
    }
}

/// Numbers of parts, by place and side, that a source or a layout has.
fn numbers(parts: impl Iterator<Item = ((f64, f64, Layer), String)>) -> BTreeMap<(i64, i64, usize), String> {
    parts.map(|((x, y, side), number)| (((x * 50.0).round() as i64, (y * 50.0).round() as i64, side as usize), number)).collect()
}

/// What the lists say about the parts of a board that came back.
fn known(found: &Recovered) -> BTreeMap<(i64, i64, usize), String> {
    let new = compiled(found).design.expect("it compiles");
    let number = |p: usize| new.parts[p].source.lcsc.clone().filter(|_| new.def(p).name != "TestPoint");
    let all = real(&new).into_iter().filter_map(|p| {
        let (x, y, _, layer) = place(&new, p)?;
        Some(((x, y, layer), number(p)?))
    });
    numbers(all)
}

#[test]
fn a_board_without_designators() {
    let (_, old, layout) = boards().remove(0);
    let mut files = given(&old, &layout);
    files.retain(|(n, _)| !n.ends_with("GTO") && !n.ends_with("GBO"));
    let found = read("unplaced-blank", &files);
    let new = known(&found);
    let there = layout.placements.iter().filter_map(|p| Some(((p.x_mm, p.y_mm, p.layer), old.parts[p.part].source.lcsc.clone()?)));
    let there = numbers(there);
    // Buzzer, diodes, transistor, sockets, button and chips fit on one place each.
    assert!(new.len() >= 9, "{new:?}");
    for (at, number) in &new {
        assert_eq!(there.get(at), Some(number), "{at:?}");
    }
    let missing = told(&found, "D010");
    assert_eq!(missing.len(), 1, "{missing:?}");
    // Parts of other values have the same pads; all 10 uF have pads of their own.
    for (name, lacks) in [("R1 (220", true), ("R4 (47k", true), ("C7 (1uF", true), ("10uF", false)] {
        assert_eq!(missing[0].contains(name), lacks, "{name}: {missing:?}");
    }
}

#[test]
fn a_bill_of_materials_of_another_board() {
    let all = boards();
    for (a, b) in [(1, 2), (2, 3), (3, 0), (0, 1)] {
        let mut mixed = given(&all[a].1, &all[a].2);
        mixed.retain(|(n, _)| !n.ends_with("bom.csv"));
        mixed.extend(given(&all[b].1, &all[b].2).into_iter().filter(|(n, _)| n.ends_with("bom.csv")));
        let found = read(&format!("unplaced-{a}-with-{b}"), &mixed);
        let what = told(&found, "D015");
        assert!(what.len() == 1 && what[0].contains("another board"), "{a} with {b}: {}", rendered(&found.notes));
    }
}
