//! How far copper of two nets has to be apart: `clearance`, and more where a net has more than
//! 30 V (docs/FAB.md, "Distance by voltage").

use super::scene::Terminal;
use nihilo_geom::classes::{Between, spacing_mm};
use nihilo_ir::*;

pub struct Apart {
    usual: f64,
    /// By net, in the layers outside and inside.
    own: Vec<[f64; 2]>,
    /// The largest of them.
    most: [f64; 2],
    layers: usize,
}

impl Apart {
    pub fn new(d: &Design) -> Apart {
        let usual = d.board.rules.clearance_mm;
        let volts: Vec<f64> = d.nets.iter().map(|n| n.reaches_volts().unwrap_or(0.0)).collect();
        let highest = volts.iter().copied().fold(0.0, f64::max);
        let own = |v: f64| {
            // Below ground it stands against whatever is highest.
            let volts = if v < 0.0 { highest - v } else { v };
            [Between::Covered, Between::Inside].map(|at| spacing_mm(volts, at).max(usual))
        };
        let own: Vec<[f64; 2]> = volts.into_iter().map(own).collect();
        let most = [0, 1].map(|at| own.iter().map(|o| o[at]).fold(usual, f64::max));
        Apart { usual, own, most, layers: usize::from(d.board.layers) }
    }

    fn place(&self, layer: usize) -> usize {
        usize::from(layer > 0 && layer + 1 < self.layers)
    }

    /// Copper of two nets in one layer; what has no net has no volts.
    pub fn between(&self, a: Option<NetId>, b: Option<NetId>, layer: usize) -> f64 {
        let (Some(a), Some(b)) = (a, b) else { return self.usual };
        let at = self.place(layer);
        self.own[a][at].max(self.own[b][at])
    }

    /// The same where one of them is a via: it is in every layer.
    pub fn at_via(&self, a: Option<NetId>, b: Option<NetId>) -> f64 {
        self.between(a, b, 0).max(self.between(a, b, 1))
    }

    /// Nets of more than 30 V go through a raster of their own, in which everybody is farther away.
    pub fn is_high(&self, net: NetId) -> bool {
        self.own[net].iter().any(|mm| *mm > self.usual)
    }

    /// One, or two where some nets are high.
    pub fn levels(&self) -> usize {
        1 + usize::from(self.most.iter().any(|mm| *mm > self.usual))
    }

    /// What nets of these levels keep between them, whichever they are.
    pub fn between_levels(&self, a: usize, b: usize, layer: usize) -> f64 {
        if a.max(b) == 0 { self.usual } else { self.most[self.place(layer)] }
    }

    /// Pads of other nets that belong to the same part and leave no room for more than `clearance`
    /// where a track of `width` leaves one of the two.
    pub fn neighbours<'a>(&self, pads: &'a [Terminal], p: &Terminal, width: f64) -> Vec<&'a Terminal> {
        let tight = self.most[0] + width;
        let beside = |o: &&Terminal| {
            o.part == p.part && o.net != p.net && o.on.0 & p.on.0 != 0 && o.shape.distance(&p.shape) < tight && p.part != PartId::MAX
        };
        pads.iter().filter(beside).collect()
    }
}
