//! The board files, read back by programs that know nothing of the one that wrote
//! them: gerbonara, gerbv and the scripts in `files/`.

mod files;

use files::*;
use nihilo_geom::copper::{Origin, pieces};
use nihilo_ir::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Writes a board and has its files drawn; the pictures are compared with polygons of
/// the geometry crate. None when gerbonara is not installed.
fn compare(name: &str, d: &Design, l: &Layout, step_mm: f64) -> Option<Value> {
    let dir = scratch(name);
    write(&dir, d, l);
    judge(&dir, expected(d, l), step_mm)
}

fn judge(dir: &std::path::Path, expected: Value, step_mm: f64) -> Option<Value> {
    let file = dir.join("expected.json");
    std::fs::write(&file, expected.to_string()).unwrap();
    let text = python("compare.py", &[&dir.join("gerber"), &file, step_mm.to_string().as_ref()])?;
    Some(serde_json::from_str(&text).unwrap())
}

/// No warning, no contour that a reader may misunderstand, no pixel that differs away
/// from an edge.
fn assert_same(seen: &Value) {
    for (file, report) in seen.as_object().unwrap() {
        assert_eq!(report["warnings"], json!([]), "{file}");
        assert!(report.get("tight").is_none_or(|t| *t == json!([])), "{file}: contours meet themselves at {}", report["tight"]);
        assert!(agrees(&report["gerbonara"]) && agrees(&report["gerbv"]), "{file}: {} {}", report["gerbonara"], report["gerbv"]);
        if report["gerbv"].is_null() {
            eprintln!("gerbv is not installed: {file} is not compared with it");
        }
    }
}

/// Along the edges a pixel may be covered in one picture and not in the other. Where a
/// notch between two strokes is thinner than a pixel, that shows as a single spot.
fn agrees(difference: &Value) -> bool {
    let count = |i: usize| difference[i].as_u64().unwrap_or(0);
    count(1) <= count(0) / 1000 + 1
}

/// Function and polarity of every layer as docs/FAB.md wants them.
fn assert_attributes(d: &Design, seen: &Value) {
    let name = nihilo_fab::file_name(d);
    let copper = d.board.coppers().map(|c| {
        let (kind, last) = (copper_kind(d, c), d.board.layers - 1);
        let place = if c.0 == 0 {
            "Top"
        } else if c.0 == last {
            "Bot"
        } else {
            "Inr"
        };
        (kind, json!(["Copper", format!("L{}", c.0 + 1), place]), Some("Positive"))
    });
    let others = [
        ("GTS", json!(["Soldermask", "Top"]), Some("Negative")),
        ("GBS", json!(["Soldermask", "Bot"]), Some("Negative")),
        ("GTO", json!(["Legend", "Top"]), Some("Positive")),
        ("GBO", json!(["Legend", "Bot"]), Some("Positive")),
        ("GTP", json!(["Paste", "Top"]), Some("Positive")),
        ("GBP", json!(["Paste", "Bot"]), Some("Positive")),
        ("GKO", json!(["Profile", "NP"]), None),
    ];
    for (kind, function, polarity) in copper.chain(others.map(|(kind, function, polarity)| (kind.into(), function, polarity))) {
        let said = &seen[format!("{name}.{kind}")]["attributes"];
        assert_eq!(said[".FileFunction"], function, "{kind}");
        assert_eq!(said.get(".FilePolarity"), polarity.map(|p| json!([p])).as_ref(), "{kind}");
        assert_eq!(said[".SameCoordinates"], json!([]), "{kind}");
        assert_eq!(said[".Part"], json!(["Single"]), "{kind}");
    }
    let last = d.board.layers;
    for (kind, function) in [("PTH", format!("Plated,1,{last},PTH")), ("NPTH", format!("NonPlated,1,{last},NPTH"))] {
        let said = seen[format!("{name}-{kind}.drl")]["attributes"].as_array().unwrap();
        assert!(said.contains(&json!(format!("TF.FileFunction,{function}"))), "{kind}: {said:?}");
        assert!(said.contains(&json!("TF.SameCoordinates")), "{kind}: {said:?}");
    }
}

/// What the copper says about pins and nets, piece by piece.
fn assert_pins(d: &Design, l: &Layout, seen: &Value) {
    let name = nihilo_fab::file_name(d);
    for (layer, kind) in d.board.coppers().map(|c| (c, copper_kind(d, c))) {
        let mut want: Vec<(String, (f64, f64))> = Vec::new();
        for p in pieces(d, l, layer) {
            let net = p.net.map(|n| d.nets[n].name.clone());
            let (what, function, pin, net, at) = match p.origin {
                Origin::Track(i) => ("Line", json!(["Conductor"]), json!(["-"]), net, l.tracks[i].to),
                Origin::Via(i) => ("Flash", json!(["ViaPad"]), json!(["-"]), net, (l.vias[i].x_mm, l.vias[i].y_mm)),
                Origin::Spot(i) => ("Flash", json!(["TestPad"]), json!(["-"]), net, (l.spots[i].x_mm, l.spots[i].y_mm)),
                Origin::Screw(_) | Origin::Cutout(_) | Origin::Beyond(_) | Origin::Window(..) => {
                    unreachable!("neither holes nor paste are copper")
                }
                Origin::Pad(part, i) => {
                    let pad = &d.footprint(part).pads[i];
                    let pin = d.pad_pin(part, pad).map(|r| d.def(part).pins[r.pin].name.clone());
                    let function = match pad.kind {
                        _ if d.def(part).class == PartClass::TestPoint => json!(["TestPad"]),
                        PadKind::Smd => json!(["SMDPad", "CuDef"]),
                        PadKind::Via => json!(["HeatsinkPad"]),
                        _ => json!(["ComponentPad"]),
                    };
                    let net = net.or_else(|| Some(if pin.is_some() { "N/C" } else { "" }.into()));
                    let mut said = vec![d.parts[part].refdes.clone(), pad.num.clone()];
                    said.extend(pin);
                    ("Flash", function, json!(said), net, l.placement(part).unwrap().apply((pad.x, pad.y)))
                }
            };
            // gerbonara makes an empty list of an empty field.
            let net = match net.as_deref() {
                Some("") => json!([]),
                Some(net) => json!([net]),
                None => json!(["-"]),
            };
            want.push((format!("{what} {function} {pin} {net}"), at));
        }
        for tag in seen[format!("{name}.{kind}")]["tags"].as_array().unwrap() {
            assert_eq!(tag[1], true, "everything but pours is dark");
            let have = format!("{} {} {} {}", tag[0].as_str().unwrap(), tag[2], tag[3], tag[4]);
            let at = (tag[6].as_f64().unwrap(), tag[7].as_f64().unwrap());
            let found = want.iter().position(|(what, p)| *what == have && (p.0 - at.0).hypot(p.1 - at.1) < 2e-6);
            want.swap_remove(found.unwrap_or_else(|| panic!("{kind}: {have} at {at:?} should not be there")));
        }
        assert!(want.is_empty(), "{kind}: missing {want:?}");
        for region in seen[format!("{name}.{kind}")]["regions"].as_array().unwrap() {
            let nets: Vec<&str> = l.pours.iter().filter(|p| p.layer == layer).map(|p| d.nets[p.net].name.as_str()).collect();
            match region[0].as_bool().unwrap() {
                true => assert!(region[1] == "Conductor" && nets.contains(&region[2].as_str().unwrap()), "{region}"),
                false => assert_eq!(region[2], "-", "a hole in the copper belongs to no net"),
            }
        }
    }
}

/// Every hole at its place, in the right file, with its size and its length.
fn assert_holes(d: &Design, l: &Layout, seen: &Value) {
    // Both ends and the diameter, plated or not.
    let mut want: Vec<(bool, [f64; 5])> = Vec::new();
    for p in &l.placements {
        for pad in &d.footprint(p.part).pads {
            let Some((w, h)) = pad.drill else { continue };
            let (x, y) = ((w - h).max(0.0) / 2.0, (h - w).max(0.0) / 2.0);
            let (a, b) = (p.apply((pad.x - x, pad.y - y)), p.apply((pad.x + x, pad.y + y)));
            want.push((pad.kind != PadKind::Npth, [a.0, a.1, b.0, b.1, w.min(h)]));
        }
    }
    want.extend(l.vias.iter().map(|v| (true, [v.x_mm, v.y_mm, v.x_mm, v.y_mm, v.drill_mm])));
    want.extend(d.board.holes.iter().map(|h| (false, [h.x_mm, h.y_mm, h.x_mm, h.y_mm, h.drill_mm])));
    for (kind, plated) in [("PTH", true), ("NPTH", false)] {
        for hole in seen[format!("{}-{kind}.drl", nihilo_fab::file_name(d))]["holes"].as_array().unwrap() {
            let v: Vec<f64> = hole.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            // Ends may come in either order.
            let same = |w: &[f64; 5]| [[0, 1, 2, 3, 4], [2, 3, 0, 1, 4]].iter().any(|o| (0..5).all(|i| (w[o[i]] - v[i]).abs() < 6e-5));
            let found = want.iter().position(|(p, w)| *p == plated && same(w));
            want.swap_remove(found.unwrap_or_else(|| panic!("{kind}: {hole} should not be there")));
        }
    }
    assert!(want.is_empty(), "missing: {want:?}");
}

/// 1270 dpi.
const STEP_MM: f64 = 0.02;

fn assert_board(name: &str, d: &Design, l: &Layout, step_mm: f64) {
    match compare(name, d, l, step_mm) {
        None => eprintln!("skipped: no gerbonara"),
        Some(seen) => {
            assert_same(&seen);
            assert_attributes(d, &seen);
            assert_pins(d, l, &seen);
            assert_holes(d, l, &seen);
        }
    }
}

#[test]
fn a_real_board() {
    let (d, l) = sentinel_board();
    assert_board("sentinel", d, l, STEP_MM);
}

#[test]
fn turned_parts_on_both_sides() {
    let (d, l) = lantern_board();
    assert_board("lantern", d, l, STEP_MM);
}

#[test]
fn pads_below_the_case() {
    let (d, l) = cooled_board();
    assert_board("cooled", d, l, STEP_MM);
}

/// Ground inside, and every hole goes through it.
#[test]
fn four_and_six_layers() {
    for layers in [4, 6] {
        let (d, l) = pressed(&sentinel_board().0, &sentinel_board().1, layers);
        assert_eq!(l.pours.len(), usize::from(layers));
        assert_board(&format!("sentinel-{layers}"), &d, &l, STEP_MM);
        let (d, l) = pressed(&lantern_board().0, &lantern_board().1, layers);
        assert_board(&format!("lantern-{layers}"), &d, &l, STEP_MM);
        assert_eq!(read_back(&format!("circuit-{layers}"), &d, &l).unwrap_or_else(|| circuit(&d)), circuit(&d));
    }
}

/// Boards that somebody will want one day, and that make programs stumble.
fn odd_boards() -> Vec<(&'static str, Design, Layout)> {
    let mut out = Vec::new();
    // Nothing on it, with square corners, and as round as it gets.
    out.push(("empty", bare(20.0, 10.0, 0.0), Layout::default()));
    let mut nothing = Design { nets: Vec::new(), name: String::new(), ..bare(12.0, 12.0, 6.0) };
    nothing.parts.clear();
    out.push(("nothing", nothing, Layout::default()));
    // Round, with a circle, a slot at an odd angle and a square with round corners cut out.
    let mut cut = bare(40.0, 40.0, 20.0);
    let piece = |(x_mm, y_mm), (w_mm, h_mm), corner_mm, rot_deg| Cutout { x_mm, y_mm, w_mm, h_mm, corner_mm, rot_deg };
    cut.board.cutouts = vec![
        piece((20.0, 20.0), (9.0, 9.0), 4.5, 0.0),
        piece((20.0, 7.0), (12.0, 2.0), 1.0, 17.0),
        piece((20.0, 32.0), (6.0, 6.0), 0.5, 45.0),
    ];
    out.push(("cut", cut, Layout::default()));
    // Neither a rectangle nor convex, with arcs both ways round.
    let mut angle = bare(50.0, 40.0, 0.0);
    let corners = [(0.0, 0.0, 4.0), (50.0, 0.0, 0.0), (50.0, 14.0, 6.0), (24.0, 14.0, 3.0), (17.0, 40.0, 1.0), (0.0, 40.0, 0.0)];
    angle.board.outline = corners.map(|(x_mm, y_mm, r_mm)| Corner { x_mm, y_mm, r_mm }).to_vec();
    angle.board.cutouts = vec![piece((30.0, 7.0), (9.0, 2.0), 1.0, 30.0)];
    out.push(("angle", angle, Layout::default()));
    // One part whose pins go nowhere, on the edge.
    let mut lonely = bare(20.0, 10.0, 2.0);
    let header = compile("use connector/header\ndevice One { net GND ground\n j: Header4\n j.P1 -- GND\n board { size 20mm x 10mm } }");
    lonely.defs = header.defs;
    lonely.parts = header.parts;
    let part = lonely.part_by_path("j").unwrap();
    lonely.parts[part].pins.fill(None);
    lonely.nets.clear();
    let at = Placement { part, x_mm: 10.0, y_mm: 9.5, rot_deg: 90.0, face: Face::Top };
    out.push(("lonely", lonely, Layout { placements: vec![at], ..Layout::default() }));
    // Names that would break the format if they were written as they are.
    let (mut named, l) = lantern_board().clone();
    named.name = "温控器 No. 5 / β*%".into();
    named.version = "1,0*".into();
    for (net, name) in named.nets.iter_mut().zip(["A,B", "100%", "x*G04", "温度", "a\\u0041", "\u{1F321}", "Ω\"'"]) {
        name.clone_into(&mut net.name);
    }
    for pin in named.defs.iter_mut().flat_map(|def| &mut def.pins) {
        pin.name = format!("~{},%*", pin.name);
    }
    out.push(("named", named, l));
    out
}

#[test]
fn odd_boards_are_read_as_well() {
    for (name, d, l) in odd_boards() {
        assert_board(name, &d, &l, STEP_MM);
    }
}

#[test]
fn three_hundred_parts() {
    let (d, l) = crowd(300);
    assert!(l.placements.len() >= 300);
    assert_board("crowd", &d, &l, 0.05);
}

#[test]
fn a_plane_like_a_sieve() {
    let (d, l) = sieve(30);
    assert!(l.pours.iter().all(|p| p.polygons.iter().map(|p| p.holes.len()).sum::<usize>() > 890));
    assert_board("sieve", &d, &l, 0.05);
}

/// Everything once more as finely as the factory could look. Takes minutes.
#[test]
#[ignore = "a campaign"]
fn finely() {
    let (d, l) = sentinel_board();
    assert_board("sentinel-fine", d, l, 0.005);
    let (d, l) = lantern_board();
    assert_board("lantern-fine", d, l, 0.005);
    for (name, d, l) in odd_boards() {
        assert_board(&format!("{name}-fine"), &d, &l, 0.005);
    }
    let (d, l) = crowd(300);
    assert_board("crowd-fine", &d, &l, 0.01);
    let (d, l) = sieve(30);
    assert_board("sieve-fine", &d, &l, 0.01);
}

/// Pads by the net they belong to; a pad without a net is alone.
fn circuit(d: &Design) -> Vec<Vec<[String; 3]>> {
    let mut nets: BTreeMap<NetId, Vec<[String; 3]>> = BTreeMap::new();
    let mut alone = Vec::new();
    for (part, p) in d.real_parts() {
        for pad in d.footprint(part).pads.iter().filter(|pad| pad.kind != PadKind::Npth) {
            let name = |net: &str| [p.refdes.clone(), pad.num.clone(), net.to_string()];
            match d.pad_net(part, pad) {
                Some(net) => nets.entry(net).or_default().push(name(&d.nets[net].name)),
                None => alone.push(vec![name(if d.pad_pin(part, pad).is_some() { "N/C" } else { "" })]),
            }
        }
    }
    let mut out: Vec<_> = nets.into_values().chain(alone).collect();
    for net in &mut out {
        net.sort();
        net.dedup();
    }
    out.sort();
    out
}

/// The circuit as the finished copper shows it.
fn read_back(name: &str, d: &Design, l: &Layout) -> Option<Vec<Vec<[String; 3]>>> {
    let dir = scratch(name);
    write(&dir, d, l);
    Some(serde_json::from_str(&python("nets.py", &[&dir.join("gerber"), "0.02".as_ref()])?).unwrap())
}

#[test]
fn circuit_read_back() {
    let (d, l) = sentinel_board();
    let Some(seen) = read_back("circuit", d, l) else { return eprintln!("skipped: no gerbonara") };
    assert_eq!(seen, circuit(d));
    let (lantern, turned) = lantern_board();
    assert_eq!(read_back("circuit-turned", lantern, turned).unwrap(), circuit(lantern));

    // Without a pour, every track of a net is needed, unless its neighbours meet over it.
    let length = |t: &Track| (t.to.0 - t.from.0).hypot(t.to.1 - t.from.1);
    // What ends at bare copper joins no two pins.
    let stub = |t: &Track| l.spots.iter().any(|s| [t.from, t.to].contains(&(s.x_mm, s.y_mm)));
    let joins = |t: &Track| t.net != d.ground && length(t) > 2.0 * t.width_mm && !stub(t);
    let needed: Vec<usize> = (0..l.tracks.len()).filter(|i| joins(&l.tracks[*i])).collect();
    for i in [needed[0], needed[needed.len() / 2], needed[needed.len() - 1]] {
        let mut broken = l.clone();
        let net = broken.tracks.remove(i).net;
        let seen = read_back("circuit-broken", d, &broken).unwrap();
        let named = |p: &Vec<[String; 3]>| p[0][2] == d.nets[net].name;
        let (pieces, others): (Vec<_>, Vec<_>) = seen.into_iter().partition(named);
        assert!(pieces.len() > 1, "{} is still in one piece", d.nets[net].name);
        let (whole, rest): (Vec<_>, Vec<_>) = circuit(d).into_iter().partition(named);
        assert_eq!(others, rest);
        let mut again = pieces.concat();
        again.sort();
        again.dedup();
        assert_eq!(vec![again], whole);
    }

    // Copper from one pin of the controller to the next one of another net.
    let mcu = d.part_by_path("mcu").unwrap();
    let pads: Vec<_> = l.placement(mcu).unwrap().pads(d.footprint(mcu)).filter_map(|(p, at, _)| Some((d.pad_net(mcu, p)?, at))).collect();
    let (a, b) = pads.windows(2).map(|w| (w[0], w[1])).find(|(a, b)| a.0 != b.0).unwrap();
    let mut shorted = l.clone();
    shorted.tracks.push(Track { net: a.0, layer: Copper(0), width_mm: 0.2, from: a.1, to: b.1 });
    let seen = read_back("circuit-shorted", d, &shorted).unwrap();
    let of = |net: NetId| circuit(d).into_iter().find(|p| p[0][2] == d.nets[net].name).unwrap();
    let mut both = [of(a.0), of(b.0)].concat();
    both.sort();
    assert!(seen.contains(&both), "{} and {} should be one", d.nets[a.0].name, d.nets[b.0].name);
    assert_eq!(seen.len(), circuit(d).len() - 1);
}

/// The comparison sees mistakes of the size that matters.
#[test]
fn a_wrong_picture_is_noticed() {
    let (d, l) = sentinel_board();
    let dir = scratch("wrong");
    write(&dir, d, l);
    let judge = |d: &Design, l: &Layout| judge(&dir, expected(d, l), STEP_MM);
    let agrees = |seen: &Value, file: &str| [&seen[file]["gerbonara"], &seen[file]["gerbv"]].map(agrees);
    // The controller 0.05 mm further to the right, and one slot less.
    let (mut other, mut moved) = (d.clone(), l.clone());
    let mcu = d.part_by_path("mcu").unwrap();
    moved.placements.iter_mut().find(|p| p.part == mcu).unwrap().x_mm += 0.05;
    let usb = d.parts[d.part_by_path("usb.j").unwrap()].def;
    let pads = &mut other.defs[usb].footprints[0].pads;
    let slot = pads.iter().position(|p| p.kind == PadKind::Tht).unwrap();
    pads.remove(slot);
    let Some(seen) = judge(&other, &moved) else { return eprintln!("skipped: no gerbonara") };
    for kind in [".GTL", ".GTS", ".GTP", ".GTO", ".GBS", "-PTH.drl"] {
        let gerbv_is_there = seen["sentinel.GTL"].get("gerbv").is_some();
        assert_eq!(agrees(&seen, &format!("sentinel{kind}")), [false, !gerbv_is_there], "{kind}");
    }
    // Not `.GBO`: letters end before the opening of the slot.
    for kind in [".GBP", ".GKO", "-NPTH.drl"] {
        assert_eq!(agrees(&seen, &format!("sentinel{kind}")), [true, true], "{kind}");
    }
}
