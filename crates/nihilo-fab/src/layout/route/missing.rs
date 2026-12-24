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
            // One that ends on a wide track, beside its middle, is joined to it as well.
            let gap = segments(t.from, t.to, o.from, o.to);
            let line = |t: &Track| Shape::stroke(t.from, t.to, t.width_mm);
            let meet = || gap < (t.width_mm + o.width_mm) / 2.0 && self.overlap(&line(t), &line(o));
            if o.layer == t.layer && (gap < TOUCH_MM || meet()) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_ir::{Copper, Face, Placement};
    use nihilo_lang::{Project, compile};

    /// A thin track that ends on a wide one is joined to it, also beside the middle of that. One
    /// that only touches its rim is not: the factory may leave a slit there.
    #[test]
    fn tracks_meet_with_their_copper() {
        let mut project = Project::detached();
        let source = "use passive\ndevice Two { net GND ground\n net A\n A -- a: Res(1k) -- GND\n A -- b: Res(1k) -- GND\n\
                      board { size 30mm x 30mm; test-points none } }";
        project.overlay.insert("hw/main.nhl".into(), source.into());
        let d = compile(&project).design.unwrap();
        let parts = ["a", "b"].map(|p| d.part_by_path(p).unwrap());
        let mut placements = vec![
            Placement { part: parts[0], x_mm: 8.0, y_mm: 10.0, rot_deg: 0.0, face: Face::Top },
            Placement { part: parts[1], x_mm: 8.0, y_mm: 20.0, rot_deg: 0.0, face: Face::Top },
        ];
        placements.sort_by_key(|p| p.part);
        let s = Scene::new(&d, &placements);
        let net = d.nets.iter().position(|n| n.name == "A").unwrap();
        let ends: Vec<_> = s.pads.iter().filter(|p| p.net == Some(net)).map(|p| p.at).collect();
        let [(x, y), (_, high)] = ends[..] else { panic!("{ends:?}") };
        let track = |width_mm, from, to| Track { net, layer: Copper(0), width_mm, from, to };
        let thin = d.board.rules.track_mm;
        let left = |beside: f64| {
            let tracks = vec![
                track(2.0 * thin, (x, y), (x, y + 5.0)),
                track(thin, (x - beside, y + 4.0), (x - 2.0, y + 4.0)),
                track(thin, (x - 2.0, y + 4.0), (x - 2.0, high)),
                track(thin, (x - 2.0, high), (x, high)),
            ];
            let l = Layout { tracks, placements: placements.clone(), ..Layout::default() };
            missing(&s, &l, &[]).into_iter().filter(|u| u.net == net).count()
        };
        assert_eq!([0.0, 0.4, 1.49, 2.0].map(|k| left(k * thin)), [0, 0, 1, 1]);
    }
}
