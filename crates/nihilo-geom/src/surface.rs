//! What lies on top of the copper: openings in the solder mask, solder paste,
//! silkscreen. Factory files, rule check, KiCad export and viewer show the same.

use crate::copper::Origin;
use crate::{Point, Shape, font, place};
use nihilo_ir::*;

/// How much larger than an unplated hole the opening around it is, on each side.
const HOLE_MARGIN_MM: f64 = 0.1;
/// Between ink and an opening of the mask, and between ink and the outline.
pub const INK_GAP_MM: f64 = 0.15;
/// What is left of a line that was cut is worth printing from this length on.
const CRUMB_MM: f64 = 0.2;

/// An opening of the solder mask, or an area with paste.
#[derive(Clone, Debug, PartialEq)]
pub struct Opening {
    pub shape: Shape,
    pub origin: Origin,
}

/// Openings of the solder mask on one side. Vias stay covered; those of a pad open into it
/// and are covered on the other side.
pub fn openings(d: &Design, l: &Layout, face: Face) -> Vec<Opening> {
    let mut out = Vec::new();
    for p in &l.placements {
        for (i, pad) in d.footprint(p.part).pads.iter().enumerate().filter(|(_, pad)| pad.kind != PadKind::Via) {
            let shape = if p.pad_faces(pad).contains(&face) {
                Some(place::pad(p, pad).grown(d.board.rules.mask_margin_mm))
            } else {
                place::hole(p, pad).map(|h| h.grown(HOLE_MARGIN_MM))
            };
            out.extend(shape.map(|shape| Opening { shape, origin: Origin::Pad(p.part, i) }));
        }
    }
    for (i, s) in l.spots.iter().enumerate().filter(|(_, s)| s.face == face) {
        let shape = Shape::disc((s.x_mm, s.y_mm), s.diameter_mm).grown(d.board.rules.mask_margin_mm);
        out.push(Opening { shape, origin: Origin::Spot(i) });
    }
    for (i, h) in d.board.holes.iter().enumerate() {
        let shape = Shape::disc((h.x_mm, h.y_mm), h.drill_mm + 2.0 * HOLE_MARGIN_MM);
        out.push(Opening { shape, origin: Origin::Screw(i) });
    }
    for (i, c) in d.board.cutouts.iter().enumerate() {
        out.push(Opening { shape: place::cutout(c).grown(HOLE_MARGIN_MM), origin: Origin::Cutout(i) });
    }
    out
}

/// Where nothing can be printed on one side: at the openings of the mask, and where an outline
/// leaves no board within the rectangle around it.
pub fn unprintable(d: &Design, l: &Layout, face: Face) -> Vec<Opening> {
    let beyond = crate::edge::missing(&d.board).into_iter().enumerate().map(|(i, shape)| Opening { shape, origin: Origin::Beyond(i) });
    openings(d, l, face).into_iter().chain(beyond).collect()
}

/// Solder paste on one side.
pub fn paste(d: &Design, l: &Layout, face: Face) -> Vec<Opening> {
    let mut out = Vec::new();
    for p in l.placements.iter().filter(|p| p.face == face) {
        let fp = d.footprint(p.part);
        for (i, pad) in fp.pads.iter().enumerate().filter(|(_, pad)| pad.paste) {
            out.push(Opening { shape: place::pad(p, pad), origin: Origin::Pad(p.part, i) });
        }
        out.extend(
            fp.windows.iter().enumerate().map(|(i, w)| Opening { shape: place::rect(p, &w.area), origin: Origin::Window(p.part, i) }),
        );
    }
    out
}

/// What a piece of silkscreen belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// A line of the footprint, by index.
    Line(PartId, usize),
    /// The dot beside pin 1.
    Pin1(PartId),
    /// Index in [`Layout::texts`].
    Text(usize),
}

/// A line of ink with round ends; a dot begins and ends at the same point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    pub from: Point,
    pub to: Point,
    pub width_mm: f64,
    pub mark: Mark,
}

impl Ink {
    pub fn shape(&self) -> Shape {
        Shape::stroke(self.from, self.to, self.width_mm)
    }
}

/// The silkscreen of one side as footprints and texts describe it.
pub fn ink(d: &Design, l: &Layout, face: Face) -> Vec<Ink> {
    let mut out = Vec::new();
    for p in l.placements.iter().filter(|p| p.face == face) {
        let fp = d.footprint(p.part);
        for (i, s) in fp.silk.iter().enumerate() {
            out.push(Ink { from: p.apply(s.from), to: p.apply(s.to), width_mm: s.width_mm, mark: Mark::Line(p.part, i) });
        }
        if let Some((dot, _)) = dot_on_board(d, l, p) {
            out.push(Ink { from: dot, to: dot, width_mm: PIN1_DOT_MM, mark: Mark::Pin1(p.part) });
        }
    }
    for (i, t) in l.texts.iter().enumerate().filter(|(_, t)| t.face == face) {
        out.extend(letters(t, &d.board.rules).into_iter().map(|(from, to)| Ink {
            from,
            to,
            width_mm: d.board.rules.silk_width_mm,
            mark: Mark::Text(i),
        }));
    }
    out
}

/// The parts whose dot beside pin 1 lies over the hole of a via, as it finds no better place.
pub fn dots_over_vias(d: &Design, l: &Layout) -> Vec<PartId> {
    l.placements.iter().filter(|p| dot_on_board(d, l, p).is_some_and(|(_, clear)| !clear)).map(|p| p.part).collect()
}

/// The middle of the dot beside pin 1 on the board, and whether it keeps off the holes of vias: the mask over
/// them has dents, where ink breaks. It goes as far aside as it has to and as pin 1 is still what it stands at.
fn dot_on_board(d: &Design, l: &Layout, p: &Placement) -> Option<(Point, bool)> {
    const STEP_MM: f64 = 0.05;
    /// Ink and holes are not made in one step. An estimate: no document names a distance.
    const AIR_MM: f64 = 0.1;
    /// So many steps to each side.
    const REACH: i32 = 16;
    let was = p.apply(pin1_dot(d, p.part)?);
    let off_holes = |at: Point| {
        l.vias.iter().all(|v| crate::length((v.x_mm - at.0, v.y_mm - at.1)) >= (v.drill_mm + PIN1_DOT_MM) / 2.0 + AIR_MM - 1e-9)
    };
    if off_holes(was) {
        return Some((was, true));
    }
    let far = REACH as f64 * STEP_MM + INK_GAP_MM + PIN1_DOT_MM;
    let around = Shape::disc(was, 2.0 * far).bounds();
    let mut open = unprintable(d, l, p.face);
    open.retain(|o| o.shape.bounds().touches(&around));
    let inside = place::outline(&d.board, INK_GAP_MM + PIN1_DOT_MM / 2.0);
    // Bodies and lines may be as close as they were, but not closer.
    let on_face = || l.placements.iter().filter(|q| q.face == p.face);
    let bodies = on_face().filter_map(|q| place::needs(d, q.part).body.map(|(plan, ..)| place::rect(q, &plan)));
    let lines = on_face().flat_map(|q| {
        d.footprint(q.part).silk.iter().map(|s| Shape::stroke(q.apply(s.from), q.apply(s.to), s.width_mm)).collect::<Vec<_>>()
    });
    let dots = on_face().filter(|q| q.part != p.part).filter_map(|q| Some(Shape::disc(q.apply(pin1_dot(d, q.part)?), PIN1_DOT_MM)));
    let seen: Vec<(Shape, f64)> = bodies
        .chain(lines)
        .chain(dots)
        .filter(|s| s.bounds().touches(&around))
        .map(|s| (s.distance_to(was).min(INK_GAP_MM + PIN1_DOT_MM / 2.0), s))
        .map(|(least, s)| (s, least))
        .collect();
    let pads: Vec<((PartId, usize), Shape)> = on_face()
        .flat_map(|q| d.footprint(q.part).pads.iter().enumerate().map(|(i, pad)| ((q.part, i), place::pad(q, pad))).collect::<Vec<_>>())
        .filter(|(_, s)| s.bounds().touches(&around))
        .collect();
    let stands_at = |at: Point| pads.iter().min_by(|a, b| a.1.distance_to(at).total_cmp(&b.1.distance_to(at))).map(|(pad, _)| *pad);
    let own = stands_at(was);
    let good = |at: &Point| {
        off_holes(*at)
            && inside.distance_to(*at) <= 0.0
            && open.iter().all(|o| o.shape.distance_to(*at) >= INK_GAP_MM + PIN1_DOT_MM / 2.0 - 1e-9)
            && seen.iter().all(|(s, least)| s.distance_to(*at) >= least - 1e-9)
            && stands_at(*at) == own
    };
    let steps = -REACH..=REACH;
    let mut aside: Vec<(i32, i32)> = steps.clone().flat_map(|x| steps.clone().map(move |y| (x, y))).collect();
    aside.retain(|(x, y)| x * x + y * y <= REACH * REACH);
    aside.sort_by_key(|(x, y)| (x * x + y * y, *x, *y));
    let there = aside.into_iter().map(|(x, y)| (was.0 + x as f64 * STEP_MM, was.1 + y as f64 * STEP_MM)).find(good);
    Some(there.map_or((was, false), |at| (at, true)))
}

/// The middle of the dot beside pin 1, in the frame of the footprint. Packages put it as
/// close to the pads as it can be without a `mask-margin`; with one it moves away as far
/// as the openings grow.
pub fn pin1_dot(d: &Design, part: PartId) -> Option<Point> {
    /// So many openings may push it one after the other.
    const TURNS: usize = 8;
    let mut at = d.footprint(part).pin1_mark?;
    if d.board.rules.mask_margin_mm <= 0.0 {
        return Some(at);
    }
    let alone = Placement { part, x_mm: 0.0, y_mm: 0.0, rot_deg: 0.0, face: Face::Top };
    let openings = openings(d, &Layout { placements: vec![alone], ..Layout::default() }, Face::Top);
    let gap = INK_GAP_MM + PIN1_DOT_MM / 2.0;
    for _ in 0..TURNS {
        let own = openings.iter().filter(|o| matches!(o.origin, Origin::Pad(..)));
        let near = own.filter_map(|o| Some((o.shape.closest(&Shape::disc(at, 0.0))?.0, o.shape.distance_to(at))));
        let Some((from, is)) = near.min_by(|a, b| a.1.total_cmp(&b.1)).filter(|n| n.1 < gap - 1e-6) else { break };
        let more = (gap - is) / is;
        at = (at.0 + (at.0 - from.0) * more, at.1 + (at.1 - from.1) * more);
    }
    Some(at)
}

/// The side where a text of the source is printed: beside a part on that of the part,
/// beside a pin where its pads are, anywhere else on the component side. So is the name of
/// a pin with a hole, whose pads are on both, but for a connector.
pub fn text_face(d: &Design, l: &Layout, t: &BoardText) -> Face {
    let TextPlace::Near { part, pin } = t.place else { return Face::Top };
    let face = l.placement(part).map_or_else(|| place::face(d, part), |p| p.face);
    match pin {
        Some(pin) => pin_face(d, PinRef { part, pin }, face),
        None => face,
    }
}

/// The side for the name of a pin whose part is on this one.
pub fn pin_face(d: &Design, pin: PinRef, part: Face) -> Face {
    let own = |pad: &&Pad| d.pad_pin(pin.part, pad) == Some(pin);
    let through = d.footprint(pin.part).pads.iter().filter(own).any(|pad| pad.kind == PadKind::Tht);
    // Whoever plugs a cable in looks at the side of the connector.
    if through && d.def(pin.part).class != PartClass::Connector { Face::Top } else { part }
}

/// The strokes of a text on the board, seen from the component side.
pub fn letters(t: &SilkText, rules: &DesignRules) -> Vec<(Point, Point)> {
    // A text is laid on the board the way a part is.
    let frame = Placement { part: 0, x_mm: t.x_mm, y_mm: t.y_mm, rot_deg: t.rot_deg, face: t.face };
    let on_board = |p: Point| frame.apply((p.0 * rules.silk_text_mm, p.1 * rules.silk_text_mm));
    let mut out = Vec::new();
    for line in font::strokes(&t.text) {
        match line[..] {
            [dot] => out.push((on_board(dot), on_board(dot))),
            _ => out.extend(line.windows(2).map(|w| (on_board(w[0]), on_board(w[1])))),
        }
    }
    out
}

/// The silkscreen as it is printed: lines end [`INK_GAP_MM`] before openings and
/// outline. Dots are never cut; one that would have to be is a mistake of the
/// footprint or of the placer, which the rule check reports.
pub fn printed(d: &Design, l: &Layout, face: Face) -> Vec<Ink> {
    let openings = unprintable(d, l, face);
    let mut out = Vec::new();
    for line in ink(d, l, face) {
        if matches!(line.mark, Mark::Pin1(_)) {
            out.push(line);
            continue;
        }
        let gap = INK_GAP_MM + line.width_mm / 2.0;
        let mut left = vec![(0.0, 1.0)];
        let inside = place::outline(&d.board, gap);
        match near(&inside, &line, 0.0) {
            Some(keep) => left = vec![keep],
            None => left.clear(),
        }
        let around = line.shape().bounds().grown(INK_GAP_MM);
        for o in openings.iter().filter(|o| o.shape.bounds().touches(&around)) {
            if let Some(cut) = near(&o.shape, &line, gap) {
                left = left.into_iter().flat_map(|span| without(span, cut)).collect();
            }
        }
        let length = crate::length((line.to.0 - line.from.0, line.to.1 - line.from.1));
        for (a, b) in left {
            if (a, b) == (0.0, 1.0) {
                out.push(line);
            } else if (b - a) * length >= CRUMB_MM {
                out.push(Ink { from: at(&line, a), to: at(&line, b), ..line });
            }
        }
    }
    out
}

fn at(line: &Ink, t: f64) -> Point {
    (line.from.0 + t * (line.to.0 - line.from.0), line.from.1 + t * (line.to.1 - line.from.1))
}

/// The part of the line, from 0 to 1, that is closer to the shape than `gap`,
/// or inside it when `gap` is 0. Shapes are convex, so it is in one piece.
fn near(shape: &Shape, line: &Ink, gap: f64) -> Option<(f64, f64)> {
    const EPS: f64 = 1e-9;
    let close = |t: f64| shape.distance_to(at(line, t)) < gap + if gap == 0.0 { EPS } else { -EPS };
    // Along a line the distance to a convex shape falls, then rises.
    let (mut a, mut b) = (0.0, 1.0);
    for _ in 0..60 {
        let (p, q) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
        let (dp, dq) = (shape.distance_to(at(line, p)), shape.distance_to(at(line, q)));
        if dp == dq && close(p) {
            (a, b) = (p, p);
        } else if dp <= dq {
            b = q;
        } else {
            a = p;
        }
    }
    let middle = [0.0, 1.0, (a + b) / 2.0].into_iter().find(|&t| close(t))?;
    let end = |outside: f64| {
        if close(outside) {
            return outside;
        }
        let (mut inner, mut outer) = (middle, outside);
        for _ in 0..50 {
            let t = (inner + outer) / 2.0;
            if close(t) { inner = t } else { outer = t }
        }
        inner
    };
    Some((end(0.0), end(1.0)))
}

fn without((a, b): (f64, f64), (from, to): (f64, f64)) -> impl Iterator<Item = (f64, f64)> {
    [(a, from.min(b)), (to.max(a), b)].into_iter().filter(|(a, b)| b > a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(from: Point, to: Point) -> Ink {
        Ink { from, to, width_mm: 0.2, mark: Mark::Line(0, 0) }
    }

    #[test]
    fn a_line_past_a_pad() {
        let pad = Shape::rect((5.0, 0.0), (2.0, 1.0), 0.0, 0.0);
        // Straight through: cut 0.5 mm before the sides.
        let (a, b) = near(&pad, &line((0.0, 0.0), (10.0, 0.0)), 0.5).unwrap();
        assert!((a - 0.35).abs() < 1e-7 && (b - 0.65).abs() < 1e-7, "{a} {b}");
        // Beside it, outside and inside of the gap.
        assert_eq!(near(&pad, &line((0.0, 1.01), (10.0, 1.01)), 0.5), None);
        let (a, b) = near(&pad, &line((0.0, 0.99), (10.0, 0.99)), 0.5).unwrap();
        assert!(a > 0.35 && a < 0.4 && b > 0.6 && b < 0.65, "{a} {b}");
        // Ends inside, and lies inside altogether.
        let (a, b) = near(&pad, &line((0.0, 0.0), (5.0, 0.0)), 0.5).unwrap();
        assert!((a - 0.7).abs() < 1e-7 && b == 1.0, "{a} {b}");
        assert_eq!(near(&pad, &line((4.5, 0.0), (5.5, 0.1)), 0.5), Some((0.0, 1.0)));
        assert_eq!(near(&pad, &line((4.5, 0.0), (4.5, 0.0)), 0.5), Some((0.0, 1.0)));
    }

    #[test]
    fn what_is_left() {
        let cut = |span, by| without(span, by).collect::<Vec<_>>();
        assert_eq!(cut((0.0, 1.0), (0.2, 0.3)), [(0.0, 0.2), (0.3, 1.0)]);
        assert_eq!(cut((0.0, 1.0), (0.0, 0.3)), [(0.3, 1.0)]);
        assert_eq!(cut((0.0, 1.0), (0.0, 1.0)), []);
        assert_eq!(cut((0.5, 1.0), (0.1, 0.3)), [(0.5, 1.0)]);
    }

    /// Cut at arbitrary places, no point of what is printed is too close, and
    /// nothing that could stay is missing.
    #[test]
    fn cuts_agree_with_a_search() {
        let mut rng = crate::random::Random::new(7);
        for _ in 0..2000 {
            let mut p = || (rng.within(-3.0, 3.0), rng.within(-3.0, 3.0));
            let (a, b, centre, size) = (p(), p(), p(), p());
            let shape = Shape::rect(centre, (0.2 + size.0.abs(), 0.2 + size.1.abs()), size.0 * 100.0, 0.05);
            let (l, gap) = (line(a, b), 0.25);
            let cut = near(&shape, &l, gap);
            for i in 0..=100 {
                let t = i as f64 / 100.0;
                let distance = shape.distance_to(at(&l, t));
                let is_cut = cut.is_some_and(|(from, to)| (from..=to).contains(&t));
                assert!((distance - gap).abs() < 1e-6 || is_cut == (distance < gap), "{t} {distance} {cut:?} {l:?} {shape:?}");
            }
        }
    }
}
