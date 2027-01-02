//! Attacks on a whole machine: cables that break or come loose, joints that something holds, and stops in the
//! middle of a motion, and while all firmware has gone mad. What a single device has to bear is [`redteam`](crate::redteam())'s.

use crate::Watch;
use crate::crew::{Clock, News, UnderWay, interrupted};
use crate::mad;
use crate::redteam::{Listed, RedteamOptions};
use nihilo_ir::machine::{
    CableId, JointId, JointKind, Machine, MachineAction, MachineExpect, MachineExpectation, MachineScenario, MachineStep, Rod, Stop,
    StopId, UnitId,
};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{
    Action, AttackResult, CheckResult, Diag, Diags, Expectation, Fidelity, NetId, PinRef, RedteamReport, SimReport, Unit, Verdict,
    format_si,
};
use nihilo_lang::closest;
use nihilo_motion::machine::{Moving, rotor};
use nihilo_native::{Motion, Overload, Played, RunOptions, Stand, overloads};
use serde_json::json;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// How long a cable is loose. A plug that is hit is open for some milliseconds; a choice of ours.
const LOOSE: f64 = 0.01;
/// After that a machine has so long until its promises count again. A choice of ours.
const RECOVERY: f64 = 0.1;
/// Every scenario goes on for so long after an attack, or nobody would see what comes of it: how a joint runs away
/// shows soon, but currents that heat are averages over a second.
const AFTER: f64 = 0.3;
const AFTER_BLOCK: f64 = 1.1;
/// A joint is at its fastest from this share of its highest speed on: it creeps up to the last bit of it.
const FAST: f64 = 0.99;
/// A limit of a joint counts as exceeded if it is by more than this, for so long. Shorter is a jolt of bodies that do not give.
const SLACK: f64 = 1.02;
const LASTING: f64 = 0.01;
/// A part that is overloaded anyway does not count, unless it is by so much worse.
const WORSE: f64 = 1.1;
/// Of what a drive may give, it may do so much work after a stop, as an angle: 1 degree.
const LEFT: f64 = 0.0175;

const CATEGORIES: [&str; 6] = ["cable", "wire", "loose", "block", "stop", "mad"];

#[derive(Clone, Copy)]
enum What {
    Cable(CableId, Option<usize>),
    Loose(CableId),
    Block(JointId),
    Stop(StopId),
    /// The same while every controller does the worst it can with its pins. No scenario matters.
    Mad(StopId),
}

struct Attack {
    name: String,
    category: &'static str,
    scenario: usize,
    at: f64,
    what: What,
}

fn one_ground_each(m: &Machine) -> Result<(), Diags> {
    let unable = (0..m.units.len()).find_map(|unit| m.design(unit).one_ground_only("`redteam`"));
    unable.map_or(Ok(()), |d| Err(d.into()))
}

/// All attacks on this machine in the order of the report, and none of them made. It has to move for it nevertheless:
/// which joints there are to hold shows only then.
pub fn attacks_on(stand: &Stand, w: &mut Watch) -> Result<Vec<Listed>, Diags> {
    one_ground_each(&stand.whole.machine)?;
    let all: Vec<usize> = (0..stand.whole.machine.scenarios.len()).collect();
    let calm = undisturbed(stand, &all, w)?;
    let listed = |a: Attack| Listed { kind: a.category.into(), name: a.name, first: false, impossible: None };
    Ok(list(stand, &calm).into_iter().map(listed).collect())
}

/// Plays these scenarios as they are written; each comes back with its number.
fn undisturbed(stand: &Stand, scenarios: &[usize], w: &mut Watch) -> Result<Vec<(usize, Played)>, Diags> {
    if !scenarios.is_empty() {
        let plural = if scenarios.len() == 1 { "" } else { "s" };
        w.say(format!("watching the undisturbed machine in {} scenario{plural}", scenarios.len()));
    }
    let (cancel, all) = (w.cancel, &stand.whole.machine.scenarios);
    let one = |i: &usize| play(stand, &all[*i], cancel).map(|p| (*i, p));
    let calm = w
        .each_named("the undisturbed machine", scenarios, |i| all[*i].name.clone(), one, |_, _, _| None)?
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    let broken: Vec<Diag> = calm.iter().filter_map(|(i, p)| unfit(&all[*i], p)).collect();
    if broken.is_empty() { Ok(calm) } else { Err(Diags(broken)) }
}

/// Plays every scenario that the attacks are about undisturbed, and then again with everything that can happen to it.
pub fn assault(stand: &Stand, o: &RedteamOptions, w: &mut Watch) -> Result<RedteamReport, Diags> {
    one_ground_each(&stand.whole.machine)?;
    let started = Instant::now();
    let m = &stand.whole.machine;
    // Firmware that has gone mad has nothing to do with a scenario.
    let mad_alone = !o.only.is_empty() && o.only.iter().all(|name| name == "mad" || m.stops.iter().any(|s| mad::name(s) == *name));
    let watched: Vec<usize> = if mad_alone { Vec::new() } else { spoken_of(m, &o.only) };
    let cancel = w.cancel;
    let calm = undisturbed(stand, &watched, w)?;
    let attacks = select(list(stand, &calm), &o.only)?;
    let mad = attacks.iter().any(|a| matches!(a.what, What::Mad(_))).then(|| {
        w.say("building firmware that has gone mad for every controller");
        stand.mad()
    });
    let total = attacks.len();
    w.say(format!("{total} attacks"));
    let mut clock = Clock::new(total);
    let news = |done: usize, r: &Result<(AttackResult, f64), Diag>, under: &UnderWay| {
        let (r, _) = r.as_ref().ok()?;
        let bad = r.verdict > r.tolerated;
        let text = |clock: &Clock| format!("{done}/{total} attacks{}, last {}", clock.left(done, under), r.name);
        let strikes = clock.strikes(done, 10);
        // Whoever has to repair it need not wait for the end.
        if bad { Some(News::Heard(text(&clock))) } else { strikes.then(|| News::Far(text(&clock))) }
    };
    let one = |a: &Attack| match (a.what, &mad) {
        (What::Mad(stop), Some(mad)) => mad::press(stand, mad, stop, cancel),
        _ => {
            let (_, own) = calm.iter().find(|(scenario, _)| *scenario == a.scenario).expect("it was watched for this attack");
            judge(stand, own, a, cancel)
        }
    };
    let results = w.each_named("attacks", &attacks, |a| a.name.clone(), one, news)?;
    let undisturbed = calm.iter().map(|(_, p)| p.report.seconds).sum();
    let mut report = RedteamReport {
        attacks: Vec::new(),
        seconds: undisturbed,
        host_seconds: 0.0,
        judged_by: None,
        judged_seconds: 0.0,
        passed_over: Vec::new(),
        after_power_up: Vec::new(),
        at_work: Vec::new(),
        nothing_of: o
            .only
            .iter()
            .filter(|o| CATEGORIES.contains(&o.as_str()) && attacks.iter().all(|a| a.category != o.as_str()))
            .cloned()
            .collect(),
    };
    for r in results {
        let (result, seconds) = r?;
        report.attacks.push(result);
        report.seconds += seconds;
    }
    if let Some(first) = report.attacks.first_mut() {
        for (sc, p) in calm.iter().map(|(i, p)| (&m.scenarios[*i], p)) {
            let own = joints(stand).flat_map(|(j, link)| beyond(m, j, link, &p.motion, None));
            first.findings.extend(own.map(|d| Diag {
                code: "R013".into(),
                message: format!("without any attack, in `{}`: {}", sc.name, d.message),
                ..d
            }));
        }
    }
    report.host_seconds = started.elapsed().as_secs_f64();
    Ok(report)
}

fn play(stand: &Stand, sc: &MachineScenario, cancel: &AtomicBool) -> Result<Played, Diag> {
    let at = |_: f64| if cancel.load(Ordering::Relaxed) { Err(interrupted()) } else { Ok(()) };
    let run = stand.start(Fidelity::Fast).and_then(|mut s| stand.play_while(&mut s, sc, &RunOptions::default(), &at));
    run.map_err(|e| Diag { message: format!("scenario `{}`: {}", sc.name, e.message), ..e })
}

/// What fails without any attack says nothing about one.
fn unfit(sc: &MachineScenario, p: &Played) -> Option<Diag> {
    let missed: Vec<&CheckResult> = p.checks.iter().flatten().filter(|c| !c.passed).collect();
    let first = missed.first()?;
    let text = format!("`{}` fails without any attack: `{}`, seen: {}", sc.name, first.text, first.measured);
    Some(Diag::error("R012", text).at_opt(first.span.as_ref()).help(format!("mend it first; `nihilo sim {}` shows it", sc.name)))
}

/// Where a scenario takes joints and rods beyond what the source allows them. Only an error is a failure.
pub fn overdriven(m: &Machine, moving: &Moving, motion: &Motion) -> Vec<Diag> {
    let one = |(j, link)| {
        let mut all = beyond(m, j, link, motion, None);
        all.extend(jolted(m, j, link, motion));
        all.into_iter().map(|d| Diag { code: "J027".into(), ..d }).collect::<Vec<_>>()
    };
    joints_of(m, moving).flat_map(one).chain(m.rods.iter().zip(&motion.rods).flat_map(|(r, pulls)| broken(r, &motion.at, pulls))).collect()
}

/// A rod that is drawn or pushed harder than it bears, or pushed until it bends aside. It needs no time for either.
fn broken(r: &Rod, at: &[f64], pulls: &[f64]) -> Option<Diag> {
    let most = |f: fn(f64) -> f64| at.iter().zip(pulls).map(|(t, v)| (*t, f(*v))).max_by(|a, b| a.1.total_cmp(&b.1));
    let (hardest, pushed) = (most(f64::abs)?, most(|v| -v)?);
    let newton = |v: f64| short(v, Unit::Newton);
    let told = |(t, value): (f64, f64), limit: f64, text: String, help: &str| {
        let data = json!({ "value": value, "limit": limit, "what": "rod", "at": t });
        let text = format!("at {} `rod {}` {text}", short(t, Unit::Second), r.name);
        Some(Diag::error("J049", text).at_opt(r.origin.as_ref()).about(&r.name).data(data).help(help))
    };
    if let Some(force) = r.force.filter(|f| hardest.1 > f * SLACK) {
        let text = format!("has to bear {}, and bears {}", newton(hardest.1), newton(force));
        return told(hardest, force, text, "a stronger rod and ends, a longer lever where it ends, or softer motion");
    }
    let euler = r.bends().filter(|e| pushed.1 > e * SLACK)?;
    let text = format!("is pushed with {}, and bends aside under {}", newton(pushed.1), newton(euler));
    told(pushed, euler, text, "a thicker or a shorter one, or softer motion")
}

/// A blow through a gear, shorter than what [`beyond`] tells. How hard it is depends on how far the gear gives way.
fn jolted(m: &Machine, joint: JointId, link: usize, motion: &Motion) -> Option<Diag> {
    let j = &m.joints[joint];
    let (drive, limit) = (j.drive.as_ref()?, j.max_torque?);
    let torque = &motion.links[link].torque;
    let (at, most) = motion.at.iter().zip(torque).map(|(t, v)| (*t, v.abs())).max_by(|a, b| a.1.total_cmp(&b.1))?;
    if most <= limit * SLACK || lasting(&motion.at, torque, j.max_torque).is_some() {
        return None;
    }
    let slides = j.kind == JointKind::Slide;
    let push = |v: f64| short(v, if slides { Unit::Newton } else { Unit::NewtonMetre });
    let text = format!("at {} the gear of {} gets a blow of {}, it may bear {}", short(at, Unit::Second), j.name, push(most), push(limit));
    let data = json!({ "value": most, "limit": limit, "what": "blow", "at": at });
    let told = |d: Diag, help: &str| Some(d.at_opt(j.origin.as_ref()).about(&j.name).data(data).help(help));
    if drive.stiffness.is_some() {
        told(Diag::error("J027", text), "slower, softer, or stop before the joint runs against something; a gear that bears more")
    } else {
        let example = if slides { "`stiffness 100000N/m`" } else { "`stiffness 500Nm/rad`" };
        let help = format!(
            "the source says no `stiffness`, so the gear is taken as rigid and nobody can tell how hard the blow really is: say it behind `drive`, such as {example}"
        );
        told(Diag::warning("J027", format!("{text}, if it does not give way at all")), &help)
    }
}

/// The joints that move, each with its link of the bodies.
fn joints(stand: &Stand) -> impl Iterator<Item = (JointId, usize)> {
    joints_of(&stand.whole.machine, &stand.moving)
}

fn joints_of<'a>(m: &'a Machine, moving: &'a Moving) -> impl Iterator<Item = (JointId, usize)> + 'a {
    moving.joints.iter().copied().enumerate().filter(|(j, _)| m.joints[*j].kind != JointKind::Fixed)
}

/// When a joint gets to its highest speed, and how fast that is.
fn fastest(motion: &Motion, link: usize) -> (f64, f64) {
    let speed = &motion.links[link].speed;
    let most = speed.iter().fold(0.0, |a: f64, v| a.max(v.abs()));
    let first = speed.iter().position(|v| v.abs() >= most * FAST);
    (first.map_or(0.0, |i| motion.at[i]), most)
}

/// 1 mrad/s, or 1 mm/s: less counts as standing still.
const MOVES: f64 = nihilo_ir::machine::REST_SPEED;

/// The attacks in the scenarios that were watched, and those that have nothing to do with one.
fn list(stand: &Stand, calm: &[(usize, Played)]) -> Vec<Attack> {
    let m = &stand.whole.machine;
    let mut out = Vec::new();
    for (scenario, sc, p) in calm.iter().map(|(i, p)| (*i, &m.scenarios[*i], p)) {
        let mut add = |category, what, name: String, at| {
            out.push(Attack { name: format!("{category} {name} in {}", sc.name), category, scenario, at, what });
        };
        let peaks: Vec<(JointId, f64, f64)> =
            joints(stand).map(|(j, link)| (j, fastest(&p.motion, link))).map(|(j, (t, v))| (j, t, v)).collect();
        // Speeds of hinges and slides have no common measure but their own limits.
        let share = |(j, _, v): &(JointId, f64, f64)| v / m.joints[*j].max_speed.unwrap_or(1.0);
        let busiest = peaks.iter().filter(|p| p.2 > MOVES).max_by(|a, b| share(a).total_cmp(&share(b)));
        // Where nothing moves, right when something is done.
        let last = sc.steps.iter().map(|s| s.at).filter(|at| *at < sc.duration).fold(0.0, f64::max);
        let worst = busiest.map_or(last, |p| p.1);
        for (c, cable) in m.cables.iter().enumerate() {
            add("cable", What::Cable(c, None), cable.name.clone(), worst);
            for (i, wire) in cable.wires.iter().enumerate() {
                let contact = m.contact(&cable.from, wire.from);
                add("wire", What::Cable(c, Some(i)), format!("{}.{contact}", cable.name), worst);
            }
            add("loose", What::Loose(c), cable.name.clone(), worst);
        }
        for (j, at, _) in peaks.iter().filter(|p| p.2 > MOVES) {
            add("block", What::Block(*j), m.joints[*j].name.clone(), *at);
        }
        for (s, stop) in m.stops.iter().enumerate() {
            add("stop", What::Stop(s), stop.name.clone(), worst);
        }
    }
    let mad = |(s, stop): (StopId, &Stop)| Attack { name: mad::name(stop), category: "mad", scenario: 0, at: 0.0, what: What::Mad(s) };
    out.extend(m.stops.iter().enumerate().map(mad));
    out
}

/// The scenarios that these attacks are about: a single one says so at the end of its name.
fn spoken_of(m: &Machine, only: &[String]) -> Vec<usize> {
    let of = |name: &String| m.scenarios.iter().position(|sc| name.ends_with(&format!(" in {}", sc.name)));
    match only.iter().map(of).collect::<Option<BTreeSet<usize>>>() {
        Some(some) if !some.is_empty() => some.into_iter().collect(),
        _ => (0..m.scenarios.len()).collect(),
    }
}

fn select(mut all: Vec<Attack>, only: &[String]) -> Result<Vec<Attack>, Diags> {
    for wanted in only {
        if CATEGORIES.contains(&wanted.as_str()) || all.iter().any(|a| a.name == *wanted) {
            continue;
        }
        let names = CATEGORIES.into_iter().chain(all.iter().map(|a| a.name.as_str()));
        let help = closest(wanted, names).map_or("`nihilo redteam --list` names them".to_string(), |c| format!("did you mean `{c}`?"));
        return Err(Diag::error("E040", format!("there is no attack `{wanted}` on this machine")).help(help).into());
    }
    all.retain(|a| only.is_empty() || only.iter().any(|o| *o == a.name || o == a.category));
    Ok(all)
}

/// The scenario with the attack in it. After a loose cable only what is promised for later counts, and that a little later;
/// after a stop what the source says that it cuts.
fn attacked(m: &Machine, a: &Attack) -> MachineScenario {
    let mut sc = m.scenarios[a.scenario].clone();
    let action = match a.what {
        What::Cable(cable, wire) => MachineAction::Cut { cable, wire, hold: None },
        What::Loose(cable) => MachineAction::Cut { cable, wire: None, hold: Some(LOOSE) },
        What::Block(joint) => MachineAction::Block { joint, hold: None },
        What::Stop(stop) | What::Mad(stop) => MachineAction::Stop { stop },
    };
    // Whatever else the scenario does at that moment comes first.
    let place = sc.steps.partition_point(|s| s.at <= a.at);
    sc.steps.insert(place, MachineStep { at: a.at, action });
    sc.duration = sc.duration.max(a.at + if matches!(a.what, What::Block(_)) { AFTER_BLOCK } else { AFTER });
    match a.what {
        What::Loose(_) => {
            sc.duration += LOOSE + RECOVERY;
            sc.expects.retain_mut(|e| later(&mut e.check, a.at));
        }
        What::Stop(stop) => {
            let stop = &m.stops[stop];
            // Whoever pulls the button out again in the scenario does not do so here: the stop is to last.
            sc.steps.retain(|s| match &s.action {
                MachineAction::Unit { unit, action: Action::Set { part, .. } | Action::Pulse { part, .. } } => {
                    s.at <= a.at || (*unit, *part) != (stop.unit, stop.part)
                }
                _ => true,
            });
            sc.expects = Vec::new();
            for cut in &stop.cuts {
                let check = Expectation::Volts { net: cut.net, range: cut.range, from: a.at + stop.within, to: sc.duration };
                let check = MachineExpectation::Unit { unit: cut.unit, check };
                sc.expects.push(MachineExpect { check, text: m.net_name(cut.unit, cut.net), origin: stop.origin.clone() });
            }
        }
        _ => {}
    }
    sc
}

/// Whether an expectation says something about the time after a loose cable, and then only about that.
fn later(e: &mut MachineExpectation, at: f64) -> bool {
    let sound = at + LOOSE + RECOVERY;
    let window = |from: &mut f64, to: f64| {
        *from = from.max(sound);
        *from < to
    };
    let deadline = |by: &mut f64| {
        let after = *by > at;
        *by += LOOSE + RECOVERY;
        after
    };
    match e {
        MachineExpectation::Unit { check, .. } => match check {
            Expectation::Received { by, .. } => deadline(by),
            Expectation::Lit { by, .. } | Expectation::Color { by, .. } => by.as_mut().is_none_or(deadline),
            Expectation::Shows { by, .. } => by.as_mut().is_none_or(deadline),
            other => other.window_mut().is_some_and(|(from, to)| window(from, *to)),
        },
        MachineExpectation::Motion { from, to, .. }
        | MachineExpectation::Stands { from, to, .. }
        | MachineExpectation::Touch { from, to, .. }
        | MachineExpectation::Bears { from, to, .. } => window(from, *to),
        MachineExpectation::MotionBy { by, .. }
        | MachineExpectation::StandsBy { by, .. }
        | MachineExpectation::TouchBy { by, .. }
        | MachineExpectation::BearsBy { by, .. }
        | MachineExpectation::Rest { by, .. } => deadline(by),
        MachineExpectation::Temperature { .. } | MachineExpectation::Sees { .. } | MachineExpectation::SeesBy { .. } => false,
    }
}

fn judge(stand: &Stand, calm: &Played, a: &Attack, cancel: &AtomicBool) -> Result<(AttackResult, f64), Diag> {
    let m = &stand.whole.machine;
    let mut out = AttackResult {
        name: a.name.clone(),
        category: a.category.into(),
        verdict: Verdict::Unharmed,
        // Whoever cuts a cable for good has to bring a new one. All others go on, or stand still as they should.
        tolerated: if matches!(a.what, What::Loose(_)) { Verdict::Recovered } else { Verdict::Stuck },
        judged_by: None,
        also_in: Vec::new(),
        words: Vec::new(),
        findings: Vec::new(),
        reproduce: format!("nihilo redteam '{}'", a.name),
        waves: Vec::new(),
        at: a.at,
    };
    let sc = attacked(m, a);
    let p = match play(stand, &sc, cancel) {
        Ok(p) => p,
        Err(e) if e.code == "T011" => return Err(e),
        Err(e) => {
            out.verdict = Verdict::Unknown;
            out.tolerated = Verdict::Recovered;
            out.findings.push(Diag::error("R007", e.message));
            return Ok((out, 0.0));
        }
    };
    let mut harm = loads(stand, &calm.report, &p.report);
    for (j, link) in joints(stand) {
        harm.extend(beyond(m, j, link, &p.motion, Some(&calm.motion)));
    }
    let breaks =
        |p: &Played| -> Vec<Diag> { m.rods.iter().zip(&p.motion.rods).filter_map(|(r, pulls)| broken(r, &p.motion.at, pulls)).collect() };
    let before = breaks(calm);
    harm.extend(breaks(&p).into_iter().filter(|d| before.iter().all(|b| b.subject != d.subject)));
    let missed: Vec<&CheckResult> = p.checks.iter().flatten().filter(|c| !c.passed).collect();
    match a.what {
        What::Stop(s) => {
            let stop = &m.stops[s];
            harm.extend(missed.iter().map(|c| {
                let text = format!("{} is not cut within {}: seen {}", c.text, short(stop.within, Unit::Second), c.measured);
                Diag::error("R016", text).at_opt(stop.origin.as_ref()).about(&c.text)
            }));
            let left: Vec<Diag> = joints(stand).filter_map(|(j, link)| left_of(m, s, j, link, &p.motion, a.at)).collect();
            // That the others stand still does not make this one unharmed.
            if left.iter().any(|f| !f.is_error()) {
                (out.verdict, out.tolerated) = (Verdict::Unknown, Verdict::Unknown);
            }
            harm.extend(left);
        }
        What::Loose(cable) => {
            out.findings.extend(missed.iter().map(|c| not_back(m, cable, a.at, c)));
            if !missed.is_empty() {
                out.verdict = Verdict::Stuck;
            } else if sc.expects.is_empty() {
                // Nothing is promised for the time after it.
                (out.verdict, out.tolerated) = (Verdict::Unknown, Verdict::Unknown);
            }
        }
        _ if !missed.is_empty() => out.verdict = Verdict::Stuck,
        _ => {}
    }
    if harm.iter().any(Diag::is_error) {
        out.verdict = Verdict::Damaged;
    }
    out.findings.extend(harm);
    Ok((out, p.report.seconds))
}

fn short(v: f64, unit: Unit) -> String {
    format_si(format!("{v:.3e}").parse().unwrap_or(v), unit)
}

fn not_back(m: &Machine, cable: CableId, at: f64, c: &CheckResult) -> Diag {
    let name = &m.cables[cable].name;
    let text = format!(
        "`{name}` was loose for {} at {}, and the machine does not go on: expected {}; seen: {}",
        short(LOOSE, Unit::Second),
        short(at, Unit::Second),
        c.text.strip_prefix("expect ").unwrap_or(&c.text),
        c.measured
    );
    let help = "a device that lost its supply or its partner has to begin again by itself, and to be asked again";
    Diag::error("R017", text).at_opt(c.span.as_ref()).about(name).help(help)
}

/// What goes beyond the ratings of parts, and does not do so anyway.
fn loads(stand: &Stand, calm: &SimReport, hit: &SimReport) -> Vec<Diag> {
    let d = &stand.whole.design;
    let of = |r: &SimReport| r.nodes.iter().flat_map(|n| overloads(d, n)).collect::<Vec<Overload>>();
    let before = of(calm);
    let known = |o: &Overload| before.iter().any(|b| (&b.subject, b.what) == (&o.subject, o.what) && o.value.abs() < b.value.abs() * WORSE);
    let told = |o: Overload| {
        let data = json!({ "what": o.what, "value": o.value, "limit": o.limit });
        Diag::error("R003", o.message()).at_opt(d.parts[o.part].origin.as_ref()).about(&o.subject).data(data)
    };
    of(hit).into_iter().filter(|o| !known(o)).map(told).collect()
}

/// Where a value is beyond its limit for long enough: from when until when, and the most it was.
fn lasting(at: &[f64], values: &[f64], limit: Option<f64>) -> Option<(f64, f64, f64)> {
    let limit = limit? * SLACK;
    let mut worst: Option<(f64, f64, f64)> = None;
    let mut now: Option<(f64, f64, f64)> = None;
    for (t, v) in at.iter().zip(values).map(|(t, v)| (*t, v.abs())) {
        now = (v > limit).then(|| now.map_or((t, t, v), |(from, _, most)| (from, t, v.max(most))));
        if let Some(n) = now.filter(|n| n.1 - n.0 >= LASTING)
            && worst.is_none_or(|w| n.2 > w.2)
        {
            worst = now;
        }
    }
    worst
}

/// Work that a gear does to its joint in this time, J: at every moment, counted from the first.
fn work(motion: &Motion, link: usize, from: f64, to: f64) -> impl Iterator<Item = f64> {
    let t = &motion.links[link];
    let moments = (1..motion.at.len()).filter(move |i| motion.at[i - 1] >= from && motion.at[*i] <= to);
    // The torque is that of the step that ends here.
    let steps = moments.map(|i| t.torque[i] * (t.speed[i] + t.speed[i - 1]) / 2.0 * (motion.at[i] - motion.at[i - 1]));
    steps.scan(0.0, |sum, w| {
        *sum += w;
        Some(*sum)
    })
}

/// A joint that is faster than it may be, or whose gear gives more than it may. `calm`: that motion is not told again.
fn beyond(m: &Machine, joint: JointId, link: usize, motion: &Motion, calm: Option<&Motion>) -> Vec<Diag> {
    let j = &m.joints[joint];
    let slides = j.kind == JointKind::Slide;
    let speed = |v: f64| match slides {
        true => format!("{:.0} mm/s", v * 1e3),
        false => format!("{:.0} deg/s", v.to_degrees()),
    };
    let push = |v: f64| short(v, if slides { Unit::Newton } else { Unit::NewtonMetre });
    let told = |severity: fn(&str, String) -> Diag, text: String, value: f64, limit: f64, help: &str| {
        let data = json!({ "value": value, "limit": limit, "what": "joint" });
        severity("R015", text).at_opt(j.origin.as_ref()).about(&j.name).data(data).help(help)
    };
    let mut out = Vec::new();
    let track = &motion.links[link];
    let again = |values: fn(&nihilo_native::Track) -> &Vec<f64>, limit| {
        calm.is_some_and(|c| lasting(&c.at, values(&c.links[link]), limit).is_some())
    };
    if let (Some((from, to, most)), Some(limit)) = (lasting(&motion.at, &track.speed, j.max_speed), j.max_speed)
        && !again(|t| &t.speed, j.max_speed)
    {
        let gave = work(motion, link, from, to).last().unwrap_or(0.0);
        let text = format!("{} reaches {}, it may {}", j.name, speed(most), speed(limit));
        out.push(if j.drive.is_some() && gave > 0.0 {
            let help = "its own drive pushes it: the firmware has to notice that nobody commands it, or that it runs away";
            told(Diag::error, format!("{text}, and its drive still pushes"), most, limit, help)
        } else {
            let help = "nothing drives it, it falls or is moved: a brake, a drive that damps, or a counterweight keeps it slower";
            told(Diag::warning, text, most, limit, help)
        });
    }
    if let (Some((_, _, most)), Some(limit)) = (lasting(&motion.at, &track.torque, j.max_torque), j.max_torque)
        && !again(|t| &t.torque, j.max_torque)
    {
        let text =
            format!("the drive of {} gives {} for more than {}, it may {}", j.name, push(most), short(LASTING, Unit::Second), push(limit));
        out.push(told(Diag::error, text, most, limit, "limit the current or the torque in the firmware, not only the position"));
    }
    out
}

/// The units at which a stop takes something away, also through a cable.
fn reached(m: &Machine, stop: &Stop) -> BTreeSet<UnitId> {
    let net = |unit: UnitId, p: PinRef| {
        let d = m.design(unit);
        d.parts[p.part].pins[p.pin].filter(|n| *n != d.ground).map(|n| (unit, n))
    };
    let mut nets: Vec<(UnitId, NetId)> = stop.cuts.iter().map(|c| (c.unit, c.net)).collect();
    let mut at = 0;
    while let Some(&here) = nets.get(at) {
        at += 1;
        for (cable, w) in m.cables.iter().flat_map(|c| c.wires.iter().map(move |w| (c, w))) {
            let (Some(a), Some(b)) = (net(cable.from.unit, w.from), net(cable.to.unit, w.to)) else { continue };
            let there = if a == here {
                b
            } else if b == here {
                a
            } else {
                continue;
            };
            if !nets.contains(&there) {
                nets.push(there);
            }
        }
    }
    nets.into_iter().map(|(unit, _)| unit).collect()
}

/// What a stop leaves of a drive. One that it reaches may give back what its rotor holds, and nothing more. One that has a stop of
/// its own is judged there. One that no stop reaches is looked at as well: somebody who presses this expects that it stands.
fn left_of(m: &Machine, stop: StopId, joint: JointId, link: usize, motion: &Motion, at: f64) -> Option<Diag> {
    let (stops, stop, j) = (&m.stops, &m.stops[stop], &m.joints[joint]);
    let drive = j.drive.as_ref()?;
    let mine = reached(m, stop).contains(&drive.unit);
    if !mine && stops.iter().any(|s| reached(m, s).contains(&drive.unit)) {
        return None;
    }
    let from = at + stop.within;
    let speed = motion.read_at(&motion.links[link].speed, from);
    let stored = rotor(m, drive).unwrap_or(0.0) * (drive.ratio * speed).powi_(2) / 2.0;
    let gave = work(motion, link, from, f64::INFINITY).fold(0.0, f64::max);
    let torque = j.max_torque.unwrap_or_else(|| motion.links[link].torque.iter().fold(0.0, |a: f64, t| a.max(t.abs())));
    let told = |severity: fn(&str, String) -> Diag, text: String, help: &str| {
        Some(severity("R016", text).at_opt(stop.origin.as_ref()).about(&j.name).help(help))
    };
    if gave > stored + torque * LEFT {
        let text = format!(
            "the drive of {} works on after `{}`: {} since {}, its rotor held {}",
            j.name,
            stop.name,
            joules(gave),
            short(from, Unit::Second),
            joules(stored)
        );
        if mine {
            return told(Diag::error, text, "what the stop cuts has to take the current from this drive");
        }
        let help = "let the stop cut what this drive lives on, and say so in its `cuts`; or give the drive a stop of its own";
        return told(Diag::error, format!("{text}; no stop cuts anything at it"), help);
    }
    let moved = work(motion, link, at - AFTER, at).fold(0.0, |a: f64, w| a.max(w.abs()));
    if mine || moved > torque * LEFT {
        return None;
    }
    let text =
        format!("not judged: no stop cuts anything at the drive of {}, and it did not work when `{}` was pressed", j.name, stop.name);
    told(Diag::note, text, "press the stop in a scenario in which this drive works, or let the stop cut what it lives on")
}

fn joules(v: f64) -> String {
    if v < 1.0 { format!("{:.3} J", v) } else { format!("{v:.1} J") }
}
