//! A joint without its circuit and firmware, fitted to runs of the whole thing, and how far the two are apart.
//! `rt/nh_reduced.h` says what each value means.

use crate::model::{Motor, Servo};
use nihilo_ir::{Diag, Diags};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// C files for the simulator.
pub const REDUCED: &[(&str, &str)] = &[
    ("nh_reduced.h", include_str!("../../nihilo-native/rt/nh_reduced.h")),
    ("nh_reduced.c", include_str!("../../nihilo-native/rt/nh_reduced.c")),
];

/// `NH_LATE`.
const LATE: usize = 128;
/// 1/K, resistance of copper.
const COPPER: f64 = 0.00393;

/// A limit of 0 is none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Reduced {
    pub kp: f64,
    pub kd: f64,
    pub open: bool,
    pub delay: f64,
    pub rate: f64,
    pub change: f64,
    pub lag: f64,
    pub most: f64,
    pub stall: f64,
    pub free: f64,
    pub warming: f64,
    pub cooling: f64,
}

/// What a run of the whole joint has to record, one sample every `every` seconds. All as seen at the joint.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub every: f64,
    /// rad: where the joint was told to go.
    pub command: Vec<f64>,
    pub angle: Vec<f64>,
    pub speed: Vec<f64>,
    /// N m that the motor gave, the mean from this sample to the next.
    pub torque: Vec<f64>,
    /// K of the winding above the surroundings; empty if nobody looked.
    pub warm: Vec<f64>,
}

/// How far a reduced joint is from the runs. rad and N m.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Apart {
    /// Of the angle when the reduced joint moves by itself: greatest, and root of the mean square.
    pub angle: f64,
    pub angle_rms: f64,
    /// Of the torque at the same angles and speeds.
    pub torque_rms: f64,
    /// The greatest torque in the runs, to compare with.
    pub torque: f64,
    /// K, greatest.
    pub warm: f64,
}

/// `nh_reduced_state`.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    late: [f64; LATE],
    next: usize,
    begun: bool,
    target: f64,
    target_speed: f64,
    torque: f64,
    pub warm: f64,
}

impl Default for State {
    fn default() -> State {
        State { late: [0.0; LATE], next: 0, begun: false, target: 0.0, target_speed: 0.0, torque: 0.0, warm: 0.0 }
    }
}

fn within(x: f64, low: f64, high: f64) -> f64 {
    if x < low {
        low
    } else if x > high {
        high
    } else {
        x
    }
}

impl Reduced {
    /// Moves the target towards `to` for some seconds and returns its mean way from `from`, times the seconds.
    fn follow(&self, s: &mut State, to: f64, from: f64, seconds: f64) -> f64 {
        if seconds <= 0.0 {
            return 0.0;
        }
        let (way, begun) = (to - s.target, s.target - from);
        if self.change > 0.0 {
            // Steps of equal length, each slower by `most` than the one before, that end in `to`: n of them behind
            // this one, d = (n + 1) v - n (n + 1) / 2 most for a way of d in one step.
            let (most, d) = (self.change * seconds, way.abs() / seconds);
            let n = ((0.25 + 2.0 * d / most).sqrt() - 0.5).floor();
            let mut fast = d / (n + 1.0) + n * most / 2.0;
            if self.rate > 0.0 && fast > self.rate {
                fast = self.rate;
            }
            s.target_speed += within(if way < 0.0 { -fast } else { fast } - s.target_speed, -most, most);
            let gone = s.target_speed * seconds;
            s.target += gone;
            return (begun + gone / 2.0) * seconds;
        }
        let needs = if self.rate > 0.0 { way.abs() / self.rate } else { 0.0 };
        if needs >= seconds {
            let gone = if way < 0.0 { -self.rate * seconds } else { self.rate * seconds };
            s.target += gone;
            return (begun + gone / 2.0) * seconds;
        }
        s.target = to;
        (begun + way) * seconds - way * needs / 2.0
    }

    /// `nh_reduced_step`, to the bit.
    pub fn step(&self, s: &mut State, command: f64, angle: f64, speed: f64, supply: f64, seconds: f64) -> f64 {
        if !s.begun {
            (s.late, s.target, s.begun) = ([angle; LATE], angle, true);
        }
        s.late[s.next] = command;
        let steps = within(self.delay / seconds, 0.0, (LATE - 2) as f64);
        let whole = steps as usize;
        let newer = s.late[(s.next + LATE - whole) % LATE];
        let older = s.late[(s.next + LATE - whole - 1) % LATE];
        // The older command still acts for a part of the step. The torque is that of the mean target.
        let (old, from) = ((steps - whole as f64) * seconds, s.target);
        let mut mean = self.follow(s, older, from, old);
        mean += self.follow(s, newer, from, seconds - old);
        s.next = (s.next + 1) % LATE;

        let cold = 1.0 / (1.0 + COPPER * s.warm);
        let mut asked = self.kp * (from + mean / seconds - angle);
        if self.open {
            asked = (asked * supply - self.kd * speed) * cold;
        } else {
            asked -= self.kd * speed;
        }
        if self.most > 0.0 {
            asked = within(asked, -self.most, self.most);
        }
        if self.stall > 0.0 {
            let at_rest = self.stall * supply;
            let lost = if self.free > 0.0 { self.stall / self.free * speed } else { 0.0 };
            asked = within(asked, (-at_rest - lost) * cold, (at_rest - lost) * cold);
        }
        s.torque += (asked - s.torque) * (seconds / (seconds + self.lag));

        let heat = self.warming * s.torque * s.torque * (1.0 + COPPER * s.warm);
        s.warm = (s.warm + seconds * heat) / (1.0 + seconds * self.cooling);
        s.torque
    }

    /// The same as far as a description of a robot can say it: stiffness, damping, delay and greatest torque of the
    /// motor. What does not fit is said (B004).
    pub fn describe(&self, joint: &str, m: &mut Motor) -> Diags {
        let mut said = Diags::default();
        m.servo = Some(Servo { kp: self.kp, kd: self.kd });
        m.delay = self.delay + self.lag;
        let most = [self.most, self.stall].into_iter().filter(|&t| t > 0.0).reduce(f64::min);
        m.torque = most.map(|t| t / m.ratio.abs()).or(m.torque);
        let lost: Vec<&str> = [
            (self.rate > 0.0 || self.change > 0.0, "the limited rate or acceleration of its target"),
            (self.stall > 0.0 && self.free > 0.0, "the torque that falls with the speed"),
            (self.warming > 0.0, "its heat"),
        ]
        .iter()
        .filter(|(there, _)| *there)
        .map(|(_, what)| *what)
        .collect();
        if !lost.is_empty() {
            let text = format!("of the joint `{joint}` a description of a robot cannot hold {}", lost.join(", "));
            let help = "whoever trains with it should not ask for more speed and torque than the joint has";
            said.push(Diag::warning("B004", text).about(joint).help(help));
        }
        said
    }

    /// C text: `const nh_reduced <symbol>`.
    pub fn table(&self, symbol: &str) -> String {
        let mut out = format!("#include \"nh_reduced.h\"\n\nconst nh_reduced {symbol} = {{");
        let values = [
            ("kp", self.kp),
            ("kd", self.kd),
            ("delay", self.delay),
            ("rate", self.rate),
            ("change", self.change),
            ("lag", self.lag),
            ("most", self.most),
            ("stall", self.stall),
            ("free", self.free),
            ("warming", self.warming),
            ("cooling", self.cooling),
        ];
        for (i, (name, x)) in values.iter().enumerate() {
            let _ = write!(out, "{}.{name} = {x:e}", if i > 0 { ", " } else { "" });
        }
        let _ = write!(out, ", .open = {}}};", u8::from(self.open));
        out + "\n"
    }

    /// Torques at the angles and speeds of a run.
    fn torques<'a>(&'a self, run: &'a Run) -> impl Iterator<Item = f64> + 'a {
        let mut s = State::default();
        (0..run.command.len()).map(move |i| {
            if let Some(&warm) = run.warm.get(i) {
                s.warm = warm;
            }
            self.step(&mut s, run.command[i], run.angle[i], run.speed[i], 1.0, run.every)
        })
    }

    /// Lets the reduced joint move by itself: `inertia` (kg m2 at the joint) against everything else that acted on
    /// it in the run, which the run tells: what the torque of the motor does not explain of the acceleration.
    pub fn apart(&self, runs: &[Run], inertia: f64) -> Apart {
        let mut out = Apart::default();
        let (mut squares, mut torques, mut count) = (0.0, 0.0, 0usize);
        for run in runs {
            let dt = run.every;
            let mut s = State::default();
            let (mut angle, mut speed) = (first(&run.angle), first(&run.speed));
            s.warm = first(&run.warm);
            for i in 0..run.command.len() {
                let off = (angle - run.angle[i]).abs();
                out.angle = out.angle.max(off);
                squares += off * off;
                count += 1;
                if let Some(warm) = run.warm.get(i) {
                    out.warm = out.warm.max((warm - s.warm).abs());
                }
                let Some(next) = run.speed.get(i + 1) else { break };
                let others = inertia * (next - run.speed[i]) / dt - run.torque[i];
                let torque = self.step(&mut s, run.command[i], angle, speed, 1.0, dt);
                let before = speed;
                speed += dt * (torque + others) / inertia;
                // As the whole joint went on in this step, which may have been in many smaller ones.
                let own = run.angle[i + 1] - run.angle[i] - dt * (run.speed[i] + next) / 2.0;
                angle += dt * (before + speed) / 2.0 + own;
            }
            for (ours, theirs) in self.torques(run).zip(&run.torque) {
                torques += (ours - theirs).powi(2);
                out.torque = out.torque.max(theirs.abs());
            }
        }
        if count > 0 {
            out.angle_rms = (squares / count as f64).sqrt();
            out.torque_rms = (torques / count as f64).sqrt();
        }
        out
    }

    /// The joint that behaves most like these runs. Only what they show can be found: a run that never
    /// asks for more than the motor can do tells nothing about its limits, which is said (B006). `open`: the
    /// firmware sets the duty of a bridge without a loop for the current, as in cheap servos. The values belong to
    /// steps as long as those of the runs.
    pub fn fit(runs: &[Run], open: bool) -> (Option<Reduced>, Diags) {
        let mut said = Diags::default();
        let wrong = |what: &str| Diag::error("B006", format!("no joint can be fitted: {what}"));
        let bad = |r: &Run| {
            let n = r.command.len();
            let all = [&r.command, &r.angle, &r.speed, &r.torque];
            r.every.is_nan()
                || r.every <= 0.0
                || n < 10
                || all.iter().any(|v| v.len() != n || v.iter().any(|x| !x.is_finite()))
                || !(r.warm.is_empty() || (r.warm.len() == n && r.warm.iter().all(|x| x.is_finite())))
        };
        if runs.is_empty() || runs.iter().any(bad) {
            said.push(wrong("a run is empty or not complete").help("record command, angle, speed and torque at the same moments"));
            return (None, said);
        }
        let all = |f: fn(&Run) -> &Vec<f64>| runs.iter().flat_map(f).fold(0.0, |m: f64, x| m.max(x.abs()));
        let (torque, speed) = (all(|r| &r.torque), all(|r| &r.speed));
        if torque == 0.0 || speed == 0.0 {
            said.push(wrong("the motor did nothing in the runs").help("tell the joint to go somewhere, with steps small and large"));
            return (None, said);
        }

        // Everything at once, from the best of many places; then whatever the runs do not need is left out again.
        let mut starts = scattered(runs, open, torque, speed);
        starts.truncate(4);
        let mut used: Vec<usize> = (0..9).collect();
        let whole = starts.into_iter().map(|x| search(runs, open, x, &used)).min_by(|a, b| a.0.total_cmp(&b.0));
        let Some(mut best) = whole else { return (None, said) };
        // What a further value has to bring: 2 % of what is left, or it only follows the noise.
        let enough = best.0 * 1.02 + 1e-9 * torque;
        for some in [&[LAG][..], &[MOST], &[CHANGE], &[RATE], &LINE] {
            let fewer: Vec<usize> = used.iter().copied().filter(|i| !some.contains(i)).collect();
            let mut from = best.1;
            some.iter().for_each(|&i| from[i] = 0.0);
            let without = search(runs, open, from, &fewer);
            if without.0 <= enough {
                (best, used) = (without, fewer);
            }
        }
        let values = best.1;
        let mut out = Reduced::from(values, open);

        // Whether the runs met the limits: without them the torque would be another one.
        let free = Reduced { most: 0.0, stall: 0.0, free: 0.0, ..out };
        let met = runs.iter().flat_map(|r| out.torques(r).zip(free.torques(r))).filter(|(a, b)| (a - b).abs() > 0.01 * torque).count();
        if met * 200 < runs.iter().map(|r| r.command.len()).sum() {
            (out.most, out.stall, out.free) = (0.0, 0.0, 0.0);
            let text = "the runs never asked the joint for more than it can do, so its limits are not known";
            said.push(Diag::warning("B006", text).help("add a step so large that the motor gives all it can"));
        }
        (out.warming, out.cooling) = heat(runs);
        (Some(out), said)
    }
}

impl Reduced {
    fn from([kp, kd, delay, rate, lag, most, stall, free, change]: [f64; 9], open: bool) -> Reduced {
        Reduced { kp, kd, open, delay, rate, change, lag, most, stall, free, warming: 0.0, cooling: 0.0 }
    }
}

fn first(v: &[f64]) -> f64 {
    v.first().copied().unwrap_or(0.0)
}

// Places of the values that can be left out.
const RATE: usize = 3;
const LAG: usize = 4;
const MOST: usize = 5;
const LINE: [usize; 2] = [6, 7];
const CHANGE: usize = 8;

/// Places all over what is possible at the torques and speeds of the runs, the best first.
fn scattered(runs: &[Run], open: bool, torque: f64, speed: f64) -> Vec<[f64; 9]> {
    let every = first(&runs.iter().map(|r| r.every).collect::<Vec<_>>());
    let far = |r: &Run| r.command.iter().zip(&r.angle).fold(0.0, |m: f64, (c, a)| m.max((c - a).abs()));
    let error = runs.iter().map(far).fold(1e-9, f64::max);
    // From, to; the second one, damping, as seconds: a share of the stiffness.
    let ranges = [
        (0.5 * torque / error, 500.0 * torque / error),
        (1e-3, 0.2),
        (0.3 * every, 40.0 * every),
        (0.7 * speed, 2.0 * speed),
        (0.1 * every, 10.0 * every),
        (0.7 * torque, 2.0 * torque),
        (0.7 * torque, 2.0 * torque),
        (0.8 * speed, 3.0 * speed),
        (2.0 * speed, 200.0 * speed),
    ];
    // Halton's numbers: even in every direction, and the same in every run.
    let halton = |mut i: u32, base: u32| {
        let (mut share, mut out) = (1.0, 0.0);
        while i > 0 {
            share /= f64::from(base);
            out += share * f64::from(i % base);
            i /= base;
        }
        out
    };
    let place = |i: u32| {
        let mut x: [f64; 9] = std::array::from_fn(|k| {
            let (low, high): (f64, f64) = ranges[k];
            low * (high / low).powf(halton(i, [2, 3, 5, 7, 11, 13, 17, 19, 23][k]))
        });
        x[1] *= x[0];
        (left(runs, open, &x).1, x)
    };
    let mut all: Vec<(f64, [f64; 9])> = (1..=1500).map(place).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.into_iter().map(|a| a.1).collect()
}

/// A command that jumps gives the delay a valley of its own for every sample, and so does every sample in which the
/// target reaches a limit. So the way downhill is taken again from the best place along each value of the target and
/// along each pair of them with the delay.
fn search(runs: &[Run], open: bool, from: [f64; 9], used: &[usize]) -> (f64, [f64; 9]) {
    let mut best = downhill(runs, open, from, used);
    let every = first(&runs.iter().map(|r| r.every).collect::<Vec<_>>());
    let others: Vec<usize> = [RATE, CHANGE].into_iter().filter(|i| used.contains(i)).collect();
    for _ in 0..10 {
        let mut next = best;
        let mut look = |x: [f64; 9]| {
            let cost = left(runs, open, &x).1;
            if cost < next.0 {
                next = (cost, x);
            }
        };
        for k in -12..=12 {
            let mut x = best.1;
            x[2] = (best.1[2] + f64::from(k) * every / 4.0).max(1e-9);
            look(x);
            for &i in others.iter().filter(|_| k % 2 == 0) {
                for share in [0.9, 0.95, 0.98, 1.02, 1.05, 1.1] {
                    let mut x = x;
                    x[i] *= share;
                    look(x);
                }
            }
        }
        if next.0 >= best.0 * 0.999 {
            break;
        }
        best = downhill(runs, open, next.1, used);
    }
    best
}

/// What is left of each torque, and the root of the mean square.
fn left(runs: &[Run], open: bool, x: &[f64; 9]) -> (Vec<f64>, f64) {
    let joint = Reduced::from(*x, open);
    let all: Vec<f64> = runs.iter().flat_map(|r| joint.torques(r).zip(&r.torque).map(|(a, b)| a - b)).collect();
    let cost = (all.iter().map(|x| x * x).sum::<f64>() / all.len() as f64).sqrt();
    (all, cost)
}

/// Least squares of the torques over the logarithms of the values in use, by Levenberg and Marquardt with
/// differences for derivatives. Returns the root of the mean square.
fn downhill(runs: &[Run], open: bool, from: [f64; 9], used: &[usize]) -> (f64, [f64; 9]) {
    let moved = |x: &[f64; 9], i: usize, by: f64| {
        let mut out = *x;
        out[i] = (x[i] * by.exp()).clamp(1e-9, 1e9);
        out
    };
    let mut x = from;
    let (mut now, mut cost) = left(runs, open, &x);
    let mut damping = 1e-3;
    for _ in 0..60 {
        const H: f64 = 1e-4;
        let slopes: Vec<Vec<f64>> = used
            .iter()
            .map(|&i| {
                let (up, down) = (left(runs, open, &moved(&x, i, H)).0, left(runs, open, &moved(&x, i, -H)).0);
                up.iter().zip(&down).map(|(a, b)| (a - b) / (2.0 * H)).collect()
            })
            .collect();
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let n = used.len();
        let normal: Vec<Vec<f64>> = slopes.iter().map(|a| slopes.iter().map(|b| dot(a, b)).collect()).collect();
        let right: Vec<f64> = slopes.iter().map(|a| -dot(a, &now)).collect();
        let before = cost;
        let mut better = false;
        while damping < 1e8 {
            let mut m = normal.clone();
            let size = (0..n).map(|i| normal[i][i]).fold(0.0, f64::max);
            for (i, row) in m.iter_mut().enumerate() {
                row[i] += damping * row[i] + 1e-12 * size + f64::MIN_POSITIVE;
            }
            let step = solve(m, right.clone());
            let next = used.iter().zip(&step).fold(x, |x, (&i, &s)| moved(&x, i, s.clamp(-0.7, 0.7)));
            let seen = left(runs, open, &next);
            if seen.1 < before {
                x = next;
                (now, cost) = seen;
                better = true;
                damping = (damping * 0.1).max(1e-9);
                break;
            }
            damping *= 10.0;
        }
        if !better || cost > before * (1.0 - 1e-7) {
            break;
        }
    }
    (cost, x)
}

/// Of a positive matrix, so without changing rows.
fn solve(mut m: Vec<Vec<f64>>, mut right: Vec<f64>) -> Vec<f64> {
    for i in 0..right.len() {
        let row = m[i].clone();
        for k in 0..right.len() {
            if k != i {
                let part = m[k][i] / row[i];
                m[k].iter_mut().zip(&row).for_each(|(a, b)| *a -= part * b);
                right[k] -= part * right[i];
            }
        }
    }
    right.iter().enumerate().map(|(i, r)| r / m[i][i]).collect()
}

/// Warming and cooling from the temperatures: linear in both. Sums over a stretch, so that noise in single
/// samples does not count. 0 and 0 if nobody looked or nothing got warm.
fn heat(runs: &[Run]) -> (f64, f64) {
    let mut sums = [0.0; 5];
    for r in runs.iter().filter(|r| !r.warm.is_empty()) {
        let stretch = (r.warm.len() / 50).max(1);
        for start in (0..r.warm.len().saturating_sub(stretch)).step_by(stretch) {
            let part = start..start + stretch;
            let a: f64 = part.clone().map(|i| r.torque[i].powi(2) * (1.0 + COPPER * r.warm[i])).sum::<f64>() * r.every;
            let b: f64 = part.map(|i| -(r.warm[i] + r.warm[i + 1]) / 2.0).sum::<f64>() * r.every;
            let rise = r.warm[start + stretch] - r.warm[start];
            for (s, x) in sums.iter_mut().zip([a * a, a * b, b * b, a * rise, b * rise]) {
                *s += x;
            }
        }
    }
    let [aa, ab, bb, ar, br] = sums;
    let whole = aa * bb - ab * ab;
    if whole <= 1e-12 * aa * bb {
        return (if aa > 0.0 { (ar / aa).max(0.0) } else { 0.0 }, 0.0);
    }
    (((ar * bb - br * ab) / whole).max(0.0), ((br * aa - ar * ab) / whole).max(0.0))
}
