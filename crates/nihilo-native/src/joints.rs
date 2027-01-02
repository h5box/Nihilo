//! What a scenario expects of joints, held against what they did.

use crate::body::Motion;
use nihilo_ir::machine::{JointId, JointKind, Machine, MachineExpect, MachineExpectation, Motion as Quantity, Object, REST_SPEED, Stance};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{CheckResult, Range, Unit, format_si};
use nihilo_motion::machine::Moving;
use nihilo_motion::space::Pose;

/// `None` if the expectation is not about joints.
pub fn judge(m: &Machine, moving: &Moving, motion: &Motion, e: &MachineExpect) -> Option<CheckResult> {
    let seen = |joint: JointId, what: Quantity| Seen::of(m, joint, what, motion, moving.joints[joint]);
    let stands = |of: Object, what: Stance| -> Vec<f64> {
        let Some(link) = moving.link(of) else { return Vec::new() };
        (0..motion.at.len()).map(|i| stance(what, motion.poses(moving, i)[link])).collect()
    };
    // Before the first step nothing has pressed or pulled yet.
    let first = motion.at.partition_point(|t| *t <= motion.at[0]);
    let pressed = |of: [Object; 2]| -> Vec<f64> { (0..motion.touch.len()).map(|i| motion.pressed(moving, of, i.max(first))).collect() };
    let pulled = |rod: usize| -> Vec<f64> {
        let all = motion.rods.get(rod).map_or(&[][..], Vec::as_slice);
        (0..all.len()).map(|i| all[i.max(first).min(all.len() - 1)]).collect()
    };
    let force = |range: &Option<Range>| range.unwrap_or(Range::new(f64::MIN_POSITIVE, f64::INFINITY));
    let (passed, measured, at) = match &e.check {
        MachineExpectation::Motion { joint, what, range, from, to } => seen(*joint, *what).throughout(range, *from, *to),
        MachineExpectation::MotionBy { joint, what, range, from, by } => seen(*joint, *what).once(range, (*from, *by)),
        MachineExpectation::Rest { joint, by } => {
            let moves = |j: &JointId| m.joints[*j].kind != JointKind::Fixed && joint.is_none_or(|one| one == *j);
            rest(m, (0..m.joints.len()).filter(moves).map(|j| (j, seen(j, Quantity::Speed))), *by)
        }
        MachineExpectation::Touch { of, range, from, to } => {
            let range = force(range);
            let from = if *from == 0.0 && range.max > 0.0 { SETTLES } else { *from };
            Seen::pressing(&motion.at, &pressed(*of)).throughout(&range, from, *to)
        }
        MachineExpectation::TouchBy { of, range, from, by } => Seen::pressing(&motion.at, &pressed(*of)).once(&force(range), (*from, *by)),
        MachineExpectation::Stands { of, what, range, from, to } => {
            Seen::standing(&motion.at, &stands(*of, *what), *what).throughout(range, *from, *to)
        }
        MachineExpectation::StandsBy { of, what, range, from, by } => {
            Seen::standing(&motion.at, &stands(*of, *what), *what).once(range, (*from, *by))
        }
        MachineExpectation::Bears { rod, range, from, to } => Seen::pressing(&motion.at, &pulled(*rod)).throughout(range, *from, *to),
        MachineExpectation::BearsBy { rod, range, from, by } => Seen::pressing(&motion.at, &pulled(*rod)).once(range, (*from, *by)),
        MachineExpectation::Unit { .. }
        | MachineExpectation::Temperature { .. }
        | MachineExpectation::Sees { .. }
        | MachineExpectation::SeesBy { .. } => return None,
    };
    Some(CheckResult { text: e.text.clone(), node: 0, passed, measured, at, span: e.origin.clone() })
}

/// What begins on a table presses on it once it has sunk in a little. Who promises that from the start means that from here on, s.
const SETTLES: f64 = 0.02;

/// One quantity of one joint over the scenario.
struct Seen<'a> {
    at: &'a [f64],
    values: &'a [f64],
    what: Quantity,
    slides: bool,
}

/// Whether it held, what was seen, and when that was decided.
type Verdict = (bool, String, Option<f64>);

impl<'a> Seen<'a> {
    fn of(m: &Machine, joint: JointId, what: Quantity, motion: &'a Motion, link: usize) -> Seen<'a> {
        let track = &motion.links[link];
        let values = match what {
            Quantity::Angle | Quantity::Position => &track.angle,
            Quantity::Speed => &track.speed,
            Quantity::Torque => &track.torque,
            Quantity::Pinch => &track.pinch,
        };
        Seen { at: &motion.at, values, what, slides: m.joints[joint].kind == JointKind::Slide }
    }

    /// What a link does in the world is told as that of a joint: a tilt as an angle, all else as a place.
    fn standing(at: &'a [f64], values: &'a [f64], what: Stance) -> Seen<'a> {
        let slides = what != Stance::Tilt;
        Seen { at, values, what: if slides { Quantity::Position } else { Quantity::Angle }, slides }
    }

    /// How hard two things press on each other, or what draws at a rod.
    fn pressing(at: &'a [f64], values: &'a [f64]) -> Seen<'a> {
        Seen { at, values, what: Quantity::Pinch, slides: true }
    }

    /// In the units in which people write it.
    fn told(&self, v: f64) -> String {
        let plain = |v: f64, unit: &str| {
            let text = format!("{:.2}", v + 0.0);
            let text = text.trim_end_matches('0').trim_end_matches('.');
            format!("{}{unit}", if text == "-0" { "0" } else { text })
        };
        let si = |v: f64, unit| format_si(format!("{v:.3e}").parse().unwrap_or(v), unit);
        match (self.what, self.slides) {
            (Quantity::Angle, _) => plain(v.to_degrees(), "deg"),
            (Quantity::Position, _) => plain(v * 1e3, "mm"),
            (Quantity::Speed, false) => plain(v.to_degrees(), "deg/s"),
            (Quantity::Speed, true) => plain(v * 1e3, "mm/s"),
            (Quantity::Pinch, _) => si(v, Unit::Newton),
            (Quantity::Torque, false) => si(v, Unit::NewtonMetre),
            (Quantity::Torque, true) => si(v, Unit::Newton),
        }
    }

    fn moments(&self) -> impl Iterator<Item = (f64, f64)> {
        self.at.iter().copied().zip(self.values.iter().copied())
    }

    fn throughout(&self, range: &Range, from: f64, to: f64) -> Verdict {
        let (mut low, mut high, mut broken) = (f64::INFINITY, f64::NEG_INFINITY, None);
        for (t, v) in self.moments().filter(|(t, _)| (from..=to).contains(t)) {
            (low, high) = (low.min(v), high.max(v));
            if broken.is_none() && !range.contains(v) {
                broken = Some((t, v));
            }
        }
        if low > high {
            return (false, "nothing: no moment lies in this time".into(), None);
        }
        let span = format!("{}..{}", self.told(low), self.told(high));
        match broken {
            None => (true, span, Some(to).filter(|t| t.is_finite())),
            Some((t, v)) => (false, format!("{span}, first {} at {}", self.told(v), seconds(t)), Some(t)),
        }
    }

    fn once(&self, range: &Range, (from, by): (f64, f64)) -> Verdict {
        let far = |v: f64| (range.min - v).max(v - range.max);
        let mut nearest: Option<(f64, f64)> = None;
        for (t, v) in self.moments().skip_while(|(t, _)| *t < from).take_while(|(t, _)| *t <= by) {
            if range.contains(v) {
                return (true, format!("{} at {}", self.told(v), seconds(t)), Some(t));
            }
            if nearest.is_none_or(|(_, n)| far(v) < far(n)) {
                nearest = Some((t, v));
            }
        }
        let said = nearest.map_or("nothing".into(), |(t, v)| format!("at the nearest {} at {}", self.told(v), seconds(t)));
        (false, said, Some(by))
    }
}

/// How a base that is there stands in the world.
pub fn stance(what: Stance, p: Pose) -> f64 {
    match what {
        Stance::Height => p.at[2],
        Stance::Ahead => p.at[0],
        Stance::Aside => p.at[1],
        Stance::Tilt => {
            let [x, y, z] = p.turn.apply([0.0, 0.0, 1.0]);
            x.hypot_(y).atan2_(z)
        }
    }
}

/// The last moment in which one of them moved decides.
fn rest<'a>(m: &Machine, joints: impl Iterator<Item = (JointId, Seen<'a>)>, by: f64) -> Verdict {
    let last = |(j, s): (JointId, Seen)| {
        let end = *s.at.last()?;
        let moving = s.moments().filter(|(_, v)| v.abs() > REST_SPEED).last();
        moving.map(|(t, v)| (t, t >= end, m.joints[j].name.clone(), s.told(v)))
    };
    match joints.filter_map(last).max_by(|a, b| a.0.total_cmp(&b.0)) {
        None => (true, "nothing moved".into(), Some(by)),
        Some((t, false, name, _)) => (t < by, format!("{name} moved until {}", seconds(t)), Some(t)),
        Some((t, true, name, speed)) => (false, format!("{name} still moves at the end, with {speed}"), Some(t)),
    }
}

fn seconds(t: f64) -> String {
    format_si(format!("{t:.4}").parse().unwrap_or(t), Unit::Second)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::Track;
    use std::f64::consts::PI;

    /// Turns up to 90 degrees within a second, evenly, and stands from then on for another one.
    fn turned() -> Motion {
        let at: Vec<f64> = (0..=2000).map(|i| f64::from(i) * 1e-3).collect();
        let angle = at.iter().map(|t| t.min(1.0) * PI / 2.0).collect();
        let speed = at.iter().map(|t| if *t < 1.0 { PI / 2.0 } else { 5e-4 }).collect();
        let torque = at.iter().map(|t| if *t < 1.0 { -0.2 } else { 0.0 }).collect();
        Motion { at, links: vec![Track { angle, speed, torque, pinch: Vec::new() }], ..Motion::default() }
    }

    fn seen(motion: &Motion, what: Quantity) -> Seen<'_> {
        let t = &motion.links[0];
        let values = match what {
            Quantity::Angle | Quantity::Position => &t.angle,
            Quantity::Speed => &t.speed,
            Quantity::Torque => &t.torque,
            Quantity::Pinch => &t.pinch,
        };
        Seen { at: &motion.at, values, what, slides: false }
    }

    #[test]
    fn at_every_moment_of_a_window() {
        let motion = turned();
        let deg = |a: f64, b: f64| Range::new(a.to_radians(), b.to_radians());
        let angle = seen(&motion, Quantity::Angle);
        assert_eq!(angle.throughout(&deg(44.9, 90.1), 0.5, 2.0), (true, "45deg..90deg".into(), Some(2.0)));
        let (passed, said, at) = angle.throughout(&deg(0.0, 45.0), 0.0, f64::INFINITY);
        assert_eq!((passed, said.as_str(), at), (false, "0deg..90deg, first 45.09deg at 501ms", Some(0.501)));
        assert!(!angle.throughout(&deg(0.0, 90.0), 3.0, 4.0).0, "nobody looked");
        // 90 degrees in a second are 15 turns in a minute.
        assert_eq!(seen(&motion, Quantity::Speed).throughout(&Range::new(0.0, 2.0), 0.0, 0.5).1, "90deg/s..90deg/s");
        assert_eq!(seen(&motion, Quantity::Torque).throughout(&Range::new(-0.1, 0.1), 1.0, 2.0).1, "0Nm..0Nm");
        assert_eq!(seen(&motion, Quantity::Torque).throughout(&Range::new(-0.1, 0.1), 0.0, 2.0).1, "-200mNm..0Nm, first -200mNm at 0s");
    }

    #[test]
    fn at_some_moment_until_then() {
        let motion = turned();
        let angle = seen(&motion, Quantity::Angle);
        let range = Range::new(29.99f64.to_radians(), 31f64.to_radians());
        assert_eq!(angle.once(&range, (0.0, 1.0)), (true, "30.06deg at 334ms".into(), Some(0.334)));
        assert_eq!(angle.once(&range, (0.0, 0.2)), (false, "at the nearest 18deg at 200ms".into(), Some(0.2)));
    }
}
