//! What a machine is like, from a record of what its joints were told and where they went. The links weigh what the
//! description says; stiffness, damping, friction, rotor, delay and the limits of the target are found, each with
//! how sure it is.
//!
//! The whole machine is played again and again with other values until its angles are those of the record
//! (least squares, Levenberg and Marquardt). That needs no speeds and no accelerations, which nobody measures.

use crate::model::*;
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Diag, Diags};
use serde::{Deserialize, Serialize};

/// C files that play a record, beside [`ENGINE`] and [`crate::reduced::REDUCED`]; the machine is `machine`.
pub const REPLAY: (&str, &str) = ("replay.c", include_str!("../c/replay.c"));

/// Steps of a replay, s: of the search, and of the last corrections.
const STEP: f64 = 1e-3;
const FINE: f64 = 1e-4;
/// Late commands that the replay can keep, in steps: `NH_LATE` less 2.
const LATE: f64 = 126.0;
const LATEST: f64 = LATE * STEP;

/// What was seen. Angles in rad; for slides read m.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// Names of the joints, in the order of the columns.
    pub joints: Vec<String>,
    /// Seconds, rising.
    pub time: Vec<f64>,
    /// For each moment and each joint: where it was told to go from then on, and where it was.
    pub command: Vec<Vec<f64>>,
    pub angle: Vec<Vec<f64>>,
    /// Volts at the motor of a joint, and amperes through it, moment by moment; for joints where both were measured.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub motor: Vec<Option<Vec<[f64; 2]>>>,
}

/// A value, and the root of its variance as the scatter of the record suggests it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Known {
    pub value: f64,
    pub sigma: f64,
}

/// A joint as the record shows it. All values as seen at the joint, SI.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    pub joint: String,
    /// N m per rad between command and angle.
    pub kp: Known,
    /// N m s: of the bearings and of the motor with its loop, which nobody can tell apart.
    pub damping: Known,
    /// N m, dry.
    pub friction: Known,
    /// kg m2 of what turns with the motor.
    pub rotor: Known,
    /// s
    pub delay: Known,
    /// rad/s and rad/s2 that the target of the loop keeps to; `None` if the record shows no such limit.
    pub rate: Option<Known>,
    pub change: Option<Known>,
    /// N m at rest: the angle asks for no more, as when the whole supply is at the motor. What the damping takes comes off
    /// it. `None` if the record shows no such limit.
    pub most: Option<Known>,
    /// Share of what the gear passes on that it loses from the motor to the joint, and
    /// taken to be the same on the way back. `None` if the record shows none.
    pub loss: Option<Known>,
    /// Of the winding, and V per rad/s of the joint, which is N m per ampere too; from volts and amperes.
    pub ohms: Option<Known>,
    pub constant: Option<Known>,
    /// rad, root of the mean square between record and replay.
    pub apart: f64,
}

/// Values of each joint in the order of `replay.c`.
const VALUES: usize = 9;
const KP: usize = 0;
const DAMPING: usize = 1;
const FRICTION: usize = 2;
const ROTOR: usize = 3;
const DELAY: usize = 4;
/// 1 / rate, 1 / change and 1 / most: 0 is no limit. The last is the share that the gear loses.
const SLOW: usize = 5;
const LAZY: usize = 6;
const WEAK: usize = 7;
const LOSS: usize = 8;
/// What a joint may do without.
const EXTRA: [usize; 4] = [SLOW, LAZY, WEAK, LOSS];
/// More than this no gear loses that anybody would use.
const WORST: f64 = 0.9;
const NAMES: [&str; VALUES] = [
    "the stiffness",
    "the damping",
    "the friction",
    "the rotor",
    "the delay",
    "the rate",
    "the acceleration",
    "the greatest torque",
    "the loss of the gear",
];

/// No value is so many times what is usual. What is usual comes from the mass of the links, and a motor behind a jaw that weighs
/// nothing is easily a thousand times that.
const FAR: f64 = 1e6;

/// Plays a question for `replay.c`; `None` if the program failed.
pub type Player<'a> = dyn Fn(&[u8]) -> Option<Vec<u8>> + Sync + 'a;

impl Record {
    /// A table with a first line of names: `time` in seconds, and for each joint `<joint>.command` and `<joint>.angle` in
    /// radians (metres), or `<joint>.command_deg` and `<joint>.angle_deg`. `<joint>.volts` and `<joint>.amps` of its motor may stand beside
    /// them, both or none. Other columns are passed over.
    pub fn from_csv(file: &str, text: &str) -> Result<Record, Diags> {
        let wrong = |line: usize, what: String| Diag::error("B007", format!("{file}:{line}: {what}"));
        let help = "a record begins with a line such as `time,elbow.command_deg,elbow.angle_deg`";
        let mut lines = text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty());
        let Some((_, head)) = lines.next() else { return Err(wrong(1, "the record is empty".into()).help(help).into()) };
        let heads: Vec<&str> = head.trim_start_matches('\u{feff}').split(',').map(|h| h.trim().trim_matches('"')).collect();
        let find = |name: &str| heads.iter().position(|h| *h == name);
        let column = |joint: &str, what: &str| {
            find(&format!("{joint}.{what}"))
                .map(|i| (i, 1.0))
                .or_else(|| find(&format!("{joint}.{what}_deg")).map(|i| (i, std::f64::consts::PI / 180.0)))
        };
        let Some(time) = find("time") else { return Err(wrong(1, "there is no column `time`".into()).help(help).into()) };
        let mut out = Record::default();
        let mut columns = Vec::new();
        let mut motors: Vec<Option<[(usize, f64); 2]>> = Vec::new();
        for h in &heads {
            let Some(joint) = h.strip_suffix(".angle").or_else(|| h.strip_suffix(".angle_deg")) else { continue };
            match (find(&format!("{joint}.volts")), find(&format!("{joint}.amps"))) {
                (Some(v), Some(a)) => motors.push(Some([(v, 1.0), (a, 1.0)])),
                (None, None) => motors.push(None),
                (v, _) => {
                    let (has, not) = if v.is_some() { ("volts", "amps") } else { ("amps", "volts") };
                    let what = format!("`{joint}` has {has} but no column `{joint}.{not}`");
                    return Err(wrong(1, what).help("give both, or leave out both").into());
                }
            }
            match (column(joint, "command"), column(joint, "angle")) {
                (Some(c), Some(a)) if !out.joints.iter().any(|j| j == joint) => {
                    out.joints.push(joint.into());
                    columns.push((c, a));
                }
                (None, _) => {
                    let what = format!("`{joint}` has angles but no column `{joint}.command`");
                    return Err(wrong(1, what).help("record where the joint was told to go, too").into());
                }
                _ => return Err(wrong(1, format!("`{joint}` has its angles twice")).help("give each joint one column of angles").into()),
            }
        }
        if columns.is_empty() {
            return Err(wrong(1, "no joint has a column of angles".into()).help(help).into());
        }
        out.motor = motors.iter().map(|m| m.map(|_| Vec::new())).collect();
        for (i, line) in lines {
            let cells: Vec<&str> = line.split(',').map(|c| c.trim().trim_matches('"')).collect();
            let number = |(k, unit): (usize, f64)| {
                let cell = cells.get(k).copied().unwrap_or("");
                let x = cell.parse::<f64>().ok().filter(|x| x.is_finite()).map(|x| x * unit);
                x.ok_or_else(|| {
                    wrong(i + 1, format!("`{cell}` in the column `{}` is not a number", heads[k])).help("leave out lines without values")
                })
            };
            let t = number((time, 1.0))?;
            if out.time.last().is_some_and(|last| t <= *last) {
                return Err(wrong(i + 1, format!("the time {t} s does not come after the one before"))
                    .help("sort the lines by time")
                    .into());
            }
            out.time.push(t);
            out.command.push(columns.iter().map(|c| number(c.0)).collect::<Result<_, _>>()?);
            out.angle.push(columns.iter().map(|c| number(c.1)).collect::<Result<_, _>>()?);
            for (all, m) in out.motor.iter_mut().zip(&motors) {
                if let (Some(all), Some([volts, amps])) = (all, m) {
                    all.push([number(*volts)?, number(*amps)?]);
                }
            }
        }
        Ok(out)
    }
}

/// Resistance and constant of a motor. Over any stretch of time the volts add up to R times the charge and k times
/// the way: no speed is needed, which a record only has with much noise.
fn winding(time: &[f64], motor: &[[f64; 2]], angle: impl Fn(usize) -> f64) -> Option<(Known, Known)> {
    // Long against the step of an encoder and the time constant of a winding, short against a move.
    const STRETCH: f64 = 0.1;
    let mut rows: Vec<[f64; 3]> = Vec::new();
    let (mut from, mut sums) = (0, [0.0; 2]);
    for i in 1..time.len() {
        let h = time[i] - time[i - 1];
        (0..2).for_each(|k| sums[k] += 0.5 * h * (motor[i][k] + motor[i - 1][k]));
        if time[i] - time[from] >= STRETCH {
            rows.push([sums[1], angle(i) - angle(from), sums[0]]);
            (from, sums) = (i, [0.0; 2]);
        }
    }
    let sum = |f: &dyn Fn(&[f64; 3]) -> f64| rows.iter().map(f).sum::<f64>();
    let (aa, ab, bb) = (sum(&|r| r[0] * r[0]), sum(&|r| r[0] * r[1]), sum(&|r| r[1] * r[1]));
    let (ay, by) = (sum(&|r| r[0] * r[2]), sum(&|r| r[1] * r[2]));
    let det = aa * bb - ab * ab;
    // Current and speed always in the same proportion say nothing about either.
    if rows.len() < 10 || det <= 1e-6 * aa * bb {
        return None;
    }
    let (r, k) = ((ay * bb - by * ab) / det, (by * aa - ay * ab) / det);
    // Neighbours err against each other: the angle between them is the end of one and the start of the other.
    let part = |f: &dyn Fn(&[f64; 3]) -> f64| {
        let each: Vec<f64> = rows.iter().map(|x| f(x) * (x[2] - r * x[0] - k * x[1])).collect();
        each.chunks(5).map(|c| c.iter().sum::<f64>().powi_(2)).sum::<f64>().sqrt() / det
    };
    let known = |value: f64, sigma: f64| Known { value, sigma };
    Some((known(r, part(&|x| bb * x[0] - ab * x[1])), known(k, part(&|x| aa * x[1] - ab * x[0]))))
}

/// One set of values: `VALUES` for each joint.
type Set = Vec<f64>;

/// What a value may be, given how large it usually is.
fn within(i: usize, x: f64, usual: f64) -> f64 {
    let most = match i % VALUES {
        DELAY => LATEST,
        LOSS => WORST,
        _ => FAR * usual,
    };
    x.clamp(0.0, most)
}

struct Search<'a> {
    record: &'a Record,
    links: Vec<usize>,
    /// How large each value usually is: for steps, and for what is as good as 0.
    scale: Set,
    play: &'a Player<'a>,
    /// Step of the replay, s.
    step: f64,
}

/// The angles of a set less those of the record, joint by joint within each moment.
type Rest = Vec<f64>;

impl Search<'_> {
    fn joints(&self) -> usize {
        self.links.len()
    }

    /// `None` if the program failed or a machine flew away.
    fn rests(&self, sets: &[Set]) -> Option<Vec<Rest>> {
        let r = self.record;
        let shares = std::thread::available_parallelism().map_or(1, |n| n.get()).min(sets.len()).max(1);
        let ask = |sets: &[Set]| {
            let mut q = vec![self.joints() as f64, r.time.len() as f64, sets.len() as f64, self.step];
            q.extend(self.links.iter().map(|l| *l as f64));
            q.extend(&r.time);
            q.extend(r.command.iter().flatten());
            q.extend(&r.angle[0]);
            q.extend(sets.iter().flatten());
            let said = (self.play)(&q.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())?;
            let all: Vec<f64> = said.as_chunks().0.iter().map(|c| f64::from_le_bytes(*c)).collect();
            let size = self.joints() * r.time.len();
            (all.len() == size * sets.len()).then(|| {
                let less = |one: &[f64]| one.iter().zip(r.angle.iter().flatten()).map(|(a, b)| a - b).collect();
                all.chunks(size).map(less).collect::<Vec<Rest>>()
            })
        };
        let parts: Vec<&[Set]> = sets.chunks(sets.len().div_ceil(shares).max(1)).collect();
        let done: Vec<_> = std::thread::scope(|s| {
            let running: Vec<_> = parts.iter().map(|p| s.spawn(|| ask(p))).collect();
            running.into_iter().map(|t| t.join().ok().flatten()).collect()
        });
        done.into_iter().collect::<Option<Vec<_>>>().map(|all| all.concat())
    }

    /// Mean square of each joint.
    fn costs(&self, rest: &Rest) -> Vec<f64> {
        let n = self.joints();
        let one = |j: usize| rest.iter().skip(j).step_by(n).map(|x| x * x).sum::<f64>() / self.record.time.len() as f64;
        (0..n).map(one).map(|c| if c.is_finite() { c } else { f64::MAX }).collect()
    }

    /// Each joint takes the values that suit it best, while all others take theirs of the same choice. `change` makes the
    /// values of one joint out of those it has. The joints hardly disturb each other, so a few rounds are enough.
    fn choose(&self, mut from: Set, choices: usize, change: impl Fn(usize, usize, &mut [f64])) -> Option<Set> {
        let mut last = vec![f64::MAX; self.joints()];
        for round in 0..3 {
            // Others stand still after the first round, or go through the same choices.
            let sets: Vec<Set> = (0..choices)
                .map(|c| {
                    let mut set = from.clone();
                    set.chunks_mut(VALUES).enumerate().for_each(|(j, v)| change(c, j, v));
                    set
                })
                .collect();
            let costs: Vec<Vec<f64>> = self.rests(&sets)?.iter().map(|r| self.costs(r)).collect();
            let mut better = false;
            for j in 0..self.joints() {
                let best = (0..choices).min_by(|&a, &b| costs[a][j].total_cmp(&costs[b][j]))?;
                if round == 0 || costs[best][j] < 0.98 * last[j] {
                    from[j * VALUES..][..VALUES].copy_from_slice(&sets[best][j * VALUES..][..VALUES]);
                    last[j] = costs[best][j];
                    better = true;
                }
            }
            if !better {
                break;
            }
        }
        Some(from)
    }

    /// Slopes of the rest over the values in use, each value in units of its scale. `alone`: as if no joint moved
    /// another, which takes a few replays for all joints together.
    fn slopes(&self, x: &Set, used: &[usize], alone: bool) -> Option<Vec<Rest>> {
        const H: f64 = 2e-3;
        let n = self.joints();
        let side = |i: usize, side: f64| (x[i] + side * H * x[i].max(0.05 * self.scale[i])).max(0.0);
        // What changes in the same pair of replays.
        let groups: Vec<Vec<usize>> = if alone {
            (0..VALUES).map(|v| used.iter().copied().filter(|i| i % VALUES == v).collect::<Vec<_>>()).filter(|g| !g.is_empty()).collect()
        } else {
            used.iter().map(|&i| vec![i]).collect()
        };
        let changed = |group: &Vec<usize>, s: f64| {
            let mut set = x.clone();
            group.iter().for_each(|&i| set[i] = side(i, s));
            set
        };
        let sets: Vec<Set> = groups.iter().flat_map(|g| [changed(g, -1.0), changed(g, 1.0)]).collect();
        let rests = self.rests(&sets)?;
        let slope = |&i: &usize| {
            let k = groups.iter().position(|g| g.contains(&i))?;
            let way = (side(i, 1.0) - side(i, -1.0)) / self.scale[i];
            let of = |(at, (b, a)): (usize, (&f64, &f64))| if alone && at % n != i / VALUES { 0.0 } else { (b - a) / way };
            Some(rests[2 * k + 1].iter().zip(&rests[2 * k]).enumerate().map(of).collect())
        };
        used.iter().map(slope).collect()
    }

    /// Values that would be a step down the slopes, held back by `damping`.
    fn step(&self, x: &Set, used: &[usize], normal: &[Vec<f64>], right: &[f64], damping: f64) -> Set {
        // A value that is 0 and wants to go below stays there.
        let free: Vec<usize> = (0..used.len()).filter(|&k| x[used[k]] > 0.0 || right[k] > 0.0).collect();
        let cell = |a: usize, b: usize| normal[a][b] * if a == b { 1.0 + damping } else { 1.0 } + if a == b { 1e-300 } else { 0.0 };
        let m: Vec<Vec<f64>> = free.iter().map(|&a| free.iter().map(|&b| cell(a, b)).collect()).collect();
        let step = solve(m, free.iter().map(|&a| right[a]).collect());
        let mut next = x.clone();
        for (&k, s) in free.iter().zip(step) {
            let (i, most) = (used[k], 0.7 * x[used[k]].max(0.3 * self.scale[used[k]]));
            let to = x[i] + (s * self.scale[i]).clamp(-most, most);
            next[i] = within(i, to, self.scale[i]);
        }
        next
    }

    /// Every joint by itself: what one of them needs does not hold up the others. Ends when a round brings none of them more
    /// than the share `enough`.
    fn each_downhill(&self, mut x: Set, used: &[usize], enough: f64) -> Option<Set> {
        const MORE: [f64; 4] = [0.1, 1.0, 10.0, 100.0];
        let n = self.joints();
        let own: Vec<Vec<usize>> = (0..n).map(|j| used.iter().copied().filter(|i| i / VALUES == j).collect()).collect();
        let mut damping = vec![1e-3; n];
        let mut now = self.rests(std::slice::from_ref(&x))?.remove(0);
        for _ in 0..40 {
            let slopes = self.slopes(&x, used, true)?;
            let (normal, right) = equations(&slopes, &now);
            let at = |j: usize| (0..used.len()).filter(|&k| used[k] / VALUES == j).collect::<Vec<_>>();
            let blocks: Vec<(Vec<Vec<f64>>, Vec<f64>)> = (0..n)
                .map(at)
                .map(|at| {
                    (at.iter().map(|&a| at.iter().map(|&b| normal[a][b]).collect()).collect(), at.iter().map(|&a| right[a]).collect())
                })
                .collect();
            let before = self.costs(&now);
            let mut open: Vec<usize> = (0..n).collect();
            let mut next = x.clone();
            // Several steps at once: the replay runs side by side anyway.
            while !open.is_empty() {
                let mut tries = vec![x.clone(); MORE.len()];
                for (set, more) in tries.iter_mut().zip(MORE) {
                    for &j in &open {
                        let to = self.step(&x, &own[j], &blocks[j].0, &blocks[j].1, damping[j] * more);
                        set[j * VALUES..][..VALUES].copy_from_slice(&to[j * VALUES..][..VALUES]);
                    }
                }
                let costs: Vec<Vec<f64>> = self.rests(&tries)?.iter().map(|r| self.costs(r)).collect();
                open.retain(|&j| {
                    let k = (0..MORE.len()).min_by(|&a, &b| costs[a][j].total_cmp(&costs[b][j])).unwrap_or(0);
                    if costs[k][j] < before[j] {
                        damping[j] = (damping[j] * MORE[k]).max(1e-9);
                        next[j * VALUES..][..VALUES].copy_from_slice(&tries[k][j * VALUES..][..VALUES]);
                        return false;
                    }
                    damping[j] *= 1e4;
                    damping[j] < 1e7
                });
            }
            damping.iter_mut().for_each(|d| *d = d.min(1e6));
            let after = self.rests(std::slice::from_ref(&next))?.remove(0);
            let costs = self.costs(&after);
            // Together they may be worse than one by one.
            if costs.iter().sum::<f64>() >= before.iter().sum() {
                break;
            }
            (x, now) = (next, after);
            if costs.iter().zip(&before).all(|(a, b)| *a > b * (1.0 - enough)) {
                break;
            }
        }
        Some(x)
    }

    /// All joints together, with what each does to the others. That costs six times as much for an arm, and begins where
    /// little is left to do.
    fn downhill(&self, mut x: Set, used: &[usize]) -> Option<Set> {
        let sum = |r: &Rest| r.iter().map(|x| x * x).sum::<f64>();
        let mut now = self.rests(std::slice::from_ref(&x))?.remove(0);
        let mut damping = 1e-3;
        for _ in 0..4 {
            let slopes = self.slopes(&x, used, false)?;
            let (normal, right) = equations(&slopes, &now);
            let before = sum(&now);
            let mut better = false;
            while damping < 1e7 {
                let tries: Vec<(f64, Set)> =
                    [0.1, 1.0, 10.0, 100.0].map(|more| (damping * more, self.step(&x, used, &normal, &right, damping * more))).into();
                let rests = self.rests(&tries.iter().map(|t| t.1.clone()).collect::<Vec<_>>())?;
                let best = (0..tries.len()).filter(|&k| sum(&rests[k]) < before).min_by(|&a, &b| sum(&rests[a]).total_cmp(&sum(&rests[b])));
                if let Some(k) = best {
                    (damping, x) = (tries[k].0.max(1e-9), tries[k].1.clone());
                    now = rests[k].clone();
                    better = true;
                    break;
                }
                damping *= 1e4;
            }
            if !better || sum(&now) > before * (1.0 - 1e-6) {
                break;
            }
        }
        Some(x)
    }

    /// Slopes along directions of their own. Stiffness, damping, friction and rotor of a joint that carries nothing change
    /// hardly anything if all grow together: that is a small difference of large slopes, and lost among
    /// their errors. So each direction is one that the others leave open, and is tried as a whole.
    fn basis(&self, x: &Set, used: &[usize]) -> Option<Basis> {
        // What is 0 cannot go both ways and stays. A direction holds those before it, so the smallest come last: they
        // leave room for small steps only.
        let share = |i: usize| x[i] / self.scale[i];
        let mut used: Vec<usize> = used.iter().copied().filter(|&i| share(i) > 1e-4).collect();
        used.sort_by(|&a, &b| share(b).total_cmp(&share(a)));
        let (normal, _) = equations(&self.slopes(x, &used, false)?, &Rest::new());
        let ways = open(normal);
        // About half a milliradian everywhere, if the slopes are right, but no value by more than a twentieth.
        let strong = 5e-4 * ((self.record.time.len() * self.joints()) as f64).sqrt();
        let far = |way: &Vec<f64>| {
            let most = way.iter().zip(&used).map(|(w, &i)| (w * self.scale[i] / x[i]).abs()).fold(0.0, f64::max);
            strong.min(0.05 / most)
        };
        let moved = |way: &Vec<f64>, by: f64| {
            let mut set = x.clone();
            way.iter().zip(&used).for_each(|(w, &i)| set[i] += by * w * self.scale[i]);
            set
        };
        let sets: Vec<Set> = ways.iter().flat_map(|w| [moved(w, -far(w)), moved(w, far(w))]).collect();
        let rests = self.rests(&sets)?;
        let slope =
            |(k, w): (usize, &Vec<f64>)| rests[2 * k + 1].iter().zip(&rests[2 * k]).map(|(b, a)| (b - a) / (2.0 * far(w))).collect();
        Some(Basis { slopes: ways.iter().enumerate().map(slope).collect(), used, ways })
    }

    /// The same with a finer step, whose error is that of the first one no more. Every joint by itself goes there first: a delay of
    /// one coarse step may have made up for its error, and is also tried as inertia. The slopes of all together hardly depend on the step and are at first taken with
    /// the coarse one, only the rest with the fine one.
    fn refine(&mut self, mut x: Set, used: &[usize]) -> Option<Set> {
        let longest = x.iter().skip(DELAY).step_by(VALUES).fold(0f64, |a, b| a.max(*b));
        let fine = (longest / LATE).max(FINE);
        self.step = fine;
        let mut heavy = x.clone();
        for v in heavy.chunks_mut(VALUES) {
            (v[DELAY], v[ROTOR]) = (0.0, v[ROTOR] + v[DELAY] * v[DAMPING]);
        }
        let starts = [self.each_downhill(x, used, 1e-4)?, self.each_downhill(heavy, used, 1e-4)?];
        let pick = |c: usize, j: usize, v: &mut [f64]| v.copy_from_slice(&starts[c][j * VALUES..][..VALUES]);
        x = self.choose(starts[0].clone(), starts.len(), pick)?;
        let sum = |r: &Rest| r.iter().map(|x| x * x).sum::<f64>();
        for of_slopes in [STEP, STEP, fine] {
            self.step = of_slopes;
            let basis = self.basis(&x, used)?;
            self.step = fine;
            for _ in 0..3 {
                let rest = self.rests(std::slice::from_ref(&x))?.remove(0);
                let (normal, right) = equations(&basis.slopes, &rest);
                let step = solve(firm(normal), right);
                let changed = |k: usize| self.scale[basis.used[k]] * basis.ways.iter().zip(&step).map(|(w, s)| w[k] * s).sum::<f64>();
                // Where the record hardly shows anything a step may lead far astray. That holds back this joint, not the others.
                let share = |k: usize| (changed(k) / x[basis.used[k]].max(0.1 * self.scale[basis.used[k]])).abs();
                let mut most = vec![0f64; self.joints()];
                (0..basis.used.len()).for_each(|k| most[basis.used[k] / VALUES] = most[basis.used[k] / VALUES].max(share(k)));
                let tries: Vec<Set> = [1.0, 0.5, 0.2, 0.05]
                    .map(|part| {
                        let mut next = x.clone();
                        for (k, &i) in basis.used.iter().enumerate() {
                            next[i] = within(i, x[i] + part * (0.5 / most[i / VALUES]).min(1.0) * changed(k), self.scale[i]);
                        }
                        next
                    })
                    .into();
                let sums: Vec<f64> = self.rests(&tries)?.iter().map(sum).collect();
                let best = (0..tries.len()).min_by(|&a, &b| sums[a].total_cmp(&sums[b]))?;
                if sums[best] >= sum(&rest) * (1.0 - 1e-7) {
                    break;
                }
                x.clone_from(&tries[best]);
            }
        }
        Some(x)
    }

    /// Root of the variance of each value in use. Neighbouring samples err alike, so what counts as one error is a
    /// stretch of the record, not a sample.
    fn sigmas(&self, x: &Set, used: &[usize]) -> Option<Vec<f64>> {
        let rest = self.rests(std::slice::from_ref(x))?.remove(0);
        let basis = self.basis(x, used)?;
        let spread = self.spread(&basis.slopes, &rest);
        let n = basis.used.len();
        // Those that stay at 0: alone, beside none that moves.
        let alone = self.slopes(x, used, true)?;
        let one = |(k, i): (usize, &usize)| {
            let v = match basis.used.iter().position(|u| u == i) {
                Some(at) => (0..n).map(|a| (0..n).map(|b| basis.ways[a][at] * spread[a][b] * basis.ways[b][at]).sum::<f64>()).sum(),
                None => self.spread(&alone[k..=k], &rest)[0][0],
            };
            f64::max(v, 0.0).sqrt() * self.scale[*i]
        };
        Some(used.iter().enumerate().map(one).collect())
    }

    /// Covariance of the values that these slopes belong to, from what each stretch of the record moves them by: how far they
    /// go when it is left out. That counts in full what only one stretch shows.
    fn spread(&self, slopes: &[Rest], rest: &Rest) -> Vec<Vec<f64>> {
        let (normal, _) = equations(slopes, rest);
        let n = slopes.len();
        let stretches = 40.min(self.record.time.len() / 10);
        let stretch = self.record.time.len().div_ceil(stretches) * self.joints();
        let mut each = Vec::new();
        for from in (0..rest.len()).step_by(stretch) {
            let to = (from + stretch).min(rest.len());
            // Each joint has errors of its own.
            for j in 0..self.joints() {
                let part = |s: &Rest| (from + j..to).step_by(self.joints()).map(|i| s[i]).collect::<Vec<f64>>();
                let (own, right) = equations(&slopes.iter().map(part).collect::<Vec<_>>(), &part(rest));
                let others = normal.iter().zip(&own).map(|(all, own)| all.iter().zip(own).map(|(a, b)| a - b).collect()).collect();
                each.push(solve(firm(others), right));
            }
        }
        let less = (stretches as f64 - 1.0) / stretches as f64;
        (0..n).map(|a| (0..n).map(|b| less * each.iter().map(|e| e[a] * e[b]).sum::<f64>()).collect()).collect()
    }
}

/// Values that change together, see [`Search::basis`].
struct Basis {
    used: Vec<usize>,
    /// For each direction how far each value goes, in units of its scale.
    ways: Vec<Vec<f64>>,
    slopes: Vec<Rest>,
}

/// So that a value without any effect does not divide by 0.
fn firm(mut normal: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    (0..normal.len()).for_each(|k| normal[k][k] = normal[k][k] * (1.0 + 1e-9) + 1e-300);
    normal
}

/// Directions that are at right angles in the sense of the normal equations, each of length 1 there: the rows of
/// L^-1 with N = L L^T.
fn open(normal: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    let n = normal.len();
    let mut out: Vec<Vec<f64>> = Vec::new();
    for k in 0..n {
        let mut way = vec![0.0; n];
        way[k] = 1.0;
        let dot = |a: &[f64], b: &[f64]| (0..n).map(|i| a[i] * (0..n).map(|j| normal[i][j] * b[j]).sum::<f64>()).sum::<f64>();
        for before in &out {
            let part = dot(&way, before);
            way.iter_mut().zip(before).for_each(|(w, b)| *w -= part * b);
        }
        let length = dot(&way, &way).max(1e-12 * normal[k][k]).max(1e-300).sqrt();
        way.iter_mut().for_each(|w| *w /= length);
        out.push(way);
    }
    out
}

/// Normal equations: products of the slopes with each other, and with the rest.
fn equations(slopes: &[Rest], rest: &Rest) -> (Vec<Vec<f64>>, Vec<f64>) {
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    (slopes.iter().map(|a| slopes.iter().map(|b| dot(a, b)).collect()).collect(), slopes.iter().map(|a| -dot(a, rest)).collect())
}

/// Gauss and Jordan; the matrices have a positive diagonal.
pub(crate) fn solve(mut m: Vec<Vec<f64>>, mut right: Vec<f64>) -> Vec<f64> {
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

/// Finds the joints of a machine from a record that begins while it stands still. `play` runs `replay.c` with the
/// machine in it.
pub fn identify(b: &Bodies, record: &Record, play: &Player) -> Result<(Vec<Shown>, Diags), Diags> {
    let wrong = |what: String, help: &str| Diags::from(Diag::error("B007", what).help(help));
    let mut said = Diags::default();
    let mut links = Vec::new();
    for name in &record.joints {
        let Some(link) = b.joint(name) else {
            let names: Vec<&str> = b.axes().map(|(_, a)| a.name.as_str()).collect();
            return Err(wrong(format!("the robot has no joint `{name}`"), &format!("its joints are {}", names.join(", "))));
        };
        links.push(link);
    }
    if let Some((_, a)) = b.axes().find(|(i, _)| !links.contains(i)) {
        let help = "record all joints, or make those that stand still fixed in the description";
        return Err(wrong(format!("the record does not say where the joint `{}` was", a.name), help));
    }
    let (n, samples) = (links.len(), record.time.len());
    if samples < 50 {
        return Err(wrong(
            format!("a record of {samples} moments is too short"),
            "record at least some seconds in which every joint moves",
        ));
    }
    let span = |j: usize, of: &[Vec<f64>]| {
        let (low, high) = of.iter().fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v[j]), h.max(v[j])));
        high - low
    };
    if let Some(j) = (0..n).find(|&j| span(j, &record.angle) == 0.0 || span(j, &record.command) == 0.0) {
        return Err(wrong(
            format!("the joint `{}` never moves in the record", record.joints[j]),
            "send every joint back and forth, slowly and fast",
        ));
    }

    // What the masses of the description ask of each joint, and how fast it was.
    let hardest = b.hardest();
    let felt = b.felt(&b.at_start());
    let of = |j: usize| {
        let link = links[j];
        let own = b.links[link].joint.axis().and_then(|a| a.motor.as_ref()).map_or(0.0, |m| m.rotor * m.ratio * m.ratio);
        let inertia = (felt[link] - own).max(1e-6);
        let hold = hardest.iter().find(|h| h.joint == link).map_or(0.0, |h| h.torque);
        let speeds = record.angle.windows(2).zip(record.time.windows(2)).map(|(a, t)| ((a[1][j] - a[0][j]) / (t[1] - t[0])).abs());
        (inertia, hold.max(10.0 * inertia), speeds.fold(1e-3, f64::max))
    };
    let natures: Vec<(f64, f64, f64)> = (0..n).map(of).collect();
    let mut scale = Vec::new();
    let mut from = Vec::new();
    for &(inertia, torque, speed) in &natures {
        let kp = 20.0 * torque;
        scale.extend([kp, (kp * inertia).sqrt(), 0.1 * torque, inertia, 0.02, 1.0 / speed, 1.0 / (30.0 * speed), 0.2 / torque, 0.3]);
        from.extend([kp, 0.0, 0.02 * torque, 0.3 * inertia, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }
    let mut search = Search { record, links, scale, play, step: STEP };
    let failed = || {
        wrong(
            "the machine could not be played with the commands of the record".into(),
            "look for wrong units: angles are radians, or have `_deg` in the name of their column",
        )
    };

    // First coarsely: stiffness, damping and delay together, then how the target moves.
    let kps = [0.05, 0.2, 1.0, 5.0, 25.0];
    let choice = |c: usize, j: usize, v: &mut [f64]| {
        let (inertia, torque, _) = natures[j];
        v[KP] = 20.0 * torque * kps[c % 5];
        v[ROTOR] = [0.3, 3.0][c / 5 % 2] * inertia;
        v[DAMPING] = [0.6, 3.0][c / 10 % 2] * (v[KP] * (inertia + v[ROTOR])).sqrt();
        v[DELAY] = [0.0, 0.02, 0.05][c / 20];
    };
    let x = search.choose(from, 60, choice).ok_or_else(failed)?;
    let all: Vec<usize> = (0..n * VALUES).collect();
    let plain: Vec<usize> = all.iter().copied().filter(|i| i % VALUES < SLOW).collect();
    let simple = search.each_downhill(x.clone(), &plain, 1e-3).ok_or_else(failed)?;
    let limits = |c: usize, j: usize, v: &mut [f64]| {
        let speed = natures[j].2;
        v[SLOW] = [0.0, 1.0, 0.8, 0.5][c % 4] / speed;
        v[LAZY] = [0.0, 1.0 / 5.0, 1.0 / 15.0, 1.0 / 60.0][c / 4 % 4] / speed;
        if c >= 16 {
            // Without its limits a joint looks softer than it is.
            v[KP] *= 3.0;
            v[DAMPING] *= 1.7;
        }
    };
    let limited = search.choose(simple.clone(), 32, limits).ok_or_else(failed)?;
    let limited = search.each_downhill(limited, &all, 1e-3).ok_or_else(failed)?;
    // Or the supply gives out: then the most torque over the damping is about the fastest that was seen.
    let tired = |c: usize, j: usize, v: &mut [f64]| {
        let (inertia, torque, speed) = natures[j];
        v[KP] = 20.0 * torque * kps[c % 5];
        v[ROTOR] = [0.3, 3.0][c / 5 % 2] * inertia;
        v[WEAK] = [1.0 / 0.1, 1.0 / 0.3, 1.0 / 0.8][c / 10 % 3] / v[KP];
        v[DAMPING] = [1.0, 0.5][c / 30 % 2] / (v[WEAK] * speed);
        v[DELAY] = [0.0, 0.03][c / 60];
    };
    let tired = search.choose(x, 120, tired).ok_or_else(failed)?;
    // Where little hangs on a joint all its torques together may be many times too large: a long valley, in which one gets
    // stuck. So it is entered at several places.
    let mut starts = vec![limited];
    for more in [1.0, 0.2, 5.0] {
        let mut set = tired.clone();
        for (j, v) in set.chunks_mut(VALUES).enumerate() {
            v[FRICTION] = v[FRICTION].max(0.2 * search.scale[j * VALUES + FRICTION]);
            [KP, DAMPING, FRICTION, ROTOR].iter().for_each(|&k| v[k] *= more);
            v[WEAK] /= more;
        }
        starts.push(search.each_downhill(set, &all, 1e-5).ok_or_else(failed)?);
    }
    let pick = |c: usize, j: usize, v: &mut [f64]| v.copy_from_slice(&starts[c][j * VALUES..][..VALUES]);
    let limited = search.choose(starts[0].clone(), starts.len(), pick).ok_or_else(failed)?;
    // From there out of the false ends: a delay and an inertia that the motor drags along look much alike, so each is tried
    // in the place of the other, and all torques once more larger and smaller.
    let mut limited = limited;
    for _ in 0..2 {
        // Many machines have the same motor at several joints, so what fits one of them is tried at all.
        // Its own values are not among them: near a false end they look better than what leads out of it.
        let of_other = |c: usize, j: usize, v: &mut [f64]| {
            let other = (j + 1 + c) % n;
            v.copy_from_slice(&limited[other * VALUES..][..VALUES]);
        };
        let same = search.choose(limited.clone(), n.max(2) - 1, of_other).ok_or_else(failed)?;
        let mut starts = vec![limited.clone(), search.each_downhill(same, &all, 1e-5).ok_or_else(failed)?];
        // A limit that is never reached has no slope that would lead to it, so it is set where the joint is so many radians behind.
        let within_reach = |c: usize, _: usize, v: &mut [f64]| {
            v[WEAK] = 1.0 / (v[KP] * [0.1, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.7][c % 8]);
            v[LOSS] = [v[LOSS], 0.4][c / 8];
        };
        let reached = search.choose(limited.clone(), 16, within_reach).ok_or_else(failed)?;
        starts.push(search.each_downhill(reached, &all, 1e-5).ok_or_else(failed)?);
        for way in 0..4 {
            let mut set = limited.clone();
            for (j, v) in set.chunks_mut(VALUES).enumerate() {
                let late = v[DELAY] + v[ROTOR] / v[DAMPING].max(1e-12);
                match way {
                    0 => (v[DELAY], v[ROTOR]) = (0.0, late * v[DAMPING]),
                    1 => (v[DELAY], v[ROTOR]) = (late.min(LATEST), 0.0),
                    _ => {
                        let more = if way == 2 { 3.0 } else { 1.0 / 3.0 };
                        v[FRICTION] = v[FRICTION].max(0.1 * search.scale[j * VALUES + FRICTION]);
                        [KP, DAMPING, FRICTION, ROTOR].iter().for_each(|&k| v[k] *= more);
                        v[WEAK] /= more;
                    }
                }
            }
            starts.push(search.each_downhill(set, &all, 1e-5).ok_or_else(failed)?);
        }
        let pick = |c: usize, j: usize, v: &mut [f64]| v.copy_from_slice(&starts[c][j * VALUES..][..VALUES]);
        let better = search.choose(limited.clone(), starts.len(), pick).ok_or_else(failed)?;
        let rests = search.rests(&[limited, better.clone()]).ok_or_else(failed)?;
        let (before, after) = (search.costs(&rests[0]), search.costs(&rests[1]));
        limited = better;
        if after.iter().zip(&before).all(|(a, b)| *a > 0.95 * b) {
            break;
        }
    }
    // A joint that a loop without limits and a gear without losses explain as well has these.
    let rests = search.rests(&[simple.clone(), limited.clone()]).ok_or_else(failed)?;
    let (without, with) = (search.costs(&rests[0]), search.costs(&rests[1]));
    let plainly: Vec<bool> = (0..n).map(|j| with[j] >= 0.9 * without[j]).collect();
    for j in (0..n).filter(|&j| plainly[j]) {
        limited[j * VALUES..][..VALUES].copy_from_slice(&simple[j * VALUES..][..VALUES]);
    }
    // Each of them in turn is taken away and the rest fitted again: one that brings less than 5 % only follows the noise.
    let mut x = limited;
    let mut used: Vec<usize> = all.into_iter().filter(|i| i % VALUES < SLOW || !plainly[i / VALUES]).collect();
    let gone = |used: &[usize], out: &dyn Fn(usize) -> bool| used.iter().copied().filter(|i| !out(*i)).collect::<Vec<_>>();
    for extra in EXTRA {
        // One so far above all that happened is none either.
        for j in 0..n {
            let i = j * VALUES + extra;
            // How far the joint was behind its command at most sets what the loop can have asked for.
            let far = |(c, a): (&Vec<f64>, &Vec<f64>)| (c[j] - a[j]).abs();
            let behind = record.command.iter().zip(&record.angle).map(far).fold(0.0, f64::max);
            let least = if extra == WEAK { 0.8 / (x[j * VALUES + KP] * behind) } else { 0.02 * search.scale[i] };
            if x[i] < least {
                x[i] = 0.0;
            }
        }
        let mut free = x.clone();
        (0..n).for_each(|j| free[j * VALUES + extra] = 0.0);
        let less = gone(&used, &|i| i % VALUES == extra);
        let free = search.each_downhill(free, &less, 1e-5).ok_or_else(failed)?;
        let rests = search.rests(&[free.clone(), x.clone()]).ok_or_else(failed)?;
        let (without, with) = (search.costs(&rests[0]), search.costs(&rests[1]));
        let none: Vec<bool> = (0..n).map(|j| x[j * VALUES + extra] == 0.0).collect();
        let idle = |j: usize| none[j] || with[j] >= 0.9 * without[j];
        for j in (0..n).filter(|&j| with[j] >= 0.9 * without[j]) {
            x[j * VALUES..][..VALUES].copy_from_slice(&free[j * VALUES..][..VALUES]);
        }
        used = gone(&used, &|i| i % VALUES == extra && idle(i / VALUES));
    }
    let x = search
        .each_downhill(x, &used, 1e-6)
        .and_then(|x| search.downhill(x, &used))
        .and_then(|x| search.refine(x, &used))
        .ok_or_else(failed)?;

    let sigmas = search.sigmas(&x, &used).ok_or_else(failed)?;
    let costs = search.costs(&search.rests(std::slice::from_ref(&x)).ok_or_else(failed)?[0]);
    let mut out = Vec::new();
    for (j, name) in record.joints.iter().enumerate() {
        let known = |v: usize| {
            let i = j * VALUES + v;
            let sigma = used.iter().position(|u| *u == i).map_or(0.0, |k| sigmas[k]);
            Known { value: x[i], sigma }
        };
        // 1 / x, whose error is that of x / x2
        let inverse = |v: usize| {
            let k = known(v);
            (k.value > 1e-3 * search.scale[j * VALUES + v]).then(|| Known { value: 1.0 / k.value, sigma: k.sigma / k.value.powi_(2) })
        };
        let vague: Vec<&str> = (0..VALUES)
            .filter(|&v| {
                let (k, usual) = (known(v), search.scale[j * VALUES + v]);
                // Friction or a delay of nearly nothing is known well if it is known to be small.
                k.sigma > 0.1 * k.value && k.sigma > 0.03 * usual
            })
            .map(|v| NAMES[v])
            .collect();
        if !vague.is_empty() {
            let text = format!("the record hardly shows {} of the joint `{name}`", vague.join(", "));
            said.push(Diag::warning("B008", text).help(
                "add fast steps for the rotor and the delay, slow turns for the friction, and hold different angles for the stiffness",
            ));
        }
        let measured = record.motor.get(j).is_some_and(|m| m.is_some());
        let motor = record.motor.get(j).and_then(|m| m.as_ref()).and_then(|m| winding(&record.time, m, |i| record.angle[i][j]));
        if measured && motor.is_none() {
            let text = format!("volts and amperes of the joint `{name}` do not tell its resistance from its speed");
            said.push(Diag::warning("B008", text).help("let it move fast without a load and stand against one"));
        }
        out.push(Shown {
            ohms: motor.map(|m| m.0),
            constant: motor.map(|m| m.1),
            joint: name.clone(),
            kp: known(KP),
            damping: known(DAMPING),
            friction: known(FRICTION),
            rotor: known(ROTOR),
            delay: known(DELAY),
            rate: inverse(SLOW),
            change: inverse(LAZY),
            most: inverse(WEAK),
            loss: Some(known(LOSS)).filter(|k| k.value > 0.0),
            apart: costs[j].sqrt(),
        });
    }
    Ok((out, said))
}

impl Bodies {
    /// The machine with joints as a record shows them. Limits of the target have no place in a description and stay out.
    pub fn shown(&self, joints: &[Shown]) -> Bodies {
        let mut out = self.clone();
        for s in joints {
            let Some(a) = self.joint(&s.joint).and_then(|i| out.links[i].joint.axis_mut()) else { continue };
            let old = a.motor.take().unwrap_or_default();
            // A limit of the loop does not hold back what slows the motor down.
            let (damping, kd) = if s.most.is_some() { (s.damping.value, 0.0) } else { (0.0, s.damping.value) };
            (a.damping, a.friction) = (0.0, 0.0);
            let rotor = s.rotor.value / old.ratio.powi_(2);
            let servo = Some(Servo { kp: s.kp.value, kd });
            let torque = s.most.map(|m| m.value / old.ratio.abs());
            let efficiency = 1.0 - s.loss.map_or(0.0, |l| l.value);
            a.motor = Some(Motor {
                rotor,
                damping,
                friction: s.friction.value,
                servo,
                torque,
                delay: s.delay.value,
                efficiency,
                efficiency_back: efficiency,
                gear: None,
                ..old
            });
        }
        out
    }
}
