//! The bodies of a machine in an image: tables for `rt/body.c`, what is done to them, and how they moved.

use crate::number::Numbers;
use crate::session::wire::{Reader, Writer};
use nihilo_ir::{Design, PinRef};
use nihilo_motion::Bodies;
use nihilo_motion::machine::{ACTS, Act, Deed, Thing};
use nihilo_motion::model::ENGINE;
use nihilo_motion::space::{Pose, Turn};

/// Headers of the bodies, which the rest of the runtime sees too.
pub fn headers() -> impl Iterator<Item = (&'static str, &'static str)> {
    ENGINE.iter().chain(ACTS).copied().filter(|(name, _)| name.ends_with(".h"))
}

/// C files of an image with bodies, besides [`crate::build::FILES`].
pub fn files() -> impl Iterator<Item = (&'static str, &'static str)> {
    let own = [("body.h", include_str!("../rt/body.h")), ("body.c", include_str!("../rt/body.c"))];
    ENGINE.iter().chain(ACTS).copied().filter(|(name, _)| name.ends_with(".c")).chain(own)
}

/// Bodies and the shafts that move them: index of a link, and the pin that turns.
#[derive(Clone, Debug, PartialEq)]
pub struct Driven {
    pub bodies: Bodies,
    pub shafts: Vec<(usize, PinRef)>,
    pub turned: Vec<Turned>,
}

/// A shaft that goes with a joint and gives nothing back.
#[derive(Clone, Debug, PartialEq)]
pub struct Turned {
    pub link: usize,
    pub pin: PinRef,
    /// rad of the shaft for one rad or m of the joint.
    pub ratio: f64,
    /// rad, when the joint is at 0.
    pub zero: f64,
}

impl Driven {
    /// Tables for `rt/body.h`.
    pub fn source(&self, d: &Design) -> String {
        let numbers = Numbers::of(d);
        let rows: String = self.shafts.iter().map(|(link, pin)| format!("    {{{link}, {}}},\n", numbers.net(*pin))).collect();
        let count = self.shafts.len();
        let turned: String =
            (self.turned.iter()).map(|t| format!("    {{{}, {}, {:?}, {:?}}},\n", t.link, numbers.net(t.pin), t.ratio, t.zero)).collect();
        let turns = self.turned.len();
        let bodies = self.bodies.table("nh_moving");
        format!(
            "#include \"body.h\"\n{bodies}\nconst int nh_drive_count = {count};\nconst nh_drive_info nh_drives[] = {{\n{rows}    {{0}},\n}};\n\
             const int nh_turned_count = {turns};\nconst nh_turned_info nh_turned[] = {{\n{turned}    {{0}},\n}};\n"
        )
    }
}

/// What a scenario does to bodies.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moves {
    /// Where joints stand when it begins, by the index of the link they move: rad or m.
    pub pose: Vec<(usize, f64)>,
    pub acts: Vec<Act>,
}

fn picoseconds(seconds: f64) -> u64 {
    (seconds.max(0.0) * 1e12).round() as u64
}

impl Moves {
    pub(crate) fn write(&self, w: &mut Writer) {
        w.u32(self.pose.len());
        for (link, angle) in &self.pose {
            w.u32(*link);
            w.f64(*angle);
        }
        let mut acts: Vec<&Act> = self.acts.iter().collect();
        acts.sort_by_key(|a| picoseconds(a.from));
        w.u32(acts.len());
        for a in acts {
            let (nothing, none) = ([0.0; 3], Thing::default());
            let (deed, torque, force, point, thing) = match a.deed {
                Deed::Hold => (0, 0.0, nothing, nothing, none),
                Deed::LetGo => (1, 0.0, nothing, nothing, none),
                Deed::Twist(torque) => (2, torque, nothing, nothing, none),
                Deed::Push { force, point } => (3, 0.0, force, point, none),
                Deed::Pinch(thing) => (4, 0.0, nothing, nothing, thing),
            };
            w.u64(picoseconds(a.from));
            w.u64(a.until.map_or(u64::MAX, picoseconds));
            w.u8(deed);
            w.u32(a.link);
            w.f64(torque);
            force.into_iter().chain(point).for_each(|x| w.f64(x));
            w.f64(thing.angle);
            w.u32(thing.side as u32 as usize);
            w.f64(thing.stiffness);
            w.f64(thing.lever);
        }
    }
}

/// How every link moved in its joint since the scenario began.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Motion {
    /// Seconds since then: every half millisecond and whenever something begins or ends to act. Of more than
    /// 32 MB only every second moment is kept, again and again.
    pub at: Vec<f64>,
    /// By link of the bodies.
    pub links: Vec<Track>,
    /// Where the base is, if nothing holds it.
    pub base: Vec<Pose>,
    /// Steps in which the equations were not solved to the end.
    pub unsolved: u32,
}

/// At each moment of [`Motion::at`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    /// rad, counted on over full turns; m of a slide.
    pub angle: Vec<f64>,
    /// rad/s or m/s
    pub speed: Vec<f64>,
    /// What the gear did to the joint in the step before, N m or N.
    pub torque: Vec<f64>,
    /// How hard it pressed on what lay in its way, N.
    pub pinch: Vec<f64>,
}

impl Motion {
    /// One of the curves of a [`Track`] at any time, in a straight line between moments.
    pub fn read_at(&self, values: &[f64], seconds: f64) -> f64 {
        let next = self.at.partition_point(|t| *t < seconds);
        match (next.checked_sub(1).and_then(|i| Some((self.at[i], *values.get(i)?))), self.at.get(next).zip(values.get(next))) {
            (Some((from, a)), Some((to, b))) => a + (b - a) * (seconds - from) / (to - from),
            (Some((_, one)), None) | (None, Some((_, &one))) => one,
            (None, None) => 0.0,
        }
    }

    /// Where the base is at any time, evenly on between moments; `None` if it is held.
    pub fn base_at(&self, seconds: f64) -> Option<Pose> {
        let last = self.base.len().checked_sub(1)?;
        let next = self.at.partition_point(|t| *t < seconds).min(last);
        let before = next.saturating_sub(1);
        let (a, b) = (self.base[before], self.base[next]);
        if before == next {
            return Some(b);
        }
        let share = ((seconds - self.at[before]) / (self.at[next] - self.at[before])).clamp(0.0, 1.0);
        // Both signs are the same turn; the nearer one is the way it went.
        let same = a.turn.0.iter().zip(b.turn.0).map(|(x, y)| x * y).sum::<f64>() >= 0.0;
        let mix = |x: f64, y: f64| x + (y - x) * share;
        let turn = [0, 1, 2, 3].map(|i| mix(a.turn.0[i], if same { b.turn.0[i] } else { -b.turn.0[i] }));
        Some(Pose { at: [0, 1, 2].map(|i| mix(a.at[i], b.at[i])), turn: Turn::new(turn).unwrap_or(a.turn) })
    }

    pub(crate) fn read(r: &mut Reader, links: usize, loose: bool) -> Option<Motion> {
        let (origin, unsolved, mut rest) = (r.u64()?, r.u32()?, Reader(r.text()?));
        let mut m = Motion { at: Vec::new(), links: vec![Track::default(); links], base: Vec::new(), unsolved };
        while !rest.0.is_empty() {
            m.at.push((rest.u64()? as f64 - origin as f64) / 1e12);
            for t in &mut m.links {
                t.angle.push(rest.f64()?);
                t.speed.push(rest.f64()?);
                t.torque.push(rest.f64()?);
                t.pinch.push(rest.f64()?);
            }
            if loose {
                let mut seven = [0.0; 7];
                for x in &mut seven {
                    *x = rest.f64()?;
                }
                let [x, y, z, turn @ ..] = seven;
                m.base.push(Pose { at: [x, y, z], turn: Turn::new(turn)? });
            }
        }
        Some(m)
    }
}
