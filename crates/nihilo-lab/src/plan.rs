//! The production test: what it does, and which mistakes it finds. "Production
//! test" in docs/ARCHITECTURE.md says how the numbers in it come about.

mod around;
mod bad;
pub mod bench;
mod choose;
mod draft;
pub mod faults;
pub mod good;
mod limits;
mod play;
mod probes;
mod sheet;
pub mod spread;
mod station;
mod story;
mod text;
mod why;
mod wires;
mod words;

use crate::Watch;
use crate::crew;
use crate::kept::{Keep, Kept};
use bad::{Shop, cases};
use bench::{Bench, Reading, Room, Stand};
use draft::{Candidate, candidates};
use nihilo_ir::*;
use nihilo_lang::Project;
use nihilo_native::Firmware;
use std::time::Instant;

pub use around::agrees;
pub use bench::text_of_jig;
pub use limits::passes;
pub use sheet::{Unfelt, serial_volts, sheet, to_people, tool, unfelt};

/// How much there is to simulate for a test and for what it finds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Work {
    pub good: usize,
    /// With one mistake each. They are tried to choose the steps, and again with the finished plan.
    pub bad: usize,
    /// Seconds of a usual processor for all of them, counted and not timed: the same on every computer.
    pub labour: f64,
    /// Roughly, by the clock of this computer: for whoever waits, and for no decision.
    pub seconds: f64,
}

/// More seconds of a processor than this are more than whoever asks for a draft waits for: a minute of four of them.
const PATIENCE: f64 = 240.0;

impl Work {
    /// Whether it is left to a command that may take long. What a draft says must not hang on how quick a computer is or what else it does.
    pub fn is_long(&self) -> bool {
        self.labour > PATIENCE
    }
}

impl std::fmt::Display for Work {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} good boards and {} with a mistake each, those twice", self.good, self.bad)?;
        crew::said(self.seconds).map_or(Ok(()), |t| write!(f, ", roughly {t}"))
    }
}

/// What the jig cannot reach on this board, as far as that is seen without any simulation: a contact in the way of
/// another, a chip that cannot be written.
pub fn contacts(d: &Design, l: &Layout, f: &[Firmware]) -> Vec<Diag> {
    let mut notes = Vec::new();
    wires::wires(d, l, f, &mut notes);
    notes
}

/// Whether good boards start in the jig and take their firmware, in every state they may be in. Takes seconds, and
/// without it there is no test. Says how much work the test will be.
pub fn starts(p: &Project, d: &Design, l: &Layout, f: &[Firmware], w: &mut Watch) -> Result<Work, Diags> {
    w.say("a good board in the jig");
    let mut wires = wires::wires(d, l, f, &mut Vec::new());
    let good = Stand::new(p, d, wires.serial, f)?;
    wires::feed(d, &good, &mut wires, &mut Vec::new())?;
    let factors = spread::factors(d);
    let begun = Instant::now();
    let tried = draft::states_tried(&factors).1.len();
    let (_, labour) = draft::hungriest_counted(d, &good, &factors, &wires, f, w)?;
    let on = begun.elapsed();
    let begun = Instant::now();
    let off = draft::rest_labour(d, &good, &wires)?;
    let (good, bad) = (spread::runs(factors.len()), cases(d, &faults::faults(d, l)).len());
    let boards = good + 2 * bad;
    Ok(Work {
        good,
        bad,
        labour: (labour / tried.max(1) as f64 + off) * boards as f64,
        seconds: crew::ahead(on, tried, boards) + crew::ahead(begun.elapsed(), 1, boards),
    })
}

/// Works out the test of a finished board.
pub fn test_plan(p: &Project, d: &Design, l: &Layout, f: &[Firmware], w: &mut Watch) -> Result<TestPlan, Diags> {
    test_plan_kept(p, d, l, f, &Keep::new(&Kept::nowhere(), String::new()), w)
}

/// The same; keeps each board that was tried. `keep` is named after all other arguments.
pub fn test_plan_kept(p: &Project, d: &Design, l: &Layout, f: &[Firmware], keep: &Keep, w: &mut Watch) -> Result<TestPlan, Diags> {
    if let Some(unable) = d.one_ground_only("the production test") {
        return Err(unable.into());
    }
    w.say("test plan: contacts and good boards");
    let mut notes = Vec::new();
    let mut wires = wires::wires(d, l, f, &mut notes);
    let good = Stand::new(p, d, wires.leads(), f)?;
    wires::feed(d, &good, &mut wires, &mut notes)?;
    let relay = wires::relay(p, d, f, wires.serial)?;
    let factors = spread::factors(d);
    let states = draft::hungriest(d, &good, &factors, &wires, f, w)?;
    let states = draft::comes_up(&good, &factors, &wires, states, w)?;
    let mut all = candidates(d, &good, &wires, f, relay, states, &mut notes)?;
    notes.extend(spread::taken_for_granted(d));
    let around = around::Surroundings::new(spread::around(&good.design), &factors);
    let (mut found, pace) = good::ranges(&good, &around, &mut all, &mut notes, keep, w)?;
    good::settle(&good, &mut all, &mut found, &mut notes)?;
    all.iter_mut().for_each(|c| c.buttons = draft::pressed(d, &c.step.action));
    let ranges = &found.0;

    let faults = faults::faults(d, l);
    let cases = cases(d, &faults);
    let (read, stopped) = (vec![Vec::new(); cases.len()], vec![false; cases.len()]);
    let leads = wires.leads();
    let mut shop = Shop { p, f, leads, all: &all, faults: &faults, pace, cases, keep, readings: read, stopped };
    let budget = [choose::BUDGET, choose::LONGEST].map(|all| all - station::time::LOAD - station::time::UNLOAD).into();
    let quick = good::quick(&all);
    // A meter finds in seconds what is wrong with most boards. What firmware does takes minutes to simulate, so of those it is
    // asked only where no step finds them that is worth its time.
    shop.test(quick, good::alive(&all), ranges, &vec![true; shop.cases.len()], w)?;
    let known = shop.verdicts(quick, ranges).1;
    let boards: Vec<Vec<usize>> = shop.cases.iter().map(|c| c.faults.clone()).collect();
    let stopped = shop.stopped.clone();
    let mut choice = choose::in_rounds(&all, known, budget, &boards, stopped, |boards| {
        shop.test(all.len(), None, ranges, boards, w)?;
        Ok::<_, Diags>(shop.verdicts(all.len(), ranges).1)
    })?;

    // Until good boards pass what is left, one after the other as an operator does it.
    let (steps, compared) = loop {
        while good::extremes(&good, &all, &mut choice.steps, &around, &mut found, &mut notes, w)? {}
        let (ranges, near) = &found;
        let (steps, _) = shop.verdicts(all.len(), ranges);
        let mut compared = Vec::new();
        let (mut steps, from) = joined(d, &all, &steps, &choice.steps, |chosen, place, varies| {
            let numbers = shop.near(chosen, &near[chosen]).into_iter().zip(&near[chosen]).zip(varies).filter(|(_, varies)| **varies);
            for (number, ((range, near), _)) in numbers.enumerate() {
                compared.extend(range.zip(near.as_ref()).map(|(range, near)| around.compared(near, range, place, number)));
            }
        });
        draft::spare(&good, &mut steps, states)?;
        let (around, compared) = around::used(around.all.clone(), compared);
        let draft = TestPlan {
            serial: wires.serial,
            usb: wires.usb.clone(),
            plugs: wires.plugs.clone(),
            steps,
            around,
            compared,
            ..TestPlan::default()
        };
        let Some((step, why)) = refused(&draft, &readings(&mut Bench::new(&good, &good.design, Room::USUAL)?, &draft)) else {
            break (draft.steps, (draft.around, draft.compared));
        };
        if good::essential(&draft.steps[step].action) {
            return Err(Diag::error("Q007", why).into());
        }
        notes.push(Diag::note("Q005", format!("{why}. The finished plan does without it")));
        choice.steps = good::without(&all, &choice.steps, &from[step]);
    };
    let (around, compared) = compared;
    for (step, only) in &choice.dropped {
        let text = format!("no time for `{}`, which would find {only} more", all[*step].step.name);
        notes.push(Diag::note("Q006", text));
    }
    notes.extend(asleep(d, &steps));
    notes.extend(never_pressed(d, &steps));
    let seconds = station::time::LOAD + station::time::UNLOAD + choice.steps.iter().map(|s| all[*s].seconds).sum::<f64>();
    let used = nets_of(&steps, &wires);
    let on_the_board = |nets: &[NetId]| nets.iter().copied().filter(|n| !wires.in_a_socket(*n)).collect::<Vec<_>>();
    let probes = probes::some(d, l, &wires.places, &on_the_board(&wires.nets), &on_the_board(&used), &wires.first);
    let (unseen, untouched) = shop.beyond(d, &choice.steps, &found.0);
    notes.extend(untouched);
    notes.extend(probes::both_sides(d, l, &probes));
    Ok(TestPlan { probes, plugs: wires.plugs, unseen, serial: wires.serial, usb: wires.usb, steps, seconds, notes, around, compared })
}

/// Promises of the source about how little the device takes from its supply, on which a year on batteries
/// may depend, that no step of the test looks after.
fn asleep(d: &Design, steps: &[TestStep]) -> Vec<Diag> {
    // Without a word a supply that somebody reads shows no less.
    const LITTLE: f64 = 1e-3;
    const NEAR: f64 = 2.0;
    let most = steps.iter().filter_map(|s| if let TestAction::MeasureSupplyAmps { max, .. } = s.action { Some(max) } else { None });
    let tested = most.fold(f64::INFINITY, f64::min);
    let source = |part: PartId| d.parts[part].elements.iter().any(|e| e.kind == ElementKind::Supply);
    let mut told: Vec<PartId> = Vec::new();
    let mut notes = Vec::new();
    for sc in d.scenarios.iter().filter(|sc| sc.nodes == 1) {
        for e in &sc.expects {
            let Expectation::Amps { part, range, .. } = &e.check else { continue };
            if range.max >= LITTLE || tested <= NEAR * range.max || !source(*part) || told.contains(part) {
                continue;
            }
            told.push(*part);
            let promised = format_si(range.max, Unit::Ampere);
            let passes = match tested.is_finite() {
                true => format!(": a board that takes {} passes", format_si(tested, Unit::Ampere)),
                false => String::new(),
            };
            let text = format!(
                "not tested: the current asleep, at most {promised} from `{}` in scenario `{}`{passes}",
                d.parts[*part].path, sc.name
            );
            let help = "read it on some of the boards with a meter for microamperes in the lead of the supply, once the device sleeps";
            notes.push(Diag::note("Q012", text).about(&d.parts[*part].path).help(help));
        }
    }
    notes
}

/// Buttons that no step presses.
fn never_pressed(d: &Design, steps: &[TestStep]) -> Vec<Diag> {
    let mut left: Vec<PartId> = draft::buttons(d).into_iter().map(|(button, _)| button).collect();
    left.dedup();
    left.retain(|button| !steps.iter().any(|s| draft::pressed(d, &s.action).contains(button)));
    let told = |button: PartId| {
        let part = &d.parts[button];
        let text = format!("nobody presses {} (`{}`) in the test: a board on which it does nothing passes", part.refdes, part.path);
        let help = "a test point at its net lets the jig measure while it is held down; or press it in a scenario that then sees or reads something";
        Diag::note("Q015", text).about(&part.path).help(help)
    };
    left.into_iter().map(told).collect()
}

/// Runs the plan against boards with one fault each.
pub fn coverage(p: &Project, d: &Design, l: &Layout, plan: &TestPlan, f: &[Firmware], w: &mut Watch) -> Result<Coverage, Diags> {
    coverage_kept(p, d, l, plan, f, &Keep::new(&Kept::nowhere(), String::new()), w)
}

/// The same; keeps each board that was tried. `keep` is named after all other arguments.
pub fn coverage_kept(
    p: &Project,
    d: &Design,
    l: &Layout,
    plan: &TestPlan,
    f: &[Firmware],
    keep: &Keep,
    w: &mut Watch,
) -> Result<Coverage, Diags> {
    let stand = Stand::new(p, d, plan, f)?;
    let mut b = Bench::new(&stand, &stand.design, Room::USUAL)?;
    let good = readings(&mut b, plan);
    if let Some((_, why)) = refused(plan, &good) {
        return Err(Diag::error("Q007", why).into());
    }
    let pace = b.pace()?;
    let faults = faults::faults(d, l);
    let cases = cases(d, &faults);
    let same = faults::wiring(d);
    let one = |c: &bad::Case| {
        if plan.steps.is_empty() || faults::wiring(&c.design) == same {
            return Ok(good.clone());
        }
        let stand = Stand::new(p, &c.design, plan, f).map_err(first)?;
        let mut b = Bench::new(&stand, &stand.design, Room::USUAL)?;
        b.mistrust(pace)?;
        Ok::<_, Diag>(readings(&mut b, plan))
    };
    let jobs: Vec<(usize, &bad::Case)> = cases.iter().enumerate().collect();
    let done = w.each_kept(
        &jobs,
        keep,
        |(i, _)| format!("found {i}"),
        |(_, case)| one(case),
        10,
        |n, of| format!("test plan: {n} of {of} faulty boards"),
    )?;
    let mut all = Coverage {
        faults: faults.iter().map(|f| (*f, None)).collect(),
        reasons: vec![String::new(); faults.len()],
        harmless: (0..faults.len()).filter(|i| !faults::matters(d, faults[*i])).collect(),
        unseen: Vec::new(),
    };
    for (case, r) in cases.iter().zip(done) {
        for &fault in &case.faults {
            all.reasons[fault] = match &r {
                Err(e) => format!("could not be simulated: {}", e.message),
                Ok(r) => match failure(plan, r) {
                    Some((step, r)) => {
                        all.faults[fault].1 = Some(step);
                        r.show(&plan.steps[step].action)
                    }
                    None => why::why(d, faults[fault], plan, &good, r),
                },
            };
        }
    }
    // What is not there is seen, whatever the instruments say.
    for (i, fault) in faults.iter().enumerate() {
        let looked = plan.steps.iter().position(|s| faults::absent(&s.action, *fault));
        if looked.is_some_and(|step| all.faults[i].1.is_none_or(|known| step < known)) {
            all.faults[i].1 = looked;
            all.reasons[i] = "it is not there".into();
        }
    }
    let missed = |i: &usize| all.faults[*i].1.is_none() && !all.harmless.contains(i) && plan.unseen.contains(&faults[*i]);
    all.unseen = (0..faults.len()).filter(missed).collect();
    Ok(all)
}

fn first(d: Diags) -> Diag {
    d.0.into_iter().next().unwrap_or_else(|| Diag::error("S020", "the simulator gives no reason"))
}

/// As text, to name a result by it.
fn plain<T: serde::Serialize>(x: &T) -> String {
    serde_json::to_string(x).expect("plain data")
}

/// What a board reads up to the first step that it fails.
fn readings(b: &mut Bench, plan: &TestPlan) -> Vec<Reading> {
    let mut all = Vec::new();
    for step in &plan.steps {
        all.push(b.step(&step.action));
        if failure(plan, &all).is_some() {
            break;
        }
    }
    all
}

/// The step at which a good board is refused, and what it reads there.
fn refused(plan: &TestPlan, good: &[Reading]) -> Option<(usize, String)> {
    let at = |step: usize| format!("at `{}`: {}", plan.steps[step].name, good[step].show(&plan.steps[step].action));
    if let Some((step, _)) = failure(plan, good) {
        return Some((step, format!("a good board fails {}", at(step))));
    }
    let usual: Vec<f64> = plan.around.iter().map(|a| a.usual).collect();
    let step = (0..good.len()).find(|step| !agrees(plan, *step, &good[*step], &usual))?;
    Some((step, format!("a good board does not agree with what is around it {}", at(step))))
}

/// The last step, if the board fails it.
fn failure<'r>(plan: &TestPlan, readings: &'r [Reading]) -> Option<(usize, &'r Reading)> {
    let step = readings.len().checked_sub(1)?;
    (!passes(&plan.steps[step].action, &readings[step])).then_some((step, &readings[step]))
}

/// The chosen steps, and of which candidates each is made; what can be looked at together is
/// asked in one question. `line` hears of each that waits for a line: which one, its place in the plan, and which of the numbers
/// vary.
fn joined(
    d: &Design,
    all: &[Candidate],
    steps: &[TestAction],
    chosen: &[usize],
    mut line: impl FnMut(usize, usize, &[bool]),
) -> (Vec<TestStep>, Vec<Vec<usize>>) {
    let mut plan: Vec<TestStep> = Vec::new();
    let mut from: Vec<Vec<usize>> = Vec::new();
    let mut before: Option<usize> = None;
    for &i in chosen {
        // What is seen after a command waits for it.
        let looks = |i: usize| all[i].acts.is_empty() && !all[i].signs.is_empty() && all[i].after.is_none();
        let mut step = TestStep { name: all[i].step.name.clone(), action: steps[i].clone() };
        if let (Some(c), TestAction::Expect { text, numbers, .. }) = (&all[i].line, &mut step.action) {
            let varies: Vec<bool> = numbers.iter().map(|r| r.min < r.max).collect();
            line(i, plan.len(), &varies);
            *text = c.pattern(|k| varies[k]);
            *numbers = numbers.iter().filter(|r| r.min < r.max).copied().collect();
            step.name = format!("says `{text}`");
        }
        match (plan.last_mut(), before) {
            (Some(TestStep { name, action: TestAction::Operator { sees, fitted, seconds, prompt, prompt_zh, .. } }), Some(b))
                if looks(b) && looks(i) =>
            {
                let TestAction::Operator { sees: more, fitted: others, seconds: longer, .. } = &step.action else {
                    unreachable!("it is looked at")
                };
                sees.extend(more.iter().cloned());
                fitted.extend(others);
                *seconds += longer;
                let signs: Vec<_> = chosen.iter().filter(|c| **c <= i && looks(**c)).flat_map(|c| all[*c].signs.clone()).collect();
                let words = words::prompt(d, &[], &signs);
                (*prompt, *prompt_zh) = (words.en, words.zh);
                *name = "look at the board".into();
                from.last_mut().expect("one for each step").push(i);
            }
            _ => {
                plan.push(step);
                from.push(vec![i]);
            }
        }
        before = Some(i);
    }
    (plan, from)
}

/// Nets that the plan touches. The serial lines are among them whatever the steps are:
/// every board has been tried with the adapter on them.
fn nets_of(steps: &[TestStep], wires: &draft::Wires) -> Vec<NetId> {
    let mut used: Vec<NetId> = wires.nets.first().copied().into_iter().collect();
    used.extend(wires.serial.iter().flat_map(|s| [Some(s.tx), s.rx]).flatten());
    for s in steps {
        match &s.action {
            TestAction::MeasureOhms { from, to, .. } => used.extend([*from, *to]),
            TestAction::MeasureFarads { net, .. }
            | TestAction::MeasureDrop { net, .. }
            | TestAction::Power { net, .. }
            | TestAction::MeasureVolts { net, .. } => used.push(*net),
            TestAction::Flash { net, clock, .. } => used.extend(std::iter::once(*net).chain(*clock)),
            TestAction::MeasurePlugs { .. }
            | TestAction::Send { .. }
            | TestAction::Expect { .. }
            | TestAction::MeasureSupplyAmps { .. }
            | TestAction::Operator { .. } => {}
        }
    }
    wires.nets.iter().filter(|n| used.contains(n)).copied().collect()
}
