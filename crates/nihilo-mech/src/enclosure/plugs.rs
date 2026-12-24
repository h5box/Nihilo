//! What goes through the side walls.

use super::{AIR_MM, Case};
use crate::device::{self, Way, show, spot, tenth};
use crate::print::WALL_MM;
use nihilo_geom::Rect;
use nihilo_geom::exact::{self, Area, circle};
use nihilo_ir::{OpeningKind, Side};

/// Deeper in the wall than this, no hand gets the plug out again.
const DEEPEST_MM: f64 = 8.0;
/// A plug stops a little before the mouth of the socket.
const SHORT_MM: f64 = 0.1;
/// So much of an opening may be given up to keep the lid thick enough above it.
const TRIM_MM: f64 = 0.1;

/// What is cut out of a wall, open to the rim.
#[derive(Clone, Copy)]
struct Notch {
    side: Side,
    along: (f64, f64),
    /// From and to, counted outwards from the edge of the board.
    out: (f64, f64),
    z: (f64, f64),
}

impl Case<'_> {
    /// Notches in both halves: open to the rim, so that a socket that stands out
    /// over the edge goes in from above and nothing hangs in the air in printing.
    pub(super) fn plugs(&mut self) {
        let mut ways = Vec::new();
        for i in 0..self.items.len() {
            let item = self.items[i];
            for o in item.body.openings.iter().filter(|o| o.kind == OpeningKind::Plug) {
                if item.plug_direction(o).is_none() {
                    continue;
                }
                let Some(way) = item.way(o) else {
                    let message = format!("the plug of {} would come through the wall at a slant", item.path());
                    self.refuse(Some(item.part), message, "turn it so that it faces an edge of the board".into());
                    continue;
                };
                ways.extend(self.checked(way));
            }
        }
        self.check_neighbours(&ways);
        let through = |w: &Way| Notch { side: w.side, along: w.along, out: (w.mouth.min(0.0), f64::INFINITY), z: w.z };
        let mut notches: Vec<Notch> = ways.iter().map(through).collect();
        notches.extend(self.pockets());
        // What little would stand between two of them goes as well.
        let webs = notches.iter().flat_map(|a| notches.iter().map(move |b| (a, b))).filter(|(a, b)| a.side == b.side);
        let webs = webs.filter_map(|(a, b)| {
            let (web, z) = ((a.along.1, b.along.0), (a.z.0.max(b.z.0), a.z.1.min(b.z.1)));
            let thin = web.1 > web.0 && web.1 - web.0 < WALL_MM && z.0 < z.1;
            thin.then(|| Notch { along: (web.0 - 0.1, web.1 + 0.1), out: (0.0, a.out.1.min(b.out.1)), z, ..*a })
        });
        let webs: Vec<Notch> = webs.collect();
        notches.iter().chain(&webs).for_each(|n| self.cut_wall(n));
    }

    /// Two cables have to be plugged in at the same time: their openings include the
    /// grips, so these must not share any room.
    fn check_neighbours(&mut self, ways: &[Way]) {
        for (k, b) in ways.iter().enumerate() {
            let shared = |p: (f64, f64), q: (f64, f64)| p.1.min(q.1) - p.0.max(q.0);
            let meets = |a: &&Way| a.part != b.part && a.side == b.side && shared(a.z, b.z) > 1e-9 && shared(a.along, b.along) > 1e-9;
            for a in ways[..k].iter().filter(meets) {
                let [first, second] = [a, b].map(|w| self.d.parts[w.part].path.clone());
                let middle = |w: &Way| (w.along.0 + w.along.1) / 2.0;
                let needed = (a.along.1 - a.along.0 + b.along.1 - b.along.0) / 2.0;
                let by = tenth(needed - (middle(a) - middle(b)).abs());
                let message = format!("the plugs of {first} and {second} do not fit side by side");
                self.refuse(Some(b.part), message, format!("move {second} {by} mm away from {first} along the edge"));
            }
        }
    }

    fn length_of(&self, side: Side) -> f64 {
        match side {
            Side::Left | Side::Right => self.d.board.height_mm,
            Side::Top | Side::Bottom => self.d.board.width_mm,
        }
    }

    pub(super) fn patch(&self, side: Side, along: (f64, f64), out: (f64, f64)) -> Area {
        device::patch(self.d, side, along, (out.0, out.1.min(self.spec.gap_mm + self.spec.wall_mm + 1.0)))
    }

    /// Opens both halves from the rim to the heights of the notch.
    fn cut_wall(&mut self, n: &Notch) {
        let patch = [self.patch(n.side, n.along, n.out)];
        if n.z.1 > 0.0 {
            self.lid.solid.cut(0.0, n.z.1, &patch);
        }
        if n.z.0 < 0.0 {
            self.base.solid.cut(n.z.0, 0.0, &patch);
        }
    }

    /// The way, a little lower if need be, or the reason why there is none.
    fn checked(&mut self, mut w: Way) -> Option<Way> {
        let (s, name) = (self.spec, self.d.parts[w.part].path.clone());
        let about = Some(w.part);
        let thick = self.d.board.thickness_mm;
        let side = format!("{:?}", w.side).to_lowercase();
        let deep = s.gap_mm + s.wall_mm - w.mouth;
        if w.mouth < -SHORT_MM && w.z.0 < 0.0 && w.z.1 > -thick {
            let message = format!("the plug of {name} would hit the board: the socket ends {:.1} mm behind the edge", -w.mouth);
            self.refuse(about, message, format!("move {name} {} mm outwards, best with `place {name} edge {side}`", tenth(-w.mouth)));
            return None;
        }
        if deep > DEEPEST_MM {
            let message = format!("{name} sits {deep:.1} mm deep in the case, too deep for a plug");
            let help = format!("move {name} {} mm outwards, or make `gap` and `wall` smaller", tenth(deep - DEEPEST_MM));
            self.refuse(about, message, help);
            return None;
        }
        let out = s.gap_mm + s.wall_mm;
        let over = (WALL_MM - out - w.along.0).max(w.along.1 - self.length_of(w.side) - out + WALL_MM);
        if over > 1e-9 {
            let message = format!("the opening for the plug of {name} would break the corner of the case");
            self.refuse(about, message, format!("move {name} {} mm away from the corner", tenth(over)));
            return None;
        }
        let patch = [self.patch(w.side, w.along, (w.mouth.min(0.0), f64::INFINITY))];
        for h in self.d.board.holes.clone() {
            let post = h.keepout_mm / 2.0;
            let r = if w.z.0 < self.well.top { self.well.radius.max(post) } else { post };
            if !exact::intersect(&patch, &[circle(spot(&h), r)]).is_empty() {
                let (at, _) = device::local(self.d, w.side, spot(&h));
                let middle = (w.along.0 + w.along.1) / 2.0;
                let by = tenth((w.along.1 - w.along.0) / 2.0 + r - (at - middle).abs());
                let message = format!("the opening for the plug of {name} would cut through the screw post at {}", show(spot(&h)));
                self.refuse(about, message, format!("move {name} {by} mm along the edge, or the screw"));
                return None;
            }
        }
        let other = self.items.iter().filter(|i| i.part != w.part).find(|i| {
            let mut blocks = i.blocks(AIR_MM).into_iter().filter(|b| b.low < w.z.1 && b.high > w.z.0);
            blocks.any(|b| !exact::intersect(&patch, &b.plan).is_empty())
        });
        if let Some(other) = other {
            let (part, message) = (other.part, format!("{} stands in the way of the plug of {name}", other.path()));
            let help = format!("move {} out of its way", other.path());
            self.refuse(Some(part), message, help);
            return None;
        }
        // Enough of floor and lid has to stay behind the opening.
        let highest = self.lid.outside - WALL_MM;
        let lowest = self.base.z(self.base.outside) + WALL_MM;
        for (excess, word, value) in [(w.z.1 - highest, "above", s.above_mm), (lowest - w.z.0, "below", s.below_mm)] {
            if excess > TRIM_MM {
                let message = format!("the opening for the plug of {name} reaches {excess:.1} mm too far for the case");
                self.refuse(about, message, format!("write `{word} {}mm` in `enclosure`", tenth(value + excess)));
                return None;
            }
        }
        w.z = (w.z.0.max(lowest), w.z.1.min(highest));
        Some(w)
    }

    /// Room in the wall for what stands out over the edge. Where little of the wall
    /// would be left it looks out through it.
    fn pockets(&self) -> Vec<Notch> {
        let (gap, wall) = (self.spec.gap_mm, self.spec.wall_mm);
        let mut out = Vec::new();
        for b in self.items.iter().flat_map(|i| i.blocks(AIR_MM)) {
            let Some(r) = Rect::around(b.plan.iter().map(Area::bounds).flat_map(|r| [r.min, r.max])) else { continue };
            for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
                let (p, q) = (device::local(self.d, side, r.min), device::local(self.d, side, r.max));
                let far = p.1.max(q.1);
                if far > gap && !exact::intersect(&b.plan, &self.ring).is_empty() {
                    let far = if gap + wall - far < WALL_MM { f64::INFINITY } else { far };
                    let z = (b.low.max(self.base.z(self.base.inside)), b.high.min(self.lid.inside));
                    out.push(Notch { side, along: (p.0.min(q.0), p.0.max(q.0)), out: (0.0, far), z });
                }
            }
        }
        out
    }
}
