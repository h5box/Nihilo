//! ZIP archives made by Python: whatever way they are packed, the board is the same.

mod common;

use common::compare::{compiled, difference};
use common::devices::{design, source};
use common::factory::{PLAIN, files};
use common::layout::{Dice, Wish, lay_out};
use common::{python, scratch};
use nihilo_decompile::decompile;
use nihilo_lang::Registry;
use std::path::Path;
use std::time::{Duration, Instant};

fn packed(mode: &str, dir: &Path) -> Option<Vec<u8>> {
    let out = scratch(&format!("archive-{mode}")).join("board.zip");
    python("archive.py", &[Path::new(mode), dir, &out])?;
    Some(std::fs::read(out).unwrap())
}

#[test]
fn every_way_of_packing() {
    let (old, layout) = lay_out(design(&source(1)), &Wish { seed: 1, odd_angles: false, both_sides: false, pour: true, screws: true });
    let plain = files(&old, &layout, &PLAIN);
    let expected = decompile(&plain, &Registry::standard()).unwrap();
    let dir = scratch("archive-files");
    for (name, data) in &plain {
        std::fs::write(dir.join(name), data).unwrap();
    }
    let read = |data: Vec<u8>| decompile(&[("board.zip".into(), data)], &Registry::standard());
    for mode in ["stored", "fast", "small", "piped", "nested"] {
        let Some(data) = packed(mode, &dir) else {
            println!("Python is not installed: nothing compared");
            return;
        };
        let found = read(data.clone()).unwrap_or_else(|e| panic!("{mode}: {e:?}"));
        assert_eq!(found.project, expected.project, "{mode}");
        // Every bit counts: what does not agree with its sum is not used.
        for seed in 0..12 {
            let mut dice = Dice::new(seed);
            let mut bad = data.clone();
            let at = dice.roll(bad.len());
            bad[at] ^= 1 << dice.roll(8);
            if let Ok(found) = read(bad) {
                let same = found.project == expected.project
                    || compiled(&found).design.is_some_and(|new| difference(&old, &layout, &new).is_none());
                assert!(same || !found.notes.0.is_empty(), "{mode}: a flip at {at} went unnoticed");
            }
        }
    }
}

#[test]
fn bombs_do_not_go_off() {
    // Twenty files of 300 MB of zeros, and 900 of 60 MB that look like copper.
    for (mode, told) in [("large", "300 MB"), ("many", "256 MB")] {
        let Some(data) = packed(mode, &scratch("archive-none")) else {
            println!("Python is not installed: nothing compared");
            return;
        };
        assert!(data.len() < 70 << 20, "{} bytes", data.len());
        let start = Instant::now();
        let refused = decompile(&[("board.zip".into(), data)], &Registry::standard()).unwrap_err();
        assert!(start.elapsed() < Duration::from_secs(20), "{mode}: {:?}", start.elapsed());
        assert!(refused.0.iter().any(|d| d.code == "D002" && d.message.contains(told)), "{refused:?}");
    }
}
