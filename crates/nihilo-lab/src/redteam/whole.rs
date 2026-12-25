//! A device of other pieces is another device and not one to which something happens: it is played as `nihilo sim` plays it, from
//! the first moment without any charge, with every step of the scenario, and asked for what the source promises.

use super::attack::{Attack, Move};
use super::bench::INTERRUPTED;
use super::device::{Feed, Knob};
use super::harm::{self, Harm};
use super::proof::{Eye, Proof};
use super::stand::{Seen, Stand};
use super::unseen::{Unseen, effort, sets};
use crate::crew::Watch;
use nihilo_ir::*;
use nihilo_native::judge::overloads;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

type Played = Arc<OnceLock<Result<SimReport, Diag>>>;

/// Runs that somebody has asked for. The same device in the same scenario is played once.
#[derive(Default)]
pub struct Plays(Mutex<BTreeMap<String, Played>>);

/// The scenario with these pieces: what a part is told from the beginning stands in its first lines, as somebody would write it who
/// wants to see the same.
fn with_pieces(sc: &Scenario, moves: &[Move]) -> Scenario {
    let line = |m: &Move| match m {
        Move::Set { part, stimulus, value, over } => {
            let action = Action::Set { part: *part, stimulus: stimulus.clone(), value: *value, over: *over };
            Some(Step { at: 0.0, node: None, action })
        }
        _ => None,
    };
    let steps = moves.iter().filter_map(line).chain(sc.steps.iter().cloned()).collect();
    Scenario { steps, ..sc.clone() }
}

impl Stand<'_> {
    /// The design that is played as it is written, and this scenario in it.
    fn source<'s>(&'s self, sc: &'s Scenario) -> (&'s Design, &'s Scenario) {
        let d = &self.plain.as_ref().unwrap_or(&self.bench).d;
        (d, d.scenarios.iter().find(|s| s.name == sc.name).unwrap_or(sc))
    }

    /// The scenario as it is written, on a device in which nothing but `moves` is different, and that from the beginning. With
    /// `plain` it is to the last bit what `nihilo sim` finds with the same lines in the scenario.
    pub fn as_written<R>(&self, sc: &Scenario, moves: &[Move], fidelity: Fidelity, f: impl FnOnce(&SimReport) -> R) -> Result<R, Diag> {
        let name = format!("{fidelity:?} {} {moves:?}", sc.name);
        let slot = self.plays.0.lock().unwrap_or_else(|e| e.into_inner()).entry(name).or_default().clone();
        let play = || {
            let (d, sc) = self.source(sc);
            self.plain.as_ref().unwrap_or(&self.bench).fresh(fidelity, |run| {
                // What no line of a scenario can say: the values of parts.
                moves.iter().filter(|m| !matches!(m, Move::Set { .. })).try_for_each(|m| run.act(m))?;
                run.whole(d, &with_pieces(sc, moves))
            })
        };
        slot.get_or_init(play).as_ref().map(f).map_err(Clone::clone)
    }

    /// What such a device does with the scenario, beside what the usual one does with it, and the proof that was asked for.
    pub fn whole(&self, sc: &Scenario, moves: &[Move]) -> Result<(Proof, Seen, Vec<Harm>), Diag> {
        let (d, sc) = self.source(sc);
        let usual = self.as_written(sc, &[], Fidelity::Fast, Clone::clone)?;
        let other = self.as_written(sc, moves, Fidelity::Fast, Clone::clone)?;
        let mut p = Proof::new(d, sc, &[]);
        p.broken = usual.checks.iter().filter(|c| !c.passed).map(|c| (c.text.clone(), c.measured.clone())).collect();
        let missed: Vec<_> =
            p.missed(d, &other, &p.kept(d, &usual), Eye::Strict).into_iter().map(|c| (c.text.clone(), c.measured.clone())).collect();
        let mut seen = Seen::default();
        (seen.simulated, seen.scenario) = (sc.duration, Some(sc.name.clone()));
        seen.verdict = Some(if missed.is_empty() { Verdict::Unharmed } else { Verdict::Stuck });
        seen.missed = missed;
        let known: Vec<&LogLine> = usual.nodes.iter().flat_map(|n| &n.log).filter(|l| l.fault).collect();
        for l in other.nodes.iter().flat_map(|n| &n.log).filter(|l| l.fault) {
            let same = |s: &LogLine| (&s.part, &s.text) == (&l.part, &l.text);
            if !known.iter().any(|s| same(s)) && !seen.faults.iter().any(same) {
                seen.faults.push(l.clone());
            }
        }
        // Coarse runs only say where to look.
        let over = |r: &SimReport| r.nodes.iter().flat_map(|n| overloads(d, n)).collect::<Vec<_>>();
        let news = |own: &[_], all: Vec<_>| harm::worst(all.into_iter().filter(|o| harm::is_news(o, own)));
        let mut harms = news(&over(&usual), over(&other));
        if !harms.is_empty() {
            let fine = nihilo_native::final_word(d);
            harms = news(&self.as_written(sc, &[], fine, over)?, self.as_written(sc, moves, fine, over)?);
            seen.simulated += sc.duration;
        }
        Ok((p, seen, harms.into_iter().map(|load| Harm { load, hung: None }).collect()))
    }
}

/// What such an attack changes in a device that plays this scenario. What the scenario sets itself is about a certain piece, and
/// its supply is the one it speaks of.
pub fn moves(a: &Attack, sc: &Scenario, feeds: &[Feed]) -> Vec<Move> {
    let is_feed = |part: PartId| feeds.iter().any(|f| f.part == part);
    let stays = |m: &Move| match m {
        Move::Set { part, stimulus, .. } => !is_feed(*part) && !sets(sc, *part, stimulus),
        Move::Param { part, .. } => !is_feed(*part),
        _ => false,
    };
    a.moves.iter().map(|(_, m)| m).filter(|m| stays(m)).cloned().collect()
}

/// What was found out about pieces that differ.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Lookers {
    /// Scenarios whose promises find that pieces differ, without the usual one if that is played as it is written anyway.
    pub names: Vec<String>,
    /// Too long to try, and their seconds.
    pub untried: Vec<(String, f64)>,
    /// Knobs, and the scenario that shows each of them alone.
    shown: Vec<Option<String>>,
}

/// Seconds up to which a scenario is played with other pieces, if that is more than ten times the usual one.
const EFFORT: f64 = 60.0;

/// Plays scenarios with each of these pieces at either end, and with all of them at the lower and at the upper ends: two that both
/// lie at one end may make up for each other. If none of the short ones finds anything, longer ones are tried until one does.
pub fn lookers(stand: &Stand, pieces: &[&Knob], w: &mut Watch) -> Result<Lookers, Diags> {
    let d = &stand.bench.d;
    let judge = &stand.proof.scenario;
    let mut all: Vec<&Scenario> = d.scenarios.iter().filter(|sc| (sc.nodes, sc.chain) == (judge.nodes, judge.chain)).collect();
    if pieces.is_empty() {
        return Ok(Lookers::default());
    }
    w.say("looking for the scenarios that find how pieces differ");
    all.sort_by(|a, b| a.duration.total_cmp(&b.duration));
    let set = |k: &Knob, value: f64| Move::Set { part: k.part, stimulus: k.stimulus.clone(), value, over: 0.0 };
    let ends = [|r: Range| r.min, |r: Range| r.max];
    let differs = |sc: &Scenario, moves: &[Move]| -> Result<bool, Diag> {
        if moves.is_empty() {
            return Ok(false);
        }
        let usual = stand.as_written(sc, &[], Fidelity::Fast, Clone::clone)?;
        let (d, sc) = stand.source(sc);
        let p = Proof::new(d, sc, &[]);
        match stand.as_written(sc, moves, Fidelity::Fast, |r| !p.shows_no_difference(d, &usual, r)) {
            Err(e) if e.code == INTERRUPTED => Err(e),
            // What cannot be simulated is for the attack to say.
            r => Ok(r.unwrap_or(true)),
        }
    };
    // Which knobs a scenario shows, and whether it shows anything of all together.
    let look = |sc: &&Scenario| -> Result<(Vec<bool>, bool), Diag> {
        let mine: Vec<&&Knob> = pieces.iter().filter(|k| !sets(sc, k.part, &k.stimulus)).collect();
        let mut any = false;
        for end in ends {
            any |= differs(sc, &mine.iter().map(|k| set(k, end(k.range))).collect::<Vec<_>>())?;
        }
        let alone = |k: &&Knob| -> Result<bool, Diag> {
            if sets(sc, k.part, &k.stimulus) {
                return Ok(false);
            }
            for value in ends.map(|end| end(k.range)).into_iter().filter(|v| *v != k.default) {
                if differs(sc, &[set(k, value)])? {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        let shown = pieces.iter().map(alone).collect::<Result<Vec<_>, _>>()?;
        Ok((shown, any))
    };
    let most = effort(stand).max(EFFORT);
    let (short, long): (Vec<&Scenario>, Vec<&Scenario>) = all.into_iter().partition(|sc| sc.duration <= most);
    let mut found: Vec<(&Scenario, (Vec<bool>, bool))> = Vec::new();
    for (sc, r) in short.iter().zip(w.each_of_few("how pieces differ", &short, look)?) {
        found.push((sc, r?));
    }
    let mut out = Lookers::default();
    for sc in long {
        let left = |i: usize| !found.iter().any(|(_, (shown, _))| shown[i]);
        if (0..pieces.len()).any(left) {
            w.say(format!("no short scenario finds how some pieces differ, trying `{}`, {} s long", sc.name, sc.duration));
            found.push((sc, look(&sc)?));
        } else {
            out.untried.push((sc.name.clone(), sc.duration));
        }
    }
    let finds = |i: usize| found.iter().find(|(_, (shown, _))| shown[i]).map(|(sc, _)| sc.name.clone());
    out.shown = (0..pieces.len()).map(finds).collect();
    // From its first moment on an attack plays that one anyway, if nothing of it was taken away.
    let anyway = |sc: &Scenario| sc.name == judge.name && stand.proof.is_complete();
    let any = found.iter().filter(|(sc, (shown, any))| (*any || shown.contains(&true)) && !anyway(sc));
    out.names = any.map(|(sc, _)| sc.name.clone()).collect();
    Ok(out)
}

impl Lookers {
    /// Pieces, in the order in which they were asked for, that no scenario tells apart.
    pub fn unseen(&self, pieces: &[&Knob]) -> Vec<Unseen> {
        pieces.iter().zip(&self.shown).filter(|(_, shown)| shown.is_none()).map(|(k, _)| Unseen::piece(k)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::bench::Bench;
    use super::super::cable::with_plugs;
    use super::super::device::Surface;
    use super::*;
    use nihilo_lang::{Project, compile};
    use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, run_scenario};
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;

    /// Whoever writes the piece into the scenario and calls `nihilo sim` finds the same, to the last bit.
    #[test]
    fn the_same_as_sim() {
        const BEGIN: &str = "scenario work for 700ms {\n";
        let hardware = include_str!("../../tests/redteam/healthy.nhl");
        assert_eq!(hardware.matches(BEGIN).count(), 1);
        let of = |text: String| {
            let mut p = Project::detached();
            p.root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/same-as-sim");
            p.manifest.device.firmware = vec!["fw/main.c".into()];
            p.overlay.insert("fw/main.c".into(), include_str!("../../tests/redteam/patient.c").into());
            p.overlay.insert(p.manifest.device.hardware.clone(), text);
            let c = compile(&p);
            let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
            let firmware = build_firmware(&p, &d).unwrap();
            (p, d, firmware)
        };
        let work = |d: &Design| d.scenarios.iter().find(|sc| sc.name == "work").unwrap().clone();
        let bare = |mut r: SimReport| {
            r.host_seconds = 0.0;
            r
        };

        let (p, d, firmware) = of(hardware.replace(BEGIN, "scenario work for 700ms { set env.deviation 0.7\n"));
        let image = build_with(&p, &d, &firmware).unwrap();
        let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None }).unwrap();
        let sim = bare(run_scenario(&mut s, &d, &work(&d), &RunOptions::default()).unwrap());

        let (p, d, firmware) = of(hardware.into());
        let surface = Surface::of(&d);
        let wired = with_plugs(&d, surface.feeds.iter().map(|f| f.pin));
        let cancel = AtomicBool::new(false);
        let bench = |d: &Design| Bench::new(d.clone(), build_with(&p, d, &firmware).unwrap(), 1, None, &cancel);
        let proof = Proof::new(&wired, &work(&wired), &surface.feeds);
        let mut stand = Stand::new(bench(&wired), surface.feeds.clone(), proof, Vec::new(), &[]).unwrap();
        stand.plain = Some(bench(&d));
        let env = d.part_by_path("env").unwrap();
        let moves = [Move::Set { part: env, stimulus: "deviation".into(), value: 0.7, over: 0.0 }];
        let here = |moves: &[Move]| bare(stand.as_written(&work(&wired), moves, Fidelity::Fast, Clone::clone).unwrap());
        assert!(here(&moves) == sim, "{:#?}\n{:#?}", here(&moves).checks, sim.checks);
        assert!(here(&[]) != sim, "the piece makes no difference");
    }
}
