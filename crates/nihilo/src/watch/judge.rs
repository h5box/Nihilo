//! `nihilo watch PLAN --judge JOINT`: the seconds that a joint went through while somebody watched, given to that joint alone and in full.
//! They become a machine of their own in `build/judge`, which `nihilo sim` plays like any other: nothing is judged here by rules of its own.

use super::Set;
use crate::sim::Sim;
use crate::{Context, play};
use nihilo_ir::machine::Drive;
use nihilo_ir::{Diag, Diags, Severity};
use nihilo_lang::{CompiledMachine, Found, MachineProject, Used, compile_machine};
use nihilo_motion::machine::{Moving, rotor};
use nihilo_motion::watch::{Alone, Course, Member, Seen, Stiffness};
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
pub struct Judged {
    pub passed: bool,
    pub diags: Diags,
    pub text: String,
    pub result: Value,
}

fn wrong(what: impl std::fmt::Display) -> Diag {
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

/// How hard a joint was pressed.
pub struct Pressed {
    /// Of the most that its numbers were made for.
    pub share: f64,
    /// s, when.
    pub at: f64,
}

/// Where it was beyond its numbers, or else where it came closest to them.
pub fn pressed(j: &Member, k: usize, seen: &Seen) -> Pressed {
    if let Some(b) = seen.beyond[k].iter().flatten().max_by(|a, b| a.worst.total_cmp(&b.worst)) {
        return Pressed { share: b.worst.max(1.0), at: b.most };
    }
    let (c, within) = (&seen.joints[k], &j.numbers.within);
    let mut out = Pressed { share: 0.0, at: seen.at.first().copied().unwrap_or(0.0) };
    for (i, at) in seen.at.iter().enumerate() {
        let share = (c.torque[i].abs() / within.torque).max(c.speed[i].abs() / within.speed);
        if share > out.share {
            out = Pressed { share, at: *at };
        }
    }
    out
}

pub fn nobody(names: &[&str]) -> Diag {
    wrong(format!("the numbers of none of {} name a machine in which it stands `alone`", names.join(", ")))
}

/// Its joint, up to what limits it.
const LIMITED: &str = "safe damp";

/// What the text of the machine alone becomes: `carries` as the watched unit has it, the limits of the watched joint, and the scenario with all
/// that happens.
fn source(text: &str, alone: &Alone, gear: &Gear, defines: &BTreeMap<String, String>, seconds: f64, more: &str) -> Result<String, Diag> {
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
    put("SHAFT ratio ", &['\n'], &format!("{} efficiency {}%", gear.ratio, gear.efficiency * 100.0))?;
    put(LIMITED, &['\n'], &format!("{speed}{torque}"))?;
    put("\nscenario ", &['{'], &format!("seconds for {:.0}us ", seconds * 1e6))?;
    let end = out.trim_end().strip_suffix('}').ok_or_else(|| wrong("nothing may stand behind the scenario of the joint alone"))?.len();
    out.truncate(end);
    Ok(out + more + "}\n")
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

/// rad that it has turned when the watched seconds begin.
fn run_in_way(c: &Course) -> f64 {
    c.pace[0] * (RUN_IN - WAKES) / 2.0
}

/// Everything that happens to it, as lines of a scenario. `begins`: when the first order comes.
fn happens(c: &Course, s: &Stiffness, alone: &Alone, begins: f64, inertia: f64, step: f64) -> String {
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
    let mut volts = f64::INFINITY;
    for k in 0..run_in + all {
        let at = begins + k as f64 * TICK;
        let (place, speed, ahead, load, supply) = if k < run_in {
            let t = (k as f64 * TICK - WAKES).max(0.0);
            let share = t / speeds_up;
            let faster = c.pace[0] / speeds_up;
            // As above, but with what the gear carries coming on bit by bit.
            let load = if t > 0.0 { inertia * faster - share * mean(&c.geared, 1, n) } else { 0.0 };
            (faster * t * t / 2.0 + share * (c.place[0] - zero), faster * t, share * c.ahead[0], load, c.volts[0])
        } else {
            let i = ((k - run_in) * n).min(c.angle.len() - 1);
            (gone + c.place[i] - zero, c.pace[i], c.ahead[i], load(i), mean(&c.volts, i, n))
        };
        let _ = write!(
            out,
            "    at {} {{ send {} \"{}\"; load {} {load:.4}Nm",
            moment(at),
            alone.orders,
            order(place, speed, ahead, s, k),
            alone.joint
        );
        if (supply - volts).abs() >= VOLT {
            let _ = write!(out, "; set {} {supply:.3}V over {}", alone.supply, moment(TICK));
            volts = supply;
        }
        out.push_str(" }\n");
    }
    out
}

/// The joint `k` of `set`, at every step of the seconds that were seen.
pub fn judge(watched: &CompiledMachine, root: &Path, set: &Set, k: usize, seen: &Seen, ctx: &mut Context) -> Result<Judged, Diags> {
    let (Some(m), j, numbers) = (&watched.machine, &set.show.joints[k], &set.numbers[k]) else { return Err(watched.diags.clone()) };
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
            if root_of(&watched.devices[unit.design]) != root_of(&c.devices[same.design]) {
                return Err(wrong(format!("`{}` is moved by {}, and {} has another device", j.name, unit.name, alone.machine)).into());
            }
            defines = &unit.defines;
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
                am.designs[same.design].name,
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

    let course = &behind(&seen.joints[k], by);
    let stiffness = Stiffness { kp: j.stiffness.kp / (by * by), kd: j.stiffness.kd / (by * by), most: j.stiffness.most / by };
    let gear = Gear { ratio: its.ratio, efficiency, speed: ours.max_speed.map(|x| x * by), torque: ours.max_torque.map(|x| x / by) };
    let step = if seen.at.len() > 1 { seen.at[1] - seen.at[0] } else { TICK };
    let ready = am
        .scenarios
        .iter()
        .find(|s| s.name == "alone")
        .map(|s| s.duration)
        .ok_or_else(|| wrong("the joint alone has no scenario `alone`"))?;
    let from = ready + RUN_IN;
    let lasts = from + (seen.at.len() - 1) as f64 * step;
    let failed = |at: &Path, e: std::io::Error| Diag::error("T001", format!("cannot write {}: {e}", at.display()));
    let main = dir.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", main.display())))?;
    let made = source(&text, alone, &gear, defines, lasts, &happens(course, &stiffness, alone, ready, inertia, step))?;
    let place = root.join("build/judge").join(&j.name);
    std::fs::create_dir_all(place.join("hw")).map_err(|e| failed(&place, e))?;
    nihilo_lang::replace_file(&place.join("hw/main.nhl"), made).map_err(|e| failed(&place, e))?;
    nihilo_lang::replace_file(&place.join("nihilo.toml"), manifest(&project)).map_err(|e| failed(&place, e))?;

    ctx.watch().say(format!("playing {} in full, {lasts:.2} s", j.name));
    let sim = Sim::default().run(&mut Context { dir: place.clone(), progress: ctx.progress, cancel: ctx.cancel.clone() })?;
    let way = place.join("build/sim/seconds/motion.csv");
    if sim.refused || !way.is_file() {
        return Err(sim.diags);
    }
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
    let log = alone.orders.split('/').fold(place.join("build/sim/seconds"), |p, part| p.join(part)).with_extension("txt");
    let answer = last_answer(&std::fs::read_to_string(log).unwrap_or_default());
    let (state, fault) = answer.ok_or_else(|| wrong(format!("{} has not answered once", alone.orders)))?;
    let follows = far <= alone.follows.to_radians();
    let passed = sim.ok() && state == 1 && fault == 0 && follows;

    let mut text = format!(
        "  {} judged in full, {:.3} to {:.3} s: {}\n",
        j.name,
        seen.at[0],
        seen.at[seen.at.len() - 1],
        if passed { "passed" } else { "FAILED" }
    );
    let _ =
        writeln!(text, "    {:.2} deg from the watched one at most, at {when:.3} s; {} deg are allowed", far.to_degrees(), alone.follows);
    let went = if state == 1 {
        "it still ran at the end".to_string()
    } else {
        format!("at the end it did not run: state {state}, fault {fault}, docs/JOINT.md")
    };
    let _ = writeln!(text, "    {went}");
    for one in &told {
        let _ = writeln!(text, "    {one}");
    }
    let mut diags = Diags::default();
    for d in sim.diags.0 {
        // The bench is no device that somebody builds: only what fails counts here, and what its run says.
        if d.is_error() || d.code.starts_with('S') {
            let _ = writeln!(text, "    {}: {}", d.code, d.message);
            if d.is_error() {
                // Its place is in a file of the run, not of the machine that is watched.
                diags.push(Diag { severity: Severity::Error, message: format!("{} alone: {}", j.name, d.message), span: None, ..d });
            }
        }
    }
    let _ = writeln!(text, "    build/judge/{0} is that run: `nihilo -C build/judge/{0} sim` plays it again", j.name);
    let result = json!({ "joint": j.name, "passed": passed, "from": seen.at[0], "to": seen.at[seen.at.len() - 1], "radians": far, "at": when,
        "allowed": alone.follows.to_radians(), "state": state, "fault": fault, "sim": sim.result });
    Ok(Judged { passed, diags, text, result })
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
        assert_eq!(last_answer("101##100\n181##113090000000000000000600919190301\n"), Some((3, 9)));
    }
}
