//! A device, laid out, written as factory files, read back and compiled again is
//! the same device.

mod common;

use common::compare::{compiled, difference, keep, rendered, text};
use common::devices::{design, sentinel, source};
use common::factory::{Labels, Lists, PLAIN, Style, files};
use common::layout::{Wish, lay_out};
use nihilo_ir::{Design, Layout};
use nihilo_lang::Registry;

fn there_and_back(name: &str, old: &Design, layout: &Layout, style: &Style) -> Result<String, String> {
    let files = files(old, layout, style);
    let found = nihilo_decompile::decompile(&files, &Registry::standard()).map_err(|e| rendered(&e))?;
    keep(&found, name);
    let new = compiled(&found);
    let main = text(&found, "hw/main.nhl");
    let told = || format!("{main}\n{}\n{}", rendered(&found.notes), new.diags.render(&new.sources));
    let design = new.design.as_ref().ok_or_else(told)?;
    match difference(old, layout, design) {
        Some(what) => Err(format!("{what}\n{}", told())),
        None => Ok(main),
    }
}

fn wish(seed: u64) -> Wish {
    let every = |n: u64| seed.is_multiple_of(n);
    Wish { seed, odd_angles: !every(3), both_sides: !every(2), pour: seed % 4 > 1, screws: seed % 3 == 1 }
}

fn style(seed: u64) -> Style {
    let origin = if seed % 5 == 4 { (100.0, 50.0) } else { (0.0, 0.0) };
    Style { inch: seed % 3 == 2, protel: seed.is_multiple_of(2), one_drill_file: seed % 7 == 3, origin, ..PLAIN }
}

#[test]
fn small_devices() {
    for seed in [1, 2, 3, 5] {
        let (old, layout) = lay_out(design(&source(seed)), &wish(seed));
        for labels in [Labels::Comments, Labels::None] {
            let style = Style { labels, ..style(seed) };
            if let Err(e) = there_and_back(&format!("{seed}"), &old, &layout, &style) {
                panic!("device {seed} with {style:?}: {e}");
            }
        }
    }
}

#[test]
fn the_sentinel() {
    let wish = Wish { seed: 1, odd_angles: false, both_sides: false, pour: true, screws: true };
    let (old, layout) = lay_out(sentinel(), &wish);
    for labels in [Labels::Comments, Labels::None] {
        let style = Style { labels, ..PLAIN };
        if let Err(e) = there_and_back(&format!("sentinel-{labels:?}"), &old, &layout, &style) {
            panic!("{style:?}: {e}");
        }
    }
}

/// The long version: `cargo test --release -p nihilo-decompile --test round_trip --
/// --ignored --nocapture`. NIHILO_SEEDS=10..20 picks devices.
#[test]
#[ignore = "takes minutes"]
fn many_devices() {
    let range = std::env::var("NIHILO_SEEDS").unwrap_or("0..40".into());
    let (from, to) = range.split_once("..").expect("from..to");
    let mut failed = 0;
    for seed in from.parse().unwrap()..to.parse().unwrap() {
        let begin = std::time::Instant::now();
        let (old, layout) = lay_out(design(&source(seed)), &wish(seed));
        let made = begin.elapsed();
        let mut line = format!("device {seed}: {} parts, {} nets, made in {made:.1?};", layout.placements.len(), old.nets.len());
        for labels in [Labels::Comments, Labels::Real, Labels::None] {
            let style = Style { labels, lists: Lists::Assembler, ..style(seed) };
            let begin = std::time::Instant::now();
            let result = there_and_back(&format!("{seed}-{labels:?}"), &old, &layout, &style);
            line += &format!(" {labels:?} {} {:.0?}", if result.is_ok() { "same" } else { "DIFFERS" }, begin.elapsed());
            if let Err(e) = result {
                failed += 1;
                println!("--- device {seed}, {style:?}\n{e}\n---");
            }
        }
        println!("{line}");
    }
    assert_eq!(failed, 0, "{failed} boards came back different");
}
