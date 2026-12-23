//! Pads: copper that the solder mask leaves open, with the holes in it.

use crate::excellon::Hole;
use crate::geometry::{distance, to_ring};
use crate::gerber::{Form, Image, Label};
use crate::layers::{Layers, SIDES};
use crate::locate::Locator;
use crate::nets::Nets;
use nihilo_geom::{Grid, Point, Rect, Shape, area, bounds, intersect, union};
use nihilo_ir::{Layer, PadShape, Polygon};

/// Part of a flash that has to be free of solder mask to be a pad. Some pads are
/// larger than their opening.
const OPEN: f64 = 0.4;
/// The same for an area drawn as a region, which is more often a pour.
const OPEN_REGION: f64 = 0.85;
/// Copper beyond this is a pour, not a pad.
const LARGEST_PAD_MM: f64 = 30.0;
/// Without a solder mask, plated holes up to this size are taken for vias.
const LARGEST_VIA_MM: f64 = 0.5;

/// A place where something can be soldered.
#[derive(Clone, Debug)]
pub struct Land {
    pub at: Point,
    /// Of a plated hole: the top, but it can be reached from both sides.
    pub layer: Layer,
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

pub fn find(layers: &Layers, holes: &[Hole], nets: &Nets) -> Lands {
    let sides = SIDES.map(|s| side(layers, s, holes));
    let mut out = Lands::default();
    // Pads of surface parts come first: a hole inside of one is a via.
    let mut on_side = [flat(&sides[0], holes), flat(&sides[1], holes)];
    for (i, h) in holes.iter().enumerate() {
        let found = [ring_of(&sides[0], h), ring_of(&sides[1], h)];
        if h.plated == Some(false) || h.plated.is_none() && found.iter().all(Option::is_none) {
            continue;
        }
        if is_via(h, &sides, &found, &on_side) {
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
            p.layer = Layer::Top;
        }
    }
    out
}

/// Copper objects that may be pads, on one side.
struct Side {
    layer: Layer,
    objects: Vec<Object>,
    grid: Grid,
    /// None: there is no file for the solder mask.
    mask: Option<Locator>,
    openings: Vec<Polygon>,
    paste: Option<Locator>,
    copper: Vec<Polygon>,
}

struct Object {
    area: Vec<Polygon>,
    /// Drawn in one go, not as a line.
    flash: bool,
    label: Label,
    open: f64,
}

fn side(layers: &Layers, s: Layer, holes: &[Hole]) -> Side {
    let i = s as usize;
    let image: &Image = &layers.copper[i];
    let openings = layers.mask[i].as_ref().map(Image::area);
    let mask = openings.as_ref().map(|m| Locator::new(m));
    let paste = layers.paste[i].as_ref().filter(|p| !p.objects.is_empty()).map(|p| Locator::new(&p.area()));
    let mut side = Side {
        layer: s,
        objects: Vec::new(),
        grid: Grid::new(2.0),
        mask,
        openings: openings.unwrap_or_default(),
        paste,
        copper: Vec::new(),
    };
    for o in image.objects.iter().filter(|o| o.dark) {
        let flash = match &o.form {
            Form::Flash(_) | Form::Region(_) => true,
            Form::Stroke(e, _) => e.from == e.to && e.arc.is_none(),
        };
        let small = |r: &Rect| (r.max.0 - r.min.0).max(r.max.1 - r.min.1) <= LARGEST_PAD_MM;
        let Some(r) = bounds(&o.area).filter(small) else { continue };
        let open = side.mask.as_ref().map_or(f64::from(u8::from(matches!(o.form, Form::Flash(_)))), |m| exposed(&o.area, m));
        if open < OPEN && !flash || open < OPEN_REGION && matches!(o.form, Form::Region(_)) && !around_a_hole(&o.area, holes) {
            continue;
        }
        side.grid.insert(r);
        side.objects.push(Object { area: o.area.clone(), flash, label: image.label(o).clone(), open });
    }
    side.copper = image.area();
    side
}

/// Programs without apertures for it draw the ring of a hole as a region.
fn around_a_hole(area: &[Polygon], holes: &[Hole]) -> bool {
    holes.iter().any(|h| centred_on(area, h))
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
/// else the smallest that holds it.
fn ring_of(side: &Side, h: &Hole) -> Option<usize> {
    let p = ((h.from.0 + h.to.0) / 2.0, (h.from.1 + h.to.1) / 2.0);
    let near = side.grid.near(&Rect { min: p, max: p });
    let holds = |i: &usize| {
        let o = &side.objects[*i];
        o.flash && surrounds(&o.area, h) && o.area.iter().any(|a| nihilo_geom::contains(&[a.outer.clone().into()], p))
    };
    let centred = |i: &usize| {
        bounds(&side.objects[*i].area).is_some_and(|r| distance(((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0), p) < 0.03)
    };
    let size = |i: &usize| area(&side.objects[*i].area);
    let holders: Vec<usize> = near.into_iter().filter(holds).collect();
    let smallest = |of: Vec<usize>| of.into_iter().min_by(|a, b| size(a).total_cmp(&size(b)));
    smallest(holders.iter().copied().filter(centred).collect()).or_else(|| smallest(holders))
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
    if sides.iter().all(|s| s.mask.is_none()) {
        return h.from == h.to && h.diameter <= LARGEST_VIA_MM;
    }
    !objects().any(|o| o.open >= OPEN)
}

/// Pads without holes.
fn flat(side: &Side, holes: &[Hole]) -> Vec<Land> {
    // Rings around holes are dealt with there.
    let mut around = vec![false; side.objects.len()];
    for h in holes {
        if let Some(i) = ring_of(side, h) {
            let o = &side.objects[i];
            let own = bounds(&o.area).map_or(0.0, |r| (r.max.0 - r.min.0).min(r.max.1 - r.min.1));
            // A via in a large pad does not make a ring of it.
            let centred = centred_on(&o.area, h);
            let says_flat = o
                .label
                .function
                .as_deref()
                .is_some_and(|f| f.starts_with("SMDPad") || f.starts_with("BGAPad") || f.starts_with("HeatsinkPad"));
            around[i] |= !says_flat && (centred || own < h.diameter + 1.5);
        }
    }
    let open = |i: &usize| side.objects[*i].open >= OPEN && !around[*i];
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
    let middle = ((h.from.0 + h.to.0) / 2.0, (h.from.1 + h.to.1) / 2.0);
    bounds(area).is_some_and(|r| distance(((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0), middle) < 0.03)
}

/// Openings of the mask that show copper which is no pad by itself: windows in a
/// pour, and pads painted with lines.
fn bare_openings(side: &Side, pads: &[Land], holes: &[Hole]) -> Vec<Land> {
    let mut grid = Grid::new(2.0);
    for p in pads {
        grid.insert(Rect::around(p.ring.iter().copied()).expect("a ring has points"));
    }
    let mut out = Vec::new();
    for opening in &side.openings {
        let Some(r) = Rect::around(opening.outer.iter().copied()) else { continue };
        if (r.max.0 - r.min.0).max(r.max.1 - r.min.1) > LARGEST_PAD_MM {
            continue;
        }
        let own = std::slice::from_ref(opening);
        let used = grid.near(&r).iter().any(|i| {
            nihilo_geom::contains(own, pads[*i].at) || nihilo_geom::contains(&[pads[*i].ring.clone().into()], centroid(&opening.outer))
        });
        if used || holes.iter().any(|h| nihilo_geom::contains(own, h.from)) {
            continue;
        }
        let near: Vec<Polygon> =
            side.copper.iter().filter(|p| Rect::around(p.outer.iter().copied()).is_some_and(|b| b.touches(&r))).cloned().collect();
        for piece in intersect(&near, own) {
            if area(std::slice::from_ref(&piece)) > 0.1 {
                out.extend(land(&[piece], side.layer, None, Label::default()));
            }
        }
    }
    out
}

fn land(area: &[Polygon], layer: Layer, hole: Option<usize>, label: Label) -> Option<Land> {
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
    let mut directions: Vec<(f64, f64)> = sides.map(|(a, b)| (distance(*a, *b), (b.1 - a.1).atan2(b.0 - a.0))).collect();
    directions.sort_by(|a, b| b.0.total_cmp(&a.0));
    directions.insert(0, (0.0, 0.0));
    for (_, angle) in directions {
        let (s, c) = angle.sin_cos();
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

    /// Flashes of rectangles and discs (no height) as a layer.
    fn layer(flashes: &[(Point, f64, Option<f64>)]) -> Image {
        let mut text = String::from("%FSLAX46Y46*%\n%MOMM*%\n");
        for (i, (at, w, h)) in flashes.iter().enumerate() {
            let shape = h.map_or(format!("C,{w}"), |h| format!("R,{w}X{h}"));
            let at = format!("X{:.0}Y{:.0}", at.0 * 1e6, at.1 * 1e6);
            text += &format!("%ADD{n}{shape}*%\nD{n}*\n{at}D03*\n", n = 10 + i);
        }
        gerber::read(&(text + "M02*\n"))
    }

    fn found(top: &[(Point, f64, Option<f64>)], mask: &[(Point, f64, Option<f64>)], holes: &[Hole]) -> Lands {
        let ring: Vec<_> = holes.iter().map(|h| (h.from, h.diameter + 0.3, None)).collect();
        let layers = Layers { copper: [layer(top), layer(&ring)], mask: [Some(layer(mask)), Some(layer(&[]))], ..Default::default() };
        let copper = [layers.copper[0].area(), layers.copper[1].area()];
        find(&layers, holes, &Nets::new([&copper[0], &copper[1]], holes))
    }

    #[test]
    fn vias_in_pads_are_no_holes_for_leads() {
        let hole = |at: Point, diameter: f64| Hole { from: at, to: at, diameter, plated: Some(true), function: None };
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
        // A hole for a lead, with its ring open.
        let ring = ((5.0, 5.0), 1.7, None);
        let lead = found(&[ring], &[ring], &[hole((5.0, 5.0), 1.0)]);
        assert_eq!((lead.pads.len(), lead.vias.len()), (1, 0), "{lead:?}");
        assert_eq!(lead.pads[0].hole, Some(0));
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
