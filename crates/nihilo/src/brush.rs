//! The scene of a page as a picture that needs no browser and no graphics card: for whoever cannot look at a page, and for a camera in a
//! scene. The same scene gives the same bytes. It is lit as on the page, but plainer: one lamp with its shadow and an even room.

use crate::board_picture::{Rgb, encode};
use crate::scene::{V, along, cross, dot, unit};
use crate::sight::Camera;
use crate::view::pack::{Reader, unpack};
use nihilo_ir::base64;
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Lens, PictureMode};
use nihilo_motion::film::Tie;
use nihilo_motion::model::Shape;
use nihilo_motion::space::{Pose, Turn};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Of a skin, see [`nihilo_motion::film::Skin`].
const SKIN_STEP_MM: f64 = 0.01;
/// Two faces that meet more sharply than by some 38 degrees have an edge between them.
const CREASE: f64 = 0.788;
/// A rod, as page/scene.js paints it.
const ROD: [u8; 3] = [0xb4, 0xb8, 0xbd];
/// Flat sides of a round thing, and pieces from its pole to its pole.
const SIDES: usize = 32;
const RINGS: usize = 12;

/// What the block `scene` of a page says, as far as it is drawn.
#[derive(Deserialize)]
struct Told {
    links: Vec<Link>,
    #[serde(default)]
    rods: Vec<Tie>,
    /// What stands in the world by itself.
    #[serde(default)]
    around: Vec<Solid>,
    shapes: Vec<Skin>,
    models: Vec<Model>,
    boards: Vec<Board>,
}
#[derive(Deserialize)]
struct Link {
    parent: Option<usize>,
    stands: Pose,
    #[serde(default)]
    skins: Vec<Worn>,
    #[serde(default)]
    solids: Vec<Solid>,
}
#[derive(Deserialize)]
struct Skin {
    corners: Vec<i64>,
    triangles: Vec<i64>,
}
#[derive(Deserialize)]
struct Worn {
    shape: usize,
    pose: Pose,
    colour: Option<String>,
}
#[derive(Deserialize)]
struct Solid {
    pose: Pose,
    shape: Shape,
    colour: Option<String>,
}
#[derive(Deserialize)]
struct Board {
    link: Option<usize>,
    pose: Option<Pose>,
    model: usize,
}
#[derive(Deserialize)]
struct Model {
    board: Sides,
    stuffs: Vec<Stuff>,
    meshes: Vec<MeshText>,
    items: Vec<Item>,
}
#[derive(Deserialize)]
struct Sides {
    width: f64,
    height: f64,
    top: String,
    bottom: String,
    margin: f64,
    metal: [u8; 3],
}
#[derive(Clone, Copy, Deserialize)]
struct Stuff {
    rgb: [u8; 3],
    metal: f64,
    rough: f64,
}
#[derive(Deserialize)]
struct MeshText {
    points: usize,
    step: f64,
    data: String,
    runs: Vec<(usize, usize)>,
}
#[derive(Deserialize)]
struct Item {
    kind: String,
    mesh: usize,
    at: V,
    x: [f64; 2],
    y: [f64; 2],
    up: f64,
}

/// How a surface looks: its colour in linear light, how much of a metal it is, and how rough.
#[derive(Clone, Copy)]
struct Paint {
    colour: V,
    metal: f64,
    rough: f64,
}

#[derive(Clone)]
struct Triangle {
    /// Millimetres, in the axes of its body.
    at: [V; 3],
    /// Where the surface looks at each corner.
    out: [V; 3],
    paint: Paint,
    /// Of a face of a board: of which model, and whether it is the upper one.
    printed: Option<(usize, bool)>,
}

struct Body {
    link: Option<usize>,
    /// Goes with two links instead.
    tie: Option<Tie>,
    /// Millimetres.
    pose: Pose,
    triangles: Vec<Triangle>,
}

/// One side of a board.
struct Photo {
    size: [usize; 2],
    pixels: Vec<V>,
}

struct Plate {
    /// Width, height, margin of the pictures.
    size: [f64; 3],
    metal: V,
    sides: [Photo; 2],
}

/// Where somebody stands and looks, in millimetres.
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    pub at: V,
    pub right: V,
    pub up: V,
    /// From what is looked at to the eye.
    pub back: V,
    /// Pixels at the distance of one millimetre for one millimetre.
    pub focus: f64,
    /// Pixels.
    pub size: [usize; 2],
}

impl Eye {
    /// Of a camera on a link that stands at `on`. Its pixels are square: the angle across says how large they are, and the picture ends above and
    /// below where its rows do.
    pub fn of(c: &Camera, on: &Pose, mode: &PictureMode) -> Eye {
        let on = big(*on);
        let turned = |v: V| on.turn.matrix().map(|row| dot(row, v));
        let (out, up) = (turned(c.out), turned(c.up));
        let size = [mode.pixels.0 as usize, mode.pixels.1 as usize];
        Eye { at: on.apply(c.at), right: cross(out, up), up, back: out.map(|x| -x), focus: focus(c.lens, mode), size }
    }

    /// `[x, y, distance]`: pixels from the upper left corner.
    #[cfg(test)]
    fn sees(&self, p: V) -> V {
        let [x, y, far] = self.turned(p);
        [self.size[0] as f64 / 2.0 + self.focus * x / far, self.size[1] as f64 / 2.0 - self.focus * y / far, far]
    }
    fn turned(&self, p: V) -> V {
        let d = along(p, -1.0, self.at);
        [dot(d, self.right), dot(d, self.up), -dot(d, self.back)]
    }
}

/// Pixels from the middle of the picture to what is seen at 45 degrees beside it.
pub fn focus(lens: &Lens, mode: &PictureMode) -> f64 {
    let (wide, _) = mode.view_deg.unwrap_or(lens.view_deg);
    f64::from(mode.pixels.0) / 2.0 / (wide.to_radians() / 2.0).tan_()
}

pub struct Brush {
    bodies: Vec<Body>,
    stands: Vec<Pose>,
    plates: Vec<Plate>,
    /// Whether it has joints or stands on the ground by itself, and so gets a grid to stand on.
    machine: bool,
    /// As it stood in the last picture: several cameras look at the same moment, and most machines stand still most of the time.
    last: Mutex<Option<Arc<Standing>>>,
}

/// Everything at its place, and the light on it.
struct Standing {
    poses: Vec<Pose>,
    world: Vec<([V; 3], [V; 3], u32)>,
    lamp: Lamp,
    ground: Ground,
}

/// Pictures are made of bands of so many rows, each by whichever thread is free: which one that is changes nothing in it.
const BAND: usize = 16;

/// `one(0)`, `one(1)`, .. in their order, on all processors.
fn each<T: Send>(count: usize, one: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(count);
    let next = AtomicUsize::new(0);
    let some = || {
        let mine = std::iter::from_fn(|| Some(next.fetch_add(1, Ordering::Relaxed)).filter(|i| *i < count));
        mine.map(|i| (i, one(i))).collect::<Vec<_>>()
    };
    let mut all: Vec<(usize, T)> = std::thread::scope(|s| {
        let running: Vec<_> = (1..threads).map(|_| s.spawn(some)).collect();
        let mut all = some();
        all.extend(running.into_iter().flat_map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e))));
        all
    });
    all.sort_by_key(|x| x.0);
    all.into_iter().map(|x| x.1).collect()
}

pub fn linear(v: f64) -> f64 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf_(2.4) }
}
fn painted(rgb: [u8; 3]) -> V {
    rgb.map(|c| linear(f64::from(c) / 255.0))
}
fn hex(colour: &str) -> Option<V> {
    let n = u32::from_str_radix(colour.strip_prefix('#').filter(|c| c.len() == 6)?, 16).ok()?;
    Some(painted([(n >> 16) as u8, (n >> 8) as u8, n as u8]))
}
fn big(p: Pose) -> Pose {
    Pose { at: p.at.map(|x| 1000.0 * x), ..p }
}

/// Points and corners of triangles that turn to the left, seen from outside.
type Mesh = (Vec<V>, Vec<[usize; 3]>);

/// Where the surface looks at each corner: sharp edges stay sharp.
fn facing(points: &[V], triangles: &[[usize; 3]]) -> Vec<[V; 3]> {
    let key = |p: V| p.map(|x| (x * 1e4).round() as i64);
    let flat: Vec<V> =
        triangles.iter().map(|t| cross(along(points[t[1]], -1.0, points[t[0]]), along(points[t[2]], -1.0, points[t[0]]))).collect();
    let mut around: BTreeMap<[i64; 3], Vec<usize>> = BTreeMap::new();
    for (i, t) in triangles.iter().enumerate() {
        t.iter().for_each(|c| around.entry(key(points[*c])).or_default().push(i));
    }
    let of = |(i, t): (usize, &[usize; 3])| {
        let own = unit(flat[i]).unwrap_or([0.0, 0.0, 1.0]);
        t.map(|c| {
            let near = around[&key(points[c])].iter().filter(|j| unit(flat[**j]).is_some_and(|n| dot(n, own) > CREASE));
            unit(near.fold([0.0; 3], |sum, j| along(sum, 1.0, flat[*j]))).unwrap_or(own)
        })
    };
    triangles.iter().enumerate().map(of).collect()
}

/// A simple solid of a machine, in millimetres.
fn simple(shape: Shape) -> Mesh {
    // A line of radius and height, turned round.
    let turned = |line: &[[f64; 2]], stretch: V| {
        let mut points = Vec::new();
        for [r, z] in line {
            for k in 0..SIDES {
                let (s, c) = (std::f64::consts::TAU * k as f64 / SIDES as f64).sin_cos_();
                points.push([r * c * stretch[0], r * s * stretch[1], z * stretch[2]]);
            }
        }
        let at = |i: usize, k: usize| i * SIDES + k % SIDES;
        let ring = |i: usize| {
            (0..SIDES).flat_map(move |k| [[at(i, k), at(i, k + 1), at(i + 1, k + 1)], [at(i, k), at(i + 1, k + 1), at(i + 1, k)]])
        };
        (points, (0..line.len() - 1).flat_map(ring).collect())
    };
    let arc = |from: f64, r: f64, z: f64| {
        (0..=RINGS).map(move |i| {
            let (s, c) = (from + std::f64::consts::FRAC_PI_2 * i as f64 / RINGS as f64).sin_cos_();
            // A pole is a point, and not nearly one.
            [if c.abs() < 1e-9 { 0.0 } else { r * c }, z + r * s]
        })
    };
    let round = |half: V| {
        let line: Vec<_> = arc(-std::f64::consts::FRAC_PI_2, 1.0, 0.0).chain(arc(0.0, 1.0, 0.0).skip(1)).collect();
        turned(&line, half.map(|x| 1000.0 * x))
    };
    const MM: V = [1000.0; 3];
    match shape {
        Shape::Box { half } => {
            let points = (0..8).map(|i| [0, 1, 2].map(|k| if i >> k & 1 == 1 { 1000.0 * half[k] } else { -1000.0 * half[k] })).collect();
            let sides = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
            (points, sides.iter().flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]).collect())
        }
        Shape::Cylinder { radius, half } => turned(&[[0.0, -half], [radius, -half], [radius, half], [0.0, half]], MM),
        Shape::Capsule { radius, half } => {
            let line: Vec<_> = arc(-std::f64::consts::FRAC_PI_2, radius, -half).chain(arc(0.0, radius, half)).collect();
            turned(&line, MM)
        }
        Shape::Ball { radius } => round([radius; 3]),
        Shape::Ellipsoid { half } => round(half),
    }
}

/// The photograph behind a `data:` address, in linear light.
fn photo(address: &str) -> Option<Photo> {
    let bytes = base64::decode(address.strip_prefix("data:image/png;base64,")?)?;
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().ok()?;
    let mut data = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut data).ok()?;
    (info.color_type == png::ColorType::Rgb).then_some(())?;
    let by_value: Vec<f64> = (0..256).map(|v| linear(f64::from(v) / 255.0)).collect();
    let pixels = data.as_chunks::<3>().0.iter().map(|p| p.map(|v| by_value[usize::from(v)])).collect();
    Some(Photo { size: [info.width as usize, info.height as usize], pixels })
}

impl MeshText {
    fn mesh(&self) -> Option<Mesh> {
        let bytes = unpack(&self.data)?;
        let mut r = Reader::new(&bytes);
        let mut last = [0i64; 3];
        let mut points = Vec::with_capacity(self.points);
        for _ in 0..self.points {
            for v in &mut last {
                *v += r.signed()?;
            }
            points.push(last.map(|v| v as f64 * self.step));
        }
        let (count, mut at) = (self.runs.iter().map(|r| r.0).sum(), 0);
        let mut corner = || {
            at += r.signed()?;
            usize::try_from(at).ok().filter(|i| *i < self.points)
        };
        let triangles = (0..count).map(|_| Some([corner()?, corner()?, corner()?])).collect::<Option<_>>()?;
        Some((points, triangles))
    }
}

impl Skin {
    fn mesh(&self) -> Option<Mesh> {
        let mut last = [0i64; 3];
        let points: Vec<V> = (self.corners.as_chunks::<3>().0.iter())
            .map(|d| {
                (0..3).for_each(|k| last[k] += d[k]);
                last.map(|v| v as f64 * SKIN_STEP_MM)
            })
            .collect();
        let mut at = 0;
        let mut corner = |d: i64| {
            at += d;
            usize::try_from(at).ok().filter(|i| *i < points.len())
        };
        let all = self
            .triangles
            .as_chunks::<3>()
            .0
            .iter()
            .map(|[a, b, c]| Some([corner(*a)?, corner(*b)?, corner(*c)?]))
            .collect::<Option<_>>()?;
        Some((points, all))
    }
}

impl Brush {
    /// `scene`: the block of that name, see src/page.rs. `None` if it is not one.
    pub fn of(scene: &Value) -> Option<Brush> {
        let told = Told::deserialize(scene).ok()?;
        let mut bodies = Vec::new();
        let skins: Vec<Mesh> = told.shapes.iter().map(Skin::mesh).collect::<Option<_>>()?;
        let looks: Vec<Vec<[V; 3]>> = skins.iter().map(|(p, t)| facing(p, t)).collect();
        // Every second link of a chain is darker, so that one sees where a joint is.
        let mut deep: Vec<usize> = Vec::new();
        for (i, l) in told.links.iter().enumerate() {
            deep.push(l.parent.filter(|p| *p < i).map_or(0, |p| deep[p] + 1));
        }
        let tones = [[0xe9, 0xec, 0xef], [0x8d, 0x97, 0xa3]].map(painted);
        let plain = |mesh: &Mesh, out: &[[V; 3]], colour: V| -> Vec<Triangle> {
            let paint = Paint { colour, metal: 0.0, rough: 0.45 };
            mesh.1.iter().zip(out).map(|(t, out)| Triangle { at: t.map(|c| mesh.0[c]), out: *out, paint, printed: None }).collect()
        };
        for (i, l) in told.links.iter().enumerate() {
            let tone = tones[deep[i] % 2];
            for w in &l.skins {
                let colour = w.colour.as_deref().and_then(hex).unwrap_or(tone);
                bodies.push(Body {
                    link: Some(i),
                    tie: None,
                    pose: big(w.pose),
                    triangles: plain(skins.get(w.shape)?, &looks[w.shape], colour),
                });
            }
            for s in &l.solids {
                let mesh = simple(s.shape);
                let out = facing(&mesh.0, &mesh.1);
                bodies.push(Body {
                    link: Some(i),
                    tie: None,
                    pose: big(s.pose),
                    triangles: plain(&mesh, &out, s.colour.as_deref().and_then(hex).unwrap_or(tone)),
                });
            }
        }
        for t in &told.rods {
            let mesh = simple(t.shape);
            let out = facing(&mesh.0, &mesh.1);
            bodies.push(Body { link: None, tie: Some(t.clone()), pose: Pose::NONE, triangles: plain(&mesh, &out, painted(ROD)) });
        }
        for s in &told.around {
            let mesh = simple(s.shape);
            let out = facing(&mesh.0, &mesh.1);
            // As in the film of a scenario.
            bodies.push(Body {
                link: None,
                tie: None,
                pose: big(s.pose),
                triangles: plain(&mesh, &out, s.colour.as_deref().and_then(hex).unwrap_or(painted([0x9e, 0x9e, 0xa3]))),
            });
        }
        let mut plates = Vec::new();
        let mut boards = Vec::new();
        for m in &told.models {
            let b = &m.board;
            plates.push(Plate { size: [b.width, b.height, b.margin], metal: painted(b.metal), sides: [photo(&b.top)?, photo(&b.bottom)?] });
            boards.push(m.triangles(plates.len() - 1)?);
        }
        let mut brush = Brush {
            bodies,
            stands: told.links.iter().map(|l| l.stands).collect(),
            plates,
            machine: told.links.len() > 1,
            last: Mutex::new(None),
        };
        // What stands on no link stands on the ground in a row beside the machine.
        let (mut right, front) = brush.bounds(&brush.stands).map_or((0.0, 0.0), |(low, high)| (high[0], low[1]));
        for b in &told.boards {
            let triangles: &Vec<Triangle> = boards.get(b.model)?;
            let pose = match (b.pose, b.link) {
                (Some(p), _) => big(p),
                (None, Some(_)) => Pose::NONE,
                (None, None) => {
                    let (low, high) = bounds(triangles.iter().flat_map(|t| t.at))?;
                    let gap = 0.25 * (high[0] - low[0]) + 10.0;
                    let at = [right + gap - low[0], front - low[1], -low[2]];
                    right += gap + high[0] - low[0];
                    Pose { at, turn: Turn::NONE }
                }
            };
            brush.bodies.push(Body { link: b.link, tie: None, pose, triangles: triangles.clone() });
        }
        Some(brush)
    }

    pub fn stands(&self) -> &[Pose] {
        &self.stands
    }

    fn pose(&self, b: &Body, poses: &[Pose]) -> Pose {
        if let Some(t) = &b.tie {
            return big(t.pose(poses));
        }
        b.link.and_then(|l| poses.get(l)).map_or(b.pose, |l| big(*l).carry(b.pose))
    }

    fn bounds(&self, poses: &[Pose]) -> Option<(V, V)> {
        bounds(self.bodies.iter().flat_map(|b| {
            let pose = self.pose(b, poses);
            b.triangles.iter().flat_map(move |t| t.at.map(|p| pose.apply(p)))
        }))
    }

    /// The eye from which a page looks at first: all of it is in the picture.
    pub fn whole(&self, poses: &[Pose], size: [usize; 2]) -> Eye {
        /// As in page/scene.js: how far around and how high, and half the height of the picture at the distance of 1, the tangent of 14 degrees.
        const TURN: f64 = -0.42;
        const TILT: f64 = 0.62;
        const LENS: f64 = 0.249_328;
        const FREE: f64 = 1.12;
        let (low, high) = self.bounds(poses).unwrap_or(([0.0; 3], [1.0; 3]));
        let ((st, ct), (sl, cl)) = (TURN.sin_cos_(), TILT.sin_cos_());
        let (back, right) = ([st * cl, -ct * cl, sl], [ct, st, 0.0]);
        let up = cross(back, right);
        let centre = [0, 1, 2].map(|k| (low[k] + high[k]) / 2.0);
        let wide = LENS * size[0] as f64 / size[1] as f64;
        let far = (0..8).fold(0.0f64, |far, i| {
            let p = [0, 1, 2].map(|k| if i >> k & 1 == 1 { high[k] } else { low[k] } - centre[k]);
            far.max(dot(p, back) + (dot(p, right).abs() / wide).max(dot(p, up).abs() / LENS))
        });
        Eye { at: along(centre, FREE * far, back), right, up, back, focus: size[1] as f64 / 2.0 / LENS, size }
    }

    pub fn png(&self, poses: &[Pose], eye: &Eye) -> Vec<u8> {
        encode(eye.size[0], eye.size[1], &self.draw(poses, eye, 2))
    }

    /// What a camera gives: red, green and blue of each pixel, a byte each.
    pub fn sees(&self, poses: &[Pose], eye: &Eye) -> Vec<u8> {
        self.draw(poses, eye, 1).iter().flatten().map(|v| (v * 255.0 + 0.5) as u8).collect()
    }

    fn standing(&self, poses: &[Pose]) -> Arc<Standing> {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(same) = last.as_ref().filter(|s| s.poses == poses) {
            return same.clone();
        }
        // Everything in its place: corners and where they look.
        let world: Vec<([V; 3], [V; 3], u32)> = each(self.bodies.len(), |i| {
            let b = &self.bodies[i];
            let pose = self.pose(b, poses);
            let rows = pose.turn.matrix();
            let placed = |p: V| [0, 1, 2].map(|k| pose.at[k] + dot(rows[k], p));
            let turned = |n: V| rows.map(|r| dot(r, n));
            b.triangles.iter().map(|t| (t.at.map(placed), t.out.map(turned), i as u32)).collect::<Vec<_>>()
        })
        .concat();
        let (low, high) = bounds(world.iter().flat_map(|w| w.0)).unwrap_or(([0.0; 3], [1.0; 3]));
        let corners: Vec<[V; 3]> = world.iter().map(|w| w.0).collect();
        let lamp = Lamp::new(low, high, &corners);
        let ground = Ground {
            level: low[2] - 1e-3,
            centre: [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0],
            radius: lamp.radius,
            grid: self.machine,
        };
        let new = Arc::new(Standing { poses: poses.to_vec(), world, lamp, ground });
        *last = Some(new.clone());
        new
    }

    /// The picture, row by row from the top. `fine`: samples per pixel, in both directions.
    pub fn draw(&self, poses: &[Pose], eye: &Eye, fine: usize) -> Vec<Rgb> {
        let here = self.standing(poses);
        let Standing { world, lamp, ground, .. } = &*here;
        let (wide, tall) = (eye.size[0] * fine, eye.size[1] * fine);
        // What of the triangles lies on the picture, in their order.
        const SOME: usize = 4096;
        let flat: Vec<Flat> = each(world.len().div_ceil(SOME), |n| {
            let mut out = Vec::new();
            for (i, w) in world.iter().enumerate().skip(n * SOME).take(SOME) {
                flatten(eye, fine, w.0.map(|p| eye.turned(p)), i as u32, &mut out);
            }
            out
        })
        .concat();
        // The triangles of a body in their order, for their paint.
        let first: Vec<usize> = self.bodies.iter().scan(0, |n, b| Some(std::mem::replace(n, *n + b.triangles.len()))).collect();
        let band = |n: usize| -> Vec<Rgb> {
            let (from, to) = (n * BAND, ((n + 1) * BAND).min(eye.size[1]));
            let (first_row, last_row) = (from * fine, to * fine);
            let mut near = vec![(f64::INFINITY, u32::MAX, [0.0; 2]); wide * (last_row - first_row)];
            for f in &flat {
                f.cover([first_row, last_row], wide, &mut near);
            }
            let mut out = vec![[0.0f32; 3]; eye.size[0] * (to - from)];
            for (at, (_, i, share)) in near.iter().enumerate() {
                let (x, y) = (at % wide, first_row + at / wide);
                let look = {
                    let [u, v] = [
                        (x as f64 + 0.5) / fine as f64 - eye.size[0] as f64 / 2.0,
                        eye.size[1] as f64 / 2.0 - (y as f64 + 0.5) / fine as f64,
                    ];
                    let d = [0, 1, 2].map(|k| eye.right[k] * u / eye.focus + eye.up[k] * v / eye.focus - eye.back[k]);
                    unit(d).unwrap_or(eye.back)
                };
                let colour = match world.get(*i as usize) {
                    Some((corners, out, body)) => {
                        let weigh =
                            |of: &[V; 3]| [0, 1, 2].map(|k| of[0][k] + share[0] * (of[1][k] - of[0][k]) + share[1] * (of[2][k] - of[0][k]));
                        let (p, n) = (weigh(corners), unit(weigh(out)).unwrap_or([0.0, 0.0, 1.0]));
                        let t = &self.bodies[*body as usize].triangles[*i as usize - first[*body as usize]];
                        let paint = self.paint(t, *share);
                        lit(&paint, p, n, look, lamp)
                    }
                    None => ground.seen(eye, look, 1.0 - (y as f64 + 0.5) / tall as f64, lamp, fine),
                };
                let pixel = &mut out[(y - first_row) / fine * eye.size[0] + x / fine];
                (0..3).for_each(|k| pixel[k] += (toned(colour[k]) / (fine * fine) as f64) as f32);
            }
            out
        };
        each(eye.size[1].div_ceil(BAND), band).concat()
    }

    /// The paint of a triangle, where a board has its picture that of the place.
    fn paint(&self, t: &Triangle, share: [f64; 2]) -> Paint {
        let Some((plate, top)) = t.printed else { return t.paint };
        let Plate { size: [wide, high, margin], metal, sides } = &self.plates[plate];
        let p: Vec<f64> =
            (0..2).map(|k| t.at[0][k] + share[0] * (t.at[1][k] - t.at[0][k]) + share[1] * (t.at[2][k] - t.at[0][k])).collect();
        let side = &sides[usize::from(!top)];
        // The lower one is seen from below, and white around both is no part of the board.
        let at = [p[0].clamp(0.1, wide - 0.1), p[1].clamp(0.1, high - 0.1)].map(|x| x + margin);
        let of =
            [if top { at[0] / (wide + 2.0 * margin) } else { 1.0 - at[0] / (wide + 2.0 * margin) }, 1.0 - at[1] / (high + 2.0 * margin)];
        let [x, y] = [0, 1].map(|k| ((of[k] * side.size[k] as f64) as usize).min(side.size[k] - 1));
        let colour = side.pixels[y * side.size[0] + x];
        let off = along(colour, -1.0, *metal);
        let shiny = (1.0 - (dot(off, off).sqrt() - 0.05) / 0.09).clamp(0.0, 1.0);
        Paint { colour, metal: shiny, rough: 0.45 - 0.11 * shiny }
    }
}

fn bounds(points: impl Iterator<Item = V>) -> Option<(V, V)> {
    points.fold(None, |b: Option<(V, V)>, p| {
        let (low, high) = b.unwrap_or((p, p));
        Some(([0, 1, 2].map(|k| low[k].min(p[k])), [0, 1, 2].map(|k| high[k].max(p[k]))))
    })
}

impl Model {
    fn triangles(&self, plate: usize) -> Option<Vec<Triangle>> {
        let meshes: Vec<(Mesh, Vec<[V; 3]>)> = (self.meshes.iter())
            .map(|m| {
                let mesh = m.mesh()?;
                let out = facing(&mesh.0, &mesh.1);
                Some((mesh, out))
            })
            .collect::<Option<_>>()?;
        let mut all = Vec::new();
        for item in &self.items {
            let (mesh, out) = meshes.get(item.mesh)?;
            let turned = |p: V| [item.x[0] * p[0] + item.y[0] * p[1], item.x[1] * p[0] + item.y[1] * p[1], item.up * p[2]];
            let stuffs = self.meshes[item.mesh].runs.iter().flat_map(|(n, s)| std::iter::repeat_n(*s, *n));
            // One that hangs below the board is its own mirror image, and its triangles turn the other way round.
            let mirrored = (item.x[0] * item.y[1] - item.x[1] * item.y[0]) * item.up < 0.0;
            for ((t, out), stuff) in mesh.1.iter().zip(out).zip(stuffs) {
                let s = self.stuffs.get(stuff)?;
                let mut at = t.map(|c| along(item.at, 1.0, turned(mesh.0[c])));
                let mut out = out.map(turned);
                if mirrored {
                    at.swap(1, 2);
                    out.swap(1, 2);
                }
                let printed = (item.kind == "board" && out[0][2].abs() > 0.5).then_some((plate, out[0][2] > 0.0));
                all.push(Triangle { at, out, paint: Paint { colour: painted(s.rgb), metal: s.metal, rough: s.rough }, printed });
            }
        }
        Some(all)
    }
}

/// A triangle on the picture: across and down in samples and the inverse of the distance, each corner with the shares of the second and the third
/// corner of the whole triangle.
#[derive(Clone, Copy)]
struct Flat {
    at: [V; 3],
    shares: [[f64; 2]; 3],
    turns: f64,
    /// Samples from and to, across and down.
    span: [[u32; 2]; 2],
    which: u32,
}

/// `at`: the corners of a triangle as [`Eye::turned`] gives them.
fn flatten(eye: &Eye, fine: usize, at: [V; 3], which: u32, out: &mut Vec<Flat>) {
    /// What is nearer than this, in millimetres, is not seen.
    const NEAR: f64 = 0.5;
    // What lies partly behind the eye is cut off there; each corner keeps its shares of the whole triangle.
    let mut corners = [([0.0; 3], [0.0; 2]); 4];
    let mut count = 0;
    let own = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
    for i in 0..3 {
        let (j, a, b) = ((i + 1) % 3, at[i], at[(i + 1) % 3]);
        if a[2] >= NEAR {
            corners[count] = (a, own[i]);
            count += 1;
        }
        if (a[2] >= NEAR) != (b[2] >= NEAR) {
            let s = (NEAR - a[2]) / (b[2] - a[2]);
            corners[count] = ([0, 1, 2].map(|k| a[k] + s * (b[k] - a[k])), [0, 1].map(|k| own[i][k] + s * (own[j][k] - own[i][k])));
            count += 1;
        }
    }
    let (wide, tall, f) = (eye.size[0] * fine, eye.size[1] * fine, fine as f64);
    let flat = corners.map(|(p, s)| {
        let by = eye.focus * f / p[2];
        ([wide as f64 / 2.0 + by * p[0], tall as f64 / 2.0 - by * p[1], 1.0 / p[2]], s)
    });
    for k in 1..count.saturating_sub(1) {
        let [(a, sa), (b, sb), (c, sc)] = [flat[0], flat[k], flat[k + 1]];
        let turns = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
        // Down is more on a picture, so what looks this way turns to the right.
        if turns > -1e-9 {
            continue;
        }
        let span = [wide, tall].map(|n| n as f64);
        let span = [0, 1].map(|k| {
            let (low, high) = (a[k].min(b[k]).min(c[k]), a[k].max(b[k]).max(c[k]));
            // Beyond any picture a number of pixels is as good as its end.
            [(low - 0.5).ceil().clamp(0.0, span[k]) as u32, ((high - 0.5).floor() + 1.0).clamp(0.0, span[k]) as u32]
        });
        if span.iter().all(|[from, to]| from < to) {
            out.push(Flat { at: [a, b, c], shares: [sa, sb, sc], turns, span, which });
        }
    }
}

impl Flat {
    /// Puts it before what is farther away, in these rows of samples.
    fn cover(&self, rows: [usize; 2], wide: usize, near: &mut [(f64, u32, [f64; 2])]) {
        let Flat { at: [a, b, c], shares: [sa, sb, sc], turns, span, which } = self;
        for y in (span[1][0] as usize).max(rows[0])..(span[1][1] as usize).min(rows[1]) {
            let row = &mut near[(y - rows[0]) * wide..][..wide];
            let down = y as f64 + 0.5 - a[1];
            for (x, there) in row.iter_mut().enumerate().take(span[0][1] as usize).skip(span[0][0] as usize) {
                let across = x as f64 + 0.5 - a[0];
                let u = (across * (c[1] - a[1]) - (c[0] - a[0]) * down) / turns;
                let v = ((b[0] - a[0]) * down - across * (b[1] - a[1])) / turns;
                if u < 0.0 || v < 0.0 || u + v > 1.0 {
                    continue;
                }
                // Straight on the picture is the inverse of the distance.
                let weights = [(1.0 - u - v) * a[2], u * b[2], v * c[2]];
                let far = 1.0 / (weights[0] + weights[1] + weights[2]);
                if far < there.0 {
                    *there = (far, *which, [0, 1].map(|k| far * (weights[0] * sa[k] + weights[1] * sb[k] + weights[2] * sc[k])));
                }
            }
        }
    }
}

/// The lamp, and how far it shines at every place that it sees.
struct Lamp {
    toward: V,
    side: V,
    over: V,
    centre: V,
    radius: f64,
    /// Along `toward` from the centre, in parts of the radius.
    near: Vec<f32>,
    /// The ends of that in squares of [`Lamp::TILE`] pixels.
    least: Vec<f32>,
    most: Vec<f32>,
}

impl Lamp {
    /// Of the picture of its shadows.
    const PIXELS: usize = 1536;
    const TILE: usize = 16;

    fn new(low: V, high: V, all: &[[V; 3]]) -> Lamp {
        let toward = unit([-0.5, -0.42, 1.0]).expect("a direction");
        let side = unit(cross([0.0, 0.0, 1.0], toward)).expect("it does not shine straight down");
        let centre = [0, 1, 2].map(|k| (low[k] + high[k]) / 2.0);
        let size = along(high, -1.0, low);
        let radius = (dot(size, size).sqrt() / 2.0).max(1e-3);
        let mut lamp =
            Lamp { toward, side, over: cross(toward, side), centre, radius, near: Vec::new(), least: Vec::new(), most: Vec::new() };
        // Corners on that picture, how it turns there, and the pixels that it may cover.
        type Seen = ([V; 3], f64, [usize; 2], [usize; 2]);
        let seen: Vec<Seen> = (all.iter())
            .filter_map(|t| {
                let [a, b, c] = t.map(|p| lamp.sees(p));
                let turns = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
                let span = |k: usize| {
                    let (low, high) = (a[k].min(b[k]).min(c[k]), a[k].max(b[k]).max(c[k]));
                    [(low - 0.5).ceil().max(0.0) as usize, (((high - 0.5).floor() + 1.0).max(0.0) as usize).min(Lamp::PIXELS)]
                };
                let (across, down) = (span(0), span(1));
                (turns.abs() >= 1e-9 && across[0] < across[1] && down[0] < down[1]).then_some(([a, b, c], turns, across, down))
            })
            .collect();
        const ROWS: usize = 6 * Lamp::TILE;
        let band = |n: usize| {
            let mut near = vec![f32::NEG_INFINITY; ROWS * Lamp::PIXELS];
            for ([a, b, c], turns, across, down) in &seen {
                for y in down[0].max(n * ROWS)..down[1].min((n + 1) * ROWS) {
                    let row = &mut near[(y - n * ROWS) * Lamp::PIXELS..][..Lamp::PIXELS];
                    for (x, at) in row.iter_mut().enumerate().take(across[1]).skip(across[0]) {
                        let p = [x as f64 + 0.5 - a[0], y as f64 + 0.5 - a[1]];
                        let u = (p[0] * (c[1] - a[1]) - (c[0] - a[0]) * p[1]) / turns;
                        let v = ((b[0] - a[0]) * p[1] - p[0] * (b[1] - a[1])) / turns;
                        if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                            *at = at.max((a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2])) as f32);
                        }
                    }
                }
            }
            near
        };
        lamp.near = each(Lamp::PIXELS / ROWS, band).concat();
        let tiles = Lamp::PIXELS / Lamp::TILE;
        (lamp.least, lamp.most) = (vec![f32::INFINITY; tiles * tiles], vec![f32::NEG_INFINITY; tiles * tiles]);
        for (y, row) in lamp.near.chunks(Lamp::PIXELS).enumerate() {
            for (x, some) in row.chunks(Lamp::TILE).enumerate() {
                let i = y / Lamp::TILE * tiles + x;
                lamp.least[i] = some.iter().fold(lamp.least[i], |a, b| a.min(*b));
                lamp.most[i] = some.iter().fold(lamp.most[i], |a, b| a.max(*b));
            }
        }
        lamp
    }

    /// In pixels of that picture, and how near the lamp.
    fn sees(&self, p: V) -> V {
        let d = along(p, -1.0, self.centre).map(|x| x / self.radius);
        let half = Lamp::PIXELS as f64 / 2.0;
        [half * (1.0 + dot(d, self.side)), half * (1.0 + dot(d, self.over)), dot(d, self.toward)]
    }

    /// The share of its light that arrives at a place of a surface that looks along `n`: a soft edge.
    fn shines(&self, p: V, n: V) -> f64 {
        const WIDE: [f64; 5] = [-6.0, -3.0, 0.0, 3.0, 6.0];
        // A little above the surface, so that it does not shade itself.
        let [x, y, near] = self.sees(along(p, 0.004 * self.radius, n));
        let slant = dot(n, self.toward).max(0.2);
        let slope = [dot(n, self.side) / slant, dot(n, self.over) / slant];
        let half = Lamp::PIXELS as f64 / 2.0;
        // Mostly everything around the place is in the light, or everything in the shade.
        const FAR: f64 = 6.0;
        if x >= FAR && y >= FAR && x < Lamp::PIXELS as f64 - FAR && y < Lamp::PIXELS as f64 - FAR {
            let tiles = |v: f64| (v - FAR) as usize / Lamp::TILE..=(v + FAR) as usize / Lamp::TILE;
            let (mut least, mut most) = (f32::INFINITY, f32::NEG_INFINITY);
            for i in tiles(y).flat_map(|v| tiles(x).map(move |u| v * (Lamp::PIXELS / Lamp::TILE) + u)) {
                (least, most) = (least.min(self.least[i]), most.max(self.most[i]));
            }
            // More than numbers can be rounded beside.
            let reach = FAR * (slope[0].abs() + slope[1].abs()) / half + 1e-6;
            if f64::from(most) <= near + 0.002 - reach {
                return 1.0;
            }
            if f64::from(least) > near + 0.002 + reach {
                return 0.0;
            }
        }
        let mut open = 0;
        for dy in WIDE {
            for dx in WIDE {
                let (u, v) = (x + dx, y + dy);
                let inside = |v: f64| v >= 0.0 && v < Lamp::PIXELS as f64;
                let there =
                    if inside(u) && inside(v) { f64::from(self.near[v as usize * Lamp::PIXELS + u as usize]) } else { f64::NEG_INFINITY };
                // The surface goes on beside the place, nearer to the lamp or farther from it.
                open += u32::from(there <= near - (slope[0] * dx + slope[1] * dy) / half + 0.002);
            }
        }
        f64::from(open) / (WIDE.len() * WIDE.len()) as f64
    }
}

/// A grey room with a bright box overhead and one on either side; rough surfaces see it blurred.
fn studio(d: V, rough: f64) -> V {
    let smooth = |a: f64, b: f64, x: f64| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let soft = 0.03 + rough * rough;
    let near = 1.0 / (1.0 + 2.0 * soft);
    let sky = smooth(-0.2 - soft, 0.75 + soft, d[2]);
    let above = smooth(-soft, soft, d[2] - 0.8) * near;
    let left = smooth(-soft, soft, 0.2 - (d[2] - 0.42).abs()) * smooth(-soft, soft, dot(d, [-0.8, -0.6, 0.0]) - 0.35) * near;
    let right = smooth(-soft, soft, 0.13 - (d[2] - 0.3).abs()) * smooth(-soft, soft, dot(d, [0.94, -0.34, 0.0]) - 0.55) * near;
    let c = [0.56, 0.57, 0.6].map(|x| 0.14 + (x - 0.14) * sky);
    [0, 1, 2].map(|k| c[k] + [1.35, 1.34, 1.3][k] * above + [1.5, 1.46, 1.4][k] * left + [0.9, 0.95, 1.0][k] * right)
}

/// The light that comes from a place of a surface to an eye that looks along `look`.
fn lit(paint: &Paint, p: V, n: V, look: V, lamp: &Lamp) -> V {
    let straight = dot(n, lamp.toward).max(0.0);
    let shines = if straight > 0.0 { straight * lamp.shines(p, n) } else { 0.0 };
    let room = 0.72 * (0.25 + 0.25 * n[2]) + 0.07;
    let light = [0, 1, 2].map(|k| 0.72 * [1.0, 0.985, 0.955][k] * shines + [0.94, 0.97, 1.0][k] * room);
    // How much a surface mirrors, by how flat one looks at it: the fit of B. Karis (2013) to the split sum.
    let slant = (-dot(n, look)).max(1e-3);
    let r = [1.0 - paint.rough, 0.0425 - 0.0275 * paint.rough, 1.04 - 0.572 * paint.rough, 0.022 * paint.rough - 0.04];
    let bend = (r[0] * r[0]).min((-9.28 * slant).exp2_()) * r[0] + r[1];
    let (share, more) = (-1.04 * bend + r[2], 1.04 * bend + r[3]);
    let mirrored = studio(along(look, -2.0 * dot(look, n), n), paint.rough);
    [0, 1, 2].map(|k| {
        let own = 0.04 + (paint.colour[k] - 0.04) * paint.metal;
        paint.colour[k] * (1.0 - paint.metal) * light[k] + mirrored[k] * (own * share + more).max(0.0) * (0.4 + 0.6 * room)
    })
}

/// From linear light to the numbers of a picture.
fn toned(c: f64) -> f64 {
    // Bright colours give way to white instead of being cut off.
    const START: f64 = 0.74;
    let c = if c > START { 1.0 - (1.0 - START) * (1.0 - START) / (c + 1.0 - 2.0 * START) } else { c.max(0.0) };
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf_(1.0 / 2.4) - 0.055 }
}

/// What everything stands on, of which one sees the shadows, and lines below a machine.
struct Ground {
    level: f64,
    centre: [f64; 2],
    radius: f64,
    grid: bool,
}

impl Ground {
    /// `high`: from 0 at the lower edge of the picture to 1.
    fn seen(&self, eye: &Eye, look: V, high: f64, lamp: &Lamp, fine: usize) -> V {
        const ABOVE: [u8; 3] = [0xf7, 0xf9, 0xfa];
        const BELOW: [u8; 3] = [0xd9, 0xde, 0xe3];
        let t = ((high - 0.1) / 0.9).clamp(0.0, 1.0);
        let t = t * t * (3.0 - 2.0 * t);
        let behind = [0, 1, 2].map(|k| linear((f64::from(BELOW[k]) + t * (f64::from(ABOVE[k]) - f64::from(BELOW[k]))) / 255.0));
        if look[2] > -1e-4 || eye.at[2] <= self.level {
            return behind;
        }
        let far = (self.level - eye.at[2]) / look[2];
        let p = along(eye.at, far, look);
        let away = [p[0] - self.centre[0], p[1] - self.centre[1]];
        let edge = 1.0 - (((away[0] * away[0] + away[1] * away[1]).sqrt() / (3.0 * self.radius) - 0.4) / 0.6).clamp(0.0, 1.0);
        if edge <= 0.0 {
            return behind;
        }
        let dark = 0.55 * edge * (1.0 - lamp.shines(p, [0.0, 0.0, 1.0]));
        let mut line: f64 = 0.0;
        if self.grid {
            // Lines 100 mm apart, as wide as a pixel is there.
            const APART: f64 = 100.0;
            let pixel = far / eye.focus / fine as f64 / -look[2].max(-1.0);
            let near = |x: f64| (x / APART - (x / APART).round()).abs() * APART;
            let width = 1.0 * pixel * fine as f64;
            line = (1.0 - near(p[0]).min(near(p[1])) / width).clamp(0.0, 1.0) * 0.3 * edge * (1.0 - (width / APART / 0.6).min(1.0));
        }
        behind.map(|c| c * (1.0 - dark) * (1.0 - line))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cube() -> Brush {
        let still = json!({ "at": [0.0, 0.0, 0.0], "turn": [1.0, 0.0, 0.0, 0.0] });
        let solid = json!({ "pose": still, "shape": { "Box": { "half": [0.02, 0.03, 0.01] } } });
        let scene = json!({ "links": [{ "parent": null, "stands": still, "solids": [solid] }], "shapes": [], "models": [], "boards": [] });
        Brush::of(&scene).unwrap()
    }

    /// A pinhole: what is `x` beside the middle and `z` away is `f x / z` beside the middle of the picture.
    #[test]
    fn a_box_is_where_a_pinhole_sees_it() {
        let mut b = cube();
        // Red: the ground is grey wherever it lies in the light and in the shade.
        b.bodies.iter_mut().flat_map(|b| &mut b.triangles).for_each(|t| t.paint.colour = [0.5, 0.0, 0.0]);
        let eye = Eye {
            at: [0.0, 0.0, 210.0],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            back: [0.0, 0.0, 1.0],
            focus: 300.0,
            size: [160, 120],
        };
        // Its upper face is 200 mm away: 40 mm are 60 pixels, 60 mm are 90.
        let corner = eye.sees([20.0, 30.0, 10.0]);
        assert!((corner[0] - 110.0).abs() < 1e-9 && (corner[1] - 15.0).abs() < 1e-9 && (corner[2] - 200.0).abs() < 1e-9, "{corner:?}");
        let with = b.draw(b.stands(), &eye, 1);
        let inside = |x: usize, y: usize| (50..110).contains(&x) && (15..105).contains(&y);
        for y in 0..120 {
            for x in 0..160 {
                let c = with[y * 160 + x];
                assert_eq!(c[0] > c[1] + 0.1, inside(x, y), "{x} {y}: {c:?}");
            }
        }
    }

    /// The shadow of a cube of 20 mm by a lamp that stands some 57 degrees high is behind it, and none lies farther away.
    #[test]
    fn a_shadow_ends() {
        let cube = [[[-10.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 0.0, 20.0]], [[-10.0, 0.0, 0.0], [10.0, 0.0, 20.0], [-10.0, 0.0, 20.0]]];
        let lamp = Lamp::new([-10.0, -10.0, 0.0], [10.0, 10.0, 20.0], &cube);
        let light = |far: f64| lamp.shines([0.5 * far, 0.42 * far, 0.0], [0.0, 0.0, 1.0]);
        assert!(light(10.0) == 0.0 && (30..1000).all(|far| light(f64::from(far)) == 1.0));
        assert!((1..1000).all(|far| light(-f64::from(far)) == 1.0));
    }

    #[test]
    fn what_is_behind_the_eye_is_cut_off() {
        let b = cube();
        // In the middle of the box one sees nothing of its faces, for they look outwards.
        let within =
            Eye { at: [0.0; 3], right: [1.0, 0.0, 0.0], up: [0.0, 0.0, 1.0], back: [0.0, -1.0, 0.0], focus: 100.0, size: [40, 30] };
        assert!(b.draw(b.stands(), &within, 1).iter().flatten().all(|c| c.is_finite()));
        // Close above it the face goes beyond the eye on all sides.
        let close = Eye { at: [0.0, -29.0, 10.6], back: [0.0, -1.0, 0.0], ..within };
        let seen = b.draw(b.stands(), &close, 1);
        assert!(seen.iter().flatten().all(|c| (0.0..=1.0).contains(c)));
        assert!(seen[29 * 40 + 20] != seen[20], "the face below, and what is behind it above");
    }

    #[test]
    fn a_round_thing_is_closed_and_smooth() {
        for shape in
            [Shape::Ball { radius: 0.01 }, Shape::Cylinder { radius: 0.01, half: 0.02 }, Shape::Capsule { radius: 0.01, half: 0.02 }]
        {
            let (points, triangles) = simple(shape);
            // The volume by the theorem of Gauss, against the formula. A polygon of 32 sides has 0.64 % less area than its circle.
            let volume = triangles.iter().map(|t| dot(points[t[0]], cross(points[t[1]], points[t[2]])) / 6.0).sum::<f64>();
            let exact = shape.mass(1.0).kg * 1e9;
            assert!(volume < exact && volume > 0.985 * exact, "{shape:?}: {volume} {exact}");
        }
        let (points, triangles) = simple(Shape::Ball { radius: 0.01 });
        for (t, out) in triangles.iter().zip(facing(&points, &triangles)) {
            for (c, n) in t.iter().zip(out) {
                assert!(dot(points[*c], n) > 9.8 || points[*c][2].abs() > 9.9, "{:?} {n:?}", points[*c]);
            }
        }
    }
}
