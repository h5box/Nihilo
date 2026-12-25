use crate::boundary::{Boundary, Curve, Surface, Use};
use crate::solid::Solid;
use nihilo_geom::exact::Edge;
use nihilo_ir::Polygon;
use nihilo_ir::math::Exact as _;
use std::collections::{HashMap, HashSet};

/// Triangles, counter-clockwise seen from outside. Millimetres.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

/// How far chords may be from the arcs they stand for. The first is finer than
/// any printer; the others are for solids where chords would cross because two
/// side faces almost touch.
const ERRORS_MM: [f64; 4] = [0.01, 0.001, 1e-4, 1e-5];
/// Share of the radius that a chord may be off, so that a thin shaft keeps its
/// volume within 0.3 %.
const ERROR_OF_RADIUS: f64 = 1.0 / 450.0;

/// Points on a nanometre grid, so that faces agree on them exactly.
type Key = (i64, i64);

fn key(p: (f64, f64)) -> Key {
    ((p.0 * 1e6).round() as i64, (p.1 * 1e6).round() as i64)
}

struct Builder<'a> {
    b: &'a Boundary,
    error: f64,
    index: HashMap<(Key, usize), u32>,
    mesh: Mesh,
}

impl Mesh {
    /// Whether every side of every triangle belongs to one other triangle, the
    /// other way round.
    pub fn is_closed(&self) -> bool {
        let mut sides: HashMap<(u32, u32), (u32, u32)> = HashMap::new();
        for [a, b, c] in &self.triangles {
            for (p, q) in [(a, b), (b, c), (c, a)] {
                let n = sides.entry((*p.min(q), *p.max(q))).or_default();
                if p < q { n.0 += 1 } else { n.1 += 1 }
            }
        }
        sides.values().all(|n| *n == (1, 1))
    }
}

impl From<&Boundary> for Mesh {
    fn from(b: &Boundary) -> Mesh {
        let mut mesh = Mesh::default();
        for error in ERRORS_MM {
            mesh = Builder::run(b, error);
            if mesh.is_closed() {
                break;
            }
        }
        mesh
    }
}

impl Solid {
    pub fn mesh(&self) -> Mesh {
        Mesh::from(&self.boundary())
    }

    /// Binary STL.
    pub fn stl(&self) -> Vec<u8> {
        let m = self.mesh();
        let mut out = vec![0u8; 80];
        let title = format!("nihilo {}", self.name);
        let title = &title.as_bytes()[..title.len().min(80)];
        out[..title.len()].copy_from_slice(title);
        out.extend((m.triangles.len() as u32).to_le_bytes());
        for t in &m.triangles {
            let [a, b, c] = t.map(|i| m.vertices[i as usize]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let l = n.iter().map(|x| x * x).sum::<f32>().sqrt().max(f32::MIN_POSITIVE);
            for x in n.map(|x| x / l).into_iter().chain(a).chain(b).chain(c) {
                out.extend(x.to_le_bytes());
            }
            out.extend([0, 0]);
        }
        out
    }
}

impl Builder<'_> {
    fn run(b: &Boundary, error: f64) -> Mesh {
        let mut m = Builder { b, error, index: HashMap::new(), mesh: Mesh::default() };
        for f in &b.faces {
            match f.surface {
                Surface::Flat { level, up } => m.flat(&f.loops, level, up),
                _ => m.side(&f.loops[0]),
            }
        }
        m.mesh
    }

    fn flat(&mut self, loops: &[Vec<Use>], level: usize, up: bool) {
        let mut rings = loops.iter().map(|l| self.along(l));
        let mut p = Polygon { outer: rings.next().unwrap_or_default(), holes: rings.collect() };
        if !up {
            p.outer.reverse();
            p.holes.iter_mut().for_each(|h| h.reverse());
        }
        for t in triangles(&p) {
            let [i, j, k] = t.map(|q| self.vertex(q, level));
            self.mesh.triangles.push(if up { [i, j, k] } else { [i, k, j] });
        }
    }

    fn vertex(&mut self, k: Key, level: usize) -> u32 {
        *self.index.entry((k, level)).or_insert_with(|| {
            let z = self.b.levels[level];
            self.mesh.vertices.push([(k.0 as f64 / 1e6) as f32, (k.1 as f64 / 1e6) as f32, z as f32]);
            self.mesh.vertices.len() as u32 - 1
        })
    }

    /// Points along horizontal edges, without the last one. An edge gives the
    /// same points in both directions.
    fn along(&self, uses: &[Use]) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        for u in uses {
            let (a, b, arc) = match u.curve {
                Curve::Line { a, b, .. } => (a, b, None),
                Curve::Arc { a, b, circle, .. } => (a, b, Some((self.b.circles[circle], true))),
                Curve::Upright { .. } => continue,
            };
            let (from, to) = (self.b.corners[a], self.b.corners[b]);
            let error = arc.map_or(self.error, |(c, _)| self.error.min(c.radius * ERROR_OF_RADIUS));
            let mut points = Edge { from, to, arc }.points(error);
            if !u.forward {
                points.remove(0);
                points.reverse();
                points.insert(0, to);
            }
            out.extend(points);
        }
        out
    }

    /// A side face, laid out flat: a rectangle with further points on all four
    /// sides, those on the upright ones from the levels between.
    fn side(&mut self, uses: &[Use]) {
        let level = |u: &Use| match u.curve {
            Curve::Line { level, .. } | Curve::Arc { level, .. } => Some(level),
            Curve::Upright { .. } => None,
        };
        let (bottom, rest) = uses.split_at(uses.iter().position(|u| level(u).is_none()).expect("a side has upright edges"));
        let top: Vec<Use> = rest.iter().filter(|u| level(u).is_some()).copied().collect();
        let (low, high) = (level(&bottom[0]).unwrap(), level(&top[0]).unwrap());
        // Both chains from left to right, seen from outside.
        let (mut lower, mut upper) = (self.along(bottom), self.along(&top));
        let (left, right) = (lower[0], upper[0]);
        lower.push(right);
        upper.push(left);
        upper.reverse();
        let (at_lower, at_upper) = (positions(&lower), positions(&upper));
        let below: Vec<u32> = lower.iter().map(|p| self.vertex(key(*p), low)).collect();
        let above: Vec<u32> = upper.iter().map(|p| self.vertex(key(*p), high)).collect();
        let (n, m) = (below.len() - 1, above.len() - 1);
        let ladder = |b: &mut Self, p| (low..=high).map(|z| b.vertex(key(p), z)).collect::<Vec<u32>>();

        // The left edge is seen from the second point below, the right edge from
        // the last but one above; what is between them is a strip.
        for w in ladder(self, left).windows(2) {
            self.mesh.triangles.push([below[1], w[1], w[0]]);
        }
        let (mut i, mut j) = (1, 0);
        while i < n || j + 1 < m {
            if i < n && (j + 1 == m || at_lower[i + 1] <= at_upper[j + 1]) {
                self.mesh.triangles.push([below[i], below[i + 1], above[j]]);
                i += 1;
            } else {
                self.mesh.triangles.push([below[i], above[j + 1], above[j]]);
                j += 1;
            }
        }
        for w in ladder(self, right).windows(2) {
            self.mesh.triangles.push([above[m - 1], w[0], w[1]]);
        }
    }
}

/// Cuts a polygon into triangles that use all of its points, also those in the
/// middle of a straight side, which `triangulate` leaves out: another face may end
/// there.
fn triangles(p: &Polygon) -> Vec<[Key; 3]> {
    let (points, triangles) = nihilo_geom::triangulate(p);
    let points: Vec<Key> = points.into_iter().map(key).collect();
    let used: HashSet<Key> = points.iter().copied().collect();
    // Where to cut a side in two, for each side that has such points.
    let mut cuts: HashMap<(Key, Key), Key> = HashMap::new();
    for ring in std::iter::once(&p.outer).chain(&p.holes) {
        let ring: Vec<Key> = ring.iter().copied().map(key).collect();
        for i in (0..ring.len()).filter(|i| !used.contains(&ring[*i])) {
            let others = (1..ring.len()).map(|k| ring[(i + k) % ring.len()]);
            if let Some(end) = others.into_iter().find(|q| used.contains(q)) {
                cuts.insert((ring[(i + ring.len() - 1) % ring.len()], end), ring[i]);
            }
        }
    }
    let mut left: Vec<[Key; 3]> = triangles.into_iter().map(|t| t.map(|i| points[i as usize])).collect();
    let mut out = Vec::with_capacity(left.len());
    while let Some([a, b, c]) = left.pop() {
        let turned = [[a, b, c], [b, c, a], [c, a, b]];
        match turned.iter().find_map(|t| cuts.get(&(t[0], t[1])).map(|m| (*m, *t))) {
            Some((m, [a, b, c])) => left.extend([[a, m, c], [m, b, c]]),
            None => out.push([a, b, c]),
        }
    }
    out
}

/// Share of the way at each point of a chain.
fn positions(chain: &[(f64, f64)]) -> Vec<f64> {
    let mut sum = 0.0;
    let mut out = vec![0.0];
    for w in chain.windows(2) {
        sum += (w[1].0 - w[0].0).hypot_(w[1].1 - w[0].1);
        out.push(sum);
    }
    out.iter().map(|v| v / sum).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::samples;
    use nihilo_geom::exact::{circle, intersect, polygon, rounded_rect};

    /// A hole that reaches 0.01 mm past the side of a window: the plate ends
    /// there in two corners with almost no angle.
    fn thin() -> Solid {
        let mut s = Solid::new("thin", "");
        s.add(0.0, 2.0, &[rounded_rect((0.0, 0.0), (30.0, 20.0), 3.0)]);
        s.cut(0.0, 2.0, &[rounded_rect((10.0, 4.0), (13.0, 14.0), 0.5), circle((11.85, 13.0), 1.86)]);
        s
    }

    /// A lower block beside a post and another one below it: their faces end in the
    /// middle of straight sides of each other.
    fn stepped() -> Solid {
        let mut s = Solid::new("stepped", "");
        s.add(0.0, 2.0, &[rounded_rect((0.0, 0.0), (10.0, 10.0), 0.0)]);
        s.add(0.0, 5.0, &[rounded_rect((-5.0, 2.0), (0.0, 5.0), 0.0), rounded_rect((-5.0, 7.0), (0.0, 8.0), 0.0)]);
        s.add(-3.0, 0.0, &[rounded_rect((2.0, 0.0), (6.0, 10.0), 0.0)]);
        s
    }

    /// A few blocks and cylinders put together and cut out of each other on a coarse
    /// grid, where much touches and coincides, and the volume worked out with polygons.
    fn random(count: usize) -> Vec<(Solid, f64)> {
        let mut state = 3u64;
        let mut grid = |low: u64, high: u64| {
            state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
            0.5 * (low + (state >> 33) % (high - low + 1)) as f64
        };
        let mut body = |i: usize| {
            let mut s = Solid::new(&format!("random {i}"), "");
            let mut slabs = vec![Vec::new(); 12];
            for k in 0..6 {
                let (p, w, h) = ((grid(0, 12), grid(0, 12)), grid(1, 10), grid(1, 10));
                let area = match grid(0, 4) {
                    0.0 | 0.5 => circle(p, w / 2.0 + 0.5),
                    corner => rounded_rect(p, (p.0 + w, p.1 + h), corner - 1.0),
                };
                let from = grid(0, 4);
                let to = from + grid(1, 4);
                let flat = [area.polygon(1e-4)];
                for slab in &mut slabs[(2.0 * from) as usize..(2.0 * to) as usize] {
                    *slab = if k % 3 < 2 { nihilo_geom::union(slab, &flat) } else { nihilo_geom::subtract(slab, &flat) };
                }
                if k % 3 < 2 { s.add(from, to, &[area]) } else { s.cut(from, to, &[area]) }
            }
            (s, slabs.iter().map(|a| 0.5 * nihilo_geom::area(a)).sum())
        };
        (0..count).map(&mut body).collect()
    }

    fn volume(m: &Mesh) -> f64 {
        let wedge = |t: &[u32; 3]| {
            let [a, b, c] = t.map(|i| m.vertices[i as usize].map(f64::from));
            (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0
        };
        m.triangles.iter().map(wedge).sum()
    }

    #[test]
    fn meshes_are_closed() {
        for s in samples().into_iter().chain([thin(), stepped()]) {
            let m = s.mesh();
            assert!(m.is_closed(), "{}", s.name);
            assert!((volume(&m) / s.volume() - 1.0).abs() < 5e-3, "{}: {} {}", s.name, volume(&m), s.volume());
        }
    }

    /// The ledge around a post that is flush with the edge of its plate has no width in one
    /// point. The arcs are turned a little, so that a corner of the mesh lies close to it.
    #[test]
    fn a_post_is_flush_with_an_edge() {
        let mut open = Vec::new();
        for i in 0..60 {
            let (turn, half) = (1e-4 * (i % 6) as f64, 1.5 + 0.02 * i as f64);
            let at = |x: f64, y: f64| (2.0 + x * turn.cos_() - y * turn.sin_(), 4.5 + x * turn.sin_() + y * turn.cos_());
            let x = -2.0 * half.cos_();
            let kept = polygon(&[at(-3.0, -3.0), at(x, -3.0), at(x, 3.0), at(-3.0, 3.0)]);
            let mut s = Solid::new("post", "");
            s.add(0.0, 1.0, &[polygon(&[(0.0, 0.0), (9.0, 0.0), (9.0, 9.0), (0.0, 9.0)])]);
            s.add(1.0, 2.0, &intersect(&[circle((2.0, 4.5), 2.0)], &[kept]));
            if s.flaw().is_some() || !s.mesh().is_closed() {
                open.push(i);
            }
        }
        assert!(open.is_empty(), "{open:?}");
    }

    #[test]
    fn random_bodies() {
        let (all, mut whole) = (random(200), 0);
        for (s, expected) in &all {
            assert!((s.volume() - expected).abs() < 0.01, "{}: {} {expected}", s.name, s.volume());
            let m = s.mesh();
            // Some touch themselves in an edge, which is nothing to print either.
            if s.flaw().is_none() && m.is_closed() {
                assert!((volume(&m) / expected - 1.0).abs() < 0.01, "{}: {} {expected}", s.name, volume(&m));
                whole += 1;
            }
        }
        assert!(whole > 150, "{whole}");
    }
}
