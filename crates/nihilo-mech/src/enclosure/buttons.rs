//! Plungers: they carry the press of a finger down to a button that sits deep
//! under the lid.

use super::openings::Hole;
use super::{Case, Plunger, post};
use crate::Solid;
use crate::device::{self, spot, tenth};
use crate::half::Half;
use crate::print::{STEP_MM, WALL_MM};
use nihilo_geom::Point;
use nihilo_geom::exact::{self, Area, circle, polygon};
use nihilo_ir::OpeningKind;

/// A button this close to the outer face needs no plunger.
const NEAR_MM: f64 = 1.0;
/// How far a plunger stands out of the lid. In the floor it ends flush, so that
/// the device does not stand on its button.
const OUT_MM: f64 = 1.0;
/// How much thinner the shaft is than its hole.
const LOOSE_MM: f64 = 0.4;
/// Between plunger and button, and between collar and lid: a little play, so that
/// no error of the printer presses the button for good.
const REST_MM: f64 = 0.2;
const PLAY_MM: f64 = 0.1;
/// The collar keeps the plunger in: how far it reaches over the edge of the
/// hole, and how thick it is.
const COLLAR_MM: f64 = 1.0;
/// Way of the plunger until the button has given way, and more.
const TRAVEL_MM: f64 = 0.6;
/// Between the collar and what stands beside it.
const BESIDE_MM: f64 = 0.3;

/// What stands beside a button at the height of the collar.
struct Neighbour {
    who: String,
    /// Direction from the axis of the plunger, and distance.
    towards: Point,
    gap: f64,
}

/// A straight cut that keeps the collar off a neighbour: direction, and distance.
type Limit = (Point, f64);

impl Case<'_> {
    pub(super) fn plungers(&mut self, holes: &[Hole]) -> Vec<Plunger> {
        let sunken = |h: &&Hole| {
            let half = if h.below { &self.base } else { &self.lid };
            h.kind == OpeningKind::Button && half.outside - h.height > NEAR_MM
        };
        let sunken: Vec<&Hole> = holes.iter().filter(sunken).collect();
        let name = |h: &Hole| {
            let refdes = &self.d.parts[h.part].refdes;
            let mut own = holes.iter().filter(|o| o.part == h.part && o.kind == OpeningKind::Button);
            match own.position(|o| std::ptr::eq(o, h)) {
                Some(k) if k > 0 => format!("button-{refdes}-{}", k + 1),
                _ => format!("button-{refdes}"),
            }
        };
        let names: Vec<String> = sunken.iter().map(|h| name(h)).collect();
        sunken.iter().zip(&names).filter_map(|(h, name)| self.plunger(h, name, &sunken)).collect()
    }

    fn plunger(&mut self, h: &Hole, solid: &str, all: &[&Hole]) -> Option<Plunger> {
        let name = self.d.parts[h.part].path.clone();
        let half = if h.below { &self.base } else { &self.lid };
        let (inside, outside) = (half.inside, half.outside);
        let (shaft, collar) = ((h.size.0 - LOOSE_MM) / 2.0, h.size.0 / 2.0 + COLLAR_MM);
        if 2.0 * shaft < 2.0 * WALL_MM {
            let message = format!("the hole over the button {name} is too narrow for a plunger");
            self.refuse(Some(h.part), message, format!("open it at least {} mm wide", 2.0 * WALL_MM + LOOSE_MM));
            return None;
        }

        // Where lid and button are too close for the collar, a pocket takes it.
        let foot = h.height + REST_MM;
        let pocket = (foot + COLLAR_MM + PLAY_MM - inside).max(0.0);
        let deepest = self.spec.wall_mm - WALL_MM;
        if pocket > deepest + 1e-9 {
            let (word, value) = if h.below { ("below", self.spec.below_mm) } else { ("above", self.spec.above_mm) };
            let message = format!("there is no room for a plunger between the button {name} and the case");
            self.refuse(Some(h.part), message, format!("write `{word} {}mm` in `enclosure`", tenth(value + pocket - deepest)));
            return None;
        }
        let top = inside + pocket - PLAY_MM;
        // The collar grows out of the shaft in steps, so that it prints standing on
        // its lower end. With little height for them the shaft is wider instead.
        let steps = ((collar - shaft) / STEP_MM).round().min(((top - foot - COLLAR_MM) / STEP_MM + 1e-6).floor());
        let tip = collar - steps * STEP_MM;
        // Where they start right above the foot, what is left goes to the collar.
        let short = tip > shaft + 1e-9;
        let start = if short { foot + STEP_MM } else { top - COLLAR_MM - steps * STEP_MM };
        let widens = if short { foot } else { start };

        let beside = self.beside(h, all, widens);
        let limits = limits(&beside, collar, shaft);
        if limits.iter().any(|l| l.1 < shaft - 0.1 - 1e-9) || !holds(&limits, collar, h.size.0 / 2.0) {
            let close = beside.iter().min_by(|a, b| a.gap.total_cmp(&b.gap)).expect("there are four walls");
            let free = h.size.0 / 2.0 + COLLAR_MM / 2.0 + BESIDE_MM;
            let (who, by) = (&close.who, tenth(free - close.gap));
            let message = format!("beside {who} there is no room for the collar that keeps the plunger of {name} in");
            let help = format!("move {name} {by} mm away from {who}; with {free:.1} mm free all around its middle it fits");
            self.refuse(Some(h.part), message, help);
            return None;
        }
        let half = if h.below { &mut self.base } else { &mut self.lid };
        if pocket > 0.0 {
            // A little inside of the neighbour's face: it may be a post.
            let wide = limits.iter().map(|(u, d)| (*u, d + BESIDE_MM - 0.1)).collect::<Vec<_>>();
            half.cut(inside, inside + pocket, &trimmed(h.centre, collar + 2.0 * REST_MM, &wide));
        }
        let end = if h.below { outside } else { outside + OUT_MM };
        let mut p = Half { solid: Solid::new(solid, &self.spec.color), ..*half };
        p.add(foot, top, &trimmed(h.centre, tip, &limits));
        for k in 1..=steps as usize {
            let from = start + (k - 1) as f64 * STEP_MM;
            p.add(from, top, &trimmed(h.centre, tip + k as f64 * STEP_MM, &limits));
        }
        p.add(foot, end, &[circle(h.centre, shaft)]);
        // It stands on the end that touches the button.
        let bed = if h.below { crate::print::Bed::Highest } else { crate::print::Bed::Lowest };
        Some(Plunger { solid: p.solid, part: h.part, bed })
    }

    /// What the wide part of a plunger, from the height `widens` on, would run into.
    fn beside(&self, h: &Hole, all: &[&Hole], widens: f64) -> Vec<Neighbour> {
        let half = if h.below { &self.base } else { &self.lid };
        let c = h.centre;
        let neighbour = |who: &str, q: Point, closer: f64| {
            let gap = (q.0 - c.0).hypot(q.1 - c.1);
            let l = gap.max(1e-9);
            Neighbour { who: who.into(), towards: ((q.0 - c.0) / l, (q.1 - c.1) / l), gap: gap - closer }
        };
        let mut out = Vec::new();
        for i in self.items.iter().filter(|i| i.part != h.part) {
            for b in i.blocks(0.0) {
                let reaches = if h.below { half.face - b.low } else { b.high - half.face };
                if reaches + BESIDE_MM > widens - TRAVEL_MM {
                    out.extend(b.plan.iter().map(|a| neighbour(i.path(), device::nearest(a, c), 0.0)));
                }
            }
        }
        // Around the head of a screw there may be a ring on the floor.
        let ring = h.below && self.well.top > self.base.z(self.base.inside) + 1e-9;
        for s in &self.d.board.holes {
            let r = post(s).bounds();
            let post = (r.max.0 - r.min.0) / 2.0;
            out.push(neighbour("the screw", spot(s), if ring { post.max(self.well.radius) } else { post }));
        }
        let (b, g) = (&self.d.board, self.spec.gap_mm);
        let walls = [(-g, c.1), (b.width_mm + g, c.1), (c.0, -g), (c.0, b.height_mm + g)];
        out.extend(walls.map(|q| neighbour("the wall", q, 0.0)));
        for o in all.iter().filter(|o| !std::ptr::eq(**o, h) && o.below == h.below) {
            // Two plungers share the room between them.
            let gap = (o.centre.0 - c.0).hypot(o.centre.1 - c.1);
            out.push(neighbour(&self.d.parts[o.part].path, o.centre, gap / 2.0 - BESIDE_MM / 2.0));
        }
        out
    }
}

/// The cuts that a collar needs. The shaft itself may come a little closer to its
/// neighbours: the hole guides it.
fn limits(beside: &[Neighbour], collar: f64, shaft: f64) -> Vec<Limit> {
    let eased = |d: f64| if d > shaft - 0.1 - 1e-9 { d.max(shaft) } else { d };
    beside.iter().map(|n| (n.towards, n.gap - BESIDE_MM)).filter(|l| l.1 < collar).map(|(u, d)| (u, eased(d))).collect()
}

/// A disc without what lies beyond the limits.
fn trimmed(centre: Point, radius: f64, limits: &[Limit]) -> Vec<Area> {
    let beyond = |((x, y), d): &Limit| {
        let far = 2.0 * radius;
        let at = |out: f64, along: f64| (centre.0 + x * out - y * along, centre.1 + y * out + x * along);
        polygon(&[at(*d, -far), at(d + far, -far), at(d + far, far), at(*d, far)])
    };
    let cuts: Vec<Area> = limits.iter().filter(|l| l.1 < radius).map(beyond).collect();
    exact::subtract(&[circle(centre, radius)], &cuts)
}

/// Whether what is left of a collar reaches over the edge of the hole on opposite
/// sides, so that the plunger cannot tilt out of it.
fn holds(limits: &[Limit], collar: f64, hole: f64) -> bool {
    const PARTS: i32 = 72;
    let reaches = |k: i32| {
        let (s, c) = (f64::from(k) * 360.0 / f64::from(PARTS)).to_radians().sin_cos();
        let to = |((x, y), d): &Limit| if x * c + y * s > 1e-9 { d / (x * c + y * s) } else { f64::INFINITY };
        limits.iter().map(to).fold(collar, f64::min) >= hole + COLLAR_MM / 2.0
    };
    // Within every half turn, with a little to spare, something has to hold.
    let half = PARTS / 2 - 2;
    (0..PARTS).all(|start| (start..start + half).any(reaches))
}
