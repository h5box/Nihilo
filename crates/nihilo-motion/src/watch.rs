//! A machine whose joints are a few numbers each, only to be looked at: the table for `c/nh_watch.c`, and what `c/watch.c` is asked and
//! answers. How a machine moves is all that may be learnt from it, never that it passes.

use crate::model::{Bodies, ENGINE, Joint, MATH, Pad, Shape, Solid};
use crate::servo::{SERVO, Servo};
use crate::space::{Pose, Turn, V3};
use crate::watched::{Tried, WATCHED, Watched};
use nihilo_ir::{Diag, Diags};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;

const WATCH: &[(&str, &str)] = &[
    ("nh_watch.h", include_str!("../c/nh_watch.h")),
    ("nh_watch.c", include_str!("../c/nh_watch.c")),
    ("motion/motion.h", include_str!("../../../registry/firmware/motion/motion.h")),
    ("motion/motion.c", include_str!("../../../registry/firmware/motion/motion.c")),
    ("foc/foc.h", include_str!("../../../registry/firmware/foc/foc.h")),
    ("foc/foc.c", include_str!("../../../registry/firmware/foc/foc.c")),
];
/// Plays a plan to the machine `watched`.
pub const WATCHER: (&str, &str) = ("watch.c", include_str!("../c/watch.c"));

/// What a page calls, in the place of [`WATCHER`]; for wasm32.
pub const LIVE: (&str, &str) = ("live.c", include_str!("../c/live.c"));

/// `NH_WATCHED`: joints, and boards.
const ROOM: usize = 64;

/// A kind of joint in a few numbers. All as seen at the joint, behind the gear, but without what the gear loses.
#[derive(Clone, Debug, PartialEq)]
pub struct Numbers {
    /// What it is, and where the numbers come from. Shown to whoever watches.
    pub about: String,
    /// Radians of the shaft for one of the joint to which the rest belongs.
    pub ratio: f64,
    pub sort: Sort,
    pub within: Within,
    /// rad: the greatest way between it and the full joint in a run that it was not made from. `None`: nobody has measured it.
    pub apart: Option<f64>,
    /// Where the full joint can be played by itself.
    pub alone: Option<Alone>,
    pub stand_in: Option<StandIn>,
}

/// A machine with nothing but this joint, for the hardest seconds of a large one.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Alone {
    /// Its directory, from that of the file.
    pub machine: String,
    pub joint: String,
    /// The part that sends orders, over `firmware/joint-can` to node 1 or goals to the bus servo 1, and the stimulus that sets the volts: `bench/hub`, `bench/source.volts`.
    pub orders: String,
    pub supply: String,
    /// Macros of the unit that are taken from the watched machine.
    #[serde(default)]
    pub carries: Vec<String>,
    /// The stimulus that takes the K of its motor above the air when the seconds begin, as `iron` of `motor/brushless`. Without it it begins cold.
    #[serde(default)]
    pub warm: Option<String>,
    /// Degrees that it may be from where the watched joint was.
    pub follows: f64,
}

/// A device with the plugs of the board and a joint of the same few numbers, `world/watched-joint`, for whoever leads joints.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StandIn {
    /// Its directory, from that of the file.
    pub device: String,
    /// The joint in it.
    pub part: String,
    /// Which stimulus of that takes the place of which macro of the board: its number on the bus, and what else its firmware is built with.
    pub takes: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sort {
    /// Hears place, speed, torque and stiffness in each order.
    Drive(Watched),
    /// Hears a place alone.
    Servo(Servo),
}

/// Where the runs went that the numbers were made from.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Within {
    /// N m of the gear; rad/s; V
    pub torque: f64,
    pub speed: f64,
    pub volts: [f64; 2],
}

/// `watched.json` beside a board, `servo.json` beside what orders a servo about.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    about: String,
    /// kg m2 at the shaft. The machine knows it from the package of the motor.
    #[allow(dead_code)]
    rotor: f64,
    /// Of a drive, whose `numbers` are those of [`Watched`]. Without one it is a servo, seen at its own shaft: [`Servo`].
    ratio: Option<f64>,
    numbers: serde_json::Value,
    tried: Tried,
    /// Degrees at the worst moment of a run that the numbers were not made from, then shares of torque and current. `other` is the one like those that
    /// they were made from. None: nobody has measured it.
    apart: BTreeMap<String, [f64; 3]>,
    #[serde(default)]
    alone: Option<Alone>,
    #[serde(default)]
    stand_in: Option<StandIn>,
}

/// What the orders to a drive say besides place and speed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stiffness {
    pub kp: f64,
    pub kd: f64,
    /// N m, the most.
    pub most: f64,
}

/// What a joint is told and what feeds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub name: String,
    /// Index in [`Bodies::links`].
    pub link: usize,
    /// Index into [`Show::boards`]; without one it always has `volts`.
    pub board: Option<usize>,
    pub volts: f64,
    /// rad or m
    pub start: f64,
    /// Those of this joint, behind its own gear.
    pub numbers: Numbers,
    pub stiffness: Stiffness,
    /// Speed, acceleration and jerk on the way to a goal.
    pub limits: [f64; 3],
    /// kg m2 that its orders speed up ahead.
    pub inertia: f64,
    /// Its orders hold up ahead what hangs on it.
    pub weight: bool,
    /// Steps between two orders, and seconds until one arrives.
    pub every: usize,
    pub late: f64,
    pub stops: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Board {
    /// The one that feeds it, which stands before it.
    pub before: Option<usize>,
    pub ohms: f64,
    /// Of a source.
    pub volts: f64,
}

/// Shorter links than this, m, do not get a floor of their own: something longer hangs on them.
const LONG: f64 = 0.08;

/// Gives what falls something to fall on: a machine that stands loose on the ground has pads where its source says so, at its feet, and
/// all else would sink through the floor. Every longer link gets two balls within its largest solid, which do nothing while it stands.
pub fn lies_down(b: &mut Bodies) {
    let Some(rubber) = b.pads.first().map(|p| p.rubber) else { return };
    if b.links.first().is_none_or(|l| l.joint != Joint::Free) {
        return;
    }
    for (link, l) in b.links.iter().enumerate() {
        if b.pads.iter().any(|p| p.link == Some(link)) {
            continue;
        }
        let half = |s: &Solid| match s.shape {
            Shape::Box { half } | Shape::Ellipsoid { half } => half,
            Shape::Ball { radius } => [radius; 3],
            Shape::Cylinder { radius, half } => [radius, radius, half],
            Shape::Capsule { radius, half } => [radius, radius, half + radius],
        };
        let size = |s: &Solid| half(s).iter().product::<f64>();
        let Some(s) = l.solids.iter().max_by(|a, b| size(a).total_cmp(&size(b))) else { continue };
        let half = half(s);
        let long = (0..3).fold(0, |a, b| if half[b] > half[a] { b } else { a });
        let radius = half.iter().copied().fold(f64::INFINITY, f64::min);
        if half[long] < LONG / 2.0 {
            continue;
        }
        for side in [-1.0, 1.0] {
            let mut at = [0.0; 3];
            at[long] = side * (half[long] - radius);
            b.pads.push(Pad { link: Some(link), at: s.pose.apply(at), radius, rubber });
        }
    }
}

/// A machine to look at.
#[derive(Clone, Debug, PartialEq)]
pub struct Show {
    pub bodies: Bodies,
    pub joints: Vec<Member>,
    pub boards: Vec<Board>,
    /// s
    pub step: f64,
    /// °C of the air.
    pub around: f64,
}

/// What it is told to do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub seconds: f64,
    /// When, and where to, for each joint; `None` leaves it as it is.
    pub goals: Vec<(f64, Vec<Option<f64>>)>,
    /// A way that something else has worked out: moments, and the place of each joint. With one there are no goals.
    pub way: Vec<(f64, Vec<f64>)>,
    /// The emergency stop, pressed or let go.
    pub stops: Vec<(f64, bool)>,
    /// Where links stand at the beginning that are free, but for the base.
    pub places: Vec<(usize, Pose)>,
    /// From when on what link is pushed: N along the world, at a point of it, m.
    pub pushes: Vec<(f64, usize, V3, V3)>,
}

/// From one sample to the next so many steps, between two seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Samples {
    pub every: usize,
    pub from: f64,
    pub to: f64,
}

/// One joint at each sample.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Course {
    pub angle: Vec<f64>,
    pub speed: Vec<f64>,
    /// Of the motor, as seen at the joint.
    pub torque: Vec<f64>,
    pub volts: Vec<f64>,
    pub amps: Vec<f64>,
    /// The order: rad, rad/s, N m ahead.
    pub place: Vec<f64>,
    pub pace: Vec<f64>,
    pub ahead: Vec<f64>,
    /// What the gear did to the joint in the step before, N m or N.
    pub geared: Vec<f64>,
    /// K of the winding above the air.
    pub warm: Vec<f64>,
}

/// How far a joint was beyond its numbers: times what they were made for; since when, and when most.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Beyond {
    pub worst: f64,
    pub first: f64,
    pub most: f64,
}

/// What [`Seen::beyond`] is about.
/// The last: a drive that has given up for lack of volts, or is so warm that it gives less.
pub const BEYOND: [&str; 4] = ["torque", "speed", "volts", "state"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub at: Vec<f64>,
    pub joints: Vec<Course>,
    pub base: Vec<Pose>,
    /// Of each other link that is free, in their order.
    pub things: Vec<Vec<Pose>>,
    /// What presses on what: a pad, a block, and how many newtons.
    pub touch: Vec<Vec<(usize, usize, f64)>>,
    /// For each joint and each of [`BEYOND`].
    pub beyond: Vec<[Option<Beyond>; 4]>,
    /// Steps whose equations were not solved to the end.
    pub unsolved: u32,
    /// Seconds of the clock on the wall. The only number that is another one each time.
    pub took: f64,
}

/// `NH_ORDERS` less two: steps that an order to a drive can be late.
const LATE: f64 = 6.0;

impl Numbers {
    /// From the file `name`.
    pub fn read(name: &str, text: &str) -> Result<Numbers, Diag> {
        let wrong = |what: String| Diag::error("B011", format!("{name}: {what}")).help("`nihilo explain B011` says what such a file holds");
        let f: File = serde_json::from_str(text).map_err(|e| wrong(e.to_string()))?;
        let sort = match f.ratio {
            Some(_) => serde_json::from_value(f.numbers).map(Sort::Drive),
            None => serde_json::from_value(f.numbers).map(Sort::Servo),
        };
        let sort = sort.map_err(|e| wrong(format!("`numbers` of a {}: {e}", if f.ratio.is_some() { "drive" } else { "servo" })))?;
        let apart = f.apart.get("other").map(|x| x[0]).or_else(|| f.apart.values().map(|x| x[0]).reduce(f64::max));
        let within = Within { torque: f.tried.torque, speed: f.tried.speed, volts: f.tried.volts };
        let n = Numbers {
            about: f.about,
            ratio: f.ratio.unwrap_or(1.0),
            sort,
            within,
            apart: apart.map(f64::to_radians),
            alone: f.alone,
            stand_in: f.stand_in,
        };
        let (not_below, mut above) = match &n.sort {
            Sort::Drive(d) => {
                let some = [
                    d.delay, d.parts, d.wakes, d.shorted, d.low, d.drops, d.patience, d.damping, d.rest, d.idle, d.ohms, d.winding, d.dry,
                    d.viscous,
                ];
                (some.to_vec(), vec![d.most, d.able, d.fast, d.housing, d.holds, d.follows, d.hot - d.warm])
            }
            Sort::Servo(s) => {
                let above = [
                    s.kt,
                    s.ohms,
                    s.slow,
                    s.gain,
                    s.most,
                    s.fast,
                    s.rises,
                    s.steps,
                    s.beat,
                    s.hot,
                    s.winding,
                    s.follows,
                    s.housing,
                    s.surrounds,
                ];
                (s.values().into_iter().map(|v| v.1).collect(), above.to_vec())
            }
        };
        above.extend([n.within.torque, n.within.speed, n.within.volts[0], n.within.volts[1] - n.within.volts[0], n.ratio.abs()]);
        if not_below.iter().any(|x| !(*x >= 0.0 && x.is_finite())) || above.iter().any(|x| !(*x > 0.0 && x.is_finite())) {
            return Err(wrong("a value is below 0, or one is 0 that must not be".into()));
        }
        Ok(n)
    }

    /// The same motor and board behind another gear. What time does stays, torques grow with the ratio.
    pub fn behind(&self, ratio: f64) -> Numbers {
        let k = (ratio / self.ratio).abs();
        if k == 1.0 {
            return Numbers { ratio, ..self.clone() };
        }
        let sort = match &self.sort {
            Sort::Drive(d) => Sort::Drive(Watched {
                shorted: d.shorted * k * k,
                most: d.most * k,
                able: d.able * k,
                fast: d.fast / k,
                damping: d.damping * k * k,
                ohms: d.ohms / (k * k),
                dry: d.dry * k,
                viscous: d.viscous * k * k,
                ..*d
            }),
            // It is stepped at its own shaft, in front of that gear.
            Sort::Servo(s) => Sort::Servo(*s),
        };
        let within = Within { torque: self.within.torque * k, speed: self.within.speed / k, ..self.within };
        // Nobody has held it against a full joint with that gear.
        Numbers { ratio, sort, within, apart: None, ..self.clone() }
    }
}

impl Show {
    pub fn check(&self) -> Diags {
        let mut said = self.bodies.check();
        for (what, count) in [("joints", self.joints.len()), ("boards on one supply", self.boards.len())] {
            if count > ROOM {
                let text = format!("{count} {what} are more than the {ROOM} there is room for");
                said.push(Diag::error("B005", text).help("watch the parts of the machine one by one"));
            }
        }
        for j in &self.joints {
            // Of a drive so many orders are kept, of a servo one.
            let (own, most) = match &j.numbers.sort {
                Sort::Drive(d) => (d.delay, LATE * self.step),
                Sort::Servo(s) => {
                    if self.step > s.beat {
                        let text =
                            format!("`{}` looks at itself every {:.1} ms, and a step has {:.1} ms", j.name, 1e3 * s.beat, 1e3 * self.step);
                        said.push(Diag::error("B005", text).about(&j.name).help("smaller steps"));
                    }
                    (0.0, (j.every as f64 - 1.0) * self.step)
                }
            };
            if own + j.late > most + 1e-12 {
                let text =
                    format!("orders reach `{}` {:.1} ms late, and {:.1} ms is the most here", j.name, 1e3 * j.late, 1e3 * (most - own));
                said.push(Diag::error("B005", text).about(&j.name).help("fewer joints on one bus, or a smaller `late`"));
            }
        }
        said
    }

    /// All C files of the machine with `main`, which is [`WATCHER`] or [`LIVE`], by their names in one directory. Those that end with `.c` are
    /// compiled, with its `motion` in the path of the headers.
    pub fn files(&self, main: (&'static str, &str)) -> Vec<(&'static str, String)> {
        let own = [("machine.c", self.bodies.table("machine")), ("watched.c", self.table("watched"))];
        let fixed = ENGINE.iter().chain(MATH).chain(SERVO).chain(WATCHED).chain(WATCH).chain([&main]);
        fixed.map(|(name, text)| (*name, text.to_string())).chain(own).collect()
    }

    /// C text that defines `const nh_watch <symbol>` and, beside it, `const nh_machine machine`. Call [`Show::check`] first.
    pub fn table(&self, symbol: &str) -> String {
        let mut out = String::from("#include \"nh_watch.h\"\n\nextern const nh_machine machine;\n\n");
        let _ = writeln!(out, "static const nh_watch_joint joints[] = {{");
        for j in &self.joints {
            let n = &j.numbers;
            let list = |all: &[(&str, f64)]| all.iter().map(|(name, x)| format!(".{name} = {x:e}")).collect::<Vec<_>>().join(", ");
            let own = match &n.sort {
                Sort::Drive(d) => {
                    let all = [
                        ("delay", d.delay + j.late),
                        ("parts", d.parts),
                        ("wakes", d.wakes),
                        ("shorted", d.shorted),
                        ("most", d.most),
                        ("able", d.able),
                        ("warm", d.warm),
                        ("hot", d.hot),
                        ("fast", d.fast),
                        ("low", d.low),
                        ("drops", d.drops),
                        ("patience", d.patience),
                        ("damping", d.damping),
                        ("rest", d.rest),
                        ("idle", d.idle),
                        ("ohms", d.ohms),
                        ("housing", d.housing),
                        ("holds", d.holds),
                        ("winding", d.winding),
                        ("follows", d.follows),
                    ];
                    format!(".drive = 1, .as_drive = {{{}}}", list(&all))
                }
                Sort::Servo(s) => {
                    let late = (j.late / self.step).round().max(0.0);
                    format!(".late = {late:.0}, .as_servo = {{{}}}", list(&s.values()))
                }
            };
            let [speed, acceleration, jerk] = j.limits;
            let rest = [
                ("volts", j.volts),
                ("start", j.start),
                ("inertia", j.inertia),
                ("kp", j.stiffness.kp),
                ("kd", j.stiffness.kd),
                ("most", j.stiffness.most),
                ("torque", n.within.torque),
                ("speed", n.within.speed),
                ("low", n.within.volts[0]),
                ("high", n.within.volts[1]),
            ];
            let _ = writeln!(
                out,
                "    {{{own},\n     .link = {}, .board = {}, .limits = {{{speed:e}f, {acceleration:e}f, {jerk:e}f}}, .weight = {}, .every = {}, .stops = {}, {}}}, // {}",
                j.link,
                j.board.map_or(-1, |b| b as i64),
                u8::from(j.weight),
                j.every,
                u8::from(j.stops),
                list(&rest),
                j.name
            );
        }
        // C has no empty tables.
        if self.joints.is_empty() {
            out.push_str("    {.link = 0},\n");
        }
        out.push_str("};\n\nstatic const nh_watch_board boards[] = {\n");
        for b in &self.boards {
            let before = b.before.map_or(-1, |b| b as i64);
            let _ = writeln!(out, "    {{.before = {before}, .ohms = {:e}, .volts = {:e}}},", b.ohms, b.volts);
        }
        if self.boards.is_empty() {
            out.push_str("    {.before = -1},\n");
        }
        let _ = write!(
            out,
            "}};\n\nconst nh_watch {symbol} = {{.machine = &machine, .joints = {}, .joint = joints, .boards = {}, .board = boards, .step = {:e}, .around = {:e}}};\n",
            self.joints.len(),
            self.boards.len(),
            self.step,
            self.around
        );
        out
    }

    fn steps(&self, seconds: f64) -> f64 {
        (seconds / self.step).round()
    }

    /// What `watch.c` reads.
    pub fn ask(&self, plan: &Plan, samples: Samples) -> Vec<u8> {
        let head = [
            self.steps(plan.seconds),
            samples.every as f64,
            self.steps(samples.from),
            self.steps(samples.to),
            plan.goals.len() as f64,
            plan.way.len() as f64,
            plan.stops.len() as f64,
            plan.places.len() as f64,
            plan.pushes.len() as f64,
        ];
        let goals = plan.goals.iter().flat_map(|(at, to)| [*at].into_iter().chain(to.iter().map(|x| x.unwrap_or(f64::NAN))));
        let way = plan.way.iter().flat_map(|(at, to)| [*at].into_iter().chain(to.iter().copied()));
        let stops = plan.stops.iter().flat_map(|(at, pressed)| [*at, f64::from(u8::from(*pressed))]);
        let places = plan.places.iter().flat_map(|(link, p)| [*link as f64].into_iter().chain(p.at).chain(p.turn.0));
        let pushes = plan.pushes.iter().flat_map(|(at, link, force, point)| [*at, *link as f64].into_iter().chain(*force).chain(*point));
        head.into_iter().chain(goals).chain(way).chain(stops).chain(places).chain(pushes).flat_map(f64::to_le_bytes).collect()
    }

    /// What it answers; `None` if that is not complete.
    pub fn hear(&self, plan: &Plan, samples: Samples, answer: &[u8]) -> Option<Seen> {
        let mut all = answer.as_chunks::<8>().0.iter().map(|b| f64::from_le_bytes(*b));
        let things = self.bodies.links.iter().skip(1).filter(|l| l.joint == Joint::Free).count();
        let mut seen = Seen { joints: vec![Course::default(); self.joints.len()], things: vec![Vec::new(); things], ..Seen::default() };
        let (from, to) = (self.steps(samples.from), self.steps(samples.to).min(self.steps(plan.seconds)));
        for i in 0..=((to - from).max(0.0) as usize / samples.every) {
            seen.at.push((from + (i * samples.every) as f64) * self.step);
            for c in &mut seen.joints {
                let each = [
                    &mut c.angle,
                    &mut c.speed,
                    &mut c.torque,
                    &mut c.volts,
                    &mut c.amps,
                    &mut c.place,
                    &mut c.pace,
                    &mut c.ahead,
                    &mut c.geared,
                    &mut c.warm,
                ];
                for v in each {
                    v.push(all.next()?);
                }
            }
            let mut some = || all.next();
            for one in std::iter::once(&mut seen.base).chain(&mut seen.things) {
                let at = [some()?, some()?, some()?];
                one.push(Pose { at, turn: Turn::new([some()?, some()?, some()?, some()?])? });
            }
            let count = some()? as usize;
            seen.touch.push((0..count).map(|_| Some((some()? as usize, some()? as usize, some()?))).collect::<Option<_>>()?);
        }
        for _ in &self.joints {
            let mut one = || {
                let [worst, first, most] = [all.next()?, all.next()?, all.next()?];
                Some((worst > 0.0).then_some(Beyond { worst, first, most }))
            };
            seen.beyond.push([one()?, one()?, one()?, one()?]);
        }
        seen.unsolved = all.next()? as u32;
        seen.took = all.next()? * 1e-9;
        all.next().is_none().then_some(seen)
    }
}
