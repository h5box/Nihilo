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
use nihilo_geom::{Shape, area, contains, copper, distance, gap, grow, intersect, place, subtract, union};
use nihilo_ir::*;
use referee::{Scratch, installed, script};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::slice::from_ref;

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
        "silk_over_copper" | "silk_edge_clearance" => "silk",
        // Hints of KiCad that no rule of ours stands behind.
        "track_dangling" | "via_dangling" | "starved_thermal" | "copper_sliver" | "silk_overlap" => "",
        _ => "other",
    }
}

/// Findings of one check that have no counterpart in the other, as far as there is no
/// known reason.
fn unexplained(d: &Design, l: &Layout, own: &Diags, theirs: &[Value]) -> Vec<String> {
    let mut out = Vec::new();
    // Both speak of the same if ours names all nets of KiCad's.
    let same = |rule: &str, f: &Diag, x: &Value| ours(&f.code) == rule && nets(x).iter().all(|n| f.subject.contains(n));
    let told = |rule: &str, x: &Value| own.0.iter().any(|f| same(rule, f, x));
    let neck = |f: &Diag| f.code == "F014" && f.message.contains(" narrows to ");
    for x in theirs {
        let (kind, text) = (x[0].as_str().unwrap(), x[2].as_str().unwrap());
        let rule = kicads(kind);
        let peg = x[3].to_string().contains("NPTH");
        let fine = rule.is_empty()
            || told(rule, x)
            // Copper that is too close to a pad is also too close to the hole in it and to
            // the opening around it. We say so once.
            || (rule == "mask" || (rule == "hole" && !peg)) && told("clearance", x)
            // Pieces that hang together by a neck are apart, whatever the finding is called.
            || rule == "pieces" && own.0.iter().any(|f| same("narrow", f, x) && f.help.as_ref().is_some_and(|h| h.contains("in pieces")))
            // KiCad overlooks rounding everywhere but in these two.
            || matches!(kind, "track_width" | "copper_edge_clearance") && lack(text) <= 0.0005
            // Beside a neck it names whatever is near, of any net.
            || kind == "connection_width" && own.0.iter().any(|f| neck(f) && beside(f, x))
            // It draws arcs up to 0.005 mm too large when it looks for necks, and it measures
            // from rim to rim across gaps too.
            || kind == "connection_width" && (nets(x).iter().any(|n| almost_touching(d, l, n)) || !neck_at_tracks(d, l, x));
        if !fine {
            out.push(format!("only KiCad: {kind} {text} {}", x[3]));
        }
    }
    for f in &own.0 {
        let rule = ours(&f.code);
        let fine = theirs.iter().any(|x| kicads(x[0].as_str().unwrap()) == rule && (same(rule, f, x) || neck(f) && beside(f, x)))
            || match &f.code[..] {
                // Letters are strokes to KiCad, it repairs wrong nets while it loads a board,
                // and it knows nothing of the source.
                "F003" | "F019" | "F021" => true,
                // It does not measure from areas and holes to the edge.
                "F012" => ["the area", "a screw hole", "an unplated hole"].iter().any(|x| f.message.starts_with(x)),
                // Slots are milled, so it does not count them as holes.
                "F013" => at_slot(d, l, f),
                // It looks for necks from corner to corner, and only where one points inwards.
                "F014" => neck(f) && narrow(d, l, f),
                "F015" => f.message.contains("hangs together only") && narrow(d, l, f),
                // It does not mind an area that lies on a pad with a hole without a gap.
                "F017" => f.message.starts_with("the gap between") && solid(d, l, f),
                // It lets vias stand in pads.
                "F018" => f.message.contains("a via of"),
                // Its courtyards know nothing of heights, lids and the edge.
                "F020" => !f.message.contains("same place on the board"),
                _ => false,
            };
        if !fine {
            out.push(format!("only we: {} {}", f.code, f.message));
        }
    }
    out
}

/// Where a finding of ours is.
fn spot(f: &Diag) -> ((f64, f64), Face) {
    let at = (f.data["at"][0].as_f64().unwrap(), f.data["at"][1].as_f64().unwrap());
    (at, if f.data["layer"] == "top" { Face::Top } else { Face::Bottom })
}

fn at_slot(d: &Design, l: &Layout, f: &Diag) -> bool {
    let (at, _) = spot(f);
    let pads = l.placements.iter().flat_map(|p| d.footprint(p.part).pads.iter().map(move |x| (p, x)));
    let mut slots = pads.filter(|(_, x)| x.drill.is_some_and(|(w, h)| w != h)).filter_map(|(p, x)| place::hole(p, x));
    slots.any(|s| s.distance_to(at) < d.board.rules.hole_to_hole_mm)
}

/// The nets that a finding of KiCad names.
fn nets(x: &Value) -> Vec<String> {
    let items = x[3].as_array().unwrap().iter().map(|i| i[2].as_str().unwrap());
    items.filter_map(|i| Some(i.split_once('[')?.1.split_once(']')?.0.to_string())).filter(|n| n != "<no net>").collect()
}

fn copper_of(d: &Design, l: &Layout, layer: Copper, net: &str) -> Vec<Polygon> {
    let id = d.nets.iter().position(|n| n.name == net).unwrap();
    copper::of_net(d, l, layer, id)
}

/// Whether copper of a net comes closer to itself than KiCad can tell.
fn almost_touching(d: &Design, l: &Layout, net: &str) -> bool {
    let close = |all: &[Polygon]| (1..all.len()).any(|i| (0..i).any(|k| gap(&all[i..=i], &all[k..=k]) < 0.01));
    Face::ALL.iter().any(|layer| close(&copper_of(d, l, d.board.copper(*layer), net)))
}

/// By how much a finding of KiCad misses its limit: "min width 0.2200 mm; actual 0.2196 mm)".
fn lack(text: &str) -> f64 {
    let (must, is) = text.split_once(" mm; actual ").unwrap();
    let must: f64 = must.rsplit(' ').next().unwrap().parse().unwrap();
    must - is.split(' ').next().unwrap().parse::<f64>().unwrap() - 1e-9
}

/// Whether a neck of ours is at the things that a finding of KiCad names. It gives their
/// places, which are the starts of tracks.
fn beside(f: &Diag, x: &Value) -> bool {
    let layer = if side(x) == Face::Top { "top" } else { "bottom" };
    f.data["places"].as_array().unwrap().iter().any(|p| {
        let far = |i: &Value| {
            (i[0].as_f64().unwrap() - p["at"][0].as_f64().unwrap()).hypot(i[1].as_f64().unwrap() - p["at"][1].as_f64().unwrap())
        };
        let long = |i: &Value| {
            i[2].as_str().unwrap().split("length ").nth(1).map_or(1.0, |t| 0.3 + t.split(' ').next().unwrap().parse::<f64>().unwrap())
        };
        p["layer"] == layer && x[3].as_array().unwrap().iter().all(|i| i[2].as_str().unwrap().starts_with("Zone") || far(i) < long(i))
    })
}

/// The copper of a net on one side, to measure necks another way than the check does,
/// which goes from rim to rim.
struct Shrunk {
    all: Vec<Polygon>,
    /// What is left of it once it is shrunk as docs/FAB.md says.
    core: Vec<Polygon>,
    /// The core, grown again.
    rest: Vec<Polygon>,
}

impl Shrunk {
    fn new(d: &Design, l: &Layout, layer: Copper, net: &str) -> Shrunk {
        let by = d.board.rules.track_mm / 2.0 - 0.002;
        let all = copper_of(d, l, layer, net);
        let core = grow(&all, -by);
        Shrunk { all, rest: grow(&core, by), core }
    }

    /// Whether the copper that hangs together around a point falls apart, or nothing is
    /// left there.
    fn narrow_at(&self, at: (f64, f64)) -> bool {
        let parted = |wide: f64| {
            let local = intersect(&self.all, &[Polygon::from(Shape::disc(at, wide).polygon(0.001))]);
            let far = |p: &Polygon| distance(from_ref(p), &Shape::disc(at, 0.0));
            let here = local.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
            here.is_some_and(|p| intersect(&self.core, from_ref(p)).len() > 1)
        };
        [0.15, 0.2, 0.3, 0.4, 0.6, 1.0].into_iter().any(parted) || !contains(&self.rest, at)
    }

    /// Whether something was lost beside a track that joined two parts of the rest. They may
    /// hang together elsewhere.
    fn narrow_beside(&self, t: &Track) -> bool {
        let axis = Shape::stroke(t.from, t.to, 0.0);
        // Along every rim rounding loses a little.
        let lost = subtract(&self.all, &grow(&self.rest, 0.002));
        let near = lost.iter().filter(|p| distance(from_ref(*p), &axis) < 0.5);
        near.into_iter().any(|p| intersect(&self.rest, &grow(from_ref(p), 0.01)).len() > 1)
    }
}

fn narrow(d: &Design, l: &Layout, f: &Diag) -> bool {
    let (at, layer) = spot(f);
    Shrunk::new(d, l, d.board.copper(layer), &f.subject[0]).narrow_at(at)
}

/// Whether there is a neck at one of the tracks that a finding of KiCad names. Where it
/// names none it is believed.
fn neck_at_tracks(d: &Design, l: &Layout, x: &Value) -> bool {
    let named = |t: &&Track| {
        t.layer == d.board.copper(side(x))
            && x[3].as_array().unwrap().iter().any(|i| {
                let at = (i[0].as_f64().unwrap(), i[1].as_f64().unwrap());
                i[2].as_str().unwrap().starts_with(&format!("Track [{}]", d.nets[t.net].name)) && far(at, t.from) < 0.001
            })
    };
    let tracks: Vec<&Track> = l.tracks.iter().filter(named).collect();
    tracks.is_empty()
        || tracks.iter().any(|t| {
            let copper = Shrunk::new(d, l, t.layer, &d.nets[t.net].name);
            let n = (far(t.from, t.to) / 0.1).ceil().max(1.0);
            let at = |k: f64| (t.from.0 + (t.to.0 - t.from.0) * k / n, t.from.1 + (t.to.1 - t.from.1) * k / n);
            copper.narrow_beside(t) || (0..=n as usize).any(|k| copper.narrow_at(at(k as f64)))
        })
}

/// The side of the board on which a finding of KiCad is.
fn side(x: &Value) -> Face {
    if x[2].as_str().unwrap().contains("(F.Cu)") { Face::Top } else { Face::Bottom }
}

/// Measures the gap around a pad another way than the check does, by its area: four
/// spokes would cover less of it.
fn solid(d: &Design, l: &Layout, f: &Diag) -> bool {
    let (at, layer) = spot(f);
    let pads = l.placements.iter().flat_map(|p| d.footprint(p.part).pads.iter().map(|x| (p.apply((x.x, x.y)), place::pad(p, x))));
    let (_, pad) = pads.min_by(|a, b| far(a.0, at).total_cmp(&far(b.0, at))).unwrap();
    let r = &d.board.rules;
    let ring = subtract(&[pad.grown(r.clearance_mm).polygon(0.001).into()], &[pad.polygon(0.001).into()]);
    let own = l.pours.iter().filter(|a| a.layer == d.board.copper(layer) && d.nets[a.net].name == f.subject[1]);
    let poured: Vec<Polygon> = own.flat_map(|a| a.polygons.clone()).collect();
    area(&intersect(&ring, &union(&poured, &[]))) > 5.0 * r.power_track_mm * r.clearance_mm
}

fn far(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Judges boards with both checks. How many of them differ without a known reason, and
/// everything that was found.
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

/// One of the two good boards and `n` damaged ones made of it.
fn damaged(both: bool, seed: u64, n: usize) -> (Design, Vec<Mutant>) {
    let d = if both { both_sides() } else { sentinel() };
    let good = if both { finished_at(&d, seed, ODD) } else { finished(&d, seed) };
    let all = mutants(&d, &good, seed, n);
    (d, all)
}

/// Every kind of damage once; the campaign below has hundreds.
#[test]
fn kicad_comes_to_the_same_verdict() {
    if !installed() {
        return;
    }
    let (d, all) = damaged(true, 5, 22);
    let (differ, said) = compare(&d, &all, "sample");
    assert!(differ == 0, "{said}");
    let wrong = all.iter().filter(|m| !drc(&d, &m.layout).0.is_empty()).count();
    assert!(wrong > 11, "only {wrong} of these boards are damaged");
}

#[test]
#[ignore = "a campaign: NIHILO_KEEP=dir NIHILO_MUTANTS=300 cargo test --test drc -- --ignored campaign"]
fn campaign() {
    assert!(installed());
    let number = |name: &str, or: u64| std::env::var(name).map_or(or, |n| n.parse().unwrap());
    let both = std::env::var("NIHILO_BOARD").is_ok_and(|b| b == "both");
    let (d, mut all) = damaged(both, number("NIHILO_SEED", 1), number("NIHILO_MUTANTS", 100) as usize);
    if let Ok(only) = std::env::var("NIHILO_ONLY") {
        let only: Vec<usize> = only.split(',').map(|i| i.parse().unwrap()).collect();
        all = all.into_iter().enumerate().filter(|(i, _)| only.contains(i)).map(|(_, m)| m).collect();
    }
    let (differ, said) = compare(&d, &all, "campaign");
    if let Ok(keep) = std::env::var("NIHILO_KEEP") {
        std::fs::write(std::path::Path::new(&keep).join("campaign.txt"), &said).unwrap();
    }
    println!("{differ} of {} differ", all.len());
    assert_eq!(differ, 0, "{said}");
}
