//! A machine in motion, small enough for a page: the links once, and of every joint only the moments between
//! which it does not simply go on.

use crate::model::*;
use crate::space::*;
use nihilo_ir::math::Exact as _;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Film {
    /// Seconds between two pictures, and how many there are.
    pub every: f64,
    pub pictures: usize,
    pub links: Vec<Shown>,
    pub around: Vec<Solid>,
    pub tracks: Vec<Track>,
    /// What the joints went through, see [`Film::curve`].
    pub curves: Vec<Curve>,
}

/// A link as a page needs it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    pub name: String,
    pub parent: Option<usize>,
    /// Where it stands in its parent while its values are 0.
    pub pose: Pose,
    pub moves: Moves,
    pub solids: Vec<Solid>,
    /// Its real shape, see [`Film::dress`]: shown instead of the solids.
    pub skins: Vec<Skin>,
}

/// Triangles, counter-clockwise from outside.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skin {
    /// `#rrggbb`
    pub colour: String,
    /// x y z of each corner in steps of [`SKIN_STEP_MM`], each since the corner before.
    pub corners: Vec<i64>,
    /// Three numbers of corners each, all since the number before.
    pub triangles: Vec<i64>,
}

pub const SKIN_STEP_MM: f64 = 0.01;

/// What can be measured at a joint while it moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quantity {
    /// N m at the joint
    Torque,
    /// N along a slide
    Force,
    /// A
    Current,
    /// V
    Voltage,
    /// °C
    Temperature,
}

/// One quantity at the joint of one link. Between two moments it changes evenly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    pub quantity: Quantity,
    pub link: usize,
    /// What it may be for good, in either direction.
    pub limit: Option<f64>,
    /// As in [`Track`], but the values count in steps of this.
    pub step: f64,
    pub after: Vec<u32>,
    pub by: Vec<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Moves {
    Not,
    /// One value: rad about a line through the origin of the link.
    About(V3),
    /// One value: metres.
    Along(V3),
    /// Seven values in the world instead of `pose`: x y z, and the turn w x y z, to be brought to
    /// length 1.
    Free,
}

/// One value of one link. Between two moments it changes evenly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub link: usize,
    pub value: usize,
    /// Pictures since the moment before, and steps of [`STEP`] since the value before; the first
    /// ones count from 0.
    pub after: Vec<u32>,
    pub by: Vec<i64>,
}

/// rad, metres or shares of a quaternion.
pub const STEP: f64 = 1e-4;
/// What leaving out may cost, besides half a step: half a millimetre at the end of an arm of 1 m.
const NEAR: f64 = 5e-4;

const HTML: &str = include_str!("../page/page.html");
/// What shows a film in any page: `filmPlayer(film).node` is an element.
pub const PLAYER: &str = include_str!("../page/film.js");
pub const STYLE: &str = include_str!("../page/film.css");

impl Film {
    /// From the poses of all links in the world, evenly spaced in time, such as `nh_bodies_poses` gives
    /// them. No hinge may turn by half a turn or more between two pictures: nobody could tell which way.
    pub fn new(b: &Bodies, every: f64, pictures: &[Vec<Pose>]) -> Film {
        let mut links = Vec::new();
        let mut tracks = Vec::new();
        for (i, l) in b.links.iter().enumerate() {
            let within = |poses: &Vec<Pose>| {
                let carrier = l.parent.map_or(Pose::NONE, |p| poses[p]);
                l.pose.back().carry(carrier.back().carry(poses[i]))
            };
            let (moves, values) = match &l.joint {
                Joint::Fixed => (Moves::Not, Vec::new()),
                Joint::Hinge(a) => {
                    let mut last = 0.0;
                    let angle = |poses| {
                        let [w, x, y, z] = within(poses).turn.0;
                        let q = 2.0 * dot([x, y, z], a.along).atan2_(w);
                        last = q + 2.0 * PI * ((last - q) / (2.0 * PI)).round();
                        last
                    };
                    (Moves::About(a.along), vec![pictures.iter().map(angle).collect::<Vec<f64>>()])
                }
                Joint::Slide(a) => (Moves::Along(a.along), vec![pictures.iter().map(|p| dot(within(p).at, a.along)).collect()]),
                Joint::Free => {
                    let mut last = [1.0, 0.0, 0.0, 0.0];
                    let mut values = vec![Vec::new(); 7];
                    for poses in pictures {
                        // Both signs are the same turn; the nearer one makes a smooth way.
                        let q = poses[i].turn.0;
                        let same = q.iter().zip(last).map(|(a, b)| a * b).sum::<f64>() >= 0.0;
                        last = if same { q } else { q.map(|x| -x) };
                        for (v, x) in values.iter_mut().zip(poses[i].at.iter().chain(&last)) {
                            v.push(*x);
                        }
                    }
                    (Moves::Free, values)
                }
            };
            tracks.extend(values.iter().enumerate().map(|(value, v)| track(i, value, v)));
            links.push(Shown { name: l.name.clone(), parent: l.parent, pose: l.pose, moves, solids: l.solids.clone(), skins: Vec::new() });
        }
        Film { every, pictures: pictures.len(), links, around: b.around.clone(), tracks, curves: Vec::new() }
    }

    /// Adds what a joint went through: one finite value for each picture. The curve stays within 0.15 % of the
    /// span of the values.
    pub fn curve(&mut self, link: usize, quantity: Quantity, values: &[f64], limit: Option<f64>) {
        assert!(link < self.links.len() && values.len() == self.pictures && values.iter().all(|v| v.is_finite()));
        let (low, high) = values.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(*v), h.max(*v)));
        let span = if high > low { high - low } else { high.abs().max(1e-3) };
        // A power of ten, so that its digits in the page stay few.
        let step = 10f64.powi_((span * 1e-3).log10_().floor() as i32);
        let (after, by) = moments(values, step, span * 1e-3);
        self.curves.push(Curve { quantity, link, limit, step, after, by });
    }

    /// Gives a link its real shape: corners in its own frame in millimetres, triangles counter-clockwise from
    /// outside, `#rrggbb`. A link may have several.
    pub fn dress(&mut self, link: usize, colour: &str, corners_mm: &[V3], triangles: &[[u32; 3]]) {
        assert!(triangles.iter().flatten().all(|&i| (i as usize) < corners_mm.len()));
        let mut last = [0i64; 3];
        let mut corners = Vec::with_capacity(3 * corners_mm.len());
        for c in corners_mm {
            for (last, x) in last.iter_mut().zip(c) {
                let now = (x / SKIN_STEP_MM).round() as i64;
                corners.push(now - *last);
                *last = now;
            }
        }
        let mut before = 0;
        let since = |&i: &u32| i64::from(i) - std::mem::replace(&mut before, i64::from(i));
        let triangles = triangles.iter().flatten().map(since).collect();
        self.links[link].skins.push(Skin { colour: colour.into(), corners, triangles });
    }

    /// Where every link stands in the world at a time, as a page works it out.
    pub fn poses(&self, seconds: f64) -> Vec<Pose> {
        let picture = (seconds / self.every).clamp(0.0, self.pictures.saturating_sub(1) as f64);
        let mut values = vec![[0.0; 7]; self.links.len()];
        for t in &self.tracks {
            values[t.link][t.value] = t.at(picture);
        }
        let mut out: Vec<Pose> = Vec::new();
        for (l, v) in self.links.iter().zip(values) {
            let moved = match l.moves {
                Moves::Not => Pose::NONE,
                Moves::About(axis) => Pose { at: [0.0; 3], turn: Turn::about(axis, v[0]) },
                Moves::Along(axis) => Pose::NONE.moved(scale(axis, v[0])),
                Moves::Free => {
                    out.push(Pose { at: [v[0], v[1], v[2]], turn: Turn::new([v[3], v[4], v[5], v[6]]).unwrap_or(Turn::NONE) });
                    continue;
                }
            };
            let inside = l.pose.carry(moved);
            out.push(l.parent.map_or(inside, |p| out[p].carry(inside)));
        }
        out
    }

    /// A page of its own in which one plays the film and turns the machine. It loads nothing.
    pub fn page(&self, title: &str) -> String {
        let title = title.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        // Inside a script element only `<` could end it.
        let data = serde_json::to_string(self).expect("a film is plain data").replace('<', "\\u003c");
        let mut parts = HTML.split("{{");
        let mut out = parts.next().unwrap_or_default().to_string();
        for part in parts {
            let (name, rest) = part.split_once("}}").unwrap_or((part, ""));
            out += match name {
                "title" => &title,
                "style" => STYLE,
                "data" => &data,
                "script" => PLAYER,
                _ => "",
            };
            out += rest;
        }
        out
    }
}

/// Copies `films` so that each link's [`Skin`]s are stored only in the first film, not once per film.
pub fn pack(films: &[&Film]) -> Vec<Film> {
    films
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let mut copy = (*f).clone();
            if i > 0 {
                for link in &mut copy.links {
                    link.skins.clear();
                }
            }
            copy
        })
        .collect()
}

impl Track {
    fn at(&self, picture: f64) -> f64 {
        between(&self.after, &self.by, picture) * STEP
    }
}

impl Curve {
    /// At a time counted in pictures.
    pub fn at(&self, picture: f64) -> f64 {
        between(&self.after, &self.by, picture) * self.step
    }
}

fn between(after: &[u32], by: &[i64], picture: f64) -> f64 {
    let (mut from, mut value) = (0u32, 0i64);
    for (i, (&after, &by)) in after.iter().zip(by).enumerate() {
        let to = from + after;
        if i > 0 && picture <= f64::from(to) {
            let share = (picture - f64::from(from)) / f64::from(after);
            return value as f64 + share * by as f64;
        }
        (from, value) = (to, value + by);
    }
    value as f64
}

fn track(link: usize, value: usize, v: &[f64]) -> Track {
    let (after, by) = moments(v, STEP, NEAR);
    Track { link, value, after, by }
}

/// Keeps the moments without which the line would leave the values by more than `near` (Douglas and Peucker).
/// Pictures since the moment before, steps since the value before.
fn moments(v: &[f64], step: f64, near: f64) -> (Vec<u32>, Vec<i64>) {
    let mut kept = vec![false; v.len()];
    let mut open = Vec::new();
    if !v.is_empty() {
        (kept[0], kept[v.len() - 1]) = (true, true);
        open.push((0, v.len() - 1));
    }
    while let Some((a, b)) = open.pop() {
        let line = |i: usize| v[a] + (v[b] - v[a]) * (i - a) as f64 / (b - a) as f64;
        let far = (a + 1..b).map(|i| ((v[i] - line(i)).abs(), i)).fold((near, 0), |m, x| if x.0 > m.0 { x } else { m });
        if far.1 > 0 {
            kept[far.1] = true;
            open.extend([(a, far.1), (far.1, b)]);
        }
    }
    let (mut after, mut by) = (Vec::new(), Vec::new());
    let mut last = (0, 0);
    for i in (0..v.len()).filter(|&i| kept[i]) {
        let now = (v[i] / step).round() as i64;
        after.push((i - last.0) as u32);
        by.push(now - last.1);
        last = (i, now);
    }
    (after, by)
}
