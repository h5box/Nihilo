//! Distances: copper to copper, to holes, to the edge, and hole to hole.

use super::fault::{Fault, Faults, Owner, same_place, short};
use super::scene::{Copper, EPS_MM, Form, Gap, Scene, What, depth, grid, middle, shape_gap};
use nihilo_geom::classes::{Between, PIN_RELIEF_MM, spacing_mm, volts_between};
use nihilo_geom::copper::{Hole, Origin};
use nihilo_geom::place::{Clash, Footing};
use nihilo_geom::{Grid, Point};
use nihilo_ir::*;

/// Cells for looking up neighbours, about the size of a part.
const CELL_MM: f64 = 2.0;

/// Calls `f` with every two pieces whose boxes are closer than `limit`.
pub fn pairs<'s, 'a>(all: &'s [Copper<'a>], limit: f64, mut f: impl FnMut(&'s Copper<'a>, &'s Copper<'a>)) {
    let mut grid = Grid::new(CELL_MM);
    // Areas reach across the whole board; everything is near them.
    let (areas, solid): (Vec<&Copper>, Vec<&Copper>) = all.iter().partition(|c| matches!(c.form, Form::Area(_)));
    for (i, c) in solid.iter().enumerate() {
        grid.near(&c.bounds.grown(limit)).into_iter().for_each(|k| f(solid[k], c));
        assert_eq!(grid.insert(c.bounds), i);
    }
    for (i, a) in areas.iter().enumerate() {
        solid.iter().chain(&areas[i + 1..]).for_each(|c| f(a, c));
    }
}

const PAD_TO_PAD_MM: f64 = DesignRules::PAD_TO_PAD_MM;

/// No two nets touch, and none comes too close to another.
pub fn copper(s: &Scene, out: &mut Faults) {
    type Found = Vec<([Side; 2], Fault)>;
    let (mut touching, mut close) = (Found::new(), Found::new());
    for layer in s.d.board.coppers() {
        // No two nets have more between them than the highest and the lowest.
        let highest = (0..s.d.nets.len()).flat_map(|n| [s.d.ground, n].map(|m| volts_between(s.d, n, m))).fold(0.0, f64::max);
        let far = spacing_mm(2.0 * highest, Between::Bare);
        pairs(&s.copper[layer.index()], s.d.board.rules.clearance_mm.max(PAD_TO_PAD_MM).max(far), |a, b| {
            if s.related(a, b) {
                return;
            }
            let plain = clearance(s, a, b);
            let must = plain.max(voltage(s, a, b, layer).map_or(0.0, |(mm, _)| mm));
            let Some(gap) = a.gap(b, must - EPS_MM) else { return };
            if gap.mm >= plain - EPS_MM && (leaves_pin(s, a, b, must, layer) || leaves_pin(s, b, a, must, layer)) {
                return;
            }
            // Tracks before pads, areas last: what is easiest to move comes first.
            let (a, b) = if order(a) <= order(b) { (a, b) } else { (b, a) };
            let mut sides = [a, b].map(|c| c.net.map_or(Side::Alone(c.what), Side::Net));
            sides.sort_unstable();
            let fault = (sides, between(s, a, b, (gap, must), layer));
            if gap.mm < EPS_MM { touching.push(fault) } else { close.push(fault) }
        });
    }
    // Where two nets touch they are also too close all around, which goes without saying.
    close.retain(|(sides, f)| !touching.iter().any(|(s, t)| s == sides && same_place(t, f)));
    touching.into_iter().chain(close).for_each(|(_, f)| out.add(f));
}

/// Who comes too close to whom: a net, or a pad that has none.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Side {
    Net(NetId),
    Alone(What),
}

/// Whatever its volts are.
fn clearance(s: &Scene, a: &Copper, b: &Copper) -> f64 {
    let surface = |c: &Copper| matches!(c.what, What::Pad(part, i) if s.d.footprint(part).pads[i].kind == PadKind::Smd);
    let must = s.d.board.rules.clearance_mm;
    if surface(a) && surface(b) { must.max(PAD_TO_PAD_MM) } else { must }
}

/// Whether a track comes closer than `must` to a pad only where it leaves a pin of the same part.
fn leaves_pin(s: &Scene, track: &Copper, pad: &Copper, must: f64, layer: nihilo_ir::Copper) -> bool {
    const LOOK_MM: f64 = 0.01;
    let (What::Track(i), What::Pad(part, _), Form::Solid(shape)) = (track.what, pad.what, &pad.form) else { return false };
    let t = &s.l.tracks[i];
    let pins = s.copper[layer.index()].iter().filter(|c| c.net == track.net && matches!(c.what, What::Pad(p, _) if p == part));
    let pins: Vec<&Form> = pins.map(|c| &c.form).collect();
    let (dx, dy) = (t.to.0 - t.from.0, t.to.1 - t.from.1);
    let steps = (nihilo_geom::length((dx, dy)) / LOOK_MM).ceil().max(1.0) as usize;
    (0..=steps).map(|k| k as f64 / steps as f64).map(|k| (t.from.0 + k * dx, t.from.1 + k * dy)).all(|q| {
        let at_pin = |f: &&Form| matches!(f, Form::Solid(own) if own.distance_to(q) <= PIN_RELIEF_MM);
        shape.distance_to(q) - t.width_mm / 2.0 >= must - EPS_MM || pins.iter().any(at_pin)
    })
}

/// What the volts between two nets ask for, if that is anything. Between the pads of one part
/// it is up to its maker.
fn voltage(s: &Scene, a: &Copper, b: &Copper, layer: nihilo_ir::Copper) -> Option<(f64, f64)> {
    let part = |c: &Copper| if let What::Pad(part, _) = c.what { Some(part) } else { None };
    let (own, other) = (part(a), part(b));
    if own.is_some() && own == other {
        return None;
    }
    let volts = volts_between(s.d, a.net?, b.net?);
    let at = match s.d.board.face(layer) {
        None => Between::Inside,
        Some(_) if own.is_some() && other.is_some() => Between::Bare,
        Some(_) => Between::Covered,
    };
    Some((spacing_mm(volts, at), volts)).filter(|(mm, _)| *mm > 0.0)
}

fn between(s: &Scene, a: &Copper, b: &Copper, (gap, must): (Gap, f64), layer: nihilo_ir::Copper) -> Fault {
    let (one, other) = (s.name(a), s.name(b));
    let mut owners = vec![s.owner(a), s.owner(b)];
    owners.sort_unstable();
    let mut help = format!("move one of them {} mm away", short(must - gap.mm));
    let volts = voltage(s, a, b, layer).filter(|(mm, _)| *mm > s.d.board.rules.clearance_mm);
    if let Some((mm, volts)) = volts {
        help = format!("there can be {} V between them; with `clearance {}mm` in `rules` all nets keep that away", short(volts), short(mm));
    }
    let common = Fault {
        code: "F010",
        rule: if volts.is_some() { "volts" } else { "copper" },
        owners,
        text: format!("{one} is {} mm from {other}", short(gap.mm)),
        at: gap.at,
        layer: Some(s.d.board.copper_name(layer)),
        mm: Some((gap.mm, must)),
        help,
        subject: [s.subject(a), s.subject(b)].concat(),
    };
    if gap.mm >= EPS_MM {
        return common;
    }
    let help = "lay one of them somewhere else; both nets are one as it is".into();
    Fault { code: "F016", text: format!("{one} touches {other}"), mm: None, help, ..common }
}

fn order(c: &Copper) -> u8 {
    match c.what {
        What::Track(_) => 0,
        What::Via(_) => 1,
        What::Spot(_) => 2,
        What::Pad(..) => 3,
        What::Area(..) => 4,
    }
}

/// Copper keeps away from holes that are not its own: the drill wanders.
pub fn holes(s: &Scene, out: &mut Faults) {
    let r = &s.d.board.rules;
    let grid = grid(s.holes.iter().map(|h| h.shape.bounds()));
    for layer in s.d.board.coppers() {
        let inside = s.d.board.face(layer).is_none();
        let around = |h: &Hole| match h.origin {
            Origin::Pad(..) if inside && h.plated => r.hole_clearance_mm.max(DesignRules::INNER_TO_PAD_HOLE_MM),
            Origin::Cutout(_) | Origin::Beyond(_) => r.edge_mm,
            _ => r.hole_clearance_mm,
        };
        let widest = r.hole_clearance_mm.max(r.edge_mm).max(if inside { DesignRules::INNER_TO_PAD_HOLE_MM } else { 0.0 });
        for c in &s.copper[layer.index()] {
            for h in grid.near(&c.bounds.grown(widest)).into_iter().map(|i| &s.holes[i]) {
                let must = around(h);
                if own(s, h, c) {
                    continue;
                }
                let Some(gap) = c.gap_to(&h.shape, must - EPS_MM) else { continue };
                if h.plated && too_close_already(s, h, c, layer) {
                    continue;
                }
                out.add(Fault {
                    code: if matches!(h.origin, Origin::Cutout(_) | Origin::Beyond(_)) { "F012" } else { "F011" },
                    rule: if matches!(h.origin, Origin::Cutout(_) | Origin::Beyond(_)) { "copper" } else { "hole" },
                    owners: vec![s.owner(c), s.hole_owner(h)],
                    text: match gap.mm < EPS_MM {
                        true => format!("{} is cut by {}", s.name(c), s.hole_name(h)),
                        false => format!("{} is {} mm from {}", s.name(c), short(gap.mm), s.hole_name(h)),
                    },
                    at: gap.at,
                    layer: Some(s.d.board.copper_name(layer)),
                    mm: Some((gap.mm, must)),
                    help: format!("move the copper {} mm away", short(must - gap.mm)),
                    subject: [s.subject(c), s.hole_subject(h)].concat(),
                });
            }
        }
    }
}

/// Whether the hole belongs to the net or to the pin of the copper.
fn own(s: &Scene, h: &Hole, c: &Copper) -> bool {
    let pin = |part: PartId, i: usize| s.d.pad_pin(part, &s.d.footprint(part).pads[i]);
    let same_pin = match (h.origin, c.what) {
        (Origin::Pad(p, i), What::Pad(q, k)) => (p, i) == (q, k) || (pin(p, i).is_some() && pin(p, i) == pin(q, k)),
        _ => false,
    };
    h.plated && (same_pin || (h.net.is_some() && h.net == c.net))
}

/// Whether the pad around a hole is too close to the copper itself, which is said
/// elsewhere.
fn too_close_already(s: &Scene, h: &Hole, c: &Copper, layer: nihilo_ir::Copper) -> bool {
    let around = s.copper[layer.index()].iter().find(|x| match (h.origin, x.what) {
        (Origin::Pad(p, i), What::Pad(q, k)) => (p, i) == (q, k),
        (Origin::Via(i), What::Via(k)) => i == k,
        _ => false,
    });
    around.is_some_and(|x| x.gap(c, s.d.board.rules.clearance_mm - EPS_MM).is_some())
}

/// Copper keeps away from the edge: the mill that cuts it wanders.
pub fn edge(s: &Scene, out: &mut Faults) {
    let (b, must) = (&s.d.board, s.d.board.rules.edge_mm);
    for layer in s.d.board.coppers() {
        for c in &s.copper[layer.index()] {
            let Some((is, at)) = shallowest(b, c.corners()).filter(|x| x.0 < must - EPS_MM) else { continue };
            out.add(Fault {
                code: "F012",
                rule: "copper",
                owners: vec![s.owner(c), Owner::Edge],
                text: match is < 0.0 {
                    true => format!("{} reaches {} mm beyond the edge of the board", s.name(c), short(-is)),
                    false => format!("{} is {} mm from the edge of the board", s.name(c), short(is)),
                },
                at,
                layer: Some(s.d.board.copper_name(layer)),
                mm: Some((is, must)),
                help: format!("move it {} mm inwards", short(must - is)),
                subject: s.subject(c),
            });
        }
    }
}

/// Unplated holes keep away from the edge as well, or it breaks out there. Plated holes have
/// copper around them that keeps more.
const WALL_MM: f64 = BoardSpec::HOLE_TO_EDGE_MM;

pub fn holes_at_the_edge(s: &Scene, out: &mut Faults) {
    let is_outside = |h: &&Hole| matches!(h.origin, Origin::Beyond(_));
    for h in s.holes.iter().filter(|h| !h.plated && !is_outside(h) && !beyond(s, h)) {
        let to_the_rest = |o: &Hole| shape_gap(&h.shape, &o.shape, WALL_MM).map(|g| (g.mm, g.at));
        let sides = shallowest(&s.d.board, h.shape.polygon(1e-5));
        let all = sides.into_iter().chain(s.holes.iter().filter(is_outside).filter_map(to_the_rest));
        let least = all.min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((is, at)) = least.filter(|x| x.0 < WALL_MM - EPS_MM) else { continue };
        out.add(Fault {
            code: "F012",
            rule: "hole",
            owners: vec![s.hole_owner(h), Owner::Edge],
            text: match is < EPS_MM {
                true => format!("{} breaks through the edge of the board", s.hole_name(h)),
                false => format!("{} is {} mm from the edge of the board", s.hole_name(h), short(is)),
            },
            at,
            layer: None,
            mm: Some((is, WALL_MM)),
            help: match (h.origin, short(WALL_MM - is)) {
                (Origin::Screw(_), by) => format!("move it {by} mm inwards with `screws .. inset`, or make `corner` smaller"),
                (Origin::Cutout(_), by) => format!("move the cut-out {by} mm inwards"),
                (_, by) => format!("move the part {by} mm inwards"),
            },
            subject: s.hole_subject(h),
        });
    }
}

/// Whether the hole is in a part that does not fit on the board, which is said elsewhere.
fn beyond(s: &Scene, h: &Hole) -> bool {
    let Origin::Pad(part, _) = h.origin else { return false };
    s.l.placement(part).is_some_and(|p| Footing::new(s.d, p).clash_with_board(s.d) == Some(Clash::Outline))
}

/// The point closest to the outside of the board. The outline is convex, so it is
/// one of the corners.
fn shallowest(b: &BoardSpec, corners: Vec<Point>) -> Option<(f64, Point)> {
    corners.into_iter().map(|p| (depth(b, p), p)).min_by(|a, b| a.0.total_cmp(&b.0))
}

/// Whether one of two holes is a via that the other one replaces.
fn spare(a: &Hole, b: &Hole) -> bool {
    let via = |h: &Hole| matches!(h.origin, Origin::Via(_));
    a.net.is_some() && a.net == b.net && (via(a) || via(b))
}

/// Walls between holes would break.
pub fn between_holes(s: &Scene, out: &mut Faults) {
    let must = s.d.board.rules.hole_to_hole_mm;
    let mut grid = Grid::new(CELL_MM);
    for (i, h) in s.holes.iter().enumerate() {
        for k in grid.near(&h.shape.bounds().grown(must)) {
            let other = &s.holes[k];
            // How far holes are from the edge is asked elsewhere.
            if [h, other].iter().any(|h| matches!(h.origin, Origin::Beyond(_))) {
                continue;
            }
            let Some(gap) = shape_gap(&other.shape, &h.shape, must - EPS_MM) else { continue };
            out.add(Fault {
                code: "F013",
                rule: "hole",
                owners: vec![s.hole_owner(other), s.hole_owner(h)],
                text: match gap.mm < EPS_MM {
                    true => format!("{} runs into {}", s.hole_name(other), s.hole_name(h)),
                    false => format!("{} is {} mm from {}", s.hole_name(other), short(gap.mm), s.hole_name(h)),
                },
                at: if gap.mm < EPS_MM { middle(&h.shape) } else { gap.at },
                layer: None,
                mm: Some((gap.mm, must)),
                help: match (spare(other, h), short(must - gap.mm)) {
                    (true, _) => "leave the via out: both holes are on the same net".into(),
                    (false, by) => format!("move one of them {by} mm away"),
                },
                subject: [s.hole_subject(other), s.hole_subject(h)].concat(),
            });
        }
        assert_eq!(grid.insert(h.shape.bounds()), i);
    }
}
