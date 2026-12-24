//! Reads from the finished copper which pads are connected.

use super::net::Sets;
use super::scene::{Kind, Scene, Terminal};
use crate::layout::pour::{Anchor, Fill, are_one};
use nihilo_geom::{Shape, TOLERANCE_MM, point_segment, segments};
use nihilo_ir::{Layout, NetId, Polygon, Track, Unrouted};

/// Rounding of coordinates.
const TOUCH_MM: f64 = 1e-5;

/// The shortest connections that would join what is still apart.
pub fn missing(s: &Scene, l: &Layout, fills: &[Fill]) -> Vec<Unrouted> {
    (0..s.kinds.len()).flat_map(|net| Copper::of(s, l, net).missing(fills)).collect()
}

/// What one net consists of, by numbers in the scene and in the layout, and
/// what of it is connected: first the pads, then the vias, then the tracks.
struct Copper<'a> {
    s: &'a Scene<'a>,
    l: &'a Layout,
    net: NetId,
    pads: Vec<usize>,
    vias: Vec<usize>,
    tracks: Vec<usize>,
    sets: Sets,
}

impl<'a> Copper<'a> {
    fn of(s: &'a Scene<'a>, l: &'a Layout, net: NetId) -> Self {
        let pads: Vec<usize> = (0..s.pads.len()).filter(|i| s.pads[*i].net == Some(net) && s.pads[*i].kind != Kind::Track).collect();
        let vias: Vec<usize> = (0..l.vias.len()).filter(|i| l.vias[*i].net == net).collect();
        let tracks: Vec<usize> = (0..l.tracks.len()).filter(|i| l.tracks[*i].net == net).collect();
        let sets = Sets::new(pads.len() + vias.len() + tracks.len());
        Copper { s, l, net, pads, vias, tracks, sets }
    }

    fn missing(mut self, fills: &[Fill]) -> Vec<Unrouted> {
        self.join_pads();
        for i in 0..self.tracks.len() {
            self.join_track(i);
        }
        let net = self.net;
        for piece in fills.iter().filter(|f| f.net == net).flat_map(|f| &f.pieces) {
            self.join_anchors(piece);
        }
        self.what_is_left()
    }

    /// Pads that lie on each other.
    fn join_pads(&mut self) {
        for i in 0..self.pads.len() {
            for j in i + 1..self.pads.len() {
                let (a, b) = (&self.s.pads[self.pads[i]], &self.s.pads[self.pads[j]]);
                let same_side = (0..self.s.roles.len()).any(|layer| a.on.has(layer) && b.on.has(layer));
                if same_side && self.overlap(&a.shape, &b.shape) {
                    self.sets.join(i, j);
                }
            }
        }
    }

    fn overlap(&self, a: &Shape, b: &Shape) -> bool {
        let copper = |s: &Shape| [Polygon::from(s.polygon(TOLERANCE_MM))];
        a.distance(b) == 0.0 && are_one(&copper(a), &copper(b), self.s.board.rules.track_mm / 2.0)
    }

    /// A track with the pads, vias and later tracks that it meets.
    fn join_track(&mut self, i: usize) {
        let t = &self.l.tracks[self.tracks[i]];
        let rim = self.s.board.rules.track_mm / 2.0 - 0.01;
        let (first_via, first_track) = (self.pads.len(), self.pads.len() + self.vias.len());
        for j in 0..self.pads.len() {
            let p = &self.s.pads[self.pads[j]];
            if p.on.has(t.layer.index()) && self.ends_in(t, p, rim) {
                self.sets.join(first_track + i, j);
            }
        }
        for j in 0..self.vias.len() {
            let v = &self.l.vias[self.vias[j]];
            if point_segment((v.x_mm, v.y_mm), t.from, t.to) < v.diameter_mm / 2.0 - rim {
                self.sets.join(first_track + i, first_via + j);
            }
        }
        for j in i + 1..self.tracks.len() {
            let o = &self.l.tracks[self.tracks[j]];
            if o.layer == t.layer && segments(t.from, t.to, o.from, o.to) < TOUCH_MM {
                self.sets.join(first_track + i, first_track + j);
            }
        }
    }

    fn ends_in(&self, t: &Track, pad: &Terminal, rim: f64) -> bool {
        let gap = |shape: &Shape| shape.distance_to_segment(t.from, t.to);
        gap(&pad.core(rim)) < TOUCH_MM || gap(&pad.shape) == 0.0 && self.overlap(&pad.shape, &Shape::stroke(t.from, t.to, t.width_mm))
    }

    fn join_anchors(&mut self, piece: &[Anchor]) {
        let (first_via, first_track) = (self.pads.len(), self.pads.len() + self.vias.len());
        let item = |a: &Anchor| match a {
            Anchor::Pad(p) => self.pads.binary_search(p).ok(),
            Anchor::Via(v) => self.vias.binary_search(v).ok().map(|i| first_via + i),
            Anchor::Track(t) => self.tracks.binary_search(t).ok().map(|i| first_track + i),
        };
        let items: Vec<usize> = piece.iter().filter_map(item).collect();
        items.windows(2).for_each(|w| self.sets.join(w[0], w[1]));
    }

    /// The closest two groups of pads first, until all belong together.
    fn what_is_left(mut self) -> Vec<Unrouted> {
        let pad = |i: usize| &self.s.pads[self.pads[i]];
        let mut out = Vec::new();
        loop {
            let mut best: Option<(f64, usize, usize)> = None;
            for i in 0..self.pads.len() {
                for j in i + 1..self.pads.len() {
                    if self.sets.root(i) != self.sets.root(j) {
                        let gap = pad(i).shape.distance(&pad(j).shape);
                        if best.is_none_or(|(least, ..)| gap < least) {
                            best = Some((gap, i, j));
                        }
                    }
                }
            }
            let Some((_, i, j)) = best else { return out };
            self.sets.join(i, j);
            out.push(Unrouted { net: self.net, from: pad(i).at, to: pad(j).at });
        }
    }
}
