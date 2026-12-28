//! More vias beside the pads through which much flows, on a board that is laid out: nothing on it moves for them. The router gives a pad one way into
//! the ground below it, for nobody states how much ground carries.

use super::demands::{Most, Shown, contact_mm2, takes};
use super::spots::{Finder, Place, kept, with};
use crate::drc::drc;
use nihilo_geom::{Point, Shape, classes, contains, copper};
use nihilo_ir::*;
use std::collections::BTreeSet;

/// A via so near to the edge of a pad serves it.
const NEAR_MM: f64 = 3.0;
/// Rings around a pad on which places are tried, and places on them, so far apart.
const STEP_MM: f64 = 0.3;

/// So many vias of a net beside the pads of a part on it.
struct Wish {
    part: PartId,
    pads: Vec<Shape>,
    /// Where the pads are, and which net they have.
    layer: Copper,
    net: NetId,
    count: usize,
    /// How wide what leads to one is, where no area does.
    width_mm: f64,
}

/// As many vias beside the ground pads of parts through which a stated current goes to ground as that current needs, and those that the source
/// asks for by `vias`.
pub fn add(d: &Design, most: &[Most], l: &mut Layout) {
    if !l.unrouted.is_empty() {
        return;
    }
    let wishes: Vec<Wish> = grounded(d, most, l).into_iter().chain(asked(d, l).map(|x| x.1)).collect();
    let known: BTreeSet<String> = drc(d, l).0.into_iter().map(|x| x.message).collect();
    for w in wishes {
        let missing = w.count.saturating_sub(beside(l, &w).count());
        if missing > 0 {
            let found = places(d, l, &w, missing);
            let good = kept(d, l, &known, &found);
            *l = with(d, l, &good);
        }
    }
}

/// Vias of its net that serve the pads.
fn beside<'a>(l: &'a Layout, w: &'a Wish) -> impl Iterator<Item = &'a Via> {
    l.vias.iter().filter(|v| v.net == w.net && w.pads.iter().any(|p| p.distance_to((v.x_mm, v.y_mm)) <= NEAR_MM))
}

fn wish(d: &Design, l: &Layout, part: PartId, net: NetId, count: usize, only: Option<PinRef>, width_mm: f64) -> Option<Wish> {
    let p = l.placements.iter().find(|p| p.part == part)?;
    let own = |pad: &&Pad| {
        pad.kind == PadKind::Smd && d.pad_net(part, pad) == Some(net) && only.is_none_or(|pin| d.pad_pin(part, pad) == Some(pin))
    };
    let pads: Vec<Shape> = d.footprint(part).pads.iter().filter(own).map(|pad| nihilo_geom::place::pad(p, pad)).collect();
    (!pads.is_empty()).then(|| Wish { part, pads, layer: d.board.copper(p.face), net, count, width_mm })
}

/// Ground of which the source says no current though much flows into it: the largest that a net with `amps` hands on to it through a part. Runs
/// tell what flows there; until they have, only the source can.
pub fn silent_ground(d: &Design) -> Option<Diag> {
    let ground = &d.nets[d.ground];
    if ground.class.amps.is_some() {
        return None;
    }
    let into = |part: PartId| {
        // What clamps a surge or a coil passes nothing for good.
        let is_clamp = d.def(part).class == PartClass::Diode;
        if is_capacitor(d, part) || is_clamp || contact_mm2(d, part, d.ground).is_none() {
            return None;
        }
        let nets: BTreeSet<NetId> = d.parts[part].pins.iter().flatten().copied().filter(|n| *n != d.ground).collect();
        let ways = nets.into_iter().filter(|n| contact_mm2(d, part, *n).is_some());
        let ways = ways.filter_map(|n| Some((n, d.nets[n].class.amps?.min(takes(d, &[], n, part)).min(takes(d, &[], d.ground, part)))));
        ways.map(|(net, amps)| (part, net, amps)).reduce(|a, b| if b.2 > a.2 { b } else { a })
    };
    let much = |amps: f64| classes::is_solid(&d.board, &NetClass { amps: Some(amps), ..NetClass::default() });
    let all = (0..d.parts.len()).filter_map(into).filter(|(.., amps)| much(*amps));
    // Rather one on the board than a plug, of which nobody knows whether what comes in by it goes out by it.
    let rank = |x: &(PartId, NetId, f64)| (d.def(x.0).class != PartClass::Connector, x.2);
    let (part, net, amps) = all.reduce(|a, b| if rank(&b) > rank(&a) { b } else { a })?;
    let (part, amps) = (&d.parts[part], format_si(amps, Unit::Ampere));
    let text = format!(
        "{} says nothing of its current, and through {} up to {amps} flow into it from {}",
        ground.name, part.path, d.nets[net].name
    );
    let help =
        format!("write `net {} ground amps {}`: then the board is held to it; or play the scenarios, which measure it", ground.name, amps);
    Some(Diag::note("F035", text).about(ground.name.clone()).about(part.path.clone()).at_opt(part.origin.as_ref()).help(help))
}

fn is_capacitor(d: &Design, part: PartId) -> bool {
    d.def(part).class == PartClass::Capacitor || d.parts[part].elements.first().is_some_and(|e| e.kind == ElementKind::Capacitor)
}

/// What flows out of a net with `amps` through a part flows on into ground, where that has a pad for it.
fn grounded(d: &Design, most: &[Most], l: &Layout) -> Vec<Wish> {
    let one = |part: PartId| {
        contact_mm2(d, part, d.ground).filter(|_| !is_capacitor(d, part))?;
        let nets: BTreeSet<NetId> = d.parts[part].pins.iter().flatten().copied().filter(|n| *n != d.ground).collect();
        let comes = nets.into_iter().filter(|n| contact_mm2(d, part, *n).is_some());
        let comes = comes.filter_map(|n| Some(d.nets[n].class.amps?.min(takes(d, most, n, part)))).fold(0.0, f64::max);
        let amps = comes.min(takes(d, most, d.ground, part));
        // Pads that have vias of their own, as those below a chip, have them for its heat, and more than it needs.
        let own = |pad: &Pad| pad.kind != PadKind::Smd && d.pad_net(part, pad) == Some(d.ground);
        let count = classes::vias_for(&d.board, amps);
        if count < 2 || d.footprint(part).pads.iter().any(own) {
            return None;
        }
        wish(d, l, part, d.ground, count, None, d.board.rules.power_track_mm)
    };
    (0..d.parts.len()).filter(|p| d.def(*p).on_board()).filter_map(one).collect()
}

fn asked<'a>(d: &'a Design, l: &'a Layout) -> impl Iterator<Item = (&'a MoreVias, Wish)> {
    let one = |v: &'a MoreVias| {
        let net = d.parts[v.pin.part].pins[v.pin.pin]?;
        Some((v, wish(d, l, v.pin.part, net, v.count, Some(v.pin), d.board.rules.track_mm)?))
    };
    d.board.vias.iter().filter_map(one)
}

/// The nearest places with room, each beside copper of the net in another layer.
fn places(d: &Design, l: &Layout, w: &Wish, count: usize) -> Vec<Place> {
    let r = &d.board.rules;
    let areas: Vec<(Copper, &Vec<Polygon>)> = l.pours.iter().filter(|p| p.net == w.net).map(|p| (p.layer, &p.polygons)).collect();
    let laid: Vec<(Copper, Shape)> = (d.board.coppers().filter(|c| *c != w.layer))
        .flat_map(|c| copper::pieces(d, l, c).into_iter().filter(|p| p.net == Some(w.net)).map(move |p| (c, p.shape)))
        .collect();
    let below =
        |at: Point| areas.iter().any(|(c, area)| *c != w.layer && contains(area, at)) || laid.iter().any(|(_, s)| s.distance_to(at) == 0.0);
    let covered = |at: Point| areas.iter().any(|(c, area)| *c == w.layer && contains(area, at));
    let mut near: Vec<(i64, i64, i64, Point, Point)> = Vec::new();
    for pad in &w.pads {
        let b = pad.bounds();
        let steps = |low: f64, high: f64| ((low - NEAR_MM) / STEP_MM).ceil() as i64..=((high + NEAR_MM) / STEP_MM).floor() as i64;
        for y in steps(b.min.1, b.max.1) {
            for x in steps(b.min.0, b.max.0) {
                let at = (x as f64 * STEP_MM, y as f64 * STEP_MM);
                let far = pad.distance_to(at);
                if far > r.via_mm / 2.0 && far <= NEAR_MM {
                    // Whole numbers have one order on every machine.
                    near.push(((far * 1e3).round() as i64, y, x, at, b.middle()));
                }
            }
        }
    }
    near.sort_by_key(|n| (n.0, n.1, n.2));
    let mut finder = Finder::new(d, l, Face::Bottom);
    let mut out = Vec::new();
    for (.., at, middle) in near {
        if out.len() == count {
            break;
        }
        let via = Via { net: w.net, x_mm: at.0, y_mm: at.1, drill_mm: r.via_drill_mm, diameter_mm: r.via_mm };
        if !below(at) || !finder.via_fits(&via) {
            continue;
        }
        let steps = 1 + (NEAR_MM * 2.0 / 0.1) as usize;
        let mut between =
            (0..=steps).map(|k| k as f64 / steps as f64).map(|t| (middle.0 + t * (at.0 - middle.0), middle.1 + t * (at.1 - middle.1)));
        let in_area = between.all(|p| w.pads.iter().any(|pad| pad.distance_to(p) == 0.0) || covered(p));
        let track = Track { net: w.net, layer: w.layer, width_mm: w.width_mm, from: middle, to: at };
        if !in_area && !finder.copper_fits(w.net, &Shape::stroke(track.from, track.to, track.width_mm), w.layer) {
            continue;
        }
        let place = Place { net: w.net, spot: None, tracks: if in_area { Vec::new() } else { vec![track] }, via: Some(via) };
        finder.take(&place);
        out.push(place);
    }
    out
}

/// The design without the vias that its source asks for, if it does: they come last, so that whoever adds one keeps the board.
pub fn unpierced(d: &Design) -> Option<Design> {
    (!d.board.vias.is_empty()).then(|| Design { board: BoardSpec { vias: Vec::new(), ..d.board.clone() }, ..d.clone() })
}

/// What was laid out without these vias, with them.
pub fn pierced(d: &Design, shown: &Shown, mut l: Layout) -> Layout {
    add(&shown.laid_for(d), &shown.most, &mut l);
    l
}

/// Those that found no room.
pub fn missing(d: &Design, l: &Layout) -> Diags {
    let few = asked(d, l).filter_map(|(v, w)| {
        let there = beside(l, &w).count();
        let pin = d.pin_path(v.pin);
        (there < w.count).then(|| {
            let text = format!(
                "{there} of the {} vias near {pin} that the source asks for are there: no more have room within {NEAR_MM} mm",
                w.count
            );
            let help = format!("leave more room around {}, or ask for fewer", d.parts[w.part].path);
            Diag::warning("F034", text).about(pin.clone()).at_opt(v.span.as_ref()).help(help)
        })
    });
    Diags(few.collect())
}

#[cfg(test)]
mod tests {
    use super::super::{LayoutOptions, devices, layout, remarks};
    use super::*;

    /// 8 A come in by a plug and go to ground through a resistor of 1 mohm.
    fn shunt(more: &str) -> Design {
        let plug = "part Plug { class other\nbrief \"Plug\"\npin 1 A passive\npin 2 B passive\nfootprint \"Plug\" {\npad 1 tht circle 4mm x 4mm at 0mm 0mm drill 2mm\npad 2 tht circle 4mm x 4mm at 6mm 0mm drill 2mm\n}\nbody 12mm x 6mm x 5mm leads 3mm color \"#202020\" }\npart Shunt1m { class resistor\nbrief \"Shunt\"\npin 1 A passive\npin 2 B passive\nthrough A B\nmodel { resistor r A B ohms 0.001ohm }\nrating { watts 1W; amps 20A; ambient -55C..155C }\nfootprint \"2512\" {\npad 1 rect 1.25mm x 3.35mm at -2.95mm 0mm\npad 2 rect 1.25mm x 3.35mm at 2.95mm 0mm\n}\nbody 6.35mm x 3.1mm x 0.55mm color \"#1c1c20\" }\n";
        devices::design_of(&format!(
            "use passive\n{plug}device Passes {{\nnet GND ground\nnet SINK amps 8A\nnet SENSE\nj: Plug\nj.A -- SINK\nj.B -- GND\n\
             SINK -- r: Shunt1m -- GND\nSINK -- k: Res(1k) -- SENSE -- c: Cap(1uF) -- GND\n\
             board {{ size 40mm x 30mm; layers 4; place r at 28mm 15mm rot 0deg{more} }}\n}}"
        ))
    }

    fn near(d: &Design, l: &Layout, part: &str, net: NetId) -> usize {
        let part = d.part_by_path(part).unwrap();
        beside(l, &wish(d, l, part, net, 0, None, 0.0).unwrap()).count()
    }

    #[test]
    fn what_a_shunt_passes_to_ground_gets_enough_vias() {
        let d = shunt("");
        let o = LayoutOptions { seed: 1, effort: 2 };
        let l = layout(&d, &o).unwrap();
        let need = classes::vias_for(&d.board, 8.0);
        assert!(need > 4 && near(&d, &l, "r", d.ground) >= need, "{} of {need}", near(&d, &l, "r", d.ground));
        // A capacitor passes none for good, and gets what the router gives.
        assert!(near(&d, &l, "c", d.ground) < need);
        assert!(drc(&d, &l).0.iter().all(|x| !x.is_error()), "{:#?}", drc(&d, &l).0);

        // More of them change nothing but the areas that make room for them.
        let more = shunt("; vias 14 near r.B");
        assert_eq!(more.board.vias[0].count, 14);
        let bare = unpierced(&more).unwrap();
        assert!(bare == d && unpierced(&bare).is_none());
        let with = pierced(&more, &Shown::default(), l.clone());
        assert_eq!(
            (&with.placements, &with.tracks[..l.tracks.len()], &with.vias[..l.vias.len()]),
            (&l.placements, &l.tracks[..], &l.vias[..])
        );
        assert!(near(&d, &with, "r", d.ground) >= 14 && missing(&more, &with).0.is_empty());
        assert!(drc(&more, &with).0.iter().all(|x| !x.is_error()));

        // Where they have no room it is said.
        let many = shunt("; vias 500 near r.B");
        let with = pierced(&many, &Shown::default(), l);
        assert!(remarks(&many, &with).0.iter().any(|x| x.code == "F034" && x.message.contains("of the 500")));
    }
}
