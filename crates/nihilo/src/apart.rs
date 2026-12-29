//! How a body comes apart in a picture: the order of its assembly backwards. Every part goes back along the way on which it was put, until it is
//! clear of all that was there before it, and one that was put together before leaves in one piece and comes apart outside.

use nihilo_ir::assembly::{AssemblySpec, Put, Step};
use nihilo_ir::math::Exact as _;
use nihilo_ir::solid::Pose;
use std::rc::Rc;

type V3 = [f64; 3];
/// The lowest and the highest corner of a part, millimetres.
pub type Ends = (V3, V3);
/// The surface of a part in its own axes, millimetres.
pub type Surface = Rc<Vec<[V3; 3]>>;

/// Between two parts that lay behind each other: a share of the length of the one that goes, a share of the width in which one hides the other,
/// and never less than that, mm.
const GAP: f64 = 0.15;
const HIDES: f64 = 0.4;
const LEAST_MM: f64 = 3.0;
/// Two that only touch beside the way do not hold each other back.
const BESIDE_MM: f64 = 0.05;
/// Parts are looked at along their way in so many squares across the wider side of what they share. One row of them at the edge of the part that
/// goes does not count: what only touches there is not in the way.
const SQUARES: usize = 160;

#[derive(Clone)]
struct Part {
    name: String,
    shape: Option<Surface>,
    /// In the axes of the assembly.
    at: Pose,
    ends: Option<Ends>,
    /// How far it goes with the whole body, with the assembly in it, and so on, mm.
    out: Vec<V3>,
}

fn plus(a: V3, b: V3) -> V3 {
    [0, 1, 2].map(|i| a[i] + b[i])
}

/// A box as a surface.
pub fn box_of((low, high): Ends) -> Surface {
    let corner = |c: usize| [0, 1, 2].map(|i| if c >> i & 1 == 1 { high[i] } else { low[i] });
    let side = |axis: usize, far: usize| {
        let (a, b) = (1 << ((axis + 1) % 3), 1 << ((axis + 2) % 3));
        let at = far << axis;
        [[at, at | a, at | a | b], [at, at | a | b, at | b]].map(|t| t.map(corner))
    };
    Rc::new((0..6).flat_map(|i| side(i / 2, i % 2)).collect())
}

/// As [`Pose::point`], for many points.
fn mover(at: &Pose, by: V3) -> impl Fn(V3) -> V3 {
    let to = at.at_mm;
    let m = at.matrix();
    move |p| [0, 1, 2].map(|i| to[i] + (m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2]) + by[i])
}

fn ends_of(shape: &Surface, at: &Pose) -> Ends {
    let to = mover(at, [0.0; 3]);
    let all = shape.iter().flatten().map(|p| to(*p));
    all.fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), |(l, h), p| {
        ([0, 1, 2].map(|i| l[i].min(p[i])), [0, 1, 2].map(|i| h[i].max(p[i])))
    })
}

fn moved((low, high): Ends, by: V3) -> Ends {
    (plus(low, by), plus(high, by))
}

/// Where a part is on its way out.
struct Gone<'a> {
    part: &'a Part,
    by: V3,
    ends: Ends,
}

impl Part {
    fn gone(&self, more: V3) -> Option<Gone<'_>> {
        let by = self.out.iter().copied().fold(more, plus);
        Some(Gone { part: self, by, ends: moved(self.ends?, by) })
    }
}

/// What two parts share, seen along an axis: squares of one size, from the corner `from`, across the other two axes.
struct Raster {
    main: usize,
    from: [f64; 2],
    size: f64,
    count: [usize; 2],
}

impl Raster {
    /// How far a part reaches in each square, the farthest when `up`, else the nearest; `None` where it is not.
    fn reaches(&self, g: &Gone, up: bool) -> Vec<Option<f64>> {
        let mut out = vec![None; self.count[0] * self.count[1]];
        let (u, v) = ((self.main + 1) % 3, (self.main + 2) % 3);
        let to = mover(&g.part.at, g.by);
        for t in g.part.shape.iter().flat_map(|s| s.iter()) {
            let t = t.map(|p| {
                let p = to(p);
                [(p[u] - self.from[0]) / self.size, (p[v] - self.from[1]) / self.size, p[self.main]]
            });
            let ends = |k: usize| (t[0][k].min(t[1][k]).min(t[2][k]), t[0][k].max(t[1][k]).max(t[2][k]));
            if (0..2).any(|k| ends(k).1 < 0.0 || ends(k).0 > self.count[k] as f64) {
                continue;
            }
            // Points on it that are no farther apart than half a square: also a wall that one sees from its edge leaves its trace.
            let long = [(0, 1), (0, 2)].map(|(a, b)| (0..2).map(|k| (t[b][k] - t[a][k]).abs()).fold(0.0, f64::max));
            let [n, m] = long.map(|l| (2.0 * l).ceil().max(1.0) as usize);
            let most = n.max(m);
            for i in 0..=most {
                for j in 0..=most - i {
                    let (a, b) = (i as f64 / most as f64, j as f64 / most as f64);
                    let p = [0, 1, 2].map(|k| t[0][k] + a * (t[1][k] - t[0][k]) + b * (t[2][k] - t[0][k]));
                    if p[0] < 0.0 || p[1] < 0.0 || p[0] >= self.count[0] as f64 || p[1] >= self.count[1] as f64 {
                        continue;
                    }
                    let at = &mut out[p[1] as usize * self.count[0] + p[0] as usize];
                    *at = Some(at.map_or(p[2], |x: f64| if up { x.max(p[2]) } else { x.min(p[2]) }));
                }
            }
        }
        out
    }

    /// Whether the four squares around one are taken as well.
    fn is_inside(&self, all: &[Option<f64>], i: usize) -> bool {
        let [n, m] = self.count;
        let (x, y) = (i % n, i / n);
        // Beyond the raster nobody has looked, so there it is taken.
        let there = |x: Option<usize>, y: Option<usize>| match (x, y) {
            (Some(x), Some(y)) if x < n && y < m => all[y * n + x].is_some(),
            _ => true,
        };
        there(x.checked_sub(1), Some(y)) && there(Some(x + 1), Some(y)) && there(Some(x), y.checked_sub(1)) && there(Some(x), Some(y + 1))
    }
}

fn along((axis, forwards): (usize, bool)) -> V3 {
    let mut out = [0.0; 3];
    out[axis] = if forwards { 1.0 } else { -1.0 };
    out
}

/// Where it came from at first, of length 1, and how it gets back there from its place: round every corner of its way, the last one first.
fn way(p: &Put) -> (V3, Vec<V3>) {
    let mut now = p.askew.unwrap_or_else(|| along(p.from));
    let mut back = Vec::new();
    for bend in p.bends.iter().rev() {
        back.push(now.map(|x| x * bend.mm));
        now = along(bend.from);
    }
    (now, back)
}

/// The axis a way goes along, if more than one that of its largest share, and whether it goes up there.
fn heading(way: V3) -> (usize, bool) {
    let main = if way[0].abs() >= way[1].abs() && way[0].abs() >= way[2].abs() {
        0
    } else if way[1].abs() >= way[2].abs() {
        1
    } else {
        2
    };
    (main, way[main] > 0.0)
}

/// What the boxes of two parts have in common along an axis.
fn share(goes: &Gone, stays: &Gone, i: usize) -> (f64, f64) {
    (goes.ends.0[i].max(stays.ends.0[i]), goes.ends.1[i].min(stays.ends.1[i]))
}

/// How far apart two parts have to be to be seen.
#[derive(Clone, Copy, PartialEq)]
enum Room {
    /// So far that they do not hide each other where they overlap.
    Overlap,
    /// So far that the larger one, such as a lid, does not hide the smaller one that lies behind the middle of it.
    Larger,
}

/// How far a part has to go along a way until one sees between it and another one, if that holds it, see [`holds`]; nothing if it cannot.
fn clear(goes: &Gone, stays: &Gone, way: V3, room: Room) -> Option<f64> {
    let (main, up) = heading(way);
    let across = [(main + 1) % 3, (main + 2) % 3].map(|i| share(goes, stays, i)).map(|(from, to)| to - from);
    // Along a slanted way it leaves sideways as well, sooner or later: only what lies straight before it counts.
    if across.iter().any(|w| *w <= 2.0 * BESIDE_MM) {
        return None;
    }
    // One sees past the end of what stays, not only past where it was in the way.
    let far = if up { stays.ends.1[main] - goes.ends.0[main] } else { goes.ends.1[main] - stays.ends.0[main] };
    let long = (goes.ends.1[main] - goes.ends.0[main]) * way[main].abs();
    let wide = |g: &Gone| [(main + 1) % 3, (main + 2) % 3].map(|i| g.ends.1[i] - g.ends.0[i]).into_iter().fold(f64::INFINITY, f64::min);
    let hides = match room {
        Room::Overlap => across[0].min(across[1]),
        Room::Larger => wide(goes).max(wide(stays)),
    };
    (far > BESIDE_MM).then(|| far / way[main].abs() + (GAP * long).max(HIDES * hides).max(LEAST_MM))
}

/// Whether a part would meet another one on its way, or stands between its walls.
fn holds(goes: &Gone, stays: &Gone, way: V3) -> bool {
    let (main, up) = heading(way);
    let across = [(main + 1) % 3, (main + 2) % 3].map(|i| share(goes, stays, i));
    let wide = across.map(|(from, to)| to - from);
    let size = wide[0].max(wide[1]) / SQUARES as f64;
    let raster = Raster { main, from: across.map(|x| x.0), size, count: wide.map(|w| ((w / size).ceil() as usize).max(1)) };
    let (front, back) = (raster.reaches(goes, !up), raster.reaches(stays, up));
    let meets = |(i, (g, s)): (usize, (&Option<f64>, &Option<f64>))| {
        g.zip(*s).is_some_and(|(g, s)| if up { s - g > BESIDE_MM } else { g - s > BESIDE_MM }) && raster.is_inside(&front, i)
    };
    front.iter().zip(&back).enumerate().any(meets) || between_walls(goes, stays, main, up)
}

/// Whether most of a part has walls of another one on all four sides, that reach beyond it to where it goes: nothing is in its way, and one
/// does not see it before it is out.
fn between_walls(goes: &Gone, stays: &Gone, main: usize, up: bool) -> bool {
    let across = [(main + 1) % 3, (main + 2) % 3];
    if across.iter().any(|&i| goes.ends.0[i] < stays.ends.0[i] - BESIDE_MM || goes.ends.1[i] > stays.ends.1[i] + BESIDE_MM) {
        return false;
    }
    let from = across.map(|i| stays.ends.0[i]);
    let wide = across.map(|i| stays.ends.1[i] - stays.ends.0[i]);
    let size = wide[0].max(wide[1]) / SQUARES as f64;
    let count = wide.map(|w| ((w / size).ceil() as usize).max(1));
    let raster = Raster { main, from, size, count };
    let (front, walls) = (raster.reaches(goes, !up), raster.reaches(stays, up));
    let own = front.iter().enumerate().filter_map(|(i, g)| Some((i, (*g)?)));
    let (mut all, mut held) = (0, 0);
    for (i, g) in own {
        let (x, y) = (i % count[0], i / count[0]);
        let wall = |x: usize, y: usize| walls[y * count[0] + x].is_some_and(|s| if up { s > g } else { s < g });
        all += 1;
        let beside = (0..x).any(|k| wall(k, y)) && (x + 1..count[0]).any(|k| wall(k, y));
        held += usize::from(beside && (0..y).any(|k| wall(x, k)) && (y + 1..count[1]).any(|k| wall(x, k)));
    }
    2 * held > all
}

fn parts(name: &str, all: &[AssemblySpec], shape: &dyn Fn(&str) -> Option<Surface>, room: Room) -> Vec<Part> {
    let Some(i) = all.iter().position(|a| a.name == name) else {
        let shape = shape(name).filter(|s| !s.is_empty());
        let ends = shape.as_ref().map(|s| ends_of(s, &Pose::default()));
        return vec![Part { name: name.into(), shape, at: Pose::default(), ends, out: Vec::new() }];
    };
    let mut there: Vec<Part> = Vec::new();
    for p in all[i].steps.iter().filter_map(|s| if let Step::Put(p) = s { Some(p) } else { None }) {
        let own = parts(&p.what, &all[..i], shape, room);
        let (way, back) = way(p);
        let corner = back.iter().copied().fold([0.0; 3], plus);
        let placed: Vec<Vec<Part>> = p
            .places
            .iter()
            .map(|at| {
                let turn = |v: &V3| at.direction(*v);
                let one = |x: &Part| {
                    let stands = x.at.then(at);
                    let ends = x.shape.as_ref().map(|s| ends_of(s, &stands));
                    Part { name: x.name.clone(), shape: x.shape.clone(), at: stands, ends, out: x.out.iter().map(turn).collect() }
                };
                own.iter().map(one).collect()
            })
            .collect();
        // All that one step puts goes equally far.
        let go: Vec<Gone> = placed.iter().flatten().filter_map(|p| p.gone(corner)).collect();
        let stay: Vec<Gone> = there.iter().filter_map(|p| p.gone([0.0; 3])).collect();
        let pairs = go.iter().flat_map(|g| stay.iter().filter_map(move |s| Some((clear(g, s, way, room)?, g, s))));
        let mut pairs: Vec<(f64, &Gone, &Gone)> = pairs.collect();
        // Surfaces are many and boxes are few: the farthest that is true is found first, and the others need no look.
        pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
        let far = pairs.iter().find(|(_, g, s)| holds(g, s, way)).map_or(0.0, |x| x.0);
        let by = way.map(|w| w * far);
        there.extend(placed.into_iter().flatten().map(|mut x| {
            x.out.splice(0..0, back.iter().copied().chain([by]));
            x
        }));
    }
    there
}

/// For every solid of a body, in the order of [`crate::hits::solids_and_skins`], how far it goes, mm: with the whole assembly that it was put
/// into last, with the one in that, and so on. `shape`: the surface of a solid.
pub fn ways(name: &str, all: &[AssemblySpec], shape: &dyn Fn(&str) -> Option<Surface>) -> Vec<Vec<V3>> {
    parts(name, all, shape, Room::Overlap)
        .into_iter()
        .map(|mut x| {
            while x.out.last().is_some_and(|v| v.iter().all(|x| x.powi_(2) == 0.0)) {
                x.out.pop();
            }
            x.out
        })
        .collect()
}

/// How far something goes, see [`Part::out`].
pub type Way = Vec<V3>;
/// A piece of the device by its name, `Lamp.lid`.
pub type Named = (String, Way);

/// The same seen from the board of the device, which stays where it is, or from the first piece of the device if its board is not there: first for
/// all that is no piece of the device, then for its pieces, each with its name and the first of that name. None if there is no piece of it.
pub fn ways_from(
    device: &dyn Fn(&str) -> bool,
    name: &str,
    all: &[AssemblySpec],
    shape: &dyn Fn(&str) -> Option<Surface>,
) -> Option<(Vec<Way>, Vec<Named>)> {
    let parts = parts(name, all, shape, Room::Larger);
    let own = || parts.iter().filter(|p| device(&p.name));
    let still = own().find(|p| p.name.ends_with(".board")).or_else(|| own().next())?.out.clone();
    let less = |p: &Part| {
        let of = |v: &[V3], i: usize| v.get(i).copied().unwrap_or_default();
        (0..p.out.len().max(still.len())).map(|i| plus(of(&p.out, i), of(&still, i).map(|x| -x))).collect()
    };
    let mut pieces: Vec<Named> = Vec::new();
    for p in own() {
        if pieces.iter().all(|(name, _)| *name != p.name) {
            pieces.push((p.name.clone(), less(p)));
        }
    }
    Some((parts.iter().filter(|p| !device(&p.name)).map(less).collect(), pieces))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_ir::assembly::Fast;

    fn put(what: &str, at_z: f64, up: bool) -> Step {
        let pose = Pose { at_mm: [0.0, 0.0, at_z], ..Pose::default() };
        Step::Put(Put {
            name: what.into(),
            what: what.into(),
            device: false,
            places: vec![pose],
            from: (2, up),
            bends: Vec::new(),
            askew: None,
            swung: None,
            tilted: false,
            fast: Fast::Loose,
            span: None,
        })
    }

    fn assembly(name: &str, steps: Vec<Step>) -> AssemblySpec {
        AssemblySpec { name: name.into(), brief: String::new(), steps, skin: None, span: None }
    }

    /// A motor in a tube, a fan on the motor, a grille over all: on one axis, and nothing is in anything else afterwards.
    #[test]
    fn what_stands_on_one_axis_comes_apart_along_it() {
        let ends = |name: &str| {
            let (wide, high) = match name {
                "Tube" => (40.0, 60.0),
                "Motor" => (20.0, 30.0),
                "Fan" => (36.0, 10.0),
                "Grille" => (40.0, 4.0),
                _ => return None,
            };
            Some(([-wide / 2.0, -wide / 2.0, 0.0], [wide / 2.0, wide / 2.0, high]))
        };
        let all = [
            assembly("Drive", vec![put("Motor", 0.0, true), put("Fan", 25.0, true)]),
            assembly("Blower", vec![put("Tube", 0.0, true), put("Drive", 10.0, true), put("Grille", 58.0, true)]),
        ];
        let out = ways("Blower", &all, &|n| ends(n).map(box_of));
        let total: Vec<f64> = out.iter().map(|o| o.iter().map(|v| v[2]).sum()).collect();
        assert!(out.iter().flatten().all(|v| v[0] == 0.0 && v[1] == 0.0), "{out:?}");
        // The tube stays, the drive leaves it as one and parts outside, the grille is above everything.
        assert_eq!((out[0].len(), out[1].len(), out[2].len(), out[3].len()), (0, 1, 2, 1));
        assert_eq!(out[1][0], out[2][0]);
        let at = [0.0, 10.0, 35.0, 58.0];
        let high = [60.0, 30.0, 10.0, 4.0];
        for i in 1..4 {
            assert!(at[i] + total[i] >= at[i - 1] + total[i - 1] + high[i - 1] + LEAST_MM - 1e-9, "{i}: {total:?}");
        }
    }

    /// A tray in a hollow handle that is open below: nothing is under it, and it leaves the handle all the same. A plate that stands beside
    /// a wall stays.
    #[test]
    fn what_stands_between_walls_leaves_them() {
        let handle = [
            ([-20.0, -20.0, 0.0], [-17.0, 20.0, 80.0]),
            ([17.0, -20.0, 0.0], [20.0, 20.0, 80.0]),
            ([-17.0, -20.0, 0.0], [17.0, -17.0, 80.0]),
            ([-17.0, 17.0, 0.0], [17.0, 20.0, 80.0]),
        ];
        let angle = [handle[0], ([-20.0, -20.0, 0.0], [20.0, 20.0, 3.0])];
        let of = |walls: &[Ends]| -> Surface { Rc::new(walls.iter().flat_map(|w| box_of(*w).to_vec()).collect()) };
        let shape = |name: &str| match name {
            "Handle" => Some(of(&handle)),
            "Angle" => Some(of(&angle)),
            _ => Some(box_of(([-15.0, -15.0, 5.0], [15.0, 15.0, 70.0]))),
        };
        let all = [
            assembly("Whole", vec![put("Handle", 0.0, true), put("Tray", 0.0, false)]),
            assembly("Open", vec![put("Angle", 0.0, true), put("Tray", 0.0, true)]),
        ];
        let out = ways("Whole", &all, &shape);
        assert_eq!(out[0], [[0.0; 3]; 0]);
        assert!(out[1].len() == 1 && 70.0 + out[1][0][2] <= -LEAST_MM, "{out:?}");
        assert_eq!(ways("Open", &all, &shape)[1], [[0.0; 3]; 0]);
    }

    /// What was put from below goes back below, and what lies beside the way holds nobody back.
    #[test]
    fn each_goes_back_to_where_it_came_from() {
        let ends = |name: &str| match name {
            "Plate" => Some(([-50.0, -50.0, 0.0], [50.0, 50.0, 5.0])),
            "Foot" => Some(([-5.0, -5.0, -10.0], [5.0, 5.0, 0.0])),
            _ => Some(([60.0, -5.0, 0.0], [70.0, 5.0, 5.0])),
        };
        let all = [assembly("Table", vec![put("Plate", 0.0, true), put("Foot", 2.0, false), put("Beside", 0.0, true)])];
        let out = ways("Table", &all, &|n| ends(n).map(box_of));
        assert_eq!((&out[0], &out[2]), (&vec![], &vec![]));
        assert_eq!(out[1], [[0.0, 0.0, -(2.0 + HIDES * 10.0)]]);
    }

    /// `from y then z 8mm`: the last 8 mm go down, so it is lifted by them before it leaves along y, clear of the wall that is there.
    #[test]
    fn round_a_corner_it_goes_back_round_the_corner() {
        use nihilo_ir::assembly::Bend;
        let ends = |name: &str| match name {
            "Tray" => Some(([0.0, 0.0, 0.0], [50.0, 50.0, 8.0])),
            _ => Some(([0.0, 0.0, 0.0], [40.0, 40.0, 5.0])),
        };
        let mut last = put("Board", 1.0, true);
        let Step::Put(p) = &mut last else { unreachable!() };
        p.bends = vec![Bend { from: (1, true), mm: 8.0 }];
        // Something above, which it does not go through.
        let all = [assembly("Whole", vec![put("Tray", 0.0, true), put("Tray", 20.0, true), last])];
        let out = ways("Whole", &all, &|n| ends(n).map(box_of));
        assert_eq!(out[2], [[0.0, 0.0, 8.0]], "lifted it is above the tray and below the other, and no one is in its way");
        let Step::Put(p) = &mut all.clone()[0].steps[2] else { unreachable!() };
        p.bends[0].mm = 4.0;
        let low = [assembly("Whole", vec![put("Tray", 0.0, true), put("Tray", 20.0, true), Step::Put(p.clone())])];
        let out = ways("Whole", &low, &|n| ends(n).map(box_of));
        assert_eq!((out[2].len(), out[2][0]), (2, [0.0, 0.0, 4.0]));
        assert!(out[2][1][1] > 50.0 && out[2][1][0] == 0.0 && out[2][1][2] == 0.0, "{out:?}");
    }

    /// A board that is put into a case from above stays, and so the case goes down and its cover up.
    #[test]
    fn a_case_leaves_its_board() {
        let ends = |name: &str| match name {
            "Case" => Some(([0.0, 0.0, 0.0], [50.0, 50.0, 20.0])),
            "Lamp.board" => Some(([0.0, 0.0, 0.0], [40.0, 40.0, 5.0])),
            _ => Some(([0.0, 0.0, 0.0], [50.0, 50.0, 2.0])),
        };
        let all = [assembly("Whole", vec![put("Case", 0.0, true), put("Lamp.board", 3.0, true), put("Cover", 20.0, true)])];
        let out = ways_from(&|n| n == "Lamp.board", "Whole", &all, &|n| ends(n).map(box_of)).unwrap().0;
        let sum = |i: usize| out[i].iter().map(|v| v[2]).sum::<f64>();
        assert_eq!((out.len(), sum(0)), (2, -(17.0 + HIDES * 50.0)));
        assert!(20.0 + sum(1) >= 3.0 + 5.0 + LEAST_MM - 1e-9, "{out:?}");
        assert!(ways_from(&|_| false, "Whole", &all, &|n| ends(n).map(box_of)).is_none());
    }
}
