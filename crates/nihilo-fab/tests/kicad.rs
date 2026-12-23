//! The exported board, read back and measured by KiCad.

#[path = "drc/board.rs"]
mod board;
#[path = "kicad/referee.rs"]
mod referee;

use board::{Random, finished, sentinel};
use nihilo_geom::surface::{Mark, printed};
use nihilo_geom::{Point, Shape, area, copper, edges, place, subtract, union};
use nihilo_ir::*;
use referee::{Scratch, installed, script};
use serde_json::Value;

/// Seam by which an area may differ: KiCad and we draw arcs with corners.
const SEAM_MM: f64 = 0.001;
/// KiCad counts in nanometres, and turns footprints after it has rounded.
const ROUNDED_MM: f64 = 3e-6;

fn polygons(v: &Value) -> Vec<Polygon> {
    let ring = |r: &Value| -> Vec<Point> { r.as_array().unwrap().iter().map(point).collect() };
    let one = |p: &Value| Polygon { outer: ring(&p["outer"]), holes: p["holes"].as_array().unwrap().iter().map(ring).collect() };
    union(&v.as_array().unwrap().iter().map(one).collect::<Vec<_>>(), &[])
}

fn point(v: &Value) -> Point {
    (v[0].as_f64().unwrap(), v[1].as_f64().unwrap())
}

fn close(a: Point, b: Point) -> bool {
    (a.0 - b.0).abs() < ROUNDED_MM && (a.1 - b.1).abs() < ROUNDED_MM
}

/// How wide a seam would be that has the area by which the two differ.
fn seam(a: &[Polygon], b: &[Polygon]) -> f64 {
    let length: f64 = edges(b).map(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1)).sum();
    (area(&subtract(a, b)) + area(&subtract(b, a))) / length.max(1e-3)
}

fn is(shape: &Shape, v: &Value) -> bool {
    seam(&[shape.polygon(1e-5).into()], &polygons(v)) < SEAM_MM
}

fn slot(v: &Value) -> Shape {
    Shape::stroke(point(&v[0]), point(&v[1]), v[2].as_f64().unwrap())
}

/// Every thing of the first list is once in the second, and nothing else is.
fn same_things<A: std::fmt::Debug, B: std::fmt::Debug>(ours: &[A], theirs: &[B], same: impl Fn(&A, &B) -> bool) {
    let mut left: Vec<&B> = theirs.iter().collect();
    for a in ours {
        let i = left.iter().position(|b| same(a, b));
        left.swap_remove(i.unwrap_or_else(|| panic!("{a:?} is missing")));
    }
    assert!(left.is_empty(), "too much: {left:?}");
}

/// Compares everything that KiCad finds in the export with the layout.
fn compare(d: &Design, l: &Layout, read: &Value) {
    let b = &d.board;
    assert_eq!(read["closed"], true);
    assert!(is(&place::outline(b, 0.0), &read["outline"]));
    let mut nets: Vec<&str> = d.nets.iter().map(|n| n.name.as_str()).collect();
    nets.sort_unstable();
    let mut theirs: Vec<&str> = read["nets"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
    theirs.sort_unstable();
    assert_eq!(nets, theirs);

    let parts = read["parts"].as_array().unwrap();
    assert_eq!(parts.len(), l.placements.len() + b.holes.len());
    for p in &l.placements {
        let part = &d.parts[p.part];
        let found = parts.iter().find(|x| x["refdes"] == part.refdes.as_str());
        compare_part(d, p, found.unwrap_or_else(|| panic!("{} is missing", part.refdes)));
    }
    for (i, h) in b.holes.iter().enumerate() {
        let x = parts.iter().find(|x| x["refdes"] == format!("H{}", i + 1)).unwrap();
        assert!(close(point(&x["at"]), (h.x_mm, h.y_mm)));
        let pads = x["pads"].as_array().unwrap();
        assert!(pads.len() == 1 && pads[0]["plated"] == false && pads[0]["copper"].as_object().unwrap().is_empty());
        let hole = slot(&pads[0]["hole"]).polygon(1e-5);
        assert!(seam(&[Shape::disc((h.x_mm, h.y_mm), h.drill_mm).polygon(1e-5).into()], &[hole.into()]) < SEAM_MM);
    }

    let name = |n: NetId| d.nets[n].name.as_str();
    let side = |s: &Value, layer: Layer| s == format!("{layer:?}").as_str();
    let size = |v: &Value, mm: f64| (v.as_f64().unwrap() - mm).abs() < 6e-7;
    same_things(&l.tracks, read["tracks"].as_array().unwrap(), |t, x| {
        x[0] == name(t.net) && side(&x[1], t.layer) && size(&x[2], t.width_mm) && close(point(&x[3]), t.from) && close(point(&x[4]), t.to)
    });
    same_things(&l.vias, read["vias"].as_array().unwrap(), |v, x| {
        x[0] == name(v.net) && close(point(&x[1]), (v.x_mm, v.y_mm)) && size(&x[2], v.drill_mm) && size(&x[3], v.diameter_mm)
    });
    let ink: Vec<_> = Layer::ALL.iter().flat_map(|layer| printed(d, l, *layer).into_iter().map(move |i| (*layer, i))).collect();
    same_things(&ink, read["strokes"].as_array().unwrap(), |(layer, i), x| {
        side(&x[0], *layer)
            && close(point(&x[1]), i.from)
            && close(point(&x[2]), i.to)
            && (x[3].as_f64().unwrap() - i.width_mm).abs() < 1e-5
    });

    for layer in Layer::ALL {
        for net in 0..d.nets.len() {
            let ours: Vec<Polygon> =
                l.pours.iter().filter(|p| p.net == net && p.layer == layer).flat_map(|p| p.polygons.iter().cloned()).collect();
            let theirs = read["areas"].as_array().unwrap().iter().filter(|a| a["net"] == name(net) && side(&a["side"], layer));
            let theirs: Vec<Polygon> = theirs.flat_map(|a| polygons(&a["filled"])).collect();
            let off = seam(&union(&ours, &[]), &union(&theirs, &[]));
            assert!(off < 1e-5, "the area of {} on {layer:?} is off by a seam of {off}", name(net));
        }
    }
}

fn compare_part(d: &Design, p: &Placement, x: &Value) {
    let (part, fp) = (&d.parts[p.part], d.footprint(p.part));
    let who = &part.path;
    assert!(close(point(&x["at"]), (p.x_mm, p.y_mm)), "{who} is at {}", x["at"]);
    assert_eq!(x["side"], format!("{:?}", p.layer), "{who}");
    let pads = x["pads"].as_array().unwrap();
    assert_eq!(pads.len(), fp.pads.len(), "{who}");
    for (ours, theirs) in fp.pads.iter().zip(pads) {
        let who = format!("{who} pad {}", ours.num);
        assert_eq!(theirs["num"], ours.num.as_str());
        assert_eq!(theirs["net"], d.pad_net(p.part, ours).map_or("", |n| &d.nets[n].name), "{who}");
        assert_eq!(theirs["pin"], d.pad_pin(p.part, ours).map_or("", |r| &d.def(r.part).pins[r.pin].name), "{who}");
        assert_eq!(theirs["plated"], ours.kind != PadKind::Npth, "{who}");
        let sides = |layers: &[Layer]| -> Vec<String> { layers.iter().map(|l| format!("{l:?}")).collect() };
        let list = |v: &Value| -> Vec<String> { v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect() };
        let copper = theirs["copper"].as_object().unwrap();
        assert_eq!(copper.len(), p.pad_layers(ours).len(), "{who}");
        for layer in p.pad_layers(ours) {
            assert!(is(&place::pad(p, ours), &copper[&format!("{layer:?}")]), "{who}");
        }
        let open = if ours.kind == PadKind::Smd { sides(&[p.layer]) } else { sides(&Layer::ALL) };
        assert_eq!(list(&theirs["mask"]), open, "{who}");
        assert_eq!(list(&theirs["paste"]), if ours.paste { sides(&[p.layer]) } else { Vec::new() }, "{who}");
        let hole = place::hole(p, ours).map(|h| Polygon::from(h.polygon(1e-5)));
        let theirs = (!theirs["hole"].is_null()).then(|| Polygon::from(slot(&theirs["hole"]).polygon(1e-5)));
        assert_eq!(hole.is_some(), theirs.is_some(), "{who}");
        assert!(hole.is_none() || seam(&[hole.unwrap()], &[theirs.unwrap()]) < SEAM_MM, "{who}");
    }
    let yard = [Polygon::from(place::rect(p, &fp.courtyard).polygon(1e-5))];
    let theirs = polygons(&x["yard"][format!("{:?}", p.layer)]);
    assert!(area(&subtract(&yard, &theirs)) < 0.01, "{who}: the courtyard");
}

/// Any part anywhere, on both sides and at any angle, with copper that makes no sense.
fn scattered(d: &Design, seed: u64) -> Layout {
    let mut r = Random(seed);
    let (w, h) = (d.board.width_mm, d.board.height_mm);
    let layers = Layer::ALL;
    let mut l = Layout::default();
    for (part, _) in d.real_parts() {
        let (x_mm, y_mm, rot_deg) = (r.within(0.0, w), r.within(0.0, h), r.within(-400.0, 400.0));
        l.placements.push(Placement { part, x_mm, y_mm, rot_deg, layer: layers[r.below(2)] });
    }
    for _ in 0..100 {
        let from = (r.within(0.0, w), r.within(0.0, h));
        let to = (from.0 + r.within(-3.0, 3.0), from.1 + r.within(-3.0, 3.0));
        l.tracks.push(Track { net: r.below(d.nets.len()), layer: layers[r.below(2)], width_mm: r.within(0.1, 1.0), from, to });
    }
    // Areas with holes in them, and others inside two of the holes.
    let middles: Vec<Point> = (0..40).map(|i| (3.0 + 5.0 * f64::from(i % 8), 4.0 + 6.0 * f64::from(i / 8))).collect();
    let mut blob = |c: Point, size: f64| Polygon::from(Shape::rect(c, (size, 0.7 * size), r.within(0.0, 90.0), 0.1 * size).polygon(0.01));
    let sieve: Vec<Polygon> = middles.iter().map(|c| blob(*c, 2.6)).collect();
    let islands: Vec<Polygon> = middles[..2].iter().map(|c| blob(*c, 1.2)).collect();
    let plate = [Polygon::from(place::outline(&d.board, 1.0).polygon(0.01))];
    for (net, layer) in [(0, Layer::Top), (3, Layer::Bottom)] {
        l.pours.push(Pour { net, layer, polygons: subtract(&plate, &sieve) });
        l.pours.push(Pour { net: net + 1, layer, polygons: islands.clone() });
    }
    // KiCad gives a via that touches something the net of it, so vias stand alone.
    for c in &middles[2..] {
        let (x_mm, y_mm, drill_mm) = (c.0 + r.within(-0.2, 0.2), c.1 + r.within(-0.2, 0.2), r.within(0.2, 0.5));
        let via = Via { net: r.below(d.nets.len()), x_mm, y_mm, drill_mm, diameter_mm: drill_mm + r.within(0.2, 0.5) };
        let shape = Shape::disc((x_mm, y_mm), via.diameter_mm);
        if layers.iter().all(|layer| copper::pieces(d, &l, *layer).iter().all(|p| p.shape.distance(&shape) > 0.01)) {
            l.vias.push(via);
        }
    }
    assert!(l.vias.len() > 5, "{}", l.vias.len());
    l.texts = vec![
        SilkText { text: "UP \"1\"".into(), layer: Layer::Top, x_mm: 12.0, y_mm: 9.0, rot_deg: 37.0 },
        SilkText { text: "DOWN".into(), layer: Layer::Bottom, x_mm: 30.0, y_mm: 20.0, rot_deg: -90.0 },
    ];
    l
}

#[test]
fn a_finished_board_comes_back_as_it_was() {
    if !installed() {
        return;
    }
    let (d, scratch) = (sentinel(), Scratch::new("finished"));
    let l = finished(&d, 1);
    let read = script("read.py", &[&scratch.export(&d, &l, "sentinel")]);
    compare(&d, &l, &read);
    assert_eq!(read["unconnected"], l.unrouted.len());
    // Only the strokes of texts are ours alone; everything else belongs to a part.
    let text = Layer::ALL.iter().flat_map(|l_| printed(&d, &l, *l_)).filter(|i| matches!(i.mark, Mark::Text(_))).count();
    assert!(text > 300);
}

#[test]
fn parts_lie_on_both_sides_and_at_any_angle() {
    if !installed() {
        return;
    }
    let (d, scratch) = (sentinel(), Scratch::new("scattered"));
    for seed in 0..4 {
        let l = scattered(&d, seed);
        compare(&d, &l, &script("read.py", &[&scratch.export(&d, &l, &seed.to_string())]));
    }
}
