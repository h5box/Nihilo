//! Pads: copper that the solder mask leaves open, with the holes in it.

use crate::excellon::Hole;
use crate::geometry::{along, distance, to_ring};
use crate::gerber::{Form, Image, Label};
use crate::inner::reaches;
use crate::layers::{Layers, SIDES};
use crate::locate::Locator;
use crate::nets::Nets;
use nihilo_geom::{Grid, Point, Rect, Shape, area, bounds, grow, intersect, union};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Face, PadShape, Polygon};

/// Part of a flash that has to be free of solder mask to be a pad. Some pads are
/// larger than their opening.
const OPEN: f64 = 0.4;
/// The same for an area drawn as a region, which is more often a pour, and for a ring
/// with other pads in it.
const OPEN_REGION: f64 = 0.85;
/// Copper beyond this is a pour, not a pad.
const LARGEST_PAD_MM: f64 = 30.0;
/// Without a solder mask, plated holes up to this size are taken for vias.
const LARGEST_VIA_MM: f64 = 0.5;
/// Holes that are wider are for screws, unless copper goes around them.
pub const SCREW_MM: f64 = 1.5;
/// An area up to so many times as large as the ring of a hole in it is no pad of its own.
const LITTLE: f64 = 1.5;
/// How far a hole may be from the middle of its ring.
const CENTRED_MM: f64 = 0.03;

/// A place where something can be soldered.
#[derive(Clone, Debug)]
pub struct Land {
    pub at: Point,
    /// Of a plated hole: the top, but it can be reached from both sides.
    pub layer: Face,
    /// Index of the plated hole in it.
    pub hole: Option<usize>,
    pub ring: Vec<Point>,
    pub form: Measured,
    pub net: Option<usize>,
    pub paste: bool,
    pub label: Label,
}

/// The shape of the language that comes closest to a ring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    pub shape: PadShape,
    pub w: f64,
    pub h: f64,
    /// Degrees, more than -45 and at most 45.
    pub rot: f64,
    /// Largest distance between the ring and the shape.
    pub error: f64,
}

#[derive(Debug, Default)]
pub struct Lands {
    pub pads: Vec<Land>,
    /// Holes that only join layers.
    pub vias: Vec<usize>,
}

/// `copper` is the area of the layers outside.
pub fn find(layers: &Layers, copper: &[Vec<Polygon>; 2], holes: &[Hole], nets: &Nets) -> Lands {
    let ends = [0, layers.inner.len() + 1];
    let sides = SIDES.map(|s| {
        let there: Vec<Hole> = holes.iter().filter(|h| reaches(h, ends[s as usize])).cloned().collect();
        side(layers, s, &copper[s as usize], &there, &Middles::new(&there))
    });
    let mut out = Lands::default();
    // Pads of surface parts come first: a hole inside of one is a via.
    let mut on_side = [flat(&sides[0], holes), flat(&sides[1], holes)];
    for (i, h) in holes.iter().enumerate() {
        let found = [0, 1].map(|s| ring_of(&sides[s], h).filter(|_| reaches(h, ends[s])));
        // Tracks may meet in a hole that has no ring.
        let joins = || h.diameter <= SCREW_MM && !nets.of_hole(h).is_empty();
        if h.plated == Some(false) || h.plated.is_none() && found.iter().all(Option::is_none) && !joins() {
            continue;
        }
        // Nothing can be soldered into a hole that ends inside.
        if h.span.is_some() || is_via(h, &sides, &found, &on_side) {
            out.vias.push(i);
            continue;
        }
        // The two sides are alike nearly always; the larger one holds the part.
        let larger = |a: &usize, b: &usize| {
            area(&sides[*a].objects[found[*a].unwrap()].area).total_cmp(&area(&sides[*b].objects[found[*b].unwrap()].area))
        };
        let Some(s) = [1, 0].into_iter().filter(|s| found[*s].is_some()).max_by(larger) else { continue };
        let o = &sides[s].objects[found[s].unwrap()];
        let label = found
            .iter()
            .zip(&sides)
            .filter_map(|(f, s)| f.map(|f| s.objects[f].label.clone()))
            .find(|l| l.part.is_some())
            .unwrap_or_default();
        out.pads.extend(land(&o.area, SIDES[s], Some(i), label));
    }
    out.pads.append(&mut on_side[0]);
    out.pads.append(&mut on_side[1]);
    for p in &mut out.pads {
        p.net = match p.hole {
            Some(h) => nets.of_hole(&holes[h]).first().copied(),
            None => inside(&p.ring).and_then(|at| nets.at(p.layer, at)),
        };
        let paste = &sides[p.layer as usize].paste;
        p.paste = p.hole.is_none() && inside(&p.ring).is_some_and(|at| paste.as_ref().is_none_or(|l| l.find(at).is_some()));
        if p.hole.is_some() {
            p.layer = Face::Top;
        }
    }
    out
}

/// Copper objects that may be pads, on one side.
struct Side<'a> {
    layer: Face,
    objects: Vec<Object>,
    grid: Grid,
    /// None: there is no file for the solder mask.
    mask: Option<Locator>,
    openings: Vec<Polygon>,
    paste: Option<Locator>,
    copper: &'a [Polygon],
}

struct Object {
    area: Vec<Polygon>,
    /// Drawn in one go, not as a line.
    flash: bool,
    label: Label,
    open: f64,
    /// It goes around a hole.
    ring: bool,
}

impl Object {
    fn new(area: Vec<Polygon>, flash: bool, label: Label, open: f64) -> Object {
        Object { area, flash, label, open, ring: false }
    }

    /// Whether it is the ring of a hole in it, and not a large pad with a via.
    fn goes_around(&self, h: &Hole) -> bool {
        let own = bounds(&self.area).map_or(0.0, |r| (r.max.0 - r.min.0).min(r.max.1 - r.min.1));
        centred_on(&self.area, h) || own < h.diameter + 1.5
    }
}

/// Where holes have their middle.
struct Middles {
    at: Vec<Point>,
    grid: Grid,
}

impl Middles {
    fn new(holes: &[Hole]) -> Middles {
        let at: Vec<Point> = holes.iter().map(middle).collect();
        let mut grid = Grid::new(2.0);
        for p in &at {
            grid.insert(Rect { min: *p, max: *p });
        }
        Middles { at, grid }
    }

    /// Whether one is in the middle of `r`.
    fn on(&self, r: &Rect) -> bool {
        let p = ((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0);
        self.grid.near(&Rect { min: p, max: p }.grown(CENTRED_MM)).iter().any(|i| distance(self.at[*i], p) < CENTRED_MM)
    }
}

fn side<'a>(layers: &Layers, s: Face, copper: &'a [Polygon], holes: &[Hole], middles: &Middles) -> Side<'a> {
    let i = s as usize;
    let image: &Image = &layers.copper[i];
    let openings = layers.mask[i].as_ref().map(Image::area);
    let mask = openings.as_ref().map(|m| Locator::new(m));
    // A file without anything in it says that nothing is printed on this side, if the other one shows that
    // whoever wrote the files did print. Two empty ones say nothing.
    let printed = layers.paste.iter().flatten().any(|p| !p.objects.is_empty());
    let paste = layers.paste[i].as_ref().filter(|_| printed).map(|p| Locator::new(&p.area()));
    let mut side =
        Side { layer: s, objects: Vec::new(), grid: Grid::new(2.0), mask, openings: openings.unwrap_or_default(), paste, copper };
    for o in image.objects.iter().filter(|o| o.dark) {
        let flash = match &o.form {
            Form::Flash(_) | Form::Region(_) => true,
            Form::Stroke(e, _) => e.from == e.to && e.arc.is_none(),
        };
        let Some(r) = bounds(&o.area).filter(is_small) else { continue };
        let open = side.mask.as_ref().map_or(f64::from(u8::from(matches!(o.form, Form::Flash(_)))), |m| exposed(&o.area, m));
        let enough = match o.form {
            Form::Flash(_) => true,
            Form::Region(_) => open >= OPEN_REGION,
            Form::Stroke(..) => open >= OPEN || flash,
        };
        // Programs without apertures for it draw the ring of a hole as a region, or as
        // a short line. A line that the mask covers is a track.
        let ring = || (side.mask.is_none() || matches!(o.form, Form::Region(_))) && middles.on(&r);
        if !enough && !ring() {
            continue;
        }
        side.grid.insert(r);
        side.objects.push(Object::new(o.area.clone(), flash, image.label(o).clone(), open));
    }
    for area in painted(&side, holes) {
        side.grid.insert(bounds(&area).expect("a pad has points"));
        side.objects.push(Object::new(area, true, Label::default(), 1.0));
    }
    for h in holes {
        if let Some(o) = ring_of(&side, h).map(|i| &mut side.objects[i]) {
            let flat = |f: &str| ["SMDPad", "BGAPad", "HeatsinkPad"].iter().any(|p| f.starts_with(p));
            o.ring |= !o.label.function.as_deref().is_some_and(flat) && o.goes_around(h);
        }
    }
    side
}

/// Open rings of holes that a point is in.
fn rings_at<'a>(side: &'a Side, p: Point) -> impl Iterator<Item = &'a Object> {
    let near = side.grid.near(&Rect { min: p, max: p }).into_iter().map(|i| &side.objects[i]);
    near.filter(move |o| o.ring && o.open >= OPEN_REGION && nihilo_geom::contains(&o.area, p))
}

/// Pads around holes that are filled with many lines: what the mask shows of the
/// copper around them.
fn painted(side: &Side, holes: &[Hole]) -> Vec<Vec<Polygon>> {
    let Some(mask) = &side.mask else { return Vec::new() };
    let ringless = holes.iter().filter(|h| h.plated != Some(false) && ring_of(side, h).is_none());
    let open: Vec<(&Hole, usize)> = ringless.filter_map(|h| Some((h, mask.find(middle(h))?))).collect();
    let mut openings: Vec<usize> = open.iter().map(|(_, o)| *o).collect();
    openings.sort_unstable();
    openings.dedup();
    let shown = shown(side, openings.into_iter().map(|i| &side.openings[i]));
    let around = |h: &Hole| shown.iter().find(|p| nihilo_geom::contains(&[p.outer.clone().into()], middle(h)));
    open.iter().filter_map(|(h, _)| Some(vec![around(h)?.clone()]).filter(|pad| surrounds(pad, h))).collect()
}

/// The copper in some openings of the mask. All at once, as a pour may reach into many
/// of them.
fn shown<'a>(side: &Side, openings: impl Iterator<Item = &'a Polygon>) -> Vec<Polygon> {
    let openings: Vec<Polygon> = openings.filter(|o| bounds(std::slice::from_ref(*o)).is_some_and(|r| is_small(&r))).cloned().collect();
    if openings.is_empty() {
        return Vec::new();
    }
    let opening = Locator::new(&openings);
    let mut pieces: Vec<Vec<Polygon>> = vec![Vec::new(); openings.len()];
    for p in intersect(side.copper, &openings) {
        if let Some(i) = inside(&p.outer).and_then(|at| opening.find(at)) {
            pieces[i].push(p);
        }
    }
    let single = |(mut pieces, opening): (Vec<Polygon>, &Polygon)| {
        if let [one] = pieces.as_mut_slice() {
            without_tracks(one, opening);
        }
        pieces
    };
    pieces.into_iter().zip(&openings).flat_map(single).collect()
}

/// An opening also shows how the tracks of its pad begin. The edge of the pad itself is
/// as far from that of the opening everywhere.
fn without_tracks(piece: &mut Polygon, opening: &Polygon) {
    const STEP_MM: f64 = 0.05;
    // Lines side by side leave a wavy edge.
    const SAME_MM: f64 = 0.03;
    let gap = |p: &Point| to_ring(*p, &opening.outer);
    let (cut, mut own): (Vec<f64>, Vec<f64>) = along(&piece.outer, STEP_MM).iter().map(gap).partition(|d| *d < 0.005);
    own.sort_by(f64::total_cmp);
    // Few points are on the sides of tracks, which are nearer.
    let Some(by) = own.get(own.len() / 5).copied().filter(|_| !cut.is_empty()) else { return };
    if own.iter().filter(|d| (**d - by).abs() < SAME_MM).count() * 4 < 3 * own.len() {
        return;
    }
    let pad = intersect(std::slice::from_ref(piece), &grow(std::slice::from_ref(opening), -by));
    if let [one] = pad.as_slice() {
        *piece = one.clone();
    }
}

fn is_small(r: &Rect) -> bool {
    (r.max.0 - r.min.0).max(r.max.1 - r.min.1) <= LARGEST_PAD_MM
}

fn middle(h: &Hole) -> Point {
    ((h.from.0 + h.to.0) / 2.0, (h.from.1 + h.to.1) / 2.0)
}

/// Share of an area that the mask leaves open, by samples.
fn exposed(area: &[Polygon], mask: &Locator) -> f64 {
    let (mut n, mut open) = (0, 0);
    for p in area {
        let c = centroid(&p.outer);
        for q in &p.outer {
            for t in [0.45, 0.85] {
                n += 1;
                open += usize::from(mask.find((c.0 + t * (q.0 - c.0), c.1 + t * (q.1 - c.1))).is_some());
            }
        }
    }
    open as f64 / f64::from(n.max(1))
}

/// The copper around a hole that belongs to it: the smallest that is centred on it,
/// else the smallest that holds it. A line, which some draw a long pad with, has to be
/// centred.
fn ring_of(side: &Side, h: &Hole) -> Option<usize> {
    let p = middle(h);
    let near = side.grid.near(&Rect { min: p, max: p });
    let holds = |i: &usize| {
        let a = &side.objects[*i].area;
        surrounds(a, h) && a.iter().any(|a| nihilo_geom::contains(&[a.outer.clone().into()], p))
    };
    let holders: Vec<usize> = near.into_iter().filter(holds).collect();
    let flash = |i: &usize| side.objects[*i].flash;
    let centred = |i: &usize| centred_on(&side.objects[*i].area, h);
    let size = |i: &usize| area(&side.objects[*i].area);
    let smallest = |of: &dyn Fn(&usize) -> bool| holders.iter().copied().filter(|i| of(i)).min_by(|a, b| size(a).total_cmp(&size(b)));
    smallest(&|i| flash(i) && centred(i)).or_else(|| smallest(&flash)).or_else(|| smallest(&centred))
}

/// Whether an area is wide enough to go all the way around a hole. A small pad with a
/// via in it is not.
fn surrounds(area: &[Polygon], h: &Hole) -> bool {
    bounds(area).is_some_and(|r| (r.max.0 - r.min.0).min(r.max.1 - r.min.1) > h.diameter + 0.05)
}

fn is_via(h: &Hole, sides: &[Side; 2], found: &[Option<usize>; 2], flat: &[Vec<Land>; 2]) -> bool {
    let objects = || found.iter().zip(sides).filter_map(|(f, s)| f.map(|f| &s.objects[f]));
    let functions = || objects().filter_map(|o| o.label.function.as_deref()).chain(h.function.as_deref());
    if functions().any(|f| f.starts_with("ViaPad") || f.starts_with("ViaDrill")) {
        return true;
    }
    if functions().any(|f| f.starts_with("ComponentPad") || f.starts_with("ComponentDrill")) || objects().any(|o| o.label.part.is_some()) {
        return false;
    }
    let inside =
        |l: &Land| nihilo_geom::contains(&[l.ring.clone().into()], h.from) && nihilo_geom::contains(&[l.ring.clone().into()], h.to);
    if flat.iter().flatten().any(inside) {
        return true;
    }
    // Around the hole for a screw, in its pad.
    if sides.iter().any(|s| rings_at(s, middle(h)).any(|o| !o.goes_around(h))) {
        return true;
    }
    if sides.iter().all(|s| s.mask.is_none()) {
        return h.from == h.to && h.diameter <= LARGEST_VIA_MM;
    }
    // Solder reaches a lead from all around. A ring that only reaches into the opening of
    // the pad beside it is that of a via.
    let rim = Shape::stroke(h.from, h.to, h.diameter).polygon(0.02);
    let open = |s: &Side| s.mask.as_ref().is_none_or(|m| rim.iter().all(|p| m.find(*p).is_some()));
    !found.iter().zip(sides).any(|(f, s)| f.is_some_and(|f| s.objects[f].open >= OPEN) && open(s))
}

/// Pads without holes.
fn flat(side: &Side, holes: &[Hole]) -> Vec<Land> {
    // A slot may have a flash at each end, inside of its pad.
    let in_ring = |o: &Object| {
        let middle = o.area.first().map(|p| centroid(&p.outer));
        side.mask.is_some() && middle.is_some_and(|p| rings_at(side, p).any(|r| area(&r.area) > area(&o.area)))
    };
    // The rest of a pour around the ring of a lead: the opening shows little of it beside the ring.
    let around_ring = |o: &Object| {
        let small = |r: &Object| !std::ptr::eq(r, o) && area(&o.area) < LITTLE * area(&r.area);
        let middle = o.area.first().map(|p| centroid(&p.outer));
        side.mask.is_some() && middle.is_some_and(|p| rings_at(side, p).any(small))
    };
    // Rings around holes are dealt with there.
    let open = |i: &usize| Some(&side.objects[*i]).is_some_and(|o| o.open >= OPEN && !o.ring && !in_ring(o) && !around_ring(o));
    let mut lands: Vec<Land> = Vec::new();
    let candidates: Vec<usize> = (0..side.objects.len()).filter(open).collect();
    // Some programs put a pad together from several pieces, one in the middle of
    // the other. Pads that only touch belong to different parts.
    let mut taken = vec![false; side.objects.len()];
    for i in &candidates {
        if std::mem::replace(&mut taken[*i], true) {
            continue;
        }
        let mut group = side.objects[*i].area.clone();
        let mut label = side.objects[*i].label.clone();
        let mut grew = side.objects[*i].flash;
        while grew {
            grew = false;
            let Some(r) = bounds(&group) else { break };
            for j in side.grid.near(&r) {
                let o = &side.objects[j];
                if !taken[j] && open(&j) && o.flash && one_pad(&group, &label, o) {
                    taken[j] = true;
                    group = union(&group, &o.area);
                    if label.part.is_none() {
                        label = o.label.clone();
                    }
                    grew = true;
                }
            }
        }
        if side.objects[*i].flash {
            lands.extend(land(&group, side.layer, None, label));
        }
    }
    lands.extend(bare_openings(side, &lands, holes));
    lands
}

fn one_pad(area: &[Polygon], label: &Label, o: &Object) -> bool {
    if label.part.is_some() && o.label.part.is_some() && (label.part != o.label.part || label.pin != o.label.pin) {
        return false;
    }
    let holds = |a: &[Polygon], b: &[Polygon]| b.first().is_some_and(|b| nihilo_geom::contains(a, centroid(&b.outer)));
    holds(area, &o.area) || holds(&o.area, area)
}

fn centred_on(area: &[Polygon], h: &Hole) -> bool {
    bounds(area).is_some_and(|r| distance(((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0), middle(h)) < CENTRED_MM)
}

/// Openings of the mask that show copper which is no pad by itself: windows in a
/// pour, and pads painted with lines.
fn bare_openings(side: &Side, pads: &[Land], holes: &[Hole]) -> Vec<Land> {
    let mut grid = Grid::new(2.0);
    for p in pads {
        grid.insert(Rect::around(p.ring.iter().copied()).expect("a ring has points"));
    }
    let mut free: Vec<bool> = vec![true; side.openings.len()];
    for i in holes.iter().filter_map(|h| side.mask.as_ref()?.find(h.from)) {
        free[i] = false;
    }
    let bare = side.openings.iter().zip(free).filter(|(opening, free)| {
        let own = std::slice::from_ref(*opening);
        let holds = |i: &usize| {
            nihilo_geom::contains(own, pads[*i].at) || nihilo_geom::contains(&[pads[*i].ring.clone().into()], centroid(&opening.outer))
        };
        *free && bounds(own).is_some_and(|r| !grid.near(&r).iter().any(holds))
    });
    let pieces = shown(side, bare.map(|(opening, _)| opening)).into_iter().filter(|p| area(std::slice::from_ref(p)) > 0.1);
    pieces.filter_map(|p| land(&[p], side.layer, None, Label::default())).collect()
}

fn land(area: &[Polygon], layer: Face, hole: Option<usize>, label: Label) -> Option<Land> {
    let largest = area.iter().max_by(|a, b| nihilo_geom::area(&[(*a).clone()]).total_cmp(&nihilo_geom::area(&[(*b).clone()])))?;
    let ring = largest.outer.clone();
    let (form, at) = measure(&ring)?;
    Some(Land { at, layer, hole, ring, form, net: None, paste: false, label })
}

/// A point inside, if possible in the middle.
fn inside(ring: &[Point]) -> Option<Point> {
    let own: Polygon = ring.to_vec().into();
    let c = centroid(ring);
    if nihilo_geom::contains(std::slice::from_ref(&own), c) && to_ring(c, ring) > 0.05 {
        return Some(c);
    }
    let (points, triangles) = nihilo_geom::triangulate(&own);
    let corners = triangles.into_iter().map(|t| t.map(|i| points[i as usize]));
    let size = |t: &[Point; 3]| ((t[1].0 - t[0].0) * (t[2].1 - t[0].1) - (t[2].0 - t[0].0) * (t[1].1 - t[0].1)).abs();
    let t = corners.max_by(|a, b| size(a).total_cmp(&size(b)))?;
    Some(((t[0].0 + t[1].0 + t[2].0) / 3.0, (t[0].1 + t[1].1 + t[2].1) / 3.0))
}

pub fn centroid(ring: &[Point]) -> Point {
    let Some(o) = ring.first().copied() else { return (0.0, 0.0) };
    let (mut a, mut x, mut y) = (0.0, 0.0, 0.0);
    for (p, q) in ring.iter().zip(ring.iter().skip(1).chain(ring.first())) {
        let cross = (p.0 - o.0) * (q.1 - o.1) - (q.0 - o.0) * (p.1 - o.1);
        a += cross;
        x += cross * (p.0 + q.0 - 2.0 * o.0);
        y += cross * (p.1 + q.1 - 2.0 * o.1);
    }
    if a.abs() < 1e-12 { o } else { (o.0 + x / (3.0 * a), o.1 + y / (3.0 * a)) }
}

/// The outline of a pad as the language draws it.
pub fn drawn(shape: PadShape, at: Point, w: f64, h: f64, rot: f64) -> Shape {
    let corner = match shape {
        PadShape::Rect => 0.0,
        PadShape::RoundRect => 0.25 * w.min(h),
        PadShape::Oval | PadShape::Circle => w.min(h) / 2.0,
    };
    Shape::rect(at, (w, h), rot, corner)
}

/// Distance between a ring and a shape, of the points furthest apart.
pub fn deviation(ring: &[Point], shape: &Shape) -> f64 {
    let other = shape.polygon(0.001);
    let far = |a: &[Point], b: &[Point]| a.iter().map(|p| to_ring(*p, b)).fold(0.0, f64::max);
    far(ring, &other).max(far(&other, ring))
}

/// Size, angle and kind of a pad, and its middle.
pub fn measure(ring: &[Point]) -> Option<(Measured, Point)> {
    let (w, h, rot, at) = smallest_box(ring)?;
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    let (w, h) = (round(w), round(h));
    let mean = round((w + h) / 2.0);
    let mut kinds = vec![(PadShape::Rect, w, h), (PadShape::Oval, w, h), (PadShape::RoundRect, w, h)];
    if (w - h).abs() < 0.02 {
        kinds.insert(0, (PadShape::Circle, mean, mean));
    }
    let tried = kinds.into_iter().map(|(shape, w, h)| Measured { shape, w, h, rot, error: deviation(ring, &drawn(shape, at, w, h, rot)) });
    let mut best = tried.min_by(|a, b| a.error.total_cmp(&b.error))?;
    if best.shape == PadShape::Circle {
        best.rot = 0.0;
    }
    Some((best, at))
}

/// Of all rectangles around a ring the one with the least area: width, height,
/// angle and middle.
fn smallest_box(ring: &[Point]) -> Option<(f64, f64, f64, Point)> {
    let hull = hull(ring);
    if hull.len() < 3 {
        return None;
    }
    let mut best: Option<(f64, (f64, f64, f64, Point))> = None;
    let sides = hull.iter().zip(hull.iter().cycle().skip(1));
    // Long sides are drawn exactly, short ones belong to arcs.
    let mut directions: Vec<(f64, f64)> = sides.map(|(a, b)| (distance(*a, *b), (b.1 - a.1).atan2_(b.0 - a.0))).collect();
    directions.sort_by(|a, b| b.0.total_cmp(&a.0));
    directions.insert(0, (0.0, 0.0));
    for (_, angle) in directions {
        let (s, c) = angle.sin_cos_();
        let r = Rect::around(hull.iter().map(|p| (c * p.0 + s * p.1, c * p.1 - s * p.0)))?;
        let (w, h) = (r.max.0 - r.min.0, r.max.1 - r.min.1);
        if best.as_ref().is_none_or(|(a, _)| w * h < a * (1.0 - 1e-6)) {
            let m = ((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0);
            best = Some((w * h, (w, h, angle.to_degrees(), (c * m.0 - s * m.1, s * m.0 + c * m.1))));
        }
    }
    let (_, (w, h, deg, at)) = best?;
    // The same rectangle has four angles; take the one next to zero.
    let quarter = (deg / 90.0).round();
    let rot = deg - 90.0 * quarter;
    let (rot, quarter) = if rot <= -45.0 + 1e-9 { (rot + 90.0, quarter - 1.0) } else { (rot, quarter) };
    let (w, h) = if quarter as i64 % 2 == 0 { (w, h) } else { (h, w) };
    Some((w, h, if rot.abs() < 0.005 { 0.0 } else { rot }, at))
}

fn hull(ring: &[Point]) -> Vec<Point> {
    let mut p = ring.to_vec();
    p.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    p.dedup();
    let half = |points: &mut dyn Iterator<Item = &Point>| {
        let mut out: Vec<Point> = Vec::new();
        for q in points {
            while let [.., a, b] = out[..]
                && (b.0 - a.0) * (q.1 - a.1) - (b.1 - a.1) * (q.0 - a.0) <= 1e-12
            {
                out.pop();
            }
            out.push(*q);
        }
        out.pop();
        out
    };
    let mut out = half(&mut p.iter());
    out.extend(half(&mut p.iter().rev()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gerber;

    fn at(x: f64, y: f64) -> String {
        format!("X{:.0}Y{:.0}", x * 1e6, y * 1e6)
    }

    /// Flashes of rectangles and discs (no height) as a layer.
    fn layer(flashes: &[(Point, f64, Option<f64>)]) -> Image {
        let mut text = String::from("%FSLAX46Y46*%\n%MOMM*%\n");
        for (i, (p, w, h)) in flashes.iter().enumerate() {
            let shape = h.map_or(format!("C,{w}"), |h| format!("R,{w}X{h}"));
            text += &format!("%ADD{n}{shape}*%\nD{n}*\n{}D03*\n", at(p.0, p.1), n = 10 + i);
        }
        gerber::read(&(text + "M02*\n"))
    }

    fn found(top: &[(Point, f64, Option<f64>)], mask: &[(Point, f64, Option<f64>)], holes: &[Hole]) -> Lands {
        let ring: Vec<_> = holes.iter().map(|h| (h.from, h.diameter + 0.3, None)).collect();
        let layers = Layers { copper: [layer(top), layer(&ring)], mask: [Some(layer(mask)), Some(layer(&[]))], ..Default::default() };
        let copper = [layers.copper[0].area(), layers.copper[1].area()];
        find(&layers, &copper, holes, &Nets::new(&[&copper[0], &copper[1]], holes))
    }

    #[test]
    fn vias_in_pads_are_no_holes_for_leads() {
        let hole = |at: Point, diameter: f64| Hole { from: at, to: at, diameter, plated: Some(true), function: None, span: None };
        // In the middle of a pad that is no wider than the hole; its ring is under
        // the solder mask.
        let pad = ((0.0, 0.0), 0.5, Some(0.3));
        let small = found(&[pad, ((0.01, 0.01), 0.6, None)], &[pad], &[hole((0.01, 0.01), 0.3)]);
        assert_eq!((small.pads.len(), small.vias.len()), (1, 1), "{small:?}");
        assert_eq!((small.pads[0].hole, small.pads[0].form.w, small.pads[0].form.h), (None, 0.5, 0.3));
        // Four in a pad for heat.
        let pad = ((0.0, 0.0), 3.0, Some(3.0));
        let four: Vec<Hole> = [(-0.7, -0.7), (0.7, -0.7), (0.7, 0.7), (-0.7, 0.7)].map(|at| hole(at, 0.3)).into();
        let heat = found(&[pad], &[pad], &four);
        assert_eq!((heat.pads.len(), heat.vias.len()), (1, 4), "{heat:?}");
        // Beside a pad, half of its ring in the opening.
        let (pad, opening) = (((0.0, 0.0), 1.0, Some(1.0)), ((0.0, 0.0), 1.1, Some(1.1)));
        let beside = found(&[pad, ((0.55, 0.1), 0.6, None)], &[opening], &[hole((0.55, 0.1), 0.3)]);
        assert_eq!((beside.pads.len(), beside.vias.len()), (1, 1), "{beside:?}");
        // A hole for a lead, with its ring open.
        let ring = ((5.0, 5.0), 1.7, None);
        let lead = found(&[ring], &[ring], &[hole((5.0, 5.0), 1.0)]);
        assert_eq!((lead.pads.len(), lead.vias.len()), (1, 0), "{lead:?}");
        assert_eq!(lead.pads[0].hole, Some(0));
    }

    #[test]
    fn several_flashes_or_holes_in_one_pad() {
        let hole = |from: Point, to: Point, diameter: f64| Hole { from, to, diameter, plated: None, function: None, span: None };
        // A slot whose ends have rings of their own: Eagle makes it of three holes.
        let flashes = [((0.0, 0.0), 4.0, None), ((0.0, -0.76), 1.95, None), ((0.0, 0.76), 1.95, None)];
        let slot = found(&flashes, &flashes, &[hole((0.0, -0.76), (0.0, 0.76), 1.3)]);
        assert_eq!((slot.pads.len(), slot.vias.len()), (1, 0), "{slot:?}");
        assert!((slot.pads[0].form.w - 4.0).abs() < 0.01, "{slot:?}");
        // A plated hole for a screw with vias around it, with and without rings of their own.
        let screw = ((0.0, 0.0), 6.4, None);
        let around = [(2.4, 0.0), (0.0, 2.4), (-2.4, 0.0), (0.0, -2.4)];
        let holes: Vec<Hole> = std::iter::once(hole(screw.0, screw.0, 3.2)).chain(around.map(|p| hole(p, p, 0.5))).collect();
        let rings: Vec<_> = std::iter::once(screw).chain(around.map(|p| (p, 0.8, None))).collect();
        for top in [&rings[..1], &rings] {
            let lands = found(top, &[screw], &holes);
            assert_eq!((lands.pads.len(), lands.vias.len()), (1, 4), "{lands:?}");
            assert_eq!(lands.pads[0].hole, Some(0));
        }
    }

    /// A pour of which nothing is left but the ring of a lead and the beginning of a way to it, and a pad for heat that is
    /// drawn as an area, with a via in its middle.
    #[test]
    fn a_pour_as_small_as_a_ring() {
        let hole = |at: Point, diameter: f64| Hole { from: at, to: at, diameter, plated: Some(true), function: None, span: None };
        let region = |points: &[Point]| {
            let lines: String = points.iter().map(|p| format!("{}D01*\n", at(p.0, p.1))).collect();
            format!("G36*\n{}D02*\n{lines}G37*\n", at(points[points.len() - 1].0, points[points.len() - 1].1))
        };
        let round = (12..=348).step_by(6).map(|deg| f64::from(deg).to_radians()).map(|a| (-1.75 * a.cos_(), 1.75 * a.sin_()));
        let pour: Vec<Point> = round.chain([(-1.95, -0.36), (-1.95, 0.36)]).collect();
        let heat = [(8.5, -1.5), (11.5, -1.5), (11.5, 1.5), (8.5, 1.5)];
        let head = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,3.5*%\n%ADD11C,0.6*%\nG01*\n";
        let copper = format!("{head}{}{}D10*\n{}D03*\nD11*\n{}D03*\nM02*\n", region(&pour), region(&heat), at(0.0, 0.0), at(10.0, 0.0));
        let mask = format!("{head}{}D10*\n{}D03*\nM02*\n", region(&heat), at(0.0, 0.0));
        let holes = [hole((0.0, 0.0), 1.9), hole((10.0, 0.0), 0.3)];
        let both = || layer(&[((0.0, 0.0), 3.5, None), ((10.0, 0.0), 0.6, None)]);
        let mut layers =
            Layers { copper: [gerber::read(&copper), both()], mask: [Some(gerber::read(&mask)), Some(layer(&[]))], ..Default::default() };
        layers.mask[1] = Some(layer(&[((0.0, 0.0), 3.5, None)]));
        let areas = [layers.copper[0].area(), layers.copper[1].area()];
        let lands = find(&layers, &areas, &holes, &Nets::new(&[&areas[0], &areas[1]], &holes));
        let pads: Vec<_> = lands.pads.iter().map(|p| (p.hole, (p.form.w * 100.0).round() / 100.0)).collect();
        assert_eq!((pads, lands.vias), (vec![(Some(0), 3.5), (None, 3.0)], vec![1]));
    }

    #[test]
    fn pads_that_are_no_flashes() {
        // Pads as old programs write them: a long one as one line, a square one as many
        // beside each other. A track leaves each of them, and two tracks meet in a hole
        // that has no ring at all.
        let square = |x: f64, y: f64| -> String {
            let rows = (0..=8).map(|k| y - 0.7 + 0.175 * f64::from(k));
            rows.map(|y| format!("{}D02*\n{}D01*\n", at(x - 0.7, y), at(x + 0.7, y))).collect()
        };
        let line = |a: Point, b: Point| format!("{}D02*\n{}D01*\n", at(a.0, a.1), at(b.0, b.1));
        let head = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.2*%\n%ADD11C,1.3*%\n%ADD12C,1.5*%\n%ADD13R,1.8X1.8*%\n";
        let long = line((0.0, -0.4), (0.0, 0.4));
        let (squares, tracks) = (square(5.0, 5.0) + &square(5.0, 9.0), line((0.0, 0.0), (9.0, 0.0)) + &line((5.0, 5.0), (9.0, 5.0)));
        let copper = gerber::read(&format!("{head}D11*\n{long}D10*\n{squares}{tracks}M02*\n"));
        let below = gerber::read(&format!("{head}D10*\n{}M02*\n", line((9.0, 0.0), (9.0, 5.0))));
        let mask = gerber::read(&format!("{head}D12*\n{long}D13*\n{}D03*\n{}D03*\nM02*\n", at(5.0, 5.0), at(5.0, 9.0)));
        let hole = |p: Point, diameter: f64| Hole { from: p, to: p, diameter, plated: None, function: None, span: None };
        let holes = [hole((0.0, 0.0), 0.8), hole((5.0, 5.0), 0.9), hole((9.0, 0.0), 0.4), hole((9.0, 5.0), 0.4), hole((20.0, 5.0), 0.4)];
        let areas = [copper.area(), below.area()];
        let layers = Layers { copper: [copper, below], mask: [Some(mask), Some(layer(&[]))], ..Default::default() };
        let lands = find(&layers, &areas, &holes, &Nets::new(&[&areas[0], &areas[1]], &holes));
        assert_eq!(lands.vias, [2, 3], "{lands:?}");
        let pads: Vec<_> = lands.pads.iter().map(|p| (p.hole, p.form.shape, p.form.w, p.form.h, p.at)).collect();
        let expected = [
            (Some(0), PadShape::Oval, 1.3, 2.1, (0.0, 0.0)),
            (Some(1), PadShape::Rect, 1.6, 1.6, (5.0, 5.0)),
            (None, PadShape::Rect, 1.6, 1.6, (5.0, 9.0)),
        ];
        assert_eq!(pads.len(), expected.len(), "{pads:?}");
        for (p, e) in pads.iter().zip(&expected) {
            assert!((p.0, p.1) == (e.0, e.1) || e.1 == PadShape::Rect && p.1 == PadShape::RoundRect, "{p:?} is not {e:?}");
            assert!((p.2 - e.2).abs() < 0.01 && (p.3 - e.3).abs() < 0.01 && distance(p.4, e.4) < 0.005, "{p:?} is not {e:?}");
        }
        assert_eq!(lands.pads[0].net, lands.pads[1].net);
        assert_ne!(lands.pads[0].net, lands.pads[2].net);
    }

    /// An aperture has the size that its file gives, not one larger by what a polygon errs.
    #[test]
    fn round_apertures_keep_their_size() {
        for i in 1..400 {
            let d = f64::from(i) / 100.0;
            for size in [(d, d), (d, d + 0.55), (d + 0.35, d)] {
                let area = crate::gerber::macros::oval((3.0, 7.0), size);
                let (m, _) = measure(&area[0].outer).unwrap();
                assert_eq!((m.w, m.h), ((size.0 * 1e3).round() / 1e3, (size.1 * 1e3).round() / 1e3), "{size:?}");
            }
        }
    }

    #[test]
    fn measures_what_was_drawn() {
        for shape in [PadShape::Rect, PadShape::RoundRect, PadShape::Oval, PadShape::Circle] {
            for (w, h) in [(0.3, 1.14), (1.7, 1.7), (1.1, 2.2), (0.65, 0.8), (5.0, 0.4)] {
                let h = if shape == PadShape::Circle { w } else { h };
                if shape == PadShape::Oval && w == h {
                    continue;
                }
                for rot in [0.0, 12.5, 45.0, 90.0, 133.0, 180.0, 271.0, -30.0] {
                    let at = (12.345, -6.789);
                    let (m, middle) = measure(&drawn(shape, at, w, h, rot).polygon(0.001)).unwrap();
                    let turned = (rot - m.rot).rem_euclid(180.0);
                    let quarter = (turned - 90.0).abs() < 45.0;
                    let (mw, mh) = if quarter { (m.h, m.w) } else { (m.w, m.h) };
                    assert_eq!(m.shape, shape, "{shape:?} {w}x{h} at {rot}: {m:?}");
                    assert!((mw - w).abs() < 0.004 && (mh - h).abs() < 0.004, "{shape:?} {w}x{h} at {rot}: {m:?}");
                    assert!(distance(middle, at) < 0.002 && m.error < 0.004, "{m:?}");
                    if shape != PadShape::Circle {
                        let off = (turned - if quarter { 90.0 } else { 0.0 } + 45.0).rem_euclid(90.0) - 45.0;
                        assert!(off.abs() < 0.3, "{shape:?} {w}x{h} at {rot}: {m:?}");
                    }
                }
            }
        }
    }
}
