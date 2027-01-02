//! Whether a machine passes that is too large to be computed in full in minutes: it moves with joints of a few numbers each, and then the seconds that
//! pressed them hardest are played by the full joint, with its circuit and firmware. The others are the same joints and were pressed less.

mod judge;
mod lead;

use crate::Context;
use crate::dressed::Wardrobe;
use crate::hits::Hits;
use crate::sim::{Moved, motion_table, short, travels};
use crate::view::runs::{By, moved};
use crate::watch::{self, Read, Set, Told, set_up};
use judge::judge;
use lead::{Led, Machinery, lead};
use nihilo_ir::machine::{
    JointKind, Machine, MachineAction, MachineExpect, MachineExpectation, MachineScenario, Motion as Quantity, Object, Stance,
};
use nihilo_ir::{CheckResult, Diag, Diags, Fidelity, Range, Severity, SimReport};
use nihilo_lang::{CompiledMachine, MachineProject};
use nihilo_motion::machine::{Moving, rotor};
use nihilo_motion::watch::{BEYOND, Course, Member, Samples, Seen, Sort};
use nihilo_native::{Motion, Press, Track};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Seconds of all boards with a program together that are played in full without being asked for: some minutes on four cores.
const MINUTES: f64 = 20.0;
/// Around the moment that pressed a joint hardest, s.
const AROUND: f64 = 0.5;
/// Steps between two moments that are looked at: a millisecond.
const EVERY: usize = 2;
/// How far a link of the machine of a few numbers may stand from where the full one has it, m and rad. An estimate: the hand of
/// `examples/arm6` was 1 mm off and none of its joints more than half a degree.
const PLACE: f64 = 0.01;
const TILT: f64 = 2.0 * std::f64::consts::PI / 180.0;
/// And by what share something presses more or less on something. An estimate, as the play in a gear takes a part of what a finger gives.
const PRESSES: f64 = 0.1;

/// Whether every joint that the scenario orders about has a board that hears it.
fn has_boards(m: &Machine, sc: &MachineScenario) -> bool {
    sc.steps.iter().all(|s| match &s.action {
        MachineAction::Go { .. } => m.commands.is_some(),
        MachineAction::Follow { .. } | MachineAction::LetGo => false,
        _ => true,
    })
}

/// Which of them are played with a few numbers. `whole`: none.
pub fn chosen(m: &Machine, scenarios: &[&MachineScenario], whole: bool) -> Result<Vec<bool>, Diag> {
    let programs = m.units.iter().map(|u| m.designs[u.design].firmware.len()).sum::<usize>() as f64;
    let one = |sc: &&MachineScenario| {
        let boards = has_boards(m, sc);
        if whole && !boards {
            let text = format!("{} cannot be played in full: it moves joints that have no board yet", sc.name);
            return Err(Diag::error("T002", text).at_opt(sc.origin.as_ref()).help("without `--whole` its hardest seconds are"));
        }
        Ok(!boards || (!whole && watch::ordered(sc) && programs * sc.duration > MINUTES))
    };
    scenarios.iter().map(one).collect()
}

/// The machine and what orders it about, read once for all scenarios.
pub struct Quick<'a> {
    root: &'a Path,
    project: &'a MachineProject,
    c: &'a CompiledMachine,
    m: &'a Machine,
    moving: Moving,
    set: Set,
    cache: PathBuf,
}

/// What came of one scenario.
pub struct Answer {
    pub run: SimReport,
    pub more: Moved,
    pub diags: Diags,
    /// Lines under the verdict.
    pub text: String,
    pub table: String,
    pub film: Option<String>,
    pub result: Value,
}

/// Joints that are the same thing told in the same way: whatever one of them bears the others do.
struct Kind {
    joints: Vec<usize>,
    /// Which joint and when, and by what it was pressed there.
    picked: Vec<Pick>,
}

#[derive(Clone, Copy)]
struct Pick {
    joint: usize,
    at: f64,
    what: &'static str,
    /// Of what its numbers were made for.
    share: f64,
}

impl Pick {
    fn told(&self) -> &'static str {
        match self.what {
            "motor" => "what its motor may give",
            "gear" => "the torque at its gear that its numbers were made for",
            "speed" => "the speed that its numbers were made for",
            "volts" => "the volts that its numbers were made for",
            _ => "what it bears, for it gave less",
        }
    }
}

/// The greatest of a curve, and its moment.
fn most(at: &[f64], curve: &[f64]) -> (f64, f64) {
    at.iter().zip(curve).fold((0.0, at.first().copied().unwrap_or(0.0)), |m, (t, x)| if x.abs() > m.0 { (x.abs(), *t) } else { m })
}

impl<'a> Quick<'a> {
    pub fn new(project: &'a MachineProject, c: &'a CompiledMachine, m: &'a Machine, names: &[String]) -> Result<Quick<'a>, Diags> {
        let root = project.root.as_path();
        let told = Told::load(root)?;
        let (moving, wrong) = Moving::new(m, |d| rotor(m, d));
        if wrong.has_errors() {
            return Err(wrong);
        }
        let set = set_up(root, &Read { machine: m, moving: &moving }, &told, names)?;
        let wrong = set.show.check();
        if wrong.has_errors() {
            return Err(wrong);
        }
        let cache = std::env::var_os("NIHILO_CACHE").map_or_else(|| root.join("build/cache"), PathBuf::from);
        Ok(Quick { root, project, c, m, moving, set, cache })
    }

    fn kinds(&self, set: &Set, seen: &Seen) -> Vec<Kind> {
        let mut all: BTreeMap<String, Kind> = BTreeMap::new();
        for (k, j) in set.show.joints.iter().enumerate() {
            let source = &self.m.joints[set.joints[k]];
            let defines = source.drive.as_ref().map(|d| {
                let carried = j.numbers.alone.iter().flat_map(|a| &a.carries);
                carried.filter_map(|name| self.m.units[d.unit].defines.get(name)).collect::<Vec<_>>()
            });
            let gear = source.drive.as_ref().map(|d| (d.ratio, d.efficiency, d.stiffness, d.backlash));
            let same = format!(
                "{:?} {:?} {:?} {:?} {defines:?} {gear:?} {:?} {:?} {:?}",
                set.numbers[k], j.numbers.ratio, set.gears[k], j.stiffness, source.max_speed, source.max_torque, j.volts
            );
            all.entry(same).or_insert_with(|| Kind { joints: Vec::new(), picked: Vec::new() }).joints.push(k);
        }
        let mut all: Vec<Kind> = all.into_values().collect();
        all.sort_by_key(|x| x.joints[0]);
        for kind in &mut all {
            let hardest = |what: &'static str, curve: fn(&Course) -> &Vec<f64>, made_for: fn(&Member) -> f64| {
                let of = |k: &usize| {
                    let (x, at) = most(&seen.at, curve(&seen.joints[*k]));
                    Pick { joint: *k, at, what, share: x / made_for(&set.show.joints[*k]) }
                };
                kind.joints.iter().map(of).reduce(|a, b| if b.share > a.share { b } else { a })
            };
            // What goes down presses its gear hardest, and its motor hardly: the gear itself holds part of it. So each is asked for.
            let motor = |j: &Member| match &j.numbers.sort {
                Sort::Drive(d) => d.able.min(j.stiffness.most),
                Sort::Servo(_) => j.numbers.within.torque,
            };
            let all = [
                hardest("motor", |c| &c.torque, motor),
                hardest("gear", |c| &c.geared, |j| j.numbers.within.torque),
                hardest("speed", |c| &c.speed, |j| j.numbers.within.speed),
            ];
            let mut picked: Vec<Pick> = all.into_iter().flatten().collect();
            // Whoever ran out of volts or got too warm was pressed by neither.
            for (i, what) in BEYOND.iter().enumerate().skip(2) {
                // Heat counts as beyond from its first moment on, and tells most when it is greatest.
                let hottest = |k: usize| {
                    let (kelvin, at) = most(&seen.at, &seen.joints[k].warm);
                    let Sort::Drive(d) = &set.show.joints[k].numbers.sort else { return None };
                    (set.show.around + kelvin > d.warm).then_some(at)
                };
                let at = |k: usize, first: f64| if *what == "state" { hottest(k).unwrap_or(first) } else { first };
                let of = |k: &usize| seen.beyond[*k][i].map(|b| Pick { joint: *k, at: at(*k, b.most), what, share: b.worst });
                picked.extend(kind.joints.iter().filter_map(of).reduce(|a, b| if b.share > a.share { b } else { a }));
            }
            for p in picked {
                // Seconds that hold both moments need no second run.
                let known = kind.picked.iter().any(|x| x.joint == p.joint && (x.at - p.at).abs() < 0.8 * AROUND);
                if !known {
                    kind.picked.push(p);
                }
            }
        }
        all
    }

    pub fn play(&self, sc: &MachineScenario, frames: bool, ctx: &mut Context) -> Result<Answer, Diags> {
        let begun = std::time::Instant::now();
        let m = self.m;
        let (_, plan, start) = self.set.plans.iter().find(|p| p.0 == sc.name).ok_or_else(|| {
            Diag::error("B010", format!("{} orders no joint to go anywhere, and the machine has no boards for it", sc.name))
                .at_opt(sc.origin.as_ref())
        })?;
        let mut show = self.set.show.clone();
        start.iter().for_each(|(&j, &at)| show.joints[j].start = at);
        let set = Set { show, plans: Vec::new(), ..self.set.clone() };
        ctx.watch().say(format!("moving through {} with joints of a few numbers", sc.name));
        let program = watch::program(&set.show, &self.cache)?;
        let seen = watch::look(&program, &set.show, plan, Samples { every: EVERY, from: 0.0, to: plan.seconds }, ctx)?;
        let motion = self.motion(&set, &seen);

        let mut diags = Diags::default();
        let mut text = String::new();
        let mut open: Vec<String> = Vec::new();
        let _ = writeln!(
            text,
            "  too large to be computed in full in minutes: {} joints moved as a few numbers each, and in full what pressed them hardest",
            set.show.joints.len()
        );
        let mut judged = Vec::new();
        // For each joint how far the full one was from it, if that was found out.
        let mut near: Vec<Option<f64>> = set.show.joints.iter().map(|j| j.numbers.apart).collect();
        for kind in self.kinds(&set, &seen) {
            let name = |k: &usize| set.show.joints[*k].name.as_str();
            let numbers = &set.show.joints[kind.joints[0]].numbers;
            let hardest = kind.picked.iter().map(|p| p.share).fold(0.0, f64::max);
            let Some(alone) = &numbers.alone else {
                let who = if kind.joints.len() == 1 { name(&kind.joints[0]).to_string() } else { listed(&kind.joints, name) };
                open.push(format!(
                    "{who}, pressed to {:.0} % of what the numbers were made for: nobody can play that joint alone",
                    100.0 * hardest
                ));
                continue;
            };
            let mut seconds = Vec::new();
            for p in &kind.picked {
                let around = Samples { every: 1, from: (p.at - AROUND).max(0.0), to: (p.at + AROUND).min(plan.seconds) };
                seconds.push((p.joint, watch::look(&program, &set.show, plan, around, ctx)?));
            }
            let place = format!("{}-{}", sc.name, name(&kind.joints[0]).replace('/', "-"));
            let answers = judge(self.c, self.root, &set, &seconds, &place, ctx)?;
            for (p, x) in kind.picked.iter().zip(answers) {
                let verdict = if x.passed { "passed" } else { "FAILED" };
                let _ = writeln!(
                    text,
                    "  {verdict}  {} in full from {} to {} s, {:.0} % of {}; {:.2} deg off at most, at {:.3} s",
                    name(&p.joint),
                    short(x.result["from"].as_f64().unwrap_or(0.0)),
                    short(x.result["to"].as_f64().unwrap_or(0.0)),
                    100.0 * p.share,
                    p.told(),
                    x.far.to_degrees(),
                    x.when
                );
                for note in x.notes.iter().filter(|n| !text.contains(n.as_str())).collect::<Vec<_>>() {
                    let _ = writeln!(text, "          {note}");
                }
                diags.extend(x.diags);
                let mut result = x.result;
                (result["pressed_by"], result["share"]) = (json!(p.what), json!(p.share));
                judged.push(result);
            }
            let rest: Vec<usize> = kind.joints.iter().filter(|k| kind.picked.iter().all(|p| p.joint != **k)).copied().collect();
            if !rest.is_empty() {
                let _ = writeln!(
                    text,
                    "          not {}: the same drive{}, turned slower and pressed less",
                    listed(&rest, name),
                    if rest.len() == 1 { "" } else { "s" }
                );
            }
            for k in &kind.joints {
                near[*k] = near[*k].or(Some(alone.follows.to_radians()));
            }
        }
        if seen.unsolved > 0 {
            open.push(format!(
                "{} steps of the motion were not solved to the end, so the way behind the first of them is a guess",
                seen.unsolved
            ));
        }
        // Whoever leads is no joint: its orders were worked out as its firmware is said to.
        let leads = |i: &usize| {
            // Behind a drive the board is part of what is played; a servo has its own, and whoever orders it about is another one.
            let plays = |(j, k): (&Member, &usize)| {
                matches!(j.numbers.sort, Sort::Drive(_)) && m.joints[*k].drive.as_ref().is_some_and(|d| d.unit == *i)
            };
            !m.designs[m.units[*i].design].firmware.is_empty() && !set.show.joints.iter().zip(&set.joints).any(plays)
        };
        let leaders: Vec<usize> = (0..m.units.len()).filter(leads).collect();
        let who = listed(&leaders, |i| m.units[*i].name.as_str());
        let led = if leaders.is_empty() {
            None
        } else {
            match lead(&Machinery { c: self.c, project: self.project, set: &set, moving: &self.moving }, sc, &seen, &leaders, ctx) {
                Ok(led) => Some(led),
                Err(e) if ctx.cancelled() => return Err(e.into()),
                Err(e) => {
                    open.push(format!("whether the program of {who} gives such orders, for it was not played: {}", e.message));
                    None
                }
            }
        };
        if let Some(led) = &led {
            diags.extend(led.diags.clone());
            text += &self.compared(&who, &set, led, sc, &mut diags);
        }
        // Whatever happened to boards happened to those that were played, and the motion is the same.
        open.extend(left_out(m, sc, if led.is_some() { &leaders } else { &[] }));

        let mut checks = Vec::new();
        for e in &sc.expects {
            match self.judged(e, &set, &near, &motion) {
                Ok(check) => checks.push(check),
                Err(why) => match self.told_by(e, &leaders, led.as_ref()) {
                    Some(check) => checks.push(check),
                    None => open.push(format!("{}: {why}", e.text)),
                },
            }
        }
        for what in &open {
            let text = format!("{}: {what}", sc.name);
            diags.push(
                Diag::warning("S049", text)
                    .at_opt(sc.origin.as_ref())
                    .help("`--whole` plays all boards, however long that takes, if there are any"),
            );
        }
        for d in nihilo_lab::overdriven(m, &self.moving, &motion) {
            let mut d = Diag { message: format!("{}: {}", sc.name, d.message), ..d };
            // Without a `drive` in the source it would be taken for one that falls.
            if m.joints.iter().any(|j| j.drive.is_none() && d.subject.contains(&j.name)) {
                d = Diag { severity: Severity::Error, ..d }
                    .help(format!("order it slower in {}, or give the joint a drive that may be faster", watch::FILE));
            }
            diags.push(d);
        }
        let hits = Hits::new(m, &self.moving, self.c.bodies.as_ref());
        diags.extend(hits.notes.clone());
        diags.extend(hits.judge(sc, &motion));
        let run = SimReport {
            scenario: sc.name.clone(),
            fidelity: Fidelity::Fast,
            passed: !diags.has_errors() && checks.iter().all(|c| c.passed),
            seconds: plan.seconds,
            host_seconds: begun.elapsed().as_secs_f64(),
            checks,
            nodes: Vec::new(),
        };
        let more = Moved::new(open, travels(m, &self.moving, &motion));
        let film = if frames {
            let dressed = Wardrobe::new(m, &self.moving, self.c.bodies.as_ref());
            let pictures = Samples { every: watch::EVERY, from: 0.0, to: plan.seconds };
            let pictures = watch::look(&program, &set.show, plan, pictures, ctx)?;
            let film = watch::film(m, &self.moving, &dressed, &set, &pictures);
            Some(crate::film::page(m, &film, &moved(m, By::Quick, &run, &more.open, &film), &diags))
        } else {
            None
        };
        let result = json!({ "moved_with": "a few numbers for each joint", "judged_in_full": judged, "led": led.map(|l| l.result), "unsolved": seen.unsolved, "pace": plan.seconds / seen.took.max(1e-9) });
        Ok(Answer { run, more, diags, text, table: motion_table(m, &self.moving, &motion), film, result })
    }

    /// What there is to say of whoever led: the seconds that were played of the joints are those of its orders only if it has led them there.
    fn compared(&self, who: &str, set: &Set, led: &Led, sc: &MachineScenario, diags: &mut Diags) -> String {
        let mut most = (0.0, 0.0, "", false);
        let mut good = led.passed;
        for ((j, &(far, at)), &which) in set.show.joints.iter().zip(&led.far).zip(&set.joints) {
            let slides = self.m.joints[which].kind == JointKind::Slide;
            let allowed = j.numbers.alone.as_ref().map_or(TILT, |a| a.follows.to_radians());
            let (shown, allowed, unit) =
                if slides { (far * 1e3, PLACE * 1e3, "mm") } else { (far.to_degrees(), allowed.to_degrees(), "deg") };
            if shown > allowed {
                good = false;
                let text = format!(
                    "{}: {who} leads {} {shown:.2} {unit} beside where {} has it, at {at:.3} s, and {allowed} {unit} are allowed",
                    sc.name,
                    j.name,
                    watch::FILE
                );
                let help = "its firmware has other limits or gains than that file says, or it does not go at all: `expect` what it says";
                diags.push(Diag::error("S048", text).about(&j.name).at_opt(sc.origin.as_ref()).help(help));
            }
            if shown > most.0 {
                most = (shown, at, j.name.as_str(), slides);
            }
        }
        let verdict = if good { "passed" } else { "FAILED" };
        let unit = if most.3 { "mm" } else { "deg" };
        format!(
            "  {verdict}  {who} in full from 0 to {} s, with joints of a few numbers; {:.2} {unit} beside at most, {} at {:.3} s\n",
            short(sc.duration),
            most.0,
            most.2,
            most.1
        )
    }

    /// What the run of whoever leads says to an expectation about one of them.
    fn told_by(&self, e: &MachineExpect, leaders: &[usize], led: Option<&Led>) -> Option<CheckResult> {
        let MachineExpectation::Unit { unit, .. } = &e.check else { return None };
        let checks = &led.filter(|_| leaders.contains(unit))?.checks;
        checks.iter().find(|c| c.text == e.text).map(|c| CheckResult { span: e.origin.clone(), ..c.clone() })
    }

    /// The same as the simulation in full tells it.
    fn motion(&self, set: &Set, seen: &Seen) -> Motion {
        let count = seen.at.len();
        let none = || vec![0.0; count];
        let still = |_| Track { angle: none(), speed: none(), torque: none(), pinch: none() };
        let mut links: Vec<Track> = (0..set.show.bodies.links.len()).map(still).collect();
        for (j, c) in set.show.joints.iter().zip(&seen.joints) {
            let track = &mut links[j.link];
            (track.angle, track.speed, track.torque) = (c.angle.clone(), c.speed.clone(), c.geared.clone());
        }
        let base = if self.m.loose.is_some() { seen.base.clone() } else { Vec::new() };
        // Pads that only the machine of a few numbers has stand behind the others.
        let press = |all: &Vec<(usize, usize, f64)>| -> Vec<Press> {
            let known = all.iter().filter(|(pad, ..)| *pad < self.moving.pads.len());
            known.map(|&(pad, block, newtons)| Press { pad, block, newtons }).collect()
        };
        let touch = seen.touch.iter().map(press).collect();
        Motion { at: seen.at.clone(), links, rods: Vec::new(), base, things: seen.things.clone(), touch, unsolved: seen.unsolved }
    }

    /// An expectation holds if it would also hold for whoever is so far beside; the `Err` says why nobody can tell.
    fn judged(&self, e: &MachineExpect, set: &Set, near: &[Option<f64>], motion: &Motion) -> Result<CheckResult, String> {
        let around = match &e.check {
            MachineExpectation::Motion { joint, what: Quantity::Angle | Quantity::Position, .. }
            | MachineExpectation::MotionBy { joint, what: Quantity::Angle | Quantity::Position, .. } => {
                let k = set.joints.iter().position(|j| j == joint);
                k.and_then(|k| near[k]).ok_or("nobody has measured how near the few numbers of that joint are to it")?
            }
            MachineExpectation::Stands { what, .. } | MachineExpectation::StandsBy { what, .. } => match what {
                Stance::Tilt => TILT,
                Stance::Height | Stance::Ahead | Stance::Aside => PLACE,
            },
            // Whether it touches at all nobody has to measure.
            MachineExpectation::Touch { .. } | MachineExpectation::TouchBy { .. } => PRESSES,
            _ => return Err("a machine of a few numbers for each joint does not tell it".into()),
        };
        let with = |by: f64| {
            let mut e = e.clone();
            match &mut e.check {
                MachineExpectation::Motion { range, .. }
                | MachineExpectation::MotionBy { range, .. }
                | MachineExpectation::Stands { range, .. }
                | MachineExpectation::StandsBy { range, .. } => *range = Range::new(range.min + by, range.max - by),
                MachineExpectation::Touch { range: Some(range), .. } | MachineExpectation::TouchBy { range: Some(range), .. } => {
                    *range = Range::new(range.min * (1.0 + by), range.max * (1.0 - by));
                }
                _ => {}
            }
            nihilo_native::judge_motion(self.m, &self.moving, motion, &e)
        };
        let (Some(strict), Some(said), Some(wide)) = (with(around), with(0.0), with(-around)) else {
            return Err("it is not about joints".into());
        };
        if strict.passed || !wide.passed {
            return Ok(said);
        }
        Err(format!("seen was {}, too near to the limit for a machine of a few numbers", said.measured))
    }
}

/// What happens in the scenario and not in a machine of a few numbers.
/// `played`: units that were played with it.
pub fn left_out(m: &Machine, sc: &MachineScenario, played: &[usize]) -> Vec<String> {
    let begins = sc.steps.iter().find(|s| matches!(s.action, MachineAction::Go { .. })).map_or(0.0, |s| s.at);
    let mut out: Vec<String> = Vec::new();
    for (i, s) in sc.steps.iter().enumerate() {
        let what = match &s.action {
            MachineAction::Go { .. } | MachineAction::Follow { .. } | MachineAction::LetGo | MachineAction::Stop { .. } => continue,
            MachineAction::Push { of: Object::Loose(_), .. } => continue,
            // Until the first order the boards are made ready, and here all are awake from the beginning.
            MachineAction::Unit { .. } if s.at < begins => continue,
            MachineAction::Unit { unit, .. } if played.contains(unit) => continue,
            MachineAction::Unit { unit, .. } => {
                let near = |j: Option<usize>| {
                    j.and_then(|j| sc.steps.get(j)).is_some_and(|x| x.at == s.at && matches!(x.action, MachineAction::Go { .. }))
                };
                if near(i.checked_sub(1)) {
                    continue;
                }
                format!("what happens to {}", m.units[*unit].name)
            }
            MachineAction::Ambient { .. } => "the air that changes".into(),
            MachineAction::Cut { cable, .. } => format!("the cut of {}", m.cables[*cable].name),
            MachineAction::Block { joint, .. } | MachineAction::Release { joint } => {
                format!("what holds {}", m.joints[*joint].name)
            }
            MachineAction::Load { joint, .. } => format!("what twists {}", m.joints[*joint].name),
            MachineAction::Pinch { joint, .. } => format!("what lies in the way of {}", m.joints[*joint].name),
            MachineAction::Push { of, .. } => format!("what pushes {}", m.called(*of)),
        };
        let what = format!("{what} at {} s was left out", short(s.at));
        if !out.contains(&what) {
            out.push(what);
        }
    }
    out
}

/// `left_knee, right_knee and 11 more`
fn listed<'n>(joints: &[usize], name: impl Fn(&usize) -> &'n str) -> String {
    let all: Vec<&str> = joints.iter().map(name).collect();
    match all.as_slice() {
        [] => String::new(),
        [one] => one.to_string(),
        [first @ .., last] if first.len() < 4 => format!("{} and {last}", first.join(", ")),
        [a, b, rest @ ..] => format!("{a}, {b} and {} more", rest.len()),
    }
}
