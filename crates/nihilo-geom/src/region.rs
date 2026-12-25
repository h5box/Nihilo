//! Areas made of polygons.

use crate::{Point, Rect, Shape, TOLERANCE_MM, cross, point_segment, segments, sub};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::Overlay;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::i_float::int::point::IntPoint;
use i_triangle::int::triangulatable::IntTriangulatable;
use nihilo_ir::Polygon;
use nihilo_ir::math::Exact as _;

/// Steps per millimetre: one nanometre.
const SCALE: f64 = 1e6;

pub(crate) fn to_grid(p: Point) -> IntPoint<i64> {
    IntPoint::new((p.0 * SCALE).round() as i64, (p.1 * SCALE).round() as i64)
}

pub(crate) fn from_grid(p: IntPoint<i64>) -> Point {
    (p.x as f64 / SCALE, p.y as f64 / SCALE)
}

fn rings(polygons: &[Polygon]) -> Vec<Vec<IntPoint<i64>>> {
    let ring = |r: &Vec<Point>| r.iter().copied().map(to_grid).collect();
    polygons.iter().flat_map(|p| std::iter::once(&p.outer).chain(&p.holes)).map(ring).collect()
}

fn combine(a: &[Polygon], b: &[Polygon], rule: OverlayRule) -> Vec<Polygon> {
    let shapes = Overlay::<i64>::from_subj_and_clip(&rings(a), &rings(b)).overlay(rule, FillRule::NonZero);
    let polygon = |shape: Vec<Vec<IntPoint<i64>>>| {
        let mut rings = shape.into_iter().map(|r| r.into_iter().map(from_grid).collect());
        Polygon { outer: rings.next().unwrap_or_default(), holes: rings.collect() }
    };
    shapes.into_iter().map(polygon).collect()
}

/// Everything in `a` or `b`. Polygons may overlap in the arguments of all these
/// functions; those in the result never do.
pub fn union(a: &[Polygon], b: &[Polygon]) -> Vec<Polygon> {
    combine(a, b, OverlayRule::Union)
}

/// `a` without `b`.
pub fn subtract(a: &[Polygon], b: &[Polygon]) -> Vec<Polygon> {
    combine(a, b, OverlayRule::Difference)
}

pub fn intersect(a: &[Polygon], b: &[Polygon]) -> Vec<Polygon> {
    combine(a, b, OverlayRule::Intersect)
}

/// Everything closer than `by` to `a`, with round corners. A negative `by` takes
/// away what is closer than that to the outside. Curves err by
/// [`TOLERANCE_MM`], always to the side of growing, or shrinking, too much.
pub fn grow(a: &[Polygon], by: f64) -> Vec<Polygon> {
    let a = union(a, &[]);
    let r = by.abs();
    if r == 0.0 {
        return a;
    }
    // Each side sweeps a strip on the side where the area changes, up to the
    // tangents that round off the corner at its end. Strips share their corner
    // points, so an arc keeps its number of points.
    let step = 2.0 * (r / (r + TOLERANCE_MM)).acos_();
    let mut strips: Vec<Polygon> = Vec::new();
    for ring in a.iter().flat_map(|p| std::iter::once(&p.outer).chain(&p.holes)) {
        let n = ring.len();
        let normal = |i: usize| {
            let d = sub(ring[(i + 1) % n], ring[i]);
            let l = by.signum() / crate::length((d.0, d.1));
            (d.1 * l, -d.0 * l)
        };
        // Around corner `i`: the points that end the strip before it, and the
        // first one of the strip after it.
        let corner = |i: usize| -> (Vec<Point>, Point) {
            let (q, m, k) = (ring[i], normal((i + n - 1) % n), normal(i));
            let turn = cross(m, k).atan2_(m.0 * k.0 + m.1 * k.1);
            if turn * by <= 0.0 {
                return (vec![(q.0 + r * m.0, q.1 + r * m.1)], (q.0 + r * k.0, q.1 + r * k.1));
            }
            let steps = (turn.abs() / step).ceil();
            let (start, half) = (m.1.atan2_(m.0), turn / steps / 2.0);
            let far = r / half.cos_();
            let tangents = (0..steps as usize).map(|j| start + (2 * j + 1) as f64 * half);
            let rim: Vec<Point> = tangents.map(|t| (q.0 + far * t.cos_(), q.1 + far * t.sin_())).collect();
            let last = rim[rim.len() - 1];
            (rim, last)
        };
        let corners: Vec<(Vec<Point>, Point)> = (0..n).map(corner).collect();
        for i in 0..n {
            let j = (i + 1) % n;
            let mut strip = vec![ring[i], corners[i].1];
            strip.extend(&corners[j].0);
            strip.push(ring[j]);
            if by < 0.0 {
                strip.reverse();
            }
            strips.push(strip.into());
        }
    }
    // Rounding to the grid leaves crumbs of a few square nanometres between strips.
    let crumb = |ring: &Vec<Point>| ring_area(ring).abs() < 1e-6;
    let mut out = if by > 0.0 { union(&a, &strips) } else { subtract(&a, &strips) };
    out.retain(|p| !crumb(&p.outer));
    out.iter_mut().for_each(|p| p.holes.retain(|h| !crumb(h)));
    out
}

/// All sides of all rings.
pub fn edges(a: &[Polygon]) -> impl Iterator<Item = (Point, Point)> + '_ {
    let rings = a.iter().flat_map(|p| std::iter::once(&p.outer).chain(&p.holes));
    rings.flat_map(|r| (0..r.len()).map(move |i| (r[i], r[(i + 1) % r.len()])))
}

/// Of polygons that do not overlap.
pub fn area(a: &[Polygon]) -> f64 {
    a.iter().flat_map(|p| std::iter::once(&p.outer).chain(&p.holes)).map(|r| ring_area(r)).sum()
}

/// Positive for a ring that runs counter-clockwise.
fn ring_area(r: &[Point]) -> f64 {
    let Some(o) = r.first() else { return 0.0 };
    r.windows(2).map(|w| cross(sub(w[0], *o), sub(w[1], *o))).sum::<f64>() / 2.0
}

/// Whether the point is inside or on the rim.
pub fn contains(a: &[Polygon], p: Point) -> bool {
    let mut inside = false;
    for (s, t) in edges(a) {
        if point_segment(p, s, t) < 1e-9 {
            return true;
        }
        if (s.1 > p.1) != (t.1 > p.1) {
            let right = cross(sub(t, s), sub(p, s)) > 0.0;
            inside ^= right == (t.1 > s.1);
        }
    }
    inside
}

/// Gap between an area and a shape, 0 where they touch or overlap.
pub fn distance(a: &[Polygon], s: &Shape) -> f64 {
    let Some(inner) = s.polygon(TOLERANCE_MM).first().copied() else { return f64::INFINITY };
    if contains(a, inner) {
        return 0.0;
    }
    edges(a).map(|(p, q)| s.distance_to_segment(p, q)).fold(f64::INFINITY, f64::min)
}

/// Gap between two areas, 0 where they touch or overlap.
pub fn gap(a: &[Polygon], b: &[Polygon]) -> f64 {
    // One of them can lie inside of the other without touching its rim.
    let holds = |a: &[Polygon], b: &[Polygon]| b.iter().filter_map(|p| p.outer.first()).any(|p| contains(a, *p));
    if holds(a, b) || holds(b, a) {
        return 0.0;
    }
    let mut best = f64::INFINITY;
    for (p, q) in edges(a) {
        for (s, t) in edges(b) {
            best = best.min(segments(p, q, s, t));
        }
    }
    best
}

pub fn bounds(a: &[Polygon]) -> Option<Rect> {
    Rect::around(a.iter().flat_map(|p| p.outer.iter().copied()))
}

/// Cuts a polygon into triangles, counter-clockwise, without adding points. Those in the
/// middle of a straight side are left out.
pub fn triangulate(p: &Polygon) -> (Vec<Point>, Vec<[u32; 3]>) {
    let t = rings(std::slice::from_ref(p)).triangulate().into_triangulation::<u32>();
    let points = t.points.into_iter().map(from_grid).collect();
    (points, t.indices.as_chunks().0.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Random;
    use std::f64::consts::PI;

    fn square(x: f64, y: f64, size: f64) -> Polygon {
        vec![(x, y), (x + size, y), (x + size, y + size), (x, y + size)].into()
    }

    #[test]
    fn no_gap_to_what_lies_inside() {
        let (a, b) = ([square(0.0, 0.0, 4.0)], [square(9.0, 0.0, 1.0), square(1.0, 1.0, 1.0)]);
        assert_eq!((gap(&a, &b), gap(&b, &a)), (0.0, 0.0));
        assert_eq!((gap(&a, &b[..1]), gap(&a, &[])), (5.0, f64::INFINITY));
    }

    #[test]
    fn set_operations() {
        let (a, b) = ([square(0.0, 0.0, 4.0)], [square(1.0, 1.0, 1.0), square(3.0, 3.0, 4.0)]);
        assert_eq!(area(&union(&a, &b)), 16.0 + 16.0 - 1.0);
        assert_eq!(area(&intersect(&a, &b)), 1.0 + 1.0);
        let rest = subtract(&a, &b);
        assert_eq!(area(&rest), 14.0);
        assert_eq!((rest.len(), rest[0].holes.len()), (1, 1));
        assert!(contains(&rest, (0.5, 0.5)) && !contains(&rest, (1.5, 1.5)) && contains(&rest, (1.0, 1.0)));
        assert_eq!(distance(&rest, &Shape::disc((1.5, 1.5), 0.5)), 0.25);
        assert_eq!(distance(&rest, &Shape::disc((0.5, 0.5), 0.1)), 0.0);
        assert_eq!(gap(&[square(0.0, 0.0, 1.0)], &[square(3.0, 0.0, 1.0)]), 2.0);
        assert_eq!(gap(&[square(0.0, 0.0, 4.0)], &[square(1.0, 1.0, 1.0)]), 0.0);
        assert!(union(&[], &[]).is_empty());
    }

    #[test]
    fn growing_rounds_corners() {
        let a = [square(0.0, 0.0, 10.0)];
        let grown = area(&grow(&a, 1.0));
        let exact = 100.0 + 40.0 + PI;
        assert!(grown >= exact - 1e-6 && grown < exact + 0.01, "{grown} {exact}");
        assert!((area(&grow(&a, -1.0)) - 64.0).abs() < 1e-3);
        // A neck of 0.4 mm goes, the bodies stay.
        let dumbbell =
            union(&[square(0.0, 0.0, 2.0), square(4.0, 0.0, 2.0)], &[vec![(1.0, 0.8), (5.0, 0.8), (5.0, 1.2), (1.0, 1.2)].into()]);
        assert_eq!(dumbbell.len(), 1);
        assert_eq!(grow(&grow(&dumbbell, -0.25), 0.25).len(), 2);
    }

    #[test]
    fn growing_keeps_its_distance() {
        let points = |a: &[Polygon]| edges(a).count();
        let mut r = Random::new(11);
        for _ in 0..12 {
            let holes: Vec<Polygon> = (0..14)
                .map(|i| {
                    let at = (r.within(1.0, 9.0), r.within(1.0, 9.0));
                    let to = (at.0 + r.within(-3.0, 3.0), at.1 + r.within(-3.0, 3.0));
                    match i % 3 {
                        0 => Shape::disc(at, r.within(0.3, 2.0)),
                        1 => Shape::rect(at, (r.within(0.3, 3.0), r.within(0.3, 3.0)), r.within(0.0, 90.0), 0.1),
                        _ => Shape::stroke(at, to, 0.3),
                    }
                })
                .map(|s| s.polygon(TOLERANCE_MM).into())
                .collect();
            let a = subtract(&[square(0.0, 0.0, 10.0)], &holes);
            for by in [0.1f64, 0.35, -0.1, -0.25] {
                let g = grow(&a, by);
                assert!(points(&g) < points(&a) + 200, "{} {}", points(&g), points(&a));
                assert!(g.iter().all(|p| area(std::slice::from_ref(p)) > 1e-6));
                for (p, q) in edges(&g) {
                    for t in [0.0, 0.31, 0.5, 0.77] {
                        let x = (p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1));
                        let d = edges(&a).map(|(s, t)| point_segment(x, s, t)).fold(f64::INFINITY, f64::min);
                        assert!(d > by.abs() - 2e-6 && d < by.abs() + TOLERANCE_MM + 2e-6, "{by} {d}");
                    }
                }
            }
        }
    }

    #[test]
    fn areas_add_up() {
        let mut r = Random::new(5);
        for _ in 0..60 {
            let mut some = |n: u64| -> Vec<Polygon> {
                let one = |r: &mut Random| {
                    let at = (r.within(0.0, 10.0), r.within(0.0, 10.0));
                    let size = (r.within(0.1, 4.0), r.within(0.1, 4.0));
                    Shape::rect(at, size, r.within(0.0, 360.0), r.within(0.0, 1.0)).polygon(0.01).into()
                };
                (0..n).map(|_| one(&mut r)).collect()
            };
            let (a, b) = (some(12), some(9));
            let (either, both) = (union(&a, &b), intersect(&a, &b));
            let (only_a, only_b) = (subtract(&a, &b), subtract(&b, &a));
            let sum = area(&only_a) + area(&only_b) + area(&both);
            assert!((area(&either) - sum).abs() < 1e-4, "{} {sum}", area(&either));
            // Triangles cover exactly the polygons and use only their corners.
            for p in &either {
                let (points, triangles) = triangulate(p);
                let corner = |i: u32| points[i as usize];
                let each = |t: &[u32; 3]| cross(sub(corner(t[1]), corner(t[0])), sub(corner(t[2]), corner(t[0]))) / 2.0;
                assert!(triangles.iter().all(|t| each(t) >= 0.0));
                let total: f64 = triangles.iter().map(each).sum();
                assert!((total - area(std::slice::from_ref(p))).abs() < 1e-6);
                assert_eq!(points.len(), p.outer.len() + p.holes.iter().map(Vec::len).sum::<usize>());
            }
        }
    }
}
