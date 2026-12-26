//! `nihilo motion --play`: a way that something else has worked out, on the bodies of a machine.

use crate::dressed::Wardrobe;
use crate::hits::Hits;
use crate::sim::with_boards;
use nihilo_ir::machine::{Joint, JointKind, Machine, MachineScenario};
use nihilo_ir::{Diag, Diags};
use nihilo_lang::Bodies;
use nihilo_motion::film::Film;
use nihilo_motion::machine::Moving;
use nihilo_motion::model;
use nihilo_motion::space::{Pose, Turn};
use nihilo_native::body::{Motion, Track};
use std::collections::BTreeMap;
use std::path::Path;

/// Seconds between two pictures of the film.
const PICTURE: f64 = 0.01;
/// Longer films do not fit into a page.
const LONGEST: f64 = 600.0;
/// What rounding of a recorded angle may take it beyond the end of a range, rad or m.
const ROUNDING: f64 = 1e-4;
/// How far from 1 the length of a recorded turn may be.
const LENGTH: f64 = 1e-2;
/// Where the base is, m, and how it is turned.
const BASE: [&str; 7] = ["base.x", "base.y", "base.z", "base.qw", "base.qx", "base.qy", "base.qz"];

/// A way as a file has it.
struct Way {
    motion: Motion,
    /// Of the base at each moment, if it moves.
    base: Option<Vec<Pose>>,
    /// Joints of which the file says nothing.
    still: Vec<String>,
}

/// What came of it.
pub struct Played {
    pub page: String,
    pub text: String,
    pub said: Diags,
    pub seconds: f64,
}

fn wrong(file: &str, what: impl std::fmt::Display, help: &str) -> Diag {
    Diag::error("J041", format!("{file}: {what}")).help(help)
}

/// The column of a joint's place.
fn place_of(j: &Joint) -> String {
    format!("{}.{}", j.name, if j.kind == JointKind::Slide { "position" } else { "angle" })
}

fn read(m: &Machine, moving: &Moving, file: &str, text: &str) -> Result<Way, Diag> {
    let columns = "the first line names the columns: `time` in seconds, `JOINT.angle` in radians or `JOINT.position` in metres, and for a base that \
                   moves base.x, y, z in metres and base.qw, qx, qy, qz, as in the motion.csv of `nihilo sim`";
    let mut lines = text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty());
    let names: Vec<&str> = lines.next().map(|(_, l)| l.split(',').map(str::trim).collect()).unwrap_or_default();
    let mut at: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, name) in names.iter().enumerate() {
        if at.insert(name, i).is_some() {
            return Err(wrong(file, format!("the column `{name}` is there twice"), columns));
        }
    }
    let joints = || m.joints.iter().zip(&moving.joints).filter(|(j, _)| j.kind != JointKind::Fixed);
    // What `sim` writes beside the places is read by nobody here.
    let beside = |name: &str| {
        name.rsplit_once('.').is_some_and(|(of, what)| ["speed", "torque", "force"].contains(&what) && joints().any(|(j, _)| j.name == of))
    };
    let known = |name: &str| name == "time" || BASE.contains(&name) || beside(name) || joints().any(|(j, _)| place_of(j) == name);
    if let Some(name) = names.iter().find(|n| !known(n)) {
        return Err(wrong(file, format!("the machine has nothing for the column `{name}`"), columns));
    }
    let Some(&time) = at.get("time") else { return Err(wrong(file, "there is no column `time`", columns)) };
    let base: Vec<usize> = BASE.iter().filter_map(|n| at.get(n).copied()).collect();
    if !base.is_empty() && base.len() < BASE.len() {
        return Err(wrong(file, "only some of the seven columns of the base are there", columns));
    }

    let mut motion = Motion { links: vec![Track::default(); moving.bodies.links.len()], ..Motion::default() };
    let mut poses = Vec::new();
    for (n, line) in lines {
        let n = n + 1;
        let cells: Vec<f64> = line.split(',').filter_map(|c| c.trim().parse().ok()).filter(|x: &f64| x.is_finite()).collect();
        if cells.len() != names.len() || line.split(',').count() != names.len() {
            let what = format!("line {n} does not have {} numbers", names.len());
            return Err(wrong(file, what, "one line for each moment, a number for each column, commas between them"));
        }
        if motion.at.last().is_some_and(|last| cells[time] <= *last) {
            return Err(wrong(file, format!("the time does not go on in line {n}"), "each line has to be later than the one before"));
        }
        motion.at.push(cells[time]);
        for (link, track) in motion.links.iter_mut().enumerate() {
            let own = joints().find(|(_, l)| **l == link).and_then(|(j, _)| at.get(place_of(j).as_str()));
            track.angle.push(own.map_or(0.0, |&i| cells[i]));
        }
        if let [x, y, z, turn @ ..] = &base[..] {
            let q: Vec<f64> = turn.iter().map(|i| cells[*i]).collect();
            let length = q.iter().map(|x| x * x).sum::<f64>().sqrt();
            let turn = Turn::new([q[0], q[1], q[2], q[3]]).filter(|_| (length - 1.0).abs() < LENGTH);
            let Some(turn) = turn else {
                let what = format!("the turn of the base in line {n} has the length {length:.3}, not 1");
                return Err(wrong(file, what, "base.qw, qx, qy, qz are a unit quaternion, w first"));
            };
            poses.push(Pose { at: [cells[*x], cells[*y], cells[*z]], turn });
        }
    }
    let (Some(first), Some(last)) = (motion.at.first().copied(), motion.at.last().copied()) else {
        return Err(wrong(file, "there is no moment in it", "one line for each moment, below that with the names"));
    };
    if last - first > LONGEST {
        return Err(wrong(
            file,
            format!("it takes {:.0} s", last - first),
            "ten minutes at the most fit into a film: cut out what matters",
        ));
    }
    let still = joints().filter(|(j, _)| !at.contains_key(place_of(j).as_str())).map(|(j, _)| j.name.clone()).collect();
    Ok(Way { motion, base: Some(poses).filter(|p| !p.is_empty()), still })
}

impl Way {
    /// Where the base is at any time: evenly on between two moments.
    fn base_at(&self, seconds: f64) -> Pose {
        let Some(base) = &self.base else { return Pose::NONE };
        let at = &self.motion.at;
        let next = at.partition_point(|t| *t < seconds).min(at.len() - 1);
        let before = next.saturating_sub(1);
        if before == next {
            return base[next];
        }
        let share = ((seconds - at[before]) / (at[next] - at[before])).clamp(0.0, 1.0);
        let (a, b) = (base[before], base[next]);
        let same = a.turn.0.iter().zip(b.turn.0).map(|(x, y)| x * y).sum::<f64>() >= 0.0;
        let mix = |x: f64, y: f64| x + (y - x) * share;
        let turn = [0, 1, 2, 3].map(|i| mix(a.turn.0[i], if same { b.turn.0[i] } else { -b.turn.0[i] }));
        Pose { at: [0, 1, 2].map(|i| mix(a.at[i], b.at[i])), turn: Turn::new(turn).unwrap_or(a.turn) }
    }

    /// J041: joints that are farther than their ranges allow.
    fn beyond(&self, m: &Machine, moving: &Moving, file: &str) -> Diags {
        let mut out = Diags::default();
        for (j, &link) in m.joints.iter().zip(&moving.joints).filter(|(j, _)| j.kind != JointKind::Fixed) {
            let range = &j.range;
            let over = |q: f64| (range.min - q).max(q - range.max);
            let all = &self.motion.links[link].angle;
            let Some(i) = (0..all.len()).max_by(|a, b| over(all[*a]).total_cmp(&over(all[*b])).then(b.cmp(a))) else { continue };
            if over(all[i]) <= ROUNDING {
                continue;
            }
            let shown = |q: f64| if j.kind == JointKind::Slide { format!("{:.1}mm", q * 1e3) } else { format!("{:.1}deg", q.to_degrees()) };
            let text = format!(
                "{file}: {} is at {} at {:.3} s, and its `range` is {}..{}",
                j.name,
                shown(all[i]),
                self.motion.at[i],
                shown(range.min),
                shown(range.max)
            );
            out.push(
                Diag::error("J041", text)
                    .at_opt(j.origin.as_ref())
                    .about(&*j.name)
                    .help("whoever works out the way needs the ranges of this machine: `nihilo motion` writes them into its MJCF and URDF"),
            );
        }
        out
    }
}

/// Plays what the file says: a film, and what hits what on the way.
pub fn play(m: &Machine, moving: &Moving, bodies: Option<&Bodies>, path: &Path) -> Result<Played, Diags> {
    let file = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    let text = std::fs::read_to_string(path).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", path.display())))?;
    let way = read(m, moving, &file, &text)?;
    let mut said = way.beyond(m, moving, &file);

    let hits = Hits::new(m, moving, bodies);
    said.extend(Diags(hits.notes.0.clone()));
    let (first, last) = (way.motion.at[0], way.motion.at[way.motion.at.len() - 1]);
    let scenario = MachineScenario {
        name: file.clone(),
        duration: last - first,
        ambient_c: 25.0,
        pose: BTreeMap::new(),
        steps: Vec::new(),
        expects: Vec::new(),
        origin: None,
    };
    said.extend(hits.judge(&scenario, &way.motion));

    let mut whole = moving.bodies.clone();
    if way.base.is_some() {
        // The first of the bodies is the base.
        whole.links[0].joint = model::Joint::Free;
        whole.links[0].pose = Pose::NONE;
    }
    let count = ((last - first) / PICTURE).round() as usize + 1;
    let pictures: Vec<Vec<Pose>> = (0..count)
        .map(|i| {
            let now = (first + i as f64 * PICTURE).min(last);
            let angles: Vec<f64> = way.motion.links.iter().map(|t| way.motion.read_at(&t.angle, now)).collect();
            let base = way.base_at(now);
            moving.bodies.poses(&angles).into_iter().map(|p| base.carry(p)).collect()
        })
        .collect();
    let dressed = Wardrobe::new(m, moving, bodies);
    let film = with_boards(m, moving, &dressed, Film::new(&whole, PICTURE, &pictures));
    let page = Film { shapes: dressed.shapes.clone(), ..film }.page(&format!("{} {file}", m.name));

    let mut text = format!(
        "  {file}: {:.2} s, {} moments, the base {}\n",
        last - first,
        way.motion.at.len(),
        if way.base.is_some() { "moves" } else { "stands still" }
    );
    if !way.still.is_empty() {
        text += &format!("  at 0, for the file says nothing of them: {}\n", way.still.join(", "));
    }
    text += "  not looked at: whether anything meets the ground or what stands around\n";
    text += &dressed.told();
    Ok(Played { page, text, said, seconds: last - first })
}
