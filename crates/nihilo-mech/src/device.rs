//! What stands on the board, in board coordinates: the room that printed parts
//! have to leave.

use crate::Solid;
use crate::print::{self, WALL_MM};
use nihilo_geom::exact::{self, Area, polygon, rounded_rect};
use nihilo_geom::{Point, Rect, TOLERANCE_MM, contains, edges, grow};
use nihilo_ir::{BoardHole, Body, Design, Diag, Diags, Layer, Layout, Opening, OpeningKind, PartId, Placement, Polygon, Side};

/// The next tenth of a millimetre, and never none: what is too much by a hair is
/// too much.
pub fn tenth(v: f64) -> f64 {
    ((v * 10.0 - 1e-6).ceil() / 10.0).max(0.1)
}

pub fn show(at: Point) -> String {
    format!("{:.1} mm {:.1} mm", at.0, at.1)
}

pub fn spot(h: &BoardHole) -> Point {
    (h.x_mm, h.y_mm)
}

pub fn between(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Distance along an edge of the board, and how far outside of it a point is.
pub fn local(d: &Design, side: Side, p: Point) -> (f64, f64) {
    let b = &d.board;
    match side {
        Side::Left => (p.1, -p.0),
        Side::Right => (p.1, p.0 - b.width_mm),
        Side::Bottom => (p.0, -p.1),
        Side::Top => (p.0, p.1 - b.height_mm),
    }
}

/// How a plug gets to its socket.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    pub part: PartId,
    pub side: Side,
    /// From and to along the edge, in board coordinates.
    pub along: (f64, f64),
    /// How far the mouth of the socket is outside the edge of the board.
    pub mouth: f64,
    pub z: (f64, f64),
}

/// What has to be left alone inside of an outline.
pub struct Taken {
    pub inside: Polygon,
    pub things: Vec<Polygon>,
}

impl Taken {
    /// From a point to the closest of it, or to the outline; 0 where nothing is
    /// left.
    pub fn room(&self, p: Point) -> f64 {
        let whole = std::slice::from_ref(&self.inside);
        if !contains(whole, p) || self.things.iter().any(|t| contains(std::slice::from_ref(t), p)) {
            return 0.0;
        }
        edges(whole).chain(edges(&self.things)).map(|(a, b)| between(p, foot(p, a, b))).fold(f64::INFINITY, f64::min)
    }
}

/// By how much an area has to move away from another one until they no longer
/// overlap, in steps of a tenth.
pub fn away(moving: &Area, centre: Point, fixed: &Area, from: Point) -> f64 {
    let d = (centre.0 - from.0, centre.1 - from.1);
    let l = d.0.hypot(d.1);
    let u = if l > 1e-6 { (d.0 / l, d.1 / l) } else { (1.0, 0.0) };
    let (moving, fixed) = (Polygon::from(moving), [Polygon::from(fixed)]);
    let apart = |mm: f64| {
        let moved = moving.outer.iter().map(|p| (p.0 + mm * u.0, p.1 + mm * u.1)).collect::<Vec<Point>>();
        nihilo_geom::intersect(&[moved.into()], &fixed).is_empty()
    };
    (0..1000).map(|k| f64::from(k) / 10.0).find(|mm| apart(*mm)).unwrap_or(100.0)
}

/// The shortest way from one area to the other; 0 if they touch.
pub fn gap(a: &Area, b: &Area) -> f64 {
    let g = nihilo_geom::gap(&[Polygon::from(a)], &[Polygon::from(b)]);
    if g > 0.0 { g + 2.0 * TOLERANCE_MM } else { 0.0 }
}

/// The plastic between two openings that is too narrow to print, as straight
/// pieces that go from one to the other and a hair into both.
pub fn webs(a: &Area, b: &Area) -> Vec<Area> {
    // A disc a little wider than the thinnest wall does not get in there.
    const REACH_MM: f64 = 0.45;
    // It leaves as much of a corner of 45 degrees, which can be printed.
    const CORNER_MM2: f64 = 0.25;
    // Width of the slivers that rounding leaves along the openings.
    const SLIVER_MM: f64 = 0.01;
    const HAIR_MM: f64 = 0.03;
    let apart = [Polygon::from(a), Polygon::from(b)];
    let mut out: Vec<Area> = Vec::new();
    // One piece may leave a narrow corner beside it.
    for _ in 0..4 {
        let pieces: Vec<Polygon> = out.iter().map(Polygon::from).collect();
        let both = nihilo_geom::union(&apart, &pieces);
        let closed = grow(&grow(&both, REACH_MM), -REACH_MM);
        let core = grow(&both, print::DISC_MM);
        // The distance alone looks through a narrow opening to the plastic behind it.
        let far = |p: &Polygon| print::farthest(p, &core) > 0.95 * print::CORNER_MM;
        let narrow = |p: &&Polygon| nihilo_geom::area(std::slice::from_ref(*p)) > CORNER_MM2 || far(p);
        let between = grow(&nihilo_geom::subtract(&closed, &both), -SLIVER_MM);
        let mut more: Vec<Area> = between.iter().filter(narrow).map(|p| wider(&hull(&p.outer), SLIVER_MM + HAIR_MM)).collect();
        // What the pieces cut off on all sides would fall out.
        more.extend(both.iter().flat_map(|p| &p.holes).map(|island| wider(&hull(island), HAIR_MM)));
        // Between two tips the disc gets to the middle from both sides, but not through.
        if more.is_empty() && both.len() > 1 {
            more.extend(print::closest(both.iter().map(|p| &p.outer), WALL_MM).map(|(p, q)| neck(p, q, a, b)));
        }
        if more.is_empty() {
            break;
        }
        out.extend(more);
    }
    out
}

/// A piece between two openings at the points where they are closest to each other.
fn neck(p: Point, q: Point, a: &Area, b: &Area) -> Area {
    let middle = |a: &Area| {
        let r = a.bounds();
        ((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0)
    };
    let u = if between(p, q) > 0.01 { unit(p, q) } else { unit(middle(a), middle(b)) };
    // Tips are as sharp as a right angle: so far behind them the piece is no wider.
    let into = WALL_MM / 2.0;
    bar((p.0 - into * u.0, p.1 - into * u.1), (q.0 + into * u.0, q.1 + into * u.1), WALL_MM)
}

/// A convex polygon with every side moved outwards.
fn wider(a: &Area, by: f64) -> Area {
    let sides = || a.outer.iter().map(|e| (e.from, unit(e.from, e.to)));
    let before = sides().cycle().skip(a.outer.len() - 1);
    // Two sides that meet at an angle move their corner along the middle of it.
    let corner = |((_, p), (at, q)): ((Point, Point), (Point, Point))| {
        let far = by / (1.0 + p.0 * q.0 + p.1 * q.1).max(0.1);
        (at.0 + far * (p.1 + q.1), at.1 - far * (p.0 + q.0))
    };
    polygon(&before.zip(sides()).map(corner).collect::<Vec<Point>>())
}

fn unit(a: Point, b: Point) -> Point {
    let l = between(a, b).max(1e-9);
    ((b.0 - a.0) / l, (b.1 - a.1) / l)
}

/// Convex outline of some points. Corners that hardly stand out are left out.
fn hull(points: &[Point]) -> Area {
    const FLAT_MM: f64 = 0.005;
    let mut all = points.to_vec();
    all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let half = |all: &mut dyn Iterator<Item = &Point>| {
        let mut out: Vec<Point> = Vec::new();
        for p in all {
            while let [.., a, b] = out[..] {
                let d = (p.0 - a.0, p.1 - a.1);
                let off = (d.0 * (b.1 - a.1) - d.1 * (b.0 - a.0)) / d.0.hypot(d.1).max(1e-9);
                if off < -FLAT_MM {
                    break;
                }
                out.pop();
            }
            out.push(*p);
        }
        out.pop();
        out
    };
    let mut out = half(&mut all.iter());
    out.extend(half(&mut all.iter().rev()));
    polygon(&out)
}

/// A straight bar between two points.
pub fn bar(a: Point, b: Point, width: f64) -> Area {
    let l = (b.0 - a.0).hypot(b.1 - a.1).max(1e-9);
    let n = (-(b.1 - a.1) / l * width / 2.0, (b.0 - a.0) / l * width / 2.0);
    polygon(&[(a.0 - n.0, a.1 - n.1), (b.0 - n.0, b.1 - n.1), (b.0 + n.0, b.1 + n.1), (a.0 + n.0, a.1 + n.1)])
}

/// A strip along an edge of the board; `out` counts outwards from the edge.
pub fn patch(d: &Design, side: Side, along: (f64, f64), out: (f64, f64)) -> Area {
    let b = &d.board;
    let (p, q) = match side {
        Side::Left => ((-out.1, along.0), (-out.0, along.1)),
        Side::Right => ((b.width_mm + out.0, along.0), (b.width_mm + out.1, along.1)),
        Side::Bottom => ((along.0, -out.1), (along.1, -out.0)),
        Side::Top => ((along.0, b.height_mm + out.0), (along.1, b.height_mm + out.1)),
    };
    rounded_rect(p, q, 0.0)
}

/// What fills the slits between a round post and the walls around the board that
/// are too narrow to print.
pub fn joins(d: &Design, gap: f64, at: Point, radius: f64) -> Vec<Area> {
    let (b, g, r) = (&d.board, gap, radius);
    let near = |at: f64, size: f64| [(at, -g), (size - at, size + g)].into_iter().filter(|w| w.0 + g - r < WALL_MM).map(|w| w.1);
    let rect = |p: Point, q: Point| rounded_rect((p.0.min(q.0), p.1.min(q.1)), (p.0.max(q.0), p.1.max(q.1)), 0.0);
    let mut out = Vec::new();
    for x in near(at.0, b.width_mm) {
        out.push(rect((x, at.1 - r), (at.0, at.1 + r)));
        out.extend(near(at.1, b.height_mm).map(|y| rect((x, y), at)));
    }
    out.extend(near(at.1, b.height_mm).map(|y| rect((at.0 - r, y), (at.0 + r, at.1))));
    out
}

/// Two screw holes closer together than something in the middle of each allows:
/// the first half of a sentence about them, and the help.
pub fn crowded(holes: &[BoardHole], least: f64) -> Option<(String, String)> {
    let pairs = holes.iter().enumerate().flat_map(|(i, a)| holes[i + 1..].iter().map(move |b| (spot(a), spot(b))));
    let (a, b) = pairs.min_by(|p, q| between(p.0, p.1).total_cmp(&between(q.0, q.1)))?;
    let gap = between(a, b);
    (gap < least - 1e-9).then(|| {
        let message = format!("at {} and {} are {gap:.1} mm apart", show(a), show(b));
        (message, format!("move one of them {} mm away from the other", tenth(least - gap)))
    })
}

/// An upright prism.
#[derive(Clone, Debug)]
pub struct Block {
    pub plan: Vec<Area>,
    pub low: f64,
    pub high: f64,
}

/// A part in its place.
#[derive(Clone, Copy, Debug)]
pub struct Item<'a> {
    pub part: PartId,
    pub at: Placement,
    pub body: &'a Body,
    design: &'a Design,
}

/// Parts that have a place on the board, in the order of their numbers.
pub fn placed<'a>(d: &'a Design, l: &Layout) -> Vec<Item<'a>> {
    let item = |part: PartId| Some(Item { part, at: *l.placement(part)?, body: d.body(part), design: d });
    d.real_parts().filter_map(|(part, _)| item(part)).collect()
}

/// The same, unless one has none.
pub fn items<'a>(d: &'a Design, l: &Layout, code: &str) -> Result<Vec<Item<'a>>, Diags> {
    let mut missing = Diags::default();
    for (_, p) in d.real_parts().filter(|(part, _)| l.placement(*part).is_none()) {
        missing.push(Diag::error(code, format!("{} has no place on the board", p.path)).about(&*p.path));
    }
    if missing.has_errors() { Err(missing) } else { Ok(placed(d, l)) }
}

/// The point of a side that is closest to `p`.
pub fn foot(p: Point, a: Point, b: Point) -> Point {
    let d = (b.0 - a.0, b.1 - a.1);
    let t = ((p.0 - a.0) * d.0 + (p.1 - a.1) * d.1) / (d.0 * d.0 + d.1 * d.1).max(f64::MIN_POSITIVE);
    let t = t.clamp(0.0, 1.0);
    (a.0 + t * d.0, a.1 + t * d.1)
}

/// The point of an area that is closest to `p`: `p` itself if it is inside.
pub fn nearest(a: &Area, p: Point) -> Point {
    let a = [a.into()];
    if contains(&a, p) {
        return p;
    }
    edges(&a).map(|(s, t)| foot(p, s, t)).min_by(|a, b| between(*a, p).total_cmp(&between(*b, p))).unwrap_or(p)
}

/// Where a solid and a prism are both, if they are anywhere.
pub fn meets(s: &Solid, b: &Block) -> Option<Point> {
    let bounds = Rect::around(b.plan.iter().map(Area::bounds).flat_map(|r| [r.min, r.max]))?;
    s.layers().iter().filter(|l| l.from < b.high - 1e-6 && l.to > b.low + 1e-6).find_map(|l| {
        // Holes elsewhere do not matter, but cost time.
        let close = |r: &exact::Ring| bounds.touches(&exact::bounds(r));
        let here = |a: &Area| Area { outer: a.outer.clone(), holes: a.holes.iter().filter(|h| close(h)).cloned().collect() };
        let near: Vec<Area> = l.area.iter().filter(|a| a.bounds().touches(&bounds)).map(here).collect();
        let common = exact::intersect(&near, &b.plan);
        let largest = common.iter().max_by(|a, b| a.size().total_cmp(&b.size())).filter(|a| a.size() > 1e-4)?;
        let r = largest.bounds();
        Some(((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0))
    })
}

impl Item<'_> {
    pub fn is_below(&self) -> bool {
        self.at.layer == Layer::Bottom
    }

    pub fn path(&self) -> &str {
        &self.design.parts[self.part].path
    }

    /// Height over the surface the part stands on, as a z coordinate.
    pub fn z(&self, height: f64) -> f64 {
        if self.is_below() { -self.design.board.thickness_mm - height } else { height }
    }

    /// A rectangle of the footprint's frame.
    pub fn rect(&self, centre: Point, size: (f64, f64)) -> Area {
        let (w, h) = (size.0 / 2.0, size.1 / 2.0);
        let mut corners = [(-w, -h), (w, -h), (w, h), (-w, h)].map(|(x, y)| self.at.apply((centre.0 + x, centre.1 + y)));
        if self.is_below() {
            corners.reverse();
        }
        polygon(&corners)
    }

    fn block(&self, plan: Area, from: f64, to: f64) -> Block {
        let (a, b) = (self.z(from), self.z(to));
        Block { plan: vec![plan], low: a.min(b), high: a.max(b) }
    }

    /// The body with air around it. With less than none it shrinks.
    pub fn room(&self, air: f64) -> Option<Block> {
        let ((w, h, height), (x, y, low)) = (self.body.size_mm, self.body.offset_mm);
        let (w, h, bottom, top) = (w + 2.0 * air, h + 2.0 * air, (low - air).max(0.0), low + height + air);
        (height > 0.0 && w > 0.0 && h > 0.0 && top > bottom).then(|| self.block(self.rect((x, y), (w, h)), bottom, top))
    }

    /// Leads and their solder on the other side of the board, with air around
    /// them.
    pub fn leads(&self, air: f64) -> Vec<Block> {
        let through = self.design.board.thickness_mm;
        if self.body.leads_mm <= through || self.body.leads_mm + air <= through {
            return Vec::new();
        }
        let pads = self.design.footprint(self.part).pads.iter().filter(|p| p.drill.is_some());
        let room = |p: &nihilo_ir::Pad| self.rect((p.x, p.y), (p.w + 2.0 * air, p.h + 2.0 * air));
        pads.map(|p| self.block(room(p), -self.body.leads_mm - air, -through)).collect()
    }

    /// Everything of the part that stands off the board.
    pub fn blocks(&self, air: f64) -> Vec<Block> {
        self.room(air).into_iter().chain(self.leads(air)).collect()
    }

    pub fn opening_centre(&self, o: &Opening) -> Point {
        self.at.apply((o.at_mm.0, o.at_mm.1))
    }

    /// Where a plug comes from: the way the part faces or, if its footprint does
    /// not say, the way from its middle to the opening. A unit vector.
    pub fn plug_direction(&self, o: &Opening) -> Option<Point> {
        let (x, y) = match self.design.footprint(self.part).edge.map(|e| e.faces) {
            Some(Side::Left) => (-1.0, 0.0),
            Some(Side::Right) => (1.0, 0.0),
            Some(Side::Top) => (0.0, 1.0),
            Some(Side::Bottom) => (0.0, -1.0),
            None => (o.at_mm.0 - self.body.offset_mm.0, o.at_mm.1 - self.body.offset_mm.1),
        };
        let (from, to) = (self.at.apply((0.0, 0.0)), self.at.apply((x, y)));
        let l = x.hypot(y);
        (l > 0.1).then(|| ((to.0 - from.0) / l, (to.1 - from.1) / l))
    }

    /// The ways of all plugs that come along the board and at right angles to an edge.
    pub fn ways(&self) -> impl Iterator<Item = Way> + '_ {
        self.body.openings.iter().filter(|o| o.kind == OpeningKind::Plug).filter_map(|o| self.way(o))
    }

    /// The way of a plug, unless it comes from above or at a slant.
    pub fn way(&self, o: &Opening) -> Option<Way> {
        let side = match self.plug_direction(o)? {
            (x, _) if x > 0.999 => Side::Right,
            (x, _) if x < -0.999 => Side::Left,
            (_, y) if y > 0.999 => Side::Top,
            (_, y) if y < -0.999 => Side::Bottom,
            _ => return None,
        };
        let (middle, mouth) = local(self.design, side, self.opening_centre(o));
        let (a, b) = (self.z(o.at_mm.2 - o.size_mm.1 / 2.0), self.z(o.at_mm.2 + o.size_mm.1 / 2.0));
        let half = o.size_mm.0 / 2.0;
        Some(Way { part: self.part, side, along: (middle - half, middle + half), mouth, z: (a.min(b), a.max(b)) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_geom::exact::circle;

    /// Between two openings there is either a wall that prints, or nothing.
    #[test]
    fn narrow_webs_go() {
        let left = rounded_rect((0.0, 0.0), (10.0, 6.0), 0.0);
        let size = |a: &[Area]| a.iter().map(Area::size).sum::<f64>();
        for (gap, gone) in [(0.5, true), (1.0, false)] {
            let right = rounded_rect((10.0 + gap, 0.0), (20.0, 6.0), 0.0);
            let cut = webs(&left, &right);
            // A hair more on every side.
            let web = if gone { 6.06 * (gap + 0.06) } else { 0.0 };
            assert!((size(&cut) - web).abs() < 0.01, "{gap}: {cut:?}");
        }
        // A round one beside a straight one: what stays is nowhere narrower than a
        // wall, and the piece has four corners.
        let round = circle((16.5, 3.0), 6.0);
        let cut = webs(&left, &round);
        assert_eq!(cut.iter().map(|a| a.outer.len()).collect::<Vec<_>>(), [4]);
        let half = (cut[0].bounds().max.1 - cut[0].bounds().min.1) / 2.0;
        let web = |y: f64| 6.5 - (36.0 - y * y).sqrt();
        assert!(web(half) > WALL_MM && web(half) < 1.0, "{half}");
        // Where two round ones overlap a little, the sharp tips beside go.
        assert_eq!(webs(&circle((0.0, 0.0), 6.0), &circle((11.8, 0.0), 6.0)).len(), 2);
        assert!(webs(&circle((0.0, 0.0), 6.0), &circle((7.0, 0.0), 6.0)).is_empty());
    }

    /// Whatever two openings are and wherever they lie, a plate with both of them and
    /// without the webs between them can be printed.
    #[test]
    fn a_plate_with_two_openings_prints() {
        let mut seed = 7u64;
        let mut within = |low: f64, high: f64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            low + (high - low) * ((seed >> 40) as f64 / (1u64 << 24) as f64)
        };
        let bad: Vec<String> = (0..400)
            .filter_map(|k| {
                let mut one = |x: f64| {
                    let (at, w, h) = ((x + within(-7.0, 7.0), within(-7.0, 7.0)), within(1.0, 6.0), within(1.0, 6.0));
                    match (within(0.0, 3.0), within(0.0, 90.0)) {
                        (kind, _) if kind < 1.0 => circle(at, w),
                        (kind, turn) => {
                            let (s, c) = if kind < 2.0 { (0.0, 1.0) } else { nihilo_ir::sin_cos_deg(turn) };
                            polygon(&[(-w, -h), (w, -h), (w, h), (-w, h)].map(|(x, y)| (at.0 + c * x - s * y, at.1 + s * x + c * y)))
                        }
                    }
                };
                let (a, b) = (one(-3.0), one(3.0));
                let mut plate = Solid::new("plate", "");
                plate.add(0.0, 2.0, &[rounded_rect((-30.0, -30.0), (30.0, 30.0), 1.0)]);
                plate.cut(0.0, 2.0, &exact::union(&[a.clone(), b.clone()], &webs(&a, &b)));
                let fault = print::fault(&plate, print::Bed::Lowest)?;
                Some(format!("{k}: {fault:?} {:?} {:?}", a.bounds(), b.bounds()))
            })
            .collect();
        assert!(bad.is_empty(), "{} of 400\n{}", bad.len(), bad.join("\n"));
    }
}
