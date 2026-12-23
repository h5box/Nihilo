//! The rule check, on boards that are right and on boards that are not.

#[path = "drc/board.rs"]
mod board;
#[path = "drc/mutate.rs"]
mod mutate;
#[path = "kicad/referee.rs"]
mod referee;

use board::{both_sides, finished, finished_at, sentinel};
use mutate::{Mutant, mutants};
use nihilo_fab::drc;
use nihilo_ir::*;
use referee::{Scratch, installed, script};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// Angles at which parts stand on the board with two sides.
const ODD: &[f64] = &[0.0, 37.0, 90.0, 122.5, 211.0, 270.0, 333.0];

#[test]
fn a_good_board_gives_no_finding() {
    for (d, angles) in [(sentinel(), &[0.0, 90.0, 180.0, 270.0][..]), (both_sides(), ODD)] {
        let l = finished_at(&d, 1, angles);
        let found = drc(&d, &l);
        assert!(found.0.is_empty(), "{}", found.render(&Default::default()));
    }
}

/// What both checks know, by the name of the rule.
fn ours(code: &str) -> &'static str {
    match code {
        "F010" | "F016" => "clearance",
        "F011" => "hole",
        "F012" => "edge",
        "F013" => "hole to hole",
        "F014" => "narrow",
        "F002" | "F015" => "pieces",
        "F017" => "keep-out",
        "F018" => "mask",
        "F019" => "silk",
        "F020" => "parts",
        "F021" => "",
        _ => "damaged",
    }
}

fn kicads(kind: &str) -> &'static str {
    match kind {
        "clearance" | "shorting_items" | "tracks_crossing" | "zones_intersect" => "clearance",
        "hole_clearance" => "hole",
        "copper_edge_clearance" => "edge",
        "hole_near_hole" | "holes_co_located" => "hole to hole",
        "track_width" | "annular_width" | "drill_out_of_range" | "via_diameter" | "connection_width" => "narrow",
        "unconnected_items" | "isolated_copper" => "pieces",
        "items_not_allowed" => "keep-out",
        "solder_mask_bridge" => "mask",
        "courtyards_overlap" => "parts",
        // Hints of KiCad that no rule of ours stands behind.
        "track_dangling" | "via_dangling" | "starved_thermal" | "copper_sliver" | "silk_overlap" => "",
        _ => "other",
    }
}

/// Findings of KiCad that have no counterpart in ours, and rules that only we find
/// broken, as far as there is no known reason.
fn unexplained(d: &Design, l: &Layout, own: &Diags, theirs: &[Value]) -> Vec<String> {
    let mut out = Vec::new();
    let nets = |x: &Value| -> Vec<String> {
        let items = x[3].as_array().unwrap().iter().map(|i| i[2].as_str().unwrap());
        items.filter_map(|i| Some(i.split_once('[')?.1.split_once(']')?.0.to_string())).filter(|n| n != "<no net>").collect()
    };
    let told = |rule: &str, x: &Value| {
        let names = nets(x);
        own.0.iter().any(|f| ours(&f.code) == rule && names.iter().all(|n| f.subject.contains(n)))
    };
    // A neck that keeps a net together is a piece missing to KiCad, or the other way round.
    let torn = own.0.iter().any(|f| f.code == "F014" && f.help.as_ref().is_some_and(|h| h.contains("in pieces")));
    for x in theirs {
        let (kind, text) = (x[0].as_str().unwrap(), x[2].as_str().unwrap());
        let rule = kicads(kind);
        let peg = x[3].to_string().contains("NPTH");
        let fine = rule.is_empty()
            || told(rule, x)
            // Copper that is too close to a pad is also too close to the hole in it and to
            // the opening around it. We say so once.
            || (rule == "mask" || (rule == "hole" && !peg)) && told("clearance", x)
            || rule == "pieces" && torn
            // KiCad overlooks rounding everywhere but here.
            || kind == "track_width" && text.split("actual ").nth(1).unwrap().starts_with("0.199") && l.tracks.iter().all(|t| t.width_mm > 0.1995)
            // It draws arcs up to 0.005 mm too large when it looks for necks.
            || kind == "connection_width" && almost_touching(d, l);
        if !fine {
            out.push(format!("only KiCad: {kind} {text} {}", x[3]));
        }
    }
    let kicad: BTreeSet<&str> = theirs.iter().map(|x| kicads(x[0].as_str().unwrap())).collect();
    for x in &own.0 {
        let rule = ours(&x.code);
        let fine = kicad.contains(rule)
            || match &x.code[..] {
                // Letters are strokes to KiCad, it repairs wrong nets while it loads a board,
                // and it knows nothing of the source.
                "F003" | "F019" | "F021" => true,
                // It does not measure from areas to the edge.
                "F012" => x.message.starts_with("the area") || x.message.contains("breaks through"),
                // It looks for necks from corner to corner, and only where one points inwards.
                "F014" => x.message.contains(" narrows to "),
                // Its courtyards know nothing of heights, lids and the edge.
                "F020" => !x.message.contains("same place on the board"),
                _ => false,
            };
        if !fine {
            out.push(format!("only we: {} {}", x.code, x.message));
        }
    }
    out
}

/// Whether copper of one net comes closer to itself than KiCad can tell.
fn almost_touching(d: &Design, l: &Layout) -> bool {
    let close = |all: &[Polygon]| (1..all.len()).any(|i| (0..i).any(|k| nihilo_geom::gap(&all[i..=i], &all[k..=k]) < 0.01));
    Layer::ALL.iter().any(|layer| (0..d.nets.len()).any(|net| close(&nihilo_geom::copper::of_net(d, l, *layer, net))))
}

fn compare(d: &Design, all: &[Mutant], name: &str) -> (usize, String) {
    let scratch = Scratch::new(name);
    let mut list = String::new();
    for (i, m) in all.iter().enumerate() {
        let _ = writeln!(list, "{}", scratch.export(d, &m.layout, &i.to_string()).display());
    }
    let paths = scratch.dir.join("boards.txt");
    std::fs::write(&paths, list).unwrap();
    let theirs = script("check.py", &[&paths]);
    let mut said = String::new();
    let mut differ = 0;
    for (i, (m, theirs)) in all.iter().zip(theirs.as_array().unwrap()).enumerate() {
        let own = drc(d, &m.layout);
        let list = theirs.as_array().unwrap();
        let mine: BTreeSet<&str> = own.0.iter().map(|x| ours(&x.code)).filter(|x| !x.is_empty()).collect();
        let kicad: BTreeSet<&str> = list.iter().map(|x| kicads(x[0].as_str().unwrap())).filter(|x| !x.is_empty()).collect();
        let open = unexplained(d, &m.layout, &own, list);
        differ += usize::from(!open.is_empty());
        let sign = if !open.is_empty() {
            "!="
        } else if mine == kicad {
            "=="
        } else {
            "~="
        };
        let _ = writeln!(said, "{sign} {i} {}: {mine:?} | {kicad:?}", m.name);
        for x in open {
            let _ = writeln!(said, " ?? {x}");
        }
        for x in &own.0 {
            let _ = writeln!(said, "    {} {}", x.code, x.message);
        }
        for x in list {
            let _ = writeln!(said, "    {} {} {}", x[0].as_str().unwrap(), x[2], x[3]);
        }
    }
    (differ, said)
}

#[test]
#[ignore = "a campaign: NIHILO_KEEP=dir NIHILO_MUTANTS=300 cargo test --test drc -- --ignored campaign"]
fn campaign() {
    assert!(installed());
    let n = std::env::var("NIHILO_MUTANTS").map_or(100, |n| n.parse().unwrap());
    let seed = std::env::var("NIHILO_SEED").map_or(1, |n| n.parse().unwrap());
    let (d, good) = match std::env::var("NIHILO_BOARD").as_deref() {
        Ok("both") => {
            let d = both_sides();
            let good = finished_at(&d, seed, ODD);
            (d, good)
        }
        _ => {
            let d = sentinel();
            let good = finished(&d, seed);
            (d, good)
        }
    };
    let mut all = mutants(&d, &good, seed, n);
    if let Ok(only) = std::env::var("NIHILO_ONLY") {
        let only: Vec<usize> = only.split(',').map(|i| i.parse().unwrap()).collect();
        all = all.into_iter().enumerate().filter(|(i, _)| only.contains(i)).map(|(_, m)| m).collect();
    }
    let (differ, said) = compare(&d, &all, "campaign");
    if let Ok(keep) = std::env::var("NIHILO_KEEP") {
        std::fs::write(std::path::Path::new(&keep).join("campaign.txt"), &said).unwrap();
    }
    println!("{differ} of {n} differ");
}

#[test]
#[ignore]
fn clock() {
    let d = sentinel();
    let l = finished(&d, 1);
    for _ in 0..3 {
        let t = std::time::Instant::now();
        drc(&d, &l);
        eprintln!("total {:?}", t.elapsed());
    }
}
