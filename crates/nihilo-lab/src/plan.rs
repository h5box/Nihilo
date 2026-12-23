//! The production test: what it does, and which mistakes it finds. "Production
//! test" in docs/ARCHITECTURE.md says how the numbers in it come about.

pub mod bench;
mod choose;
mod draft;
pub mod faults;
mod limits;
mod probes;
pub mod spread;
mod station;
mod story;
mod text;
mod wires;
mod words;

use crate::Watch;
use bench::{Bench, Reading, Room, Stand};
use draft::{Candidate, candidates};
use nihilo_ir::*;
use nihilo_lang::Project;
use nihilo_native::Firmware;
use std::collections::BTreeMap;

pub use limits::passes;

/// Works out the test of a finished board.
pub fn test_plan(p: &Project, d: &Design, l: &Layout, f: Option<&Firmware>, w: &mut Watch) -> Result<TestPlan, Diags> {
    w.say("test plan: contacts and good boards");
    let mut notes = Vec::new();
    let wires = wires::wires(d, l, f, &mut notes);
    let good = Stand::new(p, d, wires.serial, f)?;
    let relay = wires::relay(p, d, f, wires.serial)?;
    let mut all = candidates(d, &good, &wires, f, relay, &mut notes)?;
    let ranges = good_ranges(&good, &mut all, &mut notes, w)?;
    let budget = choose::BUDGET - station::time::LOAD - station::time::UNLOAD;
    let faults = faults::faults(d, l);
    let shop = Shop { p, f, serial: wires.serial, all: &all, ranges: &ranges, cases: cases(d, &faults) };
    let quick = all.iter().position(Candidate::is_act).unwrap_or(all.len());
    let mut bad = vec![Vec::new(); shop.cases.len()];
    shop.test(quick, |_| true, &mut bad, w)?;
    let (steps, finds) = verdicts(&all[..quick], &ranges, &bad, &shop.cases, faults.len());
    let first = choose::choose(&all[..quick], &finds, budget);
    // Only what they do not find is worth the longer steps.
    let left = |case: usize| !first.steps.iter().any(|s| bad[case].get(*s).is_some_and(|r| !passes(&steps[*s], r)));
    let slow: Vec<bool> = (0..shop.cases.len()).map(left).collect();
    shop.test(all.len(), |case| slow[case], &mut bad, w)?;
    let (steps, finds) = verdicts(&all, &ranges, &bad, &shop.cases, faults.len());
    let choice = choose::choose(&all, &finds, budget);
    for (step, only) in &choice.dropped {
        let text = format!("no time for `{}`, which would find {only} more faults", all[*step].step.name);
        notes.push(Diag::note("Q006", text));
    }
    let seconds = station::time::LOAD + station::time::UNLOAD + choice.steps.iter().map(|s| all[*s].seconds).sum::<f64>();
    let steps = joined(&all, &steps, &choice.steps);
    let used = nets_of(&steps, &wires);
    let probes = probes::probes(d, l, &used);
    Ok(TestPlan { probes, serial: wires.serial, steps, seconds, notes })
}

/// Runs the plan against boards with one fault each.
pub fn coverage(p: &Project, d: &Design, l: &Layout, plan: &TestPlan, f: Option<&Firmware>, w: &mut Watch) -> Result<Coverage, Diags> {
    let good = Stand::new(p, d, plan.serial, f)?;
    if let Some((step, r)) = first_failure(&good, plan)? {
        let text = format!("a good board fails at `{}`: {}", plan.steps[step].name, r.show(&plan.steps[step].action));
        return Err(Diag::error("Q007", text).into());
    }
    let faults = faults::faults(d, l);
    let cases = cases(d, &faults);
    let same = faults::wiring(d);
    let done = w.each(
        &cases,
        |c| {
            if faults::wiring(&c.design) == same {
                return Ok(None);
            }
            Stand::new(p, &c.design, plan.serial, f).map_err(first).and_then(|s| first_failure(&s, plan))
        },
        |n, _| (n % 10 == 0).then(|| format!("test plan: {n} of {} faulty boards", cases.len())),
    )?;
    let mut all =
        Coverage { faults: faults.iter().map(|f| (*f, None)).collect(), reasons: vec![String::new(); faults.len()], harmless: Vec::new() };
    for (case, r) in cases.iter().zip(done) {
        for fault in &case.faults {
            match &r {
                Ok(Some((step, r))) => {
                    all.faults[*fault].1 = Some(*step);
                    all.reasons[*fault] = r.show(&plan.steps[*step].action);
                }
                Ok(None) => all.reasons[*fault] = "passes".into(),
                Err(e) => all.reasons[*fault] = format!("could not be simulated: {}", e.message),
            }
        }
    }
    all.harmless = (0..faults.len()).filter(|i| !faults::matters(d, faults[*i])).collect();
    Ok(all)
}

/// Good boards on which an operator tries everything.
const FEW: usize = 8;

fn first(d: Diags) -> Diag {
    d.0.into_iter().next().unwrap_or_else(|| Diag::error("S020", "the simulator gives no reason"))
}

/// The first step that a board fails, and what it reads there.
fn first_failure(stand: &Stand, plan: &TestPlan) -> Result<Option<(usize, Reading)>, Diag> {
    let mut b = Bench::new(stand, &stand.design, Room::USUAL)?;
    for (i, step) in plan.steps.iter().enumerate() {
        let r = b.step(&step.action);
        if !passes(&step.action, &r) {
            return Ok(Some((i, r)));
        }
    }
    Ok(None)
}

/// One circuit that some faults make of the good one.
struct Case {
    design: Design,
    /// Numbers of the faults.
    faults: Vec<usize>,
}

/// Each damaged circuit once, however many faults lead to it.
fn cases(d: &Design, faults: &[Fault]) -> Vec<Case> {
    let mut known: BTreeMap<Vec<Vec<PinRef>>, usize> = BTreeMap::new();
    let mut cases: Vec<Case> = Vec::new();
    for (i, fault) in faults.iter().enumerate() {
        let design = faults::damaged(d, *fault);
        let at = *known.entry(faults::wiring(&design)).or_insert(cases.len());
        if at == cases.len() {
            cases.push(Case { design, faults: Vec::new() });
        }
        cases[at].faults.push(i);
    }
    cases
}

/// All steps on a good board whose values `at` picks.
pub fn run_good(good: &Stand, factors: &[spread::Factor], steps: &[TestAction], at: impl Fn(usize) -> f64) -> Result<Vec<Reading>, Diag> {
    let rests = |s: &&TestAction| matches!(s, TestAction::MeasureOhms { .. } | TestAction::MeasureFarads { .. });
    let (still, room) = spread::board(&good.design, factors, true, &at);
    let mut b = Bench::new(good, &still, room)?;
    let mut readings: Vec<Reading> = steps.iter().take_while(rests).map(|s| b.step(s)).collect();
    let (board, room) = spread::board(&good.design, factors, false, &at);
    let mut b = Bench::new(good, &board, room)?;
    readings.extend(steps.iter().skip(readings.len()).map(|s| b.step(s)));
    Ok(readings)
}

/// What good boards read at each candidate, one range for each number. Steps that
/// a good board may fail go.
fn good_ranges(good: &Stand, all: &mut Vec<Candidate>, notes: &mut Vec<Diag>, w: &mut Watch) -> Result<Vec<Vec<(f64, f64)>>, Diags> {
    let factors = spread::factors(&good.design);
    let runs: Vec<usize> = (0..spread::runs(factors.len())).collect();
    let steps: Vec<TestAction> = all.iter().map(|c| c.step.action.clone()).collect();
    // Eyes and ears need no exact limits: a few boards of all kinds will do.
    let quick = all.iter().position(Candidate::is_act).unwrap_or(all.len());
    let far = |run: usize| run.is_multiple_of((runs.len() / FEW).max(1) + 1);
    let one = |run: &usize| -> Result<Vec<Reading>, Diag> {
        let edge = |f: usize| if spread::at_high_edge(*run, f) { 1.0 } else { 0.0 };
        run_good(good, &factors, if far(*run) { &steps } else { &steps[..quick] }, edge)
    };
    let readings = w.each(&runs, one, |n, _| (n % 16 == 0).then(|| format!("test plan: {n} of {} good boards", runs.len())))?;
    let readings: Vec<Vec<Reading>> = readings.into_iter().collect::<Result<_, _>>()?;
    let mut ranges = Vec::new();
    let mut kept = Vec::new();
    for (i, c) in all.iter().enumerate() {
        let readings: Vec<&Vec<Reading>> = readings.iter().filter(|r| r.len() > i).collect();
        let numbers: Option<Vec<Vec<f64>>> = readings.iter().map(|r| limits::numbers(&r[i])).collect();
        let count = numbers.as_ref().map(|n| n[0].len());
        match numbers.filter(|n| n.iter().all(|x| Some(x.len()) == count) && readings.iter().all(|r| passes(&c.step.action, &r[i]))) {
            Some(n) => {
                let factors = if i < quick { factors.len() } else { 0 };
                let one = |k: usize| limits::spread(&c.step.action, &n.iter().map(|x| x[k]).collect::<Vec<_>>(), factors);
                ranges.push((0..n[0].len()).map(|k| limits::asleep(&good.design, &c.step.action, one(k))).collect());
                kept.push(i);
            }
            None => {
                let failing = readings.iter().find(|r| !passes(&c.step.action, &r[i]) || limits::numbers(&r[i]).is_none());
                let why = failing.map_or_else(String::new, |r| r[i].show(&c.step.action));
                notes.push(Diag::note("Q005", format!("good boards differ too much for `{}`: one reads {why}", c.step.name)));
            }
        }
    }
    keep(all, &kept);
    Ok(ranges)
}

/// Keeps these candidates; what comes after one that goes, goes too.
fn keep(all: &mut Vec<Candidate>, kept: &[usize]) {
    let old = std::mem::take(all);
    let place = |i: usize| kept.iter().position(|k| *k == i);
    for i in kept {
        let mut c = old[*i].clone();
        c.after = c.after.and_then(place);
        all.push(c);
    }
}

/// Everything it takes to try all candidates on all faulty boards.
struct Shop<'a> {
    p: &'a Project,
    f: Option<&'a Firmware>,
    serial: Option<SerialPort>,
    all: &'a [Candidate],
    ranges: &'a [Vec<(f64, f64)>],
    cases: Vec<Case>,
}

impl Shop<'_> {
    /// The first `count` steps on the circuits that `wanted` names. A board that
    /// fails a step which any plan has needs no others.
    fn test(&self, count: usize, wanted: impl Fn(usize) -> bool, bad: &mut [Vec<Reading>], w: &mut Watch) -> Result<(), Diags> {
        // The widest limits the plan may get. What fails even these is found.
        let widest: Vec<TestAction> =
            self.all.iter().zip(self.ranges).map(|(c, r)| limits::limited(&c.step.action, r, &resolution(c), &[])).collect();
        let one = |case: &usize| {
            let stand = Stand::new(self.p, &self.cases[*case].design, self.serial, self.f).map_err(first)?;
            let mut b = Bench::new(&stand, &stand.design, Room::USUAL)?;
            let mut readings = Vec::new();
            for (c, widest) in self.all[..count].iter().zip(&widest) {
                let r = b.step(&c.step.action);
                let over = c.needed && !passes(widest, &r);
                readings.push(r);
                if over {
                    break;
                }
            }
            Ok::<_, Diag>(readings)
        };
        let jobs: Vec<usize> = (0..self.cases.len()).filter(|c| wanted(*c)).collect();
        let news = |n: usize, _: &_| (n % 10 == 0).then(|| format!("test plan: {n} of {} faulty boards", jobs.len()));
        for (case, r) in jobs.iter().zip(w.each(&jobs, one, news)?) {
            bad[*case] = r.unwrap_or_else(|e| vec![Reading::Lost(e.message)]);
        }
        Ok(())
    }
}

/// The steps with their final limits, and for each of them which faults fail it.
fn verdicts(
    all: &[Candidate],
    ranges: &[Vec<(f64, f64)>],
    bad: &[Vec<Reading>],
    cases: &[Case],
    faults: usize,
) -> (Vec<TestAction>, Vec<Vec<bool>>) {
    let limited = |(s, c): (usize, &Candidate)| {
        let others: Vec<Vec<f64>> = bad.iter().filter_map(|b| b.get(s)).filter_map(limits::numbers).collect();
        limits::limited(&c.step.action, &ranges[s], &resolution(c), &others)
    };
    let steps: Vec<TestAction> = all.iter().enumerate().map(limited).collect();
    let finds = |(s, action): (usize, &TestAction)| {
        let mut found = vec![false; faults];
        for (case, readings) in cases.iter().zip(bad) {
            if readings.get(s).is_some_and(|r| !passes(action, r)) {
                case.faults.iter().for_each(|f| found[*f] = true);
            }
        }
        found
    };
    let finds = steps.iter().enumerate().map(finds).collect();
    (steps, finds)
}

fn resolution(c: &Candidate) -> Vec<f64> {
    c.line.as_ref().map_or_else(Vec::new, story::Line::resolution)
}

/// The chosen steps; what can be looked at together is asked in one question.
fn joined(all: &[Candidate], steps: &[TestAction], chosen: &[usize]) -> Vec<TestStep> {
    let mut plan: Vec<TestStep> = Vec::new();
    let mut before: Option<usize> = None;
    for &i in chosen {
        let looks = |i: usize| all[i].acts.is_empty() && !all[i].signs.is_empty();
        let mut step = TestStep { name: all[i].step.name.clone(), action: steps[i].clone() };
        if let (Some(c), TestAction::Expect { text, numbers, .. }) = (&all[i].line, &mut step.action) {
            let varies: Vec<bool> = numbers.iter().map(|r| r.min < r.max).collect();
            *text = c.pattern(|k| varies[k]);
            *numbers = numbers.iter().filter(|r| r.min < r.max).copied().collect();
            step.name = format!("says `{text}`");
        }
        match (plan.last_mut(), before) {
            (Some(TestStep { name, action: TestAction::Operator { sees, seconds, prompt, prompt_zh, .. } }), Some(b))
                if looks(b) && looks(i) =>
            {
                let TestAction::Operator { sees: more, seconds: longer, .. } = &step.action else { unreachable!("it is looked at") };
                sees.extend(more.iter().cloned());
                *seconds += longer;
                let signs: Vec<_> = chosen.iter().filter(|c| **c <= i && looks(**c)).flat_map(|c| all[*c].signs.clone()).collect();
                let words = words::prompt(&[], &signs);
                (*prompt, *prompt_zh) = (words.en, words.zh);
                *name = "look at the board".into();
            }
            _ => plan.push(step),
        }
        before = Some(i);
    }
    plan
}

/// Nets that the plan touches.
fn nets_of(steps: &[TestStep], wires: &draft::Wires) -> Vec<NetId> {
    let mut used: Vec<NetId> = wires.nets.first().copied().into_iter().collect();
    for s in steps {
        match &s.action {
            TestAction::MeasureOhms { from, to, .. } => used.extend([*from, *to]),
            TestAction::MeasureFarads { net, .. }
            | TestAction::Power { net, .. }
            | TestAction::MeasureVolts { net, .. }
            | TestAction::Flash { net, .. } => used.push(*net),
            TestAction::Send { .. } => used.extend(wires.serial.map(|s| s.rx)),
            TestAction::Expect { .. } => used.extend(wires.serial.map(|s| s.tx)),
            TestAction::MeasureSupplyAmps { .. } | TestAction::Operator { .. } => {}
        }
    }
    wires.nets.iter().filter(|n| used.contains(n)).copied().collect()
}
