//! Good boards: what they read at each step.

use super::around::{Near, Surroundings};
use super::bad::resolution;
use super::bench::{Bench, Reading, Room, Stand, volts_text};
use super::draft::Candidate;
use super::limits::{self, passes};
use super::plain;
use super::spread::{self, Factor, Spread};
use super::station;
use crate::Watch;
use crate::crew::{Clock, News, UnderWay};
use crate::kept::Keep;
use nihilo_ir::*;
use std::collections::BTreeMap;

/// What to do about a device that needs a while between two steps.
const TOO_SOON: &str = "let the device answer only once it has settled, or `expect` something after the step before, so that the jig waits \
                        for its answer";

/// Extreme boards on which an operator tries everything, at least.
const FEW: usize = 4;

/// The board has no power yet and is as before after this step.
fn rests(action: &TestAction) -> bool {
    use TestAction::*;
    match action {
        MeasureOhms { .. } | MeasurePlugs { .. } | MeasureDrop { .. } | MeasureFarads { .. } => true,
        // Plugs go in first.
        Operator { acts, sees, .. } => acts.is_empty() && sees.is_empty(),
        _ => false,
    }
}

/// All steps on a good board whose values `at` picks, 0..1 between their edges.
pub fn run(good: &Stand, factors: &[Factor], steps: &[TestAction], at: impl Fn(usize) -> f64) -> Result<Vec<Reading>, Diag> {
    Ok(tried(good, factors, steps, at)?.0)
}

/// What else there is to know about a board that went through the test.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Aside {
    /// Its [pace](Bench::pace).
    pub pace: f64,
    /// By the path of a part, the first of its [complaints](Bench::complaints).
    pub complaints: BTreeMap<String, String>,
}

impl Aside {
    fn of(b: &mut Bench) -> Result<Aside, Diag> {
        Ok(Aside { pace: b.pace()?, complaints: b.complaints()? })
    }
}

/// The same, and what else there is to know.
pub fn tried(good: &Stand, factors: &[Factor], steps: &[TestAction], at: impl Fn(usize) -> f64) -> Result<(Vec<Reading>, Aside), Diag> {
    let (still, room) = spread::board(&good.design, factors, true, &at);
    let mut b = Bench::new(good, &still, room)?;
    let mut readings: Vec<Reading> = steps.iter().take_while(|s| rests(s)).map(|s| b.step(s)).collect();
    let (board, room) = spread::board(&good.design, factors, false, &at);
    let mut b = Bench::new(good, &board, room)?;
    readings.extend(steps.iter().skip(readings.len()).map(|s| b.step(s)));
    Ok((readings, Aside::of(&mut b)?))
}

/// What a board with nominal values reads for somebody who takes his time: at each step
/// the readings of all moments at which he may come to it. Instruments are read all the
/// time after the last step that every plan has, and what else is left as much later as
/// the steps before take him.
fn unhurried(good: &Stand, all: &[Candidate], room: Room) -> Result<(Vec<Vec<Reading>>, Aside), Diag> {
    let action = |i: usize| &all[i].step.action;
    let meter = |i: &usize| matches!(action(*i), TestAction::MeasureVolts { .. } | TestAction::MeasureSupplyAmps { .. });
    let still = all.iter().take_while(|c| rests(&c.step.action)).count();
    let mut b = Bench::new(good, &good.design, room)?;
    let mut read = vec![Vec::new(); all.len()];
    let steps: Vec<usize> = (still..all.len()).collect();
    for part in steps.chunk_by(|_, next| !all[*next].needed) {
        let (first, others) = part.split_at(usize::from(all[part[0]].needed));
        for i in first {
            read[*i].push(b.step(action(*i)));
        }
        let (meters, others): (Vec<usize>, Vec<usize>) = others.iter().partition(|i| meter(i));
        let shown = b.watch(&meters.iter().map(|i| action(*i)).collect::<Vec<_>>(), station::MOMENTS)?;
        for (i, shown) in meters.into_iter().zip(shown) {
            read[i] = shown;
        }
        // Whoever has read a meter or looked at a light does not type at once.
        if !others.is_empty() {
            b.idle(station::GAZE);
        }
        for i in others {
            read[i].push(b.step(action(i)));
            b.idle(all[i].seconds);
        }
    }
    Ok((read, Aside::of(&mut b)?))
}

/// Parts whose models complain on boards that differ from the usual one in nothing but their
/// tolerances. `boards` has the run of each, and whether it went through all that the others did. A reading that all limits
/// have room for hides that.
fn complaints(d: &Design, factors: &[Factor], usual: &Aside, boards: &[(usize, bool, Aside)]) -> Vec<Diag> {
    let mut by_part: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (part, text) in boards.iter().flat_map(|(_, _, a)| &a.complaints) {
        by_part.entry(part).or_default().push(text);
    }
    let own = by_part.into_iter().filter(|(part, _)| !usual.complaints.contains_key(*part));
    let one = |(part, texts): (&str, Vec<&str>)| {
        let says = |a: &Aside| a.complaints.contains_key(part);
        // Of what only a device at work shows, boards that did not start say nothing.
        let asleep = boards.iter().any(|(_, whole, a)| !whole && says(a));
        let who: Vec<(usize, bool)> = boards.iter().filter(|b| asleep || b.1).map(|(run, _, a)| (*run, says(a))).collect();
        let of = who.len();
        let who = spread::culprit(d, factors, &who).map_or(String::new(), |who| format!(", those with {who}"));
        let text = format!("on {} of {} good boards{who}, `{part}` says: {}", texts.len(), of, texts[0]);
        let help = "either the device leaves a part no room for its tolerances, or the model of the part takes its own for a fault: \
                    until that is known, the limits of the test are wider than they need be";
        Diag::note("Q013", text).help(help)
    };
    own.map(one).collect()
}

/// What to do with a good board.
enum Board {
    Unhurried,
    /// The same, at a computer that takes so long to open the port of the board.
    Opened(f64),
    /// A run of the matrix.
    Run(usize),
    /// Somewhere in [`Surroundings::places`].
    Placed(Vec<f64>),
}

/// For each step and number.
type Ranges = (Vec<Vec<Spread>>, Vec<Vec<Option<Near>>>);

/// What good boards read at each candidate, one spread for each number, and how it follows
/// what is around them; and the [pace](Bench::pace) of the busiest. Steps that a good board
/// may fail go.
pub fn ranges(
    good: &Stand,
    around: &Surroundings,
    all: &mut Vec<Candidate>,
    notes: &mut Vec<Diag>,
    keep: &Keep,
    w: &mut Watch,
) -> Result<(Ranges, f64), Diags> {
    let factors = around.factors;
    let runs = spread::runs(factors.len());
    let climbs = climbing(good, all)?;
    let steps: Vec<TestAction> = all.iter().map(|c| c.step.action.clone()).collect();
    let quick = quick(all);
    let who = Starts::asked();
    let single = single(all, who);
    match who {
        Starts::Every => {}
        Starts::Few => w.say("test plan: only a few good boards start, as NIHILO_FEW_BOARDS wants it: its limits are wider"),
        Starts::Compared => w.say("test plan: every good board is held against what a few say, as NIHILO_EVERY_BOARD wants it"),
    }
    let opposites =
        (0..runs).filter(|run| who != Starts::Every && alive(all).is_some() && spread::one_of_few(*run, runs)).map(spread::opposite);
    // The slow one takes longest, so it starts first.
    let places = around.places();
    let placed = places.len();
    let opens = [station::OPENS_FROM, station::OPENS_BY].into_iter().filter(|_| good.usb);
    let computers = opens.clone().count();
    let boards: Vec<Board> = std::iter::once(Board::Unhurried)
        .chain(opens.map(Board::Opened))
        .chain(places.into_iter().map(Board::Placed))
        .chain((0..runs).chain(opposites.clone()).map(Board::Run))
        .collect();
    let one = |board: &Board| {
        let board = match board {
            Board::Unhurried => return unhurried(good, all, Room::USUAL),
            Board::Opened(opens) => return unhurried(good, all, Room { opens: *opens, ..Room::USUAL }),
            Board::Placed(place) => {
                let (readings, aside) = around.run(good, &steps, place)?;
                return Ok((readings.into_iter().map(|r| vec![r]).collect(), aside));
            }
            Board::Run(board) => *board,
        };
        let edge = |f: usize| if spread::at_high_edge(board, f) { 1.0 } else { 0.0 };
        let whole = board >= runs || spread::one_of_few(board, runs);
        let (readings, aside) = tried(good, factors, if whole { &steps } else { &steps[..single] }, edge)?;
        Ok((readings.into_iter().map(|r| vec![r]).collect(), aside))
    };
    // Which step comes last for whom depends on the candidates.
    let asked = plain(&(&steps, single));
    let jobs: Vec<(usize, Board)> = boards.into_iter().enumerate().collect();
    let done = w.each_kept(
        &jobs,
        keep,
        |(i, _)| format!("good {i} {asked}"),
        |(_, board)| one(board),
        16,
        |n, of| format!("test plan: {n} of {of} good boards"),
    )?;
    let (done, mut asides): (Vec<_>, Vec<Aside>) = done.into_iter().collect::<Result<Vec<_>, Diag>>()?.into_iter().unzip();
    let pace = asides.iter().map(|a| a.pace).fold(0.0, f64::max);
    let names: Vec<usize> = (0..runs).chain(opposites).collect();
    let few = |run: usize| run >= runs || spread::one_of_few(run, runs);
    let of_runs = asides.split_off(1 + computers + placed);
    let of_runs: Vec<(usize, bool, Aside)> = names.iter().zip(of_runs).map(|(run, a)| (*run, single >= quick || few(*run), a)).collect();
    notes.extend(complaints(&good.design, factors, &asides[0], &of_runs));
    let mut done = done.into_iter();
    let slow = done.next().unwrap_or_default();
    let opened: Vec<Vec<Vec<Reading>>> = done.by_ref().take(computers).collect();
    let mut readings = done.map(|board| board.into_iter().flatten().collect::<Vec<Reading>>());
    let placed: Vec<Vec<Reading>> = readings.by_ref().take(placed).collect();
    let readings: Vec<Vec<Reading>> = readings.collect();
    let mut ranges = Vec::new();
    let mut near = Vec::new();
    let mut kept = Vec::new();
    let mut beyond = Diags::default();
    for (i, c) in all.iter().enumerate() {
        // What comes after a step that goes, goes too.
        if c.after.is_some_and(|before| !kept.contains(&before)) {
            continue;
        }
        let action = &c.step.action;
        let boards = |of: &dyn Fn(usize) -> bool| -> (Vec<usize>, Vec<&Reading>) {
            names.iter().zip(&readings).filter(|(run, _)| of(**run)).filter_map(|(run, r)| Some((*run, r.get(i)?))).unzip()
        };
        let (tried, readings) = if i < single { boards(&|run| run < runs) } else { boards(&few) };
        let mut leave_out = |why: String, help: &str| {
            if !c.reached {
                return;
            }
            let note = Diag::note("Q005", format!("good boards differ too much for `{}`: {why}", c.step.name));
            notes.push(if help.is_empty() { note } else { note.help(help) });
        };
        let blamed = |fails: &dyn Fn(usize) -> bool| {
            let boards: Vec<(usize, bool)> = tried.iter().enumerate().map(|(k, run)| (*run, fails(k))).collect();
            spread::culprit(&good.design, factors, &boards)
        };
        let numbers = match numbers(action, &readings) {
            Ok(numbers) => numbers,
            Err(r) if essential(action) => return Err(stops_at(c, r).into()),
            Err(r) => {
                let fails = readings.iter().filter(|r| !passes(action, r)).count();
                let read = r.show(action);
                match blamed(&|k| !passes(action, readings[k])) {
                    Some(who) => leave_out(format!("those with {who} read {read}"), ""),
                    None => {
                        let who = if fails == readings.len() { "those".into() } else { format!("{fails} of {}", readings.len()) };
                        let patient = slow[i].iter().all(|r| passes(action, r));
                        let help = if patient && matches!(action, TestAction::Expect { .. }) { TOO_SOON } else { "" };
                        leave_out(format!("{who} that go from step to step without a pause read {read}"), help);
                    }
                }
                continue;
            }
        };
        if let Some(r) = opened.iter().flat_map(|board| &board[i]).find(|r| !passes(action, r)) {
            leave_out(
                format!("with a computer that finds the port of the board sooner or later than usual, one reads {}", r.show(action)),
                "",
            );
            continue;
        }
        let count = numbers[0].len();
        let mut later = Vec::new();
        for r in slow[i].iter().chain(opened.iter().flat_map(|board| &board[i])) {
            later.push(limits::numbers(r).filter(|n| passes(action, r) && n.len() == count).ok_or(r));
        }
        let later: Vec<Vec<f64>> = match later.into_iter().collect() {
            Ok(later) => later,
            Err(r) if essential(action) => return Err(stops_at(c, r).into()),
            Err(r) => {
                leave_out(format!("for an operator in no hurry, one reads {}", r.show(action)), "");
                continue;
            }
        };
        let column = |k: usize, rows: &[Vec<f64>]| rows.iter().map(|x| x[k]).collect::<Vec<_>>();
        let factors_of_all = factors;
        let factors = if i < single { factors.len() } else { 0 };
        let digits = resolution(c);
        let digit = |k: usize| digits.get(k).copied().unwrap_or(0.0);
        let spreads_of = |numbers: &[Vec<f64>], factors: usize, few: bool| {
            let one = |k: usize| {
                let now = limits::asleep(&good.design, action, limits::spread(action, &column(k, numbers), factors, few));
                limits::at_any_moment(action, now, &column(k, &later), digit(k))
            };
            (0..count).map(one).collect::<Vec<Spread>>()
        };
        let mut spreads = spreads_of(&numbers, factors, who == Starts::Few);
        if who == Starts::Compared && i < quick && alive(all).is_some_and(|alive| i >= alive) {
            let said: Vec<Vec<f64>> = boards(&few).1.into_iter().filter_map(limits::numbers).collect();
            let limited = limits::limited(action, &spreads_of(&said, 0, true), &digits, &[]);
            beyond.0.extend(tried.iter().zip(&readings).filter(|(_, r)| !passes(&limited, r)).map(|(run, r)| {
                let text = format!("good board {run} would be refused at `{}` by the limits of the few: {}", c.step.name, r.show(action));
                Diag::error("Q016", text).help("report it with the device: the few boards that start do not speak for all")
            }));
        }
        if let (true, TestAction::MeasureOhms { from, to, after_seconds, held, .. }) = (climbs.contains(&i), action) {
            w.say(format!("test plan: where {} ends, which climbs for seconds, on {runs} good boards", c.step.name));
            let jobs: Vec<usize> = (0..runs).collect();
            let later = |run: &usize| {
                let edge = |f: usize| if spread::at_high_edge(*run, f) { 1.0 } else { 0.0 };
                let (board, room) = spread::board(&good.design, factors_of_all, true, edge);
                let all = Bench::new(good, &board, room)?.lasting(*from, *to, *held)?;
                let all = all.into_iter().filter(|(t, _)| t >= after_seconds).map(|(_, ohms)| ohms);
                // It may fall before it climbs.
                Ok::<_, Diag>(all.fold((f64::INFINITY, 0.0), |(low, high), v| (v.min(low), v.max(high))))
            };
            let (lows, highs): (Vec<f64>, Vec<f64>) =
                w.each(&jobs, later, |_, _| None)?.into_iter().collect::<Result<Vec<_>, Diag>>()?.into_iter().unzip();
            let (low, high) = (limits::spread(action, &lows, factors, false).low, limits::spread(action, &highs, factors, false).high);
            spreads[0].low = spreads[0].low.min(low);
            spreads[0].high = if high >= station::LEAKY { OPEN_OHMS } else { spreads[0].high.max(high) };
        }
        if c.signs.iter().zip(&spreads).any(|((_, sign), s)| !sign.holds(s.low, s.high)) {
            let who = blamed(&|k| c.signs.iter().zip(&numbers[k]).any(|((_, sign), v)| !sign.holds(*v, *v)));
            let why = match who {
                Some(who) => format!("those with {who} do not look like that"),
                None => "not all of them look like that".into(),
            };
            leave_out(why, "");
            continue;
        }
        if let TestAction::MeasureVolts { net, .. } = action {
            let (min, max) = limits::ranges(&limits::limited(action, &spreads, &digits, &[]))[0];
            if limits::says_nothing(good.design.nets[*net].volts.unwrap_or(0.0), (min, max)) {
                let read: Vec<(usize, f64)> = tried.iter().copied().zip(column(0, &numbers)).collect();
                let why = spread::mover(&good.design, factors_of_all, &read);
                let most = why.map_or(String::new(), |why| format!(", and those with {why} read the most"));
                leave_out(format!("anything from {} to {} would have to pass{most}", volts_text(min), volts_text(max)), "");
                continue;
            }
        }
        // What they say in other places, if they say it everywhere.
        let elsewhere: Option<Vec<Vec<f64>>> =
            placed.iter().map(|b| limits::numbers(&b[i]).filter(|n| passes(action, &b[i]) && n.len() == count)).collect();
        let follows = |k: usize| {
            let elsewhere = elsewhere.as_ref().filter(|_| matches!(action, TestAction::Expect { .. }))?;
            let edges = |run: &usize| around.values(|f| spread::at_high_edge(*run, f));
            let boards: Vec<(f64, Vec<f64>)> = column(k, &numbers).into_iter().zip(tried.iter().map(edges)).collect();
            let near = around.near(&column(k, elsewhere), &boards, digit(k), |v| {
                limits::at_any_moment(action, limits::spread(action, v, factors, who == Starts::Few), &column(k, &later), digit(k))
            })?;
            (near.spread.low.is_finite() && near.spread.high.is_finite()).then_some(near)
        };
        near.push((0..count).map(follows).collect());
        ranges.push(spreads);
        kept.push(i);
    }
    if beyond.has_errors() {
        return Err(beyond);
    }
    *all = only(all, &kept);
    Ok(((ranges, near), pace))
}

/// Finds the contacts at which the reading of a meter climbs long after it seems to stand
/// still, as with a capacitor behind a diode, and says after how many seconds to read it: once
/// it has come near its end, or soon if that takes too long. Even then a short is one.
fn climbing(good: &Stand, all: &mut [Candidate]) -> Result<Vec<usize>, Diag> {
    let mut found = Vec::new();
    for (i, c) in all.iter_mut().enumerate() {
        let TestAction::MeasureOhms { from, to, held, .. } = c.step.action else { continue };
        let mut b = Bench::new(good, &good.design, Room::USUAL)?;
        let Reading::Number(soon) = b.step(&c.step.action) else { continue };
        let later = b.lasting(from, to, held)?;
        if soon >= OPEN_OHMS || later.iter().all(|(_, v)| (v - soon).abs() <= station::ohms_error(soon)) {
            continue;
        }
        let end = later.last().map_or(OPEN_OHMS, |x| x.1);
        let near = |v: f64| v >= station::NEAR * end && v <= end / station::NEAR;
        let wait = station::WAITS.into_iter().zip(&later).find(|(_, (_, v))| near(*v)).map_or(station::WAITS[0], |(t, _)| t);
        if let TestAction::MeasureOhms { after_seconds, .. } = &mut c.step.action {
            *after_seconds = wait;
        }
        c.seconds += wait;
        found.push(i);
    }
    Ok(found)
}

/// The first step that somebody has to do something for. From there on the
/// simulator takes longest and learns least.
pub fn quick(all: &[Candidate]) -> usize {
    all.iter().position(|c| !c.acts.is_empty()).unwrap_or(all.len())
}

/// The first step after the last chip has got its firmware: from there on the device does all that it can do. None without
/// firmware.
pub fn alive(all: &[Candidate]) -> Option<usize> {
    all.iter().rposition(|c| matches!(c.step.action, TestAction::Flash { .. })).map(|flash| flash + 1)
}

/// So many of the first steps every good board goes through, and each effect on them is known by itself. For the others a few speak.
fn single(all: &[Candidate], who: Starts) -> usize {
    let quick = quick(all);
    alive(all).filter(|_| who == Starts::Few).map_or(quick, |alive| alive.min(quick))
}

/// Which good boards get their firmware and are listened to: a second of a device at work may take minutes to simulate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Starts {
    Every,
    /// A few and their opposites: far less to simulate, and wider limits. They let pass a sensor that is 5 degrees off, and a good board
    /// may be refused that is beyond a threshold in the firmware which none of the few gets to.
    Few,
    /// All, and each has to lie within the limits of the few.
    Compared,
}

impl Starts {
    pub fn asked() -> Starts {
        let is_set = |name: &str| std::env::var_os(name).is_some_and(|v| v == "1");
        match (is_set("NIHILO_EVERY_BOARD"), is_set("NIHILO_FEW_BOARDS")) {
            (true, _) => Starts::Compared,
            (_, true) => Starts::Few,
            _ => Starts::Every,
        }
    }
}

/// The numbers that each board reads at a step, or the reading of one that has
/// none or others.
fn numbers<'r>(action: &TestAction, readings: &[&'r Reading]) -> Result<Vec<Vec<f64>>, &'r Reading> {
    let mut all: Vec<Vec<f64>> = Vec::new();
    for r in readings {
        match limits::numbers(r).filter(|n| passes(action, r) && all.first().is_none_or(|first| first.len() == n.len())) {
            Some(n) => all.push(n),
            None => return Err(r),
        }
    }
    Ok(all)
}

/// Nothing is tested without these.
pub fn essential(action: &TestAction) -> bool {
    matches!(action, TestAction::Power { .. } | TestAction::Flash { .. })
}

/// A good board does not get through one of those.
pub fn stops_at(c: &Candidate, r: &Reading) -> Diag {
    Diag::error("Q007", format!("a good board fails at `{}`: {}", c.step.name, r.show(&c.step.action)))
}

/// Takes `failed` out of the `chosen` steps, all that need them, and what was only done to
/// see what these show.
pub fn without(all: &[Candidate], chosen: &[usize], failed: &[usize]) -> Vec<usize> {
    let mut kept: Vec<usize> = Vec::new();
    for step in chosen {
        if !failed.contains(step) && all[*step].after.is_none_or(|before| kept.contains(&before)) {
            kept.push(*step);
        }
    }
    let shows_nothing = |s: usize| match &all[s].step.action {
        TestAction::Send { .. } => true,
        TestAction::Operator { sees, fitted, .. } => sees.is_empty() && fitted.is_empty(),
        _ => false,
    };
    while let Some(idle) = kept.iter().position(|s| shows_nothing(*s) && !kept.iter().any(|t| all[*t].after == Some(*s))) {
        kept.remove(idle);
    }
    kept
}

/// Faulty boards go through what is left of the candidates, and so to each sooner than the good ones that went through
/// all of them: a command may come before the last one is done. What a good board fails then says nothing about a
/// faulty one, and goes. So does what only led to steps that are gone.
pub fn settle(good: &Stand, all: &mut Vec<Candidate>, found: &mut Ranges, notes: &mut Vec<Diag>) -> Result<(), Diag> {
    let mut failed = None;
    loop {
        let every: Vec<usize> = (0..all.len()).collect();
        let kept = without(all, &every, failed.as_slice());
        *all = only(all, &kept);
        let mut place = 0..;
        found.0.retain(|_| place.next().is_some_and(|i| kept.contains(&i)));
        let mut place = 0..;
        found.1.retain(|_| place.next().is_some_and(|i| kept.contains(&i)));

        let mut b = Bench::new(good, &good.design, Room::USUAL)?;
        let reads = |(c, range): (&Candidate, &Vec<Spread>)| {
            let r = b.step(&c.step.action);
            (!passes(&limits::limited(&c.step.action, range, &resolution(c), &[]), &r)).then_some(r)
        };
        let Some((step, r)) = all.iter().zip(&found.0).map(reads).enumerate().find_map(|(i, r)| Some((i, r?))) else { return Ok(()) };
        let c = &all[step];
        if essential(&c.step.action) {
            return Err(stops_at(c, &r));
        }
        let text = format!("a good board fails `{}` once it goes faster through the steps before: {}", c.step.name, r.show(&c.step.action));
        let note = Diag::note("Q005", text);
        notes.push(if matches!(c.step.action, TestAction::Expect { .. }) { note.help(TOO_SOON) } else { note });
        failed = Some(step);
    }
}

/// These candidates, each still after the one it follows.
fn only(all: &[Candidate], kept: &[usize]) -> Vec<Candidate> {
    let place = |before: usize| kept.iter().position(|k| *k == before);
    kept.iter().map(|i| Candidate { after: all[*i].after.and_then(place), ..all[*i].clone() }).collect()
}

/// Runs the chosen steps, one after the other as in the plan, on the good boards
/// that read most and least at one of them, and adds what they read to `ranges`.
/// People do their part of it on the first few, and on all that say the most and the
/// least: what the firmware measures it says again when somebody has done something.
/// Steps that one of them fails go, and those that need them. Tells whether any did: the
/// board comes to the others in another state then, and all has to be run again.
pub fn extremes(
    good: &Stand,
    all: &[Candidate],
    chosen: &mut Vec<usize>,
    around: &Surroundings,
    (ranges, near): &mut Ranges,
    notes: &mut Vec<Diag>,
    w: &mut Watch,
) -> Result<bool, Diags> {
    let mut boards: Vec<Vec<bool>> = Vec::new();
    let mut add = |step: &usize| {
        let compared = near[*step].iter().flatten().map(|n| &n.spread);
        for top in ranges[*step].iter().chain(compared).map(|r| &r.top).filter(|top| !top.is_empty()) {
            let bottom = top.iter().map(|edge| !edge).collect();
            for board in [top.clone(), bottom] {
                if !boards.contains(&board) {
                    boards.push(board);
                }
            }
        }
        boards.len()
    };
    let (says, shows): (Vec<usize>, Vec<usize>) = chosen.iter().partition(|s| all[**s].line.is_some());
    let whole = says.iter().map(&mut add).max().unwrap_or(0).max(FEW);
    shows.iter().for_each(|s| {
        add(s);
    });
    let actions: Vec<TestAction> = chosen.iter().map(|s| all[*s].step.action.clone()).collect();
    let single = single(all, Starts::asked());
    let single = chosen.iter().filter(|s| **s < single).count();
    let jobs: Vec<usize> = (0..boards.len()).collect();
    let one = |board: &usize| {
        let edge = |f: usize| if boards[*board][f] { 1.0 } else { 0.0 };
        run(good, around.factors, if *board < whole { &actions } else { &actions[..single] }, edge)
    };
    let mut clock = Clock::new(boards.len());
    let news = |n: usize, _: &_, under: &UnderWay| {
        clock.strikes(n, 8).then(|| News::Far(format!("test plan: {n} of {} extreme boards{}", boards.len(), clock.left(n, under))))
    };
    let mut failed: Vec<(usize, Reading)> = Vec::new();
    for (board, readings) in
        w.each_named("test plan: extreme boards", &jobs, |b| format!("board {}", b + 1), one, news)?.into_iter().enumerate()
    {
        let values = around.values(|f| boards[board][f]);
        for ((step, action), r) in chosen.iter().zip(&actions).zip(readings?) {
            match limits::numbers(&r).filter(|n| passes(action, &r) && n.len() == ranges[*step].len()) {
                Some(numbers) => {
                    for (n, v) in near[*step].iter_mut().zip(&numbers) {
                        if let Some(n) = n {
                            n.spread.include(around.as_usual(n, *v, &values));
                        }
                    }
                    ranges[*step].iter_mut().zip(numbers).for_each(|(range, v)| range.include(v));
                }
                None if failed.iter().any(|(known, _)| known == step) => {}
                None => failed.push((*step, r)),
            }
        }
    }
    for (step, action) in chosen.iter().zip(&actions) {
        if let Some((_, r)) = failed.iter().find(|(failed, _)| failed == step) {
            if essential(action) {
                return Err(stops_at(&all[*step], r).into());
            }
            let name = &all[*step].step.name;
            let why = format!(
                "good boards differ too much for `{name}`: one with all tolerances to one side, which goes through the chosen steps \
                 without a pause, reads {}",
                r.show(action)
            );
            let note = Diag::note("Q005", why);
            notes.push(if matches!(action, TestAction::Expect { .. }) { note.help(TOO_SOON) } else { note });
        }
    }
    let failed: Vec<usize> = failed.into_iter().map(|(step, _)| step).collect();
    if !failed.is_empty() {
        *chosen = without(all, chosen, &failed);
    }
    Ok(!failed.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    /// Only a few boards start where that is wanted; without firmware all go on until somebody has to do something.
    #[test]
    fn who_starts() {
        let step = |action| Candidate::new(String::new(), action, 1.0);
        let ohms = || step(TestAction::MeasureOhms { from: 1, to: 0, min: 0.0, max: 0.0, after_seconds: 0.0, held: None });
        let volts = || step(TestAction::MeasureVolts { net: 1, min: 0.0, max: 0.0 });
        let flash = || step(TestAction::Flash { net: 1, clock: None, image: String::new(), sha256: String::new() });
        let act = || {
            let press = crate::plan::words::Words { en: "Press it.".into(), zh: String::new() };
            Candidate { acts: vec![press], ..ohms() }
        };
        assert_eq!(single(&[ohms(), volts(), act(), volts()], Starts::Few), 2);
        assert_eq!(single(&[ohms(), flash(), volts(), act(), volts()], Starts::Few), 2);
        assert_eq!(single(&[ohms(), flash(), volts(), act(), volts()], Starts::Every), 3);
        // Each chip has to have its own.
        assert_eq!(single(&[ohms(), flash(), flash(), volts()], Starts::Few), 3);
        assert_eq!(single(&[ohms(), act(), flash(), volts()], Starts::Few), 1);
    }

    /// A net that needs ten seconds for its voltage: a board that went through all candidates had it when it was measured, one
    /// that goes only through those that are left has not. Neither that step nor what follows it is worth anything then.
    #[test]
    fn what_comes_too_soon_goes() {
        let board = "use passive\nuse connector/header\ndevice Board {\n net V 5V\n net GND ground\n net LATE\n plug: Header4\n \
                     plug.P1 -- V\n plug.P2 -- GND\n plug.P3 -- LATE\n plug.P4 -- GND\n \
                     V -- r: Res(1M) -- LATE\n LATE -- c: Cap(10uF, volts: 25V) -- GND\n}\n";
        let mut p = Project::detached();
        p.overlay.insert(p.manifest.device.hardware.clone(), board.into());
        let compiled = compile(&p);
        let d = compiled.design.unwrap_or_else(|| panic!("{:?}", compiled.diags));
        let good = Stand::new(&p, &d, None, &[]).unwrap();
        let net = |name: &str| d.net_by_name(name).unwrap();
        let volts = |name: &str| Candidate::new(name.into(), TestAction::MeasureVolts { net: net(name), min: 0.0, max: 0.0 }, 4.0);
        let on = TestAction::Power { net: net("V"), volts: 5.0, limit_amps: 0.1 };
        let range = |low: f64, high: f64| vec![Spread { low, high, top: Vec::new() }];
        let begin = || {
            let follows = Candidate { after: Some(1), ..volts("V") };
            vec![Candidate::new("V on".into(), on.clone(), 1.0), volts("LATE"), follows, volts("V")]
        };
        let near = || (0..4).map(|_| vec![None]).collect::<Vec<_>>();

        let (mut all, mut notes) = (begin(), Vec::new());
        let mut found = (vec![range(0.0, 0.0), range(4.9, 5.0), range(4.9, 5.1), range(4.9, 5.1)], near());
        settle(&good, &mut all, &mut found, &mut notes).unwrap();
        assert_eq!(all.iter().map(|c| c.step.name.as_str()).collect::<Vec<_>>(), ["V on", "V"]);
        assert_eq!((found.0.len(), found.1.len()), (2, 2));
        assert_eq!(notes.iter().map(|n| n.code.as_str()).collect::<Vec<_>>(), ["Q005"]);
        assert!(notes[0].message.contains("`LATE`"), "{}", notes[0].message);

        // Where it reads what it has by then, all of them stay.
        let (mut all, mut notes) = (begin(), Vec::new());
        let mut found = (vec![range(0.0, 0.0), range(0.0, 1.0), range(4.9, 5.1), range(4.9, 5.1)], near());
        settle(&good, &mut all, &mut found, &mut notes).unwrap();
        assert_eq!((all.len(), notes.len()), (4, 0));
    }
}
