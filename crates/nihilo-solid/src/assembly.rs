//! Puts solids together in the order in which somebody would, and looks at every step: whether the
//! part gets to its place along a straight line, whether it cuts into what is there, whether the
//! screws are the right ones and can be reached.

use crate::columns::Columns;
use crate::cover::{Cover, Out};
use crate::rays::{Rays, V, add, dot, scale, sub};
use crate::{Mass, Mesh, Solid, build};
use nihilo_ir::assembly::{AssemblySpec, Fast, Kind, Put, Screws, Skin, Step, Swing, Unscrew};
use nihilo_ir::math::Exact as _;
use nihilo_ir::solid::{Form, Loop, Material, Pose, SolidSpec, THREADS, Thread, Work};
use nihilo_ir::{Diag, Diags};
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::Arc;

/// How far the triangles lie from a solid.
const ERROR_MM: f64 = 0.01;
/// Less than this in one another counts as touching: two such errors and a little.
const TOUCH_MM: f64 = 0.03;
/// Wider ones below a screw are told.
const GAP_MM: f64 = 0.1 + 1e-6;
/// About so many lines look at one step.
const LINES: f64 = 40_000.0;
/// Eight ways aside, of the length one.
const ASIDE: [[f64; 2]; 8] = {
    const D: f64 = std::f64::consts::FRAC_1_SQRT_2;
    [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0], [D, D], [-D, -D], [D, -D], [-D, D]]
};
/// What is swung into its place is looked at every time that its farthest corner has gone so far.
const SWING_STEP_MM: f64 = 1.0;
/// What a part may be larger than its seat, to be tried for the advice.
const PRESSED_MM: [f64; 8] = [0.02, 0.05, 0.1, 0.15, 0.2, 0.3, 0.4, 0.5];
/// Grams per cubic centimetre of a steel screw.
const STEEL: f64 = 7.85;
/// So many skins are looked at side by side, each with some hundred megabytes at most.
const AT_ONCE: usize = 4;

/// Names, and how many there are.
pub type List = Vec<(String, usize)>;

#[derive(Clone)]
pub struct Assembled {
    pub name: String,
    pub steps: Vec<Done>,
    /// What there is of what, in the order of first use.
    pub made: List,
    pub bought: List,
    /// The assemblies in it.
    pub within: Vec<String>,
    /// What people call it and the solids and assemblies that go into it, by their names, if somebody has said it.
    pub called: BTreeMap<String, String>,
    /// Which solid stands where: its name by the path, `base.Cover`.
    pub solid_of: BTreeMap<String, String>,
    /// Without it something in it has no material and no mass.
    pub mass: Option<Mass>,
    /// Its skin and the room behind it, if it says which of its parts are that.
    covers: Option<Arc<Covered>>,
    bodies: Vec<Body>,
    /// Screws that were in and are out again, and the step that took them out.
    gone: Vec<(Body, usize)>,
}

struct Covered {
    skin: Skin,
    cover: Cover,
    bare: Vec<Bare>,
}

/// A solid that its skin does not cover.
pub struct Bare {
    /// `servo` or `Load.Board`
    pub path: String,
    /// Which one it is, as in [`Assembled::solids_at`].
    pub solid: Option<usize>,
    /// In the axes of the assembly.
    pub mesh: Mesh,
    pub out: Out,
}

/// See [`Assembled::before`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Before<'a> {
    /// The nearest.
    pub name: &'a str,
    pub first_mm: f64,
    /// Where the farthest ends.
    pub last_mm: f64,
}

/// See [`Assembled::first`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum First<'a> {
    Device,
    /// `solid` is its index, which a screw has not.
    Beside {
        name: &'a str,
        solid: Option<usize>,
    },
}

/// One body of the device.
pub struct Piece {
    /// A piece that is one body only has no name.
    pub name: String,
    pub mesh: Mesh,
    /// It is the plate of the board.
    pub plate: bool,
}

/// What a step uses.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Put(Placed),
    /// `order` is what to order, `size` as in `M3 x 10`; `part` and `into` are solids.
    Screws {
        order: String,
        size: String,
        n: usize,
        part: String,
        into: Vec<String>,
        deep_mm: f64,
    },
    /// They come out again.
    Out {
        order: String,
        size: String,
        n: usize,
        part: String,
    },
    Hands,
}

/// What a `put` brought.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// The solid or assembly.
    pub what: String,
    pub places: usize,
    /// What to order, if it is a `solid` that is bought as a screw.
    pub screw: Option<String>,
    pub fast: Fast,
    pub tilted: bool,
    pub swung: Option<f64>,
    /// How far it comes behind the last corner on its way, if there is one.
    pub last_mm: Option<f64>,
    /// The solids that it stops at. None if nothing stops it, in one of its places at least.
    pub rests: Option<Vec<String>>,
    /// Screws of this assembly hold it in the end.
    pub screwed: bool,
    /// They go through holes of its own or come right after it, so it has to be in line with them.
    pub through: bool,
    /// What to order, if it is bought.
    pub stock: Option<String>,
    pub device: bool,
}

/// A step in words.
#[derive(Clone)]
pub struct Done {
    pub act: Act,
    pub name: String,
    pub text: String,
    /// The way it moves to its place, if it is put to something that is there.
    pub moves: Option<V>,
    /// So far back along that nothing is before it or beside it. Of what is tilted in nobody knows.
    pub clear_mm: Option<f64>,
    /// What is there and has something done to it.
    pub at: Vec<String>,
}

/// One solid or screw at its place, for a picture. See [`Assembled::stands`].
pub struct Stands<'a> {
    pub path: &'a str,
    pub mesh: Mesh,
    /// The step that brought it, and its place in it.
    pub step: (usize, usize),
    /// The steps after that in which something is done to it.
    pub touched: Vec<usize>,
    /// Of a screw that this assembly turns in or takes out: its way in, and how far back along that it is seen before its hole.
    pub screw: Option<(V, f64)>,
    /// The step that takes it out again.
    pub gone: Option<usize>,
}

struct Shape {
    rays: Rays,
    corners: Vec<V>,
    triangles: Vec<[u32; 3]>,
    mass: Option<Mass>,
}

/// One solid or screw at its place.
#[derive(Clone)]
struct Body {
    /// `base.Cover`
    path: String,
    /// Index in the solids; screws have none.
    solid: Option<usize>,
    shape: Arc<Shape>,
    pose: Pose,
    turn: [V; 3],
    low: V,
    high: V,
    /// The step that brought it, and its place in it.
    group: (usize, usize),
    /// The steps of this assembly whose screws hold it.
    held: Vec<usize>,
    /// Of the device, whose maker has seen to it that its pieces go together.
    own: bool,
    /// It is the board of the device.
    plate: bool,
    /// Of a screw that this assembly turns in or takes out: so far back it is out of its hole.
    out_mm: f64,
    screw: Option<Arc<Turned>>,
}

/// A screw that is in.
struct Turned {
    /// `2 x 6`
    size: String,
    /// What to order.
    order: String,
    /// The solid whose hole it is in.
    part: String,
    long_mm: f64,
    wide_mm: f64,
    /// So much room above it, for itself or its key.
    need_mm: f64,
}

/// Of a screw, and how far its key looks out of the socket.
struct Head {
    /// What its edge measures at least.
    wide_mm: f64,
    /// Where the cone of a countersunk one would end if its edge were sharp.
    sharp_mm: f64,
    high_mm: f64,
    socket_mm: f64,
    arm_mm: f64,
}

// For M2, M2.5, M3, M4, M5, M6, M8, M10 and M12: width, height and depth of the socket, and the short arm of the key after
// ISO 2936.

/// ISO 4762.
const CYLINDERS: [[f64; 4]; 9] = [
    [3.8, 2.0, 1.0, 15.5],
    [4.5, 2.5, 1.1, 18.0],
    [5.5, 3.0, 1.3, 20.5],
    [7.0, 4.0, 2.0, 23.0],
    [8.5, 5.0, 2.5, 29.0],
    [10.0, 6.0, 3.0, 33.0],
    [13.0, 8.0, 4.0, 38.0],
    [16.0, 10.0, 5.0, 44.0],
    [18.0, 12.0, 6.0, 50.0],
];
/// ISO 7380-1, from M3.
const BUTTONS: [[f64; 4]; 7] = [
    [5.7, 1.65, 1.04, 18.0],
    [7.6, 2.2, 1.3, 20.5],
    [9.5, 2.75, 1.56, 23.0],
    [10.5, 3.3, 2.08, 29.0],
    [14.0, 4.4, 2.6, 33.0],
    [17.5, 5.5, 3.12, 38.0],
    [21.0, 6.6, 4.16, 44.0],
];
/// ISO 10642, with the sharp edge in place of the height.
const CONES: [[f64; 4]; 9] = [
    [3.70, 4.70, 0.75, 13.0],
    [4.80, 5.88, 1.0, 15.5],
    [5.54, 6.72, 1.1, 18.0],
    [7.53, 8.96, 1.5, 20.5],
    [9.43, 11.20, 1.9, 23.0],
    [11.34, 13.44, 2.2, 29.0],
    [15.24, 17.92, 3.0, 33.0],
    [19.22, 22.40, 3.6, 38.0],
    [23.12, 26.88, 4.3, 44.0],
];
/// Of screws for plastic, M2 to M4: the countersunk heads of DIN 965.
const TAPPING: [f64; 4] = [3.8, 4.7, 5.6, 7.5];
/// Their pan heads, width and height: Westfield Fasteners, thread forming screws for plastics with a phillips pan head, table 1, which begins at
/// 2.5 mm. That of M2 is taken as high as this one, and none is taken narrower than its socket head.
const PANS: [[f64; 2]; 4] = [[3.8, 1.7], [4.5, 1.7], [5.5, 2.0], [7.0, 2.7]];
/// The blade of a small screwdriver, an estimate.
const BLADE_MM: f64 = 40.0;

/// The head, and what to order.
fn head(kind: &Kind, which: usize, cone: bool) -> Option<(Head, String)> {
    let flat = |[wide_mm, high_mm, socket_mm, arm_mm]: [f64; 4]| Head { wide_mm, sharp_mm: wide_mm, high_mm, socket_mm, arm_mm };
    let wide = THREADS[which].wide_mm;
    let sunk =
        |[wide_mm, sharp_mm, socket_mm, arm_mm]: [f64; 4]| Head { wide_mm, sharp_mm, high_mm: (sharp_mm - wide) / 2.0, socket_mm, arm_mm };
    Some(match (kind, cone) {
        (Kind::Socket(class), false) => (flat(CYLINDERS[which]), format!("ISO 4762 {class}")),
        (Kind::Socket(class), true) => (sunk(CONES[which]), format!("ISO 10642 {class}")),
        (Kind::Button(class), false) => (flat(*BUTTONS.get(which.checked_sub(2)?)?), format!("ISO 7380-1 {class}")),
        (Kind::Button(_), true) => return None,
        (Kind::Tapping, false) => {
            let [wide, high] = *PANS.get(which)?;
            (flat([wide, high, 0.0, BLADE_MM]), "for plastic".into())
        }
        (Kind::Tapping, true) => {
            let wide = *TAPPING.get(which)?;
            (sunk([wide, wide, 0.0, BLADE_MM]), "for plastic, countersunk".into())
        }
    })
}

impl Assembled {
    /// Everything in it, in the order in which it came. The screws of an assembly that is put into it are none of its own.
    pub fn stands<'a>(&'a self) -> Vec<Stands<'a>> {
        let touched = |b: &Body| (0..self.steps.len()).filter(|i| b.is(&self.steps[*i].at)).collect();
        let screw = |b: &Body| (b.out_mm > 0.0).then(|| (b.pose.direction([0.0, 0.0, 1.0]), b.out_mm));
        let one = |b: &'a Body, gone| Stands { path: &b.path, mesh: b.mesh(), step: b.group, touched: touched(b), screw: screw(b), gone };
        self.bodies.iter().map(|b| one(b, None)).chain(self.gone.iter().map(|(b, step)| one(b, Some(*step)))).collect()
    }

    /// The box around it in its own axes. None around nothing.
    pub fn bounds(&self) -> Option<(V, V)> {
        let join = |a: (V, V), b: (V, V)| ([0, 1, 2].map(|i| a.0[i].min(b.0[i])), [0, 1, 2].map(|i| a.1[i].max(b.1[i])));
        self.bodies.iter().map(|b| (b.low, b.high)).reduce(join)
    }

    pub fn skin(&self) -> Option<&Skin> {
        self.covers.as_ref().map(|c| &c.skin)
    }

    /// Which of the solids stand where, except the skin.
    pub fn behind_skin(&self) -> Vec<(usize, Pose)> {
        let skin = self.skin().map_or(&[][..], |s| &s.of);
        self.bodies.iter().filter(|b| !b.is(skin)).filter_map(|b| Some((b.solid?, b.pose))).collect()
    }

    /// What sticks out of the skin although nobody says that it may; a screw is meant to be seen from where its key comes.
    fn covered(&self, skin: &Skin) -> Option<Covered> {
        let skins: Vec<Mesh> = self.bodies.iter().filter(|b| b.is(&skin.of)).map(Body::mesh).collect();
        let cover = Cover::new(&skins, skin.openings_mm)?;
        let bare = |b: &Body| {
            let mesh = b.mesh();
            Some(Bare { path: b.path.clone(), solid: b.solid, out: cover.out(&mesh)?, mesh })
        };
        let looked = |b: &&Body| (b.solid.is_some() || b.own) && !b.is(&skin.of) && !b.is(&skin.shows);
        let bare = self.bodies.iter().filter(looked).filter_map(bare).collect();
        Some(Covered { skin: skin.clone(), cover, bare })
    }

    /// The pieces of the skin, in its own axes.
    pub fn skins(&self) -> Vec<Mesh> {
        let of = self.skin().map_or(&[][..], |s| &s.of);
        self.bodies.iter().filter(|b| b.is(of)).map(Body::mesh).collect()
    }

    /// What sticks out of its own skin although nobody says that it may.
    pub fn bare(&self) -> &[Bare] {
        self.covers.as_ref().map_or(&[], |c| &c.bare)
    }

    /// Those of them for which `counts` holds, as `M017`. `behind` are things that are not in the assembly, by the hollow in which they
    /// lie: how each is called and the name that the finding is about.
    pub fn uncovered(&self, counts: impl Fn(usize) -> bool, behind: &BTreeMap<usize, Vec<[String; 2]>>) -> Diags {
        let mut diags = Diags::default();
        let Some(Covered { skin, cover, bare }) = self.covers.as_deref() else { return diags };
        // Of the places of one part the worst.
        let mut worst: Vec<(&str, Out)> = Vec::new();
        // What lies behind an opening that is too wide is told once, with the opening.
        let mut open: BTreeMap<usize, Vec<&str>> = behind.keys().map(|hollow| (*hollow, Vec::new())).collect();
        for Bare { path, mesh, out, .. } in bare.iter().enumerate().filter(|(i, _)| counts(*i)).map(|(_, b)| b) {
            if let Some(hollow) = cover.hollow(mesh) {
                let names = open.entry(hollow).or_default();
                if !names.contains(&&**path) {
                    names.push(path);
                }
                continue;
            }
            match worst.iter_mut().find(|w| w.0 == path) {
                Some(w) if w.1.mm < out.mm => w.1 = *out,
                Some(_) => {}
                None => worst.push((path, *out)),
            }
        }
        for (hollow, mut names) in open {
            let mut subjects: Vec<String> = names.iter().map(|n| n.split('.').next().unwrap_or(n).to_string()).collect();
            for [name, subject] in behind.get(&hollow).into_iter().flatten() {
                names.push(name);
                if !subjects.contains(subject) {
                    subjects.push(subject.clone());
                }
            }
            let (what, help) = cover.told(hollow, &names);
            let text = format!("{}: the skin {what}", self.name);
            let mut said = Diag::error("M017", text).about(&self.name).at_opt(skin.span.as_ref()).help(help);
            said.subject = subjects;
            diags.push(said);
        }
        for (path, out) in worst {
            let text = format!("{}: {path} sticks out of the skin {}", self.name, out.told());
            let name = path.split('.').next().unwrap_or(path);
            diags.push(Diag::error("M017", text).about(name).at_opt(skin.span.as_ref()).help(cover.help(name)));
        }
        diags
    }

    /// What stands on each of the lines from some points. Solids that only stand for something else do not count.
    pub fn before(&self, points: &[V], way: V, stand_ins: &[usize]) -> Vec<Option<Before<'_>>> {
        let counts = |b: &&Body| !b.own && !b.solid.is_some_and(|i| stand_ins.contains(&i));
        let bodies: Vec<&Body> = self.bodies.iter().filter(counts).collect();
        let on = |from: &V| {
            let mut out: Option<Before> = None;
            for b in &bodies {
                for [start, end] in b.through_all(*from, way).into_iter().filter(|r| r[1] > TOUCH_MM) {
                    let start = start.max(0.0);
                    let last = out.map_or(end, |o| o.last_mm.max(end));
                    let nearer = out.filter(|o| o.first_mm <= start);
                    let (name, first_mm) = nearer.map_or((&*b.path, start), |o| (o.name, o.first_mm));
                    out = Some(Before { name, first_mm, last_mm: last });
                }
            }
            out
        };
        points.iter().map(on).collect()
    }

    /// How far something that is not in the assembly sticks out of its skin, and how to say that it may. None if it does not, or if
    /// there is no skin.
    pub fn sticks_out(&self, mesh: &Mesh) -> Option<Out> {
        self.covers.as_ref()?.cover.out(mesh)
    }

    /// The hollow of the skin into which an opening leads that is too wide, if that is why this sticks out.
    pub fn hollow(&self, mesh: &Mesh) -> Option<usize> {
        self.covers.as_ref()?.cover.hollow(mesh)
    }

    /// Each place at which the device stands with its board, as the way from the axes of the board to those here.
    pub fn boards(&self) -> Vec<Pose> {
        self.bodies.iter().filter(|b| b.plate).map(|b| b.pose).collect()
    }

    /// What is met first on the way from a point near the board, and how far away it is. Both are in the axes of the board.
    pub fn first(&self, board: &Pose, at: V, way: V) -> Option<(First<'_>, f64)> {
        let (from, way) = (board.point(at), board.direction(way));
        let ahead = |b: &Body| b.through_all(from, way).into_iter().filter(|r| r[1] > TOUCH_MM).map(|r| r[0].max(0.0)).reduce(f64::min);
        let near = self.bodies.iter().filter_map(|b| Some((b, ahead(b)?))).min_by(|a, b| a.1.total_cmp(&b.1))?;
        let what = match near.0 {
            b if b.own => First::Device,
            b => First::Beside { name: &b.path, solid: b.solid },
        };
        Some((what, near.1))
    }

    /// What stands around the device, in the axes of its board: each with its name, and which of the solids it is, or a screw. None if
    /// the device is not in it. If it is there more than once, they stand around the first.
    pub fn around_device(&self) -> Option<Vec<(&str, Option<usize>, Mesh)>> {
        let back = self.to_device()?;
        let one = |b: &Body| {
            let corners = b.shape.corners.iter().map(|c| back(b.pose.point(*c))).collect();
            Mesh { corners, triangles: b.shape.triangles.clone() }
        };
        Some(self.bodies.iter().filter(|b| !b.own).map(|b| (b.path.as_str(), b.solid, one(b))).collect())
    }

    /// Where all pieces of the device in it begin and end, in the axes of its board.
    pub fn device_bounds(&self) -> Option<(V, V)> {
        let corners = self.bodies.iter().filter(|b| b.own).flat_map(|b| b.shape.corners.iter());
        corners.map(|c| (*c, *c)).reduce(|a, b| ([0, 1, 2].map(|i| a.0[i].min(b.0[i])), [0, 1, 2].map(|i| a.1[i].max(b.1[i]))))
    }

    /// A direction of this assembly in the axes of the board of the device. None if the device is not in it.
    pub fn way_of_device(&self, way: V) -> Option<V> {
        let to = self.bodies.iter().find(|b| b.own)?.pose;
        Some([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|axis| dot(to.direction(axis), way)))
    }

    /// The device and what stands around it, each with its name and the lowest and highest coordinates in the axes of its board.
    /// None if the device is not in it.
    pub fn reach_around_device(&self) -> Option<Vec<(&str, V, V)>> {
        let back = self.to_device()?;
        let all = self.bodies.iter().filter_map(|b| {
            let corners = b.shape.corners.iter().map(|c| back(b.pose.point(*c)));
            let ends =
                corners.map(|c| (c, c)).reduce(|a, b| ([0, 1, 2].map(|i| a.0[i].min(b.0[i])), [0, 1, 2].map(|i| a.1[i].max(b.1[i]))))?;
            Some((b.path.as_str(), ends.0, ends.1))
        });
        Some(all.collect())
    }

    /// Which of the solids stand where, those of the assemblies in it as well. Screws are not among them.
    pub fn solids_at(&self) -> Vec<(usize, Pose)> {
        self.bodies.iter().filter_map(|b| Some((b.solid?, b.pose))).collect()
    }

    /// What stands around the device, each with its mass in kg if its material is known. None if the device is not in it.
    pub fn beside_device(&self) -> Option<Vec<(&str, Option<f64>)>> {
        self.bodies.iter().find(|b| b.own)?;
        Some(self.bodies.iter().filter(|b| !b.own).map(|b| (b.path.as_str(), b.shape.mass.as_ref().map(|m| m.kg))).collect())
    }

    /// From here to the axes of the board of the device, the first if there are several.
    fn to_device(&self) -> Option<impl Fn(V) -> V + use<>> {
        let to = self.bodies.iter().find(|b| b.own)?.pose;
        Some(move |p: V| {
            let away = sub(p, to.at_mm);
            let m = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|axis| to.direction(axis));
            m.map(|axis| dot(axis, away))
        })
    }
}

/// The device or a piece of it, `Lamp.board`: what stands there, each with its name, in the axes of the board.
pub fn device(name: &str, bodies: Vec<Piece>) -> Assembled {
    let one = |(i, p): (usize, Piece)| {
        let body = Body::new(p.name, None, Arc::new(shape_of(p.mesh, None)), Pose::default(), (0, i));
        Body { own: true, plate: p.plate, ..body }
    };
    Assembled {
        name: name.into(),
        steps: Vec::new(),
        made: vec![(name.into(), 1)],
        bought: List::new(),
        within: Vec::new(),
        called: BTreeMap::new(),
        solid_of: BTreeMap::new(),
        mass: None,
        covers: None,
        bodies: bodies.into_iter().enumerate().map(one).collect(),
        gone: Vec::new(),
    }
}

/// Each assembly after those that are put into it. One whose solids could not be made is left out. `ready` is what [`device`]
/// gives, if one of them needs it. What a skin does not cover is not among the findings, see [`Assembled::uncovered`].
pub fn assemble(specs: &[AssemblySpec], solids: &[(&SolidSpec, &Solid)], ready: Vec<Assembled>) -> (Vec<Assembled>, Diags) {
    let mut diags = Diags::default();
    let mut used = vec![false; solids.len()];
    for s in specs.iter().flat_map(|a| &a.steps) {
        if let Step::Put(p) = s
            && let Some(i) = solids.iter().position(|s| s.0.name == p.what)
        {
            used[i] = true;
        }
    }
    let shapes: Vec<Option<Result<Arc<Shape>, Diag>>> = std::thread::scope(|s| {
        let one = |i: usize| used[i].then(|| shape(solids[i].0, solids[i].1).map(Arc::new));
        let running: Vec<_> = (0..solids.len()).map(|i| s.spawn(move || one(i))).collect();
        running.into_iter().map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    let mut known: Vec<Option<Arc<Shape>>> = Vec::new();
    for s in shapes {
        known.push(match s.transpose() {
            Ok(s) => s,
            Err(d) => {
                diags.push(d);
                None
            }
        });
    }
    let given = ready.len();
    let mut done = ready;
    for spec in specs {
        let mut site = Site { spec, solids, shapes: &known, before: &done, bodies: Vec::new(), gone: Vec::new(), diags: Diags::default() };
        let out = site.run();
        diags.extend(site.diags);
        done.extend(out);
    }
    let mut out = done.split_off(given);
    // Each fills a room of cells and needs none of the others.
    let skin = |a: &Assembled| specs.iter().find(|s| s.name == a.name)?.skin.as_ref();
    let mut worn: Vec<(&mut Assembled, &Skin)> = out.iter_mut().filter_map(|a| skin(a).map(|s| (a, s))).collect();
    for some in worn.chunks_mut(AT_ONCE) {
        std::thread::scope(|scope| {
            some.iter_mut().for_each(|(a, skin)| drop(scope.spawn(|| a.covers = a.covered(skin).map(Arc::new))));
        });
    }
    (out, diags)
}

fn shape(spec: &SolidSpec, solid: &Solid) -> Result<Shape, Diag> {
    let mesh = solid.mesh(ERROR_MM)?;
    let density = match &spec.stock {
        Some(stock) => Some(stock.kg / (solid.volume() * 1e-6)),
        None => Material::named(&spec.material).map(|m| m.density),
    };
    Ok(shape_of(mesh, density.map(|d| solid.mass(d))))
}

fn shape_of(mesh: Mesh, mass: Option<Mass>) -> Shape {
    Shape { rays: Rays::new(&mesh), corners: mesh.corners, triangles: mesh.triangles, mass }
}

impl Body {
    fn new(path: String, solid: Option<usize>, shape: Arc<Shape>, pose: Pose, group: (usize, usize)) -> Body {
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for c in &shape.corners {
            let p = pose.point(*c);
            low = [0, 1, 2].map(|i| low[i].min(p[i]));
            high = [0, 1, 2].map(|i| high[i].max(p[i]));
        }
        // What the axes of the assembly are in its own.
        let turn = [0, 1, 2].map(|i| {
            let mut axis = [0.0; 3];
            axis[i] = 1.0;
            pose.direction(axis)
        });
        Body { path, solid, shape, pose, turn, low, high, group, held: Vec::new(), own: false, plate: false, out_mm: 0.0, screw: None }
    }

    fn mesh(&self) -> Mesh {
        Mesh { corners: self.shape.corners.clone(), triangles: self.shape.triangles.clone() }.placed(&self.pose)
    }

    /// Whether one of these names means it, or something that it is in.
    fn is(&self, names: &[String]) -> bool {
        let of = |n: &String| self.path.strip_prefix(n.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
        names.iter().any(of)
    }

    /// Where the line from a point outside of it runs inside.
    fn through(&self, from: V, way: V) -> Vec<[f64; 2]> {
        self.shape.rays.through(self.turned(sub(from, self.pose.at_mm)), self.turned(way))
    }

    /// A way in its own axes.
    fn turned(&self, way: V) -> V {
        self.turn.map(|t| dot(t, way))
    }

    /// The same from any point.
    fn through_all(&self, from: V, way: V) -> Vec<[f64; 2]> {
        let far = 2.0 * (0..3).map(|i| (self.high[i] - from[i]).abs().max((from[i] - self.low[i]).abs())).fold(1.0, f64::max);
        self.through(sub(from, scale(way, far)), way).into_iter().map(|r| r.map(|d| d - far)).collect()
    }
}

/// What lines saw of two bodies.
#[derive(Clone, Copy, Default)]
struct Seen {
    /// Lines on which both are at the end, and how deep.
    inside: usize,
    deep_mm: f64,
    /// Lines on which one stands in the way of the other.
    blocks: usize,
    touches: usize,
    /// The least that the front of the moving one is in the back of the other, where it would only have to go back to be free.
    front_mm: Option<f64>,
}

/// The smaller of what there is.
fn least(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    [a, b].into_iter().flatten().reduce(f64::min)
}

/// Lines along which something moves.
struct Lines {
    axis: usize,
    way: V,
    start: f64,
}

impl Lines {
    fn at(&self, u: f64, v: f64) -> V {
        let mut p = [0.0; 3];
        p[(self.axis + 1) % 3] = u;
        p[(self.axis + 2) % 3] = v;
        p[self.axis] = self.start * self.way[self.axis];
        p
    }
}

/// How the moving and the standing body meet on a line. `reach_mm`: how far the moving one comes. `over_mm`: how much larger it is meant to be than its seat.
fn meet(moving: &[[f64; 2]], standing: &[[f64; 2]], reach_mm: f64, over_mm: f64) -> Seen {
    let mut seen = Seen::default();
    let Some(first) = moving.first() else { return seen };
    let begins = moving.iter().fold(f64::NEG_INFINITY, |far, m| far.max(m[1])) + reach_mm;
    for s in standing.iter().filter(|s| s[0] < begins - TOUCH_MM - over_mm) {
        if s[1] > first[0] + TOUCH_MM + over_mm {
            seen.blocks = 1;
        } else if s[1] > first[0] - TOUCH_MM {
            seen.touches = 1;
        }
        for m in moving {
            let deep = m[1].min(s[1]) - m[0].max(s[0]);
            if deep > TOUCH_MM + over_mm {
                seen.inside = 1;
                seen.deep_mm = seen.deep_mm.max(deep);
                if s[0] < m[0] && s[1] < m[1] {
                    seen.front_mm = least(seen.front_mm, Some(deep));
                }
            }
        }
    }
    seen
}

/// Pairs of a moving and a standing body that come near one another when the first ones arrive `from` there, from `reach_mm` away.
fn arrive(moving: &[Body], standing: &[&Body], from: (usize, bool), reach_mm: f64, over_mm: f64) -> BTreeMap<(usize, usize), Seen> {
    let (axis, forwards) = from;
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut way = [0.0; 3];
    way[axis] = if forwards { 1.0 } else { -1.0 };
    let along = |b: &Body| if forwards { b.low[axis] } else { -b.high[axis] };
    let start = moving.iter().chain(standing.iter().copied()).map(along).fold(f64::INFINITY, f64::min) - 1.0;
    let lines = Lines { axis, way, start };
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for b in moving {
        low = [low[0].min(b.low[u]), low[1].min(b.low[v])];
        high = [high[0].max(b.high[u]), high[1].max(b.high[v])];
    }
    let size = [high[0] - low[0], high[1] - low[1]];
    let near = |b: &Body| b.low[u] <= high[0] && b.high[u] >= low[0] && b.low[v] <= high[1] && b.high[v] >= low[1];
    let pitch = (size[0] * size[1] / LINES).sqrt().clamp(0.12, 1.0);
    let rows = (size[0] / pitch).ceil() as usize;
    let columns = (size[1] / pitch).ceil() as usize;
    let side = TOUCH_MM + over_mm;
    let sorted = |b: &Body| Columns::new(&b.shape.rays, |p| [b.pose.point(p)[u], b.pose.point(p)[v]]);
    let (of_moving, of_standing): (Vec<_>, Vec<_>) =
        (moving.iter().map(sorted).collect(), standing.iter().map(|b| if near(b) { sorted(b) } else { None }).collect());
    let through = |b: &Body, columns: &Option<Columns>, p: [f64; 2]| match columns {
        Some(c) => b.shape.rays.through_some(c.at(p), b.turned(sub(lines.at(p[0], p[1]), b.pose.at_mm)), b.turned(way)),
        None => b.through(lines.at(p[0], p[1]), way),
    };
    let over = |b: &Body, p: [f64; 2]| p[0] >= b.low[u] && p[0] <= b.high[u] && p[1] >= b.low[v] && p[1] <= b.high[v];
    let row = |i: usize, out: &mut BTreeMap<(usize, usize), Seen>| {
        for j in 0..columns {
            // Not in the middle of anything: there edges of triangles are.
            let p = [low[0] + (i as f64 + 0.4142) * pitch, low[1] + (j as f64 + 0.5858) * pitch];
            let mut under: Option<Vec<(usize, Vec<[f64; 2]>)>> = None;
            for (m, b) in moving.iter().enumerate().filter(|(_, b)| over(b, p)) {
                let runs = through(b, &of_moving[m], p);
                if runs.is_empty() {
                    continue;
                }
                let under = under.get_or_insert_with(|| {
                    let there = standing.iter().enumerate().filter(|(_, b)| over(b, p));
                    there.map(|(s, b)| (s, through(b, &of_standing[s], p))).filter(|(_, runs)| !runs.is_empty()).collect()
                });
                for (s, standing_runs) in under.iter() {
                    let mut seen = meet(&runs, standing_runs, reach_mm, over_mm);
                    if seen.blocks + seen.inside > 0 {
                        // A wall that is a hair too far to one side is no obstacle. Only the moving part is held aside: with both
                        // of them twice as much would pass, half of it at either face.
                        let standing = &standing_runs;
                        for [du, dv] in ASIDE {
                            let there = meet(&through(b, &of_moving[m], [p[0] + du * side, p[1] + dv * side]), standing, reach_mm, over_mm);
                            seen.blocks = seen.blocks.min(there.blocks);
                            seen.inside = seen.inside.min(there.inside);
                        }
                    }
                    if seen.blocks + seen.inside + seen.touches > 0 {
                        let sum = out.entry((m, *s)).or_default();
                        sum.blocks += seen.blocks;
                        sum.touches += seen.touches;
                        if seen.inside > 0 {
                            sum.inside += 1;
                            sum.deep_mm = sum.deep_mm.max(seen.deep_mm);
                            sum.front_mm = least(sum.front_mm, seen.front_mm);
                        }
                    }
                }
            }
        }
    };
    let threads = if rows * columns < 2000 { 1 } else { std::thread::available_parallelism().map_or(1, usize::from).min(rows) };
    let parts: Vec<BTreeMap<_, _>> = std::thread::scope(|s| {
        let row = &row;
        let one = move |t: usize| {
            let mut out = BTreeMap::new();
            (t..rows).step_by(threads).for_each(|i| row(i, &mut out));
            out
        };
        let running: Vec<_> = (0..threads).map(|t| s.spawn(move || one(t))).collect();
        running.into_iter().map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    let mut all: BTreeMap<(usize, usize), Seen> = BTreeMap::new();
    for (pair, seen) in parts.into_iter().flatten() {
        let sum = all.entry(pair).or_default();
        sum.inside += seen.inside;
        sum.blocks += seen.blocks;
        sum.touches += seen.touches;
        sum.deep_mm = sum.deep_mm.max(seen.deep_mm);
        sum.front_mm = least(sum.front_mm, seen.front_mm);
    }
    all
}

/// The same for a part that arrives turned and is swung into its place. Nothing may stand in its way before it is turned back,
/// and it may be deep in nothing while it is.
fn swung(swing: &Swing, moving: &[Body], standing: &[&Body], from: (usize, bool), over_mm: f64) -> BTreeMap<(usize, usize), Seen> {
    let turned = |share: f64| -> Vec<Body> {
        let one = |b: &Body| {
            let pose = swing.before(&b.pose, share);
            Body { own: b.own, plate: b.plate, ..Body::new(b.path.clone(), b.solid, b.shape.clone(), pose, b.group) }
        };
        moving.iter().map(one).collect()
    };
    let there = turned(1.0);
    let mut all = arrive(&there, standing, from, f64::INFINITY, over_mm);
    // What it touches on the way holds it nowhere.
    all.values_mut().for_each(|seen| seen.touches = 0);
    let (a, b) = ((swing.about.0 + 1) % 3, (swing.about.0 + 2) % 3);
    let away = |v: f64, axis: usize| (v - swing.over_mm[axis]).powi_(2);
    let far = |b_: &Body| away(b_.low[a], a).max(away(b_.high[a], a)) + away(b_.low[b], b).max(away(b_.high[b], b));
    let arc = moving.iter().map(far).fold(0.0, f64::max).sqrt() * swing.degrees.abs().to_radians();
    let steps = (arc / SWING_STEP_MM).ceil().max(4.0) as usize;
    for k in (0..steps).rev() {
        let now = turned(k as f64 / steps as f64);
        for (pair, seen) in arrive(&now, standing, from, f64::INFINITY, over_mm) {
            let sum = all.entry(pair).or_default();
            sum.inside = sum.inside.max(seen.inside);
            sum.deep_mm = sum.deep_mm.max(seen.deep_mm);
            if k == 0 {
                sum.touches = seen.touches;
            }
        }
    }
    all
}

struct Site<'a> {
    spec: &'a AssemblySpec,
    solids: &'a [(&'a SolidSpec, &'a Solid)],
    shapes: &'a [Option<Arc<Shape>>],
    before: &'a [Assembled],
    bodies: Vec<Body>,
    gone: Vec<(Body, usize)>,
    diags: Diags,
}

fn end(from: (usize, bool)) -> String {
    format!("{}{}", if from.1 { '+' } else { '-' }, ["x", "y", "z"][from.0])
}

/// `+x`, or three numbers.
fn whence(p: &Put) -> String {
    match p.askew {
        Some(way) => way.map(|v| format!("{}", (v * 1000.0).round() / 1000.0)).join(" "),
        None => {
            let mut out = String::new();
            for (b, next) in p.bends.iter().zip(p.bends.iter().skip(1).map(|b| b.from).chain([p.from])) {
                let start = if out.is_empty() { end(b.from) } else { std::mem::take(&mut out) };
                out = format!("{start}, then {} mm from {}", b.mm, end(next));
            }
            if out.is_empty() { end(p.from) } else { out }
        }
    }
}

/// See [`arrive`], along the axes with corners between them.
fn round_corners(p: &Put, moving: &[Body], standing: &[&Body], over_mm: f64) -> BTreeMap<(usize, usize), Seen> {
    let mut all = arrive(moving, standing, p.from, p.bends.last().map_or(f64::INFINITY, |b| b.mm), over_mm);
    let (mut away, mut next) = ([0.0; 3], p.from);
    for (i, b) in p.bends.iter().enumerate().rev() {
        away[next.0] += if next.1 { b.mm } else { -b.mm };
        next = b.from;
        let one = |x: &Body| {
            let pose = Pose { at_mm: add(x.pose.at_mm, away), ..x.pose };
            Body { own: x.own, plate: x.plate, ..Body::new(x.path.clone(), x.solid, x.shape.clone(), pose, x.group) }
        };
        let there: Vec<Body> = moving.iter().map(one).collect();
        let reach = if i > 0 { p.bends[i - 1].mm } else { f64::INFINITY };
        for (pair, seen) in arrive(&there, standing, b.from, reach, over_mm) {
            // Whatever it meets there is in its way, and nothing there holds it.
            if seen.blocks + seen.inside > 0 {
                all.entry(pair).or_default().blocks += seen.blocks + seen.inside;
            }
        }
    }
    all
}

/// See [`arrive`], along any line.
fn comes(p: &Put, moving: &[Body], standing: &[&Body], over_mm: f64) -> BTreeMap<(usize, usize), Seen> {
    let Some(turn) = p.askew.and_then(Pose::towards) else { return round_corners(p, moving, standing, over_mm) };
    // Everything is turned until it comes from above.
    let turn = turn.turned_back();
    let turned = |b: &Body| Body { own: b.own, ..Body::new(String::new(), b.solid, b.shape.clone(), b.pose.then(&turn), b.group) };
    let moving: Vec<Body> = moving.iter().map(turned).collect();
    let standing: Vec<Body> = standing.iter().map(|b| turned(b)).collect();
    arrive(&moving, &standing.iter().collect::<Vec<_>>(), (2, true), f64::INFINITY, over_mm)
}

/// `Cover, Housing and Motor`, each once.
fn listed(names: impl IntoIterator<Item = String>) -> String {
    let mut all: Vec<String> = Vec::new();
    for n in names {
        if !all.contains(&n) {
            all.push(n);
        }
    }
    match &all[..] {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

impl Site<'_> {
    fn run(&mut self) -> Option<Assembled> {
        let mut steps = Vec::new();
        let (mut made, mut bought) = (List::new(), List::new());
        let count = |list: &mut List, name: &str, n: usize| match list.iter_mut().find(|x| x.0 == name) {
            Some(x) => x.1 += n,
            None => list.push((name.into(), n)),
        };
        for (i, step) in self.spec.steps.iter().enumerate() {
            match step {
                Step::Put(p) => {
                    let (text, rests) = self.put(i, p)?;
                    let n = p.places.len();
                    if let Some(a) = self.before.iter().find(|a| a.name == p.what) {
                        a.made.iter().for_each(|x| count(&mut made, &x.0, x.1 * n));
                        a.bought.iter().for_each(|x| count(&mut bought, &x.0, x.1 * n));
                    } else if let Some((s, _)) = self.solids.iter().find(|s| s.0.name == p.what) {
                        match &s.stock {
                            Some(stock) => count(&mut bought, &stock.what, n),
                            None => count(&mut made, &s.name, n),
                        }
                    }
                    let clear_mm = self.clear(i, p);
                    let mut moves = p.askew.unwrap_or_default().map(|v| -v);
                    if p.askew.is_none() {
                        moves[p.from.0] = if p.from.1 { -1.0 } else { 1.0 };
                    }
                    let stock = self.solids.iter().find(|s| s.0.name == p.what).and_then(|s| s.0.stock.as_ref());
                    let screw = stock.filter(|s| s.what.to_lowercase().split(' ').any(|w| w == "screw")).map(|s| s.what.clone());
                    let act = Act::Put(Placed {
                        what: p.what.clone(),
                        places: n,
                        screw,
                        fast: p.fast,
                        tilted: p.tilted,
                        swung: p.swung.map(|s| s.degrees),
                        last_mm: p.bends.last().map(|b| b.mm),
                        rests,
                        screwed: false,
                        through: self.spec.steps[i..].iter().any(|s| {
                            matches!(s, Step::Screws(s) if s.part.strip_prefix(&p.name).is_some_and(|r| r.is_empty() || r.starts_with('.')))
                        }),
                        stock: stock.map(|s| s.what.clone()),
                        device: self.of_device(p),
                    });
                    steps.push(Done { act, name: p.name.clone(), text, moves: (i > 0).then_some(moves), clear_mm, at: Vec::new() });
                }
                Step::Screws(s) => {
                    let (act, text) = self.screws(i, s)?;
                    if let Act::Screws { order, n, .. } = &act {
                        count(&mut bought, order, *n);
                    }
                    steps.push(Done { act, name: s.name.clone(), text, moves: None, clear_mm: None, at: Vec::new() });
                }
                Step::Out(o) => {
                    let (act, text) = self.unscrew(i, o)?;
                    steps.push(Done { act, name: String::new(), text, moves: None, clear_mm: None, at: Vec::new() });
                }
                Step::Do(d) => {
                    steps.push(Done {
                        act: Act::Hands,
                        name: String::new(),
                        text: d.text.clone(),
                        moves: None,
                        clear_mm: None,
                        at: d.at.clone(),
                    });
                }
            }
        }
        self.loose();
        for (i, done) in steps.iter_mut().enumerate() {
            if let Act::Put(p) = &mut done.act {
                p.screwed = self.bodies.iter().any(|b| b.group.0 == i && !b.held.is_empty());
                // Those that come right after it and hold it need its holes in line as well.
                let next = self.spec.steps[i + 1..].iter().find(|s| !matches!(s, Step::Do(_)));
                p.through |= p.screwed && matches!(next, Some(Step::Screws(_)));
            }
        }
        let mut called = BTreeMap::new();
        for a in self.before.iter().filter(|a| self.spec.steps.iter().any(|s| matches!(s, Step::Put(p) if p.what == a.name))) {
            called.extend(a.called.clone());
        }
        let said = |name: &String, brief: &String| (!brief.is_empty()).then(|| (name.clone(), brief.clone()));
        called.extend(self.solids.iter().filter_map(|s| said(&s.0.name, &s.0.brief)));
        called.extend(said(&self.spec.name, &self.spec.brief));
        let solid = |b: &Body| Some((b.path.clone(), self.solids[b.solid?].0.name.clone()));
        let solid_of = self.bodies.iter().filter_map(solid).collect();
        let mass = self.mass();
        let put = |s: &Step| if let Step::Put(p) = s { Some(p.what.clone()) } else { None };
        let within = self.spec.steps.iter().filter_map(put).filter(|w| self.before.iter().any(|a| a.name == *w)).collect();
        Some(Assembled {
            name: self.spec.name.clone(),
            steps,
            made,
            bought,
            within,
            called,
            solid_of,
            mass,
            covers: None,
            bodies: std::mem::take(&mut self.bodies),
            gone: std::mem::take(&mut self.gone),
        })
    }

    fn of_device(&self, p: &Put) -> bool {
        self.before.iter().any(|a| a.name == p.what && a.bodies.iter().all(|b| b.own))
    }

    /// Copies of a solid or an assembly at one of its places.
    fn copies(&self, step: usize, p: &Put, place: usize) -> Option<Vec<Body>> {
        let pose = &p.places[place];
        if let Some(a) = self.before.iter().find(|a| a.name == p.what) {
            let moved = |b: &Body| {
                let path = if b.path.is_empty() { p.name.clone() } else { format!("{}.{}", p.name, b.path) };
                Body {
                    own: b.own,
                    plate: b.plate,
                    screw: b.screw.clone(),
                    ..Body::new(path, b.solid, b.shape.clone(), b.pose.then(pose), (step, place))
                }
            };
            return Some(a.bodies.iter().map(moved).collect());
        }
        let i = self.solids.iter().position(|s| s.0.name == p.what)?;
        Some(vec![Body::new(p.name.clone(), Some(i), self.shapes[i].clone()?, *pose, (step, place))])
    }

    /// In words, and which solids it stops at.
    fn put(&mut self, step: usize, p: &Put) -> Option<(String, Option<Vec<String>>)> {
        let over = if let Fast::Pressed { over_mm } = p.fast { over_mm } else { 0.0 };
        let (mut told, mut at_rest, mut all_rest) = (false, Vec::new(), true);
        let mut stops: Vec<String> = Vec::new();
        for place in 0..p.places.len() {
            let moving = self.copies(step, p, place)?;
            let standing: Vec<&Body> = self.bodies.iter().collect();
            let other = |x: &(&(usize, usize), &Seen)| !(moving[x.0.0].own && standing[x.0.1].own);
            let collides = |found: &BTreeMap<(usize, usize), Seen>| found.iter().filter(other).any(|x| x.1.inside + x.1.blocks > 0);
            let found = match &p.swung {
                Some(swing) => swung(swing, &moving, &standing, p.from, over),
                None => comes(p, &moving, &standing, over),
            };
            let name = |of: &Body| if p.places.len() > 1 { format!("{} at place {}", of.path, place + 1) } else { of.path.clone() };
            let inside = found.iter().filter(other).filter(|x| x.1.inside > 0).max_by_key(|x| x.1.inside);
            let blocks = found.iter().filter(other).filter(|x| x.1.blocks > 0 && !p.tilted).max_by_key(|x| x.1.blocks);
            let mut diag = None;
            if let Some(((m, s), seen)) = inside {
                let what = format!(
                    "{} would be up to {:.2} mm deep in {} along {}",
                    name(&moving[*m]),
                    seen.deep_mm,
                    standing[*s].path,
                    whence(p)
                );
                // The number that lets it in is told, for it is not the depth: that is measured along the way.
                let goes = |mm: &f64| !collides(&comes(p, &moving, &standing, *mm));
                let tight = PRESSED_MM.iter().filter(|mm| **mm > over && p.swung.is_none());
                let tight = if tight.clone().next_back().is_some_and(goes) { tight.copied().find(goes) } else { None };
                let tight = tight.map_or(String::new(), |mm| format!(", or say `pressed {mm}mm` if it is meant to sit that tight"));
                diag = Some((what, format!("move one of them, or make room for it{tight}")));
            } else if let Some(((m, s), _)) = blocks {
                let what = format!(
                    "{} does not get to its place: {} is in the way when it comes from {}",
                    name(&moving[*m]),
                    standing[*s].path,
                    whence(p)
                );
                let help = "put it earlier, let it come from another side with `from x`, `from back z` or the like, round a corner with `from y then z 8mm`, tilt it in, `swung y 7deg over 0mm 0mm 40mm`, or say `tilted` if nobody is to follow its way";
                diag = Some((what, help.to_string()));
            }
            let rests: Vec<String> = found.iter().filter(|x| x.1.touches > 0).map(|((_, s), _)| standing[*s].path.clone()).collect();
            for i in found.iter().filter(|x| x.1.touches > 0).filter_map(|((_, s), _)| standing[*s].solid) {
                let name = &self.solids[i].0.name;
                if !stops.contains(name) {
                    stops.push(name.clone());
                }
            }
            all_rest &= !rests.is_empty();
            at_rest.extend(rests);
            if let Some((what, help)) = diag.filter(|_| !told) {
                told = true;
                self.diags
                    .push(Diag::error("M009", format!("{}: {what}", self.spec.name)).about(&p.name).at_opt(p.span.as_ref()).help(help));
            }
            self.bodies.extend(moving);
        }
        let many = if p.places.len() > 1 { format!("{} times ", p.places.len()) } else { String::new() };
        let what = if p.name == p.what { p.name.clone() } else { format!("{} as {}", p.what, p.name) };
        let verb = match p.fast {
            Fast::Loose => "put",
            Fast::Glued => "glue",
            Fast::Pressed { .. } => "press",
        };
        let mut text = format!("{verb} {many}{what}");
        if step > 0 {
            text += &format!(", from {}{}", whence(p), if p.tilted { ", tilted on a way that nobody has looked at" } else { "" });
            if let Some(s) = &p.swung {
                let [x, y, z] = s.over_mm;
                text += &format!(", turned by {} degrees about {} over {x}, {y}, {z} mm, and swing it back", s.degrees, end(s.about));
            }
            text += &match p.fast {
                // It has screws of its own.
                _ if self.of_device(p) && !all_rest => String::new(),
                _ if all_rest => format!(", until it meets {}", listed(at_rest)),
                Fast::Loose => ", and hold it: nothing stops it at its place".into(),
                _ => ", no farther than its place: nothing stops it there".into(),
            };
        }
        Some((text, all_rest.then_some(stops)))
    }

    /// See [`Done::clear_mm`].
    fn clear(&self, step: usize, p: &Put) -> Option<f64> {
        /// So many corners of each solid are followed, a little beside it.
        const CORNERS: usize = 16;
        const BESIDE_MM: f64 = 1.0;
        if step == 0 || p.tilted || p.swung.is_some() {
            return None;
        }
        let mut back = p.askew.unwrap_or_default();
        if p.askew.is_none() {
            back[p.from.0] = if p.from.1 { 1.0 } else { -1.0 };
        }
        let (mine, others): (Vec<&Body>, Vec<&Body>) = self.bodies.iter().partition(|b| b.group.0 == step);
        let mut clear = 0.0_f64;
        for m in mine {
            let all = &m.shape.corners;
            let middle = scale(add(m.low, m.high), 0.5);
            for c in all.iter().step_by(all.len().div_ceil(CORNERS).max(1)) {
                let at = m.pose.point(*c);
                let away = sub(at, middle);
                let away = sub(away, scale(back, dot(away, back)));
                let from = add(at, scale(away, BESIDE_MM / dot(away, away).sqrt().max(BESIDE_MM)));
                let ends = others.iter().flat_map(|b| b.through_all(from, back)).map(|r| r[1]);
                clear = ends.fold(clear, f64::max);
            }
        }
        // Before its last corner it stands on another line.
        Some(p.bends.last().map_or(clear, |b| clear.min(b.mm)))
    }

    /// Warns of what falls out again.
    fn loose(&mut self) {
        let mut loose = Vec::new();
        for (i, step) in self.spec.steps.iter().enumerate().skip(1) {
            let Step::Put(p) = step else { continue };
            if p.fast != Fast::Loose || self.of_device(p) {
                continue;
            }
            for place in 0..p.places.len() {
                let (mine, others): (Vec<&Body>, Vec<&Body>) = self.bodies.iter().partition(|b| b.group == (i, place));
                if mine.iter().any(|b| !b.held.is_empty()) {
                    continue;
                }
                let mine: Vec<Body> = mine.into_iter().cloned().collect();
                if comes(p, &mine, &others, 0.0).values().all(|s| s.blocks == 0) {
                    loose.push(p);
                    break;
                }
            }
        }
        for p in loose {
            let what = format!("{}: nothing holds {}, it comes off the way it came", self.spec.name, p.name);
            let help = "add `screws`, put something in front of it, or say how it stays: `glued` or `pressed`";
            self.diags.push(Diag::warning("M011", what).about(&p.name).at_opt(p.span.as_ref()).help(help));
        }
    }

    /// Of all together, about their common centre.
    fn mass(&self) -> Option<Mass> {
        let mut all = Vec::new();
        for b in &self.bodies {
            let m = b.shape.mass.as_ref()?;
            all.push((m, b));
        }
        let kg: f64 = all.iter().map(|x| x.0.kg).sum();
        if kg == 0.0 {
            return Some(Mass { kg, centre_mm: [0.0; 3], inertia: [0.0; 6] });
        }
        let at = |m: &Mass, b: &Body| b.pose.point(m.centre_mm);
        let centre_mm = all.iter().fold([0.0; 3], |sum, (m, b)| add(sum, scale(at(m, b), m.kg / kg)));
        let mut inertia = [0.0; 6];
        for (m, b) in all {
            let [xx, yy, zz, xy, xz, yz] = m.inertia;
            let own = [[xx, xy, xz], [xy, yy, yz], [xz, yz, zz]];
            let away = scale(sub(at(m, b), centre_mm), 1e-3);
            let turn = b.pose.matrix();
            for (k, (i, j)) in [(0, 0), (1, 1), (2, 2), (0, 1), (0, 2), (1, 2)].into_iter().enumerate() {
                let turned: f64 = (0..3).flat_map(|p| (0..3).map(move |q| (p, q))).map(|(p, q)| turn[i][p] * own[p][q] * turn[j][q]).sum();
                let far = if i == j { dot(away, away) } else { 0.0 } - away[i] * away[j];
                inertia[k] += turned + m.kg * far;
            }
        }
        Some(Mass { kg, centre_mm, inertia })
    }
}

/// Where the head of a screw sits in a hole.
#[derive(Clone, Copy, PartialEq)]
enum Seat {
    /// So deep in a step, or on the surface.
    Flat(f64),
    /// In a cone so wide.
    Cone(f64),
}

fn seat(form: &Form) -> Seat {
    if let Form::Turned { outline } = form
        && let Loop::Path { start, pieces } = &outline.outer
        && let [a, b, ..] = pieces[..]
        && *start == [0.0, 0.0]
        && a.to[1] == 0.0
        && pieces.len() >= 5
    {
        return if a.to[0] == b.to[0] { Seat::Flat(b.to[1]) } else { Seat::Cone(2.0 * a.to[0]) };
    }
    Seat::Flat(0.0)
}

/// The place of one screw: a point on its axis, the way it goes in, and two across.
struct Axis {
    at: V,
    /// How far below the beginning of the hole the head sits.
    sunk: f64,
    way: V,
    across: [V; 2],
}

impl Axis {
    /// So far from the axis at one of twelve hours, so deep.
    fn point(&self, far: f64, hour: usize, deep: f64) -> V {
        let (s, c) = ((hour as f64 + 0.27) / 12.0 * std::f64::consts::TAU).sin_cos_();
        let side = add(scale(self.across[0], far * c), scale(self.across[1], far * s));
        add(add(self.at, side), scale(self.way, deep))
    }
}

/// What a screw meets.
struct Looked {
    /// What is wrong, and what helps.
    wrong: Option<(String, &'static str)>,
    /// Nothing is in their way, and nothing is there for them to turn in.
    no_thread: bool,
    /// How deep the thread sits in material.
    deep_mm: f64,
    gap_mm: f64,
    /// The bodies whose thread it is, and all that it holds together.
    threads: Vec<usize>,
    holds: Vec<usize>,
}

impl Site<'_> {
    fn screws(&mut self, step: usize, s: &Screws) -> Option<(Act, String)> {
        let which = THREADS.iter().position(|t| t.wide_mm == s.wide_mm)?;
        let thread = THREADS[which];
        let owners: Vec<usize> =
            (0..self.bodies.len()).filter(|i| self.bodies[*i].path == s.part && self.bodies[*i].solid.is_some()).collect();
        let (spec, _) = self.solids[self.bodies[*owners.first()?].solid?];
        let feature = spec.features.iter().find(|f| f.name == s.hole)?;
        let Work::Cut { form, places } = &feature.work else { return None };
        let seat = seat(form);
        let about = |d: Diag| d.about(&s.name).at_opt(s.span.as_ref());
        let cone = matches!(seat, Seat::Cone(_));
        let Some((head, standard)) = head(&s.kind, which, cone) else {
            let what = format!("{}: the screws {} have no head for the cone of {}.{}", self.spec.name, s.name, s.part, s.hole);
            self.diags.push(about(Diag::error("M010", what).help("leave out `button`: screws in a cone are countersunk")));
            return None;
        };
        let deep = match seat {
            Seat::Flat(deep) => deep,
            // In a cone narrower than its edge would be it stands out.
            Seat::Cone(wide) => (wide - head.sharp_mm) / 2.0,
        };
        let size =
            if s.kind == Kind::Tapping { format!("{} x {}", s.wide_mm, s.long_mm) } else { format!("M{} x {}", s.wide_mm, s.long_mm) };
        let order = format!("screw {size} {standard}");
        let mut worst: Option<Looked> = None;
        let (mut n, mut threads, mut held, mut bodies) = (0, Vec::new(), Vec::new(), Vec::new());
        let shape = Arc::new(screw(&thread, s.long_mm, &head, seat).map_err(|d| self.diags.push(d)).ok()?);
        // From the other end the hole is a plain one.
        let turned = match form {
            Form::Cylinder { height, .. } if s.back => Pose { at_mm: [0.0, 0.0, *height], ..Pose::facing(2, false) },
            _ if s.back => {
                self.diags.push(about(
                    Diag::error("M010", format!("{}: {}.{} has its heads on one side only", self.spec.name, s.part, s.hole))
                        .help("leave out `back`"),
                ));
                return None;
            }
            _ => Pose::default(),
        };
        for owner in &owners {
            for place in places {
                let pose = turned.then(place).then(&self.bodies[*owner].pose);
                let deep = if cone { deep } else { deep.max(self.surface(&pose, *owner, head.wide_mm / 2.0, form)) };
                let turned = |v: V| pose.direction(v);
                let axis = Axis {
                    at: pose.point([0.0, 0.0, deep]),
                    sunk: deep,
                    way: turned([0.0, 0.0, 1.0]),
                    across: [turned([1.0, 0.0, 0.0]), turned([0.0, 1.0, 0.0])],
                };
                let looked = self.look(&axis, *owner, s, &thread, &head, seat);
                threads.extend(looked.threads.iter().map(|i| self.bodies[*i].path.clone()));
                held.extend(looked.holds.iter().chain(&looked.threads).copied());
                let sunk = Pose { at_mm: axis.at, ..pose };
                // Half as long again as the way that it sinks in, so that its line to the hole is seen.
                let out_mm = 1.8 * s.long_mm + self.out_of(&axis, head.wide_mm / 2.0);
                let above = if cone { 0.0 } else { head.high_mm };
                let need_mm = (above + s.long_mm).max(above - head.socket_mm + head.arm_mm);
                let turned = Turned {
                    size: size.clone(),
                    order: order.clone(),
                    part: spec.name.clone(),
                    long_mm: s.long_mm,
                    wide_mm: head.wide_mm,
                    need_mm,
                };
                let body = Body::new(s.name.clone(), None, shape.clone(), sunk, (step, n));
                bodies.push(Body { out_mm, screw: Some(Arc::new(turned)), ..body });
                n += 1;
                let worse = worst.as_ref().is_none_or(|w| w.wrong.is_none() && (looked.wrong.is_some() || looked.deep_mm < w.deep_mm));
                if worse {
                    worst = Some(looked);
                }
            }
        }
        // Over a gap they may pull something against another thing beside them, such as the ring of a bearing.
        let gap_mm = worst.as_ref().filter(|w| w.wrong.is_none()).map_or(0.0, |w| w.gap_mm);
        let gap_mm =
            if gap_mm > GAP_MM { self.pulls(owners[0], &places[0].then(&self.bodies[owners[0]].pose), s.back, gap_mm) } else { gap_mm };
        for i in held {
            self.bodies[i].held.push(step);
        }
        self.bodies.extend(bodies);
        let worst = worst?;
        let name = format!("{}: the screws {}", self.spec.name, s.name);
        if let Some((what, help)) = worst.wrong {
            let said = about(Diag::error("M010", format!("{name} {what}")).help(help));
            self.diags.push(if worst.no_thread { said.data(json!({ "no_thread": true })) } else { said });
        } else {
            // A thin nut of ISO 4035 is about so high; plastic asks for more.
            let least = s.wide_mm * if s.kind == Kind::Tapping { 1.5 } else { 0.55 };
            if worst.deep_mm < least - TOUCH_MM {
                let deep = worst.deep_mm;
                // Two equal numbers would say nothing.
                let digits = if format!("{deep:.1}") == format!("{least:.1}") { 2 } else { 1 };
                let what = format!("{name} sit only {deep:.digits$} mm deep in their thread, {least:.digits$} mm are the least");
                self.diags.push(about(
                    Diag::warning("M010", what).help("take longer ones; in aluminium or plastic one to two diameters are usual"),
                ));
            }
            let soft = |i: &usize| {
                let (spec, _) = self.solids[self.bodies[*i].solid?];
                Material::named(&spec.material).filter(Material::is_soft).map(|m| (&self.bodies[*i].path, m.name))
            };
            if let Some((path, of)) = worst.threads.iter().find_map(soft) {
                let what = format!("{name} have their thread in {path}, and {of} gives way like rubber: they pull out");
                self.diags.push(about(
                    Diag::warning("M010", what)
                        .help("turn them into a nut or something stiff behind it, or say that the soft part is `glued` or `pressed`"),
                ));
            }
            if gap_mm > GAP_MM {
                let what = format!("{name} pull across a gap of {gap_mm:.2} mm");
                self.diags.push(about(Diag::warning("M010", what).help("let what they press together touch, or put a spacer between")));
            }
        }
        let mut solids: Vec<String> = Vec::new();
        for i in &worst.threads {
            let name = self.bodies[*i].solid.map(|i| self.solids[i].0.name.clone());
            solids.extend(name.filter(|n| !solids.contains(n)));
        }
        let into = listed(threads);
        let text = format!(
            "turn {n} {} {size} in through {}.{}, {:.1} mm into {into}",
            if n == 1 { "screw" } else { "screws" },
            s.part,
            s.hole,
            worst.deep_mm
        );
        Some((Act::Screws { order, size, n, part: spec.name.clone(), into: solids, deep_mm: worst.deep_mm }, text))
    }

    /// How far above its head the well around a screw ends, and a little more.
    fn out_of(&self, axis: &Axis, wide: f64) -> f64 {
        /// The wall of a well is looked for so far beside the head, and goes on over gaps so wide.
        const BESIDE_MM: f64 = 1.5;
        const OVER_MM: f64 = 3.0;
        let back = scale(axis.way, -1.0);
        let ends = (0..12).step_by(3).map(|hour| {
            let from = axis.point(wide + BESIDE_MM, hour, 0.0);
            let mut runs: Vec<[f64; 2]> = self.bodies.iter().flat_map(|b| b.through_all(from, back)).collect();
            runs.sort_by(|a, b| a[0].total_cmp(&b[0]));
            runs.iter().fold(0.0, |end: f64, r| if r[0] <= end + OVER_MM { end.max(r[1]) } else { end })
        });
        ends.fold(0.0, f64::max) + OVER_MM
    }

    /// How far a screw in one of its holes pulls a body until it lies on something, wherever that is: no farther than `gap_mm`.
    fn pulls(&self, owner: usize, hole: &Pose, back: bool, gap_mm: f64) -> f64 {
        let way = hole.direction([0.0, 0.0, 1.0]).map(|v| if back { -v } else { v });
        let Some(turn) = Pose::towards(scale(way, -1.0)).map(|p| p.turned_back()) else { return gap_mm };
        let turned = |b: &Body, by: f64| {
            let there = b.pose.then(&turn);
            let there = Pose { at_mm: add(there.at_mm, [0.0, 0.0, -by]), ..there };
            Body::new(String::new(), b.solid, b.shape.clone(), there, b.group)
        };
        let others: Vec<Body> = self.bodies.iter().enumerate().filter(|(i, _)| *i != owner).map(|(_, b)| turned(b, 0.0)).collect();
        let others: Vec<&Body> = others.iter().collect();
        let found = |by: f64| arrive(&[turned(&self.bodies[owner], by)], &others, (2, true), f64::INFINITY, 0.0);
        // What is pressed in is a little deep in others from the beginning. If that is so at its front it lies on them; a plug that is held
        // from its sides is as deep in them as it is long, and may still be pulled down.
        let still = found(0.0);
        if still.values().any(|s| s.front_mm.is_some_and(|mm| mm <= PRESSED_MM[PRESSED_MM.len() - 1] + TOUCH_MM)) {
            return 0.0;
        }
        let lies = |found: &BTreeMap<(usize, usize), Seen>| {
            found.iter().any(|(pair, s)| s.touches > 0 || s.inside > 0 && still.get(pair).is_none_or(|x| x.inside == 0))
        };
        if lies(&still) {
            return 0.0;
        }
        if !lies(&found(gap_mm)) {
            return gap_mm;
        }
        let (mut free, mut on) = (0.0, gap_mm);
        while on - free > TOUCH_MM / 2.0 {
            let middle = (free + on) / 2.0;
            if lies(&found(middle)) { on = middle } else { free = middle }
        }
        // They count as touching a little before they do.
        (on + TOUCH_MM).min(gap_mm)
    }

    /// Where a plain hole comes out of the solid below a head so wide: it may begin above it.
    fn surface(&self, pose: &Pose, owner: usize, far: f64, form: &Form) -> f64 {
        let Form::Cylinder { height, .. } = form else { return 0.0 };
        let way = pose.direction([0.0, 0.0, 1.0]);
        // At the rim of the head as well, for the surface may be bent.
        let around = [0.1, TOUCH_MM].into_iter().flat_map(|less| (0..12).map(move |hour| (far - less, hour)));
        let begins = around.filter_map(|(far, hour)| {
            let (s, c) = (f64::from(hour) / 12.0 * std::f64::consts::TAU + 0.1).sin_cos_();
            let runs = self.bodies[owner].through_all(pose.point([far * c, far * s, 0.0]), way);
            runs.into_iter().find(|r| r[1] > TOUCH_MM).map(|r| r[0].max(0.0))
        });
        let first = begins.fold(f64::INFINITY, f64::min);
        if first < *height { first } else { 0.0 }
    }

    /// What is above the head of a screw nearer than this, and how near.
    fn above(&self, axis: &Axis, wide_mm: f64, need_mm: f64) -> Option<(f64, usize)> {
        let back = scale(axis.way, -1.0);
        let mut first: Option<(f64, usize)> = None;
        for far in [0.0, wide_mm / 4.0, wide_mm / 2.0 - TOUCH_MM] {
            for hour in 0..12 {
                let from = axis.point(far, hour, -TOUCH_MM);
                for (i, b) in self.bodies.iter().enumerate() {
                    let near = b.through_all(from, back).into_iter().find(|r| r[1] > 0.0).map(|r| r[0].max(0.0));
                    if let Some(d) = near.filter(|d| *d < need_mm && first.is_none_or(|f| *d < f.0)) {
                        first = Some((d, i));
                    }
                }
            }
        }
        first
    }

    /// All screws of one step come out: what they held is held by the others alone, and somebody has to reach them.
    fn unscrew(&mut self, step: usize, o: &Unscrew) -> Option<(Act, String)> {
        let (out, rest): (Vec<Body>, Vec<Body>) =
            std::mem::take(&mut self.bodies).into_iter().partition(|b| b.screw.is_some() && b.path == o.screws);
        self.bodies = rest;
        let turned = out.first()?.screw.clone()?;
        // Those of this assembly; in one that was put here only its own steps know who holds what.
        for b in out.iter().filter(|b| b.group.0 < step && !o.screws.contains('.')) {
            self.bodies.iter_mut().for_each(|x| x.held.retain(|s| *s != b.group.0));
        }
        let n = out.len();
        let mut blocked = None;
        for mut b in out {
            let of = |axis| b.pose.direction(axis);
            let across = [of([1.0, 0.0, 0.0]), of([0.0, 1.0, 0.0])];
            let axis = Axis { at: b.pose.at_mm, sunk: 0.0, way: of([0.0, 0.0, 1.0]), across };
            let near = self.above(&axis, turned.wide_mm, turned.need_mm);
            blocked = blocked.or(near.map(|(d, i)| (d, self.bodies[i].path.clone())));
            b.out_mm = 1.8 * turned.long_mm + self.out_of(&axis, turned.wide_mm / 2.0);
            self.gone.push((b, step));
        }
        if let Some((d, path)) = blocked {
            let need = turned.need_mm;
            let what = format!(
                "{}: the screws {} cannot be taken out again: {path} is {d:.1} mm above them, and they and their key need {need:.1} mm",
                self.spec.name, o.screws
            );
            self.diags.push(
                Diag::error("M010", what)
                    .about(&o.screws)
                    .at_opt(o.span.as_ref())
                    .help(format!("take them out before {path} is put there")),
            );
        }
        let text = format!("take {n} {} {} out again: {}", if n == 1 { "screw" } else { "screws" }, turned.size, o.screws);
        let act = Act::Out { order: turned.order.clone(), size: turned.size.clone(), n, part: turned.part.clone() };
        Some((act, text))
    }

    fn look(&self, axis: &Axis, owner: usize, s: &Screws, thread: &Thread, head: &Head, seat: Seat) -> Looked {
        let mut out = Looked { wrong: None, no_thread: false, deep_mm: 0.0, gap_mm: f64::INFINITY, threads: Vec::new(), holds: Vec::new() };
        let cone = if let Seat::Cone(wide) = seat { Some(wide) } else { None };
        if let Some(wide) = cone
            && wide < head.wide_mm - TOUCH_MM
        {
            out.wrong = Some((
                format!("stand out: their heads are {} mm wide at least and the cone {wide} mm", head.wide_mm),
                "make the cone wider",
            ));
            return out;
        }
        // The way of the head: the screw comes with its tip first, and then the key is put in.
        let above = if cone.is_some() { 0.0 } else { head.high_mm };
        let need = (axis.sunk + above + s.long_mm).max(above - head.socket_mm + head.arm_mm);
        if let Some((d, i)) = self.above(axis, head.wide_mm, need) {
            let path = &self.bodies[i].path;
            out.wrong = Some(if i == owner && d < head.high_mm {
                (
                    format!("do not go into {path}: their heads are {} mm wide", head.wide_mm),
                    "make the `head` of the hole wider, or take smaller screws",
                )
            } else {
                (
                    format!("cannot be reached: {path} is {d:.1} mm above them, and they and their key need {need:.1} mm"),
                    "turn them in before that is put, or take shorter ones",
                )
            });
            return out;
        }
        // The shank, just inside of the thread that it turns in.
        let tip = s.long_mm - TOUCH_MM;
        let begin = if cone.is_some() { head.high_mm } else { TOUCH_MM };
        let core = (thread.wide_mm - 1.0825 * thread.pitch_mm) / 2.0 - TOUCH_MM;
        let runs = |far: f64, hour: usize| {
            let from = axis.point(far, hour, 0.0);
            let all = self.bodies.iter().enumerate().flat_map(move |(i, b)| b.through_all(from, axis.way).into_iter().map(move |r| (i, r)));
            all.filter(move |(_, r)| r[1] > begin && r[0] < tip).map(move |(i, r)| (i, [r[0].max(begin), r[1].min(tip)]))
        };
        let met = [0.0, core / 2.0, core].into_iter().flat_map(|far| (0..12).flat_map(move |hour| runs(far, hour)));
        if let Some((i, r)) = met.min_by(|a, b| a.1[0].total_cmp(&b.1[0])) {
            let what = format!("meet {} after {:.1} of their {} mm", self.bodies[i].path, r[0], s.long_mm);
            out.wrong = Some((what, "take shorter ones, or make the hole there deeper, wider or in line with theirs"));
            return out;
        }
        // What the thread cuts into.
        let flank = (thread.wide_mm - 0.35 * thread.pitch_mm) / 2.0;
        let mut bites: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
        for hour in 0..12 {
            for (i, r) in runs(flank, hour) {
                let b = bites.entry(i).or_insert((0.0, f64::INFINITY));
                *b = (b.0 + (r[1] - r[0]) / 12.0, b.1.min(r[0]));
            }
        }
        bites.retain(|_, b| b.0 >= thread.pitch_mm / 2.0);
        if bites.contains_key(&owner) {
            let what = format!("cut into {}, which they should pull", self.bodies[owner].path);
            out.wrong = Some((what, "make its hole wider than the screw, or say the hole on the other side"));
            return out;
        }
        out.deep_mm = bites.values().map(|b| b.0).sum();
        let Some(first) = bites.values().map(|b| b.1).min_by(f64::total_cmp) else {
            out.no_thread = true;
            out.wrong = Some((
                format!("find no thread in their {} mm", s.long_mm),
                "take longer ones, put a nut or an insert there first, or drill the hole as wide as the core of the thread",
            ));
            return out;
        };
        out.threads = bites.into_keys().collect();
        // What lies between the head and the thread.
        for hour in 0..12 {
            let mut all: Vec<(usize, [f64; 2])> = runs(head.wide_mm / 2.0 - 0.1, hour).filter(|(_, r)| r[0] < first).collect();
            all.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]).then(a.0.cmp(&b.0)));
            let (mut gap, mut until) = (0.0, None::<f64>);
            for (i, r) in &all {
                if let Some(until) = until {
                    gap += (r[0] - until).max(0.0);
                }
                until = Some(until.unwrap_or(r[1]).max(r[1]));
                if !out.holds.contains(i) {
                    out.holds.push(*i);
                }
            }
            gap += (first - until.unwrap_or(first)).max(0.0);
            out.gap_mm = out.gap_mm.min(gap);
        }
        out
    }
}

/// From the underside of a flat head, or from the top of a countersunk one, along z.
fn screw(thread: &Thread, long_mm: f64, head: &Head, seat: Seat) -> Result<Shape, Diag> {
    let shank = Form::Cylinder { radius: thread.wide_mm / 2.0, height: long_mm };
    let spec = SolidSpec::new("screw", "").add("shank", shank, &[Pose::default()]);
    let (wide, high) = (head.wide_mm / 2.0, head.high_mm);
    let spec = match seat {
        Seat::Flat(_) => spec.add("head", Form::Cylinder { radius: wide, height: high }, &[Pose::at(0.0, 0.0, -high)]),
        Seat::Cone(_) => {
            // The edge is no sharp one, so it begins as a cylinder.
            let edge = (head.sharp_mm - head.wide_mm) / 2.0;
            let mut corners = vec![[0.0, 0.0], [wide, 0.0]];
            corners.extend((edge > 0.0).then_some([wide, edge]));
            corners.extend([[thread.wide_mm / 2.0, high], [0.0, high]]);
            let outline = Loop::polygon(&corners);
            spec.add("head", Form::Turned { outline: outline.into() }, &[Pose::default()])
        }
    };
    let solid = build(&spec)?;
    Ok(shape_of(solid.mesh(ERROR_MM)?, Some(solid.mass(STEEL))))
}
