//! The bodies of a machine in an image: tables for `rt/body.c`, what is done to them, and how they moved.

use crate::number::Numbers;
use crate::session::wire::{Reader, Writer};
use nihilo_ir::machine::Object;
use nihilo_ir::{Design, PinRef};
use nihilo_motion::Bodies;
use nihilo_motion::machine::{ACTS, Act, Deed, Moving, Thing};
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
    /// Where things stand that nothing holds, by the index of their link.
    pub places: Vec<(usize, Pose)>,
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
        w.u32(self.places.len());
        for (link, p) in &self.places {
            w.u32(*link);
            p.at.iter().chain(&p.turn.0).for_each(|x| w.f64(*x));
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
    /// By rod of the bodies: what drew at it in the step before, N; less than 0 where that pushed.
    pub rods: Vec<Vec<f64>>,
    /// Where the base is, if nothing holds it.
    pub base: Vec<Pose>,
    /// Where each thing of the scene is that nothing holds, by [`Moving::things`].
    pub things: Vec<Vec<Pose>>,
    /// What presses on what, if anything can touch.
    pub touch: Vec<Vec<Press>>,
    /// Steps in which the equations were not solved to the end.
    pub unsolved: u32,
}

/// A pad that presses on a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press {
    /// Indices in [`Bodies::pads`] and [`Bodies::blocks`].
    pub pad: usize,
    pub block: usize,
    /// Across the face of the block.
    pub newtons: f64,
}

/// What [`Motion`] has for some bodies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Recorded {
    links: usize,
    rods: usize,
    /// Whether nothing holds the base.
    loose: bool,
    things: usize,
    touches: bool,
}

impl Recorded {
    pub fn of(m: &Moving) -> Recorded {
        let b = &m.bodies;
        let touches = !b.pads.is_empty() && !b.blocks.is_empty();
        Recorded { links: b.links.len(), rods: b.rods.len(), loose: m.loose(), things: m.things.len(), touches }
    }
}

/// Somewhere between two places, evenly on.
fn between(a: Pose, b: Pose, share: f64) -> Pose {
    // Both signs are the same turn; the nearer one is the way it went.
    let same = a.turn.0.iter().zip(b.turn.0).map(|(x, y)| x * y).sum::<f64>() >= 0.0;
    let mix = |x: f64, y: f64| x + (y - x) * share;
    let turn = [0, 1, 2, 3].map(|i| mix(a.turn.0[i], if same { b.turn.0[i] } else { -b.turn.0[i] }));
    Pose { at: [0, 1, 2].map(|i| mix(a.at[i], b.at[i])), turn: Turn::new(turn).unwrap_or(a.turn) }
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
        self.place_at(&self.base, seconds)
    }

    /// The same of each of [`Motion::things`].
    pub fn things_at(&self, seconds: f64) -> Vec<Pose> {
        self.things.iter().filter_map(|t| self.place_at(t, seconds)).collect()
    }

    /// Where every link is at one of the moments.
    pub fn poses(&self, moving: &Moving, moment: usize) -> Vec<Pose> {
        let angles: Vec<f64> = self.links.iter().map(|t| t.angle[moment]).collect();
        moving.poses(&angles, self.base.get(moment).copied(), |k| self.things.get(k)?.get(moment).copied())
    }

    /// And at any time.
    pub fn poses_at(&self, moving: &Moving, seconds: f64) -> Vec<Pose> {
        let angles: Vec<f64> = self.links.iter().map(|t| self.read_at(&t.angle, seconds)).collect();
        let things = self.things_at(seconds);
        moving.poses(&angles, self.base_at(seconds), |k| things.get(k).copied())
    }

    /// How hard the two press on each other at one of the moments, N; 0 where they do not touch.
    pub fn pressed(&self, moving: &Moving, [a, b]: [Object; 2], moment: usize) -> f64 {
        let all = self.touch.get(moment).into_iter().flatten();
        let of = |p: &&Press| {
            let two = (moving.pads[p.pad], moving.blocks[p.block]);
            two == (a, b) || two == (b, a)
        };
        all.filter(of).map(|p| p.newtons).sum()
    }

    fn place_at(&self, all: &[Pose], seconds: f64) -> Option<Pose> {
        let last = all.len().checked_sub(1)?;
        let next = self.at.partition_point(|t| *t < seconds).min(last);
        let before = next.saturating_sub(1);
        let (a, b) = (all[before], all[next]);
        if before == next {
            return Some(b);
        }
        let share = ((seconds - self.at[before]) / (self.at[next] - self.at[before])).clamp(0.0, 1.0);
        Some(between(a, b, share))
    }

    pub(crate) fn read(r: &mut Reader, what: Recorded) -> Option<Motion> {
        let pose = |r: &mut Reader| {
            let at = [r.f64()?, r.f64()?, r.f64()?];
            Some(Pose { at, turn: Turn::new([r.f64()?, r.f64()?, r.f64()?, r.f64()?])? })
        };
        let (origin, unsolved, mut rest) = (r.u64()?, r.u32()?, Reader(r.text()?));
        let mut m = Motion {
            links: vec![Track::default(); what.links],
            rods: vec![Vec::new(); what.rods],
            things: vec![Vec::new(); what.things],
            unsolved,
            ..Motion::default()
        };
        while !rest.0.is_empty() {
            m.at.push((rest.u64()? as f64 - origin as f64) / 1e12);
            for t in &mut m.links {
                t.angle.push(rest.f64()?);
                t.speed.push(rest.f64()?);
                t.torque.push(rest.f64()?);
                t.pinch.push(rest.f64()?);
            }
            for r in &mut m.rods {
                r.push(rest.f64()?);
            }
            if what.loose {
                m.base.push(pose(&mut rest)?);
            }
            for t in &mut m.things {
                t.push(pose(&mut rest)?);
            }
            if what.touches {
                let mut all = Vec::new();
                for _ in 0..rest.u32()? {
                    let (of, newtons) = (rest.u32()?, f32::from_bits(rest.u32()?));
                    all.push(Press { pad: (of & 0xffff) as usize, block: (of >> 16) as usize, newtons: f64::from(newtons) });
                }
                m.touch.push(all);
            }
        }
        Some(m)
    }
}
