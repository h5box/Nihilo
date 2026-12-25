//! Finds a place for every part.

mod alike;
mod array;
mod cost;
mod crowd;
mod fit;
mod lanes;
mod manners;
mod model;
mod near;
mod random;
mod rings;
mod room;
mod search;
mod support;
mod tree;

mod wires;

use array::Array;
use cost::Arrangement;
pub use lanes::contact_mm2;
use model::{Freedom, Manner, Model, Pose};
use nihilo_geom::place;
use nihilo_ir::{Design, Diags, Layout, Placement};
pub use random::Random;
use search::{Plan, Search};

/// From an arrangement at random.
pub const PLAN: Plan = Plan { stages: 100, steps: 200, hot: 25.0, cold: 0.05, strict: (4.0, 200.0), raster: 4.0 };
/// From one that is good already.
pub const AGAIN: Plan = Plan { stages: 60, steps: 200, hot: 3.0, cold: 0.05, strict: (20.0, 200.0), raster: 4.0 };

/// Looks for places for the parts of one design.
pub struct Placer<'d> {
    m: Model<'d>,
}

/// What a search came to.
#[derive(Clone, Debug)]
pub struct Found {
    /// One for every real part, ascending by part.
    pub placements: Vec<Placement>,
    pub clashes: usize,
    /// Wishes, and corners where the test jig should hold the board and cannot.
    pub missed: usize,
    /// Displays that do not stand upright although they should.
    pub turned: usize,
    /// So many groups of circuits that repeat do not stand in rows.
    pub untidy: usize,
    /// What the search thinks of it: the smaller, the better.
    pub cost: f64,
    /// What it thinks of all but the wires, in millimetres of track: the ways of
    /// capacitors, rows that are not straight, connectors away from the edge.
    pub looks: f64,
    /// What it was drawn with.
    pub seed: u64,
    poses: Vec<Pose>,
    arrays: Vec<Array>,
}

impl<'d> Placer<'d> {
    /// Refuses with F001 what cannot fit.
    pub fn new(d: &'d Design) -> Result<Placer<'d>, Diags> {
        let m = Model::new(d);
        fit::certain(&m)?;
        Ok(Placer { m })
    }

    /// The same for displays that may stand any way; `None` if there are none.
    pub fn with_any_picture(&self) -> Option<Placer<'d>> {
        self.m.with_any_picture().map(|m| Placer { m })
    }

    /// The same with pins of both sides away from each other.
    pub fn spread(&self) -> Placer<'d> {
        Placer { m: self.m.in_manner(Manner::Spread) }
    }

    /// With chips that have many fine pins on their corner, too; `None` if there are none that may turn.
    pub fn askew(&self) -> Option<Placer<'d>> {
        let m = self.m.in_manner(Manner::Askew);
        m.items.iter().any(|i| i.lean_deg != 0.0).then_some(Placer { m })
    }

    /// With so many times the room for tracks between parts, where the board has it.
    pub fn with_room(&self, times: f64) -> Placer<'d> {
        Placer { m: self.m.with_room(times) }
    }

    pub fn search(&self, seed: u64) -> Found {
        self.follow(&PLAN, Search::new(&self.m, Random::new(seed)), seed)
    }

    /// Looks for something better near to what was found.
    pub fn improve(&self, from: &Found, seed: u64) -> Found {
        let now = Arrangement::new(&self.m, from.poses.clone());
        self.follow(&AGAIN, Search::from(now, from.arrays.clone(), Random::new(seed)), seed)
    }

    /// Why this is not good enough; `None` if it only misses wishes that could be
    /// kept on a larger board.
    pub fn excuse(&self, f: &Found) -> Option<Diags> {
        fit::excuse(&self.m, &f.placements)
    }

    fn follow(&self, plan: &Plan, mut s: Search, seed: u64) -> Found {
        s.run(plan);
        let (d, cost) = (self.m.d, s.now.total());
        let arrays: f64 = s.arrays.iter().map(Array::cost).sum();
        let l = Layout { placements: placements(&s.now), ..Layout::default() };
        let (clashes, missed) = (place::clashes(d, &l.placements).len(), place::misses(d, &l).len());
        let tilting = self.m.board.supports.missing(d, &l.placements);
        let turned = s.now.poses.iter().zip(&self.m.items).filter(|(p, i)| i.stances[p.turn].cost > 0.0 && i.part.is_some()).count();
        Found {
            turned,
            placements: l.placements,
            clashes,
            missed: missed + tilting,
            untidy: self.m.alike.len() - s.arrays.len(),
            cost: plan.strict.1 * cost.hard + cost.soft + arrays,
            looks: cost.soft - s.now.wiring.cost() - s.now.crowd.cost() + arrays,
            seed,
            poses: s.now.poses,
            arrays: s.arrays,
        }
    }
}

fn placements(a: &Arrangement) -> Vec<Placement> {
    let place = |(i, p): (&model::Item, &Pose)| {
        let part = i.part?;
        let fixed = place::fixed(a.m.d, part).filter(|_| matches!(i.freedom, Freedom::Fixed));
        Some(fixed.unwrap_or(Placement { part, x_mm: p.x, y_mm: p.y, rot_deg: i.lean_deg + 90.0 * p.turn as f64, face: i.layer }))
    };
    a.m.items.iter().zip(&a.poses).filter_map(place).collect()
}

#[cfg(test)]
mod tests;
