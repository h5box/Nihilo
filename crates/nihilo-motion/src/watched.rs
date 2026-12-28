//! A joint that is told angle, speed, torque and stiffness, without its circuit and firmware, and its numbers out of runs of the whole
//! thing. For watching how a machine moves: what comes out of it never says that something passes. `rt/nh_watched.h` says what each value means.

use crate::model::Motor;
use nihilo_ir::{Diag, Diags};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// C files for the simulator.
pub const WATCHED: &[(&str, &str)] = &[
    ("nh_watched.h", include_str!("../../nihilo-native/rt/nh_watched.h")),
    ("nh_watched.c", include_str!("../../nihilo-native/rt/nh_watched.c")),
];

/// `NH_ORDERS`.
const ORDERS: usize = 8;
/// 1/K, resistance of copper.
const COPPER: f64 = 0.00393;

/// `nh_order`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub position: f64,
    pub speed: f64,
    pub torque: f64,
    pub limit: f64,
    pub kp: f64,
    pub kd: f64,
}

/// `nh_watched`, and what the bodies have to know of the motor.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Watched {
    pub delay: f64,
    pub parts: f64,
    pub wakes: f64,
    pub shorted: f64,
    pub most: f64,
    pub able: f64,
    pub warm: f64,
    pub hot: f64,
    pub fast: f64,
    pub low: f64,
    pub drops: f64,
    pub patience: f64,
    pub damping: f64,
    pub rest: f64,
    pub idle: f64,
    pub ohms: f64,
    pub housing: f64,
    pub holds: f64,
    pub winding: f64,
    pub follows: f64,
    /// N m, dry, and N m s of the motor itself: [`Motor::friction`] and [`Motor::damping`].
    pub dry: f64,
    pub viscous: f64,
}

/// `nh_watched_state`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    late: [Order; ORDERS],
    next: usize,
    kept: usize,
    lost: u8,
    awake: f64,
    silent: f64,
    powerless: f64,
    pub torque: f64,
    pub amps: f64,
    pub body: f64,
    pub copper: f64,
}

impl State {
    /// Whether the joint does what it was compared in. Not before it is awake, not when its supply has been too low, for then its brake holds what hangs on
    /// it, and not while its winding is so warm that it gives less.
    pub fn believable(&self, j: &Watched, around: f64) -> bool {
        self.lost != 1 && self.awake >= j.wakes && around + self.body + self.copper <= j.warm
    }
}

/// What a run of the whole joint has to record, one sample every `every` seconds. All as seen at the joint.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub every: f64,
    /// What has come for the step that begins here.
    pub orders: Vec<Option<Order>>,
    pub angle: Vec<f64>,
    pub speed: Vec<f64>,
    /// N m that the gear did to what it moves, in the step that begins here.
    pub torque: Vec<f64>,
    pub volts: Vec<f64>,
    /// The means over the steps; empty if nobody has measured them.
    pub amps: Vec<f64>,
    /// C of the air.
    pub around: f64,
}

/// How far a joint is from the runs at their angles and speeds: root of the mean square, N m of the gear while it moves and A from
/// the supply over 10 ms. With each the same of the runs themselves, to compare with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Apart {
    pub torque: f64,
    pub of_torque: f64,
    pub amps: f64,
    pub of_amps: f64,
}

/// Between what the runs lay in which the joint is as near to the whole one as it promises, smallest and greatest. What a machine does outside of
/// that is not to be believed, nor what it does while [`State::believable`] says no: then the whole joint has to be played.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tried {
    pub volts: [f64; 2],
    /// rad/s and N m of the gear, to either side.
    pub speed: f64,
    pub torque: f64,
    /// C of the air.
    pub around: [f64; 2],
}

impl Tried {
    pub fn of(runs: &[Run]) -> Tried {
        let most = |f: fn(&Run) -> &Vec<f64>| runs.iter().flat_map(f).fold(0.0, |m: f64, x| m.max(x.abs()));
        let span = |x: &mut dyn Iterator<Item = f64>| x.fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], x| [a.min(x), b.max(x)]);
        Tried {
            volts: span(&mut runs.iter().flat_map(|r| r.volts.iter().copied())),
            speed: most(|r| &r.speed),
            torque: most(|r| &r.torque),
            around: span(&mut runs.iter().map(|r| r.around)),
        }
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

/// rad/s: slower than that what rubs may be anything up to its most.
const MOVES: f64 = 0.05;

impl Watched {
    fn asked(&self, o: &Order, angle: f64, speed: f64) -> f64 {
        let most = if o.limit < self.most { o.limit } else { self.most };
        let torque = within(o.kp * (o.position - angle) + o.kd * (o.speed - speed) + o.torque, -most, most);
        let far = if speed < 0.0 { -speed } else { speed };
        if torque * speed > 0.0 { torque * within((self.fast - far) * 10.0 / self.fast, 0.0, 1.0) } else { torque }
    }

    /// `nh_watched_step`, to the bit.
    #[allow(clippy::too_many_arguments)]
    pub fn step(&self, s: &mut State, order: Option<&Order>, angle: f64, speed: f64, volts: f64, around: f64, seconds: f64) -> f64 {
        if order.is_some() || s.kept > 0 {
            s.late[s.next] = order.copied().unwrap_or(s.late[(s.next + ORDERS - 1) % ORDERS]);
            s.next = (s.next + 1) % ORDERS;
            s.kept += usize::from(s.kept < ORDERS);
            s.silent = if order.is_some() { 0.0 } else { s.silent + seconds };
        }
        if s.kept > 0 && s.lost == 0 {
            s.lost = if volts < self.low { 1 } else { 2 * u8::from(s.silent > self.patience) };
        }

        let mut torque = 0.0;
        let works = s.awake >= self.wakes && s.lost != 1;
        if s.awake < self.parts || s.lost == 1 && s.powerless >= self.drops {
            torque = -self.shorted * speed;
        } else if works {
            if s.lost == 2 {
                torque = -self.damping * speed;
            } else {
                let late = within(self.delay / seconds, 0.0, (ORDERS - 2) as f64);
                let whole = late as usize;
                let [newer, older] = [whole, whole + 1].map(|i| s.late[(s.next + 2 * ORDERS - 1 - i.min(s.kept - 1)) % ORDERS]);
                let part = late - whole as f64;
                torque = (1.0 - part) * self.asked(&newer, angle, speed) + part * self.asked(&older, angle, speed);
            }
            let able = self.able * within((self.hot - (around + s.body + s.copper)) / (self.hot - self.warm), 0.0, 1.0);
            torque = within(torque, -able, able);
        }
        if s.kept > 0 {
            s.awake += seconds;
        }
        if s.lost == 1 {
            s.powerless += seconds;
        }
        s.torque = torque;

        let mut lost = self.ohms * torque * torque * (1.0 + COPPER * (around + s.body + s.copper - 25.0));
        let watts = if works { self.idle + lost + torque * speed } else { self.rest };
        s.amps = if volts > 0.0 { watts / volts } else { 0.0 };
        if !works {
            lost = -torque * speed;
        }
        s.copper = (s.copper + seconds / self.follows * lost * self.winding) / (1.0 + seconds / self.follows);
        s.body = (s.body + seconds / self.holds * lost) / (1.0 + seconds / (self.holds * self.housing));
        torque
    }

    /// C text: `const nh_watched <symbol>`.
    pub fn table(&self, symbol: &str) -> String {
        let mut out = format!("#include \"nh_watched.h\"\n\nconst nh_watched {symbol} = {{");
        let values = [
            ("delay", self.delay),
            ("parts", self.parts),
            ("wakes", self.wakes),
            ("shorted", self.shorted),
            ("most", self.most),
            ("able", self.able),
            ("warm", self.warm),
            ("hot", self.hot),
            ("fast", self.fast),
            ("low", self.low),
            ("drops", self.drops),
            ("patience", self.patience),
            ("damping", self.damping),
            ("rest", self.rest),
            ("idle", self.idle),
            ("ohms", self.ohms),
            ("housing", self.housing),
            ("holds", self.holds),
            ("winding", self.winding),
            ("follows", self.follows),
        ];
        for (i, (name, x)) in values.iter().enumerate() {
            let _ = write!(out, "{}.{name} = {x:e}", if i > 0 { ", " } else { "" });
        }
        out + "};\n"
    }

    /// Torque of the gear and amperes at the angles and speeds of a run. The bodies would find the same with the mass that the joint moves; here
    /// the run says how fast the rotor got faster.
    fn follow(&self, m: &Motor, run: &Run) -> Vec<(f64, f64)> {
        let mut s = State::default();
        let rotor = m.rotor * m.ratio * m.ratio;
        let at = |i: usize| {
            let (speed, next) = (run.speed[i], run.speed[(i + 1).min(run.speed.len() - 1)]);
            let mean = (speed + next) / 2.0;
            let torque = self.step(&mut s, run.orders[i].as_ref(), run.angle[i], speed, run.volts[i], run.around, run.every);
            let way = if mean < 0.0 { -1.0 } else { 1.0 };
            let given = torque - self.dry * way - self.viscous * mean - rotor * (next - speed) / run.every;
            let passed = if given * way > 0.0 { given * m.efficiency } else { given / m.efficiency_back.max(0.05) };
            (passed, s.amps)
        };
        (0..run.angle.len()).map(at).collect()
    }

    pub fn apart(&self, m: &Motor, runs: &[Run]) -> Apart {
        let (mut torque, mut amps) = ([0.0; 3], [0.0; 3]);
        let count = |sums: &mut [f64; 3], ours: f64, theirs: f64| {
            *sums = [sums[0] + (ours - theirs) * (ours - theirs), sums[1] + theirs * theirs, sums[2] + 1.0];
        };
        for run in runs {
            let ours = self.follow(m, run);
            for (i, (o, theirs)) in ours.iter().zip(&run.torque).enumerate().take(ours.len() - 1) {
                // While it turns round within the step the friction acts to both sides.
                if run.speed[i].abs().min(run.speed[i + 1].abs()) > MOVES && run.speed[i] * run.speed[i + 1] > 0.0 {
                    count(&mut torque, o.0, *theirs);
                }
            }
            let n = ((0.01 / run.every).round() as usize).max(1);
            for (o, t) in ours.chunks_exact(n).zip(run.amps.chunks_exact(n)) {
                count(&mut amps, o.iter().map(|x| x.1).sum::<f64>() / n as f64, t.iter().sum::<f64>() / n as f64);
            }
        }
        let root = |sum: f64, count: f64| if count > 0.0 { (sum / count).sqrt() } else { 0.0 };
        Apart {
            torque: root(torque[0], torque[2]),
            of_torque: root(torque[1], torque[2]),
            amps: root(amps[0], amps[2]),
            of_amps: root(amps[1], amps[2]),
        }
    }

    /// The numbers that stand in no document, beginning with those of `self`: the delay, the times until it wakes up and until its brake is back, that brake, what rubs
    /// in it, the voltage at which it gives up and what it takes from the supply. All others stay as they are.
    pub fn fitted(&self, m: &Motor, runs: &[Run]) -> (Option<Watched>, Diags) {
        let mut said = Diags::default();
        let whole = |r: &Run| {
            let n = r.angle.len();
            let numbers = [&r.angle, &r.speed, &r.torque, &r.volts];
            n > 10
                && r.every > 0.0
                && r.orders.len() == n
                && numbers.iter().all(|v| v.len() == n && v.iter().all(|x| x.is_finite()))
                && (r.amps.is_empty() || r.amps.len() == n && r.amps.iter().all(|x| x.is_finite()))
        };
        if runs.is_empty() || !runs.iter().all(whole) {
            let text = "no joint can be fitted: a run is empty or not complete";
            said.push(Diag::error("B006", text).help("record orders, angle, speed, torque and voltage at the same moments"));
            return (None, said);
        }
        let mut best = *self;
        // What acts on the torque, then what acts on the current alone.
        let torque: [fn(&mut Watched) -> &mut f64; 8] = [
            |j| &mut j.delay,
            |j| &mut j.parts,
            |j| &mut j.wakes,
            |j| &mut j.shorted,
            |j| &mut j.dry,
            |j| &mut j.viscous,
            |j| &mut j.low,
            |j| &mut j.drops,
        ];
        let amps: [fn(&mut Watched) -> &mut f64; 3] = [|j| &mut j.rest, |j| &mut j.idle, |j| &mut j.ohms];
        // A way by small steps does not find both moments of its start: the brake may go on as long as nothing pushes.
        let moments = (0..=50).flat_map(|w| (0..=w).map(move |p| (0.002 * f64::from(p), 0.002 * f64::from(w))));
        let starts = moments.map(|(parts, wakes)| Watched { parts, wakes, ..best });
        let costs = starts.map(|j| (j.apart(m, runs).torque, j)).min_by(|a, b| a.0.total_cmp(&b.0));
        best = costs.map_or(best, |c| c.1);
        // Nor what happens when it gives up: a brake that comes late looks like one that comes at less volts, or like a weak one.
        let [least, most] = Tried::of(runs).volts;
        let first = best;
        let falls = (0..=160).flat_map(|v| (0..=8).flat_map(move |d| [0.5, 1.0, 2.0, 4.0].map(move |b| (v, d, b))));
        let starts = falls.map(|(v, d, b)| Watched {
            low: least + (most - least) * f64::from(v) / 160.0,
            drops: 0.004 * f64::from(d),
            shorted: first.shorted * b,
            ..first
        });
        let costs = std::iter::once(first).chain(starts).map(|j| (j.apart(m, runs).torque, j)).min_by(|a, b| a.0.total_cmp(&b.0));
        best = costs.map_or(best, |c| c.1);
        search(&mut best, &torque, |j| j.apart(m, runs).torque);
        if runs.iter().any(|r| !r.amps.is_empty()) {
            search(&mut best, &amps, |j| j.apart(m, runs).amps);
        } else {
            said.push(Diag::warning("B006", "nobody has measured what the supply gives, so the joint takes what was assumed"));
        }
        // What the runs do not need is none.
        for value in torque.iter().chain(&amps) {
            let x = value(&mut best);
            if *x < 1e-9 {
                *x = 0.0;
            }
        }
        (Some(best), said)
    }
}

/// The way of Hooke and Jeeves: one value after the other goes up or down, then all of them once more as far as this round has brought them, and
/// where nothing helps the steps get smaller. Orders that begin in the middle of a step make corners, on which a way by slopes stops.
fn search(best: &mut Watched, values: &[fn(&mut Watched) -> &mut f64], cost: impl Fn(&Watched) -> f64) {
    let sizes: Vec<f64> = values.iter().map(|value| 0.1 * *value(best)).collect();
    let round = |from: &Watched, share: f64| {
        let (mut at, mut least) = (*from, cost(from));
        for (value, size) in values.iter().zip(&sizes) {
            for way in [share, -share] {
                let mut next = at;
                let x = value(&mut next);
                *x = (*x + way * x.max(*size)).max(0.0);
                let c = cost(&next);
                if c < least {
                    (at, least) = (next, c);
                    break;
                }
            }
        }
        (at, least)
    };
    let mut least = cost(best);
    let mut share = 0.3;
    while share > 1e-3 {
        let (mut at, mut c) = round(best, share);
        if c >= least {
            share /= 2.0;
            continue;
        }
        while c < least {
            let mut further = at;
            for value in values {
                let mut before = *best;
                let gone = *value(&mut at) - *value(&mut before);
                let x = value(&mut further);
                *x = (*x + gone).max(0.0);
            }
            (*best, least) = (at, c);
            (at, c) = round(&further, share);
        }
    }
}
