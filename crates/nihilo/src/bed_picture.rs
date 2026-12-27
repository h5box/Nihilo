//! A picture of a piece on the bed of the printer: whoever starts the print sees at a glance whether the slicer shows the same.

use crate::board_picture::{Rgb, encode};
use crate::scene::{Eye, V, View};
use nihilo_solid::{Mesh, hangs, touches_bed};

/// One of the two views, in pixels.
const WIDTH: usize = 360;
const HEIGHT: usize = 300;
/// Free all around, in pixels.
const FREE: f64 = 6.0;
/// The bed is drawn so far beyond the piece, with a line at every centimetre.
const BED_MM: f64 = 8.0;
const LINES_MM: f64 = 10.0;

const PAPER: Rgb = [1.0; 3];
const BED: Rgb = [0.93, 0.94, 0.95];
const LINE: Rgb = [0.76, 0.79, 0.82];
/// The piece itself, what of it lies on the bed, and what hangs over.
const COLOURS: [Rgb; 3] = [[0.70, 0.73, 0.77], [0.27, 0.52, 0.86], [0.96, 0.52, 0.16]];

/// Where the bed is behind a place of the picture.
fn on_ground(eye: &Eye, [x, y]: [f64; 2]) -> [f64; 2] {
    let across = (x - WIDTH as f64 / 2.0) / eye.scale + eye.middle[0];
    let high = (HEIGHT as f64 / 2.0 - y) / eye.scale + eye.middle[1];
    let near = -(across * eye.right[2] + high * eye.up[2]) / eye.to[2];
    [0, 1].map(|i| across * eye.right[i] + high * eye.up[i] + near * eye.to[i])
}

/// With a bed that reaches so far to all sides of the origin, or none.
fn draw(mesh: &Mesh, eye: Eye, bed: Option<[f64; 2]>) -> Vec<Rgb> {
    let mut view = View::new(eye);
    view.add(mesh, |t, up| {
        if touches_bed(t, up) {
            1
        } else if hangs(t, up) {
            2
        } else {
            0
        }
    });
    let behind = |i: usize| {
        let Some(half) = bed else { return PAPER };
        let p = on_ground(&eye, view.place(i));
        if p[0].abs() > half[0] || p[1].abs() > half[1] {
            return PAPER;
        }
        let from_line = |v: f64| ((v / LINES_MM).round() * LINES_MM - v).abs();
        if p.map(from_line).into_iter().any(|mm| mm * eye.scale < 0.6) { LINE } else { BED }
    };
    view.draw(|of| COLOURS[of as usize], behind, None)
}

fn eye(to: V, corners: impl Iterator<Item = V> + Clone) -> Eye {
    Eye::new(to, corners, [WIDTH, HEIGHT], FREE)
}

/// A piece that lies on z = 0 with its middle above the origin, as a PNG file: on the left from above, on the right from below, as if the
/// bed were of glass. There blue lies on the bed and orange needs something that holds it up.
pub fn on_bed(mesh: &Mesh) -> Vec<u8> {
    let far = |k: usize| mesh.corners.iter().map(|c| c[k].abs()).fold(0.0, f64::max);
    let half = [far(0) + BED_MM, far(1) + BED_MM];
    let ground = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[x, y]| [x * half[0], y * half[1], 0.0]);
    let corners = mesh.corners.iter().copied().chain(ground);
    let above = draw(mesh, eye([-1.0, -2.0, 1.5], corners), Some(half));
    let below = draw(mesh, eye([-1.0, -2.0, -1.8], mesh.corners.iter().copied()), None);
    let rows = above.chunks(WIDTH).zip(below.chunks(WIDTH)).flat_map(|(a, b)| a.iter().chain(b).copied());
    encode(2 * WIDTH, HEIGHT, &rows.collect::<Vec<_>>())
}

/// A whole bed of this size with everything on it, from above. The middle of the bed is the origin.
pub fn whole(mesh: &Mesh, size: [f64; 2]) -> Vec<u8> {
    let half = size.map(|mm| mm / 2.0);
    let ground = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[x, y]| [x * half[0], y * half[1], 0.0]);
    let corners = mesh.corners.iter().copied().chain(ground);
    encode(WIDTH, HEIGHT, &draw(mesh, eye([-0.35, -1.0, 2.2], corners), Some(half)))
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
