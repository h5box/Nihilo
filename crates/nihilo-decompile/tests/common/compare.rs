//! Whether a recovered project is the device that the files were made of.

use super::layout::real;
use nihilo_decompile::Recovered;
use nihilo_geom::edge;
use nihilo_ir::{Design, Diags, Face, Footprint, Layout, Pad, PadKind, PartClass, Placement, PlacementHint, Severity, TextPlace};
use nihilo_lang::{Compiled, Package, Project, compile};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Compiles a recovered project without a detour over the disk.
pub fn compiled(found: &Recovered) -> Compiled {
    let mut project = Project::detached();
    let mut packages: BTreeMap<String, Package> = BTreeMap::new();
    for (path, data) in &found.project {
        let text = || String::from_utf8(data.clone()).expect("sources are text");
        if path == "hw/main.nhl" {
            project.overlay.insert(path.clone(), text());
        } else if let Some((package, file)) = path.strip_prefix("packages/").and_then(|p| p.rsplit_once('/')) {
            let p = packages.entry(package.into()).or_insert_with(|| Package { path: package.into(), files: BTreeMap::new() });
            p.files.insert(file.into(), Cow::Owned(data.clone()));
        }
    }
    packages.into_values().for_each(|p| project.registry.insert(p));
    compile(&project)
}

/// Leaves a project in a directory of the one that NIHILO_OUT names, to be read.
pub fn keep(found: &Recovered, name: &str) {
    keep_files(&found.project, name);
    keep_files(&[("notes.txt".into(), rendered(&found.notes).into_bytes())], name);
}

pub fn keep_files(files: &[(String, Vec<u8>)], name: &str) {
    let Ok(out) = std::env::var("NIHILO_OUT") else { return };
    let dir = Path::new(&out).join(name);
    for (file, data) in files {
        std::fs::create_dir_all(dir.join(file).parent().unwrap()).unwrap();
        std::fs::write(dir.join(file), data).unwrap();
    }
}

pub fn text(found: &Recovered, path: &str) -> String {
    let file = found.project.iter().find(|(n, _)| n == path).unwrap_or_else(|| panic!("no {path}"));
    String::from_utf8(file.1.clone()).expect("sources are text")
}

pub fn rendered(d: &Diags) -> String {
    d.render(&BTreeMap::new())
}

/// Where the source puts a part.
pub fn place(design: &Design, part: usize) -> Option<(f64, f64, f64, Face)> {
    let layer = if design.is_below(part) { Face::Bottom } else { Face::Top };
    design.parts[part].hints.iter().find_map(|h| match h {
        PlacementHint::At { x_mm, y_mm, rot_deg } => Some((*x_mm, *y_mm, *rot_deg, layer)),
        _ => None,
    })
}

/// A pad of a compiled device: its middle, the sides that it is on, its net.
pub struct PadThere {
    pub part: usize,
    pub name: String,
    pub at: (f64, f64),
    pub sides: [bool; 2],
    pub net: Option<usize>,
}

/// Where all pads end up on a board that is made from the source.
pub fn pads(design: &Design) -> Vec<PadThere> {
    let mut out = Vec::new();
    for (i, part) in design.parts.iter().enumerate() {
        let Some((x_mm, y_mm, rot_deg, layer)) = place(design, i) else { continue };
        let at = Placement { part: i, x_mm, y_mm, rot_deg, face: layer };
        for pad in design.footprint(i).pads.iter().filter(|p| p.kind != PadKind::Npth) {
            let r = nihilo_geom::place::pad(&at, pad).bounds();
            let pin = design.def(i).pins.iter().position(|p| p.pads.contains(&pad.num));
            out.push(PadThere {
                part: i,
                name: format!("{}.{}", part.path, pad.num),
                at: ((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0),
                sides: if pad.kind == PadKind::Tht { [true; 2] } else { [layer == Face::Top, layer == Face::Bottom] },
                net: pin.and_then(|p| part.pins[p]),
            });
        }
    }
    out
}

fn alike(a: &[(f64, f64)], b: &[(f64, f64)]) -> bool {
    let off = |p: &(f64, f64), ring: &[(f64, f64)]| {
        let sides = ring.iter().zip(ring.iter().cycle().skip(1));
        sides.map(|(a, b)| nihilo_geom::point_segment(*p, *a, *b)).fold(f64::INFINITY, f64::min)
    };
    a.iter().all(|p| off(p, b) < 0.03) && b.iter().all(|p| off(p, a) < 0.03)
}

fn same_pads(a: &Footprint, b: &Footprint) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    let drill = |a: &Pad, b: &Pad| a.drill.zip(b.drill).map_or(a.drill == b.drill, |(a, b)| near(a.0, b.0) && near(a.1, b.1));
    let same = |a: &Pad, b: &Pad| {
        a.kind == b.kind && [(a.x, b.x), (a.y, b.y), (a.w, b.w), (a.h, b.h)].iter().all(|(a, b)| near(*a, *b)) && drill(a, b)
    };
    a.pads.len() == b.pads.len() && a.pads.iter().all(|a| b.pads.iter().any(|b| same(a, b)))
}

/// The part that a spot of bare copper came back as, with the net of the spot, for all of them. Files say of such a pad only
/// that it is there, so it is a point for a needle now. Those parts leave `theirs`; a pad that is no spot stays.
fn spots(layout: &Layout, new: &Design, theirs: &mut Vec<usize>) -> Result<Vec<(usize, usize)>, String> {
    let mut found = Vec::new();
    for spot in &layout.spots {
        let is_it = |q: &usize| {
            let pads = &new.footprint(*q).pads;
            let bare = new.def(*q).class == PartClass::TestPoint && new.parts[*q].source.lcsc.is_none();
            let round =
                matches!(&pads[..], [p] if p.kind == PadKind::Smd && [p.w, p.h].iter().all(|x| (x - spot.diameter_mm).abs() < 0.01));
            let there = place(new, *q)
                .is_some_and(|(x, y, _, face)| (x - spot.x_mm).abs() < 0.01 && (y - spot.y_mm).abs() < 0.01 && face == spot.face);
            bare && round && there
        };
        let Some(i) = theirs.iter().position(is_it) else { return Err(format!("no bare pad at the place of {spot:?}")) };
        found.push((spot.net, theirs.remove(i)));
    }
    Ok(found)
}

/// The first thing in which two devices differ: parts by type, value, product,
/// place and angle, wires, outline, holes.
pub fn difference(old: &Design, layout: &Layout, new: &Design) -> Option<String> {
    // What hangs on a cable is not on the board, and its files say nothing of it.
    let ours: Vec<usize> = real(old).into_iter().filter(|p| !old.def(*p).footprints.is_empty()).collect();
    let mut theirs = real(new);
    if let Some(p) = new.parts.iter().find(|p| p.inferred.is_some()) {
        return Some(format!("{} was added", p.path));
    }
    let spots = match spots(layout, new, &mut theirs) {
        Ok(spots) => spots,
        Err(what) => return Some(what),
    };
    if ours.len() != theirs.len() {
        return Some(format!("{} parts became {}", ours.len(), theirs.len()));
    }
    let mut twin: BTreeMap<usize, usize> = BTreeMap::new();
    for part in ours {
        let p = layout.placement(part).expect("every part is placed");
        let name = &old.parts[part].path;
        let near = |q: &&usize| {
            place(new, **q).is_some_and(|(x, y, _, layer)| (x - p.x_mm).abs() < 0.01 && (y - p.y_mm).abs() < 0.01 && layer == p.face)
        };
        let Some(q) = theirs.iter().find(near).copied() else { return Some(format!("nothing at the place of {name}: {p:?}")) };
        let (a, b) = (&old.parts[part], &new.parts[q]);
        // The same module with other firmware in it is the same thing to the factory.
        let same_product = a.source.lcsc.is_some() && a.source.lcsc == b.source.lcsc;
        if a.source.lcsc.is_none() && old.def(part).package.is_empty() {
            // The source itself says what it is. The files have its pads and nothing else.
            if !same_pads(old.footprint(part), new.footprint(q)) {
                return Some(format!("{name} has other pads than {}", new.def(q).name));
            }
            twin.insert(part, q);
            continue;
        }
        if old.def(part).name != new.def(q).name && !same_product {
            return Some(format!("{name} is a {}, not a {}", old.def(part).name, new.def(q).name));
        }
        // Where two packages have one product, only one of them may call something in it a value.
        let same_value = a.value == b.value || same_product && old.def(part).name != new.def(q).name;
        if a.source.lcsc != b.source.lcsc || a.source.mpn != b.source.mpn || !same_value || a.footprint != b.footprint {
            return Some(format!("{name}: {:?} {:?} became {:?} {:?}", a.value, a.source.lcsc, b.value, b.source.lcsc));
        }
        let turned = (place(new, q).unwrap().2 - p.rot_deg + 180.0).rem_euclid(360.0) - 180.0;
        if turned.abs() > 0.1 && old.def(part).name != "TestPoint" {
            return Some(format!("{name} is turned by {turned} degrees"));
        }
        twin.insert(part, q);
    }
    let wires = |d: &Design, name: &dyn Fn(usize) -> Option<usize>, more: &[(usize, usize)]| {
        // By their pads, for one product may be two parts that count their pins differently.
        let pad = |r: &nihilo_ir::PinRef| d.def(r.part).pins[r.pin].pads.first().cloned();
        let own = d.nets.iter().enumerate().map(|(i, n)| {
            let spots = more.iter().filter(|(net, _)| *net == i).filter_map(|(_, q)| Some((*q, new.def(*q).pins[0].pads.first()?.clone())));
            n.pins.iter().filter_map(|r| Some((name(r.part)?, pad(r)?))).chain(spots).collect::<BTreeSet<_>>()
        });
        own.filter(|s| s.len() > 1).collect::<BTreeSet<_>>()
    };
    // A spot is on the net that it was made for: with the same pins as there.
    let back = |p: usize| (twin.values().any(|q| *q == p) || spots.iter().any(|(_, q)| *q == p)).then_some(p);
    let (a, b) = (wires(old, &|p| twin.get(&p).copied(), &spots), wires(new, &back, &[]));
    if let Some(net) = a.symmetric_difference(&b).next() {
        let pins: Vec<String> = net.iter().map(|(p, pad)| format!("{}, pad {pad}", new.parts[*p].path)).collect();
        return Some(format!("the wire {} is on one side only", pins.join(" ")));
    }
    let (x, y) = (&old.board, &new.board);
    if x.layers != y.layers {
        return Some(format!("{} layers of copper became {}", x.layers, y.layers));
    }
    if (x.width_mm - y.width_mm).abs() > 0.01 || (x.height_mm - y.height_mm).abs() > 0.01 || (x.corner_mm - y.corner_mm).abs() > 0.05 {
        return Some(format!(
            "the outline {} x {} corner {} became {} x {} corner {}",
            x.width_mm, x.height_mm, x.corner_mm, y.width_mm, y.height_mm, y.corner_mm
        ));
    }
    let same = |a: &nihilo_ir::BoardHole, b: &nihilo_ir::BoardHole| {
        (a.x_mm - b.x_mm).abs() < 0.01 && (a.y_mm - b.y_mm).abs() < 0.01 && a.drill_mm == b.drill_mm
    };
    if x.outline.is_empty() != y.outline.is_empty() || (!x.outline.is_empty() && !alike(&edge::polygon(x).outer, &edge::polygon(y).outer)) {
        return Some(format!("the outline {:?} became {:?}", x.outline, y.outline));
    }
    // Turned by half a circle, or by a quarter with its sides exchanged, it is the same.
    let around = |c: &nihilo_ir::Cutout| nihilo_geom::place::cutout(c).polygon(0.001);
    if x.cutouts.len() != y.cutouts.len() || !x.cutouts.iter().all(|a| y.cutouts.iter().any(|b| alike(&around(a), &around(b)))) {
        return Some(format!("the cut-outs {:?} became {:?}", x.cutouts, y.cutouts));
    }
    if x.holes.len() != y.holes.len() || !x.holes.iter().all(|a| y.holes.iter().any(|b| same(a, b))) {
        return Some(format!("the holes {:?} became {:?}", x.holes, y.holes));
    }
    None
}

/// A text on the component side that did not come back, or one that nobody asked for.
/// Designators are named by the parts, not by the board.
pub fn other_text(old: &Design, layout: &Layout, new: &Design) -> Option<String> {
    let names: BTreeSet<&str> = old.parts.iter().map(|p| p.refdes.as_str()).collect();
    let own = layout.texts.iter().filter(|t| t.face == Face::Top && !names.contains(t.text.as_str()));
    for t in own {
        let same = |n: &nihilo_ir::BoardText| match n.place {
            TextPlace::At { x_mm, y_mm, rot_deg } => {
                let turned = (rot_deg - t.rot_deg + 180.0).rem_euclid(360.0) - 180.0;
                n.text == t.text && (x_mm - t.x_mm).abs() < 0.02 && (y_mm - t.y_mm).abs() < 0.02 && turned.abs() < 0.2
            }
            TextPlace::Near { .. } => false,
        };
        if !new.board.texts.iter().any(same) {
            return Some(format!("the text {t:?} is not among {:?}", new.board.texts));
        }
    }
    let known = |t: &&nihilo_ir::BoardText| old.board.texts.iter().any(|o| o.text == t.text);
    new.board.texts.iter().find(|t| !known(t)).map(|t| format!("nobody asked for the text {:?}", t.text))
}

/// An error that `nihilo check` finds in the new device and not in the old one, those
/// aside that `but` names.
pub fn other_error(old: &Design, new: &Design, but: &[&str]) -> Option<String> {
    let errors = |d: &Design| nihilo_check::check(d).0.into_iter().filter(|e| e.severity == Severity::Error).collect::<Vec<_>>();
    let mut known: Vec<String> = errors(old).into_iter().map(|e| e.code).collect();
    for e in errors(new) {
        match known.iter().position(|k| *k == e.code) {
            Some(i) => drop(known.swap_remove(i)),
            None if but.contains(&e.code.as_str()) => {}
            None => return Some(format!("only the new device has the error {}: {}", e.code, e.message)),
        }
    }
    None
}

/// Like [`difference`], for files that do not say which way round a part stands: the
/// parts by type, number and place, and the pads on each net, wherever they count from.
pub fn difference_of_pads(old: &Design, layout: &Layout, new: &Design) -> Option<String> {
    let mut theirs = real(new);
    let spots = match spots(layout, new, &mut theirs) {
        Ok(spots) => spots,
        Err(what) => return Some(what),
    };
    if real(old).len() != theirs.len() {
        return Some(format!("{} parts became {}", real(old).len(), theirs.len()));
    }
    for part in real(old) {
        let p = layout.placement(part).expect("every part is placed");
        let name = &old.parts[part].path;
        let near = |q: &&usize| {
            place(new, **q).is_some_and(|(x, y, _, layer)| (x - p.x_mm).abs() < 0.01 && (y - p.y_mm).abs() < 0.01 && layer == p.face)
        };
        let Some(q) = theirs.iter().find(near).copied() else { return Some(format!("nothing at the place of {name}: {p:?}")) };
        let (a, b) = (&old.parts[part], &new.parts[q]);
        if old.def(part).name != new.def(q).name || a.source.lcsc != b.source.lcsc || a.source.mpn != b.source.mpn || a.value != b.value {
            let (was, is) = (&old.def(part).name, &new.def(q).name);
            return Some(format!("{name} {was} {:?} {:?} became {is} {:?} {:?}", a.value, a.source.lcsc, b.value, b.source.lcsc));
        }
    }
    let there = pads(new);
    let mut nets: BTreeMap<usize, usize> = BTreeMap::new();
    for c in super::layout::contacts(old, layout) {
        let name = format!("pad {} of {}", c.num, old.parts[c.part].path);
        let near = |p: &&PadThere| (p.at.0 - c.at.0).hypot(p.at.1 - c.at.1) < 0.02 && c.layer.is_none_or(|l| p.sides[l as usize]);
        let Some(pad) = there.iter().find(near) else { return Some(format!("{name} is missing")) };
        match (c.net, pad.net) {
            (None, None) => {}
            (Some(a), Some(b)) if *nets.entry(a).or_insert(b) == b => {}
            _ => return Some(format!("{name} is on another net")),
        }
    }
    for (net, q) in spots {
        match new.parts[q].pins[0] {
            Some(b) if *nets.entry(net).or_insert(b) == b => {}
            _ => return Some(format!("the bare pad {} is not on the net {}", new.parts[q].path, old.nets[net].name)),
        }
    }
    let joined = nets.values().collect::<BTreeSet<_>>().len() < nets.len();
    joined.then(|| "two nets became one".to_string())
}
