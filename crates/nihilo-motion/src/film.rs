//! A machine in motion, small enough for a page: the links once, and of every joint only the moments between
//! which it does not simply go on.

use crate::model::*;
use crate::space::*;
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
                l.pose.back().then(carrier.back().then(poses[i]))
            };
            let (moves, values) = match &l.joint {
                Joint::Fixed => (Moves::Not, Vec::new()),
                Joint::Hinge(a) => {
                    let mut last = 0.0;
                    let angle = |poses| {
                        let [w, x, y, z] = within(poses).turn.0;
                        let q = 2.0 * dot([x, y, z], a.along).atan2(w);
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
            links.push(Shown { name: l.name.clone(), parent: l.parent, pose: l.pose, moves, solids: l.solids.clone() });
        }
        Film { every, pictures: pictures.len(), links, around: b.around.clone(), tracks }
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
            let inside = l.pose.then(moved);
            out.push(l.parent.map_or(inside, |p| out[p].then(inside)));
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

impl Track {
    fn at(&self, picture: f64) -> f64 {
        let (mut from, mut value) = (0u32, 0i64);
        for (i, (&after, &by)) in self.after.iter().zip(&self.by).enumerate() {
            let to = from + after;
            if i > 0 && picture <= f64::from(to) {
                let share = (picture - f64::from(from)) / f64::from(after);
                return (value as f64 + share * by as f64) * STEP;
            }
            (from, value) = (to, value + by);
        }
        value as f64 * STEP
    }
}

/// Keeps the moments without which the line would leave the values by more than [`NEAR`] (Douglas and Peucker).
fn track(link: usize, value: usize, v: &[f64]) -> Track {
    let mut kept = vec![false; v.len()];
    let mut open = Vec::new();
    if !v.is_empty() {
        (kept[0], kept[v.len() - 1]) = (true, true);
        open.push((0, v.len() - 1));
    }
    while let Some((a, b)) = open.pop() {
        let line = |i: usize| v[a] + (v[b] - v[a]) * (i - a) as f64 / (b - a) as f64;
        let far = (a + 1..b).map(|i| ((v[i] - line(i)).abs(), i)).fold((NEAR, 0), |m, x| if x.0 > m.0 { x } else { m });
        if far.1 > 0 {
            kept[far.1] = true;
            open.extend([(a, far.1), (far.1, b)]);
        }
    }
    let mut out = Track { link, value, after: Vec::new(), by: Vec::new() };
    let mut last = (0, 0);
    for i in (0..v.len()).filter(|&i| kept[i]) {
        let now = (v[i] / STEP).round() as i64;
        out.after.push((i - last.0) as u32);
        out.by.push(now - last.1);
        last = (i, now);
    }
    out
}
