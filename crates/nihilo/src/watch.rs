//! `nihilo watch`: a machine whose joints are a few numbers each, fast enough to look at.

mod judge;
pub(crate) mod page;

use crate::dressed::Wardrobe;
use crate::play;
use crate::sim::with_boards;
use crate::stages::by_name;
use crate::words::{Table, Words};
use crate::{Context, Done, Outcome, fail};
use nihilo_check::Feed;
use nihilo_ir::machine::{JointKind, Machine, Safe};
use nihilo_ir::{Diag, Diags, Severity};
use nihilo_lang::{CompiledMachine, Found, MachineProject, compile_machine};
use nihilo_motion::Bodies;
use nihilo_motion::film::{Film, Quantity};
use nihilo_motion::machine::{Moving, rotor};
use nihilo_motion::model::Motor;
use nihilo_motion::space::{Pose, V3, norm, sub};
use nihilo_motion::watch::{BEYOND, Beyond, Board, Member, Numbers, Plan, Samples, Seen, Show, Sort, Stiffness, WATCHER, lies_down};
use nihilo_native::Host;
use nihilo_native::cc::{Cc, Key};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Stands above everything that this command makes.
pub const ONLY: &str =
    "Only to be looked at: each joint is a few numbers here, without its circuit and firmware. Nothing here says that anything passes.";
/// s
const STEP: f64 = 5e-4;
/// Steps between two samples of a course, and seconds between two pictures.
const EVERY: usize = 20;
/// Around the worst moment of a joint, s.
const AROUND: f64 = 0.5;
/// °C of the air: the one at which the numbers of drives were found.
const AIR: f64 = 25.0;
const FILE: &str = "watch.toml";

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Watch {
    /// Plans of `watch.toml`; all of them if none is named
    #[serde(default)]
    plans: Vec<String>,
    /// Say how far the machine is from a run in full of the same: `build/sim/SCENARIO/motion.csv`
    #[arg(long, value_name = "FILE")]
    #[serde(default)]
    against: Option<PathBuf>,
    /// Give the hardest second of one plan to this joint alone, played in full with its circuit and firmware, and say whether it passes
    ///
    /// Without a name the one that was pressed hardest.
    #[arg(long, value_name = "JOINT", num_args = 0..=1, default_missing_value = "")]
    #[serde(default)]
    judge: Option<String>,
    /// Also put the names of the machine, its joints and its plans on the page in the language of this table, words.zh.csv:
    /// build/watch/words.csv has all that is to be translated
    #[arg(long, value_name = "CSV")]
    #[schemars(with = "Option<String>")]
    #[serde(default)]
    words: Option<Table>,
}

/// `watch.toml`. Seconds and SI; places are degrees, or metres of a slide.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Told {
    /// From one order to the next.
    every: f64,
    kinds: BTreeMap<String, Kind>,
    /// The kind of each joint.
    joints: BTreeMap<String, String>,
    plans: BTreeMap<String, Planned>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kind {
    /// The file with its numbers.
    numbers: PathBuf,
    /// What the orders to a drive say besides the place.
    kp: Option<f64>,
    kd: Option<f64>,
    torque: Option<f64>,
    /// rad/s above which its firmware does not push here, if that is another than in its numbers.
    fast: Option<f64>,
    speed: f64,
    acceleration: f64,
    jerk: f64,
    #[serde(default)]
    inertia: f64,
    #[serde(default)]
    weight: bool,
    every: Option<f64>,
    #[serde(default)]
    late: f64,
    /// A bus of the machine that brings the orders, one after the other.
    bus: Option<String>,
    /// Of a joint for which the source has no `drive` yet.
    motor: Option<Unbuilt>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Unbuilt {
    ratio: f64,
    rotor: f64,
    efficiency: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Planned {
    seconds: Option<f64>,
    #[serde(default)]
    start: BTreeMap<String, f64>,
    #[serde(default)]
    go: Vec<Go>,
    way: Option<PathBuf>,
    #[serde(default)]
    stop: Vec<Press>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Go {
    at: f64,
    to: BTreeMap<String, f64>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Press {
    at: f64,
    pressed: bool,
}

fn wrong(what: impl std::fmt::Display) -> Diag {
    Diag::error("B010", format!("{FILE}: {what}")).help("`nihilo explain B010` says what such a file holds")
}

impl Told {
    fn load(root: &Path) -> Result<Told, Diag> {
        let text = std::fs::read_to_string(root.join(FILE)).map_err(|e| {
            let text = format!("cannot read {FILE} beside nihilo.toml, which says how the joints are ordered about: {e}");
            Diag::error("B010", text).help("`nihilo explain B010` says what such a file holds")
        })?;
        let told: Told = toml::from_str(&text).map_err(|e| wrong(e.to_string().trim()))?;
        let above = |x: f64| x > 0.0 && x.is_finite();
        if !above(told.every) {
            return Err(wrong("`every` has to be a time in seconds"));
        }
        for (name, k) in &told.kinds {
            let fine = [k.speed, k.acceleration, k.jerk].into_iter().all(above)
                && [k.kp, k.kd, k.torque, k.fast, k.every].into_iter().flatten().all(above)
                && [k.inertia, k.late].into_iter().all(|x| x == 0.0 || above(x))
                && k.motor
                    .is_none_or(|m| m.ratio != 0.0 && m.ratio.is_finite() && above(m.rotor) && m.efficiency > 0.0 && m.efficiency <= 1.0);
            if !fine {
                return Err(wrong(format!("the kind `{name}` has a value that is 0, below it, or no share")));
            }
        }
        Ok(told)
    }
}

/// `nihilo_motion::watch::Show` with what the page and the text say beside it.
struct Set {
    show: Show,
    /// Index into the joints of the machine, for each that is watched.
    joints: Vec<usize>,
    /// The file with the numbers of each, and its gear if the source has no `drive` for it.
    numbers: Vec<PathBuf>,
    gears: Vec<Option<Unbuilt>>,
    plans: Vec<(String, Plan, BTreeMap<usize, f64>)>,
}

fn is_slide(m: &Machine, joint: usize) -> bool {
    m.joints[joint].kind == JointKind::Slide
}

/// rad or m of a place in the file.
fn place(m: &Machine, joint: usize, x: f64) -> f64 {
    if is_slide(m, joint) { x } else { x.to_radians() }
}

fn set_up(root: &Path, c: &Read, told: &Told, names: &[String]) -> Result<Set, Diags> {
    let (m, moving) = (c.machine, c.moving);
    let (mut bodies, _) = moving.alone(m);
    lies_down(&mut bodies);
    let numbers = nihilo_check::numbers(m);
    let find = |name: &str| m.joints.iter().position(|j| j.name == name && j.kind != JointKind::Fixed);
    if let Some(name) = told.joints.keys().find(|n| find(n).is_none()) {
        return Err(wrong(format!("the machine has no joint `{name}` that moves")).into());
    }
    let supply = |unit: usize| -> Option<(&Feed, usize)> {
        numbers.feeds.iter().filter(|f| f.volts.is_some()).find_map(|f| Some((f, f.lines.iter().position(|l| l.unit == unit)?)))
    };
    let mut boards: Vec<Board> = Vec::new();
    // Where the lines of a supply begin in `boards`.
    let mut begun: BTreeMap<&str, usize> = BTreeMap::new();
    let mut files: BTreeMap<PathBuf, Numbers> = BTreeMap::new();
    let mut on_bus: BTreeMap<&str, usize> = BTreeMap::new();
    let (mut joints, mut which, mut from, mut gears) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (i, j) in m.joints.iter().enumerate().filter(|(_, j)| j.kind != JointKind::Fixed) {
        let Some(name) = told.joints.get(&j.name) else {
            return Err(wrong(format!("nobody says of which kind the joint `{}` is", j.name)).into());
        };
        let Some(k) = told.kinds.get(name) else { return Err(wrong(format!("there is no kind `{name}`")).into()) };
        if !files.contains_key(&k.numbers) {
            let shown = k.numbers.display().to_string();
            let text = std::fs::read_to_string(root.join(&k.numbers)).map_err(|e| wrong(format!("cannot read {shown}: {e}")))?;
            files.insert(k.numbers.clone(), Numbers::read(&shown, &text)?);
        }
        let link = moving.joints[i];
        let axis = bodies.links[link].joint.axis_mut();
        let ratio = match (&j.drive, k.motor, axis) {
            (Some(d), None, _) => d.ratio,
            (None, Some(u), Some(axis)) => {
                axis.motor = Some(Motor {
                    ratio: u.ratio,
                    rotor: u.rotor,
                    efficiency: u.efficiency,
                    efficiency_back: 2.0 - 1.0 / u.efficiency,
                    ..Motor::default()
                });
                u.ratio
            }
            (Some(_), ..) => return Err(wrong(format!("`{}` has a `drive` in the source, so its kind has no `motor`", j.name)).into()),
            _ => return Err(wrong(format!("`{}` has no `drive` in the source, so its kind needs a `motor`", j.name)).into()),
        };
        let mut n = files[&k.numbers].behind(ratio);
        let stiffness = match (&mut n.sort, k.kp, k.kd) {
            (Sort::Drive(d), Some(kp), Some(kd)) => {
                d.fast = k.fast.unwrap_or(d.fast);
                // They come from the runs of this very motor, and take the place of what its package says.
                if let Some(motor) = bodies.links[link].joint.axis_mut().and_then(|a| a.motor.as_mut()) {
                    (motor.friction, motor.damping) = (d.dry, d.viscous);
                }
                Stiffness { kp, kd, most: k.torque.unwrap_or(d.most) }
            }
            (Sort::Drive(_), ..) => {
                let text = format!("the kind `{name}` is a drive, whose orders say how stiff it is: it needs `kp` and `kd`");
                return Err(wrong(text).into());
            }
            (Sort::Servo(_), None, None) if k.torque.is_none() && k.fast.is_none() => Stiffness::default(),
            (Sort::Servo(_), ..) => {
                let text = format!(
                    "the kind `{name}` is a servo that hears a place alone: `kp`, `kd`, `torque` and `fast` stand with its numbers"
                );
                return Err(wrong(text).into());
            }
        };
        let unit = j.drive.as_ref().map(|d| d.unit);
        // What turns a converter on the board of the source into another voltage is not in its lines.
        let near = |f: &Feed| f.volts.is_some_and(|v| (n.within.volts[0]..=n.within.volts[1]).contains(&v));
        let board = unit.and_then(supply).filter(|(f, _)| near(f)).map(|(f, line)| {
            let first = *begun.entry(&f.from).or_insert_with(|| {
                let first = boards.len();
                boards.extend(f.lines.iter().map(|l| Board {
                    before: l.before.map(|b| first + b),
                    ohms: l.ohms,
                    volts: f.volts.unwrap_or_default(),
                }));
                first
            });
            first + line
        });
        let bus = k.bus.as_deref().map(|name| {
            let bus = numbers.buses.iter().find(|b| b.name == name);
            let place = on_bus.entry(name).or_default();
            *place += 1;
            bus.map(|b| b.frame * *place as f64).ok_or_else(|| wrong(format!("the machine has no `bus {name}`")))
        });
        // One without a supply in the source gets what its numbers were found at.
        let volts = match &n.sort {
            Sort::Servo(s) => s.volts,
            Sort::Drive(_) => n.within.volts[1],
        };
        joints.push(Member {
            name: j.name.clone(),
            link,
            board,
            volts,
            start: bodies.at_start()[link],
            numbers: n,
            stiffness,
            limits: [k.speed, k.acceleration, k.jerk],
            inertia: k.inertia,
            weight: k.weight,
            every: (k.every.unwrap_or(told.every) / STEP).round().max(1.0) as usize,
            late: k.late + bus.transpose()?.unwrap_or(0.0),
            stops: unit.is_some_and(|u| m.stops.iter().flat_map(|s| &s.cuts).any(|c| c.unit == u))
                || (unit.is_none() && j.safe != Safe::Hold),
        });
        which.push(i);
        from.push(k.numbers.clone());
        gears.push(k.motor);
    }
    let there: Vec<&str> = told.plans.keys().map(String::as_str).collect();
    let chosen = if names.is_empty() { (0..there.len()).collect() } else { by_name("plan", names, &there)? };
    if chosen.is_empty() {
        return Err(wrong("there is no plan").into());
    }
    let mut plans = Vec::new();
    for name in chosen.into_iter().map(|i| there[i]) {
        plans.push(planned(root, m, moving, &which, name, &told.plans[name])?);
    }
    Ok(Set { show: Show { bodies, joints, boards, step: STEP, around: AIR }, joints: which, numbers: from, gears, plans })
}

fn planned(
    root: &Path,
    m: &Machine,
    moving: &Moving,
    which: &[usize],
    name: &str,
    p: &Planned,
) -> Result<(String, Plan, BTreeMap<usize, f64>), Diags> {
    let wrong = |what: String| Diags::from(wrong(format!("plan `{name}`: {what}")));
    // By joint, and all of them inside of their ranges.
    let places = |all: &BTreeMap<String, f64>| {
        let mut out: Vec<Option<f64>> = vec![None; which.len()];
        for (joint, x) in all {
            let Some(i) = which.iter().position(|&i| m.joints[i].name == *joint) else {
                return Err(wrong(format!("the machine has no joint `{joint}` that moves")));
            };
            let (at, range) = (place(m, which[i], *x), &m.joints[which[i]].range);
            if !at.is_finite() || at < range.min - 1e-9 || at > range.max + 1e-9 {
                return Err(wrong(format!("`{joint}` cannot go to {x}: its `range` ends before")));
            }
            out[i] = Some(at);
        }
        Ok(out)
    };
    let start = places(&p.start)?.into_iter().enumerate().filter_map(|(i, x)| Some((i, x?))).collect();
    let mut plan = Plan { seconds: p.seconds.unwrap_or(0.0), ..Plan::default() };
    match (&p.way, p.go.is_empty()) {
        (Some(file), true) => {
            let shown = file.display().to_string();
            let text = std::fs::read_to_string(root.join(file)).map_err(|e| wrong(format!("cannot read {shown}: {e}")))?;
            let way = play::read(m, moving, &shown, &text)?;
            let first = way.motion.at[0];
            for (i, at) in way.motion.at.iter().enumerate() {
                plan.way.push((at - first, which.iter().map(|&j| way.motion.links[moving.joints[j]].angle[i]).collect()));
            }
            plan.seconds = p.seconds.unwrap_or(way.motion.at[way.motion.at.len() - 1] - first);
        }
        (Some(_), false) => return Err(wrong("it has a `way` and goes somewhere besides; one of them is enough".into())),
        (None, _) => {
            for g in &p.go {
                plan.goals.push((g.at, places(&g.to)?));
            }
        }
    }
    plan.stops = p.stop.iter().map(|s| (s.at, s.pressed)).collect();
    let rising = |all: Vec<f64>| all.first().is_none_or(|t| *t >= 0.0) && all.is_sorted();
    if !(plan.seconds > 0.0 && plan.seconds <= play::LONGEST) {
        return Err(wrong(format!("`seconds` has to be above 0 and {} at the most", play::LONGEST)));
    }
    if !rising(plan.goals.iter().map(|g| g.0).collect()) || !rising(plan.stops.iter().map(|s| s.0).collect()) {
        return Err(wrong("what it does has to stand in the order of time".into()));
    }
    Ok((name.to_string(), plan, start))
}

/// The machine with `main`, for this computer or a page.
fn built(show: &Show, main: (&'static str, &str), cc: &Cc, host: Host) -> Result<PathBuf, Diags> {
    let files = show.files(main);
    let names: Vec<&str> = files.iter().map(|f| f.0).filter(|f| f.ends_with(".c")).collect();
    let at = cc.directory(files.iter().map(|(name, text)| (name, text)))?;
    let mut flags = host.flags(cc)?;
    flags.push(format!("-I{}", at.join("motion").display()));
    let units: Vec<_> = names.into_iter().map(|f| (at.join(f), flags.clone())).collect();
    let objects: Vec<PathBuf> = cc.objects(&units, Key::Path)?.into_iter().map(|b| b.path).collect();
    host.link(cc, &objects)
}

/// The program that plays plans to a machine.
fn program(show: &Show, cache: &Path) -> Result<PathBuf, Diags> {
    built(show, WATCHER, &Cc::new(cache)?, Host::here())
}

/// A machine that has been read, and its bodies.
struct Read<'a> {
    machine: &'a Machine,
    moving: &'a Moving,
}

fn table(set: &Set, m: &Machine, seen: &Seen) -> String {
    let mut out = String::from("time");
    for (j, &i) in set.show.joints.iter().zip(&set.joints) {
        let (at, by) = if is_slide(m, i) { ("position", "force") } else { ("angle", "torque") };
        let _ = write!(out, ",{0}.{at},{0}.speed,{0}.{by}", j.name);
    }
    let moves = set.show.bodies.links[0].joint == nihilo_motion::Joint::Free;
    if moves {
        out.push_str(",base.x,base.y,base.z,base.qw,base.qx,base.qy,base.qz");
    }
    out.push('\n');
    for (k, at) in seen.at.iter().enumerate() {
        let _ = write!(out, "{at:.6}");
        for c in &seen.joints {
            let _ = write!(out, ",{:.6},{:.6},{:.6}", c.angle[k], c.speed[k], c.torque[k]);
        }
        if moves {
            let ([x, y, z], [w, a, b, c]) = (seen.base[k].at, seen.base[k].turn.0);
            let _ = write!(out, ",{x:.6},{y:.6},{z:.6},{w:.6},{a:.6},{b:.6},{c:.6}");
        }
        out.push('\n');
    }
    out
}

/// What the full simulation of one joint needs to go through the same: its orders, how it moved, what turned against it, its supply.
fn seconds_of(j: &Member, k: usize, seen: &Seen) -> String {
    let mut out = String::from("time,order.angle,order.speed,order.torque,order.kp,order.kd,order.limit,angle,speed,torque,volts,amps\n");
    let (c, s) = (&seen.joints[k], &j.stiffness);
    for (i, at) in seen.at.iter().enumerate() {
        let _ = writeln!(
            out,
            "{at:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.4},{:.4}",
            c.place[i], c.pace[i], c.ahead[i], s.kp, s.kd, s.most, c.angle[i], c.speed[i], c.torque[i], c.volts[i], c.amps[i]
        );
    }
    out
}

/// The film of what was seen.
fn film(m: &Machine, moving: &Moving, dressed: &Wardrobe, set: &Set, seen: &Seen, title: &str) -> String {
    let count = seen.at.len();
    let pictures: Vec<Vec<Pose>> = (0..count).map(|k| poses(&set.show.bodies, &angles(set, seen, k), seen.base[k])).collect();
    let mut film = Film::new(&set.show.bodies, EVERY as f64 * STEP, &pictures);
    for (j, c) in set.show.joints.iter().zip(&seen.joints) {
        film.curve(j.link, Quantity::Torque, &c.torque, Some(j.numbers.within.torque));
    }
    let film = with_boards(m, moving, dressed, film);
    Film { shapes: dressed.shapes.clone(), ..film }.page(title)
}

fn angles(set: &Set, seen: &Seen, k: usize) -> Vec<f64> {
    let mut all = set.show.bodies.at_start();
    set.show.joints.iter().zip(&seen.joints).for_each(|(j, c)| all[j.link] = c.angle[k]);
    all
}

fn poses(b: &Bodies, angles: &[f64], base: Pose) -> Vec<Pose> {
    let free = b.links[0].joint == nihilo_motion::Joint::Free;
    b.poses_on(angles, free.then_some(base))
}

/// How far each link and each joint was from a run in full.
struct Apart {
    /// The link that was farthest away, by its centre of mass: m, and when.
    link: (String, f64, f64),
    /// rad or m, for each joint.
    joints: Vec<f64>,
    seconds: f64,
}

fn apart(m: &Machine, moving: &Moving, set: &Set, seen: &Seen, file: &Path) -> Result<Apart, Diags> {
    let shown = file.display().to_string();
    let text = std::fs::read_to_string(file).map_err(|e| Diag::error("T001", format!("cannot read {shown}: {e}")))?;
    let full = play::read(m, moving, &shown, &text)?.motion;
    let last = full.at[full.at.len() - 1];
    let mut out = Apart { link: (String::new(), 0.0, 0.0), joints: vec![0.0; set.show.joints.len()], seconds: 0.0 };
    let bodies = &set.show.bodies;
    for (k, &at) in seen.at.iter().enumerate().filter(|(_, t)| **t <= last && **t >= full.at[0]) {
        out.seconds = at;
        let ours = angles(set, seen, k);
        let theirs: Vec<f64> = full.links.iter().map(|t| full.read_at(&t.angle, at)).collect();
        for (worst, j) in out.joints.iter_mut().zip(&set.show.joints) {
            *worst = worst.max((ours[j.link] - theirs[j.link]).abs());
        }
        let (a, b) = (poses(bodies, &ours, seen.base[k]), poses(bodies, &theirs, full.base_at(at).unwrap_or(Pose::NONE)));
        for (l, (a, b)) in bodies.links.iter().zip(a.iter().zip(&b)) {
            let centre = |p: &Pose| -> V3 { p.apply(l.mass.centre) };
            let far = norm(sub(centre(a), centre(b)));
            if far > out.link.1 {
                out.link = (l.name.clone(), far, at);
            }
        }
    }
    Ok(out)
}

/// `61 N m` as degrees, metres and so on, for people.
fn moved(slide: bool, x: f64) -> String {
    if slide { format!("{:.2} mm", x * 1e3) } else { format!("{:.2} deg", x.to_degrees()) }
}

/// The things about the machine that do not change, for the page.
fn unchanging(m: &Machine, set: &Set) -> Value {
    let joints = set.show.joints.iter().zip(&set.joints).map(|(j, &i)| {
        let n = &j.numbers;
        json!({
            "name": j.name, "link": j.link, "slides": is_slide(m, i), "range": [m.joints[i].range.min, m.joints[i].range.max],
            "about": n.about, "within": n.within, "apart": n.apart, "stops": j.stops, "fed_by_cable": j.board.is_some(),
        })
    });
    json!({
        "only": ONLY,
        "machine": m.name,
        "step": STEP,
        "links": set.show.bodies.links.iter().map(|l| &l.name).collect::<Vec<_>>(),
        "joints": joints.collect::<Vec<_>>(),
        "stop": "After an emergency stop a drive brakes by its shorted windings at once, how long its relays take is not in it; a servo turns freely.",
    })
}

/// A machine that can be watched.
struct Loaded {
    c: CompiledMachine,
    moving: Moving,
    set: Set,
}

impl Loaded {
    fn machine(&self) -> &Machine {
        self.c.machine.as_ref().expect("`load` gives only what has a machine")
    }
}

type Refused = (Diags, BTreeMap<String, String>);

/// A machine without an error, and what moves in it.
fn compiled(project: &MachineProject) -> Result<(CompiledMachine, Moving, Diags), Refused> {
    let c = compile_machine(project);
    // What is wrong with a device or a circuit is for `check` to say.
    let mut diags = Diags::default();
    for used in &c.devices {
        diags.extend(used.told(&used.compiled.diags));
    }
    diags.extend(c.diags.clone());
    diags.0.retain(Diag::is_error);
    let Some(m) = &c.machine else { return Err((diags, c.sources)) };
    let (moving, light) = Moving::new(m, |d| rotor(m, d));
    diags.extend(light);
    Ok((c, moving, diags))
}

fn load(root: &Path, project: &MachineProject, told: &Told, plans: &[String]) -> Result<(Loaded, Diags), Refused> {
    let (c, moving, mut diags) = compiled(project)?;
    let Some(m) = &c.machine else { return Err((diags, c.sources)) };
    let set = match set_up(root, &Read { machine: m, moving: &moving }, told, plans) {
        Ok(set) => set,
        Err(e) => {
            diags.extend(e);
            return Err((diags, c.sources));
        }
    };
    let wrong = set.show.check();
    if wrong.has_errors() {
        diags.extend(wrong);
        return Err((diags, c.sources));
    }
    Ok((Loaded { c, moving, set }, diags))
}

impl Watch {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let project = match Found::load(&ctx.dir)? {
            Found::Machine(m) => m,
            Found::Device(_) => {
                let help = "`nihilo watch` works in the directory of a machine; `nihilo small` plays a device fast";
                return fail(Diag::error("E002", "this is a device, and it has no joints").help(help));
            }
        };
        if self.judge.is_some() && self.plans.len() != 1 {
            let help = "name the plan first: `nihilo watch move --judge elbow`, or `--judge` alone for the joint that is pressed hardest";
            return fail(Diag::error("T002", "`--judge` plays the seconds of one plan").help(help));
        }
        if self.against.is_some() && self.plans.len() != 1 {
            return fail(
                Diag::error("T002", "`--against` compares one plan with one run").help("name the plan: `nihilo watch move --against FILE`"),
            );
        }
        let told = Told::load(&project.root)?;
        let words = self.words.as_ref().map_or(Ok(Words::english()), |w| Words::read(&ctx.dir, w))?;
        let (loaded, mut diags) = match load(&project.root, &project, &told, &self.plans) {
            Ok(all) => all,
            Err((diags, sources)) => return Ok(Outcome { refused: true, diags, sources, ..Outcome::default() }),
        };
        let Loaded { c, moving, set } = &loaded;
        let m = loaded.machine();
        let build = project.root.join("build");
        let cache = std::env::var_os("NIHILO_CACHE").map_or_else(|| build.join("cache"), PathBuf::from);
        let dir = build.join("watch");
        let failed = |e: std::io::Error| Diag::error("T001", format!("cannot write {}: {e}", dir.display()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(failed)?;
        }
        std::fs::create_dir_all(&dir).map_err(failed)?;
        let still = unchanging(m, set);
        let mut files = vec!["build/watch/watch.json".to_string()];
        nihilo_lang::replace_file(&dir.join("watch.json"), format!("{still:#}\n")).map_err(failed)?;

        let dressed = Wardrobe::new(m, moving, c.bodies.as_ref());
        ctx.watch().say("building the page");
        match page::document(m, moving, &dressed, set, &words, &cache) {
            Ok(html) => {
                nihilo_lang::replace_file(&dir.join("machine.html"), html).map_err(failed)?;
                files.push("build/watch/machine.html".into());
            }
            // The films need no more than the clang that there is.
            Err(e) if e.0.iter().all(|d| d.code == "T010") => {
                diags.extend(Diags(e.0.into_iter().map(|d| Diag { severity: Severity::Warning, ..d }).collect()))
            }
            Err(e) => return Err(e),
        }
        nihilo_lang::replace_file(&dir.join("words.csv"), words.csv()).map_err(failed)?;
        diags.extend(words.missing());
        let mut text = format!("{ONLY}\n");
        let mut kinds: Vec<&Numbers> = Vec::new();
        for n in set.show.joints.iter().map(|j| &j.numbers) {
            if kinds.iter().any(|k| k.about == n.about && k.ratio.abs() == n.ratio.abs()) {
                continue;
            }
            kinds.push(n);
            let far = n.apart.map_or("nobody has measured how far from the full joint".into(), |most| {
                format!("{:.2} deg at most from the full joint in a run that it was not made from", most.to_degrees())
            });
            let _ = writeln!(text, "  {}\n    behind {}:1: {far}", n.about, n.ratio.abs());
        }
        let (mut results, mut failed_alone) = (Vec::new(), false);
        for (name, plan, start) in &set.plans {
            let mut show = set.show.clone();
            start.iter().for_each(|(&j, &at)| show.joints[j].start = at);
            let set = Set { show, joints: set.joints.clone(), numbers: set.numbers.clone(), gears: set.gears.clone(), plans: Vec::new() };
            ctx.watch().say(format!("moving through {name}"));
            let program = program(&set.show, &cache)?;
            let look = |samples: Samples| -> Result<Seen, Diag> {
                let answer = crate::fit::play(&program, &set.show.ask(plan, samples), &ctx.cancel);
                let lost = || {
                    if ctx.cancelled() {
                        Diag::error("T011", "interrupted")
                    } else {
                        Diag::error("T013", "the program that moves the machine broke off")
                    }
                };
                answer.and_then(|a| set.show.hear(plan, samples, &a)).ok_or_else(lost)
            };
            let seen = look(Samples { every: EVERY, from: 0.0, to: plan.seconds })?;
            let mut write = |file: String, bytes: String| -> Result<(), Diag> {
                nihilo_lang::replace_file(&dir.join(&file), bytes).map_err(failed)?;
                files.push(format!("build/watch/{file}"));
                Ok(())
            };
            std::fs::create_dir_all(dir.join(name)).map_err(failed)?;
            write(format!("{name}/motion.csv"), table(&set, m, &seen))?;
            write(format!("{name}/film.html"), film(m, moving, &dressed, &set, &seen, &format!("{} {name}. {ONLY}", m.name)))?;
            let _ = writeln!(text, "{name}: {:.2} s, {:.0} times as fast as the clock", plan.seconds, plan.seconds / seen.took.max(1e-9));
            if seen.unsolved > 0 {
                let _ = writeln!(text, "  {} steps were not solved to the end: the way after the first of them is a guess", seen.unsolved);
            }
            let mut beyond = Vec::new();
            for (k, j) in set.show.joints.iter().enumerate() {
                let all: Vec<(&str, Beyond)> = BEYOND.iter().zip(seen.beyond[k]).filter_map(|(what, b)| Some((*what, b?))).collect();
                let Some(worst) = all.iter().max_by(|a, b| a.1.worst.total_cmp(&b.1.worst)) else { continue };
                let around = Samples { every: 1, from: (worst.1.most - AROUND).max(0.0), to: (worst.1.most + AROUND).min(plan.seconds) };
                write(format!("{name}/{}.csv", j.name), seconds_of(j, k, &look(around)?))?;
                for (what, b) in &all {
                    let told = if *what == BEYOND[3] {
                        format!("has given up for lack of volts or is so warm that it gives less, from {:.3} s on", b.first)
                    } else {
                        let (first, most) = (b.first, b.most);
                        format!(
                            "was beyond its numbers from {first:.3} s on: {what} {:.2} times what they were made for, at {most:.3} s",
                            b.worst
                        )
                    };
                    let _ = writeln!(text, "  {} {told}", j.name);
                }
                let _ = writeln!(text, "    build/watch/{name}/{}.csv holds those seconds, for the full simulation of this joint", j.name);
                let all: Vec<Value> =
                    all.iter().map(|(what, b)| json!({ "what": what, "times": b.worst, "since": b.first, "most": b.most })).collect();
                beyond.push(json!({ "joint": j.name, "beyond": all, "seconds": format!("build/watch/{name}/{}.csv", j.name) }));
            }
            if beyond.is_empty() {
                let _ = writeln!(text, "  no joint was asked for more than its numbers were made for");
            }
            let mut result = json!({ "plan": name, "seconds": plan.seconds, "pace": plan.seconds / seen.took.max(1e-9), "unsolved": seen.unsolved, "beyond": beyond });
            if let Some(file) = &self.against {
                let a = apart(m, moving, &set, &seen, &ctx.dir.join(file))?;
                let (link, far, at) = &a.link;
                let _ = writeln!(
                    text,
                    "  against {}, {:.2} s: {link} is {:.1} mm away at most, at {at:.3} s",
                    file.display(),
                    a.seconds,
                    far * 1e3
                );
                for ((j, &i), x) in set.show.joints.iter().zip(&set.joints).zip(&a.joints) {
                    let _ = writeln!(text, "    {:<10} {}", j.name, moved(is_slide(m, i), *x));
                }
                let joints: BTreeMap<&str, f64> = set.show.joints.iter().map(|j| j.name.as_str()).zip(a.joints.iter().copied()).collect();
                result["against"] = json!({ "file": file, "seconds": a.seconds, "link": link, "metres": far, "at": at, "joints": joints });
            }
            if let Some(name) = &self.judge {
                let names: Vec<&str> = set.show.joints.iter().map(|j| j.name.as_str()).collect();
                let pressed: Vec<judge::Pressed> = set.show.joints.iter().enumerate().map(|(k, j)| judge::pressed(j, k, &seen)).collect();
                let k = if name.is_empty() {
                    let mut all: Vec<usize> = (0..names.len()).collect();
                    all.sort_by(|a, b| pressed[*b].share.total_cmp(&pressed[*a].share).then(a.cmp(b)));
                    let able = |k: &usize| set.show.joints[*k].numbers.alone.is_some();
                    let first = all.iter().position(able).ok_or_else(|| judge::nobody(&names))?;
                    let (k, before) = (all[first], &all[..first]);
                    let _ = writeln!(text, "  {} was pressed hardest, to {:.0} % of its numbers", names[k], pressed[k].share * 100.0);
                    if !before.is_empty() {
                        let all: Vec<String> =
                            before.iter().map(|b| format!("{} to {:.0} %", names[*b], pressed[*b].share * 100.0)).collect();
                        let _ = writeln!(text, "    but for {}, which nobody can judge alone", all.join(", "));
                    }
                    k
                } else {
                    by_name("joint", std::slice::from_ref(name), &names)?[0]
                };
                let most = pressed[k].at;
                let around = Samples { every: 1, from: (most - AROUND).max(0.0), to: (most + AROUND).min(plan.seconds) };
                let judged = judge::judge(c, &project.root, &set, k, &look(around)?, ctx)?;
                text += &judged.text;
                diags.extend(judged.diags);
                failed_alone |= !judged.passed;
                result["judged"] = judged.result;
            }
            results.push(result);
        }
        text += &dressed.told();
        for f in &files {
            let _ = writeln!(text, "wrote {f}");
        }
        let result = json!({ "only": ONLY, "machine": m.name, "plans": results, "files": files });
        Ok(Outcome { failed: failed_alone, diags, sources: loaded.c.sources, text, result, ..Outcome::default() })
    }
}
