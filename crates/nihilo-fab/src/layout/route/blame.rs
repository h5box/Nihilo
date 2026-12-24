//! What stands in the way of a connection that could not be made.

use super::negotiate::Router;
use super::search::{End, Errand, Path};
use nihilo_geom::Point;
use nihilo_ir::{Copper, NetId, Obstacle, Unrouted};

/// Price of a place that another net has: high enough to go round where there is a way round.
const FOREIGN: u32 = 4000;
/// Price of a way to the ground area, which begins at the nearest via.
const TO_PLANE: u32 = 20;

impl Router<'_> {
    /// Tells for every missing connection where the way that disturbs the others least meets them.
    pub fn explain(&mut self, unrouted: &mut [Unrouted]) {
        for u in unrouted {
            u.obstacle = self.obstacle(u);
        }
    }

    fn obstacle(&mut self, u: &Unrouted) -> Option<Obstacle> {
        let n = self.nets.iter().position(|net| net.id == u.net)?;
        self.lift(n);
        let path = self.way_through(n, u);
        let found = match path {
            None => Some(Obstacle { nets: Vec::new(), layer: None, at: u.from }),
            Some(path) => self.first_met(&path, usize::from(self.raster.levels[u.net])),
        };
        self.lay(n);
        found
    }

    /// The best way if places of others only cost more.
    fn way_through(&mut self, n: usize, u: &Unrouted) -> Option<Path> {
        let net = &self.nets[n];
        let (groups, _) = net.groups();
        let at = |p: Point| {
            let gap = |i: &usize| {
                let q = self.scene.pads[net.pads[*i]].at;
                nihilo_geom::length((q.0 - p.0, q.1 - p.1))
            };
            (0..net.pads.len()).min_by(|a, b| gap(a).total_cmp(&gap(b)))
        };
        let (a, b) = (at(u.from)?, at(u.to)?);
        let from = net.ends(&self.raster, &groups, |g| g == groups[a]);
        let to: Vec<End> = if net.plane { Vec::new() } else { net.ends(&self.raster, &groups, |g| g == groups[b]) };
        let vias = net.vias(&self.raster);
        let to_plane = net.plane.then_some(TO_PLANE);
        let e = Errand { from: &from, to: &to, aim: to.len(), to_plane, vias: &vias, ..net.errand(FOREIGN) };
        // The search for ways has used up its patience, this is another question.
        self.search.effort = 0;
        if from.is_empty() || to.is_empty() && to_plane.is_none() {
            return None;
        }
        self.search.quick(&self.raster, &self.calm, &self.prices, &e).map(|(path, _)| path)
    }

    /// Where a way first comes too close to others, and all whom it meets.
    fn first_met(&self, path: &Path, level: usize) -> Option<Obstacle> {
        let (r, side) = (&self.raster, self.raster.side());
        let mut at = None;
        let mut nets: Vec<NetId> = Vec::new();
        for (step, wide) in path.nodes.windows(2).zip(&path.wide) {
            let (a, b) = (step[0] as usize, step[1] as usize);
            let (class, places) = if a % side == b % side { (2, [a % side; 2]) } else { (usize::from(*wide), [a, b]) };
            for place in places {
                let met = self.nets.iter().filter(|net| net.zone.has(level, class, place)).map(|net| net.id);
                let before = nets.len();
                nets.extend(met);
                if at.is_none() && nets.len() > before {
                    at = Some((Copper((a / side) as u8), r.point(place)));
                }
            }
        }
        // In the order in which it meets them.
        let mut seen = Vec::new();
        nets.retain(|n| {
            !seen.contains(n) && {
                seen.push(*n);
                true
            }
        });
        at.map(|(layer, at)| Obstacle { nets, layer: Some(layer), at })
    }
}

#[cfg(test)]
mod tests {
    use super::super::Care;
    use super::super::scene::{Closed, Scene, Sheets};
    use super::super::trial::{device, pad};
    use super::*;
    use nihilo_geom::Shape;
    use nihilo_ir::NetKind;

    /// Two signals want through a wall with a hole of `gap` mm on the component side. Tells for
    /// the one that is left which it is, the other, and what is said about it.
    fn left_out(gap: f64) -> (NetId, NetId, Obstacle) {
        let d = device();
        let signals: Vec<NetId> = (0..d.nets.len()).filter(|n| d.nets[*n].kind == NetKind::Signal).take(2).collect();
        let mut scene = Scene::new(&d, &[], &Care::default());
        let small = |net, at| pad(net, at, (0.6, 0.6));
        scene.pads = [(signals[0], 9.0), (signals[1], 12.0)]
            .into_iter()
            .flat_map(|(net, y)| [small(net, (8.0, y)), small(net, (18.0, y))])
            .collect();
        // None on the other side.
        let bottom = (0.0, 21.0, Sheets::one(Copper(d.board.layers - 1)));
        for (from, to, on) in [(0.0, 10.5 - gap / 2.0, Sheets::ALL), (10.5 + gap / 2.0, 21.0, Sheets::ALL), bottom] {
            let area = Shape::rect((13.0, (from + to) / 2.0), (0.5, to - from), 0.0, 0.0);
            scene.closed.push(Closed { area, on, tracks: true, vias: true, pour: true, part: None });
        }
        let mut router = Router::new(&scene, super::super::prices(1, &scene.roles), &[]);
        let order: Vec<usize> = (0..router.nets.len()).collect();
        router.settle(&order, super::super::negotiate::PUSH);
        let short: Vec<NetId> = router.nets.iter().filter(|n| !n.missing.is_empty()).map(|n| n.id).collect();
        let net = short[0];
        let at = |x: f64| (x, if net == signals[0] { 9.0 } else { 12.0 });
        let mut open = [Unrouted::new(net, at(8.0), at(18.0))];
        router.explain(&mut open);
        let other = if net == signals[0] { signals[1] } else { signals[0] };
        (net, other, open[0].obstacle.clone().expect("a reason"))
    }

    #[test]
    fn who_took_the_only_way_is_named() {
        let (net, other, why) = left_out(0.3);
        assert_eq!(why.nets, [other], "{net} is told {why:?}");
        // They meet at the hole or on the way there, not behind it.
        assert!((8.0..=13.5).contains(&why.at.0) && why.layer.is_some(), "{why:?}");
    }

    #[test]
    fn a_wall_is_nobodys_fault() {
        let (_, _, why) = left_out(0.0);
        assert_eq!((why.nets, why.layer), (vec![], None));
    }
}
