//! One side of the board as somebody sees it who looks for room for a text.

use nihilo_geom::place::{self, outline};
use nihilo_geom::surface::{INK_GAP_MM, ink, unprintable};
use nihilo_geom::{Point, Rect, Shape};
use nihilo_ir::*;

/// Between a text and a body beside it.
const BODY_GAP_MM: f64 = 0.1;
/// By how much a text has to be closer to what it names than to anything else,
/// measured between the edges and from the middle of the text.
const CLOSER_MM: f64 = 0.1;
const CLEARLY_CLOSER_MM: f64 = 0.2;
/// From this much on nobody is in doubt; what each missing millimetre costs.
const NO_DOUBT_MM: f64 = 1.0;
const DOUBT: f64 = 1.5;
/// What it costs to print over a via, or inside the outline of another part.
const OVER_VIA: f64 = 0.4;
const IN_YARD: f64 = 0.4;

struct Thing {
    bounds: Rect,
    shape: Shape,
}

impl Thing {
    fn new(shape: Shape) -> Thing {
        Thing { bounds: shape.bounds(), shape }
    }

    /// Whether it is closer to a text than that.
    fn within(&self, text: &Text, gap: f64) -> bool {
        self.bounds.touches(&text.bounds.grown(gap)) && self.shape.distance(&text.shape) < gap - 1e-9
    }
}

/// The part as the eye sees it: body and pads.
struct Seen {
    part: PartId,
    plan: Thing,
    yard: Thing,
    body: Option<Thing>,
    /// The body hides what stands below it.
    raised: bool,
}

/// Copper that can be seen from here.
struct Pin {
    part: PartId,
    /// Its number in the footprint.
    pad: usize,
    copper: Thing,
}

/// The rectangle that a text takes up.
pub struct Text<'a> {
    pub bounds: Rect,
    centre: Point,
    shape: Shape,
    /// Its strokes, seen from its centre.
    strokes: &'a [(Point, Point)],
}

impl<'a> Text<'a> {
    pub fn new(centre: Point, size: (f64, f64)) -> Text<'a> {
        Text::turned(centre, size, 0.0)
    }

    pub fn turned(centre: Point, size: (f64, f64), rot_deg: f64) -> Text<'a> {
        let shape = Shape::rect(centre, size, rot_deg, 0.0);
        Text { bounds: shape.bounds(), centre, shape, strokes: &[] }
    }

    pub fn written(self, strokes: &'a [(Point, Point)]) -> Text<'a> {
        Text { strokes, ..self }
    }

    /// From the middle of the closest stroke.
    fn distance(&self, to: &Shape) -> f64 {
        let on_board = |p: Point| (p.0 + self.centre.0, p.1 + self.centre.1);
        self.strokes.iter().map(|(a, b)| to.distance_to_segment(on_board(*a), on_board(*b))).fold(f64::INFINITY, f64::min)
    }
}

/// What a text means.
#[derive(Clone, Copy, Debug)]
pub enum Names<'a> {
    Part(PartId),
    /// These pads of a part.
    Pads(PartId, &'a [usize]),
}

impl Names<'_> {
    pub fn part(&self) -> PartId {
        match *self {
            Names::Part(p) | Names::Pads(p, _) => p,
        }
    }
}

pub struct Side {
    inside: Shape,
    /// Openings of the mask, what is missing of the board, dots and lines of parts: nothing is
    /// printed there.
    taken: Vec<Thing>,
    screws: Vec<Thing>,
    vias: Vec<Thing>,
    seen: Vec<Seen>,
    pins: Vec<Pin>,
}

impl Side {
    pub fn new(d: &Design, l: &Layout, layer: Face) -> Side {
        let bare = Layout { texts: Vec::new(), ..l.clone() };
        let open = unprintable(d, l, layer).into_iter().map(|o| Thing::new(o.shape));
        let marks = ink(d, &bare, layer).into_iter().map(|i| Thing::new(i.shape()));
        let seen = l.placements.iter().filter(|p| p.face == layer).map(|p| Seen::new(d, p)).collect();
        let screws = d.board.holes.iter().map(|h| Thing::new(Shape::disc((h.x_mm, h.y_mm), h.keepout_mm)));
        let vias = l.vias.iter().map(|v| Thing::new(Shape::disc((v.x_mm, v.y_mm), v.diameter_mm)));
        let pins = l.placements.iter().flat_map(|p| {
            let pads = d.footprint(p.part).pads.iter().enumerate().filter(|(_, pad)| p.pad_faces(pad).contains(&layer));
            pads.map(|(i, pad)| Pin { part: p.part, pad: i, copper: Thing::new(place::pad(p, pad)) })
        });
        Side {
            inside: outline(&d.board, INK_GAP_MM),
            taken: open.chain(marks).collect(),
            screws: screws.collect(),
            vias: vias.collect(),
            seen,
            pins: pins.collect(),
        }
    }

    /// The pads of a part on a board without end, and nothing else.
    pub fn of_pads(d: &Design, at: &Placement, layer: Face) -> Side {
        const ENDLESS_MM: f64 = 1e4;
        let alone = Side::new(d, &Layout { placements: vec![*at], ..Layout::default() }, layer);
        let inside = Shape::rect((at.x_mm, at.y_mm), (ENDLESS_MM, ENDLESS_MM), 0.0, 0.0);
        Side { inside, pins: alone.pins, taken: Vec::new(), screws: Vec::new(), vias: Vec::new(), seen: Vec::new() }
    }

    /// What the eye takes for the part.
    pub fn plan(&self, part: PartId) -> Option<Rect> {
        self.seen.iter().find(|s| s.part == part).map(|s| s.plan.bounds)
    }

    /// What it costs to print a text there; `None` if it could not be read or
    /// would mean something else. `under` allows it below the body of its part.
    pub fn cost(&self, text: &Text, names: Names, under: bool) -> Option<f64> {
        if !self.printable(text) || self.hidden(text, names.part(), under) {
            return None;
        }
        let doubt = self.doubt(text, names)?;
        let vias = self.vias.iter().filter(|v| v.within(text, INK_GAP_MM)).count() as f64;
        let yards = self.seen.iter().filter(|s| s.part != names.part() && s.yard.within(text, 1e-6)).count() as f64;
        Some(OVER_VIA * vias + IN_YARD * yards + doubt)
    }

    /// Whether a text that names no part can be read there.
    pub fn readable(&self, text: &Text) -> bool {
        self.printable(text) && !self.seen.iter().any(|s| s.body.as_ref().is_some_and(|b| b.within(text, BODY_GAP_MM)))
    }

    /// Whether nothing cuts it.
    fn printable(&self, text: &Text) -> bool {
        let corners = text.shape.polygon(INK_GAP_MM);
        let inside = corners.iter().all(|c| self.inside.distance_to(*c) == 0.0);
        inside && !self.taken.iter().chain(&self.screws).any(|t| t.within(text, INK_GAP_MM))
    }

    /// Whether a body covers it, other than one that covers most of its part as
    /// well.
    fn hidden(&self, text: &Text, part: PartId, under: bool) -> bool {
        let own = self.seen.iter().find(|s| s.part == part).map(Seen::middle);
        let covered = |s: &Seen| s.raised && own.is_some_and(|p| s.body.as_ref().is_some_and(|b| b.shape.distance_to(p) == 0.0));
        let over = |s: &&Seen| s.body.as_ref().is_some_and(|b| b.within(text, BODY_GAP_MM));
        self.seen.iter().filter(over).any(|s| if s.part == part { !under } else { !covered(s) })
    }

    /// How easily it is taken for the name of something else; `None` if it is
    /// closer to that.
    fn doubt(&self, text: &Text, names: Names) -> Option<f64> {
        let apart = |t: &Shape| (t.distance(&text.shape), t.distance_to(text.centre));
        let cost = |closer: f64| DOUBT * (NO_DOUBT_MM - closer).max(0.0);
        match names {
            Names::Part(part) => {
                // A part on the other side cannot be seen from here.
                let Some(own) = self.seen.iter().find(|s| s.part == part) else { return Some(0.0) };
                let (shape, own) = (&own.plan.shape, apart(&own.plan.shape));
                let near = self.seen.iter().filter(|s| s.part != part && !s.raised && s.plan.within(text, own.0 + NO_DOUBT_MM));
                let mut near = near.map(|s| &s.plan.shape).peekable();
                if near.peek().is_none() {
                    return Some(0.0);
                }
                let own_strokes = text.distance(shape);
                let mut sum = 0.0;
                for other in near {
                    let far = apart(other);
                    let (edges, middle) = (far.0 - own.0, far.1 - own.1);
                    // Where a letter leaves a corner of the rectangle empty, the eye goes by its strokes.
                    let strokes = text.distance(other) - own_strokes;
                    if edges <= CLOSER_MM || middle <= CLEARLY_CLOSER_MM || strokes <= CLOSER_MM {
                        return None;
                    }
                    sum += cost(edges.min(strokes));
                }
                Some(sum)
            }
            Names::Pads(part, own) => {
                /// Beside a row of pins every name faces its neighbours too: what
                /// counts is where its middle is.
                const JUST_MM: f64 = 0.01;
                let is_own = |p: &&Pin| p.part == part && own.contains(&p.pad);
                if !self.pins.iter().any(|p| is_own(&p)) {
                    // It is on the other side: beside what stands here nobody sees that.
                    return Some(0.0);
                }
                let closer = |far: &dyn Fn(&Shape) -> f64| {
                    let least = |pins: &mut dyn Iterator<Item = &Pin>| pins.map(|p| far(&p.copper.shape)).fold(f64::INFINITY, f64::min);
                    let own = least(&mut self.pins.iter().filter(is_own));
                    let area = text.bounds.grown(own + NO_DOUBT_MM);
                    least(&mut self.pins.iter().filter(|p| p.copper.bounds.touches(&area) && !is_own(p))) - own
                };
                let middle = closer(&|s| s.distance_to(text.centre));
                let clear =
                    middle > CLEARLY_CLOSER_MM && closer(&|s| s.distance(&text.shape)) > JUST_MM && closer(&|s| text.distance(s)) > JUST_MM;
                clear.then(|| cost(middle))
            }
        }
    }
}

impl Seen {
    fn new(d: &Design, p: &Placement) -> Seen {
        let fp = d.footprint(p.part);
        let needs = place::needs(d, p.part);
        let pads = fp.pads.iter().map(|x| RectMm { x0: x.x - x.w / 2.0, y0: x.y - x.h / 2.0, x1: x.x + x.w / 2.0, y1: x.y + x.h / 2.0 });
        let body = needs.body.map(|b| b.0);
        let hull = |a: RectMm, b: RectMm| RectMm { x0: a.x0.min(b.x0), y0: a.y0.min(b.y0), x1: a.x1.max(b.x1), y1: a.y1.max(b.y1) };
        let plan = pads.chain(body).reduce(hull).unwrap_or(fp.courtyard);
        Seen {
            part: p.part,
            plan: Thing::new(place::rect(p, &plan)),
            yard: Thing::new(place::rect(p, &fp.courtyard)),
            body: body.map(|b| Thing::new(place::rect(p, &b))),
            raised: needs.body.is_some_and(|(_, low, _)| low >= place::AIR_MM),
        }
    }

    fn middle(&self) -> Point {
        let b = self.plan.bounds;
        ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0)
    }
}
