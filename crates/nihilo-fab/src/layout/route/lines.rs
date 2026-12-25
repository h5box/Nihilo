//! Where the lines of the raster lie. Between pins of a fine pitch there is so little room
//! that a track out of a pad has to run almost along its middle: a raster that knows nothing
//! of the pins can miss it.

use super::scene::{Kind, Scene, Sheets, Terminal};
use nihilo_geom::{Point, Shape};

/// Largest distance between two lines, and the least one that is tried for the sake of pins.
const PITCH_MM: f64 = 0.1;
const FINEST_MM: f64 = 0.045;
/// Per layer of the board. A larger board gets a coarser raster.
const MOST_NODES: f64 = 4e6;
/// Distances that are exactly kept must not fail by rounding.
const ROUNDING: f64 = 1e-5;

/// Distance between two lines, and where the first ones lie, from 0 to one such distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lines {
    pub pitch: f64,
    pub first: [f64; 2],
}

impl Lines {
    /// Lines that are the wider apart the better, as long as every pin has one that leads
    /// out of it; if that cannot be, those that serve the most pins.
    pub fn new(s: &Scene) -> Lines {
        let r = &s.board.rules;
        let least = (s.board.width_mm * s.board.height_mm / MOST_NODES).sqrt();
        // Tracks as close to each other as they may be lie on lines.
        let lane = r.track_mm + r.clearance_mm;
        let coarsest = (lane / PITCH_MM - 1e-6).ceil().max(1.0);
        let gates = [0, 1].map(|axis| gates(s, axis));
        let mut best: Option<(usize, Lines)> = None;
        for k in 0.. {
            let fine = lane / (coarsest + f64::from(k));
            if k > 0 && fine < FINEST_MM.max(least) {
                break;
            }
            let pitch = fine.max(least);
            let [x, y] = [&gates[0], &gates[1]].map(|gates| offset(gates, pitch));
            let shut = x.0 + y.0;
            if best.is_none_or(|(before, _)| shut < before) {
                best = Some((shut, Lines { pitch, first: [x.1, y.1] }));
            }
            if shut == 0 {
                break;
            }
        }
        best.expect("the first distance is always tried").1
    }

    /// The place next to a point where two lines cross.
    pub fn nearest(&self, p: Point) -> Point {
        let line = |x: f64, first: f64| first + ((x - first) / self.pitch).round() * self.pitch;
        (line(p.0, self.first[0]), line(p.1, self.first[1]))
    }
}

/// From where to where the middle of a track may be that leaves a pad between its
/// neighbours, across the way out.
type Gate = (f64, f64);

/// Gates that are narrower than the widest raster, by the coordinate that lines have there.
fn gates(s: &Scene, axis: usize) -> Vec<Gate> {
    let r = &s.board.rules;
    let far = r.clearance_mm + r.track_mm / 2.0;
    let mut pads_of = vec![0; s.kinds.len()];
    s.pads.iter().filter_map(|p| p.net).for_each(|n| pads_of[n] += 1);
    let across = |shape: &Shape, axis: usize| {
        let b = shape.bounds();
        if axis == 0 { (b.min.0, b.max.0) } else { (b.min.1, b.max.1) }
    };
    let extent = |p: &Terminal, axis: usize| across(&p.shape, axis);
    let straight = |p: &Terminal| (p.rot_deg / 90.0 - (p.rot_deg / 90.0).round()).abs() < 1e-6;
    let mut out = Vec::new();
    for p in s.pads.iter().filter(|p| p.kind == Kind::Surface && straight(p) && p.net.is_some_and(|n| pads_of[n] > 1)) {
        let ((low, high), along) = (extent(p, axis), extent(p, 1 - axis));
        // Nearer to the rim a track would hang on the pad by a part of its width.
        let mut gate = across(&p.core(r.track_mm / 2.0 - 0.01), axis);
        let beside = |o: &&Terminal| {
            let other = extent(o, 1 - axis);
            o.net != p.net && meet(o.on, p.on) && other.0 < along.1 && other.1 > along.0
        };
        for o in s.pads.iter().filter(beside) {
            let other = extent(o, axis);
            if other.1 <= low {
                gate.0 = gate.0.max(other.1 + far);
            } else if other.0 >= high {
                gate.1 = gate.1.min(other.0 - far);
            }
        }
        let room = gate.1 - gate.0;
        // Nothing helps where there is none at all: the way out is the other one.
        if (-ROUNDING..PITCH_MM).contains(&room) {
            out.push(gate);
        }
    }
    out
}

fn meet(a: Sheets, b: Sheets) -> bool {
    (0..super::search::MOST_LAYERS).any(|layer| a.has(layer) && b.has(layer))
}

/// How many gates have no line in them, and the place of the first line for which these are
/// the fewest: 0 if that is one of them.
fn offset(gates: &[Gate], pitch: f64) -> (usize, f64) {
    let shut = |first: f64| {
        let missed = |(low, high): &&Gate| {
            let next = first + ((low - ROUNDING - first) / pitch).ceil() * pitch;
            next > high + ROUNDING
        };
        gates.iter().filter(missed).count()
    };
    // Between two ends of gates nothing changes, so one place in each such piece will do.
    let mut ends: Vec<f64> = gates.iter().flat_map(|g| [g.0, g.1]).map(|x| x.rem_euclid(pitch)).collect();
    ends.push(0.0);
    ends.sort_unstable_by(f64::total_cmp);
    ends.dedup_by(|a, b| *a - *b < ROUNDING);
    let middles = ends.iter().zip(ends[1..].iter().copied().chain([pitch])).map(|(a, b)| (a + b) / 2.0);
    // A gate without any room to spare has only its ends.
    let places = std::iter::once(0.0).chain(middles).chain(ends.iter().copied());
    places.map(|x| (shut(x), x)).reduce(|a, b| if b.0 < a.0 { b } else { a }).expect("0 is always tried")
}

#[cfg(test)]
mod tests {
    use super::super::Care;
    use super::super::trial::{device, pad};
    use super::*;

    #[test]
    fn a_line_in_every_gate() {
        // Pins 0.5 mm apart that leave 0.04 mm of room, somewhere on the board.
        let pins = |at: f64| (0..11).map(move |i| at + 0.5 * f64::from(i)).map(|x| (x - 0.02, x + 0.02)).collect::<Vec<Gate>>();
        for i in 0..20 {
            let at = 7.0 + 0.0137 * f64::from(i);
            assert_eq!(offset(&pins(at), 0.1).0, 0, "{at}");
            // Those of 0.09 mm run away from the pins.
            assert!(offset(&pins(at), 0.09).0 > 0, "{at}");
        }
        // Two chips that do not agree need lines that are closer together.
        let two = [pins(3.0), pins(20.05)].concat();
        assert_eq!((offset(&two, 0.1).0, offset(&two, 0.05).0), (11, 0));
        assert_eq!(offset(&[], 0.1), (0, 0.0));
    }

    /// Where the neighbours leave a pad of 0.2 mm all its width, a track of 0.15 mm still joins it
    /// as a whole only if it ends near the middle.
    #[test]
    fn a_line_where_a_track_joins_the_pad() {
        let mut d = device();
        (d.board.rules.track_mm, d.board.rules.clearance_mm) = (0.15, 0.15);
        for k in 0..20 {
            let mut s = Scene::new(&d, &[], &Care::default());
            let at = |i: usize| (6.0 + 0.0137 * f64::from(k) + 0.4 * i as f64, 8.0);
            s.pads = (0..14).map(|i| pad(i % 3, at(i), (0.2, 0.8))).collect();
            let lines = Lines::new(&s);
            for p in &s.pads {
                let line = lines.nearest(p.at).0;
                assert!((line - p.at.0).abs() < 0.04 + ROUNDING, "{line} for {} with {lines:?}", p.at.0);
            }
        }
    }
}
