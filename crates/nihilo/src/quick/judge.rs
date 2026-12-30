//! The seconds in which a joint was pressed hardest while the machine moved in a few numbers, given to that joint alone and in full.
//! They become a machine of their own in `build/judge`, which `nihilo sim` plays like any other: nothing is judged here by rules of its own.

use crate::sim::Sim;
use crate::watch::Set;
use crate::weighed::compile_machine;
use crate::{Context, play};
use nihilo_ir::machine::{Drive, Machine, Safe};
use nihilo_ir::{Diag, Diags};
use nihilo_lang::{CompiledMachine, Found, MachineProject, Used};
use nihilo_motion::machine::{Moving, rotor};
use nihilo_motion::servo::Servo;
use nihilo_motion::watch::{Alone, Course, Seen, Sort, Stiffness};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

/// s between two orders, two volts and two loads: what a hub does, and as fine as a scenario needs it.
const TICK: f64 = 2e-3;
/// s from the first order until the watched seconds begin: the joint wakes, and gets to the speed that it had then.
const WAKES: f64 = 0.15;
const RUN_IN: f64 = 0.4;
/// V: smaller changes of the supply are not worth a line.
const VOLT: f64 = 5e-3;
/// One joint in one of its seconds.
pub struct Judged {
    pub passed: bool,
    /// What failed.
    pub diags: Diags,
    /// What else there is to say, a line each.
    pub notes: Vec<String>,
    /// rad: how far it was from where the few numbers had it, and s when.
    pub far: f64,
    pub when: f64,
    pub result: Value,
}

pub fn wrong(what: impl std::fmt::Display) -> Diag {
    Diag::error("B012", what.to_string()).help("`nihilo explain B012` says what a joint needs to be judged alone")
}

/// `firmware/joint-can`: a command for node 1 as a terminal of `world/can-node` takes it.
fn order(place: f64, speed: f64, ahead: f64, s: &Stiffness, counter: usize) -> String {
    let signed = |x: f64| (x * 100.0).round().clamp(-32768.0, 32767.0) as i16;
    let unsigned = |x: f64, by: f64| (x * by).round().clamp(0.0, 65535.0) as u16;
    let mut b = vec![(1 | (counter & 15) << 4) as u8, 1];
    b.extend(((place * 1e6).round() as i32).to_le_bytes());
    b.extend([speed, ahead].iter().flat_map(|x| signed(*x).to_le_bytes()));
    b.extend([unsigned(s.most, 100.0), unsigned(s.kp, 10.0), unsigned(s.kd, 100.0)].iter().flat_map(|x| x.to_le_bytes()));
    let hex: String = b.iter().map(|b| format!("{b:02x}")).collect();
    format!("101##1{hex}\\n")
}

/// A packet to bus servos as `world/serial-node` takes it: 0xFF twice, then what counts for the sum.
fn packet(counts: &[u8]) -> String {
    let sum = counts.iter().fold(0u8, |a, b| a.wrapping_add(*b));
    let hex: String = counts.iter().chain([&!sum]).map(|b| format!("{b:02x}")).collect();
    format!("ffff{hex}")
}

/// Register of the first byte that the hub writes with a goal: place, time, speed, and the share of the volts that it may use.
const GOAL: u8 = 42;
/// K: whoever is warmer than that when its seconds begin, and cannot be made so, is told as cold.
const WARM: f64 = 2.0;
/// s that such a packet for one servo is on the wire: 16 characters of 10 bits at 1 Mbit/s.
const ON_THE_WIRE: f64 = 160e-6;
/// s behind the end in which it is asked how it is, and answers.
const ANSWERS: f64 = 5e-3;
/// Registers that tell how it is at the end: whether its torque is on, and its faults.
const TORQUE: u8 = 40;
const FAULTS: u8 = 65;

/// A goal for servo 1, rad from the middle of its encoder.
fn goal(place: f64, s: &Servo) -> String {
    let steps = (2048.0 + place / std::f64::consts::TAU * s.steps).round().clamp(0.0, 4095.0) as u16;
    let [low, high] = steps.to_le_bytes();
    let [least, most] = ((s.most * 1000.0).round() as u16).to_le_bytes();
    packet(&[0xfe, 13, 0x83, GOAL, 8, 1, low, high, 0, 0, 0, 0, least, most])
}

/// What a servo answered last: 1 while its torque is on, and its faults.
fn last_of_servo(log: &str) -> Option<(u8, u8)> {
    let bytes: Vec<u8> = log.split_whitespace().filter_map(|b| u8::from_str_radix(b, 16).ok()).collect();
    let n = usize::from(FAULTS - TORQUE) + 1;
    let answer = bytes.windows(n + 6).rfind(|w| w[..4] == [0xff, 0xff, 1, n as u8 + 2])?;
    Some((answer[5], answer[4 + n]))
}

/// The last answer of the joint: state and fault, see docs/JOINT.md.
fn last_answer(log: &str) -> Option<(u8, u8)> {
    let line = log.lines().rfind(|l| l.starts_with("181##1"))?;
    let byte = |i: usize| u8::from_str_radix(line.get(6 + 2 * i..8 + 2 * i)?, 16).ok();
    Some((byte(0)? & 15, byte(1)?))
}

/// What the joint alone gets instead of its own gear and limits.
struct Gear {
    ratio: f64,
    efficiency: f64,
    /// rad/s and N m
    speed: Option<f64>,
    torque: Option<f64>,
}

/// The same way of the shaft as seen behind another gear, `by` times slower: circuit and firmware know no more than the shaft.
fn behind(c: &Course, by: f64) -> Course {
    let times = |v: &[f64], x: f64| v.iter().map(|a| a * x).collect();
    Course {
        angle: times(&c.angle, by),
        speed: times(&c.speed, by),
        torque: times(&c.torque, 1.0 / by),
        place: times(&c.place, by),
        pace: times(&c.pace, by),
        ahead: times(&c.ahead, 1.0 / by),
        geared: times(&c.geared, 1.0 / by),
        ..c.clone()
    }
}

/// What the text of the machine alone becomes: `carries` as the watched unit has it, the limits of the watched joint, and the scenario with all
/// that happens.
///
/// `seconds`: how long each scenario lasts, and what happens in it behind what makes the joint ready.
/// `geared`: whether its drive says a `ratio`. `safe`: the word behind which its limits stand.
fn source(
    text: &str,
    alone: &Alone,
    gear: &Gear,
    geared: bool,
    safe: &str,
    defines: &BTreeMap<String, String>,
    seconds: &[(f64, String)],
) -> Result<String, Diag> {
    let mut out = text.to_string();
    let mut put = |key: &str, ends: &[char], value: &str| -> Result<(), Diag> {
        let from = out.find(key).ok_or_else(|| wrong(format!("the machine {} has no `{key}`", alone.machine)))? + key.len();
        let end = out[from..].find(ends).ok_or_else(|| wrong(format!("`{key}` of the machine {} has no end", alone.machine)))?;
        out.replace_range(from..from + end, value);
        Ok(())
    };
    for name in &alone.carries {
        if let Some(value) = defines.get(name) {
            put(&format!("{name}: "), &[',', ')'], value)?;
        }
    }
    let speed = gear.speed.map_or(String::new(), |x| format!("; speed {x}rad/s"));
    let torque = gear.torque.map_or(String::new(), |x| format!("; torque {x}Nm"));
    if geared {
        put("SHAFT ratio ", &['\n'], &format!("{} efficiency {}%", gear.ratio, gear.efficiency * 100.0))?;
    }
    put(&format!("safe {safe}"), &['\n'], &format!("{speed}{torque}"))?;
    let (before, scenario) = out.split_once("\nscenario ").ok_or_else(|| wrong("the joint alone has no scenario"))?;
    let steps = scenario.split_once('{').and_then(|(_, block)| block.trim_end().strip_suffix('}'));
    let steps = steps.ok_or_else(|| wrong("nothing may stand behind the scenario of the joint alone"))?;
    let one = |(i, (lasts, more)): (usize, &(f64, String))| format!("\nscenario {} for {:.0}us {{{steps}{more}}}\n", named(i), lasts * 1e6);
    Ok(seconds.iter().enumerate().map(one).fold(format!("{before}\n"), |all, x| all + &x))
}

fn word_of(safe: Safe) -> &'static str {
    match safe {
        Safe::Coast => "coast",
        Safe::Damp => "damp",
        Safe::Hold => "hold",
        Safe::Brake => "brake",
    }
}

fn named(i: usize) -> String {
    format!("seconds{}", i + 1)
}

/// Mean of a curve over a tick from sample `i` on, `n` samples long.
fn mean(v: &[f64], i: usize, n: usize) -> f64 {
    let part = &v[i.min(v.len() - 1)..(i + n).clamp(1, v.len())];
    part.iter().sum::<f64>() / part.len().max(1) as f64
}

/// How it differs from the drive that is there alone, if it does.
fn unlike(ours: &Drive, alone: &Drive) -> Option<String> {
    let all = [
        ("ratio", ours.ratio, alone.ratio),
        ("efficiency", ours.efficiency, alone.efficiency),
        ("stiffness", ours.stiffness.unwrap_or(0.0), alone.stiffness.unwrap_or(0.0)),
        ("backlash", ours.backlash, alone.backlash),
    ];
    all.iter().find(|x| (x.1 - x.2).abs() > 1e-9 * x.2.abs()).map(|(what, a, b)| format!("its `{what}` is {a}, and {b} there"))
}

/// How the servo of one differs from that of the other.
fn other_part(m: &Machine, ours: &Drive, am: &Machine, alone: &Drive) -> Option<String> {
    let of = |m: &Machine, d: &Drive| {
        let design = m.design(d.unit);
        let mut params = design.parts[d.part].params.clone();
        // Which one it is on its wire, and how somebody has put its horn on.
        params.retain(|name, _| name != "id" && name != "angle");
        (design.def(d.part).name.clone(), params)
    };
    let ((name, params), (other, others)) = (of(m, ours), of(am, alone));
    if name != other {
        return Some(format!("it is a {name}, and {other} there"));
    }
    (params != others).then(|| format!("a parameter of {name} has another value there"))
}

/// rad that it has turned when the watched seconds begin.
fn run_in_way(c: &Course) -> f64 {
    c.pace[0] * (RUN_IN - WAKES) / 2.0
}

/// What it is told, and in which language.
enum Orders<'a> {
    Drive(Stiffness),
    /// s from an order until it is there.
    Servo(&'a Servo, f64),
}

/// How warm its winding is when the watched seconds begin, for a motor that can be told. All of the motor is made as warm: the firmware has only the
/// thermistor in the iron to begin with, and would take the winding for some K cooler than it knew it to be after minutes.
fn begins_warm(c: &Course, alone: &Alone) -> String {
    alone.warm.as_ref().map_or(String::new(), |to| format!("    at 0s set {to} {:.3}\n", c.warm[0].max(0.0)))
}

/// Everything that happens to it, as lines of a scenario. `begins`: when the first order comes.
fn happens(c: &Course, orders: &Orders, alone: &Alone, begins: f64, inertia: f64, step: f64) -> String {
    let (n, zero, mut out) = ((TICK / step).round() as usize, c.angle[0], String::new());
    let moment = |t: f64| format!("{:.0}us", t * 1e6);
    // What has to act beside the gear, so that this disc moves as the joint did.
    let load = |i: usize| {
        let (a, b) = (i.min(c.speed.len() - 1), (i + n).min(c.speed.len() - 1));
        let faster = if b > a { (c.speed[b] - c.speed[a]) / ((b - a) as f64 * step) } else { 0.0 };
        inertia * faster - mean(&c.geared, i + 1, n)
    };
    let (run_in, all) = ((RUN_IN / TICK).round() as usize, c.angle.len().div_ceil(n));
    // Evenly faster from rest, to be at the first place with its speed.
    let speeds_up = RUN_IN - WAKES;
    let gone = run_in_way(c);
    // How far its order is ahead of it by then. Whoever gave all it had was left behind, and would get there on the way while its load still comes on:
    // that one is ordered no further than its torque was.
    let ahead_of_it = match orders {
        Orders::Drive(s) if s.kp * (c.place[0] - zero).abs() > s.most => (c.torque[0] - c.ahead[0]) / s.kp,
        _ => c.place[0] - zero,
    };
    let mut volts = f64::INFINITY;
    for k in 0..run_in + all {
        let at = begins + k as f64 * TICK;
        let (place, speed, ahead, load, supply) = if k < run_in {
            let t = (k as f64 * TICK - WAKES).max(0.0);
            let share = t / speeds_up;
            let faster = c.pace[0] / speeds_up;
            // As above, but with what the gear carries coming on bit by bit.
            let load = if t > 0.0 { inertia * faster - share * mean(&c.geared, 1, n) } else { 0.0 };
            (faster * t * t / 2.0 + share * ahead_of_it, faster * t, share * c.ahead[0], load, c.volts[0])
        } else {
            let i = ((k - run_in) * n).min(c.angle.len() - 1);
            (gone + c.place[i] - zero, c.pace[i], c.ahead[i], load(i), mean(&c.volts, i, n))
        };
        let _ = write!(out, "    at {} {{ load {} {load:.4}Nm", moment(at), alone.joint);
        let told = match orders {
            Orders::Drive(s) => Some(order(place, speed, ahead, s, k)),
            // On the way there as often as a hub does it; then its own goals, below.
            Orders::Servo(s, _) => (k < run_in && k % 5 == 0).then(|| goal(place, s)),
        };
        if let Some(told) = told {
            let _ = write!(out, "; send {} \"{told}\"", alone.orders);
        }
        if (supply - volts).abs() >= VOLT {
            let _ = write!(out, "; set {} {supply:.3}V over {}", alone.supply, moment(TICK));
            volts = supply;
        }
        out.push_str(" }\n");
    }
    if let Orders::Servo(s, late) = orders {
        let mut told = f64::NAN;
        for (i, place) in c.place.iter().enumerate() {
            if *place == told {
                continue;
            }
            let at = begins + RUN_IN + i as f64 * step + (late - ON_THE_WIRE).max(0.0);
            let _ = writeln!(out, "    at {} send {} \"{}\"", moment(at), alone.orders, goal(gone + place - zero, s));
            told = *place;
        }
        let end = begins + RUN_IN + c.place.len() as f64 * step;
        let asks = packet(&[1, 4, 2, TORQUE, FAULTS - TORQUE + 1]);
        let _ = writeln!(out, "    at {} send {} \"{asks}\"", moment(end + ANSWERS / 5.0), alone.orders);
    }
    out
}

/// Joints of `set` that are the same drive with the same orders and limits, each at every step of its seconds. `place`: where in `build/judge` that is kept.
pub fn judge(
    watched: &CompiledMachine,
    root: &Path,
    set: &Set,
    all: &[(usize, Seen)],
    place: &str,
    ctx: &mut Context,
) -> Result<Vec<Judged>, Diags> {
    let (Some(m), Some((k, _))) = (&watched.machine, all.first()) else { return Err(watched.diags.clone()) };
    let k = *k;
    let (j, numbers) = (&set.show.joints[k], &set.numbers[k]);
    let ours = &m.joints[set.joints[k]];
    let shown = numbers.display();
    let Some(alone) = &j.numbers.alone else {
        return Err(wrong(format!("{shown} names no machine in which `{}` stands `alone`", j.name)).into());
    };
    let dir = root.join(numbers).parent().unwrap_or(root).join(&alone.machine);
    let Found::Machine(project) = Found::load(&dir)? else { return Err(wrong(format!("{} is no machine", alone.machine)).into()) };
    let c = compile_machine(&project);
    let mut said = Diags::default();
    c.devices.iter().for_each(|used| said.extend(used.told(&used.compiled.diags)));
    said.extend(c.diags.clone());
    said.0.retain(Diag::is_error);
    let Some(am) = c.machine.as_ref().filter(|_| !said.has_errors()) else { return Err(said) };
    let Some(there) = am.joints.iter().position(|x| x.name == alone.joint) else {
        return Err(wrong(format!("{} has no joint `{}`", alone.machine, alone.joint)).into());
    };
    let Some(its) = &am.joints[there].drive else { return Err(wrong(format!("`{}` has no `drive`", alone.joint)).into()) };
    let same = &am.units[its.unit];
    let none = BTreeMap::new();
    let (mut told, mut defines) = (Vec::new(), &none);
    // `by`: times that the watched joint is slower behind its shaft.
    let (by, efficiency) = match (&ours.drive, set.gears[k]) {
        (Some(drive), _) => {
            if let Some(what) = unlike(drive, its) {
                return Err(wrong(format!("`{}` is not the joint that {} has alone: {what}", j.name, alone.machine)).into());
            }
            let root_of = |used: &Used| std::fs::canonicalize(&used.project.root).ok();
            let unit = &m.units[drive.unit];
            if let Sort::Servo(_) = j.numbers.sort {
                // It is the part that has to be the same, for its board is whoever orders it about.
                if let Some(what) = other_part(m, drive, am, its) {
                    return Err(wrong(format!("`{}` is not the servo that {} has alone: {what}", j.name, alone.machine)).into());
                }
            } else if root_of(&watched.devices[unit.design]) != root_of(&c.devices[same.design]) {
                return Err(wrong(format!("`{}` is moved by {}, and {} has another device", j.name, unit.name, alone.machine)).into());
            }
            if let Sort::Drive(_) = j.numbers.sort {
                defines = &unit.defines;
            }
            if !unit.given.is_empty() {
                let given: Vec<&str> = unit.given.iter().map(|g| g.said.as_str()).collect();
                told.push(format!("in the machine alone: {}", given.join("; ")));
            }
            let others = defines.iter().filter(|(name, value)| !alone.carries.contains(name) && same.defines.get(*name) != Some(value));
            let others: Vec<String> =
                others.map(|(name, value)| format!("{name} {value}, {}", same.defines.get(name).map_or("nothing", |x| x))).collect();
            if !others.is_empty() {
                told.push(format!("set otherwise in the machine and here: {}", others.join("; ")));
            }
            (1.0, its.efficiency)
        }
        (None, Some(gear)) => {
            let there = rotor(am, its).unwrap_or(f64::NAN);
            if ((gear.rotor - there) / there).abs() >= 0.01 || !there.is_finite() {
                let text = format!("the rotor of `{}` has {} kg m2, and that of {} has {there}", j.name, gear.rotor, alone.machine);
                return Err(wrong(text).into());
            }
            let by = gear.ratio.abs() / its.ratio.abs();
            told.push(format!(
                "the machine has no board for it yet: this is {} with a gear of {:.0} % as nobody has built it; it plays the same way of the shaft behind {}:1",
                match j.numbers.sort {
                    Sort::Drive(_) => &am.designs[same.design].name,
                    Sort::Servo(_) => &am.design(its.unit).def(its.part).name,
                },
                gear.efficiency * 100.0,
                its.ratio.abs()
            ));
            (by, gear.efficiency)
        }
        (None, None) => return Err(wrong(format!("nobody says what drives `{}`", j.name)).into()),
    };
    let (moving, _) = Moving::new(am, |d| rotor(am, d));
    let link = &moving.bodies.links[moving.joints[there]];
    let axis = link.joint.axis().map_or([0.0, 0.0, 1.0], |a| a.along);
    let inertia = link.mass.around([0.0; 3], axis);

    let stiffness = Stiffness { kp: j.stiffness.kp / (by * by), kd: j.stiffness.kd / (by * by), most: j.stiffness.most / by };
    let orders = match &j.numbers.sort {
        Sort::Drive(_) => Orders::Drive(stiffness),
        Sort::Servo(s) => Orders::Servo(s, j.late),
    };
    let more = if let Orders::Servo(..) = orders { ANSWERS } else { 0.0 };
    let gear = Gear { ratio: its.ratio, efficiency, speed: ours.max_speed.map(|x| x * by), torque: ours.max_torque.map(|x| x / by) };
    let ready = am.scenarios.iter().find(|s| s.name == "alone").map(|s| s.duration);
    let ready = ready.ok_or_else(|| wrong("the joint alone has no scenario `alone`"))?;
    let from = ready + RUN_IN;
    let mut seconds = Vec::new();
    let mut courses = Vec::new();
    for (k, seen) in all {
        let course = behind(&seen.joints[*k], by);
        let step = if seen.at.len() > 1 { seen.at[1] - seen.at[0] } else { TICK };
        let lasts = from + (seen.at.len() - 1) as f64 * step + more;
        let warm = begins_warm(&course, alone);
        if warm.is_empty() && course.warm[0] > WARM {
            told.push(format!(
                "begins cold, though in the machine its winding was {:.0} K above the air by then: its numbers name no `warm`",
                course.warm[0]
            ));
        }
        seconds.push((lasts, warm + &happens(&course, &orders, alone, ready, inertia, step)));
        courses.push((course, step));
    }
    let failed = |at: &Path, e: std::io::Error| Diag::error("T001", format!("cannot write {}: {e}", at.display()));
    let main = dir.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", main.display())))?;
    let made = source(&text, alone, &gear, matches!(j.numbers.sort, Sort::Drive(_)), word_of(am.joints[there].safe), defines, &seconds)?;
    let shown = format!("build/judge/{place}");
    let place = root.join(&shown);
    std::fs::create_dir_all(place.join("hw")).map_err(|e| failed(&place, e))?;
    nihilo_lang::replace_file(&place.join("hw/main.nhl"), made).map_err(|e| failed(&place, e))?;
    nihilo_lang::replace_file(&place.join("nihilo.toml"), manifest(&project)).map_err(|e| failed(&place, e))?;

    let names: Vec<&str> = all.iter().map(|(k, _)| set.show.joints[*k].name.as_str()).collect();
    ctx.watch().say(format!("playing {} in full", names.join(" and ")));
    let sim = Sim::default().run(&mut Context { dir: place.clone(), progress: ctx.progress, cancel: ctx.cancel.clone() })?;
    let mut out = Vec::new();
    for (i, ((k, seen), (course, step))) in all.iter().zip(&courses).enumerate() {
        let (name, scenario) = (&set.show.joints[*k].name, named(i));
        let run = sim.result["runs"].as_array().and_then(|r| r.iter().find(|r| r["scenario"] == scenario.as_str()));
        let way = place.join(format!("build/sim/{scenario}/motion.csv"));
        let Some(run) = run.filter(|_| !sim.refused && way.is_file()) else { return Err(sim.diags) };
        let table = std::fs::read_to_string(&way).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", way.display())))?;
        let full = play::read(am, &moving, "motion.csv", &table)?.motion;
        let track = &full.links[moving.joints[there]].angle;
        let (mut far, mut when) = (0.0, seen.at[0]);
        for (i, at) in seen.at.iter().enumerate() {
            let off = (full.read_at(track, from + i as f64 * step) + course.angle[0] - course.angle[i] - run_in_way(course)).abs() / by;
            if off > far {
                (far, when) = (off, *at);
            }
        }
        let log = alone.orders.split('/').fold(place.join(format!("build/sim/{scenario}")), |p, part| p.join(part)).with_extension("txt");
        let log = std::fs::read_to_string(log).unwrap_or_default();
        let answer = if let Orders::Drive(_) = orders { last_answer(&log) } else { last_of_servo(&log) };
        let (state, fault) = answer.ok_or_else(|| wrong(format!("{} has not answered once", alone.orders)))?;
        // What is said of another second is not said of this one; what is said of none is said of all.
        let others: Vec<String> = (0..all.len()).filter(|x| *x != i).map(named).collect();
        let its = |d: &&Diag| d.message.contains(&scenario) || !others.iter().any(|o| d.message.contains(o.as_str()));
        let mut diags = Diags::default();
        for d in sim.diags.0.iter().filter(|d| d.is_error()).filter(its) {
            // Its place is in a file of the run, not of the machine that is watched.
            let said = d.message.replace(&format!("{scenario}: "), "");
            diags.push(Diag { message: format!("{name} in full: {said}"), span: None, ..d.clone() });
        }
        let mut say = |what: String| {
            diags.push(
                Diag::error("S048", format!("{name} in full: {what}")).about(name).help(format!("`nihilo -C {shown} sim` plays it again")),
            )
        };
        if far > alone.follows.to_radians() {
            say(format!(
                "it goes {:.2} deg another way than ordered, at {when:.3} s, and {} deg are allowed",
                far.to_degrees(),
                alone.follows
            ));
        }
        if state != 1 || fault != 0 {
            let where_said = if let Orders::Drive(_) = orders { "docs/JOINT.md" } else { "1 is on, and the bits of its register 65" };
            say(format!("at the end it does not run: state {state}, fault {fault}, {where_said}"));
        }
        let passed = diags.0.is_empty() && run["passed"] == true;
        let result = json!({ "joint": name, "passed": passed, "from": seen.at[0], "to": seen.at[seen.at.len() - 1], "radians": far, "at": when,
            "allowed": alone.follows.to_radians(), "state": state, "fault": fault, "run": format!("{shown}/build/sim/{scenario}") });
        out.push(Judged { passed, diags, notes: told.clone(), far, when, result });
    }
    Ok(out)
}

/// The machine alone from another directory: its devices by where they are.
fn manifest(p: &MachineProject) -> String {
    let mut out = String::from("[machine]\nname = \"judge\"\nversion = \"0.0.0\"\n\n[machine.devices]\n");
    for (name, dir) in &p.manifest.devices {
        let at = p.root.join(dir);
        let at = std::fs::canonicalize(&at).unwrap_or(at);
        let _ = writeln!(out, "{name} = {:?}", at.display().to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_order_is_written_as_the_joint_reads_it() {
        let stiffness = Stiffness { kp: 120.0, kd: 3.0, most: 8.0 };
        // docs/JOINT.md: state and counter, version, urad, 0.01 rad/s, 0.01 Nm, 0.01 Nm, 0.1 Nm/rad, 0.01 Nm s/rad, lowest byte first.
        assert_eq!(order(1.0, -2.0, 0.5, &stiffness, 18), "101##1210140420f0038ff32002003b0042c01\\n");
        // The hub of examples/arm6: 1024 steps ahead of the middle with a third of its volts. The sum is the complement of all behind 0xFF 0xFF.
        let file: Value = serde_json::from_str(include_str!("../../../../examples/arm6/hub/servo.json")).unwrap();
        let servo: Servo = serde_json::from_value(file["numbers"].clone()).unwrap();
        let all = [0xfe_u32, 13, 0x83, 42, 8, 1, 0, 12, 0, 0, 0, 0, 0x4a, 1];
        let sum = 255 - all.iter().sum::<u32>() % 256;
        assert_eq!(goal(std::f64::consts::FRAC_PI_2, &servo), format!("fffffe0d832a0801000c000000004a01{sum:02x}"));
        let answer: String = (0..32)
            .map(|i| format!("{:02X} ", [0xff, 0xff, 1, 28, 0, 1].get(i).copied().unwrap_or(if i == 30 { 32 } else { 0 })))
            .collect();
        assert_eq!(last_of_servo(&answer), Some((1, 32)));
        assert_eq!(last_answer("101##100\n181##113090000000000000000600919190301\n"), Some((3, 9)));
    }
}
