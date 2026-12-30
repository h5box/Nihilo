//! `expect eye sees cup by 2s`: whether the middle of a link is in the picture of a camera and nothing stands before it. No picture is drawn for that:
//! it is one straight line for each moment, so that every computer says the same.

use crate::hits::{Hits, place};
use crate::sight;
use nihilo_ir::machine::{LinkId, Machine, MachineExpectation, MachineScenario, Seen, UnitId};
use nihilo_ir::{CheckResult, PartId, Unit, format_si};
use nihilo_motion::machine::Moving;
use nihilo_native::Motion;
use std::collections::BTreeMap;

/// s from one look to the next.
const LOOK: f64 = 1e-3;

/// What a camera has of the middle of a link.
enum Sight {
    /// mm before the glass, and where in the picture: 0 its middle, 1 its edge.
    Seen {
        ahead_mm: f64,
        right: f64,
        up: f64,
    },
    Behind,
    /// The same, one of them beyond 1.
    Outside {
        right: f64,
        up: f64,
    },
    Hidden(String),
}

impl Sight {
    fn told(&self, link: &str) -> String {
        let percent = |x: f64| format!("{:.0} %", x.abs() * 100.0);
        match self {
            Sight::Seen { ahead_mm, right, up } => {
                format!("{ahead_mm:.0} mm ahead, {} from the middle to the edge", percent(right.abs().max(up.abs())))
            }
            Sight::Behind => format!("{link} is behind it"),
            Sight::Outside { right, up } => {
                let (most, edge) = if right.abs() > up.abs() {
                    (right, if *right > 0.0 { "right" } else { "left" })
                } else {
                    (up, if *up > 0.0 { "upper" } else { "lower" })
                };
                format!("{link} is beyond the {edge} edge, at {} of the way there", percent(*most))
            }
            Sight::Hidden(what) => format!("{what} stands before it"),
        }
    }
}

struct Look<'a> {
    hits: &'a Hits<'a>,
    moving: &'a Moving,
    motion: &'a Motion,
    eye: sight::Eye<'a>,
    /// Of the machine: what carries the camera, and what it is to see.
    carrier: LinkId,
    seen: Seen,
    middle: [f64; 3],
}

impl Look<'_> {
    fn at(&self, moment: usize) -> Sight {
        let angles: Vec<f64> = self.motion.links.iter().map(|t| t.angle[moment]).collect();
        let poses: Vec<_> = self.moving.bodies.poses_on(&angles, self.motion.base.get(moment).copied()).iter().map(place).collect();
        let own = &poses[self.moving.links[self.carrier]];
        let to = match self.seen {
            Seen::Link(l) => poses[self.moving.links[l]].point(self.middle),
            Seen::Still(_) => self.middle,
        };
        let from = own.point(self.eye.at);
        let way = [0, 1, 2].map(|k| to[k] - from[k]);
        let along = |v: [f64; 3]| own.direction(v).iter().zip(way).map(|(a, b)| a * b).sum::<f64>();
        let ahead_mm = along(self.eye.out);
        if ahead_mm <= 0.0 {
            return Sight::Behind;
        }
        let (wide, high) = self.eye.reach();
        let (right, up) = (along(self.eye.right()) / ahead_mm / wide, along(self.eye.up) / ahead_mm / high);
        if right.abs().max(up.abs()) > 1.0 {
            return Sight::Outside { right, up };
        }
        // What stands in its way on its own link does so at all times: that is for M021 to say.
        match self.hits.stands_before(from, to, &poses, [Seen::Link(self.carrier), self.seen]) {
            Some(what) => Sight::Hidden(what),
            None => Sight::Seen { ahead_mm, right, up },
        }
    }

    /// The moments from one time to another that are looked at.
    fn moments(&self, from: f64, to: f64) -> impl Iterator<Item = usize> + '_ {
        let mut next = from - 1e-9;
        (0..self.motion.at.len()).filter(move |i| {
            let at = self.motion.at[*i];
            let looks = at >= next && at <= to + 1e-9;
            if looks {
                next = at + LOOK - 1e-9;
            }
            looks
        })
    }

    /// Whether it held, what was seen, and when that was decided.
    fn throughout(&self, from: f64, to: f64, name: &str) -> Option<(bool, String, Option<f64>)> {
        let mut last = None;
        for i in self.moments(from, to) {
            let sight = self.at(i);
            if !matches!(sight, Sight::Seen { .. }) {
                return Some((false, format!("from {} on {}", second(self.motion.at[i]), sight.told(name)), Some(self.motion.at[i])));
            }
            last = Some(sight);
        }
        last.map(|s| (true, format!("at the end {}", s.told(name)), None))
    }

    fn once(&self, (from, by): (f64, f64), name: &str) -> Option<(bool, String, Option<f64>)> {
        let mut last = None;
        for i in self.moments(from, by) {
            let sight = self.at(i);
            if matches!(sight, Sight::Seen { .. }) {
                return Some((true, format!("at {}: {}", second(self.motion.at[i]), sight.told(name)), Some(self.motion.at[i])));
            }
            last = Some(sight);
        }
        last.map(|s| (false, format!("never; in the end {}", s.told(name)), None))
    }
}

fn second(at: f64) -> String {
    format_si((at * 1e4).round() / 1e4, Unit::Second)
}

/// Answers what a scenario expects cameras to see, by the place of the expectation. The `Err` says why nobody can tell.
pub fn judge(
    m: &Machine,
    moving: &Moving,
    hits: &Hits,
    sc: &MachineScenario,
    motion: &Motion,
) -> BTreeMap<usize, Result<CheckResult, String>> {
    let look = |unit: UnitId, part: PartId, seen: Seen| -> Result<Look, String> {
        let (carrier, eye) = sight::eye(m, unit, part)?;
        let middle = hits.middle(seen).ok_or_else(|| format!("nobody says what shape {} has", m.seen(seen)))?;
        Ok(Look { hits, moving, motion, eye, carrier, seen, middle })
    };
    let one = |check: &MachineExpectation| {
        let said = match *check {
            MachineExpectation::Sees { unit, part, what, from, to } => look(unit, part, what).map(|l| l.throughout(from, to, m.seen(what))),
            MachineExpectation::SeesBy { unit, part, what, from, by } => look(unit, part, what).map(|l| l.once((from, by), m.seen(what))),
            _ => return None,
        };
        Some(said.and_then(|s| s.ok_or_else(|| "no moment of that was recorded".to_string())))
    };
    let all = sc.expects.iter().enumerate().filter_map(|(i, e)| Some((i, one(&e.check)?, e)));
    all.map(|(i, said, e)| {
        let result =
            said.map(|(passed, measured, at)| CheckResult { text: e.text.clone(), node: 0, passed, measured, at, span: e.origin.clone() });
        (i, result)
    })
    .collect()
}
