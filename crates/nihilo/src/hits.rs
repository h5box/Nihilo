//! Whether the links of a machine hit each other on the way that a scenario took. The simulator lets bodies pass through each
//! other; this looks at the recorded motion afterwards.

use crate::frame::Frame;
use nihilo_ir::machine::{JointKind, Machine, MachineScenario};
use nihilo_ir::solid::{Form, Pose};
use nihilo_ir::{Diag, Diags, Unit, format_si};
use nihilo_motion::machine::Moving;
use nihilo_motion::{Joint, space};
use nihilo_native::Motion;
use nihilo_solid::{Common, Hard, Mesh};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

/// Between two looks no point of a link goes farther. What is thinner can pass a corner of another unseen.
const STEP_MM: f64 = 2.0;
/// Solids that share less only touch: no print is more exact, and the triangles of two round ones differ by as much.
const DEEP_MM: f64 = 0.1;
/// How far the triangles lie from a solid.
const ERROR_MM: f64 = 0.02;
/// Farther from one recorded moment to the next is a way that nobody knows.
const GAP_MM: f64 = 5.0;
/// Of a list so many are named.
const NAMED: usize = 4;

type Ends = ([f64; 3], [f64; 3]);

struct Thing {
    /// Index in the links of the bodies.
    link: usize,
    /// Of the solid, or none if the link is one simple shape.
    name: String,
    hard: Hard,
    /// In the axes of the link.
    ends: Ends,
}

/// The links of a machine as what they are made of, and which of them must not meet.
pub struct Hits<'a> {
    m: &'a Machine,
    moving: &'a Moving,
    things: Vec<Thing>,
    /// Two of the things each.
    pairs: Vec<(usize, usize)>,
    /// What cannot be judged at all.
    pub notes: Diags,
}

/// Two links that hit each other.
struct Hit {
    pair: (usize, usize),
    seconds: f64,
    from_start: bool,
    deepest: Common,
    deepest_at: f64,
}

fn place(p: &space::Pose) -> Pose {
    Pose { at_mm: p.at.map(|v| v * 1e3), quat: p.turn.0 }
}

fn corners((low, high): Ends) -> impl Iterator<Item = [f64; 3]> {
    (0..8).map(move |i| [0, 1, 2].map(|k| if i >> k & 1 == 1 { high[k] } else { low[k] }))
}

/// The box around a box at its place.
fn around(ends: Ends, at: &Pose) -> Ends {
    corners(ends).map(|c| at.point(c)).fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), |(low, high), p| {
        ([0, 1, 2].map(|i| low[i].min(p[i])), [0, 1, 2].map(|i| high[i].max(p[i])))
    })
}

fn listed(all: &[String]) -> String {
    let more = all.len().saturating_sub(NAMED);
    let named = all[..all.len() - more].join(", ");
    if more > 0 { format!("{named} and {more} more") } else { named }
}

impl<'a> Hits<'a> {
    pub fn new(m: &'a Machine, moving: &'a Moving, frame: Option<&Frame>) -> Hits<'a> {
        let mut things = Vec::new();
        let mut bare = Vec::new();
        let mut meshes: BTreeMap<usize, Option<Mesh>> = BTreeMap::new();
        for (l, &link) in m.links.iter().zip(&moving.links) {
            let before = things.len();
            let mut put = |name: String, mesh: Mesh| {
                let hard = Hard::new(mesh);
                things.extend(hard.bounds().map(|ends| Thing { link, name, hard, ends }));
            };
            if let (Some(f), Some(body)) = (frame, &l.body) {
                for (which, at) in f.places(body) {
                    let mesh = meshes.entry(which).or_insert_with(|| f.solids[which].solid.mesh(ERROR_MM).ok());
                    if let Some(mesh) = mesh.clone() {
                        put(f.solids[which].spec.name.clone(), mesh.placed(&at));
                    }
                }
            } else {
                for (i, s) in l.shapes.iter().enumerate() {
                    let (what, mesh) = match &s.form {
                        Form::Box { low, high } => ("box", Mesh::block(*low, *high)),
                        Form::Cylinder { radius, height } => ("cylinder", Mesh::rod(*radius, *height, ERROR_MM)),
                        // The language has no words for these in a link.
                        Form::Prism { .. } | Form::Turned { .. } => continue,
                    };
                    let name = if l.shapes.len() > 1 { format!("{what} {}", i + 1) } else { String::new() };
                    put(name, mesh.placed(&s.at));
                }
            }
            if things.len() == before {
                bare.push(l.name.clone());
            }
        }
        let mut out = Hits { m, moving, things, pairs: Vec::new(), notes: Diags::default() };
        let apart = out.apart();
        for (i, a) in out.things.iter().enumerate() {
            let more = out.things.iter().enumerate().skip(i + 1);
            out.pairs.extend(more.filter(|(_, b)| apart.contains(&(a.link.min(b.link), a.link.max(b.link)))).map(|(j, _)| (i, j)));
        }
        if out.pairs.is_empty() {
            return out;
        }
        // Whoever draws two solids in one another means something else than that they hit each other there.
        let rest = out.places(&moving.bodies.at_start());
        let within: BTreeSet<(usize, usize)> = out.meetings(&rest).into_iter().map(|(pair, _)| pair).collect();
        out.pairs.retain(|p| !within.contains(p));
        if !within.is_empty() {
            let named: Vec<String> = within.iter().map(|p| out.named(*p)).collect();
            let text = format!("not judged: {}, which stand in each other while all joints are at rest", listed(&named));
            let help = "whether they hit each other while the machine moves, nobody says; move them apart in the source";
            out.notes.push(Diag::note("J026", text).help(help));
        }
        if !bare.is_empty() {
            let text = format!("not judged: {}, of which nobody says what shape it has", listed(&bare));
            out.notes.push(Diag::note("J026", text).help("give the link a `body`, a `box` or a `cylinder`, and `sim` tells what it hits"));
        }
        out
    }

    /// Links that must not meet: all but those that are rigid with each other or on both sides of one joint. Lower index first.
    fn apart(&self) -> BTreeSet<(usize, usize)> {
        let links = &self.moving.bodies.links;
        let mut rigid: Vec<usize> = Vec::new();
        for (i, l) in links.iter().enumerate() {
            rigid.push(match (&l.joint, l.parent) {
                (Joint::Fixed, Some(p)) => rigid[p],
                _ => i,
            });
        }
        let filled: BTreeSet<usize> = self.things.iter().map(|t| rigid[t.link]).collect();
        // A link without a shape between two joints stands for a joint that turns in two ways.
        let carrier = |mut group: usize| loop {
            group = rigid[links[group].parent?];
            if filled.contains(&group) || links[group].mass.kg > 0.0 {
                return Some(group);
            }
        };
        let mut out = BTreeSet::new();
        for a in 0..links.len() {
            for b in a + 1..links.len() {
                let (x, y) = (rigid[a], rigid[b]);
                if x != y && carrier(x) != Some(y) && carrier(y) != Some(x) {
                    out.insert((a, b));
                }
            }
        }
        out
    }

    fn named(&self, (a, b): (usize, usize)) -> String {
        let one = |i: usize| {
            let t = &self.things[i];
            let link = &self.moving.bodies.links[t.link].name;
            if t.name.is_empty() { link.clone() } else { format!("{} of {link}", t.name) }
        };
        format!("{} and {}", one(a), one(b))
    }

    fn places(&self, angles: &[f64]) -> Vec<Pose> {
        self.moving.bodies.poses(angles).iter().map(place).collect()
    }

    fn meet(&self, (a, b): (usize, usize), at: &[Pose]) -> Option<Common> {
        let (a, b) = (&self.things[a], &self.things[b]);
        a.hard.common(&at[a.link], &b.hard, &at[b.link]).filter(|c| c.thick_mm > DEEP_MM)
    }

    /// All pairs that stand in one another.
    fn meetings(&self, at: &[Pose]) -> Vec<((usize, usize), Common)> {
        let boxes: Vec<Ends> = self.things.iter().map(|t| around(t.ends, &at[t.link])).collect();
        let near = |(a, b): (usize, usize)| (0..3).all(|i| boxes[a].0[i] <= boxes[b].1[i] && boxes[b].0[i] <= boxes[a].1[i]);
        self.pairs.iter().filter(|p| near(**p)).filter_map(|p| Some((*p, self.meet(*p, at)?))).collect()
    }

    /// What hits what on the way that a scenario took.
    pub fn judge(&self, sc: &MachineScenario, motion: &Motion) -> Diags {
        let mut out = Diags::default();
        if self.pairs.is_empty() || motion.at.is_empty() {
            return out;
        }
        let angles = |i: usize| -> Vec<f64> { motion.links.iter().map(|t| t.angle[i]).collect() };
        // The box around each link, whose corners go farther than anything in it.
        let mut whole: BTreeMap<usize, Ends> = BTreeMap::new();
        for t in &self.things {
            let ends = whole.entry(t.link).or_insert(t.ends);
            *ends = ([0, 1, 2].map(|i| ends.0[i].min(t.ends.0[i])), [0, 1, 2].map(|i| ends.1[i].max(t.ends.1[i])));
        }
        let farthest = |a: &[Pose], b: &[Pose]| {
            let far = |p: [f64; 3], q: [f64; 3]| (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt();
            whole.iter().flat_map(|(l, ends)| corners(*ends).map(|c| far(a[*l].point(c), b[*l].point(c)))).fold(0.0, f64::max)
        };
        let mut hits: BTreeMap<(usize, usize), Hit> = BTreeMap::new();
        let mut widest = 0.0_f64;
        let mut looked = motion.at[0];
        let mut look = |seconds: f64, at: &[Pose]| {
            for (pair, c) in self.meetings(at) {
                let links = (self.things[pair.0].link, self.things[pair.1].link);
                let hit = hits.entry(links).or_insert_with(|| {
                    let mut hit = Hit { pair, seconds, from_start: seconds == motion.at[0], deepest: c, deepest_at: seconds };
                    let mut free = looked;
                    for _ in 0..if hit.from_start { 0 } else { 20 } {
                        let middle = f64::midpoint(free, hit.seconds);
                        let then: Vec<f64> = motion.links.iter().map(|t| motion.read_at(&t.angle, middle)).collect();
                        if self.meet(pair, &self.places(&then)).is_some() {
                            hit.seconds = middle;
                        } else {
                            free = middle;
                        }
                    }
                    hit
                });
                if c.thick_mm > hit.deepest.thick_mm {
                    (hit.deepest, hit.deepest_at) = (c, seconds);
                }
            }
            looked = seconds;
        };
        let mut last = self.places(&angles(0));
        look(motion.at[0], &last);
        // The moment before, and the one at which was last looked.
        let mut before = last.clone();
        for i in 1..motion.at.len() {
            let now = self.places(&angles(i));
            let gap = farthest(&before, &now);
            widest = widest.max(gap);
            if farthest(&last, &now) > STEP_MM {
                look(motion.at[i - 1], &before);
                last.clone_from(&before);
            }
            let steps = (gap / STEP_MM).ceil().max(1.0) as usize;
            for k in 1..steps {
                let then = motion.at[i - 1] + (motion.at[i] - motion.at[i - 1]) * k as f64 / steps as f64;
                let between: Vec<f64> = motion.links.iter().map(|t| motion.read_at(&t.angle, then)).collect();
                look(then, &self.places(&between));
            }
            if steps > 1 || i + 1 == motion.at.len() {
                look(motion.at[i], &now);
                last.clone_from(&now);
            }
            before = now;
        }
        let mut hits: Vec<Hit> = hits.into_values().collect();
        hits.sort_by(|a, b| a.seconds.total_cmp(&b.seconds).then(a.pair.cmp(&b.pair)));
        out.0.extend(hits.iter().map(|h| self.told(sc, motion, h)));
        if widest > GAP_MM {
            let text = format!("{}: something moves up to {widest:.0} mm from one recorded moment to the next", sc.name);
            let help = "between them the joints are taken to go on evenly: a hit on the way may be missing here";
            out.push(Diag::warning("J026", text).at_opt(sc.origin.as_ref()).help(help));
        }
        out
    }

    fn told(&self, sc: &MachineScenario, motion: &Motion, h: &Hit) -> Diag {
        let [a, b] = [h.pair.0, h.pair.1].map(|i| self.moving.bodies.links[self.things[i].link].name.as_str());
        let time = |s: f64| format_si(format!("{s:.4}").parse().unwrap_or(s), Unit::Second);
        let mut said = Vec::new();
        let mut joints = serde_json::Map::new();
        for (j, &link) in self.m.joints.iter().zip(&self.moving.joints).filter(|(j, _)| j.kind != JointKind::Fixed) {
            let value = motion.read_at(&motion.links[link].angle, h.seconds);
            said.push(match j.kind {
                JointKind::Slide => format!("{} {:.1}mm", j.name, value * 1e3),
                _ => format!("{} {:.1}deg", j.name, value.to_degrees()),
            });
            joints.insert(j.name.clone(), json!(value));
        }
        let when = if h.from_start { "from the start".into() } else { format!("at {}", time(h.seconds)) };
        let deep = h.deepest.thick_mm;
        let text = format!(
            "{}: {a} hits {b} {when}, with {}; {} go up to {deep:.1} mm into each other, at {}",
            sc.name,
            said.join(", "),
            self.named(h.pair),
            time(h.deepest_at)
        );
        let help = "bodies pass through each other here, so nothing after that would happen like this: give a joint a smaller `range`, take another way, or make a link shorter";
        let data = json!({
            "scenario": sc.name, "links": [a, b], "solids": [self.things[h.pair.0].name, self.things[h.pair.1].name],
            "at": h.seconds, "joints": joints, "deep_mm": deep, "deepest_at": h.deepest_at, "place_mm": h.deepest.at_mm,
        });
        Diag::error("J026", text).at_opt(sc.origin.as_ref()).about(a).about(b).help(help).data(data)
    }
}
