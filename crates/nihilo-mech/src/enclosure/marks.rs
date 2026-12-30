//! Words on the outside of the case and seats for magnets in it.

use super::{AIR_MM, Case, Reason, Trouble};
use crate::Solid;
use crate::device::{Block, Item, meets, show, tenth};
use crate::half::Half;
use crate::print::{DISC_MM, STEP_MM, WALL_MM, thin};
use nihilo_geom::exact::{self, Area, circle, polygon};
use nihilo_geom::{Point, Rect, Shape, font, grow};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{BesidePart, CaseText, EnclosureSpec, Face, Magnet, Placement, Polygon};

/// How deep words are cut: two layers, which the eye sees and the finger feels.
const DEEP_MM: f64 = 2.0 * STEP_MM;
/// Two passes of the nozzle leave this between them where nothing is printed.
const STROKE_MM: f64 = 0.8;
/// Between two strokes of a letter there are two sixths of its height, which have to be a wall and a stroke wide.
const LEAST_MM: f64 = 3.0 * (WALL_MM + STROKE_MM);
/// What is narrower than twice this between strokes is gone. The first that leaves something to print is taken.
const CLOSE_MM: [f64; 4] = [DISC_MM + 0.01, DISC_MM + 0.05, DISC_MM + 0.1, DISC_MM + 0.2];
/// How far the flat sides of a round end may be from it.
const ROUND_MM: f64 = 0.01;
/// Around a magnet and on it, for the glue.
const GLUE_MM: f64 = 0.1;

fn called(t: &CaseText) -> String {
    format!("the text \"{}\"", t.text)
}

/// What cannot be written, wherever it stands.
pub(super) fn troubles(s: &EnclosureSpec) -> Vec<Trouble> {
    let trouble = |message, help| Trouble { reason: Reason::Other, message, help };
    let mut out = Vec::new();
    for t in &s.texts {
        if t.size_mm < LEAST_MM - 1e-9 {
            let message = format!(
                "{} of {} mm runs together: a printer needs {STROKE_MM} mm for a stroke and as much beside it",
                called(t),
                t.size_mm
            );
            out.push(trouble(message, format!("write `size {}mm` or more behind it", tenth(LEAST_MM))));
        }
    }
    if let Some(t) = s.texts.first().filter(|_| s.wall_mm < WALL_MM + DEEP_MM - 1e-9) {
        let message = format!("{} is cut {DEEP_MM} mm deep, and a wall of {} mm gets too thin there", called(t), s.wall_mm);
        out.push(trouble(message, format!("write `wall {}mm` in `enclosure`", tenth(WALL_MM + DEEP_MM))));
    }
    out
}

impl Case<'_> {
    /// Last of all, so that nothing goes through them any more.
    pub(super) fn marks(&mut self) {
        for m in self.spec.magnets.clone() {
            self.magnet(&m);
        }
        for t in self.spec.texts.clone() {
            if t.beside.is_none() {
                self.text(&t);
            }
        }
        // Whoever says where something goes comes first.
        for t in self.spec.texts.clone() {
            if let Some(b) = t.beside
                && let Some(t) = self.placed_beside(&t, b)
            {
                self.text(&t);
            }
        }
    }

    /// The words where they are closest to what the part shows, and every letter of them closer to it than to what another one does.
    fn placed_beside(&mut self, t: &CaseText, b: BesidePart) -> Option<CaseText> {
        const STEP_MM: f64 = 0.5;
        /// Farther away nobody sees what they belong to. An estimate.
        const FAR_MM: f64 = 12.0;
        let path = &self.d.parts[b.part].path;
        let Some(item) = self.items.iter().find(|i| i.part == b.part) else {
            let message = format!("{} belongs to {path}, which is not on the board", called(t));
            self.refuse(Some(b.part), message, "write `at` and a place instead of `beside`".into());
            return None;
        };
        let shows = |i: &Item| {
            let all = i.body.openings.iter().map(|o| i.opening_centre(o)).collect::<Vec<_>>();
            if all.is_empty() { vec![(i.at.x_mm, i.at.y_mm)] } else { all }
        };
        let face = b.face.unwrap_or(item.at.face);
        let centre = shows(item)[0];
        let others: Vec<Point> =
            self.items.iter().filter(|i| i.part != b.part && !i.body.openings.is_empty() && i.at.face == face).flat_map(shows).collect();
        let r = Rect::around(font::strokes(&t.text).into_iter().flatten())?;
        let side = STROKE_MM / 2.0 + WALL_MM;
        let half = ((r.max.0 - r.min.0) * t.size_mm / 2.0 + side, (r.max.1 - r.min.1) * t.size_mm / 2.0 + side);
        let middle = ((r.min.0 + r.max.0) / 2.0 * t.size_mm, (r.min.1 + r.max.1) / 2.0 * t.size_mm);
        let frame = |x_mm: f64, y_mm: f64| Placement { part: b.part, x_mm, y_mm, rot_deg: t.rot_deg, face };
        let whole = self.whole(face);
        let gap = |a: Point, b: Point| (a.0 - b.0).hypot_(a.1 - b.1);
        let steps = (0..=(FAR_MM / STEP_MM) as u32).map(|k| f64::from(k) * STEP_MM);
        let ways = |by: f64| [(half.0 + by, 0.0), (-half.0 - by, 0.0), (0.0, half.1 + by), (0.0, -half.1 - by)];
        let place = steps.flat_map(ways).find_map(|q| {
            let c = frame(centre.0, centre.1).apply(q);
            let corners = [(-half.0, -half.1), (half.0, -half.1), (half.0, half.1), (-half.0, half.1)].map(|p| frame(c.0, c.1).apply(p));
            // The middles of the first and the last letter.
            let ends = [-1.0, 1.0].map(|s| frame(c.0, c.1).apply((s * (half.0 - half.1).max(0.0), 0.0)));
            let nearer = others.iter().all(|o| ends.iter().all(|p| gap(*o, *p) > gap(centre, *p)));
            (nearer && exact::subtract(&[ring(&corners)], &whole).is_empty()).then_some(c)
        });
        let Some(c) = place else {
            let message = format!("beside {path} there is no room for {} on the {}", called(t), self.half(face).solid.name);
            let help = "make it smaller with `size`, turn it with `rot`, write `on` and the other half of the case, or `at` and a place";
            self.refuse(Some(b.part), message, help.into());
            return None;
        };
        let origin = frame(c.0, c.1).apply((-middle.0, -middle.1));
        Some(CaseText { x_mm: origin.0, y_mm: origin.1, face, beside: None, ..t.clone() })
    }

    pub(super) fn half(&mut self, face: Face) -> &mut Half {
        if face == Face::Bottom { &mut self.base } else { &mut self.lid }
    }

    /// Where the plate is whole from its inside to its outside.
    pub(super) fn whole(&mut self, face: Face) -> Vec<Area> {
        let half = self.half(face);
        let (low, high) = half.span(half.inside, half.outside);
        let layers = half.solid.layers().iter().filter(|l| l.from < high - 1e-6 && l.to > low + 1e-6);
        layers.map(|l| l.area.clone()).reduce(|a, b| exact::intersect(&a, &b)).unwrap_or_default()
    }

    /// Where an area leaves what is whole.
    pub(super) fn leaves(&mut self, face: Face, area: &[Area]) -> Option<Point> {
        let whole = self.whole(face);
        let out = exact::subtract(area, &whole);
        let r = out.iter().max_by(|a, b| a.size().total_cmp(&b.size())).filter(|a| a.size() > 1e-4)?.bounds();
        Some(((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0))
    }

    fn text(&mut self, t: &CaseText) {
        let (name, plate) = (called(t), self.half(t.face).solid.name.clone());
        // It is laid on the case the way a part is on the board, so that it can be read from outside on either side.
        let frame = Placement { part: 0, x_mm: t.x_mm, y_mm: t.y_mm, rot_deg: t.rot_deg, face: t.face };
        let at = |p: &Point| frame.apply((p.0 * t.size_mm, p.1 * t.size_mm));
        let drawn = |width: f64| {
            let one = |(a, b): (Point, Point)| ring(&Shape::stroke(a, b, width).polygon(ROUND_MM));
            let lines = font::strokes(&t.text);
            let strokes = lines.iter().flat_map(|l| match l[..] {
                [dot] => vec![(at(&dot), at(&dot))],
                _ => l.windows(2).map(|w| (at(&w[0]), at(&w[1]))).collect(),
            });
            strokes.fold(Vec::new(), |all, s| exact::union(&all, &[one(s)]))
        };
        if let Some(at) = self.leaves(t.face, &drawn(STROKE_MM + 2.0 * WALL_MM)) {
            let message = format!("{name} runs into an opening, a screw, a magnet or the edge of the {plate} at {}", show(at));
            return self.refuse(None, message, "put it `at` another place, turn it with `rot`, or make it smaller with `size`".into());
        }
        let Some(cut) = filled(&drawn(STROKE_MM)) else {
            let message = format!("between the strokes of {name} the {plate} gets thinner than {WALL_MM} mm");
            return self.refuse(None, message, format!("make it larger: `size {}mm`", tenth(1.2 * t.size_mm)));
        };
        let half = self.half(t.face);
        half.cut(half.outside - DEEP_MM, half.outside, &cut);
    }

    /// It goes in from inside and pulls itself onto the skin that stays before it: nothing hangs in the printer, and
    /// it cannot come out.
    fn magnet(&mut self, m: &Magnet) {
        let radius = m.across_mm / 2.0 + GLUE_MM;
        let at = (m.x_mm, m.y_mm);
        let below = m.face == Face::Bottom;
        let (word, plate) = if below { ("below", "base") } else { ("above", "lid") };
        let name = format!("the magnet at {}", show(at));
        let help = "put it `at` another place, or take a smaller one";
        let around = [circle(at, radius + WALL_MM)];
        let half = self.half(m.face);
        let ground = half.outside - WALL_MM;
        let top = ground - m.thick_mm - GLUE_MM;
        let (low, high) = half.span(top - AIR_MM, half.inside);
        let clash = meets(&half.solid, &Block { plan: vec![circle(at, radius)], low, high });
        if let Some(there) = self.leaves(m.face, &around).or(clash) {
            let message = format!("{name} runs into an opening, a screw, a magnet or the edge of the {plate} at {}", show(there));
            return self.refuse(None, message, help.into());
        }
        let mut seat = Solid::new("seat", "");
        seat.add(low, high, &around);
        let hit = self.items.iter().find_map(|i| i.blocks(0.0).into_iter().find(|b| meets(&seat, b).is_some()).map(|b| (i.part, b)));
        let through = if below { AIR_MM - top } else { 0.0 };
        if hit.is_some() || through > 1e-9 {
            let d = self.d;
            let half = self.half(m.face);
            let reach = |b: &Block| half.height(b.low).max(half.height(b.high)) - (top - AIR_MM);
            let more = hit.as_ref().map_or(0.0, |(_, b)| reach(b)).max(through);
            let who = hit.as_ref().map_or("the board", |(part, _)| &d.parts[*part].path);
            let message = format!("{name} reaches {:.1} mm into the case, and {who} is in the way", half.inside - top);
            let room = if below { self.spec.below_mm } else { self.spec.above_mm };
            let help = format!("write `{word} {}mm` in `enclosure`, or {help}", tenth(room + more));
            return self.refuse(hit.map(|h| h.0), message, help);
        }
        let half = self.half(m.face);
        half.add(top, half.inside, &around);
        half.cut(top, ground, &[circle(at, radius)]);
    }
}

/// With what no nozzle gets into taken away too, such as the point between the legs of a V, and no more of it than has to be.
fn filled(strokes: &[Area]) -> Option<Vec<Area>> {
    let cut: Vec<Polygon> = strokes.iter().map(|a| a.polygon(ROUND_MM / 2.0)).collect();
    let r = Rect::around(cut.iter().flat_map(|p| p.outer.iter().copied()))?.grown(5.0);
    let around = vec![r.min, (r.max.0, r.min.1), r.max, (r.min.0, r.max.1)];
    let plate = [Polygon { outer: around, holes: Vec::new() }];
    let one = |p: &Polygon| exact::subtract(&[ring(&p.outer)], &p.holes.iter().map(|h| ring(h)).collect::<Vec<_>>());
    let closed = CLOSE_MM.iter().map(|by| grow(&grow(&cut, *by), -by)).find(|cut| thin(&nihilo_geom::subtract(&plate, cut)).is_none())?;
    Some(closed.iter().flat_map(one).collect())
}

/// Whichever way round its corners come.
fn ring(corners: &[Point]) -> Area {
    let next = corners.iter().cycle().skip(1);
    let twice: f64 = corners.iter().zip(next).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum();
    if twice < 0.0 { polygon(&corners.iter().rev().copied().collect::<Vec<_>>()) } else { polygon(corners) }
}
