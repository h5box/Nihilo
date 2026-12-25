//! Small geometry that the readers of Gerber and drill files share.

use nihilo_geom::exact::{Circle, Edge};
use nihilo_geom::{Point, Shape, TOLERANCE_MM, union};
use nihilo_ir::Polygon;
use nihilo_ir::math::Exact as _;
use std::f64::consts::{PI, TAU};

pub fn distance(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot_(a.1 - b.1)
}

/// An arc from `from` to `to` around `centre`. Files round their numbers, so
/// both ends may miss the circle a little; the radius is that of the beginning.
pub fn arc(from: Point, to: Point, centre: Point, ccw: bool) -> Edge {
    Edge { from, to, arc: Some((Circle { centre, radius: distance(from, centre) }, ccw)) }
}

/// Points along an edge with both ends. An arc that ends where it begins is a
/// full circle.
pub fn points(edge: &Edge) -> Vec<Point> {
    let mut out = match edge.arc {
        Some((c, ccw)) if edge.from == edge.to => {
            let opposite = (2.0 * c.centre.0 - edge.from.0, 2.0 * c.centre.1 - edge.from.1);
            let half = |from, to| Edge { from, to, arc: Some((c, ccw)) }.points(TOLERANCE_MM);
            [half(edge.from, opposite), half(opposite, edge.to)].concat()
        }
        _ => edge.points(TOLERANCE_MM),
    };
    out.push(edge.to);
    out
}

/// What a round pen leaves on its way along the edge.
pub fn trace(edge: &Edge, width: f64) -> Vec<Polygon> {
    if width <= 0.0 {
        return Vec::new();
    }
    let Some((c, ccw)) = edge.arc.filter(|(c, _)| c.radius > 0.0) else {
        return vec![Shape::stroke(edge.from, edge.to, width).polygon(TOLERANCE_MM).into()];
    };
    let sweep = if edge.from == edge.to { TAU } else { edge.sweep().abs() };
    if sweep > PI + 1e-6 {
        let start = (edge.from.1 - c.centre.1).atan2_(edge.from.0 - c.centre.0);
        let middle = start + if ccw { sweep / 2.0 } else { -sweep / 2.0 };
        let middle = (c.centre.0 + c.radius * middle.cos_(), c.centre.1 + c.radius * middle.sin_());
        let half = |from, to| trace(&Edge { from, to, arc: Some((c, ccw)) }, width);
        return union(&half(edge.from, middle), &half(middle, edge.to));
    }
    // Around its own centre the band would cover itself.
    if c.radius <= width / 2.0 {
        let line = points(edge);
        let pieces: Vec<Polygon> = line.windows(2).map(|w| Shape::stroke(w[0], w[1], width).polygon(TOLERANCE_MM).into()).collect();
        return union(&pieces, &[]);
    }
    let end = |p: Point| Polygon::from(Shape::disc(p, width).polygon(TOLERANCE_MM));
    let line = points(edge);
    let (inner, outer) = (c.radius - width / 2.0, c.radius + width / 2.0);
    let to = |r: f64| {
        line.iter().map(move |p| {
            let f = r / distance(*p, c.centre).max(1e-9);
            (c.centre.0 + (p.0 - c.centre.0) * f, c.centre.1 + (p.1 - c.centre.1) * f)
        })
    };
    let mut band: Vec<Point> = to(outer).chain(to(inner).rev()).collect();
    if !ccw {
        band.reverse();
    }
    union(&[band.into(), end(edge.from), end(edge.to)], &[])
}

/// What an area leaves on its way along a straight line.
pub fn sweep(area: &[Polygon], from: Point, to: Point) -> Vec<Polygon> {
    let mut parts = moved(area, from);
    parts.extend(moved(area, to));
    for (a, b) in nihilo_geom::edges(area) {
        let mut side = vec![(a.0 + from.0, a.1 + from.1), (b.0 + from.0, b.1 + from.1), (b.0 + to.0, b.1 + to.1), (a.0 + to.0, a.1 + to.1)];
        if signed_area(&side) < 0.0 {
            side.reverse();
        }
        parts.push(side.into());
    }
    union(&parts, &[])
}

pub fn moved(area: &[Polygon], by: Point) -> Vec<Polygon> {
    mapped(area, |p| (p.0 + by.0, p.1 + by.1))
}

/// Applies a motion that keeps the sense of rotation.
pub fn mapped(area: &[Polygon], f: impl Fn(Point) -> Point) -> Vec<Polygon> {
    let ring = |r: &Vec<Point>| r.iter().map(|p| f(*p)).collect::<Vec<Point>>();
    area.iter().map(|p| Polygon { outer: ring(&p.outer), holes: p.holes.iter().map(ring).collect() }).collect()
}

/// Turns every ring around after a reflection, so that outer ones run
/// counter-clockwise again.
pub fn reflected(area: &[Polygon], f: impl Fn(Point) -> Point) -> Vec<Polygon> {
    let mut out = mapped(area, f);
    for p in &mut out {
        p.outer.reverse();
        p.holes.iter_mut().for_each(|h| h.reverse());
    }
    out
}

/// A closed line as an area. It may run either way and touch itself.
pub fn filled(ring: Vec<Point>) -> Result<Vec<Polygon>, String> {
    // Every crossing becomes a corner: a line drawn at random needs more memory than there is.
    const MAX_CROSSINGS: usize = 1_000_000;
    if crossings(&ring).take(MAX_CROSSINGS).count() == MAX_CROSSINGS {
        return Err(format!("an outline that crosses itself {MAX_CROSSINGS} times"));
    }
    Ok(if ring.len() < 3 { Vec::new() } else { union(&[ring.into()], &[]) })
}

/// Pairs of sides of a closed line that cross.
fn crossings(ring: &[Point]) -> impl Iterator<Item = ()> {
    let next = ring.iter().cycle().skip(1);
    let mut sides: Vec<(Point, Point)> = ring.iter().zip(next).map(|(a, b)| if a.0 <= b.0 { (*a, *b) } else { (*b, *a) }).collect();
    sides.sort_by(|(a, _), (b, _)| a.0.total_cmp(&b.0));
    let left = |a: Point, b: Point, p: Point| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
    let cross =
        move |(a, b): (Point, Point), (c, d): (Point, Point)| left(a, b, c) * left(a, b, d) < 0.0 && left(c, d, a) * left(c, d, b) < 0.0;
    (0..sides.len()).flat_map(move |i| {
        let side = sides[i];
        let beside = sides[i + 1..].iter().take_while(|o| o.0.0 <= side.1.0);
        std::iter::repeat_n((), beside.filter(|o| cross(side, **o)).count())
    })
}

/// Positive for a ring that runs counter-clockwise.
pub fn signed_area(ring: &[Point]) -> f64 {
    let Some(o) = ring.first() else { return 0.0 };
    ring.windows(2).map(|w| (w[0].0 - o.0) * (w[1].1 - o.1) - (w[1].0 - o.0) * (w[0].1 - o.1)).sum::<f64>() / 2.0
}

/// Points along a closed line, no further apart than `step`.
pub fn along(ring: &[Point], step: f64) -> Vec<Point> {
    let points = |(a, b): (&Point, &Point)| {
        let ((x, y), steps) = (*a, (distance(*a, *b) / step).ceil().max(1.0));
        let by = ((b.0 - x) / steps, (b.1 - y) / steps);
        (0..steps as usize).map(move |k| (x + k as f64 * by.0, y + k as f64 * by.1))
    };
    ring.iter().zip(ring.iter().skip(1).chain(ring.first())).flat_map(points).collect()
}

/// Distance of a point from a closed line.
pub fn to_ring(p: Point, ring: &[Point]) -> f64 {
    let next = ring.iter().skip(1).chain(ring.first());
    ring.iter().zip(next).map(|(a, b)| nihilo_geom::point_segment(p, *a, *b)).fold(f64::INFINITY, f64::min)
}

/// Turned counter-clockwise around the origin.
pub fn turned(p: Point, deg: f64) -> Point {
    let (s, c) = nihilo_ir::sin_cos_deg(deg);
    (c * p.0 - s * p.1, s * p.0 + c * p.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_geom::area;

    #[test]
    fn traces() {
        let quarter = arc((2.0, 0.0), (0.0, 2.0), (0.0, 0.0), true);
        let exact = PI * (2.5f64.powi_(2) - 1.5f64.powi_(2)) / 4.0 + PI * 0.25;
        assert!((area(&trace(&quarter, 1.0)) - exact).abs() < 0.01, "{}", area(&trace(&quarter, 1.0)));
        // The other way round it is three quarters.
        let long = arc((2.0, 0.0), (0.0, 2.0), (0.0, 0.0), false);
        let exact = PI * (2.5f64.powi_(2) - 1.5f64.powi_(2)) * 0.75 + PI * 0.25;
        assert!((area(&trace(&long, 1.0)) - exact).abs() < 0.02, "{}", area(&trace(&long, 1.0)));
        let circle = arc((2.0, 0.0), (2.0, 0.0), (0.0, 0.0), true);
        assert!((area(&trace(&circle, 1.0)) - PI * 4.0).abs() < 0.02);
        // Around its own centre the pen leaves a disc.
        let small = arc((0.1, 0.0), (0.1, 0.0), (0.0, 0.0), true);
        assert!((area(&trace(&small, 1.0)) - PI * 0.36).abs() < 0.01);
    }

    #[test]
    fn sweeps() {
        let square = filled(vec![(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)]).unwrap();
        assert!((area(&sweep(&square, (0.0, 0.0), (3.0, 0.0))) - 4.0).abs() < 1e-6);
        assert!((area(&sweep(&square, (0.0, 0.0), (1.0, 1.0))) - 3.0).abs() < 1e-6);
        assert!((area(&sweep(&square, (5.0, 5.0), (5.0, 5.0))) - 1.0).abs() < 1e-6);
    }
}
