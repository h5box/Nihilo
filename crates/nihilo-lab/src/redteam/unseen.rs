//! What the world tells a device and the scenario that judges most attacks does not show: a sensor whose lamp is off
//! there may say what it likes, and that nothing happens then proves nothing.

use super::acts::{What, acts_of};
use super::attack::{Move, Start};
use super::bench::INTERRUPTED;
use super::device::{Knob, at_start};
use super::lists::Facts;
use super::proof::{FOLLOWS_AMBIENT, Proof};
use super::stand::Stand;
use crate::crew::Watch;
use crate::kept::Kept;
use nihilo_ir::*;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// A knob whose ends make no difference to any promise of the usual scenario.
#[derive(Clone, Debug)]
pub struct Unseen {
    part: PartId,
    stimulus: String,
    pub name: String,
    /// The first one that shows it, where there is any.
    pub shown_by: Option<Scenario>,
    /// Those that nobody looked at, because they are long, and their seconds.
    pub too_long: Vec<(String, f64)>,
    /// How pieces differ, and nothing that happens.
    of_a_piece: bool,
}

/// What was found out about one knob, by the names of scenarios.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Search {
    /// The usual one shows it.
    usual: bool,
    shown_by: Option<String>,
    too_long: Vec<String>,
}

/// So many times the length of the usual scenario, but no less than some seconds, may be simulated for a knob beyond that one.
const EFFORT: f64 = 10.0;
const LEAST_EFFORT: f64 = 4.0;

pub fn effort(stand: &Stand) -> f64 {
    (EFFORT * stand.proof.seconds()).max(LEAST_EFFORT)
}

/// Looks for the scenarios that do show it: first at those that turn it themselves, then at the short ones. `finds` keeps
/// what was found about a knob.
pub fn look(
    stand: &Stand,
    knobs: &[&Knob],
    ranked: &[&Scenario],
    // Those are for pieces that differ, and all of them short enough.
    of_a_piece: bool,
    finds: &(impl Fn(&Knob) -> String + Sync),
    store: &Kept,
    w: &mut Watch,
) -> Result<Vec<Unseen>, Diags> {
    let d = &stand.bench.d;
    let judge = &stand.proof.scenario;
    let alike = |sc: &&&Scenario| (sc.nodes, sc.chain) == (judge.nodes, judge.chain) && sc.name != judge.name;
    let others: Vec<Proof> = ranked.iter().filter(alike).map(|sc| Proof::new(d, sc, &stand.feeds)).collect();
    if knobs.is_empty() {
        return Ok(Vec::new());
    }
    w.say("looking for the scenarios that show what the world does");
    let all: Vec<&Proof> = std::iter::once(&stand.proof).chain(&others).collect();
    let effort = if of_a_piece { f64::MAX } else { effort(stand) };
    // Only those are played that somebody asks for.
    let usual: Vec<OnceLock<Result<SimReport, Diag>>> = all.iter().map(|_| OnceLock::new()).collect();
    // None if there is no time left for it.
    let judged = |i: usize, k: &Knob, left: &mut f64| -> Result<Option<bool>, Diag> {
        // That one is about a certain piece.
        if i > 0 && of_a_piece && sets(&all[i].scenario, k.part, &k.stimulus) {
            return Ok(Some(false));
        }
        let quiet = all[i].without(k.part);
        let mut may = || {
            let seconds = all[i].seconds();
            let enough = seconds <= *left;
            *left -= if enough { seconds } else { 0.0 };
            enough
        };
        if i > 0 && all[i].seconds() > effort || quiet.is_some() && !may() {
            return Ok(None);
        }
        let own = quiet.as_ref().map(|p| run(stand, p, &[])).transpose()?;
        let usual = match &own {
            Some(r) => r,
            None => usual[i].get_or_init(|| run(stand, all[i], &[])).as_ref().map_err(Clone::clone)?,
        };
        let p = quiet.as_ref().unwrap_or(all[i]);
        // The end that lies further away shows most.
        let mut ends = [k.range.min, k.range.max];
        ends.sort_by(|a, b| (b - k.default).abs().total_cmp(&(a - k.default).abs()));
        for value in ends.into_iter().filter(|v| *v != k.default) {
            if !may() {
                return Ok(None);
            }
            let set = Move::Set { part: k.part, stimulus: k.stimulus.clone(), value, over: 0.0 };
            match run(stand, p, &[(0.0, set)]) {
                Ok(r) if p.shows_no_difference(d, usual, &r) => {}
                Err(e) if e.code == INTERRUPTED => return Err(e),
                // What cannot be simulated is for the attack to say.
                Ok(_) | Err(_) => return Ok(Some(true)),
            }
        }
        Ok(Some(false))
    };
    let search = |k: &Knob| -> Result<Search, Diag> {
        if judged(0, k, &mut f64::MAX.clone())? != Some(false) {
            return Ok(Search { usual: true, ..Search::default() });
        }
        let turns = What::Turns(k.part, k.stimulus.clone());
        let mut order: Vec<usize> = (1..all.len()).collect();
        let itself = |i: usize| acts_of(d, &all[i].scenario).iter().any(|a| a.what == turns);
        order.sort_by(|a, b| itself(*b).cmp(&itself(*a)).then(all[*a].seconds().total_cmp(&all[*b].seconds())));
        let (mut left, mut found) = (effort, Search::default());
        for i in order {
            let name = || all[i].scenario.name.clone();
            match judged(i, k, &mut left)? {
                Some(true) => return Ok(Search { shown_by: Some(name()), ..found }),
                Some(false) => {}
                None => found.too_long.push(name()),
            }
        }
        Ok(found)
    };
    let one = |k: &&Knob| -> Result<Option<Unseen>, Diag> {
        let name = finds(k);
        let found = match store.get::<Search>(&name) {
            Some(known) => known,
            None => {
                let found = search(k)?;
                store.put(&name, &found);
                found
            }
        };
        let of = |name: &String| all.iter().map(|p| &p.scenario).find(|sc| sc.name == *name).cloned();
        let too_long = found.too_long.iter().filter_map(of).map(|sc| (sc.name, sc.duration)).collect();
        let shown_by = found.shown_by.as_ref().and_then(of);
        Ok((!found.usual).then(|| Unseen {
            part: k.part,
            stimulus: k.stimulus.clone(),
            name: k.name.clone(),
            shown_by,
            too_long,
            of_a_piece,
        }))
    };
    let found = w.each_of_few("what the world does", knobs, one)?.into_iter().collect::<Result<Vec<_>, _>>()?;
    Ok(found.into_iter().flatten().collect())
}

/// Seconds up to which a scenario is played with other pieces, if that is more than ten times the usual one.
const PIECES_EFFORT: f64 = 60.0;

pub fn sets(sc: &Scenario, part: PartId, name: &str) -> bool {
    sc.steps.iter().any(|s| match &s.action {
        Action::Set { part: p, stimulus, .. } | Action::Pulse { part: p, stimulus, .. } => *p == part && stimulus == name,
        _ => false,
    })
}

#[derive(Default)]
pub struct Lookers {
    pub names: Vec<String>,
    /// Too long to try, and their seconds.
    pub untried: Vec<(String, f64)>,
}

/// Scenarios beside the usual one whose promises find that pieces differ, with all of them at their lower ends or all at their upper
/// ends, and those that were too long to try. If none of the short ones does, the longer ones are tried until one does.
pub fn lookers(stand: &Stand, pieces: &[&Knob], w: &mut Watch) -> Result<Lookers, Diags> {
    let d = &stand.bench.d;
    let judge = &stand.proof.scenario;
    let alike = |sc: &&Scenario| (sc.nodes, sc.chain) == (judge.nodes, judge.chain) && sc.name != judge.name;
    let mut all: Vec<Proof> = d.scenarios.iter().filter(alike).map(|sc| Proof::new(d, sc, &stand.feeds)).collect();
    if pieces.is_empty() || all.is_empty() {
        return Ok(Lookers::default());
    }
    w.say("looking for the scenarios that find how pieces differ");
    all.sort_by(|a, b| a.seconds().total_cmp(&b.seconds()));
    let finds = |p: &Proof| -> Result<bool, Diag> {
        let mine = || pieces.iter().filter(|k| !sets(&p.scenario, k.part, &k.stimulus));
        if mine().next().is_none() {
            return Ok(false);
        }
        let usual = run(stand, p, &[])?;
        for end in [|r: Range| r.min, |r: Range| r.max] {
            let set = |k: &&Knob| (0.0, Move::Set { part: k.part, stimulus: k.stimulus.clone(), value: end(k.range), over: 0.0 });
            match run(stand, p, &mine().map(set).collect::<Vec<_>>()) {
                Ok(r) if p.shows_no_difference(d, &usual, &r) => {}
                Err(e) if e.code == INTERRUPTED => return Err(e),
                Ok(_) | Err(_) => return Ok(true),
            }
        }
        Ok(false)
    };
    let most = effort(stand).max(PIECES_EFFORT);
    let (short, long): (Vec<&Proof>, Vec<&Proof>) = all.iter().partition(|p| p.seconds() <= most);
    let found = w.each_of_few("how pieces differ", &short, |p| finds(p))?.into_iter().collect::<Result<Vec<_>, _>>()?;
    let mut out: Vec<String> = short.iter().zip(found).filter(|(_, f)| *f).map(|(p, _)| p.scenario.name.clone()).collect();
    let mut untried = Vec::new();
    for p in long {
        if out.is_empty() {
            w.say(format!("no short scenario finds how pieces differ, trying `{}`, {} s long", p.scenario.name, p.scenario.duration));
            out.extend(finds(p)?.then(|| p.scenario.name.clone()));
        } else {
            untried.push((p.scenario.name.clone(), p.scenario.duration));
        }
    }
    Ok(Lookers { names: out, untried })
}

/// What no scenario makes of a knob, and the attacks did.
pub struct Beyond {
    pub name: String,
    pub unit: Unit,
    pub below: Option<f64>,
    pub above: Option<f64>,
}

/// Knobs of the world that the attacks turned further than any scenario does. That the device survives there is all that
/// was judged: what it measures and tells then, no promise says.
pub fn beyond(facts: &Facts, asked: impl Fn(&Knob) -> bool) -> Vec<Beyond> {
    let d = facts.d;
    let known = |k: &Knob| -> Range {
        let mut seen = Range::new(f64::INFINITY, f64::NEG_INFINITY);
        let mut see = |v: f64| seen = Range::new(seen.min.min(v), seen.max.max(v));
        let air = k.stimulus == FOLLOWS_AMBIENT;
        for sc in &d.scenarios {
            see(if air { sc.ambient_c } else { at_start(d, sc, k.part, &k.stimulus) });
            for s in &sc.steps {
                match &s.action {
                    Action::Set { part, stimulus, value, .. } if (*part, stimulus) == (k.part, &k.stimulus) => see(*value),
                    Action::Ambient { celsius, .. } if air => see(*celsius),
                    _ => {}
                }
            }
        }
        seen
    };
    // Of the others R022 speaks.
    let looked_at = |k: &&Knob| asked(k) && !facts.is_unwatched(k);
    let one = |k: &Knob| {
        let seen = known(k);
        let (below, above) = ((k.range.min < seen.min).then_some(seen.min), (k.range.max > seen.max).then_some(seen.max));
        (below.is_some() || above.is_some()).then(|| Beyond { name: k.name.clone(), unit: k.unit, below, above })
    };
    facts.told().filter(looked_at).filter_map(one).collect()
}

fn run(stand: &Stand, p: &Proof, moves: &[(f64, Move)]) -> Result<SimReport, Diag> {
    stand.undisturbed(Start::Working(0.0), |run| {
        run.play(run.s.now(), moves, 0.0)?;
        p.run(&stand.bench.d, run, moves)
    })
}

impl Unseen {
    /// The scenario that judges what the world does with it.
    pub fn judge(&self) -> Option<&Scenario> {
        self.shown_by.as_ref().filter(|_| !self.of_a_piece)
    }
}

impl Facts<'_> {
    pub fn is_unwatched(&self, k: &Knob) -> bool {
        self.unseen.iter().any(|u| (u.part, &u.stimulus) == (k.part, &k.stimulus) && u.shown_by.is_none())
    }

    /// Another scenario than the usual one that shows what this knob does.
    pub fn shown_by(&self, k: &Knob) -> Option<&Scenario> {
        self.unseen.iter().find(|u| (u.part, &u.stimulus) == (k.part, &k.stimulus))?.shown_by.as_ref()
    }
}
