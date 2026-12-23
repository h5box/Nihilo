//! Areas made of polygons.

use crate::{Point, Rect, Shape, TOLERANCE_MM, cross, point_segment, segments, sub};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::Overlay;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::i_float::int::point::IntPoint;
use i_triangle::int::triangulatable::IntTriangulatable;
use nihilo_ir::Polygon;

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
    let rim: Vec<Polygon> = edges(&a)
        .map(|(p, q)| Shape::stroke(p, q, 2.0 * by.abs()).polygon(TOLERANCE_MM).into())
        .collect();
    if by > 0.0 { union(&a, &rim) } else { subtract(&a, &rim) }
}

/// All sides of all rings.
pub fn edges(a: &[Polygon]) -> impl Iterator<Item = (Point, Point)> + '_ {
    let rings = a.iter().flat_map(|p| std::iter::once(&p.outer).chain(&p.holes));
    rings.flat_map(|r| (0..r.len()).map(move |i| (r[i], r[(i + 1) % r.len()])))
}

/// Of polygons that do not overlap.
pub fn area(a: &[Polygon]) -> f64 {
    edges(a).map(|(p, q)| cross(p, q)).sum::<f64>() / 2.0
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
    let first = |p: &[Polygon]| p.first().and_then(|p| p.outer.first()).copied();
    let (Some(pa), Some(pb)) = (first(a), first(b)) else { return f64::INFINITY };
    if contains(a, pb) || contains(b, pa) {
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

/// Cuts a polygon into triangles, counter-clockwise, without adding points.
pub fn triangulate(p: &Polygon) -> (Vec<Point>, Vec<[u32; 3]>) {
    let t = rings(std::slice::from_ref(p)).triangulate().into_triangulation::<u32>();
    let points = t.points.into_iter().map(from_grid).collect();
    (points, t.indices.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect())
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
        let dumbbell = union(&[square(0.0, 0.0, 2.0), square(4.0, 0.0, 2.0)], &[vec![(1.0, 0.8), (5.0, 0.8), (5.0, 1.2), (1.0, 1.2)].into()]);
        assert_eq!(dumbbell.len(), 1);
        assert_eq!(grow(&grow(&dumbbell, -0.25), 0.25).len(), 2);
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
