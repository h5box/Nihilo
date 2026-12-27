//! A machine whose joints are a few numbers each, only to be looked at: the table for `c/nh_watch.c`, and what `c/watch.c` is asked and
//! answers. How a machine moves is all that may be learnt from it, never that it passes.

use crate::model::{Bodies, Joint, Pad, Shape, Solid};
use crate::reduced::Reduced;
use crate::space::{Pose, Turn};
use nihilo_ir::{Diag, Diags};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// C files beside [`ENGINE`](crate::ENGINE), [`MATH`](crate::MATH) and [`REDUCED`](crate::reduced::REDUCED). They want `motion` in the path of their headers.
pub const WATCH: &[(&str, &str)] = &[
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
const WATCHED: usize = 64;

/// A kind of joint in a few numbers, as a file `watch.json` beside a board or a servo has it. All as seen at the joint, behind the gear, but without
/// what the gear loses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Numbers {
    /// What it is, and where the numbers come from. Shown to whoever watches.
    pub what: String,
    pub made_from: String,
    /// Radians of the shaft for one of the joint that `joint`, `copper`, `brake` and `within` belong to.
    pub ratio: f64,
    pub joint: Reduced,
    /// V at which they were found.
    pub volts: f64,
    /// W for one (N m)^2, and W that it takes at rest.
    pub copper: f64,
    pub idle: f64,
    /// N m s of the shorted windings after an emergency stop; 0: it turns freely.
    pub brake: f64,
    pub within: Within,
    /// rad: the greatest and the usual way between it and the full joint in the runs that it was made from. `None`: nobody has measured it.
    pub apart: Option<[f64; 2]>,
}

/// Where the runs went that the numbers were made from.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Within {
    /// N m, rad/s, V
    pub torque: f64,
    pub speed: f64,
    pub volts: [f64; 2],
}

/// What a joint is told and what feeds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Watched {
    pub name: String,
    /// Index in [`Bodies::links`].
    pub link: usize,
    /// Index into [`Show::boards`].
    pub board: Option<usize>,
    /// rad or m
    pub start: f64,
    /// Radians of the shaft for one of this joint.
    pub ratio: f64,
    pub numbers: Numbers,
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
        if b.pads.iter().any(|p| p.link == link) {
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
            b.pads.push(Pad { link, at: s.pose.apply(at), radius, rubber });
        }
    }
}

/// A machine to look at.
#[derive(Clone, Debug, PartialEq)]
pub struct Show {
    pub bodies: Bodies,
    pub joints: Vec<Watched>,
    pub boards: Vec<Board>,
    /// s
    pub step: f64,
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
pub const BEYOND: [&str; 3] = ["torque", "speed", "volts"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub at: Vec<f64>,
    pub joints: Vec<Course>,
    pub base: Vec<Pose>,
    /// For each joint and each of [`BEYOND`].
    pub beyond: Vec<[Option<Beyond>; 3]>,
    /// Steps whose equations were not solved to the end.
    pub unsolved: u32,
    /// Seconds of the clock on the wall. The only number that is another one each time.
    pub took: f64,
}

impl Numbers {
    /// From the file `name`.
    pub fn read(name: &str, text: &str) -> Result<Numbers, Diag> {
        let help = "`nihilo explain B011` says what such a file holds";
        let n: Numbers = serde_json::from_str(text).map_err(|e| Diag::error("B011", format!("{name}: {e}")).help(help))?;
        let r = &n.joint;
        let not_below =
            [r.kp, r.kd, r.delay, r.rate, r.change, r.lag, r.most, r.stall, r.free, r.warming, r.cooling, n.copper, n.idle, n.brake];
        let above = [n.volts, n.within.torque, n.within.speed, n.within.volts[0], n.within.volts[1] - n.within.volts[0]];
        if not_below.iter().any(|x| !(*x >= 0.0 && x.is_finite()))
            || above.iter().any(|x| !(*x > 0.0 && x.is_finite()))
            || n.ratio == 0.0
            || !n.ratio.is_finite()
        {
            let text = format!("{name}: a value is below 0, or `volts`, `ratio` or `within` says nothing");
            return Err(Diag::error("B011", text).help(help));
        }
        Ok(n)
    }

    /// The same motor and board behind another gear. What time does stays, torques grow with the ratio.
    pub fn behind(&self, ratio: f64) -> Numbers {
        let k = (ratio / self.ratio).abs();
        if k == 1.0 {
            return Numbers { ratio, ..self.clone() };
        }
        let r = &self.joint;
        let joint = Reduced {
            kp: r.kp * k * k,
            kd: r.kd * k * k,
            rate: r.rate / k,
            change: r.change / k,
            most: r.most * k,
            stall: r.stall * k,
            free: r.free / k,
            warming: r.warming / (k * k),
            ..*r
        };
        let within = Within { torque: self.within.torque * k, speed: self.within.speed / k, ..self.within };
        let apart = self.apart.map(|a| a.map(|x| x / k));
        Numbers { ratio, joint, copper: self.copper / (k * k), brake: self.brake * k * k, within, apart, ..self.clone() }
    }
}

impl Show {
    pub fn check(&self) -> Diags {
        let mut said = self.bodies.check();
        for (what, count) in [("joints", self.joints.len()), ("boards on one supply", self.boards.len())] {
            if count > WATCHED {
                let text = format!("{count} {what} are more than the {WATCHED} there is room for");
                said.push(Diag::error("B005", text).help("watch the parts of the machine one by one"));
            }
        }
        said
    }

    /// C text that defines `const nh_watch <symbol>` and, beside it, `const nh_machine machine`. Call [`Show::check`] first.
    pub fn table(&self, symbol: &str) -> String {
        let mut out = String::from("#include \"nh_watch.h\"\n\nextern const nh_machine machine;\n\n");
        let _ = writeln!(out, "static const nh_watch_joint joints[] = {{");
        for j in &self.joints {
            let n = j.numbers.behind(j.ratio);
            let r = Reduced { delay: n.joint.delay + j.late, ..n.joint };
            let _ = writeln!(
                out,
                "    {{.numbers = {{.kp = {:e}, .kd = {:e}, .open = {}, .delay = {:e}, .rate = {:e}, .change = {:e}, .lag = {:e}, .most = {:e}, \
                 .stall = {:e}, .free = {:e}, .warming = {:e}, .cooling = {:e}}},",
                r.kp,
                r.kd,
                u8::from(r.open),
                r.delay,
                r.rate,
                r.change,
                r.lag,
                r.most,
                r.stall,
                r.free,
                r.warming,
                r.cooling
            );
            let [speed, acceleration, jerk] = j.limits;
            let _ = writeln!(
                out,
                "     .link = {}, .board = {}, .start = {:e}, .limits = {{{speed:e}f, {acceleration:e}f, {jerk:e}f}}, .inertia = {:e}, .weight = {}, \
                 .every = {}, .volts = {:e}, .copper = {:e}, .idle = {:e}, .stops = {}, .brake = {:e}, .torque = {:e}, .speed = {:e}, .low = {:e}, \
                 .high = {:e}}}, // {}",
                j.link,
                j.board.map_or(-1, |b| b as i64),
                j.start,
                j.inertia,
                u8::from(j.weight),
                j.every,
                n.volts,
                n.copper,
                n.idle,
                u8::from(j.stops),
                n.brake,
                n.within.torque,
                n.within.speed,
                n.within.volts[0],
                n.within.volts[1],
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
            "}};\n\nconst nh_watch {symbol} = {{.machine = &machine, .joints = {}, .joint = joints, .boards = {}, .board = boards, .step = {:e}}};\n",
            self.joints.len(),
            self.boards.len(),
            self.step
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
        ];
        let goals = plan.goals.iter().flat_map(|(at, to)| [*at].into_iter().chain(to.iter().map(|x| x.unwrap_or(f64::NAN))));
        let way = plan.way.iter().flat_map(|(at, to)| [*at].into_iter().chain(to.iter().copied()));
        let stops = plan.stops.iter().flat_map(|(at, pressed)| [*at, f64::from(u8::from(*pressed))]);
        head.into_iter().chain(goals).chain(way).chain(stops).flat_map(f64::to_le_bytes).collect()
    }

    /// What it answers; `None` if that is not complete.
    pub fn hear(&self, plan: &Plan, samples: Samples, answer: &[u8]) -> Option<Seen> {
        let mut all = answer.as_chunks::<8>().0.iter().map(|b| f64::from_le_bytes(*b));
        let mut seen = Seen { joints: vec![Course::default(); self.joints.len()], ..Seen::default() };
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
                    &mut c.warm,
                ];
                for v in each {
                    v.push(all.next()?);
                }
            }
            let mut some = || all.next();
            let at = [some()?, some()?, some()?];
            seen.base.push(Pose { at, turn: Turn::new([some()?, some()?, some()?, some()?])? });
        }
        for _ in &self.joints {
            let mut one = || {
                let [worst, first, most] = [all.next()?, all.next()?, all.next()?];
                Some((worst > 0.0).then_some(Beyond { worst, first, most }))
            };
            seen.beyond.push([one()?, one()?, one()?]);
        }
        seen.unsolved = all.next()? as u32;
        seen.took = all.next()? * 1e-9;
        all.next().is_none().then_some(seen)
    }
}
