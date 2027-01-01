//! What a case stands on: seats for feet of rubber in the floor, or a foot with a slot for a case that stands on one of its sides.

use super::{Case, Complaint, Reason, Trouble};
use crate::Solid;
use crate::device::{self, tenth};
use crate::print::{BRIDGE_MM, STEP_MM, WALL_MM};
use nihilo_geom::Point;
use nihilo_geom::exact::{self, Area, circle, rounded_rect};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Design, EnclosureSpec, Face, Feet, Side, StandSize};

/// Around a foot in its seat.
const LOOSE_MM: f64 = 0.1;
/// How deep the slot is, the first that leaves half of its walls whole beside the openings of the case. Less than the last holds nothing. An
/// estimate.
const DEEP_MM: [f64; 4] = [8.0, 7.0, 6.0, 5.0];
/// Left free around an opening of the case.
const FREE_MM: f64 = 1.0;
/// A shorter piece of a wall of the slot breaks off. An estimate.
const SHORT_MM: f64 = 6.0;
/// The upper corners of the walls of the slot.
const CORNER_MM: f64 = 3.0;
/// The edges of the plate to the front and to the back go down this far in steps of a layer.
const BEVEL_MM: f64 = 1.6;

pub(super) const SIDES: [Side; 4] = [Side::Bottom, Side::Top, Side::Left, Side::Right];

pub(super) fn word(side: Side) -> &'static str {
    match side {
        Side::Left => "left",
        Side::Right => "right",
        Side::Top => "top",
        Side::Bottom => "bottom",
    }
}

/// What cannot be, wherever the parts lie.
pub(super) fn troubles(d: &Design, s: &EnclosureSpec) -> Vec<Trouble> {
    let mut out = Vec::new();
    let mut trouble = |message: String, help: String| out.push(Trouble { reason: Reason::Other, message, help });
    if let Some(f) = &s.feet {
        // The ceiling of a seat is printed over nothing.
        let widest = BRIDGE_MM - 2.0 * LOOSE_MM - 0.3;
        if !(4.0..=widest).contains(&f.across_mm) {
            let message = format!("a foot of {} mm has no seat that a printer makes", f.across_mm);
            trouble(message, format!("take feet between 4 mm and {widest} mm across, such as `feet 8mm x 2mm`"));
        }
        if f.thick_mm < 2.0 * Feet::SEAT_MM {
            let message = format!("feet {} mm thick hardly come out of their seats of {} mm", f.thick_mm, Feet::SEAT_MM);
            trouble(message, "take thicker ones, such as `feet 8mm x 2mm`".into());
        }
        if s.wall_mm < WALL_MM + Feet::SEAT_MM - 1e-9 {
            let message =
                format!("the seats of the feet are {} mm deep, and a floor of {} mm gets too thin there", Feet::SEAT_MM, s.wall_mm);
            trouble(message, format!("write `wall {}mm` in `enclosure`", tenth(WALL_MM + Feet::SEAT_MM)));
        }
    }
    if let Some(side) = s.stands_on {
        let on = word(side);
        if s.feet.is_some() {
            trouble(
                format!("a case that stands on its {on} side does not lie on `feet`"),
                "leave out one of the two; for a case that stands, stick the rubber below its foot".into(),
            );
        }
        if s.ears.is_some() {
            trouble(
                format!("a case with `ears` is screwed to something and does not stand on its {on} side"),
                "leave out one of the two".into(),
            );
        }
        let high = d.outer_mm().map_or(0.0, |o| if matches!(side, Side::Left | Side::Right) { o.0 } else { o.1 });
        if high < 3.0 * DEEP_MM[3] {
            trouble(
                format!("the case is {high:.1} mm high on its {on} side and sinks into its foot"),
                "let it lie, or stand on a shorter side".into(),
            );
        }
    }
    out
}

impl Case<'_> {
    /// Four seats, one in each corner of the floor, as far out as screws, openings and words let them be.
    pub(super) fn feet(&mut self) {
        let Some(f) = self.spec.feet else { return };
        let radius = f.across_mm / 2.0 + LOOSE_MM;
        let whole = self.whole(Face::Bottom);
        let (w, h) = (self.d.board.width_mm, self.d.board.height_mm);
        let around = self.spec.gap_mm + self.spec.wall_mm;
        let room = (w / 2.0 + around, h / 2.0 + around);
        let first = radius + WALL_MM;
        let steps = |to: f64| (0..).map(move |k| first + f64::from(k) * 0.5).take_while(move |v| *v <= to - first);
        let mut places: Vec<Point> = steps(room.0).flat_map(|x| steps(room.1).map(move |y| (x, y))).collect();
        places.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)).then((a.0 - a.1).abs().total_cmp(&(b.0 - b.1).abs())));
        let spot = |corner: usize, p: Point| {
            let x = if corner.is_multiple_of(2) { p.0 - around } else { w + around - p.0 };
            let y = if corner / 2 == 0 { p.1 - around } else { h + around - p.1 };
            (x, y)
        };
        let fits = |corner: usize, p: Point| exact::subtract(&[circle(spot(corner, p), first)], &whole).is_empty();
        // Alike in all corners if that can be.
        let all = places.iter().find(|p| (0..4).all(|c| fits(c, **p))).map(|p| (0..4).map(|c| spot(c, *p)).collect::<Vec<_>>());
        let each = || (0..4).map(|c| places.iter().find(|p| fits(c, **p)).map(|p| spot(c, *p))).collect::<Option<Vec<_>>>();
        let Some(seats) = all.or_else(each) else {
            let message = format!("below the case there is no room for four feet of {} mm", f.across_mm);
            let help = "take smaller ones, such as `feet 5mm x 1.5mm`, or move away what looks out through the floor";
            return self.refuse(None, message, help.into());
        };
        let half = &mut self.base;
        for at in seats {
            half.cut(half.outside - Feet::SEAT_MM, half.outside, &[circle(at, radius)]);
        }
    }

    /// The foot of a case that stands on one of its sides, in the place it has below it.
    pub(super) fn stand(&mut self) -> Option<Solid> {
        let (size, side) = (self.d.stand()?, self.spec.stands_on?);
        if let Some((part, message, _)) = self.looks_out_of(side) {
            let free: Vec<String> =
                SIDES.into_iter().filter(|s| self.looks_out_of(*s).is_none()).map(|s| format!("`stands on {}`", word(s))).collect();
            let help = match &free[..] {
                [] => "something looks out of every side: put it at another edge, or let the case lie".into(),
                some => format!("nothing is in the way of {}; or put it at another edge", some.join(" or ")),
            };
            self.refuse(part, message, help);
            return None;
        }
        let wall = self.spec.gap_mm + self.spec.wall_mm;
        let along = (-wall, self.length_of(side) + wall);
        let (low, high) = (self.base.z(self.base.outside), self.lid.z(self.lid.outside));
        // What each half has open there: from where to where along the side, and how far in it begins.
        let open = [Face::Bottom, Face::Top].map(|face| self.open_at(face, side));
        let cuts = |deep: f64| {
            open.each_ref().map(|all| {
                let near = all.iter().filter(|o| o.1 < deep + FREE_MM).map(|o| ((o.0.0 - FREE_MM, o.0.1 + FREE_MM), o.1 - FREE_MM));
                joined(near.collect(), along)
            })
        };
        let left = |cut: &[((f64, f64), f64)]| along.1 - along.0 - cut.iter().map(|c| c.0.1.min(along.1) - c.0.0.max(along.0)).sum::<f64>();
        let half = (along.1 - along.0) / 2.0;
        let Some((deep, cut)) = DEEP_MM.iter().map(|deep| (*deep, cuts(*deep))).find(|c| c.1.iter().all(|c| left(c) >= half)) else {
            let message =
                format!("the case has so many openings along its {} side that its foot would hide them or hold nothing", word(side));
            self.refuse(None, message, "write `stands on` and another side, or move what looks out there further in".into());
            return None;
        };
        let mut s = Solid::new("stand", &self.spec.color);
        let middle = (low + high) / 2.0;
        let plate = |lower: f64| device::patch(self.d, side, along, (wall + lower, wall + size.plate_mm));
        s.add(middle - size.half_mm, middle + size.half_mm, &[plate(0.0)]);
        for k in 0..(BEVEL_MM / STEP_MM).round() as usize {
            let (out, down) = (size.half_mm - k as f64 * STEP_MM, BEVEL_MM - k as f64 * STEP_MM);
            let edge = exact::subtract(&[plate(0.0)], &[plate(down)]);
            s.cut(middle - out, middle - out + STEP_MM, &edge);
            s.cut(middle + out - STEP_MM, middle + out, &edge);
        }
        let r = device::patch(self.d, side, along, (wall - deep, wall + size.plate_mm)).bounds();
        let upright =
            exact::intersect(&[rounded_rect(r.min, r.max, CORNER_MM)], &[device::patch(self.d, side, along, (wall - deep, wall))]);
        let walls = cut.map(|cut| {
            let notch = |(at, begins): &((f64, f64), f64)| {
                // What would be left below is too low to be a wall.
                let from = if *begins < 2.0 * WALL_MM { 0.0 } else { *begins };
                device::patch(self.d, side, *at, (wall - deep - 1.0, wall - from))
            };
            exact::subtract(&upright, &cut.iter().map(notch).collect::<Vec<_>>())
        });
        let (from, to) = (StandSize::AIR_MM, StandSize::AIR_MM + StandSize::LIP_MM);
        s.add(low - to, low - from, &walls[0]);
        s.add(high + from, high + to, &walls[1]);
        Some(s)
    }

    /// What of the lid or the base is open near a side: from where to where along it, and how far in from the outside it begins. The heads of
    /// the screws may be hidden.
    fn open_at(&mut self, face: Face, side: Side) -> Vec<((f64, f64), f64)> {
        let whole = self.whole(face);
        // The edge that was taken off is no opening.
        let gone = exact::subtract(&[self.outline(3.0 * STEP_MM)], &whole);
        let wall = self.spec.gap_mm + self.spec.wall_mm;
        let b = &self.d.board;
        let one = |a: &Area| {
            let r = a.bounds();
            let middle = ((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0);
            if b.holes.iter().any(|h| (h.x_mm - middle.0).hypot_(h.y_mm - middle.1) < 0.1) {
                return None;
            }
            Some(match side {
                Side::Left => ((r.min.1, r.max.1), r.min.0 + wall),
                Side::Right => ((r.min.1, r.max.1), b.width_mm + wall - r.max.0),
                Side::Bottom => ((r.min.0, r.max.0), r.min.1 + wall),
                Side::Top => ((r.min.0, r.max.0), b.height_mm + wall - r.max.1),
            })
        };
        gone.iter().filter_map(one).collect()
    }

    /// Whether the wall on a side is open, and for what.
    fn looks_out_of(&self, side: Side) -> Option<Complaint> {
        let wall = self.spec.gap_mm + self.spec.wall_mm;
        let strip = device::patch(self.d, side, (0.0, self.length_of(side)), (self.spec.gap_mm, wall));
        let strip = exact::intersect(&self.ring, &[strip]);
        let gone = [&self.base, &self.lid].into_iter().find_map(|half| {
            let (low, high) = half.span(half.height(0.0), half.inside);
            let layers = half.solid.layers().iter().filter(|l| l.from < high - 1e-6 && l.to > low + 1e-6);
            layers.flat_map(|l| exact::subtract(&strip, &l.area)).find(|a| a.size() > 1e-3)
        });
        let r = gone?.bounds();
        let at = ((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0);
        let part = self.ways.iter().find(|w| w.side == side).map(|w| w.part).or_else(|| self.nearest(at));
        let who = part.map_or("something", |p| &self.d.parts[p].path);
        Some((part, format!("{who} looks out of the {} side, on which the case stands", word(side)), String::new()))
    }
}

/// Those that leave no more than a stump between them are one, and what is left at the ends goes too.
fn joined(mut all: Vec<((f64, f64), f64)>, along: (f64, f64)) -> Vec<((f64, f64), f64)> {
    all.sort_by(|a, b| a.0.0.total_cmp(&b.0.0));
    let mut out: Vec<((f64, f64), f64)> = Vec::new();
    for (mut at, begins) in all {
        if at.0 - along.0 < SHORT_MM {
            at.0 = along.0 - 1.0;
        }
        if along.1 - at.1 < SHORT_MM {
            at.1 = along.1 + 1.0;
        }
        match out.last_mut() {
            Some(last) if at.0 - last.0.1 < SHORT_MM => *last = ((last.0.0, last.0.1.max(at.1)), last.1.min(begins)),
            _ => out.push((at, begins)),
        }
    }
    out
}
