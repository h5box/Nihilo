//! The boards of the examples as `fab --effort 4` lays them out if none is kept: to be made before and after a change of the placer or the
//! router and held against each other. Hours: `cargo test -p nihilo --lib the_boards_of_examples_1 -- --ignored --nocapture`.

use super::*;
use crate::known::Known;
use nihilo_fab::{LayoutOptions, drc, warmest_kelvin};
use nihilo_lang::Found;
use std::collections::BTreeSet;
use std::time::Instant;

const GROUPS: usize = 8;

/// Below `dir`, without the programs on bought boards in `truth`.
fn devices(dir: &Path, all: &mut BTreeSet<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap()) {
        let left_out = ["truth", "build"].iter().any(|n| e.file_name() == *n);
        if e.file_type().unwrap().is_dir() && !left_out {
            devices(&e.path(), all);
        } else if e.file_name() == "nihilo.toml" {
            all.insert(dir.to_path_buf());
        }
    }
}

/// `None` for what has no board of its own.
fn laid(dir: &Path, cache: &Path) -> Option<String> {
    let Ok(Found::Device(_)) = Found::load(dir) else { return None };
    let mut quiet = |_: &str| ();
    let mut ctx = Context { dir: dir.to_path_buf(), progress: &mut quiet, cancel: Default::default() };
    let s = match sound(&ctx) {
        Ok(Ok(s)) => s,
        Ok(Err(why)) => return Some(format!("is refused: {}", why.diags.0.iter().find(|x| x.is_error())?.message)),
        Err(why) => return Some(format!("is refused: {}", why.0[0].message)),
    };
    let d = &s.design;
    if d.board.coppers().count() == 0 || d.real_parts().count() < 2 {
        return None;
    }
    let (mut known, begun) = (Known::new(d), Instant::now());
    known.simulate(&s, nihilo_native::final_word(d), &mut ctx.watch());
    let (shown, played) = (Shown::by(d, &known.runs), begun.elapsed().as_secs());
    let (begun, mut said) = (Instant::now(), Vec::new());
    // Beside no board that is kept, and not from the results of an earlier program.
    let project = Project { root: cache.to_path_buf(), ..Project::detached() };
    let mut hear = |what: &str| said.push(what.to_string());
    let mut watch = Context { dir: cache.to_path_buf(), progress: &mut hear, cancel: Default::default() };
    let l = match laid_out(&project, d, &shown, &LayoutOptions { effort: 4, ..Default::default() }, &Taken::default(), &mut watch.watch()) {
        Ok(l) => l,
        Err(why) => return Some(format!("has no board: {}", why.0[0].message)),
    };
    let errors = drc(d, &l).0.iter().filter(|x| x.is_error()).count();
    let length = |t: &Track| {
        let (x, y) = (t.to.0 - t.from.0, t.to.1 - t.from.1);
        (x * x + y * y).sqrt()
    };
    let length: f64 = l.tracks.iter().map(length).sum();
    let places = said.iter().filter(|what| what.contains("trying other places")).count();
    Some(format!(
        "{}: {} missing, {:.1} K too warm, {errors} errors, {length:.0} mm of track, {} vias; {places} times other places; {played} s played, {} s laid out",
        &sha256(&serde_json::to_vec(&l).unwrap())[..12],
        l.unrouted.len(),
        warmest_kelvin(d, &shown, &l),
        l.vias.len(),
        begun.elapsed().as_secs(),
    ))
}

fn group(n: usize) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").canonicalize().unwrap();
    let mut all = BTreeSet::new();
    devices(&root, &mut all);
    assert!(all.len() > 32);
    for dir in all.iter().skip(n - 1).step_by(GROUPS) {
        let cache = std::env::temp_dir().join(format!("nihilo-boards-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&cache).unwrap();
        let name = dir.strip_prefix(&root).unwrap().display();
        match laid(dir, &cache) {
            Some(what) => println!("{name}: {what}"),
            None => println!("{name}: no board of its own"),
        }
        std::fs::remove_dir_all(&cache).unwrap();
    }
}

#[test]
#[ignore = "hours"]
fn the_boards_of_examples_1() {
    group(1);
}

#[test]
#[ignore = "hours"]
fn the_boards_of_examples_2() {
    group(2);
}

#[test]
#[ignore = "hours"]
fn the_boards_of_examples_3() {
    group(3);
}

#[test]
#[ignore = "hours"]
fn the_boards_of_examples_4() {
    group(4);
}

#[test]
#[ignore = "hours"]
fn the_boards_of_examples_5() {
    group(5);
}

#[test]
#[ignore = "hours"]
fn the_boards_of_examples_6() {
    group(6);
}

#[test]
#[ignore = "hours"]
fn the_boards_of_examples_7() {
    group(7);
}

#[test]
#[ignore = "hours"]
fn the_boards_of_examples_8() {
    group(8);
}
