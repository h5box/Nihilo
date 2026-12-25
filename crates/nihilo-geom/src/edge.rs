//! The edge of a board whose outline is a polygon with round corners.
//!
//! Everybody else goes on thinking of the rectangle around it: what the outline leaves out of
//! that is a number of convex pieces where there is no board, just as in a cut-out.

use crate::exact::{Circle, Edge, Ring};
use crate::{Point, Shape, cross, dot, length, region, sub};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;

/// How far the pieces may reach into the board where its edge is an arc. Never the other way
/// round, so a distance to them is a distance to the edge or a little less.
const ERROR_MM: f64 = 0.002;
/// Corners that turn by less are no corners, square millimetres of a triangle.
const FLAT_MM2: f64 = 1e-9;

/// An outline that nobody can draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    FewCorners,
    /// The corner lies on the line between its neighbours, or on one of them.
    NoCorner(usize),
    /// The radius of the corner is too large for a side; the radius that both of its ends could have.
    Radius(usize, f64),
    /// Two sides, by the corner where they begin.
    Crossing(usize, usize),
}

/// The line around the board, counter-clockwise. A rectangle has none here.
pub fn ring(b: &BoardSpec) -> Ring {
    let c = &b.outline;
    let corners: Vec<Rounded> = (0..c.len()).map(|i| Rounded::of(c, i)).collect();
    let mut out = Ring::new();
    for (i, r) in corners.iter().enumerate() {
        let circle = Circle { centre: r.centre, radius: c[i].r_mm };
        if r.from != r.to {
            out.push(Edge { from: r.from, to: r.to, arc: Some((circle, r.outward)) });
        }
        let next = corners[(i + 1) % corners.len()].from;
        if length(sub(next, r.to)) > 1e-9 {
            out.push(Edge { from: r.to, to: next, arc: None });
        }
    }
    out
}

/// Where the arc of a corner begins and ends.
struct Rounded {
    from: Point,
    to: Point,
    centre: Point,
    /// Whether the board lies inside of the arc.
    outward: bool,
    /// What the arc takes from both sides.
    takes_mm: f64,
}

impl Rounded {
    fn of(c: &[Corner], i: usize) -> Rounded {
        let [a, p, b] = [i + c.len() - 1, i, i + 1].map(|k| c[k % c.len()].at());
        let unit = |a: Point, b: Point| {
            let (d, l) = (sub(b, a), length(sub(b, a)).max(f64::MIN_POSITIVE));
            (d.0 / l, d.1 / l)
        };
        let (u, v) = (unit(a, p), unit(p, b));
        let (turn, r) = (cross(u, v).atan2_(dot(u, v)), c[i].r_mm);
        let takes = r * (turn.abs() / 2.0).tan_();
        let from = (p.0 - takes * u.0, p.1 - takes * u.1);
        let side = r * turn.signum();
        Rounded {
            from,
            to: (p.0 + takes * v.0, p.1 + takes * v.1),
            centre: (from.0 - side * u.1, from.1 + side * u.0),
            outward: turn > 0.0,
            takes_mm: takes,
        }
    }
}

/// What is wrong with an outline whose corners run counter-clockwise.
pub fn fault(c: &[Corner]) -> Option<Fault> {
    let n = c.len();
    if n < 3 {
        return Some(Fault::FewCorners);
    }
    let at = |i: usize| c[i % n].at();
    let flat = |i: usize| cross(sub(at(i), at(i + n - 1)), sub(at(i + 1), at(i))).abs() < 1e-6;
    if let Some(i) = (0..n).find(|i| flat(*i)) {
        return Some(Fault::NoCorner(i));
    }
    for i in 0..n {
        for k in i + 1..n {
            // Neighbours share a corner and nothing else, for no corner is flat.
            let beside = k == i + 1 || (i == 0 && k == n - 1);
            if !beside && crate::segments(at(i), at(i + 1), at(k), at(k + 1)) < 1e-6 {
                return Some(Fault::Crossing(i, k));
            }
        }
    }
    let round: Vec<Rounded> = (0..n).map(|i| Rounded::of(c, i)).collect();
    for i in 0..n {
        let (k, side) = ((i + 1) % n, length(sub(at(i + 1), at(i))));
        let both = round[i].takes_mm + round[k].takes_mm;
        if both > side + 1e-6 {
            let worst = if round[i].takes_mm >= round[k].takes_mm { i } else { k };
            return Some(Fault::Radius(worst, c[worst].r_mm * side / both));
        }
    }
    None
}

/// The board as a polygon, nowhere larger than it is.
pub fn polygon(b: &BoardSpec) -> Polygon {
    let mut out = Vec::new();
    for e in ring(b) {
        match e.arc {
            // Tangents instead of an arc that bends into the board: their corners lie beyond it.
            Some((c, false)) => {
                let widest = 2.0 * (c.radius / (c.radius + ERROR_MM)).acos_();
                let steps = (e.sweep().abs() / widest).ceil().max(1.0);
                let (half, start) = (e.sweep() / steps / 2.0, (e.from.1 - c.centre.1).atan2_(e.from.0 - c.centre.0));
                let far = c.radius / half.cos_();
                out.push(e.from);
                out.extend((0..steps as usize).map(|k| {
                    let (s, co) = (start + (2 * k + 1) as f64 * half).sin_cos_();
                    (c.centre.0 + far * co, c.centre.1 + far * s)
                }));
            }
            _ => out.extend(e.points(ERROR_MM)),
        }
    }
    out.into()
}

/// The corners by which the cutter of the factory leaves something standing that is not to be there, one for each
/// such place. The outline has no [`fault`].
pub fn unmilled(b: &BoardSpec) -> Vec<usize> {
    if b.outline.is_empty() {
        return Vec::new();
    }
    // What a cutter reaches that runs around outside, and what it leaves standing.
    let (w, h, cutter) = (b.width_mm, b.height_mm, Cutout::CUTTER_MM / 2.0);
    let far = 4.0 * cutter;
    let around: Polygon = vec![(-far, -far), (w + far, -far), (w + far, h + far), (-far, h + far)].into();
    let outside = region::subtract(&[around], &[polygon(b)]);
    let milled = crate::grow(&crate::grow(&outside, -(cutter - 0.01)), cutter);
    let left = region::subtract(&outside, &milled);
    left.iter()
        .filter_map(|left| {
            const UNSEEN_MM2: f64 = 0.005;
            let r = crate::bounds(std::slice::from_ref(left))?;
            let (x, y) = ((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0);
            // The frame around it all has corners as well, which nobody mills.
            let on_board = (0.0..=w).contains(&x) && (0.0..=h).contains(&y);
            if !on_board || crate::area(std::slice::from_ref(left)) <= UNSEEN_MM2 {
                return None;
            }
            // Of two as near, the first one, whatever the last digits say.
            let far = |c: &Corner| ((c.x_mm - x).hypot_(c.y_mm - y) * 100.0).round();
            (0..b.outline.len()).min_by(|i, k| far(&b.outline[*i]).total_cmp(&far(&b.outline[*k])))
        })
        .collect()
}

/// The convex pieces that are missing between the outline and the rectangle around it. None for
/// an outline with a [`fault`].
pub fn missing(b: &BoardSpec) -> Vec<Shape> {
    if b.outline.is_empty() || fault(&b.outline).is_some() {
        return Vec::new();
    }
    let whole: Polygon = vec![(0.0, 0.0), (b.width_mm, 0.0), (b.width_mm, b.height_mm), (0.0, b.height_mm)].into();
    let left = region::subtract(&[whole], &[polygon(b)]);
    let convex = |p: &Polygon| {
        let (points, triangles) = region::triangulate(p);
        merged(triangles.into_iter().map(|t| t.map(|i| points[i as usize]).to_vec()).collect())
    };
    left.iter().flat_map(convex).map(Shape::convex).collect()
}

/// Joins neighbours as long as what comes out is convex.
fn merged(mut all: Vec<Vec<Point>>) -> Vec<Vec<Point>> {
    let mut i = 0;
    while i < all.len() {
        match (i + 1..all.len()).find_map(|k| joined(&all[i], &all[k]).map(|both| (k, both))) {
            Some((k, both)) => {
                all[i] = both;
                all.remove(k);
            }
            None => i += 1,
        }
    }
    all
}

/// Two counter-clockwise rings with a side in common as one, if that is convex.
fn joined(a: &[Point], b: &[Point]) -> Option<Vec<Point>> {
    let (n, m) = (a.len(), b.len());
    let shared = (0..n).find_map(|i| (0..m).find(|k| a[i] == b[(k + 1) % m] && a[(i + 1) % n] == b[*k]).map(|k| (i, k)));
    let (i, k) = shared?;
    // From behind the common side once around `a`, then around `b` without its ends.
    let mut out: Vec<Point> = (1..=n).map(|j| a[(i + j) % n]).collect();
    out.extend((2..m).map(|j| b[(k + j) % m]));
    let len = out.len();
    let bends = |j: usize| cross(sub(out[(j + 1) % len], out[j]), sub(out[(j + 2) % len], out[(j + 1) % len]));
    (0..len).all(|j| bends(j) > -FLAT_MM2).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{area, grow, intersect, subtract, union};

    fn board(corners: &[(f64, f64, f64)]) -> BoardSpec {
        let outline: Vec<Corner> = corners.iter().map(|&(x_mm, y_mm, r_mm)| Corner { x_mm, y_mm, r_mm }).collect();
        let most = |f: fn(&Corner) -> f64| outline.iter().map(f).fold(0.0, f64::max);
        BoardSpec { width_mm: most(|c| c.x_mm), height_mm: most(|c| c.y_mm), corner_mm: 0.0, outline, ..BoardSpec::default() }
    }

    /// An L with a round inner corner, and one side at a slant.
    fn angle() -> BoardSpec {
        board(&[(0.0, 0.0, 3.0), (60.0, 0.0, 0.0), (60.0, 20.0, 5.0), (25.0, 20.0, 4.0), (20.0, 50.0, 0.0), (0.0, 50.0, 2.0)])
    }

    #[test]
    fn a_ring_is_closed_and_as_large_as_by_hand() {
        let b = board(&[(0.0, 0.0, 3.0), (60.0, 0.0, 0.0), (60.0, 20.0, 5.0), (25.0, 20.0, 4.0), (25.0, 50.0, 0.0), (0.0, 50.0, 2.0)]);
        let ring = ring(&b);
        for (i, e) in ring.iter().enumerate() {
            let next = ring[(i + 1) % ring.len()].from;
            assert!(length(sub(e.to, next)) < 1e-9, "{i}");
            if let Some((c, _)) = e.arc {
                assert!((length(sub(e.from, c.centre)) - c.radius).abs() < 1e-9 && (length(sub(e.to, c.centre)) - c.radius).abs() < 1e-9);
            }
        }
        // A corner of 90 degrees loses r2 - pi r2 / 4; one that points inwards gains it.
        let lost = (9.0 + 25.0 - 16.0 + 4.0) * (1.0 - std::f64::consts::FRAC_PI_4);
        let size = crate::exact::Area { outer: ring, holes: Vec::new() }.size();
        assert!((size - (60.0 * 20.0 + 25.0 * 30.0 - lost)).abs() < 1e-9, "{size}");
        let drawn = area(&[polygon(&b)]);
        assert!(drawn < size && size - drawn < 0.05, "{drawn} of {size}");
    }

    #[test]
    fn the_pieces_and_the_board_fill_the_rectangle() {
        let b = angle();
        let pieces: Vec<Polygon> = missing(&b).iter().map(|s| s.polygon(1e-4).into()).collect();
        let (gone, own) = (union(&pieces, &[]), polygon(&b));
        assert!(area(&intersect(&gone, std::slice::from_ref(&own))) < 1e-3);
        assert!((area(&gone) + area(&[own]) - 60.0 * 50.0).abs() < 1e-3);
        // They do not lie on one another, and there are not too many of them.
        assert!((pieces.iter().map(|p| area(std::slice::from_ref(p))).sum::<f64>() - area(&gone)).abs() < 1e-3);
        assert!(pieces.len() < 80, "{}", pieces.len());
    }

    /// Distances to the pieces are those to the edge: compared with what grows.
    #[test]
    fn distances_to_the_edge() {
        let b = angle();
        let gone: Vec<Polygon> = missing(&b).iter().map(|s| s.grown(1.0).polygon(1e-4).into()).collect();
        let far: Polygon = vec![(-5.0, -5.0), (65.0, -5.0), (65.0, 55.0), (-5.0, 55.0)].into();
        let inside = |p: &[Polygon]| intersect(p, &[vec![(1.0, 1.0), (59.0, 1.0), (59.0, 49.0), (1.0, 49.0)].into()]);
        let left = inside(&subtract(std::slice::from_ref(&far), &gone));
        let shrunk = inside(&grow(&[polygon(&b)], -1.0));
        let differ = area(&subtract(&left, &shrunk)) + area(&subtract(&shrunk, &left));
        assert!(differ < 0.3, "{differ}");
    }

    #[test]
    fn faults_are_found() {
        let of = |c: &[(f64, f64, f64)]| fault(&board(c).outline);
        assert_eq!(fault(&angle().outline), None);
        assert_eq!(of(&[(0.0, 0.0, 0.0), (9.0, 0.0, 0.0)]), Some(Fault::FewCorners));
        assert_eq!(of(&[(0.0, 0.0, 0.0), (9.0, 0.0, 0.0), (20.0, 0.0, 0.0), (9.0, 9.0, 0.0)]), Some(Fault::NoCorner(1)));
        assert_eq!(of(&[(0.0, 0.0, 0.0), (9.0, 9.0, 0.0), (9.0, 0.0, 0.0), (0.0, 9.0, 0.0)]), Some(Fault::Crossing(0, 2)));
        let round = of(&[(0.0, 0.0, 6.0), (10.0, 0.0, 6.0), (10.0, 30.0, 0.0), (0.0, 30.0, 0.0)]);
        assert!(matches!(round, Some(Fault::Radius(0, r)) if (r - 5.0).abs() < 1e-9), "{round:?}");
    }
}
