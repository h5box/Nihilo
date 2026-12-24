//! A device, laid out, written as factory files, read back and compiled again is
//! the same device.

mod common;

use common::compare::{compiled, difference, keep, keep_files, other_error, other_text, rendered, text};
use common::devices::{design, sentinel, source};
use common::factory::{Labels, Lists, PLAIN, Style, files};
use common::layout::{Wish, lay_out};
use nihilo_geom::place;
use nihilo_ir::{Design, Layout};
use nihilo_lang::Registry;

fn there_and_back(name: &str, old: &Design, layout: &Layout, style: &Style) -> Result<String, String> {
    let files = files(old, layout, style);
    keep_files(&files, &format!("{name}/factory"));
    let found = nihilo_decompile::decompile(&files, &Registry::standard()).map_err(|e| rendered(&e))?;
    keep(&found, name);
    let new = compiled(&found);
    let main = text(&found, "hw/main.nhl");
    let told = || format!("{main}\n{}\n{}", rendered(&found.notes), new.diags.render(&new.sources));
    let design = new.design.as_ref().ok_or_else(told)?;
    // The crude layout knows nothing of courtyards.
    let other = || other_text(old, layout, design).or_else(|| other_error(old, design, &["C035"]));
    match difference(old, layout, design).or_else(other) {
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

#[test]
fn an_image_comes_along() {
    let (old, layout) = lay_out(design(&source(1)), &wish(1));
    let mut files = files(&old, &layout, &PLAIN);
    // A jump over a table of vectors, as the start of a program looks.
    let image: Vec<u8> = [0x6f, 0x00, 0x00, 0x0a].into_iter().chain((0..2000).map(|i| (i * 7 % 251) as u8)).collect();
    files.push(("old-device.bin".into(), image.clone()));
    let found = nihilo_decompile::decompile(&files, &Registry::standard()).unwrap();
    let kept = found.project.iter().find(|(n, _)| n == "fw/firmware.bin").expect("the image is part of the project");
    assert_eq!(kept.1, image);
    assert!(text(&found, "nihilo.toml").contains("firmware = [\"fw/firmware.bin\"]"), "{}", text(&found, "nihilo.toml"));
    assert!(text(&found, "hw/main.nhl").contains("the image that came with the files runs"));
    assert!(found.notes.0.iter().any(|d| d.code == "D016" && d.message.contains("old-device.bin")), "{:?}", found.notes);
    assert!(!compiled(&found).diags.has_errors());
}

/// Places far from the pin that a capacitor serves: said while reading, for the same ones that `fab` refuses then.
#[test]
fn capacitors_too_far_from_their_pins() {
    let mut there = 0;
    for seed in 0..5 {
        let (old, layout) = lay_out(design(&source(seed)), &wish(seed));
        let found = nihilo_decompile::decompile(&files(&old, &layout, &PLAIN), &Registry::standard()).unwrap();
        let new = compiled(&found).design.expect("it compiles");
        let placed = Layout { placements: new.real_parts().filter_map(|(p, _)| place::fixed(&new, p)).collect(), ..Layout::default() };
        let refused = place::misses(&new, &placed).into_iter();
        let mut refused: Vec<&str> = refused.map(|(part, ..)| new.parts[part].path.as_str()).collect();
        let far = found.notes.0.iter().filter(|d| d.code == "D023");
        let mut said: Vec<&str> = far.filter_map(|d| d.message.split(' ').next()).collect();
        refused.sort_unstable();
        said.sort_unstable();
        assert_eq!(said, refused, "device {seed}\n{}", rendered(&found.notes));
        there += said.len();
    }
    assert!(there > 0);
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
