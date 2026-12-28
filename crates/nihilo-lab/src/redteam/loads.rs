//! What takes power in one scenario and in none of those that attacks are judged by: a heater that
//! nobody has switched on is not on after an attack either, and that proves nothing.

use super::attack::{Attack, During, Start};
use super::lists::Facts;
use super::proof::Proof;
use super::stand::Stand;
use crate::crew::Watch;
use nihilo_ir::*;

/// What stays below burns nobody and nothing: the usual limit of a small resistor, W.
pub const SMALL: f64 = 0.25;
/// Up to this share of what a part takes elsewhere it is as good as off.
const OFF: f64 = 0.25;
/// From this share on it is at work.
pub const ON: f64 = 0.5;
/// A scenario is looked at in so many pieces, none of them shorter than a millisecond.
const PIECES: f64 = 50.0;

/// The mean power of every part, one row for each piece of a scenario.
pub struct Course {
    piece: f64,
    watts: Vec<Vec<f64>>,
}

impl Course {
    pub fn most(&self, part: PartId) -> f64 {
        self.watts.iter().map(|w| w[part]).fold(0.0, f64::max)
    }

    /// The middle of the first piece in which the part takes the most.
    pub fn when(&self, part: PartId) -> f64 {
        let most = self.most(part);
        let first = self.watts.iter().position(|w| w[part] >= most).unwrap_or(0);
        (first as f64 + 0.5) * self.piece
    }
}

pub fn course(stand: &Stand, sc: &Scenario) -> Result<Course, Diag> {
    let d = &stand.bench.d;
    let proof = Proof::new(d, sc, &stand.feeds);
    let count = PIECES.min((proof.seconds() / 1e-3).floor()).max(1.0);
    let piece = proof.seconds() / count;
    let watts = stand.undisturbed(Start::Working(0.0), |run| {
        proof.begin(d, run, None, &[])?;
        let mut watts = Vec::new();
        for _ in 0..count as usize {
            run.s.reset_stats()?;
            run.wait(piece)?;
            watts.push(run.s.report()?[0].parts.iter().map(|p| p.avg_watts).collect());
        }
        Ok(watts)
    })?;
    Ok(Course { piece, watts })
}

/// Whether it feeds the device, and is no load therefore.
pub fn feeds(d: &Design, part: PartId) -> bool {
    let def = d.def(part);
    def.class == PartClass::Battery || !def.on_board() && def.pins.iter().any(|p| p.kind == PinKind::PowerOut)
}

/// Loads that are at work in some scenario, but not in `judge`; for each scenario that it takes to
/// see all of them the one that takes most. What feeds the device is no load.
pub fn elsewhere(stand: &Stand, judge: &Scenario, w: &mut Watch) -> Result<Vec<AtWork>, Diags> {
    let d = &stand.bench.d;
    let alike = |sc: &&Scenario| (sc.nodes, sc.chain) == (judge.nodes, judge.chain) && sc.name != judge.name;
    let others: Vec<&Scenario> = d.scenarios.iter().filter(alike).collect();
    if others.is_empty() {
        return Ok(Vec::new());
    }
    let all: Vec<&Scenario> = std::iter::once(judge).chain(others).collect();
    w.say("looking for loads that are not at work in every scenario");
    let courses = w
        .each_of_few("what takes power", &all, |sc| format!("`{}`", sc.name), |sc| course(stand, sc))?
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    let (usual, courses) = courses.split_first().expect("one for each scenario");
    let mut left: Vec<PartId> = (0..d.parts.len()).filter(|p| !feeds(d, *p)).collect();
    left.retain(|p| {
        let most = courses.iter().map(|c| c.most(*p)).fold(0.0, f64::max);
        most >= SMALL && usual.most(*p) < OFF * most
    });
    let mut out = Vec::new();
    while !left.is_empty() {
        let takes = |c: &Course| left.iter().map(|p| (*p, c.most(*p))).fold((left[0], 0.0), |a, b| if b.1 > a.1 { b } else { a });
        let (mut best, mut strongest) = (0, (left[0], 0.0));
        for (i, c) in courses.iter().enumerate() {
            let here = takes(c);
            if here.1 > strongest.1 {
                (best, strongest) = (i, here);
            }
        }
        let (part, watts) = strongest;
        let c = &courses[best];
        out.push(AtWork { scenario: all[best + 1].name.clone(), part: d.parts[part].path.clone(), watts, at: c.when(part) });
        let most = |p: PartId| courses.iter().map(|c| c.most(p)).fold(0.0, f64::max);
        left.retain(|p| c.most(*p) < ON * most(*p));
    }
    Ok(out)
}

impl Facts<'_> {
    /// Those that speak for their kind once more, while each load is at work that is not when the
    /// others are made.
    pub fn at_work(&self, out: &mut Vec<Attack>) {
        let speak: Vec<Attack> = out.iter().filter(|a| speaks_at_rest(a)).cloned().collect();
        for load in &self.elsewhere {
            out.extend(speak.iter().map(|a| Attack {
                name: format!("{} while {} takes {}", a.name, load.part, watts(load.watts)),
                start: Start::Working(0.0),
                moves: a.moves.iter().map(|(at, m)| (load.at + at, m.clone())).collect(),
                length: load.at + a.length,
                measure: Some(load.scenario.clone()),
                speaks: false,
                ..a.clone()
            }));
        }
    }
}

fn speaks_at_rest(a: &Attack) -> bool {
    let at_work = matches!(a.start, Start::Working(_)) && a.during == During::Nothing;
    a.speaks && at_work && !a.lasts && !a.rewires && a.measure.is_none() && a.impossible.is_none()
}

/// Two digits are enough for a name.
pub fn watts(w: f64) -> String {
    format_si(format!("{w:.1e}").parse().unwrap_or(w), Unit::Watt)
}
