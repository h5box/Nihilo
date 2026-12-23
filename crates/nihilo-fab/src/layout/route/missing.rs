//! Reads from the finished copper which pads are connected.

use super::net::Sets;
use super::scene::Scene;
use crate::layout::pour::{Anchor, Fill, are_one};
use nihilo_geom::{Shape, TOLERANCE_MM, point_segment, segments};
use nihilo_ir::{Layout, NetId, Polygon, Track, Unrouted};

/// Rounding of coordinates.
const TOUCH_MM: f64 = 1e-5;

/// The shortest connections that would join what is still apart.
pub fn missing(s: &Scene, l: &Layout, fills: &[Fill]) -> Vec<Unrouted> {
    (0..s.kinds.len()).flat_map(|net| of_net(s, l, fills, net)).collect()
}

fn overlap(a: &Shape, b: &Shape, half: f64) -> bool {
    let copper = |s: &Shape| [Polygon::from(s.polygon(TOLERANCE_MM))];
    a.distance(b) == 0.0 && are_one(&copper(a), &copper(b), half)
}

fn of_net(s: &Scene, l: &Layout, fills: &[Fill], net: NetId) -> Vec<Unrouted> {
    let pads: Vec<usize> = (0..s.pads.len()).filter(|i| s.pads[*i].net == Some(net)).collect();
    let vias: Vec<usize> = (0..l.vias.len()).filter(|i| l.vias[*i].net == net).collect();
    let numbers: Vec<usize> = (0..l.tracks.len()).filter(|i| l.tracks[*i].net == net).collect();
    let tracks: Vec<&Track> = numbers.iter().map(|i| &l.tracks[*i]).collect();
    let (first_via, first_track) = (pads.len(), pads.len() + vias.len());
    let mut sets = Sets::new(first_track + tracks.len());
    let rim = s.board.rules.track_mm / 2.0 - 0.01;
    let covers = |a: &Shape, b: &Shape| overlap(a, b, s.board.rules.track_mm / 2.0);
    for (i, a) in pads.iter().map(|p| &s.pads[*p]).enumerate() {
        for (j, b) in pads.iter().map(|p| &s.pads[*p]).enumerate().skip(i + 1) {
            let same_side = (0..2).any(|side| a.on[side] && b.on[side]);
            if same_side && covers(&a.shape, &b.shape) {
                sets.join(i, j);
            }
        }
    }
    for (i, t) in tracks.iter().enumerate() {
        let gap = |shape: &Shape| shape.distance_to_segment(t.from, t.to);
        for (j, p) in pads.iter().map(|p| &s.pads[*p]).enumerate() {
            let ends_in =
                || gap(&p.core(rim)) < TOUCH_MM || gap(&p.shape) == 0.0 && covers(&p.shape, &Shape::stroke(t.from, t.to, t.width_mm));
            if p.on[t.layer.index()] && ends_in() {
                sets.join(first_track + i, j);
            }
        }
        for (j, v) in vias.iter().map(|v| &l.vias[*v]).enumerate() {
            if point_segment((v.x_mm, v.y_mm), t.from, t.to) < v.diameter_mm / 2.0 - rim {
                sets.join(first_track + i, first_via + j);
            }
        }
        for (j, o) in tracks.iter().enumerate().skip(i + 1) {
            if o.layer == t.layer && segments(t.from, t.to, o.from, o.to) < TOUCH_MM {
                sets.join(first_track + i, first_track + j);
            }
        }
    }
    for piece in fills.iter().filter(|f| f.net == Some(net)).flat_map(|f| &f.pieces) {
        let item = |a: &Anchor| match a {
            Anchor::Pad(p) => pads.binary_search(p).ok(),
            Anchor::Via(v) => vias.binary_search(v).ok().map(|i| first_via + i),
            Anchor::Track(t) => numbers.binary_search(t).ok().map(|i| first_track + i),
        };
        let items: Vec<usize> = piece.iter().filter_map(item).collect();
        items.windows(2).for_each(|w| sets.join(w[0], w[1]));
    }
    let mut out = Vec::new();
    // The closest two groups first, until all belong together.
    loop {
        let mut best: Option<(f64, usize, usize)> = None;
        for i in 0..pads.len() {
            for j in i + 1..pads.len() {
                if sets.root(i) != sets.root(j) {
                    let gap = s.pads[pads[i]].shape.distance(&s.pads[pads[j]].shape);
                    if best.is_none_or(|(least, ..)| gap < least) {
                        best = Some((gap, i, j));
                    }
                }
            }
        }
        let Some((_, i, j)) = best else { return out };
        sets.join(i, j);
        out.push(Unrouted { net, from: s.pads[pads[i]].at, to: s.pads[pads[j]].at });
    }
}
