//! Files that are damaged, incomplete or of another board: a diagnostic or the right
//! result with a note, never a panic, and never for long.

mod common;

use common::busy;
use common::compare::{compiled, difference, keep_files};
use common::devices::{design, source};
use common::factory::{Labels, PLAIN, Style, files};
use common::layout::{Dice, Wish, lay_out};
use nihilo_decompile::{Recovered, decompile};
use nihilo_ir::{Copper, Design, Diags, Face, Layout, Track};
use nihilo_lang::Registry;
use std::time::Duration;

type Files = Vec<(String, Vec<u8>)>;

const UNMARKED: Style = Style { labels: Labels::None, ..PLAIN };

fn board(seed: u64) -> (Design, Layout) {
    lay_out(design(&source(seed)), &Wish { seed, odd_angles: false, both_sides: true, pour: false, screws: true })
}

/// Reads files, which must not take long.
fn read(files: &Files) -> Result<Recovered, Diags> {
    let start = busy();
    let found = decompile(files, &Registry::standard());
    let took = busy() - start;
    assert!(took < Duration::from_secs(15), "it took {took:?}");
    found
}

fn codes(d: &Diags) -> Vec<&str> {
    d.0.iter().map(|d| d.code.as_str()).collect()
}

/// What is different from the board that was read, if it could be read.
fn changed(old: &Design, layout: &Layout, found: &Recovered) -> Option<String> {
    match compiled(found).design {
        Some(new) => difference(old, layout, &new),
        None => Some("does not compile".into()),
    }
}

/// A track without which its net falls apart.
fn cut(layout: &Layout) -> (Layout, usize) {
    // The first track of a net with two pads begins at a pad.
    let k = layout.tracks.iter().position(|t| layout.vias.iter().all(|v| v.net != t.net)).expect("some net needs no via");
    let net = layout.tracks[k].net;
    let mut out = layout.clone();
    out.tracks.retain(|t| t.net != net);
    (out, net)
}

#[test]
fn a_missing_track() {
    let (old, layout) = board(1);
    let (without, net) = cut(&layout);
    for style in [PLAIN, UNMARKED] {
        let found = read(&files(&old, &without, &style)).unwrap();
        let what = changed(&old, &layout, &found).expect("a wire is missing");
        assert!(what.contains("wire"), "{what}");
        // Only names in the files can tell that something is missing.
        let told = found.notes.0.iter().find(|d| d.code == "D009");
        assert_eq!(told.is_some(), style.labels != Labels::None, "{:?}", found.notes);
        assert!(told.is_none_or(|d| d.message.contains("pieces")), "{:?} for {}", told, old.nets[net].name);
    }
}

#[test]
fn a_short() {
    let (old, mut layout) = board(1);
    let ends: Vec<_> = common::layout::contacts(&old, &layout).into_iter().filter(|c| c.layer != Some(Face::Bottom)).collect();
    let (a, b) = (&ends[0], ends.iter().find(|c| c.net != ends[0].net && c.net.is_some()).unwrap());
    layout.tracks.push(Track { net: a.net.unwrap(), layer: Copper(0), width_mm: 0.15, from: a.at, to: b.at });
    let found = read(&files(&old, &layout, &PLAIN)).unwrap();
    assert!(codes(&found.notes).contains(&"D009"), "{:?}", found.notes);
    assert!(changed(&old, &layout, &found).is_some());
    // Whatever the copper says, the source says it too.
    assert!(!codes(&found.notes).contains(&"D018"), "{:?}", found.notes);
}

#[test]
fn a_missing_file() {
    let (old, layout) = board(2);
    let all = files(&old, &layout, &UNMARKED);
    for (i, (name, _)) in all.iter().enumerate() {
        let mut left = all.clone();
        left.remove(i);
        match read(&left) {
            Err(e) => assert!(codes(&e).iter().any(|c| ["D001", "D004", "D007", "D021"].contains(c)), "{name}: {e:?}"),
            Ok(found) => {
                let same = changed(&old, &layout, &found);
                let told = codes(&found.notes).iter().any(|c| ["D004", "D010", "D011", "D012", "D014", "D016"].contains(c));
                assert!(told || same.is_none(), "{name}: {same:?}\n{:?}", found.notes);
            }
        }
    }
}

#[test]
fn a_file_cut_short() {
    let (old, layout) = board(2);
    let all = files(&old, &layout, &UNMARKED);
    for i in 0..all.len() {
        for share in [0, 3, 6, 9] {
            let mut cut = all.clone();
            let end = cut[i].1.len() * share / 10;
            cut[i].1.truncate(end);
            if let Ok(found) = read(&cut) {
                let same = changed(&old, &layout, &found);
                assert!(!found.notes.0.is_empty() || same.is_none(), "{} at {share}0 %: {same:?}", cut[i].0);
            }
        }
    }
}

#[test]
fn swapped_files() {
    let (old, layout) = board(1);
    let all = files(&old, &layout, &UNMARKED);
    let swap = |pairs: &[(&str, &str)]| {
        let mut out = all.clone();
        for (a, b) in pairs {
            let of = |e: &str| all.iter().position(|(n, _)| n.ends_with(e)).unwrap();
            (out[of(a)].1, out[of(b)].1) = (all[of(b)].1.clone(), all[of(a)].1.clone());
        }
        out
    };
    for pairs in [&[("GTL", "GBL")][..], &[("GTS", "GBS")], &[("GTP", "GBP")]] {
        let found = read(&swap(pairs)).unwrap();
        assert_eq!(changed(&old, &layout, &found), None, "{pairs:?}");
        assert!(found.notes.0.iter().any(|d| d.code == "D004" && d.message.contains("swapped")), "{pairs:?}: {:?}", found.notes);
    }
    // Without paste nobody can say which of the two is wrong.
    let mut two = swap(&[("GTL", "GBL")]);
    two.retain(|(n, _)| !n.ends_with("GTP") && !n.ends_with("GBP"));
    let refused = read(&two).unwrap_err();
    assert!(codes(&refused).contains(&"D004"), "{refused:?}");
}

#[test]
fn copper_without_pads() {
    let (old, layout) = board(1);
    let mut closed = files(&old, &layout, &UNMARKED);
    for (name, data) in &mut closed {
        if name.ends_with("GTS") || name.ends_with("GBS") {
            *data = b"%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.1*%\nM02*\n".to_vec();
        }
    }
    let refused = read(&closed).unwrap_err();
    assert!(codes(&refused).contains(&"D021"), "{refused:?}");
}

#[test]
fn lists_of_another_board() {
    let (old, layout) = board(1);
    let (other, there) = board(2);
    let is_list = |n: &(String, Vec<u8>)| n.0.ends_with(".csv");
    let mut mixed = files(&old, &layout, &UNMARKED);
    mixed.retain(|n| !is_list(n));
    mixed.extend(files(&other, &there, &UNMARKED).into_iter().filter(is_list));
    let found = read(&mixed).unwrap();
    assert!(codes(&found.notes).contains(&"D015"), "{:?}", found.notes);
    assert!(!codes(&found.notes).contains(&"D018"), "{:?}", found.notes);
}

#[test]
fn a_list_with_more_than_the_board() {
    let (old, layout) = board(1);
    let mut all = files(&old, &layout, &PLAIN);
    let bom = all.iter_mut().find(|(n, _)| n.ends_with("bom.csv")).unwrap();
    bom.1.extend_from_slice(b"Socket,R1-1,,\nScrew,,,\nRelay,K7,,C99999999\n");
    let found = read(&all).unwrap();
    assert_eq!(changed(&old, &layout, &found), None);
    let told: Vec<&str> = found.notes.0.iter().filter(|d| d.code == "D010").map(|d| d.message.as_str()).collect();
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told.iter().any(|m| m.starts_with("K7 (Relay) is on the list, but")), "{told:?}");
    assert!(told.iter().any(|m| m.starts_with("R1-1 (Socket) goes with R1")), "{told:?}");
}

/// The number decides what a part is. If the value beside it is another one, somebody has to
/// look at the old board.
#[test]
fn a_number_that_stands_for_something_else() {
    let (old, layout) = board(1);
    let plain = files(&old, &layout, &PLAIN);
    let bom = plain.iter().position(|(n, _)| n.ends_with("bom.csv")).unwrap();
    let list = String::from_utf8(plain[bom].1.clone()).unwrap();
    // The first line about parts whose designators begin with the letter.
    let is_of = |l: &str, letter: char| l.split(',').nth(1).is_some_and(|d| d.trim_matches('"').starts_with(letter));
    let line = |letter: char| list.lines().skip(1).find(|l| is_of(l, letter)).unwrap();
    let told = |from: &str, to: String| {
        let mut changed = plain.clone();
        changed[bom].1 = list.replace(from, &to).into_bytes();
        let found = read(&changed).unwrap();
        found.notes.0.into_iter().filter(|d| d.code == "D013").map(|d| d.message).collect::<Vec<_>>()
    };
    assert_eq!(told("", String::new()), [""; 0]);

    let (resistor, capacitor) = (line('R'), line('C'));
    let number = |l: &str| l.rsplit(',').next().unwrap().to_string();
    // A capacitor that has got the number of a resistor.
    let wrong = told(capacitor, capacitor.replace(&number(capacitor), &number(resistor)));
    assert!(!wrong.is_empty() && wrong.iter().all(|m| m.contains(&format!("but {} is a Res(", number(resistor)))), "{wrong:?}");
    // A resistor whose value was changed, but not its number.
    let value = resistor.split(',').next().unwrap().trim_matches('"');
    let wrong = told(resistor, resistor.replacen(value, "123k", 1));
    let start = format!(": the list says `123k`, but {} is a Res(", number(resistor));
    assert!(!wrong.is_empty() && wrong.iter().all(|m| m.contains(&start)), "{wrong:?}");
}

#[test]
fn nothing_and_too_much() {
    let archive = |entry: &[u8]| {
        let mut out = entry.to_vec();
        out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        out.extend_from_slice(&[0; 14]);
        out
    };
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("nothing.gbr", Vec::new()),
        ("empty.zip", archive(b"")),
        ("broken.zip", b"PK\x03\x04 and then nothing of the kind".to_vec()),
        ("zeros.gbr", vec![0; 300 << 20]),
        ("spaces.drl", vec![b' '; 50 << 20]),
        ("lines.csv", b"a,b,c\n".repeat(2 << 20)),
        ("stars.gbr", [b"%FSLAX46Y46*%%MOMM*%".to_vec(), vec![b'*'; 60 << 20]].concat()),
        ("digits.gbr", [b"%FSLAX46Y46*%%MOMM*%X".to_vec(), vec![b'9'; 60 << 20]].concat()),
        ("noise.bin", (0..1 << 20).map(|i: u32| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect()),
    ];
    for (name, data) in cases {
        let refused = read(&vec![(name.to_string(), data)]).unwrap_err();
        assert!(refused.has_errors(), "{name}");
    }
    assert!(read(&Files::new()).unwrap_err().has_errors());
}

/// Pictures and hatched areas are made of strokes that cover each other many times.
#[test]
fn a_dense_drawing() {
    let (old, layout) = board(1);
    let mut all = files(&old, &layout, &PLAIN);
    let mut dice = Dice::new(1);
    let mut drawn = String::from("%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.1*%\nD10*\n");
    for _ in 0..20_000 {
        let (x, y) = (20_000 + dice.roll(4000), 20_000 + dice.roll(4000));
        let (to_x, to_y) = (x + dice.roll(600) - 300, y + dice.roll(600) - 300);
        drawn += &format!("X{x}000Y{y}000D02*\nX{to_x}000Y{to_y}000D01*\n");
    }
    let print = all.iter_mut().find(|(n, _)| n.ends_with("GTO")).unwrap();
    print.1 = (drawn + "M02*\n").into_bytes();
    let start = busy();
    let found = read(&all).unwrap();
    let took = busy() - start;
    assert!(took < Duration::from_secs(5), "it took {took:?}");
    assert_eq!(changed(&old, &layout, &found), None);
}

/// A region whose sides cross everywhere has more corners than fit into memory.
#[test]
fn a_tangle() {
    let (old, layout) = board(1);
    let corner = |i: usize| format!("X{}000Y{}000", i * 7919 % 49999, i * 104729 % 37999);
    let corners: Vec<String> = (0..100_000).map(corner).collect();
    let region = format!("G36*\nX0Y0D02*\n{}D01*\nG37*\n", corners.join("D01*\n"));
    let outline = format!("%AMT*4,1,19999,{},0*%\n", corners[..20_000].join(",").replace("000Y", ",").replace("000", "").replace('X', ""));
    for drawn in [region, outline + "%ADD10T*%\nD10*\nX0Y0D03*\n"] {
        let mut all = files(&old, &layout, &PLAIN);
        let print = all.iter_mut().find(|(n, _)| n.ends_with("GTO")).unwrap();
        print.1 = format!("%FSLAX46Y46*%\n%MOMM*%\n{drawn}M02*\n").into_bytes();
        let found = match read(&all) {
            Ok(found) => found.notes,
            Err(e) => e,
        };
        assert!(found.0.iter().any(|d| d.code == "D006" && d.message.contains("crosses itself")), "{found:?}");
    }
}

/// One corner of a pour lies far away, some with a decimal point in the number.
#[test]
fn a_distant_corner() {
    let (old, layout) = board(1);
    let all = files(&old, &layout, &PLAIN);
    for far in ["X99999.0Y99999.0", "X99999000000Y99999000000", "X3602580.0Y0", "X1e300Y0"] {
        for kind in ["GTL", "GBL", "GTO", "GKO", "GTS"] {
            let mut bad = all.clone();
            let file = bad.iter_mut().find(|(n, _)| n.ends_with(kind)).unwrap();
            let text = String::from_utf8_lossy(&file.1).replace("M02*", &format!("G36*\nX0Y0D02*\nX1000000Y0D01*\n{far}D01*\nG37*\nM02*"));
            file.1 = text.into_bytes();
            let found = match read(&bad) {
                Ok(found) => found.notes,
                Err(e) => e,
            };
            assert!(far.contains("99999") || codes(&found).contains(&"D006"), "{far} in {kind}: {found:?}");
        }
    }
}

/// Flips bits all over the files. The names in them show most of the damage; what
/// they do not show must at least not stop the reader.
fn flips(seeds: std::ops::Range<u64>) -> (usize, usize, usize) {
    let (old, layout) = board(2);
    let all = files(&old, &layout, &PLAIN);
    let (mut refused, mut right, mut silent) = (0, 0, 0);
    for seed in seeds {
        let mut dice = Dice::new(seed);
        let mut bad = all.clone();
        for _ in 0..1 + dice.roll(6) {
            let i = dice.roll(bad.len());
            let at = dice.roll(bad[i].1.len());
            bad[i].1[at] ^= 1 << dice.roll(8);
        }
        match read(&bad) {
            Err(e) => {
                assert!(e.has_errors());
                refused += 1;
            }
            Ok(found) => match changed(&old, &layout, &found) {
                None => right += 1,
                Some(what) if found.notes.0.iter().all(|d| ["D011", "D016"].contains(&d.code.as_str())) => {
                    println!("seed {seed}: {what}");
                    keep_files(&bad, &format!("flipped-{seed}"));
                    silent += 1;
                }
                Some(_) => {}
            },
        }
    }
    (refused, right, silent)
}

#[test]
fn flipped_bits() {
    flips(0..12);
}

/// `cargo test --release -p nihilo-decompile --test damage -- --ignored --nocapture`.
/// NIHILO_SEEDS=100..200 picks sets, NIHILO_OUT keeps those that fooled the reader.
#[test]
#[ignore = "takes minutes"]
fn many_flipped_bits() {
    let range = std::env::var("NIHILO_SEEDS").unwrap_or("100..1100".into());
    let (from, to) = range.split_once("..").expect("from..to");
    let seeds = from.parse().unwrap()..to.parse().unwrap();
    let count = seeds.end - seeds.start;
    let (refused, right, silent) = flips(seeds);
    println!("{count} damaged sets: {refused} refused, {right} read right, {silent} different without a word");
}
