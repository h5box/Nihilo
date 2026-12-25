//! Reads from the finished copper which pads are connected, and which tracks are one too many.

use super::net::Sets;
use super::scene::{Kind, Scene, Terminal};
use crate::layout::pour::{Anchor, Fill, are_one};
use nihilo_geom::{Shape, TOLERANCE_MM, grow, point_segment, segments, subtract};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Layout, NetId, Polygon, Track, Unrouted};

/// The rim of an area is drawn closer to the ideal one than this.
const ROUNDING_MM: f64 = 0.01;

/// Rounding of coordinates.
const TOUCH_MM: f64 = 1e-5;

/// The shortest connections that would join what is still apart.
pub fn missing(s: &Scene, l: &Layout, fills: &[Fill]) -> Vec<Unrouted> {
    (0..s.kinds.len()).flat_map(|net| Copper::of(s, l, net).missing(fills)).collect()
}

/// In how many groups the pads, the vias and the areas of a net are.
pub fn groups(s: &Scene, l: &Layout, net: NetId, fills: &[Fill]) -> usize {
    let mut net = Copper::of(s, l, net);
    net.join(fills);
    net.groups(&[])
}

/// Tracks that close a ring with the areas of a net that carries much. The current does not
/// care that the area is wide if there is a shorter way: it crowds into the thin track.
pub fn short_cuts(s: &Scene, l: &Layout, fills: &[Fill]) -> Vec<usize> {
    s.rooms.iter().flat_map(|room| Copper::of(s, l, room.net).short_cuts(fills)).collect()
}

/// What one net consists of, by numbers in the scene and in the layout, and
/// what of it is connected: first the pads, then the vias, then the tracks, then
/// the pieces of its areas.
struct Copper<'a> {
    s: &'a Scene<'a>,
    l: &'a Layout,
    net: NetId,
    pads: Vec<usize>,
    vias: Vec<usize>,
    tracks: Vec<usize>,
    joins: Vec<(usize, usize)>,
}

impl<'a> Copper<'a> {
    fn of(s: &'a Scene<'a>, l: &'a Layout, net: NetId) -> Self {
        let pads: Vec<usize> = (0..s.pads.len()).filter(|i| s.pads[*i].net == Some(net) && s.pads[*i].kind != Kind::Track).collect();
        let vias: Vec<usize> = (0..l.vias.len()).filter(|i| l.vias[*i].net == net).collect();
        let tracks: Vec<usize> = (0..l.tracks.len()).filter(|i| l.tracks[*i].net == net).collect();
        Copper { s, l, net, pads, vias, tracks, joins: Vec::new() }
    }

    fn missing(mut self, fills: &[Fill]) -> Vec<Unrouted> {
        self.join(fills);
        let sets = self.sets(&[]);
        self.what_is_left(sets)
    }

    /// Finds everything that touches.
    fn join(&mut self, fills: &[Fill]) {
        self.join_pads();
        for i in 0..self.tracks.len() {
            self.join_track(i);
        }
        let net = self.net;
        for (i, piece) in fills.iter().filter(|f| f.net == net).flat_map(|f| &f.pieces).enumerate() {
            self.join_anchors(i, piece);
        }
    }

    /// What is connected without some of the tracks; `gone` holds a sign for each of the first.
    fn sets(&self, gone: &[bool]) -> Sets {
        let first_track = self.pads.len() + self.vias.len();
        let is_gone = |i: usize| i >= first_track && gone.get(i - first_track) == Some(&true);
        let most = self.joins.iter().map(|(a, b)| a.max(b) + 1).max().unwrap_or(0);
        let mut sets = Sets::new(most.max(first_track + self.tracks.len()));
        self.joins.iter().filter(|(a, b)| !is_gone(*a) && !is_gone(*b)).for_each(|(a, b)| sets.join(*a, *b));
        sets
    }

    /// How many groups there are, tracks not counted.
    fn groups(&self, gone: &[bool]) -> usize {
        let first_track = self.pads.len() + self.vias.len();
        let mut sets = self.sets(gone);
        let all = (0..first_track).chain(first_track + self.tracks.len()..sets.len());
        let mut roots: Vec<usize> = all.map(|i| sets.root(i)).collect();
        roots.sort_unstable();
        roots.dedup();
        roots.len()
    }

    /// The thinnest go first, of these the longest.
    fn short_cuts(mut self, fills: &[Fill]) -> Vec<usize> {
        self.join(fills);
        let track = |i: usize| &self.l.tracks[self.tracks[i]];
        let long = |t: &Track| (t.from.0 - t.to.0).powi_(2) + (t.from.1 - t.to.1).powi_(2);
        let mut outside: Vec<usize> = (0..self.tracks.len()).filter(|i| self.stands_out(track(*i), fills)).collect();
        outside.sort_by(|a, b| track(*a).width_mm.total_cmp(&track(*b).width_mm).then(long(track(*b)).total_cmp(&long(track(*a)))));
        let mut gone = vec![false; self.tracks.len()];
        let fewest = self.groups(&gone);
        for i in outside {
            gone[i] = true;
            gone[i] = self.groups(&gone) == fewest;
        }
        (0..self.tracks.len()).filter(|i| gone[*i]).map(|i| self.tracks[i]).collect()
    }

    /// Whether a track is more than a part of an area.
    fn stands_out(&self, t: &Track, fills: &[Fill]) -> bool {
        let copper = Polygon::from(Shape::stroke(t.from, t.to, t.width_mm).polygon(TOLERANCE_MM));
        let areas = fills.iter().filter(|f| f.net == self.net && f.layer == t.layer);
        let rest = areas.fold(vec![copper], |rest, f| subtract(&rest, &f.polygons));
        !grow(&rest, -ROUNDING_MM).is_empty()
    }

    /// Pads that lie on each other.
    fn join_pads(&mut self) {
        for i in 0..self.pads.len() {
            for j in i + 1..self.pads.len() {
                let (a, b) = (&self.s.pads[self.pads[i]], &self.s.pads[self.pads[j]]);
                let same_side = (0..self.s.roles.len()).any(|layer| a.on.has(layer) && b.on.has(layer));
                if same_side && self.overlap(&a.shape, &b.shape) {
                    self.joins.push((i, j));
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
                self.joins.push((first_track + i, j));
            }
        }
        for j in 0..self.vias.len() {
            let v = &self.l.vias[self.vias[j]];
            if point_segment((v.x_mm, v.y_mm), t.from, t.to) < v.diameter_mm / 2.0 - rim {
                self.joins.push((first_track + i, first_via + j));
            }
        }
        for j in i + 1..self.tracks.len() {
            let o = &self.l.tracks[self.tracks[j]];
            // One that ends on a wide track, beside its middle, is joined to it as well.
            let gap = segments(t.from, t.to, o.from, o.to);
            let line = |t: &Track| Shape::stroke(t.from, t.to, t.width_mm);
            let meet = || gap < (t.width_mm + o.width_mm) / 2.0 && self.overlap(&line(t), &line(o));
            if o.layer == t.layer && (gap < TOUCH_MM || meet()) {
                self.joins.push((first_track + i, first_track + j));
            }
        }
    }

    fn ends_in(&self, t: &Track, pad: &Terminal, rim: f64) -> bool {
        let gap = |shape: &Shape| shape.distance_to_segment(t.from, t.to);
        gap(&pad.core(rim)) < TOUCH_MM || gap(&pad.shape) == 0.0 && self.overlap(&pad.shape, &Shape::stroke(t.from, t.to, t.width_mm))
    }

    fn join_anchors(&mut self, i: usize, piece: &[Anchor]) {
        let (first_via, first_track) = (self.pads.len(), self.pads.len() + self.vias.len());
        let item = |a: &Anchor| match a {
            Anchor::Pad(p) => self.pads.binary_search(p).ok(),
            Anchor::Via(v) => self.vias.binary_search(v).ok().map(|i| first_via + i),
            Anchor::Track(t) => self.tracks.binary_search(t).ok().map(|i| first_track + i),
        };
        let area = first_track + self.tracks.len() + i;
        self.joins.extend(piece.iter().filter_map(item).map(|other| (other, area)));
    }

    /// The closest two groups of pads first, until all belong together.
    fn what_is_left(&self, mut sets: Sets) -> Vec<Unrouted> {
        let pad = |i: usize| &self.s.pads[self.pads[i]];
        let mut out = Vec::new();
        loop {
            let mut best: Option<(f64, usize, usize)> = None;
            for i in 0..self.pads.len() {
                for j in i + 1..self.pads.len() {
                    if sets.root(i) != sets.root(j) {
                        let gap = pad(i).shape.distance(&pad(j).shape);
                        if best.is_none_or(|(least, ..)| gap < least) {
                            best = Some((gap, i, j));
                        }
                    }
                }
            }
            let Some((_, i, j)) = best else { return out };
            sets.join(i, j);
            out.push(Unrouted::new(self.net, pad(i).at, pad(j).at));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Care;
    use super::super::trial::{device, pad};
    use super::*;
    use nihilo_geom::Point;
    use nihilo_ir::{Copper as Layer, Face, Placement};
    use nihilo_lang::{Project, compile};

    /// Two pads 10 mm apart with areas around them, and a thin track between them that turns a
    /// corner. Tells which tracks are too many.
    fn too_many(areas: &[&[Point]], pieces: Vec<Vec<Anchor>>) -> Vec<usize> {
        let d = device();
        let mut s = Scene::new(&d, &[], &Care::default());
        let net = 0;
        s.pads = vec![pad(net, (5.0, 5.0), (2.0, 2.0)), pad(net, (15.0, 5.0), (2.0, 2.0))];
        let track = |from, to| Track { net, layer: Layer::TOP, from, to, width_mm: 0.2 };
        let tracks = vec![track((5.0, 5.0), (10.0, 4.0)), track((10.0, 4.0), (15.0, 5.0))];
        let l = Layout { tracks, ..Layout::default() };
        let polygons = areas.iter().map(|a| a.to_vec().into()).collect();
        let fills = [Fill { net, layer: Layer::TOP, polygons, pieces }];
        assert!(missing(&s, &l, &fills).iter().all(|u| u.net != net));
        Copper::of(&s, &l, net).short_cuts(&fills)
    }

    #[test]
    fn a_thin_track_beside_an_area_that_joins_the_same_goes() {
        let bow = [(4.0, 4.0), (6.0, 4.0), (6.0, 8.0), (14.0, 8.0), (14.0, 4.0), (16.0, 4.0), (16.0, 15.0), (4.0, 15.0)];
        let all = vec![Anchor::Pad(0), Anchor::Pad(1), Anchor::Track(0), Anchor::Track(1)];
        assert_eq!(too_many(&[&bow], vec![all]), [0, 1]);
    }

    #[test]
    fn a_thin_track_that_alone_joins_two_areas_stays() {
        let left = [(4.0, 4.0), (6.0, 4.0), (6.0, 15.0), (4.0, 15.0)];
        let right = [(14.0, 4.0), (16.0, 4.0), (16.0, 15.0), (14.0, 15.0)];
        let pieces = vec![vec![Anchor::Pad(0), Anchor::Track(0)], vec![Anchor::Pad(1), Anchor::Track(1)]];
        assert_eq!(too_many(&[&left, &right], pieces), Vec::<usize>::new());
    }

    #[test]
    fn a_track_within_an_area_stays() {
        let whole = [(4.0, 3.0), (16.0, 3.0), (16.0, 15.0), (4.0, 15.0)];
        let all = vec![Anchor::Pad(0), Anchor::Pad(1), Anchor::Track(0), Anchor::Track(1)];
        assert_eq!(too_many(&[&whole], vec![all]), Vec::<usize>::new());
    }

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
        let s = Scene::new(&d, &placements, &Care::default());
        let net = d.nets.iter().position(|n| n.name == "A").unwrap();
        let ends: Vec<_> = s.pads.iter().filter(|p| p.net == Some(net)).map(|p| p.at).collect();
        let [(x, y), (_, high)] = ends[..] else { panic!("{ends:?}") };
        let track = |width_mm, from, to| Track { net, layer: Layer::TOP, width_mm, from, to };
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
