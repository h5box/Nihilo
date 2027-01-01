//! The geometry of motion: where a tool can go, which angles bring it there, and what it takes to
//! hold a machine still.

use crate::model::*;
use crate::space::*;
use crate::touch::Touch;
use nihilo_ir::math::Exact as _;
use std::array::from_fn;
use std::f64::consts::PI;

/// Where a frame shall stand in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal {
    pub at: V3,
    pub turn: Way,
}

/// Which way it shall look. An arm of five joints cannot do all of [`Way::As`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    Any,
    /// A unit vector of the frame along a unit vector of the world; it may roll about it.
    Along(V3, V3),
    As(Turn),
}

/// The best answer to a [`Goal`].
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub angles: Vec<f64>,
    /// What is left: metres and rad.
    pub off: f64,
    pub turned: f64,
    /// Whether no link touches another there.
    pub clear: bool,
}

impl Found {
    /// Within a micrometre and a microradian, and nothing touches.
    pub fn there(&self) -> bool {
        self.off < 1e-6 && self.turned < 1e-6 && self.clear
    }
}

/// The most that a joint has to hold within the reach of a machine.
#[derive(Clone, Debug, PartialEq)]
pub struct Hold {
    pub joint: usize,
    /// N m at the joint, without help of friction.
    pub torque: f64,
    /// Where that is.
    pub angles: Vec<f64>,
    /// N m at the shaft of the motor that move the joint slowly against it, with friction and
    /// losses of the gear.
    pub shaft: Option<f64>,
    /// That as a share of what the motor can do for good. More than 1: it gets too hot.
    pub share: Option<f64>,
}

/// The box that holds every place where a frame can be, and the place that is farthest from a point.
#[derive(Clone, Debug, PartialEq)]
pub struct Reach {
    pub low: V3,
    pub high: V3,
    pub farthest: f64,
    pub angles: Vec<f64>,
}

/// Starting points besides the given one. A maximum or a solution that none of them leads to stays unknown.
const STARTS: usize = 64;

impl Bodies {
    pub fn frame(&self, name: &str) -> Option<&Frame> {
        self.frames.iter().find(|f| f.name == name)
    }
    pub fn frame_at(&self, frame: &Frame, poses: &[Pose]) -> Pose {
        frame.link.map_or(frame.pose, |l| poses[l].carry(frame.pose))
    }
    /// The same with something more on a link, in the frame of the link: a tool, a load.
    pub fn loaded(&self, link: usize, load: Mass) -> Bodies {
        let mut out = self.clone();
        out.links[link].mass = out.links[link].mass.plus(load);
        out
    }

    /// Torque at each joint that keeps the machine still against gravity and its springs; 0 for
    /// links without a joint of their own, and nothing holds a free one.
    pub fn holding(&self, angles: &[f64]) -> Vec<f64> {
        let poses = self.poses(angles);
        let carried = self.carried(&poses);
        let weight = (0..self.links.len()).map(|i| self.pull(i, &poses[i], &carried[i], angles[i])).collect();
        self.shared(&poses, weight)
    }

    /// From what each joint would hold alone to what it holds with rods and belts that run over it. Joints without a motor hold nothing if rods do it.
    fn shared(&self, poses: &[Pose], mut holds: Vec<f64>) -> Vec<f64> {
        if !self.rods.is_empty() {
            let alone = holds.clone();
            let pulls = self.borne(poses, &holds);
            for (r, pull) in self.rods.iter().zip(pulls) {
                for (h, way) in holds.iter_mut().zip(r.drawn(self, poses).1) {
                    *h += pull * way;
                }
            }
            // What rounding leaves of nothing.
            for (h, alone) in holds.iter_mut().zip(alone) {
                if h.abs() < 1e-9 * alone.abs() {
                    *h = 0.0;
                }
            }
        }
        // A belt holds the joints on its way as well, from the outermost one inwards.
        for i in (0..self.links.len()).rev() {
            for &(over, by) in self.links[i].joint.axis().and_then(|a| a.motor.as_ref()).into_iter().flat_map(|m| &m.over) {
                holds[over] -= by * holds[i];
            }
        }
        holds
    }
    fn pull(&self, i: usize, pose: &Pose, carried: &Mass, angle: f64) -> f64 {
        let Some(a) = self.links[i].joint.axis() else { return 0.0 };
        let along = pose.turn.apply(a.along);
        let force = scale(self.gravity, carried.kg);
        let weight = match self.links[i].joint {
            Joint::Hinge(_) => dot(cross(sub(carried.centre, pose.at), force), along),
            _ => dot(force, along),
        };
        a.spring * (angle - a.rest) - weight
    }

    /// The joints that carry a link, from it to the base.
    fn chain(&self, link: Option<usize>) -> Vec<usize> {
        let mut out = Vec::new();
        let mut next = link;
        while let Some(i) = next {
            if self.links[i].joint.axis().is_some() {
                out.push(i);
            }
            next = self.links[i].parent;
        }
        out
    }

    /// Where a joint may be searched: its range, a full turn, or for a slide without ends where it is.
    fn span(&self, i: usize) -> (f64, f64) {
        match &self.links[i].joint {
            Joint::Hinge(a) => a.range.unwrap_or((a.zero - PI, a.zero + PI)),
            Joint::Slide(a) => a.range.unwrap_or((0.0, 0.0)),
            _ => (0.0, 0.0),
        }
    }

    fn starts(&self) -> impl Iterator<Item = Vec<f64>> {
        // Splitmix64: the same places in every run.
        let mut seed = 0u64;
        let mut random = move || {
            seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let z = (seed ^ (seed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
        };
        let others = (0..STARTS).map(move |_| {
            let one = |i| {
                let (low, high) = self.span(i);
                low + (high - low) * random()
            };
            (0..self.links.len()).map(one).collect()
        });
        std::iter::once(self.at_start()).chain(others)
    }

    /// The greatest value of `f` within the range of some joints. `f` has to be
    /// a + b cos q + c sin q + `more` (q) of the angle q of each hinge, and of each slide greatest at one of its ends:
    /// so are all lengths and torques of a tree. Then each joint has its best angle in closed form, and going round
    /// the joints only climbs.
    fn greatest(&self, joints: &[usize], more: impl Fn(usize) -> f64, f: impl Fn(&[f64]) -> f64) -> (f64, Vec<f64>) {
        let mut best = (f64::NEG_INFINITY, Vec::new());
        for mut angles in self.starts() {
            let mut value = f(&angles);
            for _ in 0..200 {
                let before = value;
                for &i in joints {
                    let (low, high) = self.span(i);
                    let mut candidates = vec![low, high];
                    if let Joint::Hinge(_) = self.links[i].joint {
                        let slope = more(i);
                        let mut at = |q: f64| {
                            angles[i] = q;
                            f(&angles) - slope * q
                        };
                        let [none, quarter, half] = [at(0.0), at(PI / 2.0), at(PI)];
                        let a = (none + half) / 2.0;
                        let (b, c) = (none - a, quarter - a);
                        // slope + c cos q - b sin q = 0
                        let r = b.hypot_(c);
                        if r > 0.0 && slope.abs() <= r {
                            let (middle, aside) = ((-b).atan2_(c), (-slope / r).acos_());
                            for q in [middle + aside, middle - aside] {
                                let turns = ((low - q) / (2.0 * PI)).ceil();
                                candidates.extend((0..).map(|k| q + 2.0 * PI * (turns + k as f64)).take_while(|&q| q <= high));
                            }
                        }
                    }
                    let mut here = (f64::NEG_INFINITY, low);
                    for q in candidates {
                        angles[i] = q;
                        let v = f(&angles);
                        if v > here.0 {
                            here = (v, q);
                        }
                    }
                    (value, angles[i]) = here;
                }
                if value - before <= 1e-13 * value.abs() {
                    break;
                }
            }
            if value > best.0 {
                best = (value, angles);
            }
        }
        best
    }

    /// The joints whose belts run over this one, and how much of what each holds this one need not.
    fn belts_over(&self, joint: usize) -> Vec<(usize, f64)> {
        let all: Vec<(usize, f64)> = (self.axes().filter_map(|(k, a)| Some((k, a.motor.as_ref()?))))
            .flat_map(|(k, m)| m.over.iter().filter(|(over, _)| *over == joint).map(move |(_, by)| (k, *by)))
            .collect();
        // Over those there may run others.
        let mut out = Vec::new();
        for (k, by) in all {
            out.push((k, by));
            out.extend(self.belts_over(k).into_iter().map(|(far, more)| (far, -by * more)));
        }
        out
    }

    /// The greatest value of `f` among poses in which the rods have their length. Motors are put somewhere and the rest follows, so there is no formula for
    /// the best place of one joint: each is tried to both sides in steps that get shorter.
    fn greatest_closed(&self, f: impl Fn(&[f64]) -> f64) -> (f64, Vec<f64>) {
        let driven: Vec<usize> = self.axes().filter(|(_, a)| a.motor.is_some()).map(|(i, _)| i).collect();
        let followed = |angles: &[f64], joint: Option<usize>| {
            let mut angles = angles.to_vec();
            // The one that was turned stays, other motors go along if they must.
            let held: Vec<bool> = (0..self.links.len()).map(|i| Some(i) == joint).collect();
            self.close(&mut angles, &held).ok()?;
            Some((f(&angles), angles))
        };
        let mut best = (f64::NEG_INFINITY, self.at_start());
        for start in self.starts() {
            let Some(mut here) = followed(&start, None) else { continue };
            let mut share = 0.25;
            while share > 1e-6 {
                let mut better = false;
                for &i in &driven {
                    let (low, high) = self.span(i);
                    for side in [share, -share] {
                        let mut angles = here.1.clone();
                        angles[i] = (angles[i] + side * (high - low)).clamp(low, high);
                        if let Some(there) = followed(&angles, Some(i)).filter(|t| t.0 > here.0 + 1e-12 * here.0.abs()) {
                            here = there;
                            better = true;
                        }
                    }
                }
                if !better {
                    share *= 0.5;
                }
            }
            if here.0 > best.0 {
                best = here;
            }
        }
        best
    }

    /// The most that draws and that pushes each rod in any pose in which the machine stands still, N. Only the weight counts, as in [`Bodies::hardest`].
    pub fn most_borne(&self) -> Vec<[f64; 2]> {
        let borne = |angles: &[f64]| {
            let poses = self.poses(angles);
            let carried = self.carried(&poses);
            let weight: Vec<f64> = (0..self.links.len()).map(|i| self.pull(i, &poses[i], &carried[i], angles[i])).collect();
            self.borne(&poses, &weight)
        };
        let most = |i: usize, sign: f64| self.greatest_closed(|angles| sign * borne(angles)[i]).0.max(0.0);
        (0..self.rods.len()).map(|i| [most(i, 1.0), most(i, -1.0)]).collect()
    }

    /// For every joint the pose in which it has to hold most. Poses in which links touch count too, so
    /// this may be more than the machine ever meets, never less. A slide without ends stays at 0.
    pub fn hardest(&self) -> Vec<Hold> {
        let mut out = Vec::new();
        for (i, a) in self.axes() {
            // What carries it turns gravity, what it carries moves the weight.
            let mut joints = self.chain(Some(i));
            joints.extend((i + 1..self.links.len()).filter(|&j| self.links[j].joint.axis().is_some() && self.chain(Some(j)).contains(&i)));
            let belts = self.belts_over(i);
            let side = |sign: f64| {
                if !self.rods.is_empty() {
                    return self.greatest_closed(|angles| sign * self.holding(angles)[i]);
                }
                let more = |j: usize| {
                    let own = |k: usize| self.links[k].joint.axis().map_or(0.0, |a| sign * a.spring);
                    if i == j { own(i) } else { belts.iter().filter(|(k, _)| *k == j).map(|(k, by)| -by * own(*k)).sum() }
                };
                self.greatest(&joints, more, |angles| {
                    let poses = self.poses(angles);
                    let carried = self.carried(&poses);
                    let weight = |k: usize| self.pull(k, &poses[k], &carried[k], angles[k]);
                    sign * belts.iter().fold(weight(i), |sum, &(k, by)| sum - by * weight(k))
                })
            };
            let (up, down) = (side(1.0), side(-1.0));
            let (torque, angles) = if down.0 > up.0 { down } else { up };
            let torque = torque.abs(); // without the sign of a zero
            let shaft = a.motor.as_ref().map(|m| ((torque + a.friction) / m.efficiency + m.friction) / m.ratio.abs());
            let lasting = a.motor.as_ref().and_then(|m| m.lasting);
            let share = shaft.zip(lasting).map(|(needs, can)| needs / can);
            out.push(Hold { joint: i, torque, angles, shaft, share });
        }
        out
    }

    /// Where a frame can be, whatever the links touch on the way, and how far from a point of the world.
    pub fn reach(&self, frame: &Frame, from: V3) -> Reach {
        let joints = self.chain(frame.link);
        let at = |angles: &[f64]| self.frame_at(frame, &self.poses(angles)).at;
        let end = |i: usize, sign: f64| sign * self.greatest(&joints, |_| 0.0, |angles| sign * at(angles)[i]).0;
        let square = |angles: &[f64]| {
            let v = sub(at(angles), from);
            dot(v, v)
        };
        let (farthest, angles) = self.greatest(&joints, |_| 0.0, square);
        Reach { low: from_fn(|i| end(i, -1.0)), high: from_fn(|i| end(i, 1.0)), farthest: farthest.sqrt(), angles }
    }

    /// Angles that bring a frame to a goal, within the ranges of the joints and without links that touch.
    /// The solution that follows from `from` comes first, so that small steps of the goal make small steps of the
    /// joints. If there is none, the nearest place that was found.
    pub fn bring(&self, frame: &Frame, goal: &Goal, from: &[f64]) -> Found {
        let touch = Touch::new(self);
        let mut best: Option<Found> = None;
        for start in std::iter::once(from.to_vec()).chain(self.starts()) {
            let mut found = self.follow(frame, goal, start);
            found.clear = touch.clear(&self.poses(&found.angles));
            if found.there() {
                return found;
            }
            // Something that touches is no answer as long as there is another.
            let worse = |f: &Found| (!f.clear, f.off + f.turned * self.arm(frame));
            if best.as_ref().is_none_or(|b| worse(&found) < worse(b)) {
                best = Some(found);
            }
        }
        best.unwrap_or(Found { angles: from.to_vec(), off: f64::INFINITY, turned: 0.0, clear: true })
    }

    /// Metres that count like one rad: a quarter of the length of the arm.
    fn arm(&self, frame: &Frame) -> f64 {
        let mut sum = norm(frame.pose.at);
        let mut next = frame.link;
        while let Some(i) = next {
            sum += norm(self.links[i].pose.at);
            next = self.links[i].parent;
        }
        if sum > 0.0 { sum / 4.0 } else { 1.0 }
    }

    /// What is missing to the goal: metres, and a turn in rad about an axis of the world.
    fn missing(goal: &Goal, now: Pose) -> [V3; 2] {
        let turn = match goal.turn {
            Way::Any => [0.0; 3],
            Way::Along(own, wanted) => {
                let is = now.turn.apply(own);
                let axis = cross(is, wanted);
                let angle = norm(axis).atan2_(dot(is, wanted));
                // Exactly the wrong way round every axis across is as good.
                let any = || cross(is, if is[0].abs() < 0.7 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] });
                match unit(axis) {
                    Some(axis) => scale(axis, angle),
                    None if angle > 1.0 => unit(any()).map_or([0.0; 3], |axis| scale(axis, angle)),
                    None => [0.0; 3],
                }
            }
            Way::As(wanted) => {
                let [w, x, y, z] = wanted.carry(now.turn.back()).0;
                let (w, v) = if w < 0.0 { (-w, [-x, -y, -z]) } else { (w, [x, y, z]) };
                unit(v).map_or([0.0; 3], |axis| scale(axis, 2.0 * norm(v).atan2_(w)))
            }
        };
        [sub(goal.at, now.at), turn]
    }

    /// Levenberg and Marquardt's way downhill. A joint at its stop that wants to go on is left out of the step.
    fn follow(&self, frame: &Frame, goal: &Goal, mut angles: Vec<f64>) -> Found {
        let joints = self.chain(frame.link);
        let arm = self.arm(frame);
        let inside = |i: usize, q: f64| match self.links[i].joint.axis().and_then(|a| a.range) {
            Some((low, high)) => q.clamp(low, high),
            None => q,
        };
        joints.iter().for_each(|&i| angles[i] = inside(i, angles[i]));
        let look = |angles: &[f64]| {
            let poses = self.poses(angles);
            let left = Self::missing(goal, self.frame_at(frame, &poses));
            let cost = dot(left[0], left[0]) + arm * arm * dot(left[1], left[1]);
            (poses, left, cost)
        };
        let (mut poses, mut left, mut cost) = look(&angles);
        let mut damping = 1e-3;
        for _ in 0..200 {
            if cost < 1e-26 * arm * arm || damping > 1e12 {
                break;
            }
            let six = |v: V3, w: V3| -> [f64; 6] { [v[0], v[1], v[2], arm * w[0], arm * w[1], arm * w[2]] };
            let r = six(left[0], left[1]);
            let tip = self.frame_at(frame, &poses).at;
            let mut columns: Vec<(usize, [f64; 6])> = Vec::new();
            for &i in &joints {
                let Some(a) = self.links[i].joint.axis() else { continue };
                let along = poses[i].turn.apply(a.along);
                // How what is missing changes with the joint, with the sign turned: roughly for the direction, exactly at the goal.
                let c = match self.links[i].joint {
                    Joint::Hinge(_) => {
                        let w = match goal.turn {
                            Way::Any => [0.0; 3],
                            Way::Along(_, wanted) => sub(along, scale(wanted, dot(along, wanted))),
                            Way::As(_) => along,
                        };
                        six(cross(along, sub(tip, poses[i].at)), w)
                    }
                    _ => six(along, [0.0; 3]),
                };
                let wish: f64 = c.iter().zip(r).map(|(a, b)| a * b).sum();
                if inside(i, angles[i] + wish.signum() * 1e-9) != angles[i] || wish == 0.0 {
                    columns.push((i, c));
                }
            }
            // (J J' + damping) y = r, step = J' y
            let mut m = [[0.0; 7]; 6];
            let size: f64 = columns.iter().flat_map(|(_, c)| c).map(|x| x * x).sum::<f64>().max(1e-300);
            for (i, row) in m.iter_mut().enumerate() {
                for (j, x) in row.iter_mut().take(6).enumerate() {
                    *x = columns.iter().map(|(_, c)| c[i] * c[j]).sum::<f64>() + if i == j { damping * size } else { 0.0 };
                }
                row[6] = r[i];
            }
            let y = solve(m);
            let mut next = angles.clone();
            for (i, c) in &columns {
                let step: f64 = c.iter().zip(y).map(|(a, b)| a * b).sum();
                next[*i] = inside(*i, angles[*i] + step.clamp(-0.5, 0.5));
            }
            let seen = look(&next);
            if seen.2 < cost {
                angles = next;
                let gain = 1.0 - seen.2 / cost;
                (poses, left, cost) = seen;
                damping = (damping * 0.1).max(1e-15);
                if gain < 1e-9 {
                    break;
                }
            } else {
                damping *= 10.0;
            }
        }
        Found { angles, off: norm(left[0]), turned: norm(left[1]), clear: true }
    }
}

/// Of a positive matrix, so without changing rows.
fn solve(mut m: [[f64; 7]; 6]) -> [f64; 6] {
    for i in 0..6 {
        for k in 0..6 {
            if k != i {
                let (part, row) = (m[k][i] / m[i][i], m[i]);
                m[k].iter_mut().zip(row).for_each(|(a, b)| *a -= part * b);
            }
        }
    }
    from_fn(|i| m[i][6] / m[i][i])
}
