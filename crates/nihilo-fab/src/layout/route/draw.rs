//! Turns paths over the raster into tracks and vias. The raster knows nothing of
//! where pads really lie, so ends are moved into the middle of their pads.

use super::negotiate::Router;
use super::scene::{CLEAR_OF_KEEPOUT, Scene};
use super::search::Path;
use nihilo_geom::{Point, Shape, point_segment, segments};
use nihilo_ir::{Layer, Layout, NetId, Track, Via};

/// A track is moved sideways by no more than this to meet the middle of a pad.
const SHIFT_MM: f64 = 1.0;
/// Rounding, in favour of what is exactly as far away as it must be.
const ROUNDING: f64 = 1e-7;

/// Tracks on one side that follow each other.
struct Run {
    net: NetId,
    layer: Layer,
    points: Vec<Point>,
    /// Width of every piece between two points.
    widths: Vec<f64>,
    /// The pads of the scene in which it begins and ends.
    pads: [Option<usize>; 2],
}

pub fn draw(r: &Router, l: &mut Layout) {
    let rules = &r.scene.board.rules;
    let mut runs = Vec::new();
    for net in &r.nets {
        for path in net.chains.iter().chain(&net.links) {
            let pad = |node: u32| net.pads_at(node).next().map(|i| net.pads[i]);
            for (nodes, wide) in sides(r, path) {
                let mut run = Run {
                    net: net.id,
                    layer: Layer::ALL[nodes[0] as usize / r.raster.side()],
                    points: Vec::new(),
                    widths: Vec::new(),
                    pads: [None; 2],
                };
                run.pads = [pad(nodes[0]), pad(nodes[nodes.len() - 1])];
                run.corners(r, &nodes, &wide);
                runs.push(run);
            }
            for node in path.nodes.windows(2).filter(|w| r.raster.direction(w[0] as usize, w[1] as usize).is_none()).map(|w| w[0]) {
                let (x_mm, y_mm) = r.raster.point(node as usize);
                let via = Via { net: net.id, x_mm, y_mm, drill_mm: rules.via_drill_mm, diameter_mm: rules.via_mm };
                if !l.vias.contains(&via) {
                    l.vias.push(via);
                }
            }
        }
    }
    let mut s = Sheet { scene: r.scene, runs, vias: &mut l.vias };
    for i in 0..s.runs.len() {
        for _ in 0..2 {
            s.meet_pad(i);
            s.leave_keepouts(i);
            s.runs[i].reverse();
        }
    }
    for run in &s.runs {
        for (ends, width_mm) in run.points.windows(2).zip(&run.widths) {
            // Moving the end of a run can use up a piece completely.
            if (ends[0].0 - ends[1].0).hypot(ends[0].1 - ends[1].1) < 1e-6 {
                continue;
            }
            l.tracks.push(Track { net: run.net, layer: run.layer, width_mm: *width_mm, from: ends[0], to: ends[1] });
        }
    }
}

/// The parts of a path between its vias.
fn sides(r: &Router, path: &Path) -> Vec<(Vec<u32>, Vec<bool>)> {
    let mut out = Vec::new();
    let (mut nodes, mut wide) = (vec![path.nodes[0]], Vec::new());
    for (step, w) in path.nodes.windows(2).zip(&path.wide) {
        if r.raster.direction(step[0] as usize, step[1] as usize).is_none() {
            out.push((std::mem::take(&mut nodes), std::mem::take(&mut wide)));
        } else {
            wide.push(*w);
        }
        nodes.push(step[1]);
    }
    out.push((nodes, wide));
    out.retain(|(nodes, _)| nodes.len() > 1);
    out
}

impl Run {
    /// Keeps only the nodes where the direction or the width changes.
    fn corners(&mut self, r: &Router, nodes: &[u32], wide: &[bool]) {
        let rules = &r.scene.board.rules;
        let direction = |i: usize| r.raster.direction(nodes[i] as usize, nodes[i + 1] as usize);
        for i in 0..nodes.len() {
            let inside = i > 0 && i + 1 < nodes.len();
            if inside && direction(i - 1) == direction(i) && wide[i - 1] == wide[i] {
                continue;
            }
            self.points.push(r.raster.point(nodes[i] as usize));
            if i + 1 < nodes.len() {
                self.widths.push(if wide[i] { rules.power_track_mm.max(rules.track_mm) } else { rules.track_mm });
            }
        }
    }

    fn reverse(&mut self) {
        self.points.reverse();
        self.widths.reverse();
        self.pads.reverse();
    }
}

/// All copper as it is drawn at the moment.
struct Sheet<'a> {
    scene: &'a Scene<'a>,
    runs: Vec<Run>,
    vias: &'a mut Vec<Via>,
}

impl Sheet<'_> {
    /// Lets the beginning of a run lie in the middle of its pad: moves the first
    /// straight piece sideways where there is room, and goes on to the middle.
    fn meet_pad(&mut self, i: usize) {
        let run = &self.runs[i];
        let Some(pad) = run.pads[0].map(|p| &self.scene.pads[p]) else { return };
        if let Some(points) = self.shifted(run, pad.at) {
            self.runs[i].points = points;
            return;
        }
        // At least as far as the middle, seen along the track.
        let (a, b) = (run.points[0], run.points[1]);
        let (ux, uy) = unit(a, b);
        let t = (pad.at.0 - a.0) * ux + (pad.at.1 - a.1) * uy;
        let end = (a.0 + t * ux, a.1 + t * uy);
        let inside = pad.core(run.widths[0] / 2.0).distance_to(end) == 0.0;
        if t < 0.0 && inside && self.clear(run, end, a, run.widths[0]) {
            self.runs[i].points[0] = end;
        }
    }

    /// Where a keep-out covers a part of the pad, the run begins before it.
    fn leave_keepouts(&mut self, i: usize) {
        let run = &self.runs[i];
        let Some(pad) = run.pads[0].map(|p| &self.scene.pads[p]) else { return };
        let (a, b, half) = (run.points[0], run.points[1], run.widths[0] / 2.0);
        let closed = self.scene.closed.iter().filter(|k| k.tracks && k.on[run.layer.index()]);
        let closed: Vec<&Shape> = closed.map(|k| &k.area).filter(|k| k.distance_to(a) < half + CLEAR_OF_KEEPOUT).collect();
        let outside = |t: f64| closed.iter().all(|k| k.distance_to(between(a, b, t)) >= half + CLEAR_OF_KEEPOUT);
        if closed.is_empty() || !outside(1.0) {
            return;
        }
        let (mut near, mut far) = (0.0, 1.0);
        while far - near > 1e-6 {
            let t = (near + far) / 2.0;
            if outside(t) { far = t } else { near = t }
        }
        let start = between(a, b, far);
        if pad.core(half - 0.01).distance_to(start) == 0.0 {
            self.runs[i].points[0] = start;
        }
    }

    /// The points of a run whose first straight piece leads through `middle`;
    /// `None` where this cannot be.
    fn shifted(&self, run: &Run, middle: Point) -> Option<Vec<Point>> {
        let (a, b) = (run.points[0], run.points[1]);
        let (ux, uy) = unit(a, b);
        let aside = (middle.0 - a.0) * -uy + (middle.1 - a.1) * ux;
        if aside.abs() > SHIFT_MM {
            return None;
        }
        // Pieces of different width can lie on one line.
        let along = |i: usize| {
            let (vx, vy) = unit(run.points[i], run.points[i + 1]);
            (ux * vy - uy * vx).abs() < 1e-3
        };
        let pieces = (0..run.widths.len()).take_while(|i| along(*i)).count();
        let mut points = run.points.clone();
        let moved = |p: Point| (p.0 - aside * uy, p.1 + aside * ux);
        points[..pieces].iter_mut().for_each(|p| *p = moved(*p));
        if pieces < run.widths.len() {
            // The next piece keeps its line and only becomes longer or shorter.
            let (p, q) = (run.points[pieces], run.points[pieces + 1]);
            let (vx, vy) = unit(p, q);
            let t = aside / (ux * vy - uy * vx);
            points[pieces] = (p.0 + t * vx, p.1 + t * vy);
            let left = (q.0 - points[pieces].0) * vx + (q.1 - points[pieces].1) * vy;
            if left < 0.0 {
                return None;
            }
        } else {
            points[pieces] = moved(points[pieces]);
            let pad = &self.scene.pads[run.pads[1]?];
            if pad.core(run.widths[pieces - 1] / 2.0).distance_to(points[pieces]) > 0.0 {
                return None;
            }
        }
        points[0] = middle;
        let forwards = points[..=pieces].windows(2).all(|w| (w[1].0 - w[0].0) * ux + (w[1].1 - w[0].1) * uy > 0.0);
        let clear = |k: usize| self.clear(run, points[k], points[k + 1], run.widths[k]);
        (forwards && (0..run.widths.len().min(pieces + 1)).all(clear)).then_some(points)
    }

    /// Whether a track of the net of `run` may lie here.
    fn clear(&self, run: &Run, a: Point, b: Point, width: f64) -> bool {
        let (s, r, half, side) = (self.scene, &self.scene.board.rules, width / 2.0, run.layer.index());
        let far = |gap: f64, least: f64| gap >= least - ROUNDING;
        let pads = || s.pads.iter().filter(|p| p.on[side] && p.net != Some(run.net));
        let closed = || s.closed.iter().filter(|k| k.on[side] && k.tracks);
        s.inside(a, half)
            && s.inside(b, half)
            && pads().all(|p| far(p.shape.distance_to_segment(a, b), half + r.clearance_mm))
            && s.holes.iter().all(|h| h.plated || far(h.shape.distance_to_segment(a, b), half + r.hole_clearance_mm))
            && closed().all(|k| far(k.area.distance_to_segment(a, b), half + CLEAR_OF_KEEPOUT))
            && s.gaps.iter().all(|(layer, gap)| *layer != run.layer || gap.distance_to_segment(a, b) > 0.0)
            && self
                .vias
                .iter()
                .all(|v| v.net == run.net || far(point_segment((v.x_mm, v.y_mm), a, b), half + v.diameter_mm / 2.0 + r.clearance_mm))
            && self.runs.iter().filter(|o| o.net != run.net && o.layer == run.layer).all(|o| {
                let pieces = o.points.windows(2).zip(&o.widths);
                pieces.into_iter().all(|(p, w)| far(segments(p[0], p[1], a, b), half + w / 2.0 + r.clearance_mm))
            })
    }
}

fn between(a: Point, b: Point, t: f64) -> Point {
    (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1))
}

fn unit(a: Point, b: Point) -> Point {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx.hypot(dy);
    (dx / length, dy / length)
}
