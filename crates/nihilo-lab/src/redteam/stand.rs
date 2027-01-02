//! Devices in every state an attack may find them in, and the judgement of one
//! attack on them.

use super::acts::{Act, acts, reach};
use super::attack::{Attack, Cause, During, Move, Start, TURNED, time, volts};
use super::bench::{Bench, Run};
use super::device::{Feed, rails};
use super::harm::{self, Harm, Hung};
use super::listen::{self, Listened};
use super::proof::{Eye, Held, Proof};
use super::said::{self, Said};
use super::whole::Plays;
use crate::Watch;
use nihilo_ir::*;
use nihilo_native::judge::Overload;
use nihilo_native::{RunOptions, Snapshot};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, OnceLock};

/// Attacks shorter than this are over before a device could keep a promise; the
/// scenario begins after them. Longer ones happen while it runs.
pub const BRIEF: f64 = 0.02;
/// How long a device may need to find its way back. Longer than usual watchdogs.
const PATIENCE: f64 = 10.0;
/// Everything that somebody tries: each button and each word, once more from the last to the first, for some devices have
/// more than two modes, and then each twice in a row. By turns alone "brighter" and "darker" would get nowhere.
fn trials<T>(hands: &[T]) -> impl Iterator<Item = &T> {
    let twice = hands.iter().rev().flat_map(|x| [x, x]);
    hands.iter().chain(hands.iter().rev()).chain(twice)
}
/// Without supply before it comes back, when nothing else helped.
const POWER_OFF: f64 = 2.0;
/// Time of a spark, and when what follows it counts as something of its own.
const STRIKE: f64 = 10e-6;
const AFTER_STRIKE: f64 = 1e-3;
const STRIKE_LOOK: f64 = 5e-3;
/// For so long the places of a knob are searched for the one from which the device counts now.
const SEARCH: f64 = 60.0;
/// A device has noticed that a knob stands still.
const DULL: f64 = 0.1;
/// The capacitor of the gun is empty after 0.1 us.
const SPARK_SHOWN: f64 = 1e-6;
/// How long after its end an attack still charges and discharges something.
const AFTERMATH: f64 = 0.05;

/// One number of devices side by side, with everything that is known about them
/// undisturbed.
pub struct Stand<'a> {
    pub bench: Bench<'a>,
    pub feeds: Vec<Feed>,
    /// Tried after every attack; the others only after those that speak for more.
    pub proof: Proof,
    pub others: Vec<Proof>,
    /// Those of them that are there for the attacks they judge, and are not tried after others.
    pub aside: Vec<String>,
    /// A scenario without what it does to a part, for attacks on that part which it judges, and
    /// with what is left of its promises then.
    calm: Vec<(PartId, Proof)>,
    /// The usual scenario with what is left of its promises when the supply is another one, if
    /// that is less than all.
    fed: Option<Proof>,
    pub knows_supplies: bool,
    acts: Vec<Act>,
    fast: States,
    /// The fidelity of the final word on this circuit, and its states.
    fine: Fidelity,
    exact: OnceLock<Result<States, Diag>>,
    /// The device without the plugs that attacks pull, for scenarios that are played as they are written.
    pub plain: Option<Bench<'a>>,
    pub plays: Plays,
    /// What to keep of the fine runs.
    moments: Vec<Start>,
    /// What the undisturbed device said by itself, and how much work it is worth to hear more of that.
    pub heard: Mutex<Vec<Listened>>,
    pub ear_work: f64,
}

struct States {
    /// The supply comes in this moment.
    cold: Snapshot,
    working: Snapshot,
    moments: Vec<(Start, Snapshot)>,
    /// What the undisturbed device overloads on its way to work; with coarse
    /// tolerances also what it may overload.
    loads: Vec<Overload>,
}

/// What was seen of a device during and after an attack.
#[derive(Default)]
pub struct Seen {
    pub verdict: Option<Verdict>,
    /// Promises broken while the attack went on, or never kept again: what was
    /// expected and what was seen.
    pub missed: Vec<(String, String)>,
    /// When the play of their scenario began in which they were, seconds after the supply came for the first time.
    pub played_from: Option<f64>,
    /// The scenario they belong to, where that is not the one the attack is judged by.
    pub scenario: Option<String>,
    /// What was expected and what the device said instead while a sensor was moved.
    pub otherwise: Vec<(String, String)>,
    /// The same of promises that are about no text.
    pub otherwise_seen: Vec<(String, String)>,
    /// Only cutting the supply helps.
    pub needs_power_cut: Option<bool>,
    pub symptoms: Vec<String>,
    /// A knob that was turned while the device had other troubles, or from which it began to count again, and that the scenario turns too
    /// far for every place of it to be tried.
    pub counts_from: Option<String>,
    /// What stays only a little beside its promise: that, what is seen, and what was usual before.
    pub beside: Vec<(String, String, String)>,
    pub faults: Vec<LogLine>,
    pub doubts: Vec<(PinRef, u64)>,
    /// Bytes of stack and data together, where they are more than there is.
    pub memory: Option<FirmwareUse>,
    /// Something came close enough to a limit to look at it with fine tolerances.
    pub close: bool,
    /// A supply was gone or a watchdog bit since the attack began, so that firmware may have started again.
    started_again: bool,
    /// When the attack began, and how much later that was still seen, once it was over.
    began: f64,
    pub late: f64,
    pub simulated: f64,
    pub words: Vec<Words>,
}

impl<'a> Stand<'a> {
    /// The same, and whoever waits for long is told of what.
    pub fn told(bench: Bench<'a>, feeds: Vec<Feed>, proof: Proof, w: &mut Watch) -> Result<Stand<'a>, Diags> {
        let what = format!("letting the device come to work for `{}`", proof.scenario.name);
        Ok(w.waits(&what, || Stand::new(bench, feeds, proof, Vec::new(), &[]))??)
    }

    /// Starts devices and lets them come to work.
    pub fn new(bench: Bench<'a>, mut feeds: Vec<Feed>, proof: Proof, others: Vec<Proof>, moments: &[Start]) -> Result<Stand<'a>, Diag> {
        let fast = States::new(&bench, &feeds, &proof, Fidelity::Fast, moments)?;
        let acts = acts(&bench.d);
        if feeds.iter().any(|f| f.inside) {
            bench.on(&fast.working, |run| {
                let away: Vec<&Feed> = feeds.iter().filter(|f| f.inside && proof.moves.contains(&f.part)).collect();
                away.iter().try_for_each(|f| run.act(&f.unplug(&bench.d, false)))?;
                run.wait(if away.is_empty() { 0.0 } else { SETTLED })?;
                feeds.iter_mut().filter(|f| f.inside).try_for_each(|f| {
                    f.volts = run.s.volts(0, f.net)?;
                    Ok(())
                })
            })?;
        }
        let fine = nihilo_native::final_word(&bench.d);
        Ok(Stand {
            bench,
            feeds,
            proof,
            others,
            calm: Vec::new(),
            fed: None,
            knows_supplies: false,
            aside: Vec::new(),
            acts,
            fast,
            fine,
            exact: OnceLock::new(),
            plain: None,
            plays: Plays::default(),
            moments: Vec::new(),
            heard: Mutex::default(),
            ear_work: listen::WORK,
        })
    }

    /// What feeds the device, with the voltages that were found.
    pub fn feeds(&self) -> &[Feed] {
        &self.feeds
    }

    /// When the first blow of an attack falls, seconds after the supply came for the first time.
    pub fn begins(&self, a: &Attack) -> f64 {
        let first = a.moves.first().map_or(0.0, |(at, _)| *at);
        first
            + match a.start {
                Start::Working(t) => to_work(&self.proof) + t,
                Start::Starting(t) => t,
            }
    }

    /// Moments that fine runs will be asked for.
    pub fn keep(&mut self, moments: Vec<Start>) {
        self.moments = moments;
        self.exact = OnceLock::new();
    }

    /// Snapshots at more moments.
    pub fn add_moments(&mut self, moments: &[Start]) -> Result<(), Diag> {
        self.fast.add(&self.bench, moments)
    }

    fn exact(&self) -> Result<&States, Diag> {
        let make = || States::new(&self.bench, &self.feeds, &self.proof, self.fine, &self.moments);
        self.exact.get_or_init(make).as_ref().map_err(Clone::clone)
    }

    /// What the device overloads without any attack.
    pub fn own_loads(&self) -> Result<&[Overload], Diag> {
        if self.fast.loads.is_empty() { Ok(&[]) } else { Ok(&self.exact()?.loads) }
    }

    /// Runs `f` on undisturbed devices from the moment `start` on.
    pub fn from<R>(&self, start: Start, fidelity: Fidelity, f: impl FnOnce(&mut Run) -> Result<R, Diag>) -> Result<R, Diag> {
        let states = if fidelity == Fidelity::Fast { &self.fast } else { self.exact()? };
        let (base, wait) = states.at(start);
        self.bench.on(base, |run| {
            run.wait(wait)?;
            f(run)
        })
    }

    /// The same with devices that nobody will disturb, and from then on it is known how busy they are.
    pub fn undisturbed<R>(&self, start: Start, f: impl FnOnce(&mut Run) -> Result<R, Diag>) -> Result<R, Diag> {
        let (base, wait) = self.fast.at(start);
        self.bench.undisturbed(base, |run| {
            run.wait(wait)?;
            let result = f(run)?;
            self.bench.was_busy(run.s.pace()?);
            Ok(result)
        })
    }

    /// Notes which promises of these scenarios an undisturbed device keeps: wherever in
    /// its work they find it, every time anew, and whatever the others left behind.
    pub fn learn(&self, mut proofs: Vec<Proof>, offsets: &[f64], w: &mut Watch) -> Result<Vec<Proof>, Diags> {
        let d = &self.bench.d;
        // As after an attack.
        let mut rows = vec![(Start::Working(0.0), std::iter::once(&self.proof).chain(&proofs).collect::<Vec<_>>())];
        for p in &proofs {
            rows.push((Start::Starting(0.0), vec![p]));
            rows.extend(offsets.iter().map(|t| (Start::Working(*t), vec![p, p])));
        }
        let play = |(start, row): &(Start, Vec<&Proof>)| {
            let one = |run: &mut Run, p: &Proof| {
                let r = p.run(d, run, &[])?;
                p.leave(run, &[])?;
                let nets = &r.nodes[0].nets;
                let volts: Vec<_> = rails(d).map(|(net, ..)| (net, Range::new(nets[net].min_volts, nets[net].max_volts))).collect();
                Ok((p.kept(d, &r), Said::of(&r.nodes), r.checks, volts))
            };
            self.undisturbed(*start, |run| row.iter().map(|p| one(run, p)).collect::<Result<Vec<_>, Diag>>())
        };
        // Of several the longest is what one waits for.
        let name = |(_, row): &(Start, Vec<&Proof>)| {
            let longest = row.iter().max_by(|a, b| a.scenario.duration.total_cmp(&b.scenario.duration));
            longest.map_or(String::new(), |p| p.scenario.name.clone())
        };
        let mut seen = Vec::new();
        for ((start, row), runs) in rows.iter().zip(w.each_of_few("the undisturbed device", &rows, name, play)?) {
            seen.extend(row.iter().zip(runs?).map(|(p, run)| (p.scenario.name.clone(), *start, run)));
        }
        for p in &mut proofs {
            for (_, start, (kept, said, checks, volts)) in seen.iter().filter(|(name, ..)| *name == p.scenario.name) {
                p.says.add(said);
                if *start == Start::Starting(0.0) {
                    p.first = kept.clone();
                    p.broken = checks.iter().filter(|c| !c.passed).map(|c| (c.text.clone(), c.measured.clone())).collect();
                    continue;
                }
                p.usual.resize(checks.len(), Vec::new());
                p.usual.iter_mut().zip(checks).for_each(|(all, c)| all.push(c.measured.clone()));
                p.rails.extend(volts);
                if p.again.is_empty() {
                    p.again = kept.clone();
                } else {
                    p.again.iter_mut().zip(kept).for_each(|(held, k)| *held = (*held).min(*k));
                }
            }
        }
        self.hear_out(&mut proofs, w)?;
        Ok(proofs)
    }

    /// Finds out which promises of the usual scenario hang on what happens to these
    /// parts: those that are broken when nothing happens to them. Where a part measures
    /// something, also those that are broken when that stays as some scenario sets it: a
    /// display that comes on with the light is no failure in the brightest one.
    pub fn learn_calm(&mut self, attacks: &[Attack], w: &mut Watch) -> Result<(), Diags> {
        let d = &self.bench.d;
        let judged = attacks.iter().filter_map(|a| Some((a.turns()?, a.measure.as_deref())));
        let parts: BTreeSet<(PartId, Option<&str>)> = judged.collect();
        let (mut calm, mut runs) = (Vec::new(), Vec::new());
        for (part, name) in parts {
            let usual = self.named(name);
            let quiet = usual.without(part);
            let measures = matches!(d.def(part).class, PartClass::Sensor | PartClass::Harness | PartClass::Switch);
            let mut turned = if measures { reach(&self.acts, part) } else { Vec::new() };
            // What a scenario makes of another piece excuses none.
            let of_a_piece =
                |m: &Move| matches!(m, Move::Set { stimulus, .. } if d.def(part).stimuli.iter().any(|s| s.differs && s.name == *stimulus));
            turned.retain(|m| !of_a_piece(m));
            let states = quiet.iter().map(|_| None).chain(turned.into_iter().map(Some));
            runs.extend(states.flat_map(|m| [Start::Starting(0.0), Start::Working(0.0)].map(|start| (calm.len(), start, m.clone()))));
            calm.push((part, quiet.unwrap_or_else(|| usual.clone())));
        }
        let play = |(i, start, turned): &(usize, Start, Option<Move>)| {
            let p = &calm[*i].1;
            let turned: Vec<(f64, Move)> = turned.iter().map(|m| (0.0, m.clone())).collect();
            self.from(*start, Fidelity::Fast, |run| {
                run.play(run.s.now(), &turned, 0.0)?;
                Ok(p.kept(d, &p.run(d, run, &turned)?))
            })
        };
        let seen = w.each_of_few(
            "what the device does by itself when the world changes",
            &runs,
            |(i, ..)| calm[*i].1.scenario.name.clone(),
            play,
        )?;
        for ((i, start, turned), kept) in runs.iter().zip(seen) {
            let p = &mut calm[*i].1;
            let mut kept = kept?;
            if turned.is_some() {
                p.never_excused().zip(&mut kept).filter(|(never, _)| *never).for_each(|(_, k)| *k = Held::Yes);
            }
            let held = if *start == Start::Starting(0.0) { &mut p.first } else { &mut p.again };
            held.iter_mut().zip(kept).for_each(|(held, k)| *held = (*held).min(k));
        }
        self.calm = calm;
        Ok(())
    }

    /// Finds out which promises of the usual scenario are about the supply itself: they cannot
    /// judge a device that gets another one.
    pub fn learn_supply(&mut self, w: &mut Watch) -> Result<(), Diags> {
        self.knows_supplies = true;
        let d = &self.bench.d;
        let ends = self.feeds.iter().map(|f| (f, f.range())).filter(|(_, r)| r.min < r.max);
        let volts: Vec<(&Feed, f64)> = ends.flat_map(|(f, r)| [(f, f.volts), (f, r.max), (f, r.min)]).collect();
        let runs: Vec<(Start, &Feed, f64)> =
            [Start::Starting(0.0), Start::Working(0.0)].into_iter().flat_map(|s| volts.iter().map(move |(f, v)| (s, *f, *v))).collect();
        let play = |(start, f, volts): &(Start, &Feed, f64)| {
            let moves = f.volts(0.0, *volts, 0.0);
            self.from(*start, Fidelity::Fast, |run| {
                run.play(run.s.now(), &moves, 0.0)?;
                self.proof.run(d, run, &moves)
            })
        };
        let seen = w
            .each_of_few("the device at other supplies", &runs, |(_, f, volts)| format!("{} at {volts} V", f.name), play)?
            .into_iter()
            .collect::<Result<Vec<_>, Diag>>()?;
        let mut fed = self.proof.clone();
        for (run, reports) in runs.chunks(3).zip(seen.chunks(3)) {
            let ((start, f, _), [usual, high, low]) = (&run[0], reports) else { continue };
            let held = if *start == Start::Starting(0.0) { &mut fed.first } else { &mut fed.again };
            let left = self.proof.left_with(d, &self.feeds, f, [usual, high, low]);
            held.iter_mut().zip(left).for_each(|(held, l)| *held = (*held).min(l));
        }
        self.fed = Some(fed).filter(|p| (&p.first, &p.again) != (&self.proof.first, &self.proof.again));
        Ok(())
    }

    /// Whether the usual scenario misses anything when the firmware stands still.
    pub fn notices_firmware(&self) -> Result<bool, Diag> {
        let d = &self.bench.d;
        self.from(Start::Working(0.0), Fidelity::Fast, |run| {
            run.s.hold_core(None, true)?;
            let r = self.proof.run(d, run, &[])?;
            Ok(!self.proof.missed(d, &r, &self.proof.again, Eye::Strict).is_empty())
        })
    }

    /// Waves of an undisturbed device, or of one to which only `moves` happen.
    pub fn watch(&self, start: Start, seconds: f64, nets: &[NetId], moves: &[(f64, Move)]) -> Result<Vec<Wave>, Diag> {
        let quiet = self.proof.quiet(seconds);
        self.from(start, Fidelity::Fast, |run| {
            run.begin(&self.bench.d, &quiet, &RunOptions { waves: nets.to_vec(), frames_every: None, ..RunOptions::default() })?;
            run.play(run.s.now(), moves, seconds)?;
            Ok(run.s.finish()?.nodes.swap_remove(0).waves)
        })
    }

    /// What becomes of the device's work.
    pub fn function(&self, a: &Attack, fidelity: Fidelity) -> Result<Seen, Diag> {
        let proof = if a.lasts { self.meanwhile(a) } else { self.measure(a) };
        let mut seen = self.from(a.start, fidelity, |run| {
            let mut seen = Seen { began: run.s.now(), ..Seen::default() };
            let calm = self.during(a, run, &mut seen)?;
            self.after(a, proof, run, calm, &mut seen)?;
            seen.simulated = run.simulated;
            Ok(seen)
        })?;
        if a.lasts && a.speaks && seen.verdict <= Some(Verdict::Recovered) {
            self.anew(a, &mut seen)?;
        }
        Ok(seen)
    }

    /// The scenarios that look at something else, for a device of other pieces. That is another device and nothing that has happened to
    /// this one, so each finds it as `nihilo sim` does, without any charge: whether a button switches it on or off, or how much of a
    /// time is over that began long ago, does not hang on the scenarios before.
    fn anew(&self, a: &Attack, seen: &mut Seen) -> Result<(), Diag> {
        let d = &self.bench.d;
        for proof in self.others.iter().filter(|p| p.tells(&p.first) && !self.aside.contains(&p.scenario.name)) {
            self.from(Start::Starting(0.0), Fidelity::Fast, |run| {
                let origin = run.s.now();
                proof.begin(d, run, a.celsius(), &[])?;
                run.play(origin, &self.moves(a, proof), proof.seconds())?;
                let r = run.s.finish()?;
                seen.simulated += run.simulated;
                self.listen(&r.nodes, seen);
                let missed = proof.missed(d, &r, &proof.first, Eye::Strict);
                if missed.is_empty() {
                    return Ok(());
                }
                seen.missed = missed.iter().map(|c| (c.text.clone(), c.measured.clone())).collect();
                seen.scenario = Some(proof.scenario.name.clone());
                match proof.beside(d, &r) {
                    Some(beside) => (seen.beside, seen.verdict) = (beside, Some(Verdict::Shifted)),
                    None => (seen.symptoms, seen.verdict) = (self.symptoms(proof, run, &r)?, Some(Verdict::Stuck)),
                }
                Ok(())
            })?;
            if seen.scenario.is_some() {
                break;
            }
        }
        Ok(())
    }

    /// What the attack does while this scenario is played. One that says itself when a charger is there means the usual one: nobody has put
    /// the laboratory supply in its place that stands for it in the others.
    fn moves<'m>(&self, a: &'m Attack, proof: &Proof) -> Cow<'m, [(f64, Move)]> {
        let said: Vec<&Feed> = self.feeds.iter().filter(|f| a.lasts && f.inside && proof.moves.contains(&f.part)).collect();
        let stands_in = |m: &Move| said.iter().any(|f| *m == f.pull() || matches!(m, Move::Inject(net, _) if *net == f.net));
        match said.is_empty() {
            true => Cow::Borrowed(&a.moves),
            false => Cow::Owned(a.moves.iter().filter(|(_, m)| !stands_in(m)).cloned().collect()),
        }
    }

    /// The scenario by which an attack is judged.
    pub fn measure(&self, a: &Attack) -> &Proof {
        self.named(a.measure.as_deref())
    }

    fn named(&self, name: Option<&str>) -> &Proof {
        self.others.iter().find(|p| name == Some(p.scenario.name.as_str())).unwrap_or(&self.proof)
    }

    /// The same as it goes on during the attack: one that turns a knob is not disturbed by
    /// what the scenario does to the same part, and one that changes the supply cannot break
    /// a promise about that.
    fn meanwhile(&self, a: &Attack) -> &Proof {
        let usual = self.measure(a);
        let mine = |part| move |(p, proof): &&(PartId, Proof)| *p == part && proof.scenario.name == usual.scenario.name;
        let calm = a.turns().and_then(|part| self.calm.iter().find(mine(part))).map(|(_, proof)| proof);
        let fed = self.fed.as_ref().filter(|_| a.is_other_supply() && std::ptr::eq(usual, &self.proof));
        calm.or(fed).unwrap_or(usual)
    }

    /// The attack itself. Returns whether the device kept its promises, and whether
    /// that already shows that it works afterwards.
    fn during(&self, a: &Attack, run: &mut Run, seen: &mut Seen) -> Result<(bool, bool), Diag> {
        let (proof, origin) = (self.meanwhile(a), run.s.now());
        // What is owed all the time is looked at, however short the scenario.
        if (a.length < BRIEF || a.is_alone()) && a.during == During::Nothing {
            run.s.reset_stats()?;
            run.play(origin, &a.moves, a.length)?;
            let nodes = run.s.report()?;
            self.listen(&nodes, seen);
            nodes.iter().try_for_each(|n| self.look(a, n, a.length.max(1e-9), seen))?;
            return Ok((true, false));
        }
        let eye = if a.during == During::Calm { Eye::Calm } else { Eye::Strict };
        let mut held = if a.start == Start::Starting(0.0) { &proof.first } else { &proof.again };
        let all = self.moves(a, proof);
        let mut moves = &all[..];
        let mut kept = true;
        loop {
            let done = &all[..all.len() - moves.len()];
            let begun = run.s.now();
            proof.begin(&self.bench.d, run, a.celsius(), done)?;
            let end = run.s.now() - origin + proof.seconds();
            moves = run.play(origin, moves, end)?;
            let r = run.s.finish()?;
            r.nodes.iter().try_for_each(|n| self.look(a, n, proof.seconds(), seen))?;
            self.listen(&r.nodes, seen);
            let missed = proof.missed(&self.bench.d, &r, held, eye);
            if a.during != During::Nothing {
                let known = seen.missed.len();
                for c in &missed {
                    if seen.missed[..known].iter().all(|(text, _)| *text != c.text) {
                        let later = if known > 0 { format!(" when played from {} on", time(begun)) } else { String::new() };
                        seen.missed.push((c.text.clone(), c.measured.clone() + &later));
                    }
                }
                if known == 0 && !missed.is_empty() {
                    seen.played_from = Some(begun);
                }
            }
            if eye == Eye::Calm && seen.otherwise.is_empty() {
                seen.otherwise = proof.otherwise(&self.bench.d, &r, held);
            }
            if eye == Eye::Calm && seen.otherwise_seen.is_empty() {
                seen.otherwise_seen = proof.otherwise_seen(&self.bench.d, &r, held);
            }
            if a.is_other_supply() && seen.otherwise.is_empty() {
                seen.otherwise = proof.other_numbers(&self.bench.d, &r, held, &self.proof.again);
            }
            kept &= missed.is_empty();
            held = &proof.again;
            if end >= a.length {
                let begun = end - proof.seconds();
                let shown = |c: &CheckResult| c.passed && (a.lasts || c.at.is_none_or(|at| begun + at > a.length));
                let proven = missed.is_empty() && held.iter().zip(&r.checks).all(|(h, c)| *h == Held::No || shown(c));
                // Less than the whole scenario shows nothing about the whole one.
                let whole = a.lasts || (eye == Eye::Strict && std::ptr::eq(proof, self.measure(a)));
                return Ok((kept, proven && whole));
            }
            // What the device owes nobody is only of interest until it fails.
            if a.during == During::Nothing && !kept {
                run.s.reset_stats()?;
                let from = run.s.now();
                run.play(origin, moves, a.length)?;
                let nodes = run.s.report()?;
                self.listen(&nodes, seen);
                nodes.iter().try_for_each(|n| self.look(a, n, run.s.now() - from, seen))?;
                return Ok((kept, false));
            }
        }
    }

    /// Gives the device time to work again.
    fn after(&self, a: &Attack, proof: &Proof, run: &mut Run, (kept, proven): (bool, bool), seen: &mut Seen) -> Result<(), Diag> {
        let tries = if proven { Some(0) } else { self.back(a, proof, run, seen)? };
        let Some(tries) = tries else { return Ok(()) };
        // Where something outside has changed, any way back is one of the device's own.
        let at_once = tries <= 1 || a.during == During::Calm;
        seen.verdict = Some(if kept && at_once { Verdict::Unharmed } else { Verdict::Recovered });
        if !a.speaks || a.lasts {
            return Ok(());
        }
        // The scenarios that look at something else.
        proof.leave(run, a.stays())?;
        for proof in self.others.iter().filter(|p| p.tells(&p.again) && !self.aside.contains(&p.scenario.name)) {
            let Some(tries) = self.back(a, proof, run, seen)? else { return Ok(()) };
            if tries > 1 {
                seen.verdict = seen.verdict.max(Some(Verdict::Recovered));
            }
            proof.leave(run, a.stays())?;
        }
        Ok(())
    }

    /// Runs a scenario until the device keeps its promises again, and returns how often. If it
    /// never does, it is stuck. An attack that people make every day may have brought it into
    /// another mode, so they do what its scenarios tell to get it out of there.
    fn back(&self, a: &Attack, proof: &Proof, run: &mut Run, seen: &mut Seen) -> Result<Option<usize>, Diag> {
        let (d, over) = (&self.bench.d, run.s.now());
        let judges = std::ptr::eq(proof, if a.lasts { self.meanwhile(a) } else { self.measure(a) });
        // Another piece stays another piece, however long one waits.
        let patience = if a.lasts { 0.0 } else { PATIENCE };
        let known = !a.lasts && self.same_acts(a).next().is_some();
        // What somebody did while the device had other troubles it may not have noticed, and is
        // one step behind since.
        let unseen = |x: &Act| a.length >= BRIEF && a.during == During::Nothing && self.meanwhile(a).does(d, &x.what);
        let was_turned = a.length >= BRIEF && a.during == During::Nothing && run.knobs.turned().is_some_and(|k| self.meanwhile(a).turns(k));
        let hands: Vec<&Act> = self.acts.iter().filter(|x| x.by_hand && (known || unseen(x))).collect();
        let mut hands = trials(&hands);
        let mut least: Option<Vec<String>> = None;
        let mut tries = 0;
        loop {
            tries += 1;
            let played_from = run.s.now();
            let begun = played_from - over;
            let r = proof.run(d, run, a.stays())?;
            self.listen(&r.nodes, seen);
            if judges {
                let before = std::mem::take(&mut seen.close);
                r.nodes.iter().try_for_each(|n| self.look(a, n, proof.seconds(), seen))?;
                if seen.close {
                    seen.late = run.s.now() - seen.began;
                }
                seen.close |= before;
            }
            let missed = proof.missed(d, &r, &proof.again, Eye::Strict);
            if missed.is_empty() {
                return Ok(Some(tries));
            }
            if least.as_ref().is_none_or(|l| missed.len() < l.len()) {
                least = Some(missed.iter().map(|c| c.text.clone()).collect());
            }
            if let Some(act) = hands.next() {
                proof.leave(run, a.stays())?;
                run.play(run.s.now(), &act.moves, act.seconds)?;
            } else if begun >= patience {
                if (seen.started_again || was_turned) && !a.lasts && run.knobs.turned().is_some_and(|part| proof.turns(part)) {
                    let (found, whole) = self.begun_elsewhere(a, proof, run, seen)?;
                    if let Some(more) = found {
                        return Ok(Some(tries + more));
                    }
                    seen.counts_from = run.knobs.turned().filter(|_| !whole).map(|part| format!("{}.{TURNED}", d.parts[part].path));
                }
                let missed = missed.iter().map(|c| (c.text.clone(), c.measured.clone())).collect();
                let beside = proof.beside(d, &r);
                let mut symptoms = self.symptoms(proof, run, &r)?;
                let helps = if a.lasts { None } else { self.cut_supply(proof, run, &mut symptoms)? };
                if known && helps != Some(false) && self.is_a_mode(a, proof, &least.unwrap_or_default())? {
                    return Ok(Some(tries));
                }
                (seen.missed, seen.needs_power_cut, seen.verdict) = (missed, helps, Some(Verdict::Stuck));
                seen.played_from = Some(played_from);
                // A restart that brings it back would not be needed by a device at work.
                if let Some(beside) = beside.filter(|_| helps != Some(true)) {
                    (seen.beside, seen.verdict) = (beside, Some(Verdict::Shifted));
                } else {
                    seen.symptoms.extend(symptoms);
                }
                seen.scenario = (!judges).then(|| proof.scenario.name.clone());
                return Ok(None);
            } else {
                proof.leave(run, a.stays())?;
            }
        }
    }

    /// What the device says to whoever uses it.
    fn listen(&self, nodes: &[NodeReport], seen: &mut Seen) {
        let usual: Vec<&Said> = std::iter::once(&self.proof).chain(&self.others).map(|p| &p.says).collect();
        said::hear(nodes, &usual, &mut seen.words);
        seen.started_again |= nodes.iter().any(|n| self.may_have_started(n));
    }

    fn may_have_started(&self, n: &NodeReport) -> bool {
        // Behind a diode a supply has less than its name says, and always had.
        let least = |net: NetId, nominal: f64| self.proof.rails.iter().filter(|(n, _)| *n == net).fold(nominal, |v, (_, r)| v.min(r.min));
        n.firmware.iter().any(|f| f.bites > 0)
            || rails(&self.bench.d).any(|(net, _, nominal)| n.nets[net].min_volts < 0.9 * least(net, nominal))
    }

    /// Looks for a place of the knobs from which a device that has started again or has missed some detents keeps its promises: whoever
    /// sees on it what it is set to turns it from there. Returns in how many rounds, or None and whether every place was tried.
    fn begun_elsewhere(&self, a: &Attack, proof: &Proof, run: &mut Run, seen: &mut Seen) -> Result<(Option<usize>, bool), Diag> {
        let most = (SEARCH / proof.seconds().max(DULL)) as usize;
        // Each place on the device as it is now: on the way from a wrong one the setting may have come to its end, and would stay behind.
        let (now, knobs) = (run.s.snapshot()?, run.knobs.clone());
        let (places, whole) = knobs.places(most);
        for (i, place) in places.iter().enumerate() {
            run.s.restore(&now)?;
            run.knobs = knobs.clone();
            let takes = run.knobs.begin_at(place);
            // Turned there first: a scenario may ask before a knob has come so far.
            proof.rest(run, a.stays())?;
            run.wait(takes + DULL)?;
            let r = proof.run(&self.bench.d, run, a.stays())?;
            self.listen(&r.nodes, seen);
            if proof.missed(&self.bench.d, &r, &proof.again, Eye::Strict).is_empty() {
                return Ok((Some(i + 1), true));
            }
        }
        run.s.restore(&now)?;
        run.knobs = knobs;
        Ok((None, whole))
    }

    /// What scenarios do that this attack does as well, only harder.
    fn same_acts(&self, a: &Attack) -> impl Iterator<Item = &Act> {
        self.acts.iter().filter(move |x| a.uses.as_ref() == Some(&x.what))
    }

    /// Whether a device that nobody attacks misses all this too, and as long, after a scenario
    /// has done to it what this attack does.
    fn is_a_mode(&self, a: &Attack, proof: &Proof, missed: &[String]) -> Result<bool, Diag> {
        let d = &self.bench.d;
        for act in self.same_acts(a) {
            let there = self.from(a.start, Fidelity::Fast, |run| {
                run.play(run.s.now(), &act.moves, act.seconds)?;
                run.wait(PATIENCE)?;
                let r = proof.run(d, run, &[])?;
                Ok(proof.missed(d, &r, &proof.again, Eye::Strict).iter().map(|c| c.text.clone()).collect::<Vec<_>>())
            })?;
            if missed.iter().all(|m| there.contains(m)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Finds out whether the device works again once its supply was gone, if somebody
    /// can take it away.
    fn cut_supply(&self, proof: &Proof, run: &mut Run, symptoms: &mut Vec<String>) -> Result<Option<bool>, Diag> {
        let d = &self.bench.d;
        if self.feeds.is_empty() {
            return Ok(None);
        }
        for f in &self.feeds {
            run.act(&f.unplug(d, true))?;
        }
        run.wait(POWER_OFF)?;
        let mut kept = Vec::new();
        for (net, name, nominal) in rails(d) {
            let now = run.s.volts(0, net)?;
            if now > 0.25 * nominal {
                kept.push(format!("without the supply {name} stays at {}, because something else feeds it", volts(now)));
            }
        }
        for f in &self.feeds {
            run.act(&f.unplug(d, false))?;
        }
        if kept.is_empty() {
            run.knobs.begin_here();
        }
        run.wait(proof.seconds())?;
        let r = proof.run(d, run, &[])?;
        let helps = proof.missed(d, &r, &proof.again, Eye::Strict).is_empty();
        if !helps {
            symptoms.extend(kept);
        }
        Ok(Some(helps))
    }

    /// Collects what a report says besides promises.
    fn look(&self, a: &Attack, n: &NodeReport, seconds: f64, seen: &mut Seen) -> Result<(), Diag> {
        let d = &self.bench.d;
        let near = harm::nearly(d, n, seconds, a.length, a.hottest);
        seen.close |= harm::may_be_news(&near, self.own_loads()?, &self.fast.loads);
        seen.close |= !a.is_spark() && !harm::backwards(d, n).is_empty();
        for l in n.log.iter().filter(|l| l.fault) {
            if d.part_by_path(&l.part).is_some_and(|p| d.def(p).is_virtual()) {
                let text = format!("{} says: {}", l.part, l.text);
                if !seen.symptoms.contains(&text) {
                    seen.symptoms.push(text);
                }
            } else if !seen.faults.iter().any(|s| (&s.part, &s.text) == (&l.part, &l.text)) {
                seen.faults.push(l.clone());
            }
        }
        // When a supply comes, goes or does both, a pin with a capacitor passes through the
        // levels in between once each way, and that counts as a doubt although it switches.
        let moves = rails(d).any(|(net, _, nominal)| n.nets[net].min_volts < 0.9 * nominal);
        let usual = if moves { 2 } else { 0 };
        // A pin on nothing has no level.
        let connected = |p: &PinStress| d.parts[p.pin.part].pins[p.pin.pin].is_some_and(|net| d.nets[net].pins.len() > 1);
        for p in n.pins.iter().filter(|p| p.doubtful > usual && !a.moves_supply() && connected(p)) {
            match seen.doubts.iter_mut().find(|(pin, _)| *pin == p.pin) {
                Some((_, count)) => *count += p.doubtful,
                None => seen.doubts.push((p.pin, p.doubtful)),
            }
        }
        for f in n.firmware.iter().filter(|f| f.ram_bytes > f.ram_total) {
            if seen.memory.is_none_or(|m| f.ram_bytes > m.ram_bytes) {
                seen.memory = Some(*f);
            }
        }
        Ok(())
    }

    /// What is wrong with a device that does not come back.
    fn symptoms(&self, proof: &Proof, run: &mut Run, last: &SimReport) -> Result<Vec<String>, Diag> {
        let d = &self.bench.d;
        let mut out = Vec::new();
        for (net, name, nominal) in rails(d) {
            let now = run.s.volts(0, net)?;
            // Behind a diode a supply has less than its name says, and always had.
            let usual = proof.rails.iter().filter(|(n, _)| *n == net).map(|(_, r)| nominal.clamp(r.min, r.max));
            let nearest = usual.min_by(|a, b| (a - now).abs().total_cmp(&(b - now).abs())).unwrap_or(nominal);
            if (now - nearest).abs() > 0.1 * nominal {
                out.push(format!("{name} is at {} instead of {}", volts(now), volts(nearest)));
            }
        }
        for b in d.buses.iter().filter(|b| b.interface == Interface::I2c) {
            for (_, net) in &b.nets {
                let s = last.nodes[0].nets[*net];
                if s.max_volts < 0.5 {
                    out.push(format!("{} stays low", d.nets[*net].name));
                }
            }
        }
        let all = &last.nodes[0].firmware;
        for f in all {
            let whose = if all.len() > 1 { format!("the firmware of {}", d.parts[f.chip].path) } else { "the firmware".into() };
            out.push(match f.instructions {
                0 => format!("{whose} does not run"),
                _ if f.busy > 0.99 => format!("{whose} is busy all the time"),
                _ => format!("{whose} runs"),
            });
        }
        Ok(out)
    }

    /// The attack as pictures: what the nets it is about do, from its beginning on.
    pub fn record(&self, a: &Attack, nets: &[NetId]) -> Result<Vec<Wave>, Diag> {
        self.waves(a, nets, Fidelity::Fast)
    }

    fn waves(&self, a: &Attack, nets: &[NetId], fidelity: Fidelity) -> Result<Vec<Wave>, Diag> {
        let proof = self.meanwhile(a);
        let ambient_c = a.celsius().unwrap_or(proof.scenario.ambient_c);
        let (fidelity, sc) = if a.length < BRIEF {
            let seconds = if a.is_spark() { SPARK_SHOWN } else { (3.0 * a.length).max(20e-6) };
            (self.fine, Scenario { ambient_c, ..proof.quiet(seconds) })
        } else {
            // With whatever the scenario does meanwhile.
            let duration = (1.3 * a.length).max(proof.seconds());
            (fidelity, Scenario { ambient_c, duration, expects: Vec::new(), ..proof.scenario.clone() })
        };
        self.from(a.start, fidelity, |run| {
            run.begin(&self.bench.d, &sc, &RunOptions { waves: nets.to_vec(), frames_every: None, ..RunOptions::default() })?;
            run.play(run.s.now(), &self.moves(a, proof), sc.duration)?;
            Ok(run.s.finish()?.nodes.swap_remove(0).waves)
        })
    }

    /// What the attack does that no datasheet allows, from a run with fine tolerances. The
    /// run takes at least so many seconds: a device may harm itself when all is over.
    pub fn damage(&self, a: &Attack, late: f64) -> Result<(Vec<Harm>, f64), Diag> {
        let own = self.own_loads()?;
        let driven = if a.is_spark() { self.driven(a)? } else { BTreeMap::new() };
        let (worst, hung, simulated) = self.from(a.start, self.fine, |run| {
            let (found, hung) = if a.is_spark() { (self.strike(a, &driven, run)?, Vec::new()) } else { self.load(a, late, run)? };
            Ok((harm::worst(found.into_iter().filter(|o| harm::is_news(o, own))), hung, run.simulated))
        })?;
        let told = |load: Overload| {
            let same = |(o, _): &&(Overload, Hung)| (&o.subject, o.what, o.value) == (&load.subject, load.what, load.value);
            Harm { hung: hung.iter().find(same).map(|x| x.1), load }
        };
        let borne = self.borne(a, &worst)?;
        Ok((worst.into_iter().zip(borne).filter(|(_, borne)| !borne).map(|(o, _)| told(o)).collect(), simulated))
    }

    /// Which of these are over before the resistors in front of the pin have let through what its protection has been tested with: a supply
    /// that jumps takes a pin along that hangs on it with 10 kohm only some 0.1 us later.
    fn borne(&self, a: &Attack, all: &[Overload]) -> Result<Vec<bool>, Diag> {
        let d = &self.bench.d;
        let fed: Vec<Option<harm::Fed>> = all.iter().map(|o| harm::fed_by_resistors(d, o)).collect();
        let nets: BTreeSet<NetId> = fed.iter().flatten().flat_map(|f| [Some(f.net), f.against]).flatten().collect();
        if nets.is_empty() {
            return Ok(vec![false; all.len()]);
        }
        let waves = self.waves(a, &nets.into_iter().collect::<Vec<_>>(), self.fine)?;
        let of = |net: NetId| waves.iter().find(|w| w.net == net && w.pulses.is_none()).map(|w| &w.points[..]);
        let borne = |f: &harm::Fed| {
            let pin = of(f.net)?;
            let volts = match f.against {
                Some(net) => harm::above(pin, of(net)?),
                None => pin.to_vec(),
            };
            Some(f.is_borne(&volts))
        };
        Ok(fed.iter().map(|f| f.as_ref().and_then(borne).unwrap_or(false)).collect())
    }

    /// What a spark drives through the outputs of chips. The solver keeps no account of that, for it would have to in every run of a motor.
    fn driven(&self, a: &Attack) -> Result<BTreeMap<PinRef, (f64, f64)>, Diag> {
        let d = &self.bench.d;
        let own = harm::own_diodes(d);
        if own.is_empty() {
            return Ok(BTreeMap::new());
        }
        let course = |moves: &[(f64, Move)]| {
            self.from(a.start, self.fine, |run| {
                let (origin, mut course) = (run.s.now(), harm::Course::new());
                let mut left = run.play(origin, moves, 0.0)?;
                let mut at = 0.0;
                loop {
                    let mut volts = |net| if net == d.ground { Ok(0.0) } else { run.s.volts(0, net) };
                    let ends = |o: &harm::Own| Ok([volts(o.nets()[0])?, volts(o.nets()[1])?]);
                    course.push((at, own.iter().map(ends).collect::<Result<_, Diag>>()?));
                    if at >= STRIKE {
                        return Ok(course);
                    }
                    // Half of a spark is over after 35 ns.
                    at = (1.03 * at + 1e-9).min(STRIKE);
                    left = run.play(origin, left, at)?;
                }
            })
        };
        Ok(harm::driven(&own, &course(&a.moves)?, &course(&[])?))
    }

    fn strike(&self, a: &Attack, driven: &BTreeMap<PinRef, (f64, f64)>, run: &mut Run) -> Result<Vec<Overload>, Diag> {
        let Cause::Spark { net, volts, .. } = a.cause else { return Ok(Vec::new()) };
        let (d, origin) = (&self.bench.d, run.s.now());
        run.s.reset_stats()?;
        run.play(origin, &a.moves, STRIKE)?;
        let struck = |n: &NodeReport| [harm::struck(d, n, net, volts, driven), harm::beyond_knowledge(d, n)].concat();
        let mut found: Vec<Overload> = run.s.report()?.iter().flat_map(struck).collect();
        run.until(origin + AFTER_STRIKE)?;
        run.s.reset_stats()?;
        run.until(origin + STRIKE_LOOK)?;
        found.extend(run.s.report()?.iter().flat_map(|n| harm::loaded(d, n, STRIKE_LOOK - AFTER_STRIKE, a.hottest)));
        Ok(found)
    }

    /// Averages are taken second by second, so that a short overload does not hide in
    /// a long attack. When a supply comes back or a short goes away, that belongs to it.
    fn load(&self, a: &Attack, late: f64, run: &mut Run) -> Result<Loads, Diag> {
        let (d, origin) = (&self.bench.d, run.s.now());
        let proof = self.meanwhile(a);
        proof.begin(d, run, a.celsius(), &[])?;
        let all = self.moves(a, proof);
        let mut moves = &all[..];
        let (mut found, mut hung) = (Vec::new(), Vec::new());
        let (mut at, end) = (0.0, late.max(a.length + AFTERMATH));
        while at < end {
            let next = (at + harm::HEAT_SECONDS).min(end);
            moves = run.play(origin, moves, next)?;
            let seconds = if a.is_state() { harm::HEAT_SECONDS } else { next - at };
            for n in run.s.report()? {
                let loads = harm::loaded(d, &n, seconds, a.hottest);
                hung.extend(loads.iter().filter_map(|o| Some((o.clone(), harm::hung(d, &n, o.part)?))));
                found.extend(loads);
                found.extend(harm::backwards(d, &n));
            }
            run.s.reset_stats()?;
            at = next;
        }
        Ok((found, hung))
    }
}

/// How long a device is left alone after its start before it counts as being at work.
fn to_work(proof: &Proof) -> f64 {
    proof.seconds().max(SETTLED)
}

impl States {
    /// The nearest state before this moment that somebody kept, and how long before.
    fn at(&self, start: Start) -> (&Snapshot, f64) {
        if let Some((_, s)) = self.moments.iter().find(|(m, _)| *m == start) {
            return (s, 0.0);
        }
        match start {
            Start::Working(t) => (&self.working, t),
            Start::Starting(t) => (&self.cold, t),
        }
    }

    fn new(b: &Bench, feeds: &[Feed], proof: &Proof, fidelity: Fidelity, moments: &[Start]) -> Result<States, Diag> {
        let mut states = b.fresh(fidelity, |run| {
            for f in feeds {
                f.volts(0.0, f.volts, 0.0).iter().try_for_each(|(_, m)| run.act(m))?;
            }
            proof.supplies().try_for_each(|m| run.act(&m))?;
            let cold = run.s.snapshot()?;
            let seconds = to_work(proof);
            run.begin(&b.d, &proof.quiet(seconds), &RunOptions::default())?;
            let mut loads = Vec::new();
            let mut left = seconds;
            let mut pace: f64 = 0.0;
            while left > 0.0 {
                let piece = left.min(harm::HEAT_SECONDS);
                run.wait(piece)?;
                pace = pace.max(run.s.pace()?);
                let over = |n: &NodeReport| match fidelity {
                    Fidelity::Fast => harm::nearly(&b.d, n, piece, piece, None),
                    Fidelity::Exact | Fidelity::Fine => harm::loaded(&b.d, n, piece, None),
                };
                loads.extend(run.s.report()?.iter().flat_map(over));
                run.s.reset_stats()?;
                left -= piece;
            }
            // Coarse runs are the measure for all: fine ones come when attacks are already on their way.
            if fidelity == Fidelity::Fast {
                b.was_busy(pace);
            }
            Ok(States { cold, working: run.s.snapshot()?, moments: Vec::new(), loads: harm::worst(loads) })
        })?;
        states.add(b, moments)?;
        Ok(states)
    }

    /// One run through each of the two histories, stopping at every moment.
    fn add(&mut self, b: &Bench, moments: &[Start]) -> Result<(), Diag> {
        let mut starting: Vec<f64> = moments.iter().filter_map(|m| if let Start::Starting(t) = m { Some(*t) } else { None }).collect();
        let mut working: Vec<f64> = moments.iter().filter_map(|m| if let Start::Working(t) = m { Some(*t) } else { None }).collect();
        for (times, base, start) in [
            (&mut starting, self.cold.clone(), Start::Starting as fn(f64) -> Start),
            (&mut working, self.working.clone(), Start::Working as fn(f64) -> Start),
        ] {
            times.retain(|t| self.moments.iter().all(|(m, _)| *m != start(*t)));
            times.sort_by(f64::total_cmp);
            times.dedup();
            if times.is_empty() {
                continue;
            }
            let taken = b.undisturbed(&base, |run| {
                let origin = run.s.now();
                let mut out = Vec::new();
                for t in times.iter() {
                    run.until(origin + t)?;
                    out.push((start(*t), run.s.snapshot()?));
                }
                Ok(out)
            })?;
            self.moments.extend(taken);
        }
        Ok(())
    }
}

/// All loads of a run, and those of them that a part bore whose supply hung.
type Loads = (Vec<Overload>, Vec<(Overload, Hung)>);

/// A device that was switched on so long ago is at work, whatever its scenario says.
const SETTLED: f64 = 1.0;

impl Attack {
    /// What it has changed for good.
    fn stays(&self) -> &[(f64, Move)] {
        if self.lasts { &self.moves } else { &[] }
    }

    /// Ambient in which the scenario runs, where the attack is about that.
    fn celsius(&self) -> Option<f64> {
        match self.cause {
            Cause::Heat { celsius } => Some(celsius),
            _ => None,
        }
    }
}
