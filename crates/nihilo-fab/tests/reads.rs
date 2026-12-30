//! A layout is kept under a name of what it reads, so nothing that is missing there may have a part in it: whoever sees only that comes to
//! the board of whoever sees all.

use nihilo_fab::{LayoutOptions, Shown, layout_for, reads};
use nihilo_ir::*;
use nihilo_lang::{Project, compile};

fn example(name: &str) -> Design {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/");
    let c = compile(&Project::load(format!("{root}{name}").as_ref()).unwrap());
    c.design.unwrap_or_else(|| panic!("{name}: {}", c.diags.render(&c.sources)))
}

fn same(name: &str, shown: impl Fn(&Design) -> Shown) -> bool {
    let d = example(name);
    let shown = shown(&d);
    let (seen, warm) = reads(&d, &shown);
    let laid = |d: &Design| layout_for(d, &shown, &LayoutOptions { effort: 1, ..LayoutOptions::default() }, &mut |_| ());
    let (all, less) = (laid(&d).unwrap(), laid(&seen).unwrap());
    assert_eq!(all, less, "{name}");
    assert!(!all.tracks.is_empty(), "{name}");
    warm
}

/// Sensors, a radio, displays and a pair of a bus.
#[test]
fn boards_that_stay_cool() {
    for name in ["sentinel", "room-climate", "blind/busbar-thermometer", "wifi-lamp"] {
        assert!(!same(name, |_| Shown::default()), "{name} states no current");
    }
}

/// Bridges with shunts, motors and stated currents: copper is asked how warm it gets, and rings are looked for.
#[test]
fn boards_that_get_warm() {
    for name in ["busbars/reader", "arm/board", "two-legs/board", "gripper/board"] {
        assert!(same(name, |_| Shown::default()), "{name} states currents");
    }
}

/// Currents that only the runs have shown count as well.
#[test]
fn a_current_that_was_seen() {
    let shown = |d: &Design| {
        let supply = (0..d.nets.len()).find(|n| d.nets[*n].is_supply() && *n != d.ground).unwrap();
        Shown { nets: vec![(supply, 1.5)], ..Shown::default() }
    };
    assert!(same("sentinel", shown));
}
