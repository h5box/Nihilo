//! Solids seen from far away: which surface is in front at each sample, and its shades and lines as pixels.

use crate::board_picture::Rgb;
use nihilo_solid::Mesh;

pub type V = [f64; 3];

/// Samples per pixel, in both directions.
const FINE: usize = 3;

pub fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn along(a: V, by: f64, way: V) -> V {
    [0, 1, 2].map(|i| a[i] + by * way[i])
}

pub fn unit(a: V) -> Option<V> {
    let long = dot(a, a).sqrt();
    (long > 1e-12).then(|| a.map(|x| x / long))
}

/// Where somebody stands, far away, what is right and up there, and the picture that is made.
#[derive(Clone, Copy)]
pub struct Eye {
    pub to: V,
    pub right: V,
    pub up: V,
    /// Pixels per millimetre, and what is in the middle.
    pub scale: f64,
    pub middle: [f64; 2],
    /// Pixels.
    pub size: [usize; 2],
}

impl Eye {
    /// Everything that `corners` hold is seen from there, with so many pixels free all around.
    pub fn new(to: V, corners: impl Iterator<Item = V> + Clone, size: [usize; 2], free: f64) -> Eye {
        let to = unit(to).expect("a direction");
        let right = unit(cross([0.0, 0.0, 1.0], to)).expect("nobody looks straight down");
        let up = cross(to, right);
        let span = |axis: V| {
            let all = corners.clone().map(|c| dot(c, axis));
            all.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| (low.min(x), high.max(x)))
        };
        Eye { to, right, up, scale: 1.0, middle: [0.0; 2], size }.on([span(right), span(up)], free)
    }

    /// The same way of looking, at this room across and up.
    pub fn on(self, room: [(f64, f64); 2], free: f64) -> Eye {
        let fits = |k: usize| (self.size[k] as f64 - 2.0 * free) / (room[k].1 - room[k].0).max(1e-3);
        Eye { scale: fits(0).min(fits(1)), middle: room.map(|(low, high)| (low + high) / 2.0), ..self }
    }

    /// In pixels from the upper left corner, and how near it is.
    pub fn sees(&self, p: V) -> V {
        let x = (dot(p, self.right) - self.middle[0]) * self.scale + self.size[0] as f64 / 2.0;
        let y = self.size[1] as f64 / 2.0 - (dot(p, self.up) - self.middle[1]) * self.scale;
        [x, y, dot(p, self.to)]
    }
}

/// What is seen at a sample: how near, the way its surface looks, and whose it is.
#[derive(Clone, Copy)]
pub struct Seen {
    pub near: f64,
    pub out: V,
    pub of: u32,
}

/// What is in front, sample by sample.
#[derive(Clone)]
pub struct View {
    pub eye: Eye,
    fine: usize,
    pub seen: Vec<Option<Seen>>,
}

impl View {
    /// As fine as a picture needs it.
    pub fn new(eye: Eye) -> View {
        View::with(eye, FINE)
    }

    pub fn with(eye: Eye, fine: usize) -> View {
        View { eye, fine, seen: vec![None; eye.size[0] * eye.size[1] * fine * fine] }
    }

    fn wide(&self) -> usize {
        self.eye.size[0] * self.fine
    }

    /// Where a sample is, in pixels.
    pub fn place(&self, i: usize) -> [f64; 2] {
        [i % self.wide(), i / self.wide()].map(|k| (k as f64 + 0.5) / self.fine as f64)
    }

    /// Adds a mesh. `of` says whose a triangle is, by its corners and how much its surface looks up.
    pub fn add(&mut self, mesh: &Mesh, of: impl Fn(&[V; 3], f64) -> u32) {
        let (wide, high) = (self.wide(), self.eye.size[1] * self.fine);
        let fine = self.fine as f64;
        let ends: Vec<V> = mesh
            .corners
            .iter()
            .map(|c| {
                let [x, y, near] = self.eye.sees(*c);
                [x * fine, y * fine, near]
            })
            .collect();
        for t in &mesh.triangles {
            let [a, b, c] = t.map(|i| ends[i as usize]);
            let turns = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            // Down is more on a picture, so what looks this way turns to the right.
            if turns > -1e-9 {
                continue;
            }
            let span = |k: usize, most: usize| {
                let (low, last) = (a[k].min(b[k]).min(c[k]), a[k].max(b[k]).max(c[k]));
                ((low - 0.5).ceil().max(0.0) as usize)..(((last - 0.5).floor() + 1.0).max(0.0) as usize).min(most)
            };
            let (rows, columns) = (span(1, high), span(0, wide));
            if rows.is_empty() || columns.is_empty() {
                continue;
            }
            let t = t.map(|i| mesh.corners[i as usize]);
            let side = |i: usize| [0, 1, 2].map(|k| t[i][k] - t[0][k]);
            let Some(out) = unit(cross(side(1), side(2))) else { continue };
            let of = of(&t, out[2]);
            for y in rows {
                for x in columns.clone() {
                    let p = [x as f64 + 0.5 - a[0], y as f64 + 0.5 - a[1]];
                    let u = (p[0] * (c[1] - a[1]) - (c[0] - a[0]) * p[1]) / turns;
                    let v = ((b[0] - a[0]) * p[1] - p[0] * (b[1] - a[1])) / turns;
                    if u < 0.0 || v < 0.0 || u + v > 1.0 {
                        continue;
                    }
                    let near = a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]);
                    let at = &mut self.seen[y * wide + x];
                    if at.is_none_or(|s| s.near < near) {
                        *at = Some(Seen { near, out, of });
                    }
                }
            }
        }
    }

    /// The colour of every sample: shaded, with a line where a surface ends or bends. `behind` is what is seen where nothing is.
    fn shades(&self, colour: &(impl Fn(u32) -> Rgb + Sync), behind: &(impl Fn(usize) -> Rgb + Sync)) -> Vec<Rgb> {
        /// Surfaces that look so differently, or lie so many pixels behind each other, have a line between them.
        const BENT: f64 = 0.85;
        const BEHIND: f64 = 4.0;
        /// So many shades from black to full light: a file of steps that nobody sees would be twice as large.
        const SHADES: f64 = 40.0;
        /// From the left and above, as in most drawings.
        const LIGHT: V = [-0.48, -0.64, 0.6];
        const LINE: Rgb = [0.25, 0.27, 0.3];
        let wide = self.wide();
        let is_line = |a: &Option<Seen>, b: &Option<Seen>| match (a, b) {
            (Some(a), Some(b)) => dot(a.out, b.out) < BENT || (a.near - b.near).abs() * self.eye.scale > BEHIND || a.of != b.of,
            (None, None) => false,
            _ => true,
        };
        // Turned with whoever looks, so that what is in front is never dark.
        let light = [0, 1, 2].map(|i| LIGHT[0] * self.eye.right[i] + LIGHT[2] * self.eye.up[i] - LIGHT[1] * self.eye.to[i]);
        let one = |i: usize| {
            let at = &self.seen[i];
            let right = (i % wide + 1 < wide).then(|| &self.seen[i + 1]);
            let below = self.seen.get(i + wide);
            if right.into_iter().chain(below).any(|n| is_line(at, n)) {
                return LINE;
            }
            let Some(s) = at else { return behind(i) };
            let bright = ((0.62 + 0.45 * dot(s.out, light).max(0.0)) * SHADES).round() / SHADES;
            let bright = bright as f32;
            colour(s.of).map(|c| (c * bright).min(1.0))
        };
        (0..self.seen.len()).map(one).collect()
    }

    /// The picture. What `glass` has in front of it is laid over it, thin.
    pub fn draw(&self, colour: impl Fn(u32) -> Rgb + Sync, behind: impl Fn(usize) -> Rgb + Sync, glass: Option<&View>) -> Vec<Rgb> {
        /// Of a surface of glass, and of its lines.
        const THIN: f32 = 0.24;
        let mut all = self.shades(&colour, &behind);
        if let Some(glass) = glass {
            const NOTHING: Rgb = [-1.0; 3];
            let over = glass.shades(&colour, &|_| NOTHING);
            for (i, c) in over.into_iter().enumerate().filter(|(_, c)| *c != NOTHING) {
                let hides = |g: &Seen| self.seen[i].is_none_or(|s| s.near < g.near);
                // A line at the rim lies outside of what it is the rim of.
                if glass.seen[i].as_ref().is_none_or(hides) {
                    all[i] = [0, 1, 2].map(|k| all[i][k] + THIN * (c[k] - all[i][k]));
                }
            }
        }
        let (wide, fine) = (self.wide(), self.fine);
        let pixel = |i: usize| {
            let (x, y) = (i % self.eye.size[0] * fine, i / self.eye.size[0] * fine);
            let sum = (0..fine * fine).map(|k| all[(y + k / fine) * wide + x + k % fine]);
            sum.fold([0.0; 3], |sum: Rgb, c| [0, 1, 2].map(|j| sum[j] + c[j] / (fine * fine) as f32))
        };
        (0..self.eye.size[0] * self.eye.size[1]).map(pixel).collect()
    }
}
