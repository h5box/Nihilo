//! Two tracks from the line in their middle, equally long.

use super::field::Field;
use super::search::{Change, Way};
use super::{Form, Laid, along, dot, left, length, minus};
use crate::layout::route::scene::Scene;
use nihilo_geom::{Point, segments};
use nihilo_ir::{Copper, NetPair, Track, Via};

/// A difference of the lengths up to this part of what is allowed stays: every detour
/// reflects a little.
const WORTH: f64 = 0.25;
/// Nor is anything shorter than this made up for.
const LEAST_MM: f64 = 0.02;
/// How often a track may leave its line to become longer.
const MOST_DETOURS: usize = 12;
/// Out by some way and back at 45 degrees is longer by this much of it: 2 (sqrt(2) - 1).
const LONGER: f64 = 0.828_427_124_746_190_1;
/// Nowhere may the two be apart for longer than this, says the rule check, here with a margin.
const WIDEST_MM: f64 = 2.5;
/// Between places at which a detour is tried.
const TRY_MM: f64 = 0.1;

/// A straight piece of one track.
#[derive(Clone, Copy, Debug)]
struct Piece {
    layer: usize,
    from: Point,
    to: Point,
    width: f64,
    /// Runs beside the other track.
    paired: bool,
}

/// `None` where something is in the way that the search did not see.
pub fn draw(s: &Scene, field: &Field, pair: &NetPair, w: &Way) -> Option<Laid> {
    let mut lines = [0, 1].map(|net| line(s, w, net));
    let long = lines.each_ref().map(|l| l.iter().map(Piece::mm).sum::<f64>());
    let short = usize::from(long[1] < long[0]);
    let differ = (long[0] - long[1]).abs();
    if differ > LEAST_MM.max(WORTH * pair.skew_mm) {
        let outwards = if (short == 0) == w.first_is_left { 1.0 } else { -1.0 };
        if let Some(line) = longer(field, pair.nets[short], &lines[short], differ, outwards) {
            lines[short] = line;
        }
    }
    let mut out = Laid::default();
    for (net, line) in pair.nets.into_iter().zip(&lines) {
        for p in line {
            if !field.takes_track(p.layer, net, (p.from, p.to), p.width) {
                return None;
            }
            out.tracks.push(Track { net, layer: Copper(p.layer as u8), width_mm: p.width, from: p.from, to: p.to });
        }
    }
    let r = &s.board.rules;
    let gap = |a: &Piece, b: &Piece| segments(a.from, a.to, b.from, b.to) - (a.width + b.width) / 2.0;
    let too_close = |a: &Piece, b: &Piece| a.layer == b.layer && gap(a, b) < r.clearance_mm - 1e-6;
    if lines[0].iter().any(|a| lines[1].iter().any(|b| too_close(a, b))) {
        return None;
    }
    let via = |net, (x_mm, y_mm): Point| Via { net, x_mm, y_mm, drill_mm: r.via_drill_mm, diameter_mm: r.via_mm };
    for c in &w.changes {
        out.vias.extend([0, 1].map(|net| via(pair.nets[net], c.via(w, net))));
        out.vias.extend(c.ground.iter().flatten().filter_map(|at| Some(via(s.poured?, *at))));
    }
    Some(out)
}

impl Change {
    fn via(&self, w: &Way, net: usize) -> Point {
        along(self.at, left(self.way), side(w, net) * self.half)
    }
}

/// 1 for the track on the left, -1 for the other.
fn side(w: &Way, net: usize) -> f64 {
    if (net == 0) == w.first_is_left { 1.0 } else { -1.0 }
}

impl Piece {
    fn mm(&self) -> f64 {
        length(minus(self.to, self.from))
    }
}

/// The track of one net from pad to pad.
fn line(s: &Scene, w: &Way, net: usize) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let lay = |out: &mut Vec<Piece>, layer: usize, points: &[Point], width: f64, paired: bool| {
        let pieces = points.windows(2).map(|p| Piece { layer, from: p[0], to: p[1], width, paired });
        out.extend(pieces.filter(|p| p.mm() > 1e-6));
    };
    lay(&mut out, w.from.form.layer, &w.from.points(s, net), w.from.width, false);
    let mut form: Form = w.from.form;
    for (k, middle) in w.pieces.iter().enumerate() {
        let mut points: Vec<Point> = Vec::new();
        let before = k.checked_sub(1).map(|k| &w.changes[k]);
        let after = w.changes.get(k);
        // From the via back to its place beside the other, and again before the next one.
        let mut core = middle.clone();
        if let Some(c) = before {
            points.push(c.via(w, net));
            core.insert(0, along(c.at, c.way, c.half - form.half));
        }
        if let Some(c) = after {
            core.push(along(c.at, c.way, form.half - c.half));
        }
        core.dedup_by(|b, a| length(minus(*b, *a)) < 1e-6);
        let ways: Vec<Point> = core.windows(2).map(|p| unit(p[0], p[1])).collect();
        for (i, p) in core.iter().enumerate() {
            let (a, b) = (ways[i.saturating_sub(1).min(ways.len() - 1)], ways[i.min(ways.len() - 1)]);
            let (n, m) = (left(a), left(b));
            let by = side(w, net) * form.half / (1.0 + dot(n, m));
            points.push((p.0 + by * (n.0 + m.0), p.1 + by * (n.1 + m.1)));
        }
        points.extend(after.map(|c| c.via(w, net)));
        lay(&mut out, form.layer, &points, form.width, true);
        if let Some(c) = after {
            form = c.to;
        }
    }
    let mut last = w.to.points(s, net);
    last.reverse();
    lay(&mut out, w.to.form.layer, &last, w.to.width, false);
    out
}

fn unit(a: Point, b: Point) -> Point {
    let to = minus(b, a);
    let mm = length(to);
    (to.0 / mm, to.1 / mm)
}

/// The same track with detours away from the other one, until it is longer by `by`.
fn longer(field: &Field, net: usize, line: &[Piece], by: f64, outwards: f64) -> Option<Vec<Piece>> {
    let width = line.iter().find(|p| p.paired)?.width;
    let highest = 3.0 * width;
    let least = (by / (LONGER * highest)).ceil().max(1.0) as usize;
    let high = |count: usize| by / (LONGER * count as f64);
    // Where the way is too short for several low ones, fewer that go farther out.
    let wide = (1..least).rev().filter(|count| 2.0 * high(*count) + 2.0 * width <= WIDEST_MM);
    (least..=MOST_DETOURS.max(least)).chain(wide).find_map(|count| detours(field, net, line, count, high(count), outwards))
}

fn detours(field: &Field, net: usize, line: &[Piece], count: usize, high: f64, outwards: f64) -> Option<Vec<Piece>> {
    let mut left_over = count;
    let mut out = Vec::new();
    for (i, p) in line.iter().enumerate() {
        if !p.paired || left_over == 0 {
            out.push(*p);
            continue;
        }
        let way = unit(p.from, p.to);
        let aside = (outwards * left(way).0, outwards * left(way).1);
        let flat = 2.0 * p.width;
        let span = 2.0 * high + flat;
        let (mut done, mut at) = (0.0, p.width);
        while left_over > 0 && at + span + p.width <= p.mm() {
            let a = along(p.from, way, at);
            let b = along(along(a, way, high), aside, high);
            let c = along(b, way, flat);
            let e = along(a, way, span);
            let corners = [a, b, c, e];
            // Nor may it meet its own net, or the way round would be none.
            let gap = field.s.board.rules.clearance_mm + p.width;
            let others = line.iter().enumerate().filter(|(j, o)| j.abs_diff(i) > 1 && o.layer == p.layer);
            let apart = |a, b| {
                others.clone().all(|(_, o)| segments(a, b, o.from, o.to) >= gap) && field.is_clear_of_pads(p.layer, net, (a, b), gap)
            };
            if corners.windows(2).all(|w| field.takes_track(p.layer, net, (w[0], w[1]), p.width) && apart(w[0], w[1])) {
                let start = along(p.from, way, done);
                out.push(Piece { from: start, to: a, ..*p });
                out.extend(corners.windows(2).map(|w| Piece { from: w[0], to: w[1], ..*p }));
                (done, at) = (at + span, at + span + flat);
                left_over -= 1;
            } else {
                at += TRY_MM;
            }
        }
        out.push(Piece { from: along(p.from, way, done), ..*p });
    }
    (left_over == 0).then_some(out)
}
