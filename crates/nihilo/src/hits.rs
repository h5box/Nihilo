//! Whether the links of a machine hit each other on the way that a scenario took. The simulator lets bodies pass through each
//! other; this looks at the recorded motion afterwards.

use crate::made_by::RANGES;
use nihilo_ir::assembly::{AssemblySpec, Step};
use nihilo_ir::machine::{JointKind, Machine, MachineScenario, Object};
use nihilo_ir::math::Exact as _;
use nihilo_ir::solid::{Form, Pose, SolidSpec};
use nihilo_ir::{Diag, Diags, Unit, format_si};
use nihilo_lab::kept::{self, Kept};
use nihilo_lang::Bodies;
use nihilo_motion::machine::Moving;
use nihilo_motion::{Joint, space};
use nihilo_native::Motion;
use nihilo_solid::{Bar, Common, Hard, Mesh};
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
/// Two links on one joint that hit each other so close to rest were not drawn to be compared.
const DRAWN_DEG: f64 = 1.0;
const DRAWN_MM: f64 = 1.0;
/// So much farther from the axis than at rest two shapes may lie in each other: what a designer leaves for the print.
const SOCKET_MM: f64 = 1.0;
/// 1 - cos 22.5 degrees: so much of its radius a cylinder that lies on eight corners stands in what it lies on.
const OCTAGON: f64 = 0.0762;
/// Of a list so many are named.
const NAMED: usize = 4;

type Ends = ([f64; 3], [f64; 3]);

struct Thing {
    /// Index in the links of the bodies; the number behind the last is the world, where the scene stands.
    link: usize,
    /// If it is of the scene: index in what stands there.
    still: Option<usize>,
    /// The block of the bodies that it is, which pads touch.
    block: Option<usize>,
    /// mm by which it may stand in something flat: of a cylinder that lies, and touches only with the corners of an octagon.
    flat_mm: f64,
    /// Of the solid, or none if the link is one simple shape.
    name: String,
    /// Its shape is from a file.
    skin: bool,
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
    /// The same for two links on one joint: made to be in one another there, but not to hit each other elsewhere.
    joined: Vec<(usize, usize)>,
    /// Shapes from files that stand in each other at rest: two with none of a third between them, as a thigh in its hip, and others.
    nested: Vec<(usize, usize)>,
    crossed: Vec<(usize, usize)>,
    /// What moves against the scene, and what of it, still or loose: each a pair as above.
    around: Vec<(usize, usize)>,
    /// What stands in each other at rest or as good as, and links without a shape: not compared.
    skipped: Vec<String>,
    /// What cannot be judged at all.
    pub notes: Diags,
    /// Loose things that begin within something.
    in_each_other: Diags,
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
    /// A rod that does not let it go farther than `free`, if that ends its way.
    short: Option<usize>,
}

struct Block {
    pair: (usize, usize),
    /// Of two that lie in each other at rest: so far from the axis they do there, mm.
    socket: Option<f64>,
    from: f64,
    deep_mm: f64,
    deepest: f64,
    /// Where it is free again.
    until: Option<f64>,
}

/// What [`Hits::ranges`] says about a machine, and what it did not look at, from an earlier run if nothing has changed that
/// it reads.
pub fn ranges(m: &Machine, bodies: Option<&Bodies>) -> (Diags, String) {
    if m.joints.iter().all(|j| j.kind == JointKind::Fixed) && m.loose_things().is_empty() {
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
    let store = Kept::made_by(b.project.build_dir(), "ranges", RANGES);
    let parts = [kept::without_places(&(&m.links, &m.joints, &m.scene)), kept::without_places(&(&b.solids, &b.assemblies))];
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

pub fn place(p: &space::Pose) -> Pose {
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
pub fn solids_of(name: &str, all: &[AssemblySpec]) -> Vec<(String, Pose)> {
    solids_and_skins(name, all).into_iter().map(|s| (s.name, s.pose)).collect()
}

/// See [`solids_of`].
#[derive(Clone)]
pub struct Piece {
    pub name: String,
    pub pose: Pose,
    /// It is what is seen from outside, by the `skin` of an assembly.
    pub skin: bool,
    /// What it is called in the assembly: `left.Shell`; nothing if it is all of it.
    path: String,
}

pub fn solids_and_skins(name: &str, all: &[AssemblySpec]) -> Vec<Piece> {
    // An assembly comes after those that are put into it.
    let Some(i) = all.iter().position(|a| a.name == name) else {
        return vec![Piece { name: name.into(), pose: Pose::default(), skin: false, path: String::new() }];
    };
    let of = all[i].skin.as_ref().map_or(&[][..], |s| &s.of);
    let puts = all[i].steps.iter().filter_map(|s| if let Step::Put(p) = s { Some(p) } else { None });
    puts.flat_map(|p| {
        let own = solids_and_skins(&p.what, &all[..i]);
        p.places.iter().flat_map(move |at| {
            own.clone().into_iter().map(move |s| {
                let path = if s.path.is_empty() { p.name.clone() } else { format!("{}.{}", p.name, s.path) };
                let named = |n: &String| path.strip_prefix(n.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
                Piece { skin: s.skin || of.iter().any(named), pose: s.pose.then(at), name: s.name, path }
            })
        })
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

/// The shape and what it is called. The language has no words for the others in a link.
fn simple(form: &Form) -> Option<(&'static str, Mesh)> {
    match form {
        Form::Box { low, high } => Some(("box", Mesh::block(*low, *high))),
        Form::Cylinder { radius, height } => Some(("cylinder", Mesh::rod(*radius, *height, ERROR_MM))),
        Form::Prism { .. } | Form::Turned { .. } => None,
    }
}

impl<'a> Hits<'a> {
    pub fn new<'b>(m: &'a Machine, moving: &'a Moving, bodies: Option<&'b Bodies>) -> Hits<'a> {
        let given: BTreeSet<&str> =
            (bodies.iter().flat_map(|b| &b.solids)).filter(|s| s.drawn().is_some() && s.stock.is_none()).map(|s| s.name.as_str()).collect();
        let mut things = Vec::new();
        let mut bare = Vec::new();
        let within = |body: &String| bodies.map(|b| solids_of(body, &b.assemblies)).unwrap_or_default();
        let wanted: BTreeSet<String> = m.links.iter().filter_map(|l| l.body.as_ref()).flat_map(within).map(|(name, _)| name).collect();
        // To build one takes up to a second, and it rarely changes.
        let kept = bodies.map_or_else(Kept::nowhere, |b| Kept::made_by(b.project.build_dir(), "triangles", RANGES));
        let made: BTreeMap<&str, Mesh> = std::thread::scope(|s| {
            let specs = bodies.iter().flat_map(|b| &b.solids).filter(|s| wanted.contains(&s.name));
            let kept = &kept;
            let one = move |spec: &'b SolidSpec| {
                let name = kept::name(&[&kept::without_places(spec)]);
                let mesh = match kept.get(&name) {
                    Some((corners, triangles)) => Mesh { corners, triangles },
                    None => {
                        let mesh = nihilo_solid::build(spec).ok()?.mesh(ERROR_MM).ok()?;
                        kept.put(&name, &(&mesh.corners, &mesh.triangles));
                        mesh
                    }
                };
                Some((spec, mesh))
            };
            let running: Vec<_> = specs.map(|spec| s.spawn(move || one(spec))).collect();
            let all = running.into_iter().map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e)));
            all.flatten().map(|(spec, mesh): (&SolidSpec, Mesh)| (spec.name.as_str(), mesh)).collect()
        });
        for (l, &link) in m.links.iter().zip(&moving.links) {
            let before = things.len();
            let mut put = |name: String, mesh: Mesh| {
                let (hard, skin) = (Hard::new(mesh), given.contains(name.as_str()));
                things.extend(hard.bounds().map(|ends| Thing { link, still: None, block: None, flat_mm: 0.0, name, skin, hard, ends }));
            };
            if let Some(body) = &l.body {
                for (name, at) in within(body) {
                    if let Some(mesh) = made.get(name.as_str()) {
                        put(name, mesh.clone().placed(&at));
                    }
                }
            } else {
                for (i, s) in l.shapes.iter().enumerate() {
                    let Some((what, mesh)) = simple(&s.form) else { continue };
                    let name = if l.shapes.len() > 1 { format!("{what} {}", i + 1) } else { String::new() };
                    put(name, mesh.placed(&s.at));
                }
            }
            if things.len() == before {
                bare.push(l.name.clone());
            }
        }
        let world = moving.bodies.links.len();
        let mut blocks = 0..;
        for (still, s) in m.stands().iter().enumerate() {
            for (i, (form, at)) in s.forms.iter().enumerate() {
                let Some((what, mesh)) = simple(form) else { continue };
                let name = if s.forms.len() > 1 { format!("{what} {}", i + 1) } else { String::new() };
                let hard = Hard::new(mesh.placed(at));
                let (still, block) = (Some(still), blocks.next());
                things.extend(hard.bounds().map(|ends| Thing { link: world, still, block, flat_mm: 0.0, name, skin: false, hard, ends }));
            }
        }
        let mut blocks = moving.blocks.iter().enumerate().filter(|(_, o)| matches!(o, Object::Loose(_))).map(|(i, _)| i);
        for (l, &link) in m.loose_things().iter().zip(&moving.things) {
            for (i, s) in l.shapes.iter().enumerate() {
                let Some((what, mesh)) = simple(&s.form) else { continue };
                let name = if l.shapes.len() > 1 { format!("{what} {}", i + 1) } else { String::new() };
                let flat_mm = if let Form::Cylinder { radius, .. } = s.form { OCTAGON * radius } else { 0.0 };
                let (hard, block) = (Hard::new(mesh.placed(&s.at)), blocks.next());
                things.extend(hard.bounds().map(|ends| Thing { link, still: None, block, flat_mm, name, skin: false, hard, ends }));
            }
        }
        let mut notes = Diags::default();
        let lost: Vec<String> = wanted.into_iter().filter(|name| !made.contains_key(name.as_str())).collect();
        if !lost.is_empty() {
            let text = format!("not judged: {}, of which no solid can be made", listed(&lost));
            notes.push(Diag::warning("J026", text).help("`nihilo solids` tells what is wrong with it"));
        }
        let mut out = Hits {
            m,
            moving,
            things,
            pairs: Vec::new(),
            joined: Vec::new(),
            nested: Vec::new(),
            crossed: Vec::new(),
            around: Vec::new(),
            skipped: Vec::new(),
            notes,
            in_each_other: Diags::default(),
        };
        let [apart, joined] = out.apart();
        let of = |among: &BTreeSet<(usize, usize)>| {
            let mut pairs = Vec::new();
            for (i, a) in out.things.iter().enumerate() {
                let more = out.things.iter().enumerate().skip(i + 1);
                pairs.extend(more.filter(|(_, b)| among.contains(&(a.link.min(b.link), a.link.max(b.link)))).map(|(j, _)| (i, j)));
            }
            pairs
        };
        (out.pairs, out.joined, out.around) = (of(&apart), of(&joined), out.meets_scene());
        if out.pairs.is_empty() && out.joined.is_empty() && out.around.is_empty() {
            return out;
        }
        // Whoever draws two solids in one another means something else than that they hit each other there.
        let rest = out.places(&moving.bodies.at_start());
        let mut within: BTreeSet<(usize, usize)> = out.meetings(&out.pairs, &rest).into_iter().map(|(pair, _)| pair).collect();
        out.pairs.retain(|p| !within.contains(p));
        let loose = |p: &(usize, usize)| out.is_loose(&out.things[p.0]) || out.is_loose(&out.things[p.1]);
        let (of_loose, of_still): (Vec<_>, Vec<_>) = out.around.iter().copied().partition(loose);
        let thrown: BTreeSet<(usize, usize)> = of_loose.into_iter().filter(|p| out.begins_within(*p, &rest)).collect();
        let around: BTreeSet<(usize, usize)> = out.meetings(&of_still, &rest).into_iter().map(|(pair, _)| pair).collect();
        for pair in &thrown {
            let text = format!("{} stand in each other at the beginning: they would be thrown apart", out.named(*pair));
            let help = "`loose at` is the origin of a thing, on which a `cylinder` or a `box` stands: on a table of 20 mm `at 300mm 0mm 190mm` that is 210 mm";
            out.in_each_other.push(Diag::error("J047", text).about(out.whose(pair.0)).about(out.whose(pair.1)).help(help));
        }
        out.around.retain(|p| !around.contains(p));
        // A shaft in its hub is meant to be there.
        let mut hubs: BTreeSet<(usize, usize)> = out.meetings(&out.joined, &rest).into_iter().map(|(pair, _)| pair).collect();
        // And two boxes that touch where the joint is were drawn to show what turns, not how it is made.
        for (j, &link) in m.joints.iter().zip(&moving.joints).filter(|(j, _)| j.kind != JointKind::Fixed) {
            let little = if j.kind == JointKind::Slide { DRAWN_MM * 1e-3 } else { DRAWN_DEG.to_radians() };
            for way in [-little, little] {
                let mut angles = moving.bodies.at_start();
                angles[link] += way;
                let Ok(at) = out.following(&angles, &[link]) else { continue };
                hubs.extend(out.meetings(&out.joined, &at).into_iter().map(|(pair, _)| pair));
            }
        }
        out.joined.retain(|p| !hubs.contains(p));
        let skins = |p: &&(usize, usize)| out.things[p.0].skin && out.things[p.1].skin;
        let of_files: Vec<(usize, usize)> = within.iter().chain(&hubs).filter(skins).copied().collect();
        (out.nested, out.crossed) = of_files.into_iter().partition(|p| out.are_neighbours(*p));
        within.retain(|p| !out.nested.contains(p) && !out.crossed.contains(p));
        within.extend(around);
        hubs.retain(|p| !out.nested.contains(p) && !out.crossed.contains(p));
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

    /// The middle of the box around all of a link, in its axes, mm. None if nobody says what shape it has.
    /// Of something in the scene as it stands in the world.
    pub fn middle(&self, seen: Object) -> Option<[f64; 3]> {
        let of = self.things.iter().filter(|t| self.is_of(t, seen));
        let (low, high) = of
            .map(|t| t.ends)
            .reduce(|(low, high), (l, h)| ([0, 1, 2].map(|k| f64::min(low[k], l[k])), [0, 1, 2].map(|k| f64::max(high[k], h[k]))))?;
        Some([0, 1, 2].map(|k| f64::midpoint(low[k], high[k])))
    }

    fn is_of(&self, t: &Thing, seen: Object) -> bool {
        match seen {
            Object::Link(_) | Object::Loose(_) => Some(t.link) == self.moving.link(seen),
            Object::Still(i) => t.still == Some(i),
            Object::Ground => false,
        }
    }

    /// Whether it belongs to the scene and can be moved.
    fn is_loose(&self, t: &Thing) -> bool {
        self.moving.things.contains(&t.link)
    }

    /// What stands nearest to `from` on the straight way from there to `to`, but for some links. mm in the world, in which `at` has all links of the bodies.
    pub fn stands_before(&self, from: [f64; 3], to: [f64; 3], at: &[Pose], but: [Object; 2]) -> Option<String> {
        let way = [0, 1, 2].map(|k| to[k] - from[k]);
        let long = way.iter().map(|w| w * w).sum::<f64>().sqrt();
        let way = way.map(|w| w / long);
        let hit = |t: &Thing| {
            let at = at.get(t.link).copied().unwrap_or_default();
            let back = at.turned_back();
            t.hard.first_mm(back.direction([0, 1, 2].map(|k| from[k] - at.at_mm[k])), back.direction(way)).filter(|mm| *mm < long)
        };
        let all =
            self.things.iter().enumerate().filter(|(_, t)| !but.iter().any(|b| self.is_of(t, *b))).filter_map(|(i, t)| Some((hit(t)?, i)));
        all.reduce(|a, b| if b.0 < a.0 { b } else { a }).map(|(_, i)| self.name_of(i))
    }

    /// Links that must not meet: all but those that are rigid with each other or on both sides of one joint; and those on both
    /// sides of one. Lower index first.
    fn apart(&self) -> [BTreeSet<(usize, usize)>; 2] {
        // Behind them stand the things of the scene.
        let links = &self.moving.bodies.links[..self.moving.links.len()];
        let mut rigid: Vec<usize> = Vec::new();
        for (i, l) in links.iter().enumerate() {
            rigid.push(match (&l.joint, l.parent) {
                (Joint::Fixed, Some(p)) => rigid[p],
                _ => i,
            });
        }
        let filled: BTreeSet<usize> = self.things.iter().filter(|t| t.link < links.len()).map(|t| rigid[t.link]).collect();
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

    /// Whatever moves in the world, with whatever stands there.
    fn meets_scene(&self) -> Vec<(usize, usize)> {
        let links = &self.moving.bodies.links;
        let mut moves: Vec<bool> = Vec::new();
        for l in links {
            moves.push(!matches!(l.joint, Joint::Fixed) || l.parent.is_some_and(|p| moves[p]));
        }
        let meets = |a: &Thing, b: &Thing| match (self.is_loose(a), self.is_loose(b)) {
            // Each pair once. The base as well: a cup may fall on it.
            (false, true) => a.still.is_none(),
            (true, true) => a.link < b.link,
            (_, false) => b.still.is_some() && a.still.is_none() && moves[a.link],
        };
        let all = || self.things.iter().enumerate();
        all().flat_map(|(i, a)| all().filter(move |(_, b)| meets(a, b)).map(move |(j, _)| (i, j))).collect()
    }

    /// Whether no link between the two has a shape from a file, too.
    fn are_neighbours(&self, (a, b): (usize, usize)) -> bool {
        let skins: BTreeSet<usize> = self.things.iter().filter(|t| t.skin).map(|t| t.link).collect();
        let [a, b] = [a, b].map(|i| self.things[i].link);
        self.between(a, b).iter().all(|l| *l == a || *l == b || !skins.contains(l))
    }

    /// The links on the way from one to the other, both of them and where they branch among them.
    fn between(&self, a: usize, b: usize) -> Vec<usize> {
        let up = |from: usize| std::iter::successors(Some(from), |l| self.moving.bodies.links[*l].parent).collect::<Vec<_>>();
        let (first, second) = (up(a), up(b));
        let branch = first.iter().copied().find(|l| second.contains(l));
        let till = |way: Vec<usize>| way.into_iter().take_while(|l| Some(*l) != branch).collect::<Vec<_>>();
        till(first).into_iter().chain(branch).chain(till(second)).collect()
    }

    /// What is wrong with shapes from files while nothing has moved yet.
    pub fn at_rest(&self) -> Diags {
        let at = self.places(&self.moving.bodies.at_start());
        let mut out = Diags::default();
        let told = |pair: (usize, usize), c: Common| {
            let [x, y, z] = c.at_mm.map(|v| v.round() + 0.0);
            format!("{} stand in each other while all joints are at 0: up to {:.1} mm, around {x} {y} {z} mm", self.named(pair), c.thick_mm)
        };
        let of = |pairs: &[(usize, usize)]| self.meetings(pairs, &at);
        for (pair, c) in of(&self.crossed) {
            let help = "a third link is between them, so they are no ball in its socket: change the shape of one of the two";
            out.push(Diag::error("J040", told(pair, c)).about(self.named(pair)).help(help));
        }
        for (pair, c) in of(&self.nested) {
            let help = "nobody can print them like this: hollow one out, or cut an opening. Until then `check` tells only where they meet \
                        farther from the axis of their joint than now (J028)";
            out.push(Diag::warning("J040", told(pair, c)).about(self.named(pair)).help(help));
        }
        out
    }

    fn named(&self, (a, b): (usize, usize)) -> String {
        format!("{} and {}", self.name_of(a), self.name_of(b))
    }

    fn name_of(&self, thing: usize) -> String {
        let t = &self.things[thing];
        let link = self.whose(thing);
        if t.name.is_empty() { link.into() } else { format!("{} of {link}", t.name) }
    }

    /// The link that a thing is of, or what stands in the scene.
    fn whose(&self, thing: usize) -> &str {
        let t = &self.things[thing];
        t.still.map_or_else(|| self.moving.bodies.links[t.link].name.as_str(), |i| &self.m.stands()[i].name)
    }

    /// Of every link, and behind them of the world. The base stands where it does at the beginning.
    fn places(&self, angles: &[f64]) -> Vec<Pose> {
        self.places_on(angles, None)
    }

    /// The same with these links as they are and all others where the rods take them; the rod that does not let them stand like that.
    fn following(&self, angles: &[f64], held: &[usize]) -> Result<Vec<Pose>, usize> {
        let mut angles = angles.to_vec();
        let held: Vec<bool> = (0..angles.len()).map(|i| held.contains(&i)).collect();
        match self.moving.bodies.close(&mut angles, &held) {
            Ok(()) => Ok(self.places(&angles)),
            Err(apart) => Err(apart.first().map_or(0, |a| a.rod)),
        }
    }

    fn places_on(&self, angles: &[f64], base: Option<space::Pose>) -> Vec<Pose> {
        self.moving.bodies.poses_on(angles, base).iter().map(place).chain([Pose::default()]).collect()
    }

    fn meet(&self, pair: (usize, usize), at: &[Pose]) -> Option<Common> {
        let (a, b) = (&self.things[pair.0], &self.things[pair.1]);
        let common = a.hard.common(&at[a.link], &b.hard, &at[b.link]).filter(|c| c.thick_mm > DEEP_MM);
        common.filter(|c| c.thick_mm > DEEP_MM + a.flat_mm.max(b.flat_mm) + self.sunk(pair, at).max(self.sunk((pair.1, pair.0), at)))
    }

    /// Whether something loose begins within what it is to stand on or beside. Its pads may be as deep in there.
    fn begins_within(&self, pair: (usize, usize), at: &[Pose]) -> bool {
        let (a, b) = (&self.things[pair.0], &self.things[pair.1]);
        a.hard.common(&at[a.link], &b.hard, &at[b.link]).is_some_and(|c| c.thick_mm > DEEP_MM + a.flat_mm.max(b.flat_mm))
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
        let reach = |scene: bool| -> Vec<[Reach; 2]> {
            std::thread::scope(|s| {
                let running: Vec<_> = turning.iter().map(|&j| s.spawn(move || [-1.0, 1.0].map(|way| self.turned(j, way, scene)))).collect();
                running.into_iter().map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
            })
        };
        let all = reach(false);
        let mut out = self.at_rest();
        out.0.extend(self.in_each_other.0.iter().cloned());
        out.0.extend(turning.iter().zip(&all).filter_map(|(&j, reach)| self.promised(j, reach)));
        out.0.extend(turning.iter().zip(&all).flat_map(|(&j, reach)| reach.iter().filter_map(move |r| self.tied(j, r))));
        let ends = |i: usize| all[i].each_ref().map(|r| (turning[i], r.free));
        let (mut seen, mut pairs) = (Vec::new(), Vec::new());
        for a in 0..turning.len() {
            for b in a + 1..turning.len() {
                for (first, second) in ends(a).into_iter().flat_map(|x| ends(b).map(|y| (x, y))) {
                    let mut angles = self.moving.bodies.at_start();
                    for (j, value) in [first, second] {
                        angles[self.moving.joints[j]] = value;
                    }
                    // Where the rods do not let both be, nothing meets.
                    let Ok(at) = self.following(&angles, &[first, second].map(|(j, _)| self.moving.joints[j])) else { continue };
                    let met = [&self.pairs, &self.joined]
                        .iter()
                        .flat_map(|p| self.meetings(p, &at))
                        .max_by(|x, y| x.1.thick_mm.total_cmp(&y.1.thick_mm));
                    seen.extend(met.map(|(pair, c)| {
                        let joint = |(j, value): (usize, f64)| json!({ "joint": self.m.joints[j].name, "at": value });
                        pairs.push(json!({ "joints": [joint(first), joint(second)], "links": self.named(pair), "deep_mm": c.thick_mm }));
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
            out.push(Diag::note("J028", text).help(help).data(json!({ "pairs": pairs })));
        }
        // Of a machine that walks nobody knows where it will stand.
        if !self.around.is_empty() && !self.moving.loose() {
            out.0.extend(self.in_scene(&turning, &reach(true)));
        }
        out
    }

    /// What of the scene the joints reach. No error: a hand has to get to the table.
    fn in_scene(&self, turning: &[usize], all: &[[Reach; 2]]) -> Option<Diag> {
        let ways = turning.iter().zip(all).flat_map(|(&j, ends)| ends.iter().filter_map(move |r| Some((j, r.hit.as_ref()?))));
        let (said, data): (Vec<String>, Vec<_>) = ways
            .map(|(j, h)| {
                let name = &self.m.joints[j].name;
                let text = format!("{name} from {} on ({})", self.shown(j, h.from), self.named(h.pair));
                (text, json!({ "joint": name, "from": h.from, "links": [self.whose(h.pair.0), self.whose(h.pair.1)] }))
            })
            .unzip();
        if said.is_empty() {
            return None;
        }
        let text = format!("one joint alone, all others at rest, takes the machine into the scene: {}", listed(&said));
        let help = "the firmware or the computer that leads has to keep out of there; `sim` tells for the way of a scenario";
        Some(Diag::note("J028", text).help(help).data(json!({ "scene": data })))
    }

    fn shown(&self, joint: usize, value: f64) -> String {
        let (scale, unit) = if self.m.joints[joint].kind == JointKind::Slide { (1e3, "mm") } else { (180.0 / std::f64::consts::PI, "deg") };
        format!("{}{unit}", (value * scale * 10.0).round() / 10.0 + 0.0)
    }

    /// Turns one joint from rest to the end of its range, against the other links or against the scene.
    fn turned(&self, joint: usize, way: f64, scene: bool) -> Reach {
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
        let mut reach = Reach { end, free: end, hit: None, short: None };
        // Only what is on different sides of the joint moves against each other.
        let links = &self.moving.bodies.links;
        // Behind them the world, which stands still.
        let mut moved = vec![false; links.len() + 1];
        for i in 0..links.len() {
            moved[i] = i == link || links[i].parent.is_some_and(|p| moved[p]);
        }
        // With rods any link may go along.
        let tied = !self.moving.bodies.rods.is_empty();
        if tied {
            moved[..links.len()].fill(true);
        }
        let across = |p: &&(usize, usize)| tied || moved[self.things[p.0].link] != moved[self.things[p.1].link];
        let pairs: Vec<(usize, usize)> = match scene {
            true => self.around.iter().filter(|p| moved[self.things[p.0].link]).copied().collect(),
            false => self.pairs.iter().chain(&self.joined).filter(across).copied().collect(),
        };
        let place = |value: f64| {
            let mut angles = start.clone();
            angles[link] = value;
            self.following(&angles, &[link])
        };
        // It starts where all have their place.
        let Ok(at_rest) = place(from) else { return reach };
        // Around the axis two shapes may lie in each other as far out as they do at rest, or as good as at rest.
        let own = at_rest[link];
        let along = links[link].joint.axis().map_or([0.0; 3], |a| own.direction(a.along));
        let axis = |radius_mm: f64| Bar { at_mm: own.at_mm, along, radius_mm };
        let little = if self.m.joints[joint].kind == JointKind::Slide { DRAWN_MM * 1e-3 } else { DRAWN_DEG.to_radians() };
        let near: Vec<Vec<Pose>> = [-little, 0.0, little].into_iter().filter_map(|d| place(from + d).ok()).collect();
        let shared = |(a, b): (usize, usize), at: &[Pose]| {
            let (a, b) = (&self.things[a], &self.things[b]);
            a.hard.shared(&at[a.link], &b.hard, &at[b.link])
        };
        let nested: Vec<((usize, usize), f64)> = (self.nested.iter().filter(|p| !scene && across(p)))
            .map(|p| (*p, near.iter().filter_map(|at| Some(shared(*p, at)?.farthest(|q| axis(0.0).from_axis(q)))).fold(0.0, f64::max)))
            .collect();
        // With how deep, mm.
        let meeting = |at: &[Pose]| -> Vec<((usize, usize), f64)> {
            let beyond = |((a, b), r): &((usize, usize), f64)| {
                let (one, two) = (&self.things[*a], &self.things[*b]);
                let far = one.hard.farthest_out_of(&axis(r + SOCKET_MM), &at[one.link], &two.hard, &at[two.link])?;
                Some(((*a, *b), far - r))
            };
            self.meetings(&pairs, at).into_iter().map(|(p, c)| (p, c.thick_mm)).chain(nested.iter().filter_map(beyond)).collect()
        };
        let mut whole = self.whole();
        whole.retain(|l, _| moved[*l]);
        // How far a point goes at most for one radian or one metre, and so how many looks it takes.
        let small = 1e-3;
        let fast =
            [small, -small].into_iter().find_map(|d| Some(farthest(&whole, &at_rest, &place(from + d).ok()?) / small)).unwrap_or(0.0);
        let steps = ((end - from).abs() * fast / STEP_MM).ceil().max(1.0) as usize;
        // Where a rod is stretched the others go faster than they do at rest.
        let steps = if tied { steps.max(100) } else { steps };
        if !tied && pairs.is_empty() && nested.is_empty() || end == from {
            return reach;
        }
        let mut last = from;
        for k in 1..=steps {
            let value = from + (end - from) * k as f64 / steps as f64;
            let at = match place(value) {
                Ok(at) => at,
                Err(rod) => {
                    let (mut free, mut short) = (last, value);
                    for _ in 0..30 {
                        let middle = f64::midpoint(free, short);
                        *(if place(middle).is_ok() { &mut free } else { &mut short }) = middle;
                    }
                    reach.short = Some(rod);
                    if reach.hit.is_none() {
                        reach.free = free;
                    }
                    break;
                }
            };
            let met = meeting(&at).into_iter().max_by(|x, y| x.1.total_cmp(&y.1));
            match (&mut reach.hit, met) {
                (None, Some((pair, deep))) => {
                    let (mut free, mut hit, mut first) = (last, value, pair);
                    for _ in 0..20 {
                        let middle = f64::midpoint(free, hit);
                        match place(middle).ok().and_then(|at| meeting(&at).first().copied()) {
                            Some(m) => (hit, first) = (middle, m.0),
                            None => free = middle,
                        }
                    }
                    reach.free = free;
                    let socket = nested.iter().find(|n| n.0 == first).map(|n| n.1);
                    reach.hit = Some(Block { pair: first, socket, from: hit, deep_mm: deep, deepest: value, until: None });
                }
                (Some(h), Some((_, deep))) => {
                    if h.until.is_none() && deep > h.deep_mm {
                        (h.deep_mm, h.deepest) = (deep, value);
                    }
                }
                (Some(h), None) => h.until = h.until.or(Some(value)),
                (None, None) => {}
            }
            last = value;
        }
        reach
    }

    /// J048, if a rod ends the way of a joint before its range does. Nobody sends a joint without a `drive` there, and its range may be that of a ball.
    fn tied(&self, joint: usize, r: &Reach) -> Option<Diag> {
        let (rod, j) = (&self.m.rods[r.short?], &self.m.joints[joint]);
        j.drive.as_ref()?;
        let text = format!(
            "{} cannot go to {}: from {} on `rod {}` holds it",
            j.name,
            self.shown(joint, r.end),
            self.shown(joint, r.free),
            rod.name
        );
        let help =
            "end its `range` there, where the stop of the source is then a real one; or a longer rod, or a wider `range` of what it moves";
        let data = json!({ "joint": j.name, "end": r.end, "free": r.free, "rod": rod.name });
        Some(Diag::warning("J048", text).at_opt(j.origin.as_ref()).about(&*j.name).about(&*rod.name).help(help).data(data))
    }

    /// The error, if one end or both cannot be reached.
    fn promised(&self, joint: usize, reach: &[Reach; 2]) -> Option<Diag> {
        let j = &self.m.joints[joint];
        let mut said = Vec::new();
        let mut about = BTreeSet::new();
        let mut data = Vec::new();
        for r in reach {
            let Some(h) = &r.hit else { continue };
            let [a, b] = [h.pair.0, h.pair.1].map(|i| self.whose(i));
            about.extend([a, b]);
            let until = h.until.map_or(String::new(), |u| format!(", and is free again only at {}", self.shown(joint, u)));
            let (names, deep) = (self.named(h.pair), h.deep_mm);
            let how = match h.socket {
                None => format!("{names} meet first, up to {deep:.1} mm deep"),
                Some(r) => {
                    format!("{names}, which lie in each other within {r:.1} mm of the axis at rest, do so up to {deep:.1} mm farther out")
                }
            };
            said.push(format!(
                "on its way to {} {a} hits {b} from {} on: {how} at {}{until}",
                self.shown(joint, r.end),
                self.shown(joint, h.from),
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

    /// How deep the pads of a link sink into something of the scene, mm: there the simulator holds the link up, and it goes nowhere.
    fn sunk(&self, (thing, other): (usize, usize), at: &[Pose]) -> f64 {
        let (link, other) = (self.things[thing].link, &self.things[other]);
        let Some(block) = other.block.map(|b| &self.moving.bodies.blocks[b]) else { return 0.0 };
        let (own, half) = (place(&block.pose.back()), block.half.unwrap_or([f64::INFINITY; 3]));
        let to_other = at[other.link].turned_back();
        // Of the world those that are there for what is loose.
        let pads = self.moving.bodies.pads.iter().filter(|p| p.link.unwrap_or(at.len() - 1) == link);
        let deep = |p: &nihilo_motion::Pad| {
            let here = at[link].point(p.at.map(|v| v * 1e3));
            let there = to_other.direction([0, 1, 2].map(|k| here[k] - at[other.link].at_mm[k]));
            let middle = own.point(there);
            let beyond = match block.round {
                true => [middle[0].hypot_(middle[1]) - half[0] * 1e3, middle[2].abs() - half[2] * 1e3, f64::NEG_INFINITY],
                false => [0, 1, 2].map(|k| middle[k].abs() - half[k] * 1e3),
            };
            let nearest = beyond.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let outside = beyond.iter().map(|b| b.max(0.0).powi_(2)).sum::<f64>().sqrt();
            p.radius * 1e3 - if nearest > 0.0 { outside } else { nearest }
        };
        pads.map(deep).fold(0.0, f64::max)
    }

    /// What hits what on the way that a scenario took.
    pub fn judge(&self, sc: &MachineScenario, motion: &Motion) -> Diags {
        let mut out = Diags::default();
        let pairs: Vec<(usize, usize)> = self.pairs.iter().chain(&self.around).copied().collect();
        if pairs.is_empty() || motion.at.is_empty() {
            return out;
        }
        // Where the base is matters only against what stands around.
        let still = self.around.is_empty();
        let placed = |poses: Vec<space::Pose>| poses.iter().map(place).chain([Pose::default()]).collect::<Vec<Pose>>();
        let moment = |i: usize| match still {
            true => self.places(&motion.links.iter().map(|t| t.angle[i]).collect::<Vec<f64>>()),
            false => placed(motion.poses(self.moving, i)),
        };
        let between = |seconds: f64| match still {
            true => self.places(&motion.links.iter().map(|t| motion.read_at(&t.angle, seconds)).collect::<Vec<f64>>()),
            false => placed(motion.poses_at(self.moving, seconds)),
        };
        let whole = self.whole();
        let farthest = |a: &[Pose], b: &[Pose]| farthest(&whole, a, b);
        let mut hits: BTreeMap<(usize, usize, Option<usize>), Hit> = BTreeMap::new();
        let mut widest = 0.0_f64;
        let mut looked = motion.at[0];
        let mut look = |seconds: f64, at: &[Pose]| {
            for (pair, c) in self.meetings(&pairs, at) {
                let links = (self.things[pair.0].link, self.things[pair.1].link, self.things[pair.1].still);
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
                        if let Some(c) = self.meet(pair, &between(middle)) {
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
        let mut last = moment(0);
        look(motion.at[0], &last);
        // The moment before, and the one at which was last looked.
        let mut before = last.clone();
        for i in 1..motion.at.len() {
            let now = moment(i);
            let gap = farthest(&before, &now);
            widest = widest.max(gap);
            if farthest(&last, &now) > STEP_MM {
                look(motion.at[i - 1], &before);
                last.clone_from(&before);
            }
            let steps = (gap / STEP_MM).ceil().max(1.0) as usize;
            for k in 1..steps {
                let then = motion.at[i - 1] + (motion.at[i] - motion.at[i - 1]) * k as f64 / steps as f64;
                look(then, &between(then));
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
        let [a, b] = [h.pair.0, h.pair.1].map(|i| self.whose(i));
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
        let in_scene = [h.pair.0, h.pair.1].map(|i| self.things[i].still.is_some() || self.is_loose(&self.things[i]));
        let loose = [h.pair.0, h.pair.1].into_iter().any(|i| self.is_loose(&self.things[i]));
        let help = match (loose, in_scene) {
            (true, [true, true]) => {
                "things touch with their corners and rims alone, and an edge across another edge passes through here, so nothing after that \
                 would happen like this: put them where a corner or a rim lies on a face"
            }
            (true, _) => {
                "of a link only its pads touch what is loose, so nothing after that would happen like this: give the link a `pad` where it \
                 touches, or take another way"
            }
            _ => {
                "bodies pass through each other here, so nothing after that would happen like this: give a joint a smaller `range`, take \
                 another way, or make a link shorter"
            }
        };
        let data = json!({
            "scenario": sc.name, "links": [a, b], "solids": [self.things[h.pair.0].name, self.things[h.pair.1].name],
            "at": h.seconds, "joints": joints, "deep_mm": h.deep_mm, "deepest_at": h.deepest_at, "place_mm": h.place_mm,
        });
        Diag::error("J026", text).at_opt(sc.origin.as_ref()).about(a).about(b).help(help).data(data)
    }
}
