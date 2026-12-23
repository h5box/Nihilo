//! KiCad stores a filled area as one outline. A hole becomes part of it through a
//! slit without width that leads to it from the left.

use nihilo_geom::Point;
use nihilo_ir::Polygon;

/// The outline of a polygon, with a slit to every hole.
pub fn one_outline(p: &Polygon) -> Vec<Point> {
    let mut holes: Vec<(usize, &Vec<Point>)> = p.holes.iter().filter(|h| !h.is_empty()).map(|h| (leftmost(h), h)).collect();
    // From left to right: what a slit runs into on its way to the left is then
    // already part of the outline.
    holes.sort_by(|(i, a), (k, b)| a[*i].0.total_cmp(&b[*k].0).then(a[*i].1.total_cmp(&b[*k].1)));
    let mut ring = p.outer.clone();
    for (first, hole) in holes {
        let from = hole[first];
        let Some((side, end)) = to_the_left(&ring, from) else { continue };
        let around = hole[first..].iter().chain(&hole[..=first]).copied();
        let slit: Vec<Point> = std::iter::once(end).chain(around).chain([end]).collect();
        ring.splice(side + 1..side + 1, slit);
    }
    ring
}

fn leftmost(ring: &[Point]) -> usize {
    let before = |a: Point, b: Point| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)).is_lt();
    (0..ring.len()).fold(0, |best, i| if before(ring[i], ring[best]) { i } else { best })
}

/// The side of the ring that a line from `p` to the left meets first, and where.
fn to_the_left(ring: &[Point], p: Point) -> Option<(usize, Point)> {
    let mut best: Option<(usize, Point)> = None;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a.1 > p.1) == (b.1 > p.1) {
            continue;
        }
        let x = a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0);
        if x <= p.0 && best.is_none_or(|(_, q)| x > q.0) {
            best = Some((i, (x, p.1)));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_geom::{Shape, area, contains, subtract};

    #[test]
    fn a_plate_with_holes() {
        let plate = vec![Polygon::from(vec![(0.0, 0.0), (30.0, 0.0), (30.0, 20.0), (0.0, 20.0)])];
        let holes: Vec<Polygon> = (0..60)
            .map(|i| (1.5 + 3.0 * f64::from(i % 10), 2.0 + 3.0 * f64::from(i / 10) + 0.1 * f64::from(i % 7)))
            .map(|c| Shape::rect(c, (1.6, 1.0), 17.0 * c.0, 0.3).polygon(0.01).into())
            .collect();
        let cut = subtract(&plate, &holes);
        assert_eq!((cut.len(), cut[0].holes.len()), (1, 60));
        let ring = one_outline(&cut[0]);
        let points = cut[0].outer.len() + cut[0].holes.iter().map(Vec::len).sum::<usize>();
        assert_eq!(ring.len(), points + 3 * 60);
        let one = [Polygon::from(ring)];
        assert!((area(&one) - area(&cut)).abs() < 1e-9);
        for i in 0..600 {
            let p = (0.05 * f64::from(i), 0.0317 * f64::from(i) + 0.4);
            assert_eq!(contains(&one, p), contains(&cut, p), "{p:?}");
        }
    }
}
