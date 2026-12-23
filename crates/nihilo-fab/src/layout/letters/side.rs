//! One side of the board as somebody sees it who looks for room for a text.

use nihilo_geom::place::{self, outline};
use nihilo_geom::surface::{INK_GAP_MM, ink, openings};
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

/// The rectangle that a text takes up.
pub struct Text {
    pub bounds: Rect,
    centre: Point,
    shape: Shape,
}

impl Text {
    pub fn new(centre: Point, size: (f64, f64)) -> Text {
        let (w, h) = (size.0 / 2.0, size.1 / 2.0);
        let bounds = Rect { min: (centre.0 - w, centre.1 - h), max: (centre.0 + w, centre.1 + h) };
        Text { bounds, centre, shape: Shape::rect(centre, size, 0.0, 0.0) }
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

pub struct Side<'a> {
    d: &'a Design,
    l: &'a Layout,
    inside: Shape,
    /// Openings of the mask, dots and lines of parts: nothing is printed there.
    taken: Vec<Thing>,
    screws: Vec<Thing>,
    vias: Vec<Thing>,
    seen: Vec<Seen>,
}

impl<'a> Side<'a> {
    pub fn new(d: &'a Design, l: &'a Layout, layer: Layer) -> Side<'a> {
        let bare = Layout { texts: Vec::new(), ..l.clone() };
        let open = openings(d, l, layer).into_iter().map(|o| Thing::new(o.shape));
        let marks = ink(d, &bare, layer).into_iter().map(|i| Thing::new(i.shape()));
        let seen = l.placements.iter().filter(|p| p.layer == layer).map(|p| Seen::new(d, p)).collect();
        let screws = d.board.holes.iter().map(|h| Thing::new(Shape::disc((h.x_mm, h.y_mm), h.keepout_mm)));
        let vias = l.vias.iter().map(|v| Thing::new(Shape::disc((v.x_mm, v.y_mm), v.diameter_mm)));
        Side {
            d,
            l,
            inside: outline(&d.board, INK_GAP_MM),
            taken: open.chain(marks).collect(),
            screws: screws.collect(),
            vias: vias.collect(),
            seen,
        }
    }

    /// What the eye takes for the part.
    pub fn plan(&self, part: PartId) -> Option<Rect> {
        self.seen.iter().find(|s| s.part == part).map(|s| s.plan.bounds)
    }

    /// What it costs to print a text there; `None` if it could not be read or
    /// would mean something else. `under` allows it below the body of its part.
    pub fn cost(&self, text: &Text, names: Names, under: bool) -> Option<f64> {
        let corners = [text.bounds.min, text.bounds.max, (text.bounds.min.0, text.bounds.max.1), (text.bounds.max.0, text.bounds.min.1)];
        let printable = corners.iter().all(|c| self.inside.distance_to(*c) == 0.0)
            && !self.taken.iter().any(|t| t.within(text, INK_GAP_MM))
            && !self.screws.iter().any(|t| t.within(text, INK_GAP_MM));
        if !printable || self.hidden(text, names.part(), under) {
            return None;
        }
        let doubt = self.doubt(text, names)?;
        let vias = self.vias.iter().filter(|v| v.within(text, INK_GAP_MM)).count() as f64;
        let yards = self.seen.iter().filter(|s| s.part != names.part() && s.yard.within(text, 1e-6)).count() as f64;
        Some(OVER_VIA * vias + IN_YARD * yards + doubt)
    }

    /// Whether a body covers it, other than one that covers its part as well.
    fn hidden(&self, text: &Text, part: PartId, under: bool) -> bool {
        let own = self.seen.iter().find(|s| s.part == part);
        let covered = |s: &Seen| s.raised && own.is_some_and(|o| s.body.as_ref().is_some_and(|b| b.within(&o.whole(), 1e-6)));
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
                let own = apart(&own.plan.shape);
                let near = self.seen.iter().filter(|s| s.part != part && !s.raised && s.plan.within(text, own.0 + NO_DOUBT_MM));
                let mut sum = 0.0;
                for other in near.map(|s| apart(&s.plan.shape)) {
                    let (edges, middle) = (other.0 - own.0, other.1 - own.1);
                    if edges <= CLOSER_MM || middle <= CLEARLY_CLOSER_MM {
                        return None;
                    }
                    sum += cost(edges);
                }
                Some(sum)
            }
            Names::Pads(part, own) => {
                let nearest = |wanted: &dyn Fn(PartId, usize) -> bool| {
                    let pads = self.l.placements.iter().flat_map(|p| {
                        let pads = self.d.footprint(p.part).pads.iter().enumerate();
                        pads.filter(move |(i, pad)| pad.kind != PadKind::Npth && wanted(p.part, *i)).map(move |(_, pad)| place::pad(p, pad))
                    });
                    pads.map(|s| s.distance(&text.shape)).fold(f64::INFINITY, f64::min)
                };
                let is_own = |p: PartId, i: usize| p == part && own.contains(&i);
                let closer = nearest(&|p, i| !is_own(p, i)) - nearest(&is_own);
                (closer > CLOSER_MM).then(|| cost(closer))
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

    fn whole(&self) -> Text {
        let b = self.plan.bounds;
        Text::new(((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0), (b.max.0 - b.min.0, b.max.1 - b.min.1))
    }
}
