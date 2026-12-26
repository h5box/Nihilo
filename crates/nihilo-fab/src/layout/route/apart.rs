//! How far copper of two nets has to be apart: `clearance`, and more where a net has more than
//! 30 V (docs/FAB.md, "Distance by voltage").

use super::scene::Terminal;
use nihilo_geom::classes::{Between, spacing_mm};
use nihilo_ir::*;

/// Every level takes rasters of its own. The table has three steps from 30 V to 500 V; whatever is above shares the last.
const LEVELS: usize = 5;

pub struct Apart {
    usual: f64,
    /// By net, in the layers outside and inside.
    own: Vec<[f64; 2]>,
    /// The same by level; the first is `usual`, the last what the most volts need.
    steps: Vec<[f64; 2]>,
    /// By net.
    level: Vec<usize>,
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
        let mut steps = own.clone();
        steps.push([usual; 2]);
        steps.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        steps.dedup();
        let last = steps[steps.len() - 1];
        steps.truncate(LEVELS);
        let end = steps.len() - 1;
        steps[end] = last;
        let level = own.iter().map(|o| steps.iter().position(|s| o[0] <= s[0] && o[1] <= s[1]).unwrap_or(end)).collect();
        Apart { usual, own, steps, level, layers: usize::from(d.board.layers) }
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

    /// Whether it keeps more than `clearance`.
    pub fn is_high(&self, net: NetId) -> bool {
        self.level[net] > 0
    }

    /// Nets that keep the same distance go through the same raster. So one of 150 V does not hold those of 35 V as
    /// far from everything as itself, which between the pins of a fine chip leaves them no way.
    pub fn level(&self, net: NetId) -> usize {
        self.level[net]
    }

    pub fn levels(&self) -> usize {
        self.steps.len()
    }

    /// What nets of these levels keep between them, whichever they are.
    pub fn between_levels(&self, a: usize, b: usize, layer: usize) -> f64 {
        self.steps[a.max(b)][self.place(layer)]
    }

    /// Pads of other nets that belong to the same part and leave no room for more than `clearance`
    /// where a track of `width` leaves one of the two.
    pub fn neighbours<'a>(&self, pads: &'a [Terminal], p: &Terminal, width: f64) -> Vec<&'a Terminal> {
        let tight = self.steps[self.levels() - 1][0] + width;
        let beside = |o: &&Terminal| {
            o.part == p.part && o.net != p.net && o.on.0 & p.on.0 != 0 && o.shape.distance(&p.shape) < tight && p.part != PartId::MAX
        };
        pads.iter().filter(beside).collect()
    }
}
