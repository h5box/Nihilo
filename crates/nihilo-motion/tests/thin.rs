//! Shapes with fewer triangles than they had.

use nihilo_motion::film::Skin;
use nihilo_motion::space::*;

/// A hollow ball of many triangles with fewer, whose wall is thinner than a triangle is long: still closed, still hollow, and nowhere further
/// from where it was than is said.
#[test]
fn a_large_skin_is_thinned() {
    let (rows, columns) = (200, 400);
    let at = |radius: f64, r: usize, c: usize| {
        let (up, round) = (std::f64::consts::PI * r as f64 / rows as f64, std::f64::consts::TAU * (c % columns) as f64 / columns as f64);
        let (s, k) = up.sin_cos();
        [radius * s * round.cos(), radius * s * round.sin(), radius * k]
    };
    let id = |r: usize, c: usize| (r * columns + c % columns) as u32;
    let square = |r, c| [[id(r, c), id(r + 1, c), id(r + 1, c + 1)], [id(r, c), id(r + 1, c + 1), id(r, c + 1)]];
    let (mut corners, mut triangles): (Vec<V3>, Vec<[u32; 3]>) = Default::default();
    for (radius, inside) in [(50.0, false), (49.5, true)] {
        let first = corners.len() as u32;
        corners.extend((0..=rows).flat_map(|r| (0..columns).map(move |c| at(radius, r, c))));
        let faces = (0..rows).flat_map(|r| (0..columns).flat_map(move |c| square(r, c)));
        triangles.extend(faces.map(|[a, b, c]| if inside { [a, c, b] } else { [a, b, c] }.map(|v| v + first)));
    }
    let (same, none) = Skin::thinned(&corners, &triangles, usize::MAX);
    assert!(none == 0.0 && same == Skin::new(&corners, &triangles));
    let (thin, far) = Skin::thinned(&corners, &triangles, 4_000);
    let count = thin.triangles.len() / 3;
    assert!((3_500..=4_000).contains(&count) && far > 0.0 && far < 1.0, "{count} triangles, {far} mm");
    let mut edges = std::collections::BTreeMap::<(u32, u32), [i64; 2]>::new();
    let (at, mut hold) = (thin.corners_mm(), 0.0);
    for t in thin.faces() {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            edges.entry((a.min(b), a.max(b))).or_default()[usize::from(a < b)] += 1;
        }
        let [a, b, c] = t.map(|v| at[v as usize]);
        hold += dot(a, cross(b, c)) / 6.0;
    }
    assert!(edges.values().all(|n| *n == [1, 1]), "it has a hole, or two of its walls are one");
    let ball = |r: f64| 4.0 / 3.0 * std::f64::consts::PI * r.powi(3);
    let wall = ball(50.0) - ball(49.5);
    assert!((hold - wall).abs() < 0.05 * wall, "a wall of {hold} mm3 instead of {wall}");
    let off = at.iter().map(|p| dot(*p, *p).sqrt()).map(|r| (r - 50.0).abs().min((r - 49.5).abs())).fold(0.0, f64::max);
    assert!(off < far + 0.01, "{off} mm away, not {far} mm");
}
