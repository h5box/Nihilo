//! From a contact where sparks come in the way leads to the part that takes them, and from there on. Whatever is joined to the
//! contact before gets the volts that build up along the rest of the way.

use super::mend::Kept;
use super::negotiate::Router;
use super::net::Net;
use super::raster::Raster;
use super::scene::Scene;
use nihilo_geom::length;
use nihilo_geom::place::{SPARK_MM, struck};
use nihilo_ir::{Design, NetId};
use std::f64::consts::SQRT_2;

/// What a shared place costs a net that is laid anew, from a long way around to straight through all others.
const PUSHES: [u32; 3] = [50, 200, 800];
/// States that searches may look at for all of them. Eight sockets with two diodes need less than a tenth of it.
const EFFORT: u64 = 40_000_000;
/// For a contact that is not joined to its part at all.
const LOST_MM: f64 = 1000.0;

/// A pad where sparks come in, and those of the parts that take them, by their numbers in the scene.
pub struct Struck {
    pub net: NetId,
    pub contact: usize,
    pub clamps: Vec<usize>,
}

/// Of the nets that are laid as tracks. An area leads straight there, and a pair is laid by its own rules.
pub fn of(d: &Design, s: &Scene) -> Vec<Struck> {
    let is_area = |net: NetId| s.poured == Some(net) || s.supplies.contains(&net) || s.rooms.iter().any(|r| r.net == net);
    let mut out = Vec::new();
    for one in struck(d).into_iter().filter(|x| !is_area(x.net)) {
        let pads = |parts: &[usize]| -> Vec<usize> {
            (0..s.pads.len()).filter(|i| s.pads[*i].net == Some(one.net) && parts.contains(&s.pads[*i].part)).collect()
        };
        let clamps = pads(&one.clamps);
        out.extend(pads(&one.plugs).into_iter().map(|contact| Struck { net: one.net, contact, clamps: clamps.clone() }));
    }
    out
}

impl Net {
    /// Millimetres of track from one of its pads to the nearest of others. None where no track leads.
    fn way(&self, r: &Raster, from: usize, to: &[usize]) -> Option<f64> {
        let mm = |w: &[u32]| r.direction(w[0] as usize, w[1] as usize).map_or(0.0, |d| if d % 2 == 0 { r.pitch } else { SQRT_2 * r.pitch });
        // Every pad, then every node at which a chain ends.
        let mut nodes: Vec<u32> = self.chains.iter().flat_map(|c| [c.nodes[0], c.nodes[c.nodes.len() - 1]]).collect();
        nodes.sort_unstable();
        nodes.dedup();
        let pads = self.pads.len();
        let place = |node: u32| pads + nodes.partition_point(|n| *n < node);
        let mut links: Vec<(usize, usize, f64)> = Vec::new();
        for c in &self.chains {
            let (a, b) = (c.nodes[0], c.nodes[c.nodes.len() - 1]);
            links.push((place(a), place(b), c.nodes.windows(2).map(mm).sum()));
        }
        links.extend(nodes.iter().flat_map(|n| self.pads_at(*n).map(|p| (p, place(*n), 0.0))));
        let mut far = vec![f64::INFINITY; pads + nodes.len()];
        far[from] = 0.0;
        // A net has a few dozen chains.
        loop {
            let mut shorter = false;
            for &(a, b, mm) in &links {
                for (a, b) in [(a, b), (b, a)] {
                    if far[a] + mm < far[b] - 1e-9 {
                        far[b] = far[a] + mm;
                        shorter = true;
                    }
                }
            }
            if !shorter {
                break;
            }
        }
        to.iter().map(|p| far[*p]).min_by(f64::total_cmp).filter(|mm| mm.is_finite())
    }
}

impl Router<'_> {
    /// By how much the sparks of a net run too far, all of them together.
    fn too_far(&self, n: usize) -> f64 {
        let net = &self.nets[n];
        let own = |pad: usize| net.pads.iter().position(|p| *p == pad);
        let one = |s: &Struck| {
            let clamps: Vec<usize> = s.clamps.iter().filter_map(|p| own(*p)).collect();
            let way = own(s.contact).and_then(|contact| net.way(&self.raster, contact, &clamps));
            (way.unwrap_or(LOST_MM) - SPARK_MM).max(0.0)
        };
        self.scene.sparks.iter().filter(|s| s.net == net.id).map(one).sum()
    }

    /// Lays every net anew whose sparks run too far, from the contacts to what takes them before anything else, and others out of its
    /// way. It is taken back if more is missing then or the sparks gain nothing.
    pub fn lead_sparks(&mut self, order: &[usize]) {
        let is_ours = |net: NetId| {
            self.scene.sparks.iter().any(|s| s.net == net) && self.scene.pads.iter().all(|p| p.net != Some(net) || !p.is_laid())
        };
        let hit: Vec<usize> = order.iter().copied().filter(|n| is_ours(self.nets[*n].id)).collect();
        let (mut better, end) = (false, self.search.most.min(self.search.effort + EFFORT));
        for &n in &hit {
            if self.too_far(n) == 0.0 || self.search.effort >= end {
                continue;
            }
            for pressure in PUSHES {
                let (far, missing) = (hit.iter().map(|n| self.too_far(*n)).sum::<f64>(), self.lacking());
                let first = self.nets[n].first.clone();
                let before = self.lead(n, order, pressure, missing);
                // A millimetre is not worth that others go around.
                if self.lacking() <= missing && hit.iter().map(|n| self.too_far(*n)).sum::<f64>() < far - 1.0 {
                    before.iter().for_each(|k| self.note_changes(k));
                    better = true;
                    continue;
                }
                self.restore(before);
                self.nets[n].first = first;
            }
        }
        if better {
            self.improve_all(order);
        }
    }

    fn lead(&mut self, n: usize, order: &[usize], pressure: u32, most: usize) -> Vec<Kept> {
        let own = Kept::of(n, &self.nets);
        let net = &self.nets[n];
        let at = |pad: usize| self.scene.pads[net.pads[pad]].at;
        let gap = |(a, b): (usize, usize)| length((at(a).0 - at(b).0, at(a).1 - at(b).1));
        let number = |pad: &usize| net.pads.iter().position(|p| p == pad);
        let closest = |s: &Struck| {
            let contact = number(&s.contact)?;
            s.clamps.iter().filter_map(number).map(|clamp| (contact, clamp)).min_by(|a, b| gap(*a).total_cmp(&gap(*b)))
        };
        let mut first: Vec<(usize, usize)> = self.scene.sparks.iter().filter(|s| s.net == net.id).filter_map(closest).collect();
        first.sort_by(|a, b| gap(*a).total_cmp(&gap(*b)).then(a.cmp(b)));
        self.lift(n);
        self.nets[n].chains.clear();
        self.nets[n].first = first;
        self.lay(n);
        let mut before = self.push_anew(n, order, pressure, most);
        before[0] = own;
        before
    }
}

#[cfg(test)]
mod tests {
    use super::super::Care;
    use super::super::trial::{device, pad};
    use super::*;

    /// A contact, the diode for its sparks 12 mm to the left, and three more pads in a row that lead there as well, each a little closer
    /// to the next than those two are to each other.
    #[test]
    fn a_spark_goes_to_its_diode_first() {
        let d = device();
        let net = d.nets.iter().position(|n| n.kind == nihilo_ir::NetKind::Signal).expect("a signal");
        let mut scene = Scene::new(&d, &[], &Care::default());
        let small = |at| pad(net, at, (0.6, 0.6));
        scene.pads = [(20.0, 4.0), (20.0, 9.0), (14.0, 14.0), (8.0, 14.0), (8.0, 4.0)].map(small).into();
        scene.sparks = vec![Struck { net, contact: 0, clamps: vec![4] }];
        let mut router = Router::new(&scene, super::super::prices(1, &scene.roles), &[]);
        let order: Vec<usize> = (0..router.nets.len()).collect();
        let n = router.nets.iter().position(|n| n.id == net).expect("a net with five pads");
        router.settle(&order, 6);
        let before = router.nets[n].way(&router.raster, 0, &[4]).unwrap();
        assert!((25.0..32.0).contains(&before), "{before}");
        router.lead_sparks(&order);
        let after = router.nets[n].way(&router.raster, 0, &[4]).unwrap();
        assert!(after < 13.0, "{after}");
        // And the others are joined as before.
        assert!(router.nets[n].missing.is_empty() && router.nets[n].groups().1 == 1);
        assert!(order.iter().all(|n| router.conflicts(*n).is_empty()));
    }
}
