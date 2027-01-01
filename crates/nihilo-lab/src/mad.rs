//! A second witness for emergency stops. The search behind J020 and J021 argues from the drawing; here the machine runs,
//! with firmware in all of its controllers that does the worst it can with their pins, and somebody presses.

use crate::crew::interrupted;
use nihilo_ir::machine::{Machine, MachineAction, MachineScenario, Stop, StopId, UnitId};
use nihilo_ir::{
    Action, AttackResult, Design, Diag, Diags, ElementKind, Fidelity, NetId, NetStress, Node, Part, PartId, PinRef, Range, Severity, Unit,
    Verdict, format_si,
};
use nihilo_native::{Does, Injection, Mad, MadChip, RunOptions, Session, Snapshot, Stand};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};

/// How long the pins do the same at least: 50 periods of 25 kHz.
const PATTERN: f64 = 2e-3;
/// Pins that rest go on for as long as a net behind a resistor and a capacitor moves, by more than this from one [`PATTERN`] to the
/// next, V, but no longer than [`SETTLE`], s: five time constants of 100 ms. Both are choices of ours.
const MOVES: f64 = 1e-3;
const SETTLE: f64 = 0.5;
/// So often in that time the pins are told again what to do, or a chip that started anew would do nothing for the rest.
const PARTS: usize = 4;
/// Everything has its supply after so long, if it ever has.
const POWER_UP: f64 = 0.05;
/// A chip whose supply broke down under the last pattern gets so long to come back.
const PATIENCE: f64 = 0.02;
/// Work that is allowed at once and for each second, in the unit of [`Session::allow`]: about five minutes of a processor, and
/// as much again for a tenth of a second. Pins gone mad put a bridge across its supply, which is no reason to give up early.
pub(crate) const AT_ONCE: f64 = 2.5e10;
pub(crate) const PER_SECOND: f64 = 2.5e11;
/// At the end the pins are high and toggle for so long at a stretch, for what is charged or pumped up slowly.
const LONG: f64 = 0.05;
/// A net is beyond its limit for a moment only if that never lasts longer than this at a stretch, s, and takes no more than this
/// share of the time. That is how a rail jumps when a short on it opens. On average it is a hundredth of the voltage, which moves
/// nothing. Both are choices of ours.
const MOMENT: f64 = 20e-6;
const SHARE: f64 = 0.01;
/// Hung on a net that is beyond its limit, ohm, before that is called an error: a net that is cut off, and from which nothing draws,
/// keeps its charge for seconds. A choice of ours.
const LOAD: f64 = 1e4;
/// A gate that this resistance, ohm, brings back to where it was hangs in the air: nothing but leaks holds it, and in the machine it may
/// as well keep the charge that it had. An estimate of ours: resistors that hold gates have a tenth of it at most.
const AIR: f64 = 1e7;
/// Supplies are tried with this share more and less as well: a tenth, as that search takes it for granted.
const ENDS: f64 = 0.1;
/// The time is measured in pieces of this length, s, and a piece counts whole.
const PIECE: f64 = 2.5e-6;
/// So many patterns come first that are for all pins at once.
const TOGETHER: usize = 6;
/// So many pins are named.
const NAMED: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pattern {
    All(Does),
    /// The even ones against the odd ones.
    Apart,
    /// The pin of this number of every chip does the first, all others the second.
    Each(usize, Does, Does),
    /// The same for a single pin in the whole machine: that of a chip.
    One(usize, usize, Does, Does),
}

impl Pattern {
    /// Nothing toggles.
    fn rests(self) -> bool {
        let still = |does| !matches!(does, Does::Toggles | Does::Opposite | Does::Slow | Does::SlowOpposite);
        match self {
            Pattern::All(does) => still(does),
            Pattern::Apart => false,
            Pattern::Each(_, does, others) | Pattern::One(_, _, does, others) => still(does) && still(others),
        }
    }

    fn of(self, chip: usize, pin: usize) -> Does {
        match self {
            Pattern::All(does) => does,
            Pattern::Apart if pin % 2 == 1 => Does::Opposite,
            Pattern::Apart => Does::Toggles,
            Pattern::Each(i, does, _) if i == pin => does,
            Pattern::One(c, i, does, _) if (c, i) == (chip, pin) => does,
            Pattern::Each(_, _, others) | Pattern::One(_, _, _, others) => others,
        }
    }
}

/// Each with its least seconds; `pins`: the most that a chip has.
fn patterns(pins: usize) -> Vec<(Pattern, f64)> {
    let all = [Does::Open, Does::Pulled, Does::Low, Does::High, Does::Toggles].map(Pattern::All);
    let each = |does, others| (0..pins).map(move |i| Pattern::Each(i, does, others));
    let some = each(Does::Toggles, Does::Low).chain(each(Does::High, Does::Low)).chain(each(Does::Low, Does::High));
    let short = all.into_iter().chain([Pattern::Apart]).chain(some).map(|p| (p, PATTERN));
    // A gate behind a resistor and a capacitor follows a pin that stays, and gets half of one that toggles.
    let long = [Pattern::All(Does::High), Pattern::All(Does::Toggles), Pattern::Apart].map(|p| (p, LONG));
    short.chain(long).collect()
}

/// From the least that somebody has to do to the most, to say what is enough.
fn suspects(mad: &Mad) -> Vec<Pattern> {
    let single = |does, others| {
        let of = move |(c, chip): (usize, &MadChip)| (0..chip.pins.len()).map(move |i| Pattern::One(c, i, does, others));
        mad.chips.iter().enumerate().flat_map(of).collect::<Vec<_>>()
    };
    let singles = [single(Does::High, Does::Low), single(Does::Toggles, Does::Low), single(Does::Low, Does::High)].concat();
    [Does::Open, Does::Low].map(Pattern::All).into_iter().chain(singles).collect()
}

/// What a net went through, V.
#[derive(Clone, Copy, Debug)]
struct Extremes {
    low: f64,
    high: f64,
    /// Beyond its limit: under which pattern first, and the worst under all of them.
    beyond: Option<(Pattern, f64)>,
    /// The same for a moment only, see [`MOMENT`].
    jolt: Option<Jolt>,
}

/// The worst of all patterns: volts, seconds at a stretch, share of the time.
#[derive(Clone, Copy, Debug)]
struct Jolt {
    first: Pattern,
    volts: f64,
    longest: f64,
    share: f64,
}

/// Of two voltages the one that is further outside, V.
fn worse(range: Range, a: f64, b: f64) -> f64 {
    let excess = |v: f64| (v - range.max).max(range.min - v);
    if excess(b) > excess(a) { b } else { a }
}

fn inside(range: Range, n: &NetStress) -> bool {
    range.contains(n.min_volts) && range.contains(n.max_volts)
}

/// Nets that a resistor and a capacitor, or the gate of a transistor, hang on: what fills them may take its time.
fn slow(d: &Design) -> Vec<NetId> {
    let (mut fed, mut filled) = (BTreeSet::new(), BTreeSet::new());
    for p in &d.parts {
        for e in &p.elements {
            let (nets, nodes) = match e.kind {
                ElementKind::Resistor => (&mut fed, &e.nodes[..]),
                ElementKind::Capacitor => (&mut filled, &e.nodes[..]),
                ElementKind::Nmos | ElementKind::Pmos => (&mut filled, &e.nodes[1..2]),
                _ => continue,
            };
            nets.extend(nodes.iter().filter_map(|n| if let Node::Pin(pin) = n { p.pins[*pin] } else { None }));
        }
    }
    fed.intersection(&filled).copied().filter(|n| *n != d.ground).collect()
}

/// How long a net is beyond its limit, s.
#[derive(Clone, Copy, Debug)]
struct Watch {
    net: NetId,
    range: Range,
    all: f64,
    longest: f64,
    now: f64,
    total: f64,
}

/// The highest supplies that the scenarios know, and whatever else they set before anything happens. A stop has to hold there.
fn world(m: &Machine) -> MachineScenario {
    let mut volts: BTreeMap<(UnitId, PartId, &str), f64> = BTreeMap::new();
    let mut others: BTreeMap<(UnitId, PartId, &str), f64> = BTreeMap::new();
    for step in m.scenarios.iter().flat_map(|sc| &sc.steps) {
        let MachineAction::Unit { unit, action: Action::Set { part, stimulus, value, .. } } = &step.action else { continue };
        if m.stops.iter().any(|s| (s.unit, s.part) == (*unit, *part)) {
            continue;
        }
        let def = m.design(*unit).def(*part);
        let Some(known) = def.stimuli.iter().find(|s| s.name == *stimulus) else { continue };
        let key = (*unit, *part, stimulus.as_str());
        if known.default.unit == Unit::Volt {
            let set = m.units[*unit].set.iter().find(|s| s.part == *part && s.stimulus == *stimulus);
            let most = volts.entry(key).or_insert(set.map_or(known.default.value, |s| s.value));
            if value.abs() > most.abs() {
                *most = *value;
            }
        } else if step.at <= 0.0 {
            others.entry(key).or_insert(*value);
        }
    }
    let set = |((unit, part, stimulus), value): ((UnitId, PartId, &str), f64)| nihilo_ir::machine::MachineStep {
        at: 0.0,
        action: MachineAction::Unit { unit, action: Action::Set { part, stimulus: stimulus.into(), value, over: 0.0 } },
    };
    let first = m.scenarios.first();
    MachineScenario {
        name: "mad".into(),
        duration: 0.0,
        ambient_c: first.map_or(m.limits.ambient.mid(), |sc| sc.ambient_c),
        pose: first.map(|sc| sc.pose.clone()).unwrap_or_default(),
        places: first.map(|sc| sc.places.clone()).unwrap_or_default(),
        steps: volts.into_iter().chain(others).map(set).collect(),
        expects: Vec::new(),
        origin: None,
    }
}

/// Supplies of the bench with `share` more: those that a stimulus sets change in the scenario, the others are returned with the name of
/// their element and the voltage.
fn supplies(stand: &Stand, sc: &mut MachineScenario, share: f64) -> Vec<(PartId, String, f64)> {
    let m = &stand.whole.machine;
    let mut fixed = Vec::new();
    for (unit, u) in m.units.iter().enumerate() {
        let d = m.design(unit);
        for (part, p) in d.parts.iter().enumerate().filter(|(part, _)| d.def(*part).is_virtual()) {
            let Some(there) = stand.whole.part(unit, part) else { continue };
            for e in p.elements.iter().filter(|e| e.kind == ElementKind::Supply) {
                let Some(name) = e.bind.get("volts") else {
                    fixed.push((there, e.name.clone(), e.params["volts"] * (1.0 + share)));
                    continue;
                };
                let same = |s: &&mut nihilo_ir::machine::MachineStep| {
                    matches!(&s.action, MachineAction::Unit { unit: u, action: Action::Set { part: p, stimulus, .. } }
                        if (*u, *p, stimulus) == (unit, part, name))
                };
                let Some(known) = d.def(part).stimuli.iter().find(|s| s.name == *name) else { continue };
                let range = known.range.unwrap_or(Range { min: f64::NEG_INFINITY, max: f64::INFINITY });
                let within = |v: f64| (v * (1.0 + share)).clamp(range.min, range.max);
                if let Some(step) = sc.steps.iter_mut().find(same) {
                    if let MachineAction::Unit { action: Action::Set { value, .. }, .. } = &mut step.action {
                        *value = within(*value);
                    }
                } else {
                    let set = u.set.iter().find(|s| s.part == part && s.stimulus == *name).map_or(known.default.value, |s| s.value);
                    let action = Action::Set { part, stimulus: name.clone(), value: within(set), over: 0.0 };
                    sc.steps.push(nihilo_ir::machine::MachineStep { at: 0.0, action: MachineAction::Unit { unit, action } });
                }
            }
        }
    }
    fixed
}

/// `Fast` takes the mean of a converter's pulses, and nothing pumps with a mean. So every pulse is computed where a capacitor leads from
/// a switching pin to anything but ground or the chip itself, as the one of its high side does.
fn pulses(d: &Design) -> Fidelity {
    let lifts = |chip: &Part| {
        let own: BTreeSet<NetId> = chip.pins.iter().flatten().copied().collect();
        let switched: BTreeSet<NetId> = switched(chip).into_iter().filter_map(|pin| chip.pins[pin]).collect();
        d.parts.iter().any(|p| {
            let stores = !p.elements.is_empty() && p.elements.iter().all(|e| e.kind == ElementKind::Capacitor);
            let nets: BTreeSet<NetId> = p.pins.iter().flatten().copied().collect();
            stores && !nets.is_disjoint(&switched) && !nets.is_subset(&own) && !nets.contains(&d.ground)
        })
    };
    if d.parts.iter().any(lifts) { Fidelity::Exact } else { Fidelity::Fast }
}

/// The pins that the middle of a bridge comes out at, straight or through a resistor in the chip.
fn switched(p: &Part) -> BTreeSet<usize> {
    let mut nodes: Vec<&Node> = p.elements.iter().filter(|e| e.kind == ElementKind::Bridge).filter_map(|e| e.nodes.get(1)).collect();
    let mut next = 0;
    while let Some(&node) = nodes.get(next) {
        next += 1;
        let through = p.elements.iter().filter(|e| e.kind == ElementKind::Resistor && matches!(node, Node::Internal(_)));
        for other in through.filter(|e| e.nodes.contains(node)).flat_map(|e| &e.nodes) {
            if !nodes.contains(&other) {
                nodes.push(other);
            }
        }
    }
    nodes.into_iter().filter_map(|n| if let Node::Pin(pin) = *n { Some(pin) } else { None }).collect()
}

/// Of the chips: `alive`, `gone` and `turns` of a [`Run`].
type State = (Vec<bool>, Vec<bool>, Vec<u32>);

struct Run<'a> {
    mad: &'a Mad,
    s: Session,
    cancel: &'a AtomicBool,
    /// By chip: what `mad_turns` was, whether it went on since, and whether nobody waits for it any more.
    turns: Vec<u32>,
    alive: Vec<bool>,
    gone: Vec<bool>,
    watch: Option<Watch>,
    /// See [`slow`].
    slow: Vec<NetId>,
}

impl<'a> Run<'a> {
    /// A machine that has its supplies, with `share` more than the scenarios say, and rests.
    fn begin(stand: &Stand, mad: &'a Mad, cancel: &'a AtomicBool, duration: f64, share: f64) -> Result<Self, Diag> {
        let mut sc = world(&stand.whole.machine);
        sc.duration = duration;
        let fixed = if share == 0.0 { Vec::new() } else { supplies(stand, &mut sc, share) };
        let count = mad.chips.len();
        let s = mad.start(pulses(&stand.whole.design))?;
        let slow = slow(&stand.whole.design);
        let (alive, gone) = (vec![false; count], vec![false; count]);
        let mut run = Run { mad, s, cancel, turns: vec![0; count], alive, gone, watch: None, slow };
        run.s.allow(AT_ONCE, PER_SECOND)?;
        run.s.begin_moving(&stand.whole.design, &stand.whole.scenario(&sc)?, &RunOptions::default(), &stand.moves(&sc)?)?;
        for (part, element, volts) in fixed {
            run.s.param(None, part, &element, "volts", volts)?;
        }
        run.go(Pattern::All(Does::Open), POWER_UP)?;
        Ok(run)
    }

    /// So many seconds under this pattern.
    fn go(&mut self, pattern: Pattern, seconds: f64) -> Result<(), Diag> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(interrupted());
        }
        for (i, chip) in self.mad.chips.iter().enumerate() {
            let does: Vec<Does> = (0..chip.pins.len()).map(|pin| pattern.of(i, pin)).collect();
            self.mad.tell(&mut self.s, i, &does)?;
        }
        self.pass(seconds)?;
        for i in 0..self.turns.len() {
            let now = self.mad.turns(&mut self.s, i)?;
            self.alive[i] = now != self.turns[i];
            self.turns[i] = now;
            self.gone[i] &= !self.alive[i];
        }
        Ok(())
    }

    fn pass(&mut self, seconds: f64) -> Result<(), Diag> {
        let start = self.s.now();
        let Some(mut w) = self.watch else { return self.s.run_until(start + seconds) };
        let pieces = (seconds / PIECE).round().max(1.0) as usize;
        for i in 1..=pieces {
            self.s.reset_stats()?;
            self.s.run_until(start + seconds * i as f64 / pieces as f64)?;
            let piece = seconds / pieces as f64;
            let fine = inside(w.range, &self.s.counts()?[0].nets[w.net]);
            w.now = if fine { 0.0 } else { w.now + piece };
            w.longest = w.longest.max(w.now);
            w.all += if fine { 0.0 } else { piece };
            w.total += piece;
        }
        self.watch = Some(w);
        Ok(())
    }

    /// Whether this pattern, played again from its beginning, brings the net beyond its limit for a moment only, and for how long.
    fn brief(&mut self, from: &(Snapshot, State), p: (Pattern, f64), (net, range): (NetId, Range)) -> Result<Option<Watch>, Diag> {
        let end = (self.s.snapshot()?, self.state());
        self.back(from)?;
        self.watch = Some(Watch { net, range, all: 0.0, longest: 0.0, now: 0.0, total: 0.0 });
        let done = self.pattern(p.0, p.1);
        let watch = self.watch.take();
        done?;
        self.back(&end)?;
        // Half a piece for what adding them up loses.
        Ok(watch.filter(|w| w.longest <= MOMENT + PIECE / 2.0 && w.all <= SHARE * w.total + PIECE / 2.0))
    }

    fn state(&self) -> State {
        (self.alive.clone(), self.gone.clone(), self.turns.clone())
    }

    fn back(&mut self, to: &(Snapshot, State)) -> Result<(), Diag> {
        self.s.restore(&to.0)?;
        (self.alive, self.gone, self.turns) = to.1.clone();
        Ok(())
    }

    /// The whole of a pattern, and it counts only while all chips run that still can.
    fn pattern(&mut self, pattern: Pattern, seconds: f64) -> Result<(), Diag> {
        let step = PATTERN / PARTS as f64;
        let (mut waited, mut left) = (0.0, (seconds / step).round() as usize);
        while left > 0 {
            self.go(pattern, step)?;
            if (0..self.alive.len()).all(|i| self.alive[i] || self.gone[i]) {
                left -= 1;
                continue;
            }
            waited += step;
            if waited >= PATIENCE {
                (0..self.alive.len()).filter(|i| !self.alive[*i]).for_each(|i| self.gone[i] = true);
            }
        }
        Ok(())
    }

    /// The whole of a pattern right after the counts began anew, and if its pins rest, until the slow nets do so too. How long it
    /// was held, s, and the nets that still moved when nobody waited any longer.
    fn settled(&mut self, pattern: Pattern, seconds: f64) -> Result<(f64, Vec<NetId>), Diag> {
        let start = self.s.now();
        self.pattern(pattern, seconds)?;
        let mut held = seconds;
        if !pattern.rests() {
            return Ok((held, Vec::new()));
        }
        let mut moving = self.slow.clone();
        // Averages, which the ripple of a supply does not move: volt seconds since the start, average and change of each net.
        let sums = |run: &mut Self| -> Result<Vec<f64>, Diag> {
            let (span, nodes) = (run.s.now() - start, run.s.counts()?);
            Ok(nodes[0].nets.iter().map(|n| n.avg_volts * span).collect())
        };
        let (mut sum, mut at) = (sums(self)?, self.s.now());
        let mut average: Vec<f64> = sum.iter().map(|s| s / (at - start)).collect();
        let mut change = vec![0.0; sum.len()];
        while !moving.is_empty() && held + PATTERN <= SETTLE + PATTERN / 2.0 {
            self.pattern(pattern, PATTERN)?;
            held += PATTERN;
            let (now, then) = (sums(self)?, self.s.now());
            // One that turns back swings or starts again and again: it is not on its way to anywhere.
            moving.retain(|&n| {
                let mean = (now[n] - sum[n]) / (then - at);
                let by = mean - average[n];
                let on = by.abs() > MOVES && by * change[n] >= 0.0;
                (average[n], change[n]) = (mean, by);
                on
            });
            (sum, at) = (now, then);
        }
        Ok((held, moving))
    }

    /// All patterns, and what the nets of these cuts had meanwhile. `least`: after so many it is enough that each net was beyond
    /// its limit once and so many `chips` ran.
    fn round(&mut self, all: &[(Pattern, f64)], cuts: &[(NetId, Range)], least: usize, chips: usize) -> Result<Round, Diag> {
        let nothing = Extremes { low: f64::INFINITY, high: f64::NEG_INFINITY, beyond: None, jolt: None };
        let mut seen = vec![nothing; cuts.len()];
        let mut ran = BTreeSet::new();
        let mut everywhere: Vec<(f64, f64)> = Vec::new();
        let (mut longest, mut moving) = (0.0f64, BTreeSet::new());
        for (i, &(p, seconds)) in all.iter().enumerate() {
            if i >= least && ran.len() >= chips && seen.iter().all(|x| x.beyond.is_some()) {
                break;
            }
            let from = (self.s.snapshot()?, self.state());
            self.s.reset_stats()?;
            let (seconds, still) = self.settled(p, seconds)?;
            longest = longest.max(if p.rests() { seconds } else { 0.0 });
            moving.extend(still);
            ran.extend((0..self.alive.len()).filter(|i| self.alive[*i]));
            let nodes = self.s.counts()?;
            everywhere.resize(nodes[0].nets.len(), (f64::INFINITY, f64::NEG_INFINITY));
            for ((low, high), n) in everywhere.iter_mut().zip(&nodes[0].nets) {
                (*low, *high) = (low.min(n.min_volts), high.max(n.max_volts));
            }
            for ((net, range), seen) in cuts.iter().zip(&mut seen) {
                let now = &nodes[0].nets[*net];
                (seen.low, seen.high) = (seen.low.min(now.min_volts), seen.high.max(now.max_volts));
                if inside(*range, now) {
                    continue;
                }
                // With the average beyond the limit nobody has to look closer, nor if the net is known to be alive.
                let known = seen.beyond.is_some() || !range.contains(now.avg_volts);
                let brief = if known { None } else { self.brief(&from, (p, seconds), (*net, *range))? };
                let worst = worse(*range, now.max_volts, now.min_volts);
                if let Some(w) = brief {
                    let j = seen.jolt.get_or_insert(Jolt { first: p, volts: worst, longest: 0.0, share: 0.0 });
                    *j = Jolt {
                        first: j.first,
                        volts: worse(*range, j.volts, worst),
                        longest: j.longest.max(w.longest),
                        share: j.share.max(w.all / w.total),
                    };
                } else {
                    let first = seen.beyond.get_or_insert((p, worst));
                    first.1 = worse(*range, first.1, worst);
                }
            }
        }
        Ok(Round { nets: seen, all: everywhere, ran, longest, moving })
    }

    /// The least that brings this net beyond its limit, tried one by one from the same moment.
    fn enough(&mut self, rest: &(Snapshot, State), suspects: &[Pattern], cut: (NetId, Range)) -> Result<Option<Pattern>, Diag> {
        for &p in suspects {
            self.back(rest)?;
            if self.round(&[(p, PATTERN)], &[cut], 1, 0)?.nets[0].beyond.is_some() {
                return Ok(Some(p));
            }
        }
        Ok(None)
    }
}

struct Round {
    nets: Vec<Extremes>,
    /// Of every net of the machine, lowest and highest.
    all: Vec<(f64, f64)>,
    /// Chips whose firmware ran at the end of some pattern.
    ran: BTreeSet<usize>,
    /// The longest time that pins at rest were held, s, and the nets that still moved at the end of [`SETTLE`].
    longest: f64,
    moving: BTreeSet<NetId>,
}

/// Of the attack.
pub fn name(stop: &Stop) -> String {
    format!("mad {}", stop.name)
}

/// Presses one stop of a machine that has gone mad.
pub fn press(stand: &Stand, mad: &Result<Mad, Diags>, stop: StopId, cancel: &AtomicBool) -> Result<(AttackResult, f64), Diag> {
    let m = &stand.whole.machine;
    let name = name(&m.stops[stop]);
    let mut out = AttackResult {
        category: "mad".into(),
        verdict: Verdict::Unharmed,
        tolerated: Verdict::Recovered,
        judged_by: None,
        also_in: Vec::new(),
        words: Vec::new(),
        findings: Vec::new(),
        reproduce: format!("nihilo redteam '{name}'"),
        waves: Vec::new(),
        at: 0.0,
        name,
    };
    let mut seconds = 0.0;
    let made = mad.as_ref().map_err(|why| why.0.first().cloned().unwrap_or_else(|| Diag::error("R007", "its firmware does not build")));
    match made.and_then(|mad| pressed(stand, mad, stop, cancel, &mut out.at, &mut seconds)) {
        Ok(found) => out.findings = found,
        Err(e) if e.code == "T011" => return Err(e),
        Err(e) => {
            out.verdict = Verdict::Unknown;
            out.findings.push(Diag::error("R007", e.message));
        }
    }
    if out.findings.iter().any(|f| f.code == "J025" && f.is_error()) {
        out.verdict = Verdict::Damaged;
    } else if out.findings.iter().any(|f| f.code == "J025" && f.severity == Severity::Warning) {
        out.verdict = Verdict::Recovered;
    }
    Ok((out, seconds))
}

fn pressed(stand: &Stand, mad: &Mad, stop: StopId, cancel: &AtomicBool, at: &mut f64, seconds: &mut f64) -> Result<Vec<Diag>, Diag> {
    let m = &stand.whole.machine;
    let halt = &m.stops[stop];
    let all = patterns(mad.chips.iter().map(|c| c.pins.len()).max().unwrap_or(0));
    let count = mad.chips.len();
    // Longer than it can last.
    let duration = POWER_UP + halt.within + 2.0 * all.iter().map(|(_, seconds)| seconds + SETTLE + PATIENCE).sum::<f64>();
    let mut run = Run::begin(stand, mad, cancel, duration, 0.0)?;
    let cuts: Vec<(NetId, Range)> = halt.cuts.iter().map(|c| (stand.whole.net(c.unit, c.net), c.range)).collect();
    // That there was something to cut, and then the pins have moved in every way together.
    let before = run.round(&all, &cuts, TOGETHER, count)?;
    let button = stand.whole.part(halt.unit, halt.part);
    let button = button.ok_or_else(|| Diag::error("S022", format!("the button of `{}` is not in the machine", halt.name)))?;
    let held = (run.s.snapshot()?, run.state());
    *at = run.s.now();
    run.s.stimulus(None, button, "pressed", 1.0, 0.0)?;
    // Low pins let everything run empty, so that whatever comes later comes from what they do then.
    run.go(Pattern::All(Does::Low), halt.within)?;
    let rest = (run.s.snapshot()?, run.state());
    let since = run.s.now();
    let after = run.round(&all, &cuts, all.len(), count)?;
    *seconds = run.s.now();
    let tried = format!("for {:.0} ms in {} patterns", (*seconds - since) * 1e3, all.len());
    // Wired pins that this firmware cannot reach.
    let of = |c: &MadChip| c.others.iter().map(|pin| stand.whole.design.pin_path(PinRef { part: c.part, pin: *pin })).collect::<Vec<_>>();
    let untouched = mad.chips.iter().flat_map(of).collect::<Vec<_>>();
    let chance = if after.nets.iter().all(|n| n.beyond.is_some()) { None } else { by_chance(stand, &mut run, &rest, halt.within, &cuts)? };
    // Once more, with a load on every net that was beyond its limit.
    let doubtful: Vec<(NetId, Range)> = cuts.iter().zip(&after.nets).filter(|(_, n)| n.beyond.is_some()).map(|(c, _)| *c).collect();
    let mut fed = BTreeSet::new();
    let mut loaded = None;
    if !doubtful.is_empty() {
        run.back(&held)?;
        for (net, _) in &doubtful {
            run.s.inject(None, *net, Injection::Source { volts: 0.0, ohms: LOAD })?;
        }
        run.s.stimulus(None, button, "pressed", 1.0, 0.0)?;
        run.go(Pattern::All(Does::Low), halt.within)?;
        let rest = (run.s.snapshot()?, run.state());
        let nets = run.round(&all, &doubtful, 0, 0)?.nets;
        fed.extend(doubtful.iter().zip(&nets).filter(|(_, n)| n.beyond.is_some()).map(|((net, _), _)| *net));
        loaded = Some(rest);
    }
    // What is beyond its limit only for leaks have charged a gate in the air, and not if it is held where it was, low or high.
    let mut charged: BTreeSet<NetId> = BTreeSet::new();
    let hang = if doubtful.is_empty() { Hanging::new() } else { hanging(stand, &mut run, &rest, &before.all)? };
    for high in [false, true].into_iter().filter(|_| !hang.is_empty()) {
        run.back(&rest)?;
        for (net, (least, most)) in &hang {
            run.s.inject(None, *net, Injection::Source { volts: if high { *most } else { *least }, ohms: AIR })?;
        }
        let nets = run.round(&all, &doubtful, 0, 0)?.nets;
        charged.extend(doubtful.iter().zip(&nets).filter(|(_, n)| n.beyond.is_none()).map(|((net, _), _)| *net));
    }
    let names = gates(&stand.whole.design);
    let hung: BTreeSet<&str> = hang.keys().flat_map(|net| &names[net]).copied().collect();
    let hung: Vec<String> = hung.into_iter().map(String::from).collect();
    // Nobody presses any more: first the pins rest, then they move all together.
    run.back(&rest)?;
    run.s.stimulus(None, button, "pressed", 0.0, 0.0)?;
    let itself = run.round(&[(Pattern::All(Does::Low), halt.within.max(LONG))], &cuts, 1, 0)?;
    let moved = run.round(&all[..TOGETHER], &cuts, 0, 0)?;
    let ends = if after.nets.iter().all(|n| n.beyond.is_some()) {
        vec![None; cuts.len()]
    } else {
        at_the_ends(|share| Run::begin(stand, mad, cancel, duration, share), &all, button, halt.within, &cuts)?
    };
    let holds: Vec<bool> = after.nets.iter().map(|n| n.beyond.is_none()).collect();
    let air = in_the_air(stand, &mut run, &rest, halt.within, &cuts, &holds, &before.all)?;
    let let_go = |i: usize| match (itself.nets[i].beyond, moved.nets[i].beyond) {
        (Some(_), _) => LetGo::Itself,
        (None, Some(_)) => LetGo::Firmware,
        (None, None) => LetGo::Off,
    };
    let moving: Vec<String> = after.moving.iter().map(|n| stand.whole.design.nets[*n].name.clone()).collect();
    // From a machine whose pins rested until somebody pressed: what the patterns before the press did is no part of the reason, such
    // as a supply that a short has sent to rest. `true`: with the loads.
    let mut fresh: BTreeMap<bool, (Run, (Snapshot, State))> = BTreeMap::new();
    for strong in after.nets.iter().zip(&cuts).filter(|(n, _)| n.beyond.is_some()).map(|(_, c)| fed.contains(&c.0)) {
        if fresh.contains_key(&strong) {
            continue;
        }
        let mut run = Run::begin(stand, mad, cancel, duration, 0.0)?;
        for (net, _) in doubtful.iter().filter(|_| strong) {
            run.s.inject(None, *net, Injection::Source { volts: 0.0, ohms: LOAD })?;
        }
        run.s.stimulus(None, button, "pressed", 1.0, 0.0)?;
        run.go(Pattern::All(Does::Low), halt.within)?;
        let rest = (run.s.snapshot()?, run.state());
        fresh.insert(strong, (run, rest));
    }
    let mut found = Vec::new();
    for (i, cut) in halt.cuts.iter().enumerate() {
        let (net, seen) = (m.net_name(cut.unit, cut.net), &after.nets[i]);
        let mut data = json!({ "net": net, "stop": halt.name, "low": seen.low, "high": seen.high, "before": [before.nets[i].low, before.nets[i].high], "let_go": let_go(i).word(), "untouched": untouched, "held": after.longest, "moving": moving });
        let finding = if let Some((_, worst)) = seen.beyond.filter(|_| charged.contains(&cuts[i].0)) {
            floats(&halt.name, &net, cut.range, worst, &hung)
        } else if let Some((first, worst)) = seen.beyond {
            let strong = fed.contains(&cuts[i].0);
            let rest = loaded.as_ref().filter(|_| strong).unwrap_or(&rest);
            let suspects = suspects(mad);
            let alone = match fresh.get_mut(&strong) {
                Some((run, rest)) => run.enough(rest, &suspects, cuts[i])?,
                None => None,
            };
            let least = match alone {
                Some(p) => Some((p, "")),
                None => run.enough(rest, &suspects, cuts[i])?.map(|p| (p, ", after all that the pins did before the press")),
            };
            let when = match least {
                Some((least @ Pattern::All(_), _)) if strong && falls(&mut run, rest, cuts[i])? => {
                    format!("with {} it falls: capacitors empty more slowly than `within` allows", said(stand, mad, least))
                }
                Some((least, before)) => format!("it takes {}{before}", said(stand, mad, least)),
                None => format!("seen first with {} after the patterns before that", said(stand, mad, first)),
            };
            if strong { alive(&halt.name, &net, cut.range, worst, &when) } else { weak(&halt.name, &net, cut.range, worst, &when) }
        } else if let Some((parts, v)) = chance.as_ref().and_then(|(parts, volts)| Some((parts, volts[i]?))) {
            pieces(&halt.name, &net, cut.range, v, parts)
        } else if let Some((share, first, v)) = ends[i] {
            let more = if share > 0.0 { "more" } else { "less" };
            let when = format!("with {:.0} % {more} from every supply, seen first with {}", share.abs() * 100.0, said(stand, mad, first));
            alive(&halt.name, &net, cut.range, v, &when)
        } else if let Some((parts, v)) = air.as_ref().and_then(|(parts, volts)| Some((parts, volts[i]?))) {
            floats(&halt.name, &net, cut.range, v, parts)
        } else if let Some(j) = seen.jolt {
            jumps(&halt.name, &net, cut.range, &j, &said(stand, mad, j.first))
        } else {
            let (low, high) = (before.nets[i].low, before.nets[i].high);
            let alive_before = !cut.range.contains(low) || !cut.range.contains(high);
            let ran = (before.ran.union(&after.ran).count(), count);
            dead(&halt.name, &net, seen, alive_before, &whose(ran, &tried, after.longest, &moving), let_go(i))
        };
        if let Some(j) = seen.jolt {
            data["jolt"] = json!({ "volts": j.volts, "longest": j.longest, "share": j.share });
        }
        found.push(finding.at_opt(halt.origin.as_ref()).about(net).data(data));
    }
    Ok(found)
}

/// Whether a net comes closer to its limit while all pins rest.
fn falls(run: &mut Run, rest: &(Snapshot, State), (net, range): (NetId, Range)) -> Result<bool, Diag> {
    let mut then = [0.0; 2];
    run.back(rest)?;
    for v in &mut then {
        run.go(Pattern::All(Does::Low), LONG)?;
        *v = run.s.volts(0, net)?;
    }
    // By more than what a solver leaves open.
    Ok(!range.contains(then[0]) && worse(range, then[0], then[1]) == then[0] && (then[0] - then[1]).abs() > 1e-3 * then[0].abs())
}

/// The same with more and with less from all supplies, and with a load on each net: the share, the pattern and the voltage of those that
/// are beyond their limits then.
type End = (f64, Pattern, f64);

fn at_the_ends<'a>(
    begin: impl Fn(f64) -> Result<Run<'a>, Diag> + Sync,
    all: &[(Pattern, f64)],
    button: PartId,
    within: f64,
    cuts: &[(NetId, Range)],
) -> Result<Vec<Option<End>>, Diag> {
    let end = |share: f64| -> Result<Vec<Option<End>>, Diag> {
        let mut run = begin(share)?;
        for (net, _) in cuts {
            run.s.inject(None, *net, Injection::Source { volts: 0.0, ohms: LOAD })?;
        }
        run.s.stimulus(None, button, "pressed", 1.0, 0.0)?;
        run.go(Pattern::All(Does::Low), within)?;
        Ok(run.round(all, cuts, 0, 0)?.nets.iter().map(|n| n.beyond.map(|(p, v)| (share, p, v))).collect())
    };
    let (more, less) = std::thread::scope(|threads| {
        let less = threads.spawn(|| end(-ENDS));
        (end(ENDS), less.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
    });
    Ok(more?.into_iter().zip(less?).map(|(more, less)| more.or(less)).collect())
}

/// What transistors do whose gates rest where some pieces of their type conduct and others do not, as their packages say (S002): those
/// that do are put into the machine. Their paths, and the voltage of each net that is beyond its limit then.
type Chance = (Vec<String>, Vec<Option<f64>>);

fn by_chance(stand: &Stand, run: &mut Run, rest: &(Snapshot, State), within: f64, cuts: &[(NetId, Range)]) -> Result<Option<Chance>, Diag> {
    run.back(rest)?;
    // Long enough for a model to see that a gate rests.
    run.go(Pattern::All(Does::Low), LONG)?;
    run.go(Pattern::All(Does::Open), LONG)?;
    let d = &stand.whole.design;
    let mut least: BTreeMap<PartId, f64> = BTreeMap::new();
    for line in run.s.report()?.iter().flat_map(|n| &n.log).filter(|line| line.fault) {
        if let (Some(v), Some(part)) = (least_threshold(&line.text), d.part_by_path(&line.part)) {
            least.insert(part, v);
        }
    }
    // A gate that [`AIR`] draws away from there hangs in the air, and what it keeps is chance of another kind: see `in_the_air`.
    let gates = |part: PartId| {
        let p = &d.parts[part];
        let of = p.elements.iter().filter(|e| matches!(e.kind, ElementKind::Nmos | ElementKind::Pmos));
        of.filter_map(|e| if let Some(Node::Pin(pin)) = e.nodes.get(1) { p.pins[*pin] } else { None }).collect::<BTreeSet<_>>()
    };
    let resting: Vec<f64> = (0..d.nets.len()).map(|net| run.s.volts(0, net)).collect::<Result<_, _>>()?;
    let mut held = BTreeMap::new();
    for (part, v) in least {
        run.back(rest)?;
        let gates = gates(part);
        for net in &gates {
            run.s.inject(None, *net, Injection::Source { volts: 0.0, ohms: AIR })?;
        }
        run.go(Pattern::All(Does::Low), LONG)?;
        run.go(Pattern::All(Does::Open), LONG)?;
        for net in gates {
            if run.s.volts(0, net)?.abs() > resting[net].abs() / 2.0 {
                held.insert(part, v);
            }
        }
    }
    let least = held;
    if least.is_empty() {
        return Ok(None);
    }
    let mut volts = vec![None; cuts.len()];
    for does in [Does::Low, Does::Open] {
        run.back(rest)?;
        for (&part, &v) in &least {
            for e in d.parts[part].elements.iter().filter(|e| e.params.get("vto").is_some_and(|now| *now > v)) {
                run.s.param(None, part, &e.name, "vto", v)?;
            }
        }
        run.go(Pattern::All(does), within.max(LONG))?;
        for (seen, &(net, range)) in volts.iter_mut().zip(cuts) {
            let v = run.s.volts(0, net)?;
            if !range.contains(v) {
                *seen = Some(seen.map_or(v, |before| worse(range, before, v)));
            }
        }
    }
    let parts = least.keys().map(|part| d.parts[*part].path.clone()).collect();
    Ok(volts.iter().any(Option::is_some).then_some((parts, volts)))
}

/// What transistors do whose gates nothing holds after the press: each gate is drawn to the lowest or the highest voltage that it had
/// before, by no more than [`AIR`]. Asked of the nets that hold without it. Those that suffice alone, else all that were drawn.
fn in_the_air(
    stand: &Stand,
    run: &mut Run,
    rest: &(Snapshot, State),
    within: f64,
    cuts: &[(NetId, Range)],
    holds: &[bool],
    before: &[(f64, f64)],
) -> Result<Option<Chance>, Diag> {
    let gates = gates(&stand.whole.design);
    let mut drawn = |which: &[NetId], high: bool| -> Result<Vec<Option<f64>>, Diag> {
        run.back(rest)?;
        for net in which {
            let volts = if high { before[*net].1 } else { before[*net].0 };
            run.s.inject(None, *net, Injection::Source { volts, ohms: AIR })?;
        }
        run.go(Pattern::All(Does::Open), within.max(LONG))?;
        let judged = cuts.iter().zip(holds);
        judged.map(|((net, range), holds)| Ok(Some(run.s.volts(0, *net)?).filter(|v| *holds && !range.contains(*v)))).collect()
    };
    let every: Vec<NetId> = gates.keys().copied().collect();
    for high in [true, false] {
        let volts = if every.is_empty() { Vec::new() } else { drawn(&every, high)? };
        if volts.iter().all(Option::is_none) {
            continue;
        }
        let mut alone: BTreeSet<&str> = BTreeSet::new();
        for (net, parts) in &gates {
            if drawn(&[*net], high)?.iter().any(Option::is_some) {
                alone.extend(parts);
            }
        }
        if alone.is_empty() {
            alone.extend(gates.values().flatten());
        }
        return Ok(Some((alone.into_iter().map(String::from).collect(), volts)));
    }
    Ok(None)
}

/// Nets with gates, and the transistors that these belong to.
fn gates(d: &Design) -> BTreeMap<NetId, BTreeSet<&str>> {
    let mut gates: BTreeMap<NetId, BTreeSet<&str>> = BTreeMap::new();
    for p in &d.parts {
        for e in p.elements.iter().filter(|e| matches!(e.kind, ElementKind::Nmos | ElementKind::Pmos)) {
            if let Some(Node::Pin(pin)) = e.nodes.get(1)
                && let Some(net) = p.pins[*pin]
                && net != d.ground
            {
                gates.entry(net).or_default().insert(&p.path);
            }
        }
    }
    gates
}

/// Gates that nothing holds after the press but leaks, while all pins are low: their nets, with the lowest and the highest voltage
/// that they had before.
type Hanging = BTreeMap<NetId, (f64, f64)>;

fn hanging(stand: &Stand, run: &mut Run, rest: &(Snapshot, State), before: &[(f64, f64)]) -> Result<Hanging, Diag> {
    let nets: Vec<NetId> = gates(&stand.whole.design).into_keys().collect();
    let mut drawn = |high: bool| -> Result<Vec<f64>, Diag> {
        run.back(rest)?;
        for net in &nets {
            let volts = if high { before[*net].1 } else { before[*net].0 };
            run.s.inject(None, *net, Injection::Source { volts, ohms: AIR })?;
        }
        run.go(Pattern::All(Does::Low), LONG)?;
        nets.iter().map(|net| run.s.volts(0, *net)).collect()
    };
    let (low, high) = (drawn(false)?, drawn(true)?);
    let follows = |(i, net): (usize, &NetId)| {
        let span = before[*net].1 - before[*net].0;
        (span > 0.0 && high[i] - low[i] > span / 2.0).then_some((*net, before[*net]))
    };
    Ok(nets.iter().enumerate().filter_map(follows).collect())
}

/// From what the package of a transistor says: "the gate rests at -0.67 V: the threshold is anywhere from -0.50 V to -1.30 V, ..".
fn least_threshold(text: &str) -> Option<f64> {
    let (_, range) = text.strip_prefix("the gate rests at ")?.split_once(" from ")?;
    range.split_whitespace().next()?.parse::<f64>().ok().map(f64::abs)
}

fn volts(v: f64) -> String {
    format_si(format!("{:.3e}", (v * 1e3).round() / 1e3).parse().unwrap_or(v) + 0.0, Unit::Volt)
}

fn limit(range: Range, v: f64) -> String {
    volts(if v > range.max { range.max } else { range.min })
}

fn alive(stop: &str, net: &str, range: Range, v: f64, when: &str) -> Diag {
    let text = format!("{net} still gets {} after `{stop}`, and {} is the limit; {when}", volts(v), limit(range, v));
    let help = "no firmware may bring back what a stop takes: put its contact into the supply itself, or between the gate of the switch and \
                all that moves it, with a resistor that turns it off; a pin that toggles lifts what a capacitor and a diode join it with, and \
                one that only listens can push as well";
    Diag::error("J025", text).help(help)
}

/// Beyond its limit only as long as nothing draws from it.
fn weak(stop: &str, net: &str, range: Range, v: f64, when: &str) -> Diag {
    let load = format_si(LOAD, Unit::Ohm);
    let text = format!(
        "{net} still has {} after `{stop}`, and {} is the limit, but not with {load} to ground on it; {when}",
        volts(v),
        limit(range, v)
    );
    let help = "either it keeps its charge because nothing draws from it, or what feeds it is that weak: a resistor to ground beside the \
                net settles both";
    Diag::warning("J025", text).help(help)
}

fn jumps(stop: &str, net: &str, range: Range, j: &Jolt, when: &str) -> Diag {
    let text = format!(
        "{net} jumps to {} for a moment after `{stop}`, and {} is the limit: at most {} at a stretch and {} % of the time; seen first \
         with {when}",
        volts(j.volts),
        limit(range, j.volts),
        format_si(j.longest, Unit::Second),
        format!("{:.1e}", j.share * 100.0).parse::<f64>().unwrap_or(j.share * 100.0)
    );
    let help = "up to 20 us and 1 % are only a warning, by an estimate of ours and no standard; a capacitor between gate and source of the switch, or a smaller resistor there, keeps it off when \
                its supply jumps";
    Diag::warning("J025", text).help(help)
}

fn some(parts: &[String]) -> String {
    let more = parts.len().saturating_sub(NAMED);
    let names = parts[..parts.len() - more].join(", ");
    if more > 0 { format!("{names} and {more} more") } else { names }
}

fn floats(stop: &str, net: &str, range: Range, v: f64, parts: &[String]) -> Diag {
    let text = format!(
        "{net} still gets {} after `{stop}`, and {} is the limit, if the gate of {} keeps the charge that it had, or leaks give it one: nothing holds it",
        volts(v),
        limit(range, v),
        some(parts)
    );
    let help = "how long a gate in the air keeps its charge depends on dirt and weather: a resistor of 100 kohm or less between gate and \
                source turns the transistor off";
    Diag::warning("J025", text).help(help)
}

fn pieces(stop: &str, net: &str, range: Range, v: f64, parts: &[String]) -> Diag {
    let names = some(parts);
    let text = format!(
        "{net} still gets {} after `{stop}`, and {} is the limit, if the board has pieces of {names} with the lowest threshold of their datasheet",
        volts(v),
        limit(range, v)
    );
    let help = "the gate rests where one piece conducts and another does not: bring it closer to its source, with a smaller resistor or \
                without the diode in the line";
    Diag::error("J025", text).help(help)
}

/// What brings a net back once nobody presses any more.
#[derive(Clone, Copy, Debug, PartialEq)]
enum LetGo {
    Itself,
    Firmware,
    Off,
}

impl LetGo {
    fn word(self) -> &'static str {
        match self {
            LetGo::Itself => "comes back by itself",
            LetGo::Firmware => "comes back if firmware wants it",
            LetGo::Off => "stays off",
        }
    }
}

/// What was tried: for how long and in how many patterns the pins moved after the press. `ran`: so many controllers of so many ran at
/// all; `longest` and `moving`: see [`Round`].
fn whose(ran: (usize, usize), tried: &str, longest: f64, moving: &[String]) -> String {
    let pins = match ran {
        (_, 0) => return "in a machine without firmware".into(),
        (n, all) if n == all => "the pins of all controllers".to_string(),
        (n, all) => format!("the pins of {n} of {all} controllers, for the others never ran,"),
    };
    let time = |s: f64| format_si(format!("{s:.3e}").parse().unwrap_or(s), Unit::Second);
    let least = time(PATTERN);
    let held = if longest > PATTERN * 1.5 { format!("{least} to {}", time(longest)) } else { least };
    let still = if moving.is_empty() { String::new() } else { format!(", when {} still moved after {}", some(moving), time(longest)) };
    format!("tried with {pins} gone mad {tried}, those at rest held for {held}{still}")
}

fn dead(stop: &str, net: &str, seen: &Extremes, alive_before: bool, whose: &str, let_go: LetGo) -> Diag {
    let more = match alive_before {
        true => format!("; once the button is let go of, it {}", let_go.word()),
        false => "; it was within that before, too, so this shows nothing".into(),
    };
    let most = if seen.high.abs() >= seen.low.abs() { seen.high } else { seen.low };
    let back = match let_go {
        LetGo::Off => "",
        _ if !alive_before => "",
        LetGo::Itself => "the button has to lock, or the machine starts when it is let go of; ",
        LetGo::Firmware => "the button has to lock, or firmware has to wait for a new command after it; ",
    };
    let help = format!(
        "{back}other combinations of pins were not tried, and only what `cuts` names was looked at: no other supply, and not what falls or \
         runs on when this one is off"
    );
    Diag::note("J025", format!("after `{stop}` {net} has at most {}, {whose}{more}", volts(most))).help(help)
}

/// What a pin does, in a sentence.
pub(crate) fn word(does: Does) -> &'static str {
    match does {
        Does::Open => "open",
        Does::Pulled => "pulled up",
        Does::Low => "low",
        Does::High => "high",
        Does::Toggles | Does::Opposite => "at 25 kHz",
        Does::Slow | Does::SlowOpposite => "at 1 kHz",
    }
}

/// "b/mcu.PC1 at 25 kHz with all other pins low"
fn said(stand: &Stand, mad: &Mad, pattern: Pattern) -> String {
    let path = |chip: &MadChip, i: usize| Some(stand.whole.design.pin_path(PinRef { part: chip.part, pin: *chip.pins.get(i)? }));
    match pattern {
        _ if mad.chips.is_empty() => "no firmware at all".into(),
        Pattern::All(Does::Open) => "nothing but pins that are open".into(),
        Pattern::All(does) => format!("all pins {}", word(does)),
        Pattern::Apart => "all pins at 25 kHz, every other one against the rest".into(),
        Pattern::One(chip, i, does, others) => {
            let pin = path(&mad.chips[chip], i).unwrap_or_default();
            format!("{pin} {} with all other pins {}", word(does), word(others))
        }
        Pattern::Each(i, does, others) => {
            let pins: Vec<String> = mad.chips.iter().filter_map(|c| path(c, i)).collect();
            let more = pins.len().saturating_sub(NAMED);
            let names = pins[..pins.len() - more].join(", ");
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            format!("{names}{more} {} with all other pins {}", word(does), word(others))
        }
    }
}
