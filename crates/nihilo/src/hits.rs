//! Whether the links of a machine hit each other on the way that a scenario took. The simulator lets bodies pass through each
//! other; this looks at the recorded motion afterwards.

use nihilo_ir::assembly::{AssemblySpec, Step};
use nihilo_ir::machine::{JointKind, Machine, MachineScenario};
use nihilo_ir::math::Exact as _;
use nihilo_ir::solid::{Form, Pose, SolidSpec};
use nihilo_ir::{Diag, Diags, Unit, format_si};
use nihilo_lab::kept::{self, Kept};
use nihilo_lang::Bodies;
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
/// How far the triangles of a film may lie from a solid: coarse enough to keep a page small.
pub const SKIN_ERROR_MM: f64 = 0.3;
/// Farther from one recorded moment to the next is a way that nobody knows.
const GAP_MM: f64 = 5.0;
/// Two links on one joint that hit each other so close to rest were not drawn to be compared.
const DRAWN_DEG: f64 = 1.0;
const DRAWN_MM: f64 = 1.0;
/// Of a list so many are named.
const NAMED: usize = 4;

type Ends = ([f64; 3], [f64; 3]);

/// One solid of a link in the link's own frame, ready for [`nihilo_motion::film::Film::dress`].
pub struct SkinMesh {
    pub link: usize,
    pub colour: String,
    pub mesh: Mesh,
}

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
    /// Coarser meshes for films, built alongside `things` when requested.
    skins: Vec<SkinMesh>,
    /// Two of the things each.
    pairs: Vec<(usize, usize)>,
    /// The same for two links on one joint: made to be in one another there, but not to hit each other elsewhere.
    joined: Vec<(usize, usize)>,
    /// What stands in each other at rest or as good as, and links without a shape: not compared.
    skipped: Vec<String>,
    /// What cannot be judged at all.
    pub notes: Diags,
}

/// Two links that hit each other.
struct Hit {
    pair: (usize, usize),
    seconds: f64,
    from_start: bool,
    place_mm: [f64; 3],
    deep_mm: f64,
    deepest_at: f64,
}

/// How far a joint gets one way, rad or m.
struct Reach {
    /// Of its range.
    end: f64,
    /// Up to here nothing is in the way.
    free: f64,
    hit: Option<Block>,
}

struct Block {
    pair: (usize, usize),
    from: f64,
    deep_mm: f64,
    deepest: f64,
    /// Where it is free again.
    until: Option<f64>,
}

/// What [`Hits::ranges`] says about a machine, and what it did not look at, from an earlier run if nothing has changed that
/// it reads.
pub fn ranges(m: &Machine, bodies: Option<&Bodies>) -> (Diags, String) {
    if m.joints.iter().all(|j| j.kind == JointKind::Fixed) {
        return Default::default();
    }
    let look = || {
        let (moving, _) = Moving::new(m, |_| None);
        let hits = Hits::new(m, &moving, bodies);
        let mut text = String::new();
        if !hits.skipped.is_empty() {
            text = format!(
                "  not looked at: what a joint can reach with {}: in each other at rest, or without a shape\n",
                listed(&hits.skipped)
            );
        }
        (hits.ranges(), text)
    };
    let Some(b) = bodies else { return look() };
    let store = Kept::new(&b.project, "ranges");
    let parts = [kept::without_places(&(&m.links, &m.joints)), kept::without_places(&(&b.solids, &b.assemblies))];
    let name = kept::name(&parts.each_ref().map(String::as_str));
    let (mut found, text): (Diags, String) = store.get(&name).unwrap_or_else(|| {
        let found = look();
        store.put(&name, &found);
        found
    });
    // The line of a joint may have moved since.
    for d in found.0.iter_mut().filter(|d| d.code == "J028") {
        d.span = m.joints.iter().find(|j| d.data["joint"] == *j.name).and_then(|j| j.origin.clone());
    }
    (found, text)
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

/// The solids of a body, each by its name and in the axes of the body. Whether they can be put together like this is for `check`
/// to say, which takes much longer. Screws are not among them.
fn solids_of(name: &str, all: &[AssemblySpec]) -> Vec<(String, Pose)> {
    // An assembly comes after those that are put into it.
    let Some(i) = all.iter().position(|a| a.name == name) else { return vec![(name.into(), Pose::default())] };
    let puts = all[i].steps.iter().filter_map(|s| if let Step::Put(p) = s { Some(p) } else { None });
    puts.flat_map(|p| {
        let own = solids_of(&p.what, &all[..i]);
        p.places.iter().flat_map(move |at| own.clone().into_iter().map(|(name, inner)| (name, inner.then(at))))
    })
    .collect()
}

/// The farthest way of any corner from one place to another.
fn farthest(whole: &BTreeMap<usize, Ends>, a: &[Pose], b: &[Pose]) -> f64 {
    let far = |p: [f64; 3], q: [f64; 3]| (0..3).map(|i| (p[i] - q[i]).powi_(2)).sum::<f64>().sqrt();
    whole.iter().flat_map(|(l, ends)| corners(*ends).map(|c| far(a[*l].point(c), b[*l].point(c)))).fold(0.0, f64::max)
}

fn listed(all: &[String]) -> String {
    let more = all.len().saturating_sub(NAMED);
    let named = all[..all.len() - more].join(", ");
    if more > 0 { format!("{named} and {more} more") } else { named }
}

fn solid_colour(spec: &SolidSpec) -> String {
    if let Some(c) = nihilo_ir::Rgb::parse(&spec.color) {
        return format!("#{:02x}{:02x}{:02x}", c.0[0], c.0[1], c.0[2]);
    }
    if !spec.bought.is_empty() {
        return "#2e333b".into();
    }
    match spec.material.as_str() {
        "6061" | "7075" | "5052" => "#b4bcc6".into(),
        "304" | "4140" | "DC01" | "steel" => "#8b939d".into(),
        "PA12" | "CF-PA" => "#464b54".into(),
        "PETG" => "#3b6e8c".into(),
        "PLA" => "#5b7382".into(),
        "ABS" | "ASA" => "#565a62".into(),
        _ => "#68707a".into(),
    }
}

impl<'a> Hits<'a> {
    pub fn new<'b>(m: &'a Machine, moving: &'a Moving, bodies: Option<&'b Bodies>) -> Hits<'a> {
        Self::build(m, moving, bodies, false)
    }

    /// Also prepares coarser meshes ([`SKIN_ERROR_MM`]) for dressing films.
    pub fn with_skins<'b>(m: &'a Machine, moving: &'a Moving, bodies: Option<&'b Bodies>) -> Hits<'a> {
        Self::build(m, moving, bodies, true)
    }

    pub fn skins(&self) -> &[SkinMesh] {
        &self.skins
    }

    fn build<'b>(m: &'a Machine, moving: &'a Moving, bodies: Option<&'b Bodies>, with_skins: bool) -> Hits<'a> {
        let mut things = Vec::new();
        let mut skins = Vec::new();
        let mut bare = Vec::new();
        let within = |body: &String| bodies.map(|b| solids_of(body, &b.assemblies)).unwrap_or_default();
        let wanted: BTreeSet<String> = m.links.iter().filter_map(|l| l.body.as_ref()).flat_map(within).map(|(name, _)| name).collect();
        // To build one takes up to a second, and it rarely changes.
        let kept = bodies.map_or_else(Kept::nowhere, |b| Kept::new(&b.project, "triangles"));
        struct BuiltMesh {
            fine: Mesh,
            skin: Option<(String, Mesh)>,
        }
        let made: BTreeMap<&str, BuiltMesh> = std::thread::scope(|s| {
            let specs = bodies.iter().flat_map(|b| &b.solids).filter(|s| wanted.contains(&s.name));
            let kept = &kept;
            let one = move |spec: &'b SolidSpec| {
                let spec_key = kept::without_places(spec);
                let name = kept::name(&[&spec_key]);
                let skin_tol = format!("{SKIN_ERROR_MM}");
                let skin_name = kept::name(&[&spec_key, &skin_tol]);
                let fine: Option<Mesh> = kept.get(&name).map(|(corners, triangles)| Mesh { corners, triangles });
                let coarse: Option<Mesh> =
                    with_skins.then(|| kept.get(&skin_name).map(|(corners, triangles)| Mesh { corners, triangles })).flatten();
                let (fine, coarse) = match (fine, coarse, with_skins) {
                    (Some(f), Some(c), true) => (f, Some(c)),
                    (Some(f), None, false) => (f, None),
                    (f, c, _) => {
                        let solid = nihilo_solid::build(spec).ok()?;
                        let fine = match f {
                            Some(m) => m,
                            None => {
                                let m = solid.mesh(ERROR_MM).ok()?;
                                kept.put(&name, &(&m.corners, &m.triangles));
                                m
                            }
                        };
                        let coarse = if with_skins {
                            Some(match c {
                                Some(m) => m,
                                None => {
                                    let m = solid.mesh(SKIN_ERROR_MM).ok()?;
                                    kept.put(&skin_name, &(&m.corners, &m.triangles));
                                    m
                                }
                            })
                        } else {
                            None
                        };
                        (fine, coarse)
                    }
                };
                let skin = coarse.map(|m| (solid_colour(spec), m));
                Some((spec.name.as_str(), BuiltMesh { fine, skin }))
            };
            let running: Vec<_> = specs.map(|spec| s.spawn(move || one(spec))).collect();
            let all = running.into_iter().map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e)));
            all.flatten().collect()
        });
        for (l, &link) in m.links.iter().zip(&moving.links) {
            let before = things.len();
            let mut put = |name: String, mesh: Mesh| {
                let hard = Hard::new(mesh);
                things.extend(hard.bounds().map(|ends| Thing { link, name, hard, ends }));
            };
            if let Some(body) = &l.body {
                for (name, at) in within(body) {
                    if let Some(built) = made.get(name.as_str()) {
                        put(name, built.fine.clone().placed(&at));
                        if let Some((colour, coarse)) = &built.skin {
                            skins.push(SkinMesh { link, colour: colour.clone(), mesh: coarse.clone().placed(&at) });
                        }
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
        let mut notes = Diags::default();
        let lost: Vec<String> = wanted.into_iter().filter(|name| !made.contains_key(name.as_str())).collect();
        if !lost.is_empty() {
            let text = format!("not judged: {}, of which no solid can be made", listed(&lost));
            notes.push(Diag::warning("J026", text).help("`nihilo solids` tells what is wrong with it"));
        }
        let mut out = Hits { m, moving, things, skins, pairs: Vec::new(), joined: Vec::new(), skipped: Vec::new(), notes };
        let [apart, joined] = out.apart();
        let of = |among: &BTreeSet<(usize, usize)>| {
            let mut pairs = Vec::new();
            for (i, a) in out.things.iter().enumerate() {
                let more = out.things.iter().enumerate().skip(i + 1);
                pairs.extend(more.filter(|(_, b)| among.contains(&(a.link.min(b.link), a.link.max(b.link)))).map(|(j, _)| (i, j)));
            }
            pairs
        };
        (out.pairs, out.joined) = (of(&apart), of(&joined));
        if out.pairs.is_empty() && out.joined.is_empty() {
            return out;
        }
        // Whoever draws two solids in one another means something else than that they hit each other there.
        let rest = out.places(&moving.bodies.at_start());
        let within: BTreeSet<(usize, usize)> = out.meetings(&out.pairs, &rest).into_iter().map(|(pair, _)| pair).collect();
        out.pairs.retain(|p| !within.contains(p));
        // A shaft in its hub is meant to be there.
        let mut hubs: BTreeSet<(usize, usize)> = out.meetings(&out.joined, &rest).into_iter().map(|(pair, _)| pair).collect();
        // And two boxes that touch where the joint is were drawn to show what turns, not how it is made.
        for (j, &link) in m.joints.iter().zip(&moving.joints).filter(|(j, _)| j.kind != JointKind::Fixed) {
            let little = if j.kind == JointKind::Slide { DRAWN_MM * 1e-3 } else { DRAWN_DEG.to_radians() };
            for way in [-little, little] {
                let mut angles = moving.bodies.at_start();
                angles[link] += way;
                hubs.extend(out.meetings(&out.joined, &out.places(&angles)).into_iter().map(|(pair, _)| pair));
            }
        }
        out.joined.retain(|p| !hubs.contains(p));
        out.skipped = within.iter().chain(&hubs).map(|p| out.named(*p)).chain(bare.iter().cloned()).collect();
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

    /// Links that must not meet: all but those that are rigid with each other or on both sides of one joint; and those on both
    /// sides of one. Lower index first.
    fn apart(&self) -> [BTreeSet<(usize, usize)>; 2] {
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
        let (mut out, mut joined) = (BTreeSet::new(), BTreeSet::new());
        for a in 0..links.len() {
            for b in a + 1..links.len() {
                let (x, y) = (rigid[a], rigid[b]);
                if x == y {
                    continue;
                }
                let across = carrier(x) == Some(y) || carrier(y) == Some(x);
                (if across { &mut joined } else { &mut out }).insert((a, b));
            }
        }
        [out, joined]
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

    /// Those of the pairs that stand in one another.
    fn meetings(&self, pairs: &[(usize, usize)], at: &[Pose]) -> Vec<((usize, usize), Common)> {
        let boxes: Vec<Ends> = self.things.iter().map(|t| around(t.ends, &at[t.link])).collect();
        let near = |(a, b): (usize, usize)| (0..3).all(|i| boxes[a].0[i] <= boxes[b].1[i] && boxes[b].0[i] <= boxes[a].1[i]);
        pairs.iter().filter(|p| near(**p)).filter_map(|p| Some((*p, self.meet(*p, at)?))).collect()
    }

    /// The box around each link, whose corners go farther than anything in it.
    fn whole(&self) -> BTreeMap<usize, Ends> {
        let mut whole: BTreeMap<usize, Ends> = BTreeMap::new();
        for t in &self.things {
            let ends = whole.entry(t.link).or_insert(t.ends);
            *ends = ([0, 1, 2].map(|i| ends.0[i].min(t.ends.0[i])), [0, 1, 2].map(|i| ends.1[i].max(t.ends.1[i])));
        }
        whole
    }

    /// Whether the source promises angles that a joint cannot reach: each is turned from one end of its range to the other while all
    /// others are at rest, and then two at a time stand at their ends.
    pub fn ranges(&self) -> Diags {
        let turning: Vec<usize> = (0..self.m.joints.len()).filter(|j| self.m.joints[*j].kind != JointKind::Fixed).collect();
        let all: Vec<[Reach; 2]> = std::thread::scope(|s| {
            let running: Vec<_> = turning.iter().map(|&j| s.spawn(move || [-1.0, 1.0].map(|way| self.turned(j, way)))).collect();
            running.into_iter().map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
        });
        let mut out = Diags(turning.iter().zip(&all).filter_map(|(&j, reach)| self.promised(j, reach)).collect());
        let ends = |i: usize| all[i].each_ref().map(|r| (turning[i], r.free));
        let mut seen = Vec::new();
        for a in 0..turning.len() {
            for b in a + 1..turning.len() {
                for (first, second) in ends(a).into_iter().flat_map(|x| ends(b).map(|y| (x, y))) {
                    let mut angles = self.moving.bodies.at_start();
                    for (j, value) in [first, second] {
                        angles[self.moving.joints[j]] = value;
                    }
                    let at = self.places(&angles);
                    let met = [&self.pairs, &self.joined]
                        .iter()
                        .flat_map(|p| self.meetings(p, &at))
                        .max_by(|x, y| x.1.thick_mm.total_cmp(&y.1.thick_mm));
                    seen.extend(met.map(|(pair, c)| {
                        let of = |(j, value): (usize, f64)| format!("{} {}", self.m.joints[j].name, self.shown(j, value));
                        format!("{} and {}: {}, {:.1} mm deep", of(first), of(second), self.named(pair), c.thick_mm)
                    }));
                }
            }
        }
        if !seen.is_empty() {
            let text =
                format!("two joints at the ends of their ranges, all others at rest, and links stand in each other: {}", listed(&seen));
            let help = "each joint alone is free there, so no `range` helps: the firmware or the computer that leads has to keep out of these poses; \
                        `sim` tells for the way of a scenario";
            out.push(Diag::note("J028", text).help(help));
        }
        out
    }

    fn shown(&self, joint: usize, value: f64) -> String {
        let (scale, unit) = if self.m.joints[joint].kind == JointKind::Slide { (1e3, "mm") } else { (180.0 / std::f64::consts::PI, "deg") };
        format!("{}{unit}", (value * scale * 10.0).round() / 10.0 + 0.0)
    }

    /// Turns one joint from rest to the end of its range.
    fn turned(&self, joint: usize, way: f64) -> Reach {
        let link = self.moving.joints[joint];
        let start = self.moving.bodies.at_start();
        let from = start[link];
        let range = self.moving.bodies.links[link].joint.axis().and_then(|a| a.range);
        let end = match range {
            Some((low, high)) => {
                if way < 0.0 {
                    low
                } else {
                    high
                }
            }
            None if self.m.joints[joint].kind == JointKind::Slide => from,
            None => way * std::f64::consts::PI,
        };
        let mut reach = Reach { end, free: end, hit: None };
        // Only what is on different sides of the joint moves against each other.
        let links = &self.moving.bodies.links;
        let mut moved = vec![false; links.len()];
        for i in 0..links.len() {
            moved[i] = i == link || links[i].parent.is_some_and(|p| moved[p]);
        }
        let across = |p: &&(usize, usize)| moved[self.things[p.0].link] != moved[self.things[p.1].link];
        let pairs: Vec<(usize, usize)> = self.pairs.iter().chain(&self.joined).filter(across).copied().collect();
        let place = |value: f64| {
            let mut angles = start.clone();
            angles[link] = value;
            self.places(&angles)
        };
        let mut whole = self.whole();
        whole.retain(|l, _| moved[*l]);
        // How far a point goes at most for one radian or one metre, and so how many looks it takes.
        let small = 1e-3;
        let fast = farthest(&whole, &place(from), &place(from + small)) / small;
        let steps = ((end - from).abs() * fast / STEP_MM).ceil().max(1.0) as usize;
        if pairs.is_empty() || end == from {
            return reach;
        }
        let mut last = from;
        for k in 1..=steps {
            let value = from + (end - from) * k as f64 / steps as f64;
            let met = self.meetings(&pairs, &place(value)).into_iter().max_by(|x, y| x.1.thick_mm.total_cmp(&y.1.thick_mm));
            match (&mut reach.hit, met) {
                (None, Some((pair, c))) => {
                    let (mut free, mut hit, mut first) = (last, value, pair);
                    for _ in 0..20 {
                        let middle = f64::midpoint(free, hit);
                        match self.meetings(&pairs, &place(middle)).first() {
                            Some(m) => (hit, first) = (middle, m.0),
                            None => free = middle,
                        }
                    }
                    reach.free = free;
                    reach.hit = Some(Block { pair: first, from: hit, deep_mm: c.thick_mm, deepest: value, until: None });
                }
                (Some(h), Some((_, c))) => {
                    if h.until.is_none() && c.thick_mm > h.deep_mm {
                        (h.deep_mm, h.deepest) = (c.thick_mm, value);
                    }
                }
                (Some(h), None) => h.until = h.until.or(Some(value)),
                (None, None) => {}
            }
            last = value;
        }
        reach
    }

    /// The error, if one end or both cannot be reached.
    fn promised(&self, joint: usize, reach: &[Reach; 2]) -> Option<Diag> {
        let j = &self.m.joints[joint];
        let mut said = Vec::new();
        let mut about = BTreeSet::new();
        let mut data = Vec::new();
        for r in reach {
            let Some(h) = &r.hit else { continue };
            let [a, b] = [h.pair.0, h.pair.1].map(|i| self.moving.bodies.links[self.things[i].link].name.as_str());
            about.extend([a, b]);
            let until = h.until.map_or(String::new(), |u| format!(", and is free again only at {}", self.shown(joint, u)));
            said.push(format!(
                "on its way to {} {a} hits {b} from {} on: {} meet first, up to {:.1} mm deep at {}{until}",
                self.shown(joint, r.end),
                self.shown(joint, h.from),
                self.named(h.pair),
                h.deep_mm,
                self.shown(joint, h.deepest)
            ));
            data.push(
                json!({ "end": r.end, "from": h.from, "links": [a, b], "deep_mm": h.deep_mm, "deepest_at": h.deepest, "until": h.until }),
            );
        }
        if said.is_empty() {
            return None;
        }
        // To the next whole degree or millimetre before it.
        let (scale, unit) = if j.kind == JointKind::Slide { (1e3, "mm") } else { (180.0 / std::f64::consts::PI, "deg") };
        let free = |r: &Reach| if r.hit.is_some() { (r.free * scale).trunc() } else { (r.end * scale * 1e6).round() / 1e6 } + 0.0;
        let help = format!(
            "with all other joints at rest `range {}{unit}..{}{unit}` is free; or change the shape of one of the two",
            free(&reach[0]),
            free(&reach[1])
        );
        let text = format!("{} cannot go as far as its `range` says: {}", j.name, said.join("; and "));
        let mut d =
            Diag::error("J028", text).at_opt(j.origin.as_ref()).about(&*j.name).help(help).data(json!({ "joint": j.name, "ends": data }));
        for link in about {
            d = d.about(link);
        }
        Some(d)
    }

    /// What hits what on the way that a scenario took.
    pub fn judge(&self, sc: &MachineScenario, motion: &Motion) -> Diags {
        let mut out = Diags::default();
        if self.pairs.is_empty() || motion.at.is_empty() {
            return out;
        }
        let angles = |i: usize| -> Vec<f64> { motion.links.iter().map(|t| t.angle[i]).collect() };
        let whole = self.whole();
        let farthest = |a: &[Pose], b: &[Pose]| farthest(&whole, a, b);
        let mut hits: BTreeMap<(usize, usize), Hit> = BTreeMap::new();
        let mut widest = 0.0_f64;
        let mut looked = motion.at[0];
        let mut look = |seconds: f64, at: &[Pose]| {
            for (pair, c) in self.meetings(&self.pairs, at) {
                let links = (self.things[pair.0].link, self.things[pair.1].link);
                let hit = hits.entry(links).or_insert_with(|| {
                    let mut hit = Hit {
                        pair,
                        seconds,
                        from_start: seconds == motion.at[0],
                        place_mm: c.at_mm,
                        deep_mm: c.thick_mm,
                        deepest_at: seconds,
                    };
                    let mut free = looked;
                    for _ in 0..if hit.from_start { 0 } else { 20 } {
                        let middle = f64::midpoint(free, hit.seconds);
                        let then: Vec<f64> = motion.links.iter().map(|t| motion.read_at(&t.angle, middle)).collect();
                        if let Some(c) = self.meet(pair, &self.places(&then)) {
                            (hit.seconds, hit.place_mm) = (middle, c.at_mm);
                        } else {
                            free = middle;
                        }
                    }
                    hit
                });
                if c.thick_mm > hit.deep_mm {
                    (hit.deep_mm, hit.deepest_at) = (c.thick_mm, seconds);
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
        let text = format!(
            "{}: {a} hits {b} {when}, with {}; {} meet first; what the links share is up to {:.1} mm thick, at {}",
            sc.name,
            said.join(", "),
            self.named(h.pair),
            h.deep_mm,
            time(h.deepest_at)
        );
        let help = "bodies pass through each other here, so nothing after that would happen like this: give a joint a smaller `range`, take another way, or make a link shorter";
        let data = json!({
            "scenario": sc.name, "links": [a, b], "solids": [self.things[h.pair.0].name, self.things[h.pair.1].name],
            "at": h.seconds, "joints": joints, "deep_mm": h.deep_mm, "deepest_at": h.deepest_at, "place_mm": h.place_mm,
        });
        Diag::error("J026", text).at_opt(sc.origin.as_ref()).about(a).about(b).help(help).data(data)
    }
}
