//! Turns paths over the raster into tracks and vias. The raster knows nothing of
//! where pads really lie, so ends are moved into the middle of their pads.

use super::negotiate::Router;
use super::net::Net;
use super::scene::{CLEAR_OF_KEEPOUT, Kind, Scene, Terminal};
use super::search::Path;
use nihilo_geom::classes::PIN_RELIEF_MM;
use nihilo_geom::{Point, Shape, point_segment, segments};
use nihilo_ir::{Copper, Layout, NetId, Track, Via};

/// A track is moved sideways by no more than this to meet the middle of a pad.
const SHIFT_MM: f64 = 1.0;
/// Rounding, in favour of what is exactly as far away as it must be.
const ROUNDING: f64 = 1e-7;
/// What is shorter than this is no piece of a track.
const SHORT_MM: f64 = 1e-6;
/// Between places of a line that are looked at one by one.
const LOOK_MM: f64 = 0.02;
/// Two tracks that are no farther apart than this touch.
const TOUCH_MM: f64 = 1e-3;
/// So many widths of a track around such a place other copper may join them.
const BESIDE: f64 = 3.0;

/// Tracks on one side that follow each other.
struct Run {
    net: NetId,
    layer: Copper,
    points: Vec<Point>,
    /// Width of every piece between two points.
    widths: Vec<f64>,
    /// The pads of the scene in which it begins and ends.
    pads: [Option<usize>; 2],
}

/// Returns the tracks that are to be added where the finished copper is too narrow without them.
pub fn draw(r: &Router, l: &mut Layout) -> Vec<Track> {
    l.vias = vias(r);
    let mut s = Sheet { scene: r.scene, runs: runs(r), vias: &l.vias };
    s.move_ends();
    l.tracks = s.runs.iter().flat_map(Run::tracks).collect();
    let (seams, between_pins) = s.seams();
    l.tracks.extend(seams);
    between_pins
}

/// All paths, each with the net it belongs to.
fn paths<'a>(r: &'a Router) -> impl Iterator<Item = (&'a Net, &'a Path)> {
    r.nets.iter().flat_map(|net| net.paths().map(move |path| (net, path)))
}

fn vias(r: &Router) -> Vec<Via> {
    let rules = &r.scene.board.rules;
    let via = |net, (x_mm, y_mm): Point| Via { net, x_mm, y_mm, drill_mm: rules.via_drill_mm, diameter_mm: rules.via_mm };
    let there = r.scene.pads.iter().filter(|p| p.kind == Kind::Via);
    let mut out: Vec<Via> = there.filter_map(|p| Some(via(p.net?, p.at))).collect();
    for (net, path) in paths(r) {
        let through = |w: &&[u32]| r.raster.direction(w[0] as usize, w[1] as usize).is_none();
        for step in path.nodes.windows(2).filter(through) {
            let via = via(net.id, r.raster.point(step[0] as usize));
            if !out.contains(&via) {
                out.push(via);
            }
        }
    }
    out
}

fn runs(r: &Router) -> Vec<Run> {
    let mut out = Vec::new();
    for (net, path) in paths(r) {
        let pad = |node: u32| net.pads_at(node).next().map(|i| net.pads[i]);
        for (nodes, wide) in sides(r, path) {
            let (points, widths) = corners(r, &nodes, &wide);
            let layer = Copper((nodes[0] as usize / r.raster.side()) as u8);
            out.push(Run { net: net.id, layer, points, widths, pads: [pad(nodes[0]), pad(nodes[nodes.len() - 1])] });
        }
    }
    out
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

/// The nodes where the direction or the width changes, and the widths between.
fn corners(r: &Router, nodes: &[u32], wide: &[bool]) -> (Vec<Point>, Vec<f64>) {
    let rules = &r.scene.board.rules;
    let direction = |i: usize| r.raster.direction(nodes[i] as usize, nodes[i + 1] as usize);
    let (mut points, mut widths) = (Vec::new(), Vec::new());
    for i in 0..nodes.len() {
        let inside = i > 0 && i + 1 < nodes.len();
        if inside && direction(i - 1) == direction(i) && wide[i - 1] == wide[i] {
            continue;
        }
        points.push(r.raster.point(nodes[i] as usize));
        if i + 1 < nodes.len() {
            widths.push(if wide[i] { rules.power_track_mm.max(rules.track_mm) } else { rules.track_mm });
        }
    }
    (points, widths)
}

impl Run {
    fn reverse(&mut self) {
        self.points.reverse();
        self.widths.reverse();
        self.pads.reverse();
    }

    /// Forgets pieces that moving an end has used up: without a length they have
    /// no direction either.
    fn tidy(&mut self) {
        let mut i = 0;
        while i < self.widths.len() {
            let (a, b) = (self.points[i], self.points[i + 1]);
            if nihilo_geom::length((a.0 - b.0, a.1 - b.1)) >= SHORT_MM {
                i += 1;
                continue;
            }
            // Both ends of the run stay where they are.
            self.points.remove(i.max(1));
            self.widths.remove(i);
        }
    }

    fn tracks(&self) -> impl Iterator<Item = Track> + '_ {
        let pieces = self.points.windows(2).zip(&self.widths);
        pieces.map(|(ends, width_mm)| Track { net: self.net, layer: self.layer, width_mm: *width_mm, from: ends[0], to: ends[1] })
    }
}

/// All copper as it is drawn at the moment.
struct Sheet<'a> {
    scene: &'a Scene<'a>,
    runs: Vec<Run>,
    vias: &'a [Via],
}

impl Sheet<'_> {
    fn move_ends(&mut self) {
        for i in 0..self.runs.len() {
            for _ in 0..2 {
                self.meet_pad(i);
                self.runs[i].tidy();
                self.leave_keepouts(i);
                self.runs[i].tidy();
                self.runs[i].reverse();
            }
        }
    }

    /// Lets the beginning of a run lie in the middle of its pad: moves the first
    /// straight piece sideways where there is room, and goes on to the middle.
    fn meet_pad(&mut self, i: usize) {
        let run = &self.runs[i];
        let (Some(pad), &[a, b, ..]) = (run.pads[0].map(|p| &self.scene.pads[p]), &run.points[..]) else { return };
        if let Some(points) = self.shifted(run, pad.at) {
            self.runs[i].points = points;
            return;
        }
        // At least as far as the middle, seen along the track.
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
        let (Some(pad), &[a, b, ..]) = (run.pads[0].map(|p| &self.scene.pads[p]), &run.points[..]) else { return };
        let half = run.widths[0] / 2.0;
        let closed = self.scene.closed.iter().filter(|k| k.tracks && k.on.has(run.layer.index()));
        let closed: Vec<&Shape> = closed.map(|k| &k.area).filter(|k| k.distance_to(a) < half + CLEAR_OF_KEEPOUT).collect();
        let outside = |t: f64| closed.iter().all(|k| k.distance_to(between(a, b, t)) >= half + CLEAR_OF_KEEPOUT);
        if closed.is_empty() || !outside(1.0) {
            return;
        }
        let start = between(a, b, first(outside));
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
            // Where nothing is left of it the run must not fold back.
            let folds = |i: usize| {
                let (wx, wy) = unit(run.points[i], run.points[i + 1]);
                ux * wx + uy * wy < -1e-6
            };
            if left < -SHORT_MM || left < SHORT_MM && pieces + 1 < run.widths.len() && folds(pieces + 1) {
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
        // The piece after the moved ones has another length now.
        let changed = run.widths.len().min(pieces + 1);
        let clear = |k: usize| self.clear(run, points[k], points[k + 1], run.widths[k]);
        let apart =
            || self.room(run, &points[..=changed]) >= self.room(run, &run.points[..=changed]).min(self.scene.board.rules.clearance_mm);
        (forwards && (0..changed).all(clear) && apart()).then_some(points)
    }

    /// Gap between the beginning of a run, drawn through `points`, and other tracks
    /// of its net, outside of the pad where it begins.
    fn room(&self, run: &Run, points: &[Point]) -> f64 {
        let Some(pad) = run.pads[0].map(|p| &self.scene.pads[p].shape) else { return f64::INFINITY };
        let others = self.runs.iter().filter(|o| !std::ptr::eq(*o, run) && o.net == run.net && o.layer == run.layer);
        let others: Vec<(&[Point], &f64)> = others.flat_map(|o| o.points.windows(2).zip(&o.widths)).collect();
        let outside = |a: Point, b: Point| {
            let left = |t: f64| pad.distance_to(between(a, b, t)) > 0.0;
            left(1.0).then(|| if left(0.0) { a } else { between(a, b, first(left)) })
        };
        let gap = |(ends, width): (&[Point], &f64)| {
            let from = outside(ends[0], ends[1])?;
            let gaps = others.iter().map(|(o, w)| segments(from, ends[1], o[0], o[1]) - (width + *w) / 2.0);
            gaps.min_by(f64::total_cmp)
        };
        points.windows(2).zip(&run.widths).filter_map(gap).fold(f64::INFINITY, f64::min)
    }

    /// Whether a line comes closer to a pad than its volts ask for only where it leaves a pin
    /// of its own beside it, as the raster allows it.
    fn leaves(&self, run: &Run, p: &Terminal, (a, b): (Point, Point)) -> bool {
        let s = self.scene;
        let gap = run.widths.iter().fold(0.0, |w: f64, x| w.max(*x)) / 2.0 + s.apart.between(p.net, Some(run.net), run.layer.index());
        let mut beside = s.apart.neighbours(&s.pads, p, s.board.rules.track_mm);
        beside.retain(|o| o.net == Some(run.net));
        let steps = (nihilo_geom::length((b.0 - a.0, b.1 - a.1)) / LOOK_MM).ceil().max(1.0) as usize;
        (0..=steps)
            .map(|i| between(a, b, i as f64 / steps as f64))
            .all(|q| p.shape.distance_to(q) >= gap - ROUNDING || beside.iter().any(|o| o.shape.distance_to(q) < PIN_RELIEF_MM))
    }

    /// Tracks of one net lie as close to each other as they like. Two that only just touch would make
    /// copper narrower than any track; a third one on the seam makes one piece of them. Those that would lie in the gap between
    /// two pins of their own net come second: they are for where the finished copper, with its areas, is still too narrow.
    fn seams(&self) -> (Vec<Track>, Vec<Track>) {
        let s = self.scene;
        let (mut out, mut between_pins): (Vec<Track>, Vec<Track>) = Default::default();
        let pieces: Vec<(&Run, Track)> = self.runs.iter().flat_map(|run| run.tracks().map(move |t| (run, t))).collect();
        for (i, (run, a)) in pieces.iter().enumerate() {
            for (j, (_, b)) in pieces[i + 1..].iter().enumerate().filter(|(_, (_, b))| (b.net, b.layer) == (a.net, a.layer)) {
                let least = a.width_mm.min(b.width_mm);
                let deep = (a.width_mm + b.width_mm) / 2.0 - segments(a.from, a.to, b.from, b.to);
                if deep < -TOUCH_MM || lens(least / 2.0, deep.max(0.0)) >= s.board.rules.track_mm {
                    continue;
                }
                let (from, to) = seam(a, b);
                let covered = |p: &Terminal| {
                    p.net == Some(a.net) && p.on.has(a.layer.index()) && [from, to].iter().all(|q| p.shape.distance_to(*q) == 0.0)
                };
                if self.joined(&pieces, i, i + 1 + j, between(from, to, 0.5)) {
                    continue;
                }
                let known = out.iter().chain(&between_pins).any(|t| (t.net, t.layer, t.from, t.to) == (a.net, a.layer, from, to));
                if known || s.pads.iter().any(covered) || !self.clear_of_others(run, from, to, least) {
                    continue;
                }
                let track = Track { net: a.net, layer: a.layer, width_mm: least, from, to };
                match self.gaps(run, from, to).next() {
                    None => out.push(track),
                    Some(_) if self.gaps(run, from, to).all(|gap| self.is_own(run, gap)) => between_pins.push(track),
                    Some(_) => {}
                }
            }
        }
        (out, between_pins)
    }

    /// Whether other copper joins two pieces close to a place where they touch, as at every bend: then
    /// nothing depends on that place.
    fn joined(&self, pieces: &[(&Run, Track)], i: usize, j: usize, at: Point) -> bool {
        let (a, near) = (&pieces[i].1, BESIDE * self.scene.board.rules.track_mm);
        let same = |t: &Track| (t.net, t.layer) == (a.net, a.layer) && point_segment(at, t.from, t.to) <= near;
        let around: Vec<usize> = (0..pieces.len()).filter(|k| same(&pieces[*k].1)).collect();
        let pads = self.scene.pads.iter().filter(|p| p.net == Some(a.net) && p.on.has(a.layer.index()) && p.shape.distance_to(at) <= near);
        let pads: Vec<&Terminal> = pads.collect();
        let (mut seen, mut left) = (vec![i], vec![i]);
        while let Some(k) = left.pop() {
            let t = &pieces[k].1;
            let through = |o: &Track| {
                segments(t.from, t.to, o.from, o.to) < SHORT_MM
                    || pads.iter().any(|p| [t, o].iter().all(|t| p.shape.distance_to_segment(t.from, t.to) == 0.0))
            };
            let next: Vec<usize> = around.iter().copied().filter(|o| !seen.contains(o) && through(&pieces[*o].1)).collect();
            seen.extend(&next);
            left.extend(next);
        }
        seen.contains(&j)
    }

    /// Whether a track of the net of `run` may lie here.
    fn clear(&self, run: &Run, a: Point, b: Point, width: f64) -> bool {
        self.gaps(run, a, b).next().is_none() && self.clear_of_others(run, a, b, width)
    }

    /// The gaps between pins that a track would run through.
    fn gaps(&self, run: &Run, a: Point, b: Point) -> impl Iterator<Item = &Shape> {
        let crossed = self.scene.gaps.iter().filter(move |(layer, gap)| *layer == run.layer && gap.distance_to_segment(a, b) <= 0.0);
        crossed.map(|(_, gap)| gap)
    }

    /// Whether the pins on both sides of a gap belong to the net of `run`.
    fn is_own(&self, run: &Run, gap: &Shape) -> bool {
        let own = self.scene.pads.iter().filter(|p| p.on.has(run.layer.index()) && p.net == Some(run.net));
        own.filter(|p| p.shape.distance(gap) < TOUCH_MM).count() > 1
    }

    /// The same, whatever gaps between pins it runs through.
    fn clear_of_others(&self, run: &Run, a: Point, b: Point, width: f64) -> bool {
        let (s, r, half, side) = (self.scene, &self.scene.board.rules, width / 2.0, run.layer.index());
        let far = |gap: f64, least: f64| gap >= least - ROUNDING;
        let pads = || s.pads.iter().filter(|p| p.on.has(side) && p.net != Some(run.net));
        let holes = || s.holes.iter().filter(|h| !h.plated || h.net != Some(run.net)).filter_map(|h| Some((h, h.keep?)));
        let closed = || s.closed.iter().filter(|k| k.on.has(side) && k.tracks);
        s.inside(a, half)
            && s.inside(b, half)
            && pads().all(|p| {
                let gap = p.shape.distance_to_segment(a, b);
                far(gap, half + s.apart.between(p.net, Some(run.net), side))
                    || far(gap, half + r.clearance_mm) && self.leaves(run, p, (a, b))
            })
            && holes().all(|(h, keep)| far(h.shape.distance_to_segment(a, b), half + keep))
            && closed().all(|k| far(k.area.distance_to_segment(a, b), half + CLEAR_OF_KEEPOUT))
            && self.vias.iter().all(|v| {
                v.net == run.net
                    || far(point_segment((v.x_mm, v.y_mm), a, b), half + s.via_reach() + s.apart.at_via(Some(v.net), Some(run.net)))
            })
            && self.runs.iter().filter(|o| o.net != run.net && o.layer == run.layer).all(|o| {
                let pieces = o.points.windows(2).zip(&o.widths);
                pieces
                    .into_iter()
                    .all(|(p, w)| far(segments(p[0], p[1], a, b), half + w / 2.0 + s.apart.between(Some(o.net), Some(run.net), side)))
            })
    }
}

/// How wide the common part of two discs is that reach so deep into each other.
fn lens(radius: f64, deep: f64) -> f64 {
    2.0 * (radius * deep - deep * deep / 4.0).max(0.0).sqrt()
}

/// The line that a third track takes to cover the place where two touch: along them if they run side
/// by side, from one to the other otherwise.
fn seam(a: &Track, b: &Track) -> (Point, Point) {
    let onto = |p: Point, t: &Track| {
        let (dx, dy) = (t.to.0 - t.from.0, t.to.1 - t.from.1);
        let at = ((p.0 - t.from.0) * dx + (p.1 - t.from.1) * dy) / (dx * dx + dy * dy);
        between(t.from, t.to, at.clamp(0.0, 1.0))
    };
    let least = segments(a.from, a.to, b.from, b.to);
    // The closest places of two lines that do not cross are at an end of one of them.
    let ends = [(a.from, onto(a.from, b)), (a.to, onto(a.to, b)), (onto(b.from, a), b.from), (onto(b.to, a), b.to)];
    let mut touching: Vec<(Point, Point)> = Vec::new();
    for (p, q) in ends {
        if nihilo_geom::length((p.0 - q.0, p.1 - q.1)) <= least + TOUCH_MM
            && !touching.iter().any(|(o, _)| nihilo_geom::length((o.0 - p.0, o.1 - p.1)) < SHORT_MM)
        {
            touching.push((p, q));
        }
    }
    match touching[..] {
        [(p, q), (v, w), ..] => (between(p, q, 0.5), between(v, w, 0.5)),
        [(p, q)] => (p, q),
        [] => (a.from, a.from),
    }
}

fn between(a: Point, b: Point, t: f64) -> Point {
    (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1))
}

/// The first place on a line, from 0 to 1, from which on something is so.
fn first(is_so: impl Fn(f64) -> bool) -> f64 {
    let (mut near, mut far) = (0.0, 1.0);
    while far - near > 1e-6 {
        let t = (near + far) / 2.0;
        if is_so(t) { far = t } else { near = t }
    }
    far
}

fn unit(a: Point, b: Point) -> Point {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = nihilo_geom::length((dx, dy));
    (dx / length, dy / length)
}

#[cfg(test)]
mod tests {
    use super::super::Care;
    use super::super::trial::{Random, device, pad};
    use super::*;

    /// A pad somewhere around the end of a run.
    fn around(rng: &mut Random, end: Point) -> Terminal {
        let size = (0.05 * (12 + rng.below(20)) as f64, 0.05 * (12 + rng.below(20)) as f64);
        let mut off = |size: f64| 0.05 * (rng.below(9) as f64 - 4.0) * (size / 0.4 - 0.5).clamp(0.0, 1.0);
        pad(0, (end.0 + off(size.0), end.1 + off(size.1)), size)
    }

    /// Straight and diagonal pieces, many of them short, with bends of 45 and 90
    /// degrees.
    fn run(rng: &mut Random) -> Run {
        let mut points = vec![(13.0, 10.0)];
        let mut way = rng.below(8);
        let pieces = 1 + rng.below(4);
        for _ in 0..pieces {
            let (steps, a) = ((1 + rng.below(9)) as f64, points[points.len() - 1]);
            let (dx, dy) = [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (-1.0, 1.0), (-1.0, 0.0), (-1.0, -1.0), (0.0, -1.0), (1.0, -1.0)][way];
            points.push((a.0 + 0.1 * steps * dx, a.1 + 0.1 * steps * dy));
            way = (way + [1, 2, 6, 7][rng.below(4)]) % 8;
        }
        let widths = (0..pieces).map(|_| [0.2, 0.4][rng.below(2)]).collect();
        Run { net: 0, layer: Copper::TOP, points, widths, pads: [Some(0), Some(1)] }
    }

    /// However its ends are moved, a run leads from pad to pad, straight and at 45
    /// degrees.
    #[test]
    fn moved_ends_bend_nothing() {
        let d = device();
        let mut rng = Random(9);
        for round in 0..5000 {
            let run = run(&mut rng);
            let mut scene = Scene::new(&d, &[], &Care::default());
            scene.pads = vec![around(&mut rng, run.points[0]), around(&mut rng, run.points[run.points.len() - 1])];
            let before = run.points.clone();
            let mut s = Sheet { scene: &scene, runs: vec![run], vias: &[] };
            s.move_ends();
            let tracks: Vec<Track> = s.runs[0].tracks().collect();
            let what = format!("round {round}: {before:?} became {tracks:?}");
            for t in &tracks {
                let (dx, dy) = ((t.to.0 - t.from.0).abs(), (t.to.1 - t.from.1).abs());
                assert!(dx.min(dy).min((dx - dy).abs()) < 1e-6, "{what}");
            }
            assert!(tracks.windows(2).all(|w| nihilo_geom::length((w[0].to.0 - w[1].from.0, w[0].to.1 - w[1].from.1)) < 1e-6), "{what}");
            let ways: Vec<Point> = tracks.iter().map(|t| unit(t.from, t.to)).collect();
            assert!(ways.windows(2).all(|w| w[0].0 * w[1].0 + w[0].1 * w[1].1 > -1e-4), "sharp in {what}");
            if let (Some(first), Some(last)) = (tracks.first(), tracks.last()) {
                assert!(scene.pads[0].shape.distance_to(first.from) == 0.0 && scene.pads[1].shape.distance_to(last.to) == 0.0, "{what}");
            }
        }
    }

    /// Two tracks that leave a pad side by side do not end up on each other.
    #[test]
    fn neighbours_stay_apart() {
        let d = device();
        let mut scene = Scene::new(&d, &[], &Care::default());
        scene.pads = vec![pad(0, (7.72, 10.25), (0.76, 0.85)), pad(0, (6.775, 11.8), (0.75, 1.0)), pad(0, (8.725, 11.8), (0.75, 1.0))];
        let run = |points: [Point; 3], end| Run {
            net: 0,
            layer: Copper::TOP,
            points: points.into(),
            widths: vec![0.2; 2],
            pads: [Some(0), Some(end)],
        };
        let runs = vec![run([(7.5, 10.5), (7.5, 10.9), (7.0, 11.4)], 1), run([(8.0, 10.5), (8.0, 10.9), (8.5, 11.4)], 2)];
        let mut s = Sheet { scene: &scene, runs, vias: &[] };
        s.move_ends();
        for a in s.runs[0].tracks() {
            for b in s.runs[1].tracks() {
                let above =
                    |t: &Track| Shape::stroke(t.from, t.to, t.width_mm).distance(&Shape::stroke((0.0, 10.8), (20.0, 10.8), 0.0)) == 0.0;
                let gap = segments(a.from, a.to, b.from, b.to) - 0.2;
                assert!(!above(&a) || !above(&b) || gap >= d.board.rules.clearance_mm, "{a:?} and {b:?} are {gap} apart");
            }
        }
    }

    /// Tracks of one net that only just touch become one piece, side by side and with an end at a side:
    /// the rule check measures no neck.
    #[test]
    fn nothing_hangs_by_a_hair() {
        let d = device();
        let mut scene = Scene::new(&d, &[], &Care::default());
        scene.pads.clear();
        let run = |points: &[Point], width: f64| Run {
            net: 0,
            layer: Copper::TOP,
            points: points.to_vec(),
            widths: vec![width; points.len() - 1],
            pads: [None, None],
        };
        let cases = [
            // Out of two pins 0.5 mm apart, moved to each other by 0.05 mm each, and only for a short way.
            [run(&[(8.0, 8.0), (8.0, 11.0), (7.0, 12.0)], 0.4), run(&[(9.4, 9.96), (8.4, 10.96), (8.4, 14.0)], 0.4)],
            [run(&[(8.0, 8.0), (8.0, 14.0)], 0.4), run(&[(12.0, 11.0), (8.4, 11.0)], 0.4)],
            [run(&[(8.0, 8.0), (8.0, 14.0)], 0.4), run(&[(12.0, 11.0), (8.39, 11.0)], 0.4)],
            [run(&[(6.0, 6.0), (10.0, 10.0)], 0.4), run(&[(10.4, 10.0), (14.0, 10.0)], 0.4)],
        ];
        let narrow = |tracks: Vec<Track>| {
            let l = Layout { tracks, ..Layout::default() };
            crate::drc(&d, &l).0.iter().filter(|x| x.code == "F014").count()
        };
        for (i, runs) in cases.into_iter().enumerate() {
            let s = Sheet { scene: &scene, runs: runs.into(), vias: &[] };
            let tracks: Vec<Track> = s.runs.iter().flat_map(Run::tracks).collect();
            assert!(narrow(tracks.clone()) > 0, "case {i} is none");
            assert_eq!(narrow(tracks.into_iter().chain(s.seams().0).collect()), 0, "case {i}: {:?}", s.seams());
        }
        // In the gap between two pins of one net, which another track joins a little farther on.
        let joined = [
            run(&[(10.0, 10.05), (14.0, 10.05)], 0.4),
            run(&[(10.0, 10.45), (6.0, 10.45)], 0.4),
            run(&[(10.75, 10.05), (10.75, 10.35), (10.6, 10.5), (10.0, 10.5)], 0.4),
        ];
        scene.pads = vec![pad(0, (10.0, 10.0), (1.2, 0.3)), pad(0, (10.0, 10.5), (1.2, 0.3))];
        scene.gaps = vec![(Copper::TOP, Shape::rect((10.0, 10.25), (1.2, 0.2), 0.0, 0.0))];
        let s = Sheet { scene: &scene, runs: joined.into(), vias: &[] };
        let tracks: Vec<Track> = s.runs.iter().flat_map(Run::tracks).collect();
        assert!(narrow(tracks.clone()) > 0 && s.seams().0.is_empty());
        assert_eq!(narrow(tracks.into_iter().chain(s.seams().1).collect()), 0, "{:?}", s.seams());
        // Beside a pin of another net the gap stays free.
        scene.pads[1].net = Some(1);
        let runs = vec![run(&[(10.0, 10.05), (14.0, 10.05)], 0.4), run(&[(10.0, 10.45), (6.0, 10.45)], 0.4)];
        assert_eq!(Sheet { scene: &scene, runs, vias: &[] }.seams(), (vec![], vec![]));
        scene.gaps.clear();
        // Bends, a branch and two tracks out of one pad are one piece already.
        let bend = run(&[(8.0, 8.0), (8.0, 9.0), (8.1, 9.1), (8.1, 9.2), (8.3, 9.4), (8.3, 12.0)], 0.2);
        let branch = run(&[(8.3, 11.0), (8.4, 11.1), (8.4, 11.3), (9.0, 11.9)], 0.2);
        assert!(Sheet { scene: &scene, runs: vec![bend, branch], vias: &[] }.seams().0.is_empty());
        scene.pads = vec![pad(0, (8.2, 8.0), (0.8, 0.8))];
        let runs = vec![run(&[(8.0, 8.0), (8.0, 14.0)], 0.4), run(&[(8.4, 8.0), (8.4, 8.7), (10.0, 10.3)], 0.4)];
        assert!(Sheet { scene: &scene, runs, vias: &[] }.seams().0.is_empty());
        scene.pads.clear();
        // With room between them they stay two.
        let runs = vec![run(&[(8.0, 8.0), (8.0, 14.0)], 0.4), run(&[(8.5, 8.0), (8.5, 14.0)], 0.4)];
        assert!(Sheet { scene: &scene, runs, vias: &[] }.seams().0.is_empty());
    }
}
