//! A machine whose joints are a few numbers each, fast enough to touch it on its page, and for `sim` to find the seconds that press it hardest.

pub(crate) mod page;

use crate::Context;
use crate::dressed::Wardrobe;
use crate::play;
use crate::sim::with_boards;
use crate::stages::by_name;
use crate::weighed::compile_machine;
use nihilo_check::Feed;
use nihilo_ir::machine::{JointKind, Machine, MachineAction, MachineScenario, Object, Safe};
use nihilo_ir::{Diag, Diags};
use nihilo_lang::{CompiledMachine, MachineProject};
use nihilo_motion::Bodies;
use nihilo_motion::film::{Film, Quantity};
use nihilo_motion::machine::{Moving, rotor};
use nihilo_motion::model::Motor;
use nihilo_motion::space::{Pose, scale};
use nihilo_motion::watch::{Board, Member, Numbers, Plan, Samples, Seen, Show, Sort, Stiffness, WATCHER, lies_down};
use nihilo_native::Host;
use nihilo_native::cc::{Cc, Key};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// s
const STEP: f64 = 5e-4;
/// Steps between two samples of a course, and seconds between two pictures.
pub const EVERY: usize = 20;
/// °C of the air: the one at which the numbers of drives were found.
const AIR: f64 = 25.0;
pub const FILE: &str = "joints.toml";

/// `joints.toml`. Seconds and SI; places are degrees, or metres of a slide.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Told {
    /// From one order to the next.
    every: f64,
    kinds: BTreeMap<String, Kind>,
    /// The kind of each joint.
    joints: BTreeMap<String, String>,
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
    /// V at a joint whose board makes them out of its own supply, which no cable of the machine tells.
    volts: Option<f64>,
    /// A bus of the machine that brings the orders, one after the other.
    bus: Option<String>,
    /// Of a joint for which the source has no `drive` yet.
    motor: Option<Unbuilt>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unbuilt {
    pub ratio: f64,
    pub rotor: f64,
    pub efficiency: f64,
}

fn wrong(what: impl std::fmt::Display) -> Diag {
    Diag::error("B010", format!("{FILE}: {what}")).help("`nihilo explain B010` says what such a file holds")
}

impl Told {
    pub fn load(root: &Path) -> Result<Told, Diag> {
        if !root.join(FILE).is_file() && root.join("watch.toml").is_file() {
            let help = "rename it, and write each of its plans as a `scenario` of the machine: `at 400ms go elbow 30deg`";
            return Err(Diag::error("B010", format!("`watch.toml` is called {FILE} now and has no plans")).help(help));
        }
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
                && [k.kp, k.kd, k.torque, k.fast, k.every, k.volts].into_iter().flatten().all(above)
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

#[derive(Clone)]
/// `nihilo_motion::watch::Show` with what the page and the text say beside it.
pub struct Set {
    pub show: Show,
    /// Index into the joints of the machine, for each that is watched.
    pub joints: Vec<usize>,
    /// The file with the numbers of each, and its gear if the source has no `drive` for it.
    pub numbers: Vec<PathBuf>,
    pub gears: Vec<Option<Unbuilt>>,
    pub plans: Vec<(String, Plan, BTreeMap<usize, f64>)>,
}

fn is_slide(m: &Machine, joint: usize) -> bool {
    m.joints[joint].kind == JointKind::Slide
}

pub fn set_up(root: &Path, c: &Read, told: &Told, names: &[String]) -> Result<Set, Diags> {
    let (m, moving) = (c.machine, c.moving);
    let over = m.joints.iter().find(|j| j.drive.as_ref().is_some_and(|d| !d.over.is_empty())).map(|j| ("the belt of", &j.name));
    if let Some((what, name)) = m.rods.first().map(|r| ("the rod", &r.name)).or(over) {
        let help = "let `sim` play it in full: each joint here is one of a few numbers that stands alone, and none moves another";
        return Err(wrong(format!("{what} `{name}` ties joints together, which this cannot calculate")).help(help).into());
    }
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
            (Sort::Servo(_), None, None) if k.torque.is_none() && k.fast.is_none() => {
                // What rubs in it is in its own numbers.
                if let Some(motor) = bodies.links[link].joint.axis_mut().and_then(|a| a.motor.as_mut()) {
                    (motor.friction, motor.damping, motor.efficiency, motor.efficiency_back) = (0.0, 0.0, 1.0, 1.0);
                }
                Stiffness::default()
            }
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
        let volts = k.volts.unwrap_or(match &n.sort {
            Sort::Servo(_) => 0.5 * (n.within.volts[0] + n.within.volts[1]),
            Sort::Drive(_) => n.within.volts[1],
        });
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
    let there: Vec<&MachineScenario> = m.scenarios.iter().filter(|sc| ordered(sc)).collect();
    let all: Vec<&str> = there.iter().map(|sc| sc.name.as_str()).collect();
    // Of those that nobody has named the ones in which nothing happens that these joints know nothing of.
    let told_here = |i: &usize| crate::quick::left_out(m, there[*i], &[]).is_empty();
    let chosen = if names.is_empty() { (0..there.len()).filter(told_here).collect() } else { by_name("scenario", names, &all)? };
    let mut plans = Vec::new();
    for sc in chosen.into_iter().map(|i| there[i]) {
        plans.push(planned(root, m, moving, &which, sc)?);
    }
    Ok(Set { show: Show { bodies, joints, boards, step: STEP, around: AIR }, joints: which, numbers: from, gears, plans })
}

/// Whether it orders joints about in a way that a machine of a few numbers understands.
pub fn ordered(sc: &MachineScenario) -> bool {
    sc.steps.iter().any(|s| matches!(s.action, MachineAction::Go { .. } | MachineAction::Follow { .. } | MachineAction::LetGo))
}

/// Of a scenario what joints are ordered to do, and the stops.
fn planned(
    root: &Path,
    m: &Machine,
    moving: &Moving,
    which: &[usize],
    sc: &MachineScenario,
) -> Result<(String, Plan, BTreeMap<usize, f64>), Diags> {
    let watched = |joint: usize| {
        let said = || Diag::error("B010", format!("{FILE}: it has no kind for `{}`", m.joints[joint].name));
        which.iter().position(|&i| i == joint).ok_or_else(said)
    };
    let mut start = BTreeMap::new();
    for (&joint, &at) in &sc.pose {
        start.insert(watched(joint)?, at);
    }
    let places = moving.things.iter().copied().zip(moving.places(sc)).collect();
    let mut plan = Plan { seconds: sc.duration, places, ..Plan::default() };
    for s in &sc.steps {
        match &s.action {
            MachineAction::Go { to } => {
                let mut places: Vec<Option<f64>> = vec![None; which.len()];
                for (joint, x) in to {
                    places[watched(*joint)?] = Some(*x);
                }
                plan.goals.push((s.at, places));
            }
            MachineAction::Follow { file } => {
                let wrong = |e: String| Diag::error("B010", format!("{}: {e}", sc.name)).at_opt(sc.origin.as_ref());
                let text = std::fs::read_to_string(root.join(file)).map_err(|e| wrong(format!("cannot read {file}: {e}")))?;
                let way = play::read(m, moving, file, &text)?;
                let first = way.motion.at[0];
                for (i, at) in way.motion.at.iter().enumerate() {
                    plan.way.push((s.at + at - first, which.iter().map(|&j| way.motion.links[moving.joints[j]].angle[i]).collect()));
                }
            }
            MachineAction::Stop { .. } | MachineAction::LetGo => plan.stops.push((s.at, true)),
            // What pushes the machine itself was nothing that its few numbers were found with: `quick` says that it is left out.
            MachineAction::Push { of: of @ Object::Loose(_), newtons, at_mm, hold } => {
                let Some(link) = moving.link(*of) else { continue };
                plan.pushes.push((s.at, link, *newtons, scale(*at_mm, 1e-3)));
                plan.pushes.extend(hold.map(|hold| (s.at + hold, link, [0.0; 3], [0.0; 3])));
            }
            _ => {}
        }
    }
    plan.pushes.sort_by(|a, b| a.0.total_cmp(&b.0));
    if !plan.way.is_empty() && !plan.goals.is_empty() {
        let text = format!("{} follows a way and goes somewhere besides; one of them is enough", sc.name);
        return Err(Diag::error("B010", text).at_opt(sc.origin.as_ref()).into());
    }
    Ok((sc.name.clone(), plan, start))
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
pub fn program(show: &Show, cache: &Path) -> Result<PathBuf, Diags> {
    built(show, WATCHER, &Cc::shared(cache)?, Host::here())
}

/// What happens to a machine whose joints are a few numbers each.
pub fn look(program: &Path, show: &Show, plan: &Plan, samples: Samples, ctx: &Context) -> Result<Seen, Diag> {
    let answer = crate::fit::play(program, &show.ask(plan, samples), &ctx.cancel);
    let lost = || match ctx.cancelled() {
        true => Diag::error("T011", "interrupted"),
        false => Diag::error("T013", "the program that moves the machine broke off"),
    };
    answer.and_then(|a| show.hear(plan, samples, &a)).ok_or_else(lost)
}

/// A machine that has been read, and its bodies.
pub struct Read<'a> {
    pub machine: &'a Machine,
    pub moving: &'a Moving,
}

/// The film of what was seen.
pub fn film(m: &Machine, moving: &Moving, dressed: &Wardrobe, set: &Set, seen: &Seen) -> Film {
    let count = seen.at.len();
    let free = moving.loose();
    let picture = |k: usize| moving.poses(&angles(set, seen, k), free.then_some(seen.base[k]), |i| seen.things.get(i)?.get(k).copied());
    let pictures: Vec<Vec<Pose>> = (0..count).map(picture).collect();
    let mut film = Film::new(&set.show.bodies, EVERY as f64 * STEP, &pictures);
    for (j, c) in set.show.joints.iter().zip(&seen.joints) {
        film.curve(j.link, Quantity::Torque, &c.torque, Some(j.numbers.within.torque));
    }
    let film = with_boards(m, moving, dressed, film);
    Film { shapes: dressed.shapes.clone(), ..film }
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
        "step": STEP,
        "joints": joints.collect::<Vec<_>>(),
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
