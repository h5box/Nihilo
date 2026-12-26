//! The room that something takes while it moves, as one closed body for whoever draws something around it.

use crate::Mesh;
use crate::grid::{FAR, Grid};
use crate::making::spots;
use crate::rays::{Rays, V, add, cross, dot, scale, sub, unit};
use nihilo_ir::math::Exact as _;
use nihilo_ir::solid::Pose;
use std::collections::BTreeMap;
use std::f64::consts::TAU;

/// So many cells lie between a hinge and what goes farthest around it, or half of them along the way of a slide; none is finer than this.
const CELLS: f64 = 100.0;
const CELL_MM: f64 = 2.0;
/// How far the surface lies from the middle of a filled cell, in cells. What fills it lies at most 0.87 from there, half the
/// diagonal, and was looked at every half cell, which is 0.43 more: nothing looks out.
const AROUND: f64 = 1.4;

/// How something moves, in the axes of what it moves in: about or along an axis, in degrees or millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    Turns { at_mm: V, axis: V, from: f64, to: f64 },
    Slides { axis: V, from: f64, to: f64 },
}

/// The room of some meshes on their way, closed, and how far it goes beyond what they need at most, mm. None for nothing.
pub fn swept(all: &[Mesh], way: Way) -> Option<(Mesh, f64)> {
    let all: Vec<&Mesh> = all.iter().filter(|m| !m.triangles.is_empty()).collect();
    if all.is_empty() {
        return None;
    }
    let (grid, mut cells) = match way {
        Way::Slides { axis, from, to } => slid(&all, unit(axis), from.min(to), from.max(to)),
        Way::Turns { at_mm, axis, from, to } => turned(&all, at_mm, unit(axis), from.min(to), from.max(to)),
    };
    grid.away(&mut cells, FAR);
    let level = |i: usize| f64::from(cells[i]).sqrt() - AROUND;
    Some((surface(&grid, level), (AROUND + 1.3) * grid.cell))
}

fn around(ends: impl Iterator<Item = V>) -> (V, V) {
    ends.fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), |(low, high), p| {
        ([0, 1, 2].map(|i| low[i].min(p[i])), [0, 1, 2].map(|i| high[i].max(p[i])))
    })
}

fn slid(all: &[&Mesh], axis: V, from: f64, to: f64) -> (Grid, Vec<f32>) {
    let corners = || all.iter().flat_map(|m| &m.corners);
    let ends = around([from, to].iter().flat_map(|by| corners().map(move |c| add(*c, scale(axis, *by)))));
    let cell = (sub(ends.1, ends.0).into_iter().fold(0.0, f64::max) / (2.0 * CELLS)).max(CELL_MM);
    let grid = Grid::around(ends, cell, 3.0 * cell);
    let mut cells = vec![FAR; grid.len()];
    let steps = ((to - from) / cell).ceil().max(1.0) as usize;
    for i in 0..=steps {
        let [x, y, z] = scale(axis, from + (to - from) * i as f64 / steps as f64);
        all.iter().for_each(|m| grid.fill(&(*m).clone().placed(&Pose::at(x, y, z)), &mut cells));
    }
    (grid, cells)
}

/// Rings around the axis: what fills one at some angle goes along it as far as the hinge does. So the meshes are looked at only once.
fn turned(all: &[&Mesh], origin: V, axis: V, from: f64, to: f64) -> (Grid, Vec<f32>) {
    // Two directions across the axis.
    let side = if axis[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let u = unit(cross(axis, side));
    let v = cross(axis, u);
    // Across, across and along.
    let own = |p: V| {
        let p = sub(p, origin);
        [dot(p, u), dot(p, v), dot(p, axis)]
    };
    let away = |p: V| (p[0] * p[0] + p[1] * p[1]).sqrt();
    let corners: Vec<V> = all.iter().flat_map(|m| &m.corners).map(|c| own(*c)).collect();
    let (low, high) = around(corners.iter().copied());
    let far = corners.iter().map(|c| away(*c)).fold(0.0, f64::max);
    let cell = (far / CELLS).max(CELL_MM);
    let fine = cell / 2.0;
    let rows = (far / fine).ceil() as usize + 1;
    let layers = ((high[2] - low[2]) / fine).ceil() as usize + 1;
    // So many places on a ring, none farther from the next than `fine`.
    let places = |row: usize| (TAU * row as f64).ceil().max(1.0) as usize;
    let mut full: Vec<Vec<bool>> = (0..rows).map(|r| vec![false; places(r) * layers]).collect();
    let layer = |z: f64| (((z - low[2]) / fine).round().max(0.0) as usize).min(layers - 1);
    for m in all {
        let owners = vec![(0, 0); m.triangles.len()];
        for p in m.corners.iter().copied().chain(spots(m, &owners, fine).iter().map(|s| s.at)).map(own) {
            let row = ((away(p) / fine).round() as usize).min(rows - 1);
            let n = places(row);
            let place = (p[1].atan2_(p[0]).rem_euclid(TAU) / TAU * n as f64).round() as usize % n;
            full[row][place * layers + layer(p[2])] = true;
        }
        let turned = Mesh { corners: m.corners.iter().map(|c| own(*c)).collect(), triangles: m.triangles.clone() };
        let rays = Rays::new(&turned);
        for (row, full) in full.iter_mut().enumerate() {
            let n = places(row);
            for place in 0..n {
                let (s, c) = (TAU * (place as f64 + 0.0137) / n as f64).sin_cos_();
                let r = (row as f64 + 0.0171) * fine;
                for run in rays.inside([r * c, r * s, 0.0], 2) {
                    let [a, b] = run.map(|z| (z - low[2]) / fine);
                    for z in a.ceil().max(0.0) as usize..=(b.floor().max(0.0) as usize).min(layers - 1) {
                        full[place * layers + z] = true;
                    }
                }
            }
        }
    }
    // The whole disc: cheaper than to find out how much of it is needed, and what is empty costs nothing in the file.
    let disc: Vec<V> = [low[2], high[2]]
        .iter()
        .flat_map(|z| [[far, far], [-far, far], [far, -far], [-far, -far]].map(|[x, y]| [x, y, *z]))
        .map(|p| add(origin, add(add(scale(u, p[0]), scale(v, p[1])), scale(axis, p[2]))))
        .collect();
    let grid = Grid::around(around(disc.into_iter()), cell, 3.0 * cell);
    let mut cells = vec![FAR; grid.len()];
    for (row, full) in full.iter().enumerate() {
        let n = places(row);
        let step = 360.0 / n as f64;
        let (back, on) = ((from / step).floor() as i64, (to / step).ceil() as i64);
        for z in 0..layers {
            // How many are full before each place, twice around.
            let mut before = vec![0u32; 2 * n + 1];
            for i in 0..2 * n {
                before[i + 1] = before[i] + u32::from(full[i % n * layers + z]);
            }
            if before[n] == 0 {
                continue;
            }
            for place in 0..n {
                // It gets here from any place that is `back` to `on` before it.
                let first = (place as i64 - on).rem_euclid(n as i64) as usize;
                let count = ((on - back + 1) as usize).min(n);
                if before[first + count] == before[first] {
                    continue;
                }
                let (s, c) = (TAU * place as f64 / n as f64).sin_cos_();
                let r = row as f64 * fine;
                let p = add(scale(u, r * c), add(scale(v, r * s), scale(axis, low[2] + z as f64 * fine)));
                cells[grid.nearest(add(origin, p))] = 0.0;
            }
        }
    }
    (grid, cells)
}

/// Six tetrahedra around the diagonal of a cell, which fit those of the cells beside it.
const PARTS: [[usize; 4]; 6] = [[0, 1, 3, 7], [0, 3, 2, 7], [0, 2, 6, 7], [0, 6, 4, 7], [0, 4, 5, 7], [0, 5, 1, 7]];

/// Where a function on the grid is 0, closed, its outside where it is above. It is above at all ends of the grid.
fn surface(grid: &Grid, level: impl Fn(usize) -> f64) -> Mesh {
    let mut out = Mesh::default();
    // A corner for each edge that the surface cuts.
    let mut known: BTreeMap<(usize, usize), u32> = BTreeMap::new();
    let [x, y, z] = grid.count;
    for (i, j, k) in (0..x - 1).flat_map(|i| (0..y - 1).flat_map(move |j| (0..z - 1).map(move |k| (i, j, k)))) {
        let corner = |c: usize| grid.index([i + (c & 1), j + (c >> 1 & 1), k + (c >> 2)]);
        let at: [usize; 8] = std::array::from_fn(corner);
        let inside = at.map(|a| level(a) < 0.0);
        if inside.iter().all(|v| *v) || inside.iter().all(|v| !*v) {
            continue;
        }
        for part in PARTS {
            let (within, without): (Vec<usize>, Vec<usize>) = part.iter().partition(|c| inside[**c]);
            let mut cut = |a: usize, b: usize| {
                let (a, b) = (at[a].min(at[b]), at[a].max(at[b]));
                *known.entry((a, b)).or_insert_with(|| {
                    let (p, q, u, v) = (grid.middle(a), grid.middle(b), level(a), level(b));
                    // Not at the very end of an edge, where several would meet in one point.
                    let t = (u / (u - v)).clamp(0.01, 0.99);
                    out.corners.push([0, 1, 2].map(|i| p[i] + t * (q[i] - p[i])));
                    out.corners.len() as u32 - 1
                })
            };
            let faces: Vec<[u32; 3]> = match (&within[..], &without[..]) {
                ([a], [b, c, d]) | ([b, c, d], [a]) => vec![[cut(*a, *b), cut(*a, *c), cut(*a, *d)]],
                ([a, b], [c, d]) => {
                    let ring = [cut(*a, *c), cut(*a, *d), cut(*b, *d), cut(*b, *c)];
                    vec![[ring[0], ring[1], ring[2]], [ring[0], ring[2], ring[3]]]
                }
                _ => continue,
            };
            // Outwards is from what is inside to what is not.
            let mean = |all: &[usize]| {
                let sum = all.iter().map(|c| grid.middle(at[*c])).fold([0.0; 3], add);
                scale(sum, 1.0 / all.len() as f64)
            };
            let way: V = sub(mean(&without), mean(&within));
            for t in faces {
                let [a, b, c] = t.map(|i| out.corners[i as usize]);
                let turned = dot(cross(sub(b, a), sub(c, a)), way) < 0.0;
                out.triangles.push(if turned { [t[0], t[2], t[1]] } else { t });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each edge has one triangle on each of its sides: closed, and nowhere folded.
    fn is_closed(m: &Mesh) -> bool {
        let mut edges: BTreeMap<(u32, u32), i32> = BTreeMap::new();
        for t in &m.triangles {
            for e in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *edges.entry(e).or_default() += 1;
            }
        }
        edges.iter().all(|((a, b), n)| *n == 1 && edges.get(&(*b, *a)) == Some(&1))
    }

    fn holds(body: &Rays, p: V) -> bool {
        body.inside(p, 2).iter().any(|[a, b]| (*a..*b).contains(&p[2]))
    }

    /// A bar that turns takes a piece of a disc, and half of itself beside each end of it.
    #[test]
    fn a_bar_that_turns() {
        let bar = Mesh::block([0.0, -5.0, 0.0], [80.0, 5.0, 10.0]);
        let r = (80.0f64 * 80.0 + 25.0).sqrt();
        for (from, to) in [(0.0, 90.0), (-20.0, 40.0), (0.0, 360.0)] {
            let at = [30.0, -20.0, 7.0];
            let placed = bar.clone().placed(&Pose::at(at[0], at[1], at[2]));
            let way = Way::Turns { at_mm: at, axis: [0.0, 0.0, 1.0], from, to };
            let (body, around) = swept(&[placed], way).unwrap();
            assert!(is_closed(&body));
            let rays = Rays::new(&body);
            let part = (to - from) / 360.0;
            let disc = std::f64::consts::PI * r * r * part;
            let (flat, rim) = if part == 1.0 { (disc, TAU * r) } else { (disc + 2.0 * 5.0 * 80.0, TAU * r * part + 2.0 * r + 20.0) };
            let volume = body.volume();
            let (least, most) = (flat * 10.0 * 0.99, (flat + rim * around + 30.0 * around) * (10.0 + 2.0 * around));
            assert!((least..most).contains(&volume), "{volume}, between {least} and {most}");
            for i in 0..=12 {
                let turn = Pose::default().turned([0.0, 0.0, 1.0], from + (to - from) * f64::from(i) / 12.0);
                for c in &bar.corners {
                    assert!(holds(&rays, add(turn.point(*c), at)), "{c:?} at {i}");
                }
            }
            // It does not go where the bar does not.
            let beyond = if part == 1.0 { [r + around + 0.1, 0.0, 5.0] } else { [-around - 5.1, -around - 5.1, 5.0] };
            assert!(!holds(&rays, add(beyond, at)));
        }
    }

    #[test]
    fn a_block_that_slides() {
        let block = Mesh::block([0.0, 0.0, 0.0], [20.0, 20.0, 20.0]);
        let (body, around) = swept(&[block], Way::Slides { axis: [0.0, 1.0, 0.0], from: -10.0, to: 30.0 }).unwrap();
        assert!(is_closed(&body));
        assert!(((20.0 * 20.0 * 60.0)..(20.0 + 2.0 * around) * (20.0 + 2.0 * around) * (60.0 + 2.0 * around)).contains(&body.volume()));
        let rays = Rays::new(&body);
        assert!(holds(&rays, [10.0, -9.9, 10.0]) && holds(&rays, [10.0, 49.9, 10.0]) && !holds(&rays, [10.0, 50.1 + around, 10.0]));
    }
}
