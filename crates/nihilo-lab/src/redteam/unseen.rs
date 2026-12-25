//! What the world tells a device and the scenario that judges most attacks does not show: a sensor whose lamp is off
//! there may say what it likes, and that nothing happens then proves nothing.

use super::acts::{What, acts_of};
use super::attack::{Move, Start};
use super::bench::INTERRUPTED;
use super::device::Knob;
use super::lists::Facts;
use super::proof::Proof;
use super::stand::Stand;
use crate::crew::Watch;
use nihilo_ir::*;

/// A knob whose ends make no difference to any promise of the usual scenario.
#[derive(Clone, Debug)]
pub struct Unseen {
    part: PartId,
    stimulus: String,
    pub name: String,
    /// The first one that shows it, where there is any.
    pub shown_by: Option<Scenario>,
}

/// Looks for the scenarios that do show it: first at those that turn it themselves.
pub fn look(stand: &Stand, facts: &Facts, ranked: &[&Scenario], w: &mut Watch) -> Result<Vec<Unseen>, Diags> {
    let d = &stand.bench.d;
    let judge = &stand.proof.scenario;
    let alike = |sc: &&&Scenario| (sc.nodes, sc.chain) == (judge.nodes, judge.chain) && sc.name != judge.name;
    let others: Vec<Proof> = ranked.iter().filter(alike).map(|sc| Proof::new(d, sc, &stand.feeds)).collect();
    let knobs: Vec<&Knob> = facts.told().collect();
    if knobs.is_empty() {
        return Ok(Vec::new());
    }
    w.say("looking for the scenarios that show what the world does");
    let all: Vec<&Proof> = std::iter::once(&stand.proof).chain(&others).collect();
    let usual = w.each_of_few("the undisturbed device", &all, |p| run(stand, p, &[]))?.into_iter().collect::<Result<Vec<_>, _>>()?;
    let judged = |i: usize, k: &Knob| -> Result<bool, Diag> {
        let quiet = all[i].without(k.part);
        let own = quiet.as_ref().map(|p| run(stand, p, &[])).transpose()?;
        let (p, usual) = (quiet.as_ref().unwrap_or(all[i]), own.as_ref().unwrap_or(&usual[i]));
        for value in [k.range.min, k.range.max].into_iter().filter(|v| *v != k.default) {
            let set = Move::Set { part: k.part, stimulus: k.stimulus.clone(), value, over: 0.0 };
            match run(stand, p, &[(0.0, set)]) {
                Ok(r) if p.shows_no_difference(d, usual, &r) => {}
                Err(e) if e.code == INTERRUPTED => return Err(e),
                // What cannot be simulated is for the attack to say.
                Ok(_) | Err(_) => return Ok(true),
            }
        }
        Ok(false)
    };
    let one = |k: &&Knob| -> Result<Option<Unseen>, Diag> {
        if judged(0, k)? {
            return Ok(None);
        }
        let turns = What::Turns(k.part, k.stimulus.clone());
        let mut order: Vec<usize> = (1..all.len()).collect();
        order.sort_by_key(|i| !acts_of(d, &all[*i].scenario).iter().any(|a| a.what == turns));
        let mut shown_by = None;
        for i in order {
            if judged(i, k)? {
                shown_by = Some(all[i].scenario.clone());
                break;
            }
        }
        Ok(Some(Unseen { part: k.part, stimulus: k.stimulus.clone(), name: k.name.clone(), shown_by }))
    };
    let found = w.each_of_few("what the world does", &knobs, one)?.into_iter().collect::<Result<Vec<_>, _>>()?;
    Ok(found.into_iter().flatten().collect())
}

fn run(stand: &Stand, p: &Proof, moves: &[(f64, Move)]) -> Result<SimReport, Diag> {
    stand.undisturbed(Start::Working(0.0), |run| {
        run.play(run.s.now(), moves, 0.0)?;
        p.run(&stand.bench.d, run, moves)
    })
}

impl Facts<'_> {
    /// Another scenario than the usual one that shows what this knob does.
    pub fn shown_by(&self, k: &Knob) -> Option<&Scenario> {
        self.unseen.iter().find(|u| (u.part, &u.stimulus) == (k.part, &k.stimulus))?.shown_by.as_ref()
    }
}
