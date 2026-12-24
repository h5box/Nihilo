//! Random boards, computed a second time by finite elements in Python.
//!
//! `NIHILO_PYTHON` names an interpreter with numpy and scipy, `NIHILO_BOARDS` how
//! many boards to compare, `NIHILO_FIRST` the first seed.

mod support;

use nihilo_geom::{Shape, TOLERANCE_MM, copper, distance, grow, place, subtract, union};
use nihilo_ir::*;
use nihilo_physics::*;
use serde_json::{Value, json};
use support::*;

/// What docs/PHYSICS.md says about the error of the method, as a share.
const RISE_ERROR: f64 = 0.04;
const DROP_ERROR: f64 = 0.03;

/// Splitmix64.
struct Random(u64);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.next()
    }
    fn chance(&mut self, share: f64) -> bool {
        self.next() < share
    }
    fn pick(&mut self, count: usize) -> usize {
        (self.next() * count as f64) as usize
    }
}

struct Board {
    d: Design,
    l: Layout,
    watts: Vec<f64>,
    amps: Vec<(PinRef, f64)>,
}

/// Copper of a net that is not joined stays this far apart, and no copper is
/// narrower: elements of half that size tell both sides apart.
const GAP_MM: f64 = 0.5;

/// Without gaps that are narrower.
fn solid(area: &[Polygon]) -> Vec<Polygon> {
    grow(&grow(area, GAP_MM / 2.0), -GAP_MM / 2.0)
}

/// Without parts that are narrower.
fn wide(area: &[Polygon]) -> Vec<Polygon> {
    grow(&grow(area, -GAP_MM / 2.0), GAP_MM / 2.0)
}

/// A rectangle with a window, anywhere on the board.
fn area(r: &mut Random, (width, height): (f64, f64)) -> Polygon {
    let (x, y) = (r.range(0.5, width - 5.0), r.range(0.5, height - 5.0));
    let (w, h) = (r.range(4.0, width - x - 0.5), r.range(4.0, height - y - 0.5));
    let mut out = rectangle(x, y, w, h);
    let window = rectangle(x + 0.3 * w, y + 0.3 * h, 0.3 * w, 0.4 * h);
    out.holes = vec![window.outer.into_iter().rev().collect()];
    out
}

/// Lands, tracks, vias and areas of a supply and of ground anywhere on a small
/// board, a module on leads, and for some of them an enclosure.
fn board(seed: u64, layers: u8) -> Board {
    let mut r = Random(seed);
    let size = (r.range(11.0, 18.0).round(), r.range(9.0, 14.0).round());
    let users = 3 + r.pick(3);
    let mut source = String::new();
    for i in 0..=users {
        let (w, h) = (r.range(0.6, 3.0), r.range(0.6, 2.0));
        let (x, y) = (r.range(1.0, 3.0), r.range(1.0, 3.0));
        source += &format!(
            "part L{i} {{ class connector; pin 1 P passive; footprint \"L{i}\" {{ pad 1 rect {w:.2}mm x {h:.2}mm at 0mm 0mm }}
               body {x:.2}mm x {y:.2}mm x 1mm }}\n"
        );
    }
    let pads = [(-3, -2), (3, -2), (-3, 2), (3, 2)].into_iter().enumerate();
    let pads: String = pads.map(|(i, (x, y))| format!("pad {} tht circle 1.6mm x 1.6mm at {x}mm {y}mm drill 0.9mm; ", i + 1)).collect();
    source += &format!(
        "part Module {{ class display; pin 1 A passive; pin 2 B passive; pin 3 C ground; pin 4 D passive
           footprint \"Module\" {{ {pads} }}
           body 7.5mm x 5.5mm x 2.5mm at 0mm 0mm 1.5mm leads 3mm }}\n"
    );
    let parts: String = (0..users).map(|i| format!("l{i}: L{i}; l{i}.P -- V\n")).collect();
    let mut d =
        design(&format!("{source}device T {{ net V 3.3V; net GND ground; {parts} g: L{users}; g.P -- GND; m: Module; m.C -- GND }}"));
    (d.board.width_mm, d.board.height_mm) = size;
    d.board.layers = layers;
    d.board.corner_mm = if r.chance(0.5) { 1.5 } else { 0.0 };
    d.enclosure = r.chance(0.5).then(EnclosureSpec::default);

    let mut l = Layout::default();
    add_supply(&d, &mut l, &mut r, users);
    let poured = |layer: Copper| {
        let mut own = copper::of_net(&d, &l, layer, net(&d, "V"));
        own.extend((0..r.pick(2)).map(|_| area(&mut r, size)));
        solid(&union(&own, &[]))
    };
    let supply: Vec<Vec<Polygon>> = d.board.coppers().map(poured).collect();
    add_ground(&d, &mut l, &mut r, &supply);
    for (layer, polygons) in d.board.coppers().zip(supply) {
        l.pours.push(Pour { net: net(&d, "V"), layer, polygons });
    }

    let mut watts = vec![0.0; d.parts.len()];
    for (i, p) in l.placements.iter().enumerate() {
        let land: f64 = d.footprint(p.part).pads.iter().map(|pad| pad.w * pad.h).sum();
        watts[p.part] = if i == 0 || r.chance(0.7) { r.range(0.02, 0.12) * land } else { 0.0 };
    }
    let mut amps: Vec<(PinRef, f64)> = (1..users).map(|i| (pin(&d, &format!("l{i}.P")), r.range(0.1, 1.5))).collect();
    amps.push((pin(&d, "l0.P"), -amps.iter().map(|a| a.1).sum::<f64>()));
    Board { d, l, watts, amps }
}

/// Lands of the supply and a chain of tracks between them, over all layers.
fn add_supply(d: &Design, l: &mut Layout, r: &mut Random, users: usize) {
    let (v, width, height) = (net(d, "V"), d.board.width_mm, d.board.height_mm);
    let (mut spots, mut apart): (Vec<(f64, f64)>, f64) = (Vec::new(), 3.5);
    while spots.len() < users {
        let p = (r.range(2.0, width - 2.0), r.range(2.0, height - 2.0));
        if spots.iter().all(|q| (p.0 - q.0).hypot(p.1 - q.1) > apart) {
            spots.push(p);
        }
        apart *= 0.99;
    }
    for (i, (x, y)) in spots.iter().enumerate() {
        put(d, l, &[(&format!("l{i}"), *x, *y, 90.0 * r.pick(4) as f64)]);
    }
    for pair in spots.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let width_mm = r.range(GAP_MM, 1.6);
        let mut track = |layer: Copper, from: (f64, f64), to: (f64, f64)| l.tracks.push(Track { net: v, layer, width_mm, from, to });
        if r.chance(0.5) {
            track(Copper::TOP, from, to);
            continue;
        }
        let at = |t: f64| (from.0 + t * (to.0 - from.0), from.1 + t * (to.1 - from.1));
        let (a, b) = (at(0.2), at(0.8));
        track(Copper::TOP, from, a);
        track(if d.board.layers > 2 { Copper(1 + r.pick(3) as u8) } else { Copper(1) }, a, b);
        track(Copper::TOP, b, to);
        l.vias.extend([a, b].map(|(x_mm, y_mm)| Via { net: v, x_mm, y_mm, drill_mm: 0.3, diameter_mm: 0.6 }));
    }
}

/// A land, a module, vias and areas wherever the supply leaves room.
fn add_ground(d: &Design, l: &mut Layout, r: &mut Random, supply: &[Vec<Polygon>]) {
    let (gnd, width, height) = (net(d, "GND"), d.board.width_mm, d.board.height_mm);
    let free = |s: &Shape, on: &[Copper]| on.iter().all(|layer| distance(&supply[layer.index()], s) > GAP_MM);
    let all: Vec<Copper> = d.board.coppers().collect();
    for name in ["g", "m"] {
        for _ in 0..30 {
            let edge = if name == "m" { (3.8, 2.8) } else { (1.6, 1.6) };
            let at = Placement {
                part: part(d, name),
                x_mm: r.range(edge.0, width - edge.0),
                y_mm: r.range(edge.1, height - edge.1),
                rot_deg: 0.0,
                face: Face::Top,
            };
            let clear = |other: &Placement, own: &Shape| {
                d.footprint(other.part).pads.iter().all(|pad| place::pad(other, pad).distance(own) > GAP_MM)
            };
            let fits = |pad: &Pad| {
                let shape = place::pad(&at, pad);
                free(&shape, &all.iter().copied().filter(|layer| at.has_copper(pad, &d.board, *layer)).collect::<Vec<_>>())
                    && l.placements.iter().all(|other| clear(other, &shape))
            };
            if d.footprint(at.part).pads.iter().all(fits) {
                l.placements.push(at);
                break;
            }
        }
    }
    l.placements.sort_by_key(|p| p.part);
    for _ in 0..r.pick(6) {
        let (x_mm, y_mm) = (r.range(1.0, width - 1.0), r.range(1.0, height - 1.0));
        let via = Shape::disc((x_mm, y_mm), 0.6);
        let foreign = |p: &copper::Piece| p.net != Some(gnd) && p.shape.distance(&via) < GAP_MM;
        if free(&via, &all) && !all.iter().any(|layer| copper::pieces(d, l, *layer).iter().any(foreign)) {
            l.vias.push(Via { net: gnd, x_mm, y_mm, drill_mm: 0.3, diameter_mm: 0.6 });
        }
    }
    for &layer in &all {
        let polygon = |p: &copper::Piece| Polygon::from(p.shape.polygon(TOLERANCE_MM));
        let (own, foreign): (Vec<_>, Vec<_>) = copper::pieces(d, l, layer).into_iter().partition(|p| p.net == Some(gnd));
        let foreign = union(&supply[layer.index()], &foreign.iter().map(polygon).collect::<Vec<_>>());
        let keep = grow(&foreign, GAP_MM);
        let areas: Vec<Polygon> = (0..r.pick(3)).map(|_| area(r, (width, height))).collect();
        let areas = wide(&subtract(&union(&areas, &[]), &keep));
        let ground = subtract(&solid(&union(&areas, &own.iter().map(polygon).collect::<Vec<_>>())), &keep);
        l.pours.push(Pour { net: gnd, layer, polygons: ground });
    }
}

type Ring = Vec<(f64, f64)>;

fn rings(p: &Polygon) -> Vec<&Ring> {
    std::iter::once(&p.outer).chain(&p.holes).collect()
}

fn outlines(all: &[Polygon]) -> Vec<Vec<&Ring>> {
    all.iter().map(rings).collect()
}

/// Kelvin per watt from junction to board, as docs/PHYSICS.md has it.
fn resistance(d: &Design, part: PartId) -> f64 {
    let (def, (w, h, _)) = (d.def(part), d.body(part).size_mm);
    let passive = matches!(def.class, PartClass::Resistor | PartClass::Capacitor | PartClass::Inductor);
    def.ratings.theta_ja.map_or(if passive { 68.0 } else { 340.0 } / (w * h).sqrt(), |t| 0.6 * t)
}

/// Millimetres down to each foil and its micrometres, as docs/PHYSICS.md has them.
fn foils(b: &BoardSpec) -> Vec<Value> {
    let depths = match b.layers {
        2 => vec![0.0, b.thickness_mm],
        // JLC04161H-7628
        4 => vec![0.0, 0.2104, 0.2104 + 1.065, 2.0 * 0.2104 + 1.065],
        n => panic!("{n} layers"),
    };
    let last = depths.len() - 1;
    let foil = |(i, depth): (usize, f64)| json!({ "depth": depth, "um": if i == 0 || i == last { b.copper_um } else { 15.2 } });
    depths.into_iter().enumerate().map(foil).collect()
}

/// The board as plain geometry.
fn plain(b: &Board, ambient: f64) -> Value {
    let (d, l) = (&b.d, &b.l);
    let all_nets = |layer: Copper| {
        let own: Vec<Polygon> = copper::pieces(d, l, layer).iter().map(|p| p.shape.polygon(TOLERANCE_MM).into()).collect();
        let poured: Vec<Polygon> = l.pours.iter().filter(|p| p.layer == layer).flat_map(|p| p.polygons.clone()).collect();
        union(&own, &poured)
    };
    let copper_of: Vec<Vec<Polygon>> = d.board.coppers().map(all_nets).collect();
    let holes = copper::holes(d, l);
    let round = |h: &copper::Hole| {
        let b = h.shape.bounds();
        json!({ "x": (b.min.0 + b.max.0) / 2.0, "y": (b.min.1 + b.max.1) / 2.0, "d": b.max.0 - b.min.0, "solder": matches!(h.origin, copper::Origin::Pad(..)) })
    };
    let pads = |at: &Placement, only: Option<usize>| -> Vec<Value> {
        let mut out = Vec::new();
        for pad in &d.footprint(at.part).pads {
            if only.is_none_or(|pin| d.pad_pin(at.part, pad) == Some(PinRef { part: at.part, pin })) {
                let ring = place::pad(at, pad).polygon(TOLERANCE_MM);
                out.extend(at.pad_faces(pad).iter().map(|side| json!({ "side": side.index(), "ring": ring })));
            }
        }
        out
    };
    let parts = l.placements.iter().map(|at| {
        let body = d.body(at.part);
        let ((w, h, tall), (x, y, gap)) = (body.size_mm, body.offset_mm);
        let drills: f64 = d.footprint(at.part).pads.iter().filter_map(|p| p.drill).map(|(w, h)| w * h).sum();
        let raised = gap >= 0.5 && !d.footprint(at.part).pads.is_empty();
        let shadow = place::rect(at, &RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 });
        json!({
            "watts": b.watts[at.part], "side": at.face.index(), "size": [w, h, tall], "gap": gap, "raised": raised,
            "shadow": shadow.polygon(TOLERANCE_MM), "pads": pads(at, None),
            "resistance": if raised && drills > 0.0 { gap * 1e-3 / (110.0 * 0.5 * drills * 1e-6) } else { resistance(d, at.part) },
        })
    });
    let enclosure = d.enclosure.as_ref().map(|e| {
        json!({ "outer": d.outer_mm().unwrap(), "wall": e.wall_mm, "gap": e.gap_mm, "height": d.stack().above_mm + e.above_mm, "conductivity": 0.13 })
    });
    let rail = |net: NetId| {
        let pins: Vec<Value> =
            b.amps.iter().map(|(r, a)| json!({ "amps": a, "pads": pads(l.placement(r.part).unwrap(), Some(r.pin)) })).collect();
        let own: Vec<Value> = holes.iter().filter(|h| h.plated && h.net == Some(net)).map(round).collect();
        let copper_of: Vec<Vec<Polygon>> = d.board.coppers().map(|layer| copper::of_net(d, l, layer, net)).collect();
        json!({ "copper": copper_of.iter().map(|c| outlines(c)).collect::<Vec<_>>(), "pins": pins, "holes": own })
    };
    let drilled: Vec<Ring> = holes.iter().filter(|h| !h.plated).map(|h| h.shape.polygon(TOLERANCE_MM)).collect();
    json!({
        "width": d.board.width_mm, "height": d.board.height_mm, "thickness": d.board.thickness_mm, "foils": foils(&d.board),
        "ambient": ambient, "warmest": d.limits.ambient_c.max,
        "outline": [[place::outline(&d.board, 0.0).polygon(TOLERANCE_MM)]], "holes": drilled,
        "copper": copper_of.iter().map(|c| outlines(c)).collect::<Vec<_>>(), "plated": holes.iter().filter(|h| h.plated).map(round).collect::<Vec<_>>(),
        "parts": parts.collect::<Vec<_>>(), "enclosure": enclosure,
        "rails": b.amps.first().map(|(r, _)| rail(d.parts[r.part].pins[r.pin].unwrap())).into_iter().collect::<Vec<_>>(),
    })
}

/// What the referee says; none when it is not installed.
fn referee(boards: &[Value], heat_mm: f64, copper_mm: f64) -> Option<Vec<Value>> {
    let file = std::env::temp_dir().join(format!(
        "nihilo-boards-{}-{:?}-{heat_mm}-{copper_mm}.json",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::write(&file, serde_json::to_string(boards).unwrap()).unwrap();
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/referee.py");
    let out = std::process::Command::new(python).arg(script).arg(&file).args([heat_mm.to_string(), copper_mm.to_string()]).output();
    std::fs::remove_file(&file).unwrap();
    let text = out.as_ref().map_or("missing".into(), |o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    if text == "missing" {
        eprintln!("skipped: no Python with numpy and scipy (set NIHILO_PYTHON)");
        return None;
    }
    Some(serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.unwrap().stderr))))
}

fn setting(name: &str, usual: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(usual)
}

#[test]
fn random_boards() {
    compare(2, 2);
}

#[test]
fn random_boards_of_four_layers() {
    compare(4, 1);
}

/// `usual`: how many boards, unless the environment says so.
fn compare(layers: u8, usual: u64) {
    let first = setting("NIHILO_FIRST", 1);
    let boards: Vec<Board> = (first..first + setting("NIHILO_BOARDS", usual)).map(|seed| board(seed, layers)).collect();
    let plain: Vec<Value> = boards.iter().map(|b| plain(b, 25.0)).collect();
    let Some(theirs) = referee(&plain, 0.1, 0.05) else { return };
    let (mut hottest, mut lost, mut spread) = (Vec::new(), Vec::new(), Vec::new());
    for (i, (b, theirs)) in boards.iter().zip(theirs).enumerate() {
        let seed = first + i as u64;
        let ours = heat(&b.d, &b.l, &b.watts, 25.0);
        let size = (b.d.board.width_mm, b.d.board.height_mm);
        println!(
            "board {seed}: {size:?} mm, {} parts, enclosure {}, inside {:.2} K and {:.2} K",
            ours.parts.len(),
            b.d.enclosure.is_some(),
            ours.inside_c - 25.0,
            theirs["heat"]["inside"].as_f64().unwrap()
        );
        for (p, t) in ours.parts.iter().zip(theirs["heat"]["parts"].as_array().unwrap()) {
            for (what, ours, theirs) in [("board", p.board_c, &t["board"]), ("junction", p.junction_c, &t["junction"])] {
                let (ours, theirs) = (ours - 25.0, theirs.as_f64().unwrap());
                hottest.push((
                    ours / theirs - 1.0,
                    format!("board {seed}, {what} of {}: {ours:.2} K and {theirs:.2} K", b.d.parts[p.part].path),
                ));
            }
        }
        // Beside a hot land a cell of the map sees hundred kelvin per millimetre: what
        // it misses counts against the largest rise of its board.
        let map: Vec<f64> = theirs["heat"]["map"].as_array().unwrap().iter().map(|t| t.as_f64().unwrap()).collect();
        let largest = map.iter().copied().fold(0.0, f64::max);
        for (cell, (ours, theirs)) in ours.board_c.iter().zip(map).enumerate() {
            let ours = f64::from(*ours) - 25.0;
            if theirs > 0.0 {
                let text = format!("board {seed}, cell {cell}: {ours:.2} K and {theirs:.2} K, the largest being {largest:.2} K");
                spread.push(((ours - theirs) / largest, text));
            }
        }
        let rail = &rail_drop(&b.d, &b.l, &b.amps)[0];
        let volts = theirs["rails"][0].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).fold(0.0, f64::max);
        lost.push((rail.worst_volts / volts - 1.0, format!("board {seed}: {:.3} mV and {:.3} mV", rail.worst_volts * 1e3, volts * 1e3)));
    }
    for (what, mut all, most) in [("parts", hottest, RISE_ERROR), ("map", spread, RISE_ERROR), ("drop", lost, DROP_ERROR)] {
        all.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
        let mean = all.iter().map(|x| x.0).sum::<f64>() / all.len() as f64;
        println!("{what}: {} values, on average {:+.2} %, worst:", all.len(), mean * 100.0);
        all.iter().take(8).for_each(|(share, text)| println!("  {:+.2} % {text}", share * 100.0));
        assert!(all[0].0.abs() < most, "{:+.2} % {}", all[0].0 * 100.0, all[0].1);
    }
}

/// Cells of half the size change results by less than the stated error.
#[test]
fn half_the_cells() {
    let (d, l) = sentinel();
    let sample = Board { watts: sentinel_watts(&d), amps: sentinel_amps(&d), d, l };
    let mut worst = (0.0f64, 0.0f64);
    let first = setting("NIHILO_FIRST", 101);
    let random = (first..first + setting("NIHILO_BOARDS", 4)).map(|seed| (format!("board {seed}"), board(seed, 2 + 2 * (seed % 2) as u8)));
    for (name, b) in random.chain([("sample".into(), sample)]) {
        let (mut rise, mut drop) = (0.0f64, 0.0f64);
        let [coarse, fine] = [1.0, 0.5].map(|cell| heat_at(&b.d, &b.l, &b.watts, 25.0, cell));
        for (a, b) in coarse.parts.iter().zip(&fine.parts) {
            for (a, b) in [(a.board_c, b.board_c), (a.junction_c, b.junction_c)] {
                rise = rise.max(((a - 25.0) / (b - 25.0) - 1.0).abs());
            }
        }
        let [coarse, fine] = [0.2, 0.1].map(|cell| rail_drop_at(&b.d, &b.l, &b.amps, cell));
        for (a, b) in coarse.iter().zip(&fine) {
            drop = drop.max((a.worst_volts / b.worst_volts - 1.0).abs());
        }
        println!("{name}: temperatures {:.2} %, drops {:.2} %", rise * 100.0, drop * 100.0);
        worst = (worst.0.max(rise), worst.1.max(drop));
    }
    assert!(worst.0 < RISE_ERROR && worst.1 < DROP_ERROR, "{worst:?}");
}
