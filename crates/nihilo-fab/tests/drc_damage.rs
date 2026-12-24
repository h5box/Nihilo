//! Layouts that no router would make: the rule check and the export have to live with
//! them, and to say what is wrong.

#[path = "drc/bench.rs"]
mod bench;
#[path = "drc/board.rs"]
mod board;
#[path = "kicad/referee.rs"]
mod referee;

use bench::{Bench, G, S, bench, rect};
use board::{Random, device, finished, repeated, sentinel};
use nihilo_fab::{drc, kicad_project};
use nihilo_geom::{Shape, subtract};
use nihilo_ir::*;
use referee::{Scratch, installed, script};

/// The bench with two vias, an area with a hole, a text and a missing connection: a
/// thing of every kind.
fn everything() -> Bench {
    let mut b = bench();
    b.via(G, 15.0, G);
    b.via(G, 25.0, G);
    let hole = vec![(17.0, 12.5), (17.0, 13.5), (19.0, 13.5), (19.0, 12.5)];
    b.pour(G, Layer::Bottom, vec![Polygon { outer: rect(12.0, 11.0, 28.0, 15.0).outer, holes: vec![hole] }]);
    b.pour(G, Layer::Top, vec![rect(12.0, 12.0, 14.0, 14.0), rect(21.0, 12.0, 24.0, 14.0)]);
    b.l.texts.push(SilkText { text: "OK".into(), layer: Layer::Top, x_mm: 20.0, y_mm: 15.0, rot_deg: 0.0 });
    b
}

#[test]
fn the_board_with_everything_is_right() {
    everything().is_right();
}

/// Every number in a layout, one after the other; the angles come last.
fn numbers(l: &mut Layout) -> Vec<&mut f64> {
    let (mut out, mut angles): (Vec<&mut f64>, Vec<&mut f64>) = (Vec::new(), Vec::new());
    for p in &mut l.placements {
        out.extend([&mut p.x_mm, &mut p.y_mm]);
        angles.push(&mut p.rot_deg);
    }
    for t in &mut l.tracks {
        out.extend([&mut t.width_mm, &mut t.from.0, &mut t.from.1, &mut t.to.0, &mut t.to.1]);
    }
    for v in &mut l.vias {
        out.extend([&mut v.x_mm, &mut v.y_mm, &mut v.drill_mm, &mut v.diameter_mm]);
    }
    for p in l.pours.iter_mut().flat_map(|p| &mut p.polygons) {
        out.extend(p.outer.iter_mut().chain(p.holes.iter_mut().flatten()).flat_map(|q| [&mut q.0, &mut q.1]));
    }
    for t in &mut l.texts {
        out.extend([&mut t.x_mm, &mut t.y_mm]);
        angles.push(&mut t.rot_deg);
    }
    for u in &mut l.unrouted {
        out.extend([&mut u.from.0, &mut u.from.1, &mut u.to.0, &mut u.to.1]);
    }
    out.extend(angles);
    out
}

#[test]
fn numbers_that_are_none() {
    let good = everything();
    let count = numbers(&mut good.l.clone()).len();
    assert!(count > 60, "{count}");
    for i in 0..count {
        for wrong in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300, -1e18] {
            let mut l = good.l.clone();
            *numbers(&mut l)[i] = wrong;
            let found = drc(&good.d, &l);
            // A part may be turned as often as one likes.
            let angle = i >= count - l.placements.len() - l.texts.len();
            let damaged = found.0.iter().any(|x| x.code == "F003");
            assert!(damaged != (angle && wrong.is_finite()), "{i} {wrong}: {}", found.render(&Default::default()));
            let text = String::from_utf8(kicad_project(&good.d, &l).remove(0).1).unwrap();
            assert!(!text.contains("NaN") && !text.contains("inf "), "{i} {wrong}");
        }
    }
}

#[test]
fn names_that_mean_nothing() {
    type Damage = fn(&mut Layout);
    let wrong: [(&str, Damage); 8] = [
        ("a net that does not exist", |l| l.tracks[3].net = 99),
        ("a net that does not exist", |l| l.vias[1].net = usize::MAX),
        ("a net that does not exist", |l| l.pours[0].net = 4),
        ("a net that does not exist", |l| l.unrouted.push(Unrouted { net: 7, from: (1.0, 1.0), to: (2.0, 2.0) })),
        ("a part that is not on this board", |l| {
            l.placements.push(Placement { part: 12, x_mm: 5.0, y_mm: 5.0, rot_deg: 0.0, layer: Layer::Top })
        }),
        ("a part that is placed twice", |l| l.placements.insert(1, Placement { x_mm: 20.0, ..l.placements[0] })),
        ("a part without a place", |l| l.placements.truncate(1)),
        ("placements out of order", |l| l.placements.swap(0, 1)),
    ];
    for (what, damage) in wrong {
        let mut b = everything();
        damage(&mut b.l);
        let found = b.found();
        let told = found.0.iter().filter(|x| x.code == "F003" && x.message.contains(what)).count();
        assert_eq!(told, 1, "{what}: {}", found.render(&Default::default()));
        assert_eq!(kicad_project(&b.d, &b.l).len(), 2);
    }
}

#[test]
fn outlines_that_are_no_outlines() {
    let area_of = |polygon: Polygon| {
        let mut b = everything();
        b.l.pours[0].polygons = vec![polygon];
        b
    };
    let good = everything().l.pours[0].polygons[0].clone();
    let turned = |r: &Vec<(f64, f64)>| r.iter().rev().copied().collect::<Vec<_>>();
    // Turned the wrong way it is what it was, and nothing else is wrong with it.
    for wrong in [
        Polygon { outer: turned(&good.outer), holes: good.holes.clone() },
        Polygon { outer: good.outer.clone(), holes: good.holes.iter().map(turned).collect() },
    ] {
        let found = area_of(wrong).is_wrong("F003");
        assert!(found.message.contains("the wrong way round"), "{}", found.message);
    }
    // Bow ties, one with halves of the same size; then a line, a point, nothing.
    for right in [15.0, 14.0] {
        let bow = Polygon::from(vec![(12.0, 11.0), (28.0, right), (28.0, 11.0), (12.0, 15.0)]);
        let found = area_of(bow).found();
        let told: Vec<&str> = found.0.iter().filter(|x| x.code == "F003").map(|x| x.message.as_str()).collect();
        assert!(told.len() == 1 && told[0].contains("crosses itself"), "{}", found.render(&Default::default()));
    }
    for outer in [vec![(12.0, 11.0), (28.0, 11.0), (20.0, 11.0)], vec![(12.0, 11.0), (28.0, 15.0)], vec![(12.0, 11.0); 4], Vec::new()] {
        let found = area_of(outer.into()).is_wrong("F003");
        assert!(found.message.contains("surrounds nothing"), "{}", found.message);
    }
    // Points that repeat, and the first one again at the end, do no harm.
    let mut double: Vec<_> = good.outer.iter().flat_map(|p| [*p, *p]).collect();
    double.push(double[0]);
    area_of(Polygon { outer: double, holes: good.holes.clone() }).is_right();
}

#[test]
fn areas_that_overlap_or_touch_are_one() {
    // Two areas side by side: joined by the seam, though each alone is too small to reach.
    let mut b = bench();
    b.cut(S);
    b.pour(S, Layer::Top, vec![rect(9.9, S - 0.5, 20.0, S + 0.5)]);
    b.pour(S, Layer::Top, vec![rect(20.0, S - 0.5, 30.1, S + 0.5)]);
    b.is_right();
    b.l.pours[1].polygons = vec![rect(20.01, S - 0.5, 30.1, S + 0.5)];
    b.is_wrong("F015");
}

/// A plate of ground with a raster of round holes; `web` is what stays between them.
fn sieve(web: f64, many: usize) -> Bench {
    let mut b = bench();
    b.d.board.width_mm = 100.0;
    b.d.board.height_mm = 80.0;
    b.via(G, 20.0, G);
    let raster = 0.6 + web;
    let holes: Vec<Polygon> = (0..many)
        .map(|i| ((i % 100) as f64 * raster + 11.0, (i / 100) as f64 * raster + 15.0))
        .map(|c| Shape::disc(c, 0.6).polygon(0.001).into())
        .collect();
    let plate = rect(1.0, 1.0, 99.0, 79.0);
    b.pour(G, Layer::Bottom, subtract(&[plate], &holes));
    b
}

#[test]
fn areas_with_many_holes() {
    let good = sieve(0.21, 2000);
    assert_eq!(good.l.pours[0].polygons[0].holes.len(), 2000);
    good.is_right();
    // Between any two holes there is a neck, which is one cause and one finding.
    let found = sieve(0.19, 400).is_wrong("F014");
    assert!((found.data["is_mm"].as_f64().unwrap() - 0.19).abs() < 0.003, "{}", found.data);
}

#[test]
fn boards_with_hardly_anything_on_them() {
    // Nothing at all, not even a net.
    let mut d = device("connector/header", "net G ground\na: Header4\na.P1 -- G\nboard { size 20mm x 10mm }");
    let one = d.clone();
    d.parts.clear();
    d.nets.clear();
    let empty = Layout::default();
    assert!(drc(&d, &empty).0.is_empty());
    // One part whose pins lead nowhere, and the same without a place.
    let mut alone = one.clone();
    alone.nets.clear();
    alone.parts[0].pins.fill(None);
    let place = Placement { part: 0, x_mm: 10.0, y_mm: 5.0, rot_deg: 90.0, layer: Layer::Top };
    let placed = Layout { placements: vec![place], ..Layout::default() };
    assert!(drc(&alone, &placed).0.is_empty(), "{}", drc(&alone, &placed).render(&Default::default()));
    assert_eq!(drc(&alone, &empty).0.iter().map(|x| x.code.as_str()).collect::<Vec<_>>(), ["F003"]);
    // A net with one pin is one piece.
    assert!(drc(&one, &placed).0.is_empty());
    if !installed() {
        return;
    }
    let scratch = Scratch::new("nearly-empty");
    let boards = [scratch.export(&d, &empty, "empty"), scratch.export(&alone, &placed, "alone"), scratch.export(&alone, &empty, "lost")];
    let list = scratch.dir.join("boards.txt");
    std::fs::write(&list, boards.each_ref().map(|b| format!("{}\n", b.display())).concat()).unwrap();
    assert_eq!(script("check.py", &[&list]), serde_json::json!([[], [], []]));
    assert_eq!(script("read.py", &[&boards[1]])["parts"].as_array().unwrap().len(), 1);
}

/// Damage of every kind at once.
fn garbled(good: &Bench, r: &mut Random) -> Layout {
    let mut l = good.l.clone();
    let count = numbers(&mut l).len();
    for _ in 0..1 + r.below(6) {
        let i = r.below(count);
        let new = [r.within(-60.0, 60.0), r.within(0.0, 40.0), r.within(0.0, 1.0), 0.0, f64::NAN, 1e9][r.below(6)];
        if let Some(x) = numbers(&mut l).into_iter().nth(i) {
            *x = new;
        }
        match r.below(12) {
            0 => drop(l.tracks.pop()),
            1 => l.tracks.extend_from_within(..),
            2 => l.vias.extend_from_within(..),
            3 => l.pours.extend_from_within(..),
            4 => l.placements.extend_from_within(..1),
            5 => l.placements.reverse(),
            6 => l.tracks.iter_mut().for_each(|t| t.net = (t.net + 1) % 5),
            7 => l.placements.iter_mut().for_each(|p| p.layer = p.layer.other()),
            _ => {}
        }
    }
    l
}

#[test]
fn whatever_comes_is_judged_and_twice_the_same() {
    let good = everything();
    let mut r = Random(7);
    for i in 0..200 {
        let l = garbled(&good, &mut r);
        let (found, files) = (drc(&good.d, &l), kicad_project(&good.d, &l));
        // On another thread, for good measure.
        let (again, same) = std::thread::scope(|s| s.spawn(|| (drc(&good.d, &l), kicad_project(&good.d, &l))).join().unwrap());
        assert!(format!("{found:?}") == format!("{again:?}") && files == same, "{i}");
        for x in &found.0 {
            assert!(x.message.len() < 600 && !x.message.contains("NaN"), "{i}: {}", x.message);
        }
    }
}

/// How much slower the tests are than a release.
const SLOWER: f64 = if cfg!(debug_assertions) { 4.0 } else { 1.0 };

/// Seconds that this thread has spent on a processor: other programs on the machine do not
/// count, nor do the tests beside this one. The rule check stays on one thread.
fn cpu() -> f64 {
    let stat = std::fs::read_to_string("/proc/thread-self/stat").expect("Linux counts the time of threads");
    let ticks: Vec<f64> = stat.rsplit(')').next().unwrap_or("").split_whitespace().filter_map(|x| x.parse().ok()).collect();
    // Fields 14 and 15, counted behind the name; a hundredth of a second each.
    (ticks[10] + ticks[11]) / 100.0
}

fn seconds(d: &Design, l: &Layout) -> f64 {
    let start = cpu();
    let found = drc(d, l);
    let time = cpu() - start;
    println!("{} parts, {} tracks, {} vias: {time:.2} s", l.placements.len(), l.tracks.len(), l.vias.len());
    assert!(found.0.is_empty(), "{}", found.render(&Default::default()));
    time
}

#[test]
fn quick_enough() {
    let d = sentinel();
    let time = seconds(&d, &finished(&d, 1));
    assert!(time < SLOWER, "{time}");
    let (d, l) = repeated(5, 4);
    assert_eq!(l.placements.len(), 300);
    let time = seconds(&d, &l);
    assert!(time < 10.0 * SLOWER, "{time}");
    if installed() {
        let read = script("read.py", &[&Scratch::new("many").export(&d, &l, "many")]);
        assert_eq!(read["unconnected"], 0);
    }
}

/// A missing connection has two pads. Where the net has none on the board, because it has
/// no pins or its parts are not placed, there is nothing to look for.
#[test]
fn missing_connections_without_pads() {
    let good = everything();
    let mut d = good.d.clone();
    d.nets.push(Net { pins: Vec::new(), name: "E".into(), ..d.nets[0].clone() });
    let mut l = good.l.clone();
    l.unrouted.push(Unrouted { net: d.nets.len() - 1, from: (12.0, 12.0), to: (14.0, 12.0) });
    let found = drc(&d, &l);
    assert_eq!(found.0.iter().map(|x| &*x.code).collect::<Vec<_>>(), ["F003"], "{}", found.render(&Default::default()));
    let mut l = good.l.clone();
    l.placements.clear();
    l.unrouted.push(Unrouted { net: 0, from: (12.0, 12.0), to: (14.0, 12.0) });
    assert!(drc(&good.d, &l).0.iter().any(|x| x.code == "F003"));
}
