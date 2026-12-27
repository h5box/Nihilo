//! A picture of a piece on the bed of the printer: whoever starts the print sees at a glance whether the slicer shows the same.

use crate::board_picture::{Rgb, encode};
use nihilo_solid::{Mesh, hangs, touches_bed};

type V = [f64; 3];

/// One of the two views.
const WIDTH: usize = 360;
const HEIGHT: usize = 300;
/// Samples per pixel, in both directions.
const FINE: usize = 3;
/// Free all around, in pixels.
const FREE: f64 = 6.0;
/// The bed is drawn so far beyond the piece, with a line at every centimetre.
const BED_MM: f64 = 8.0;
const LINES_MM: f64 = 10.0;

const PAPER: Rgb = [1.0; 3];
const BED: Rgb = [0.93, 0.94, 0.95];
const LINE: Rgb = [0.76, 0.79, 0.82];
const PIECE: Rgb = [0.70, 0.73, 0.77];
const TOUCHES: Rgb = [0.27, 0.52, 0.86];
const HANGS: Rgb = [0.96, 0.52, 0.16];

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: V) -> Option<V> {
    let long = dot(a, a).sqrt();
    (long > 1e-12).then(|| a.map(|x| x / long))
}

/// Where somebody stands, far away, and what is right and up there.
struct Eye {
    to: V,
    right: V,
    up: V,
    /// Pixels per millimetre, and what is in the middle.
    scale: f64,
    middle: [f64; 2],
}

impl Eye {
    /// Everything `corners` hold is seen from there.
    fn new(to: V, corners: &[V]) -> Eye {
        let to = unit(to).expect("a direction");
        let right = unit(cross([0.0, 0.0, 1.0], to)).expect("nobody looks straight down");
        let up = cross(to, right);
        let span = |axis: V| {
            let all = corners.iter().map(|c| dot(*c, axis));
            all.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| (low.min(x), high.max(x)))
        };
        let (across, high) = (span(right), span(up));
        let fits = |pixels: usize, (low, high): (f64, f64)| (pixels as f64 - 2.0 * FREE) / (high - low).max(1e-3);
        let scale = fits(WIDTH, across).min(fits(HEIGHT, high));
        Eye { to, right, up, scale, middle: [across, high].map(|(low, high)| (low + high) / 2.0) }
    }

    /// In samples from the upper left corner, and how near it is.
    fn sees(&self, p: V) -> V {
        let fine = FINE as f64;
        let x = (dot(p, self.right) - self.middle[0]) * self.scale + WIDTH as f64 / 2.0;
        let y = HEIGHT as f64 / 2.0 - (dot(p, self.up) - self.middle[1]) * self.scale;
        [x * fine, y * fine, dot(p, self.to)]
    }

    /// Where the bed is behind a sample.
    fn on_bed(&self, x: usize, y: usize) -> [f64; 2] {
        let fine = FINE as f64;
        let across = ((x as f64 + 0.5) / fine - WIDTH as f64 / 2.0) / self.scale + self.middle[0];
        let high = (HEIGHT as f64 / 2.0 - (y as f64 + 0.5) / fine) / self.scale + self.middle[1];
        let near = -(across * self.right[2] + high * self.up[2]) / self.to[2];
        [0, 1].map(|i| across * self.right[i] + high * self.up[i] + near * self.to[i])
    }
}

/// What is seen at a sample: how near, the way its surface looks, and its colour.
#[derive(Clone, Copy)]
struct Seen {
    near: f64,
    out: V,
    colour: Rgb,
}

fn view(mesh: &Mesh, eye: &Eye) -> Vec<Option<Seen>> {
    let (wide, high) = (WIDTH * FINE, HEIGHT * FINE);
    let mut seen: Vec<Option<Seen>> = vec![None; wide * high];
    for t in &mesh.triangles {
        let t = t.map(|i| mesh.corners[i as usize]);
        let side = |i: usize| [0, 1, 2].map(|k| t[i][k] - t[0][k]);
        let Some(out) = unit(cross(side(1), side(2))) else { continue };
        if dot(out, eye.to) <= 0.0 {
            continue;
        }
        let colour = match out[2] {
            _ if touches_bed(&t, out[2]) => TOUCHES,
            up if hangs(&t, up) => HANGS,
            _ => PIECE,
        };
        let [a, b, c] = t.map(|p| eye.sees(p));
        let turns = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
        if turns.abs() < 1e-9 {
            continue;
        }
        let span = |k: usize, most: usize| {
            let (low, last) = (a[k].min(b[k]).min(c[k]), a[k].max(b[k]).max(c[k]));
            ((low - 0.5).ceil().max(0.0) as usize)..(((last - 0.5).floor() + 1.0).max(0.0) as usize).min(most)
        };
        for y in span(1, high) {
            for x in span(0, wide) {
                let p = [x as f64 + 0.5 - a[0], y as f64 + 0.5 - a[1]];
                let u = (p[0] * (c[1] - a[1]) - (c[0] - a[0]) * p[1]) / turns;
                let v = ((b[0] - a[0]) * p[1] - p[0] * (b[1] - a[1])) / turns;
                if u < 0.0 || v < 0.0 || u + v > 1.0 {
                    continue;
                }
                let near = a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]);
                let at = &mut seen[y * wide + x];
                if at.is_none_or(|s| s.near < near) {
                    *at = Some(Seen { near, out, colour });
                }
            }
        }
    }
    seen
}

/// The samples of one view as pixels.
fn draw(mesh: &Mesh, eye: &Eye, bed: Option<[f64; 2]>) -> Vec<Rgb> {
    /// Surfaces that look so differently, or lie so many pixels behind each other, have a line between them.
    const BENT: f64 = 0.85;
    const BEHIND: f64 = 4.0;
    /// From the left and above, as in most drawings.
    const LIGHT: V = [-0.48, -0.64, 0.6];
    let (wide, high) = (WIDTH * FINE, HEIGHT * FINE);
    let seen = view(mesh, eye);
    let is_line = |a: &Option<Seen>, b: &Option<Seen>| match (a, b) {
        (Some(a), Some(b)) => dot(a.out, b.out) < BENT || (a.near - b.near).abs() * eye.scale > BEHIND,
        (None, None) => false,
        _ => true,
    };
    // Seen from below the light comes from below.
    let light = [LIGHT[0], LIGHT[1], LIGHT[2] * eye.to[2].signum()];
    let colour = |x: usize, y: usize| {
        let at = &seen[y * wide + x];
        let next = |x: usize, y: usize| seen.get(y * wide + x).filter(|_| x < wide);
        if [next(x + 1, y), next(x, y + 1)].into_iter().flatten().any(|n| is_line(at, n)) {
            return [0.25, 0.27, 0.3];
        }
        let Some(s) = at else {
            let Some(half) = bed else { return PAPER };
            let p = eye.on_bed(x, y);
            if p[0].abs() > half[0] || p[1].abs() > half[1] {
                return PAPER;
            }
            let from_line = |v: f64| ((v / LINES_MM).round() * LINES_MM - v).abs();
            return if p.map(from_line).into_iter().any(|mm| mm * eye.scale < 0.6) { LINE } else { BED };
        };
        let bright = (0.62 + 0.45 * dot(s.out, light).max(0.0)) as f32;
        s.colour.map(|c| (c * bright).min(1.0))
    };
    let pixel = |i: usize| {
        let (x, y) = (i % WIDTH * FINE, i / WIDTH * FINE);
        let all = (0..FINE * FINE).map(|k| colour(x + k % FINE, y + k / FINE));
        all.fold([0.0; 3], |sum: Rgb, c| [0, 1, 2].map(|j| sum[j] + c[j] / (FINE * FINE) as f32))
    };
    debug_assert_eq!(seen.len(), wide * high);
    (0..WIDTH * HEIGHT).map(pixel).collect()
}

/// A piece that lies on z = 0 with its middle above the origin, as a PNG file: on the left from above, on the right from below, as if the
/// bed were of glass. There blue lies on the bed and orange needs something that holds it up.
pub fn on_bed(mesh: &Mesh) -> Vec<u8> {
    let far = |k: usize| mesh.corners.iter().map(|c| c[k].abs()).fold(0.0, f64::max);
    let half = [far(0) + BED_MM, far(1) + BED_MM];
    let ground = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[x, y]| [x * half[0], y * half[1], 0.0]);
    let corners: Vec<V> = mesh.corners.iter().copied().chain(ground).collect();
    let above = draw(mesh, &Eye::new([-1.0, -2.0, 1.5], &corners), Some(half));
    let below = draw(mesh, &Eye::new([-1.0, -2.0, -1.8], &mesh.corners), None);
    let rows = above.chunks(WIDTH).zip(below.chunks(WIDTH)).flat_map(|(a, b)| a.iter().chain(b).copied());
    encode(2 * WIDTH, HEIGHT, &rows.collect::<Vec<_>>())
}

/// A whole bed of this size with everything on it, from above. The middle of the bed is the origin.
pub fn whole(mesh: &Mesh, size: [f64; 2]) -> Vec<u8> {
    let half = size.map(|mm| mm / 2.0);
    let ground = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[x, y]| [x * half[0], y * half[1], 0.0]);
    let corners: Vec<V> = mesh.corners.iter().copied().chain(ground).collect();
    encode(WIDTH, HEIGHT, &draw(mesh, &Eye::new([-0.35, -1.0, 2.2], &corners), Some(half)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plate on a leg, with its corners as they lie on the bed.
    fn table(upright: bool) -> Mesh {
        let mut all = Mesh { corners: Vec::new(), triangles: Vec::new() };
        let (leg, plate) = if upright { ((0.0, 30.0), (30.0, 34.0)) } else { ((4.0, 34.0), (0.0, 4.0)) };
        for (half, (low, high)) in [(5.0, leg), (30.0, plate)] {
            let one = Mesh::block([-half, -half, low], [half, half, high]);
            let from = all.corners.len() as u32;
            all.corners.extend(one.corners);
            all.triangles.extend(one.triangles.iter().map(|t| t.map(|i| i + from)));
        }
        all
    }

    /// Pixels in the right half that are rather this colour, as a share of it.
    fn share(png: &[u8], like: impl Fn([u8; 3]) -> bool) -> f64 {
        let mut reader = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
        let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut bytes).unwrap();
        let right = bytes.chunks(2 * WIDTH * 3).flat_map(|row| row[WIDTH * 3..].as_chunks::<3>().0);
        right.filter(|p| like(**p)).count() as f64 / (WIDTH * HEIGHT) as f64
    }

    #[test]
    fn what_hangs_and_what_lies_on_the_bed_have_their_colours() {
        let blue = |p: [u8; 3]| p[2] > p[0].saturating_add(60);
        let orange = |p: [u8; 3]| p[0] > p[2].saturating_add(60);
        let [stands, lies] = [table(true), table(false)].map(|m| on_bed(&m));
        // Standing on its leg: 100 mm2 on the bed, 3500 that hang, of which the leg hides some.
        let of = |png: &[u8]| (share(png, blue), share(png, orange));
        let (on, hung) = of(&stands);
        assert!(on > 0.003 && hung > 15.0 * on && hung < 36.0 * on, "{on} {hung}");
        let (on, hung) = of(&lies);
        assert!(on > 0.1 && hung == 0.0, "{on} {hung}");
        assert_eq!(stands, on_bed(&table(true)));
    }
}
