//! How a solid lies best in a filament printer: with little to hold up and low.

use crate::making::{Spot, room, spots};
use crate::rays::{V, cross, dot, length, scale, sub, unit};
use crate::{Mesh, Solid};
use nihilo_ir::Diag;
use nihilo_ir::math::Exact as _;
use nihilo_ir::solid::{Pose, SolidSpec};

/// What a printer has to do for a solid that lies this way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Laid {
    /// From the axes of the solid to those of the bed: it stands on z = 0, its middle above the middle.
    pub pose: Pose,
    pub size_mm: [f64; 3],
    /// What hangs over by more than 45 degrees, seen from above.
    pub hangs_mm2: f64,
    /// Surface that lies on the bed.
    pub touches_mm2: f64,
    /// Plastic of the piece, which is hollow inside, and of the supports, and how long one printer takes, supports included.
    pub filament_mm3: f64,
    pub supports_mm3: f64,
    pub seconds: f64,
}

/// Steeper than 45 degrees a layer holds onto the one below.
pub(crate) const STEEP: f64 = -std::f64::consts::FRAC_1_SQRT_2 - 1e-3;
/// What is so close to the bed is printed onto it.
const ON_BED_MM: f64 = 0.3;

// The numbers below are fitted to 235 runs of PrusaSlicer 2.7.2 with its own speeds over 80 pieces of two robots, each lying in two or three
// ways: layers of 0.2 mm, two lines around, 15 % filled, supports as a grid where it wants them.
/// So thick is the wall along what stands upright, and the floor and ceiling of what lies flat. Inside of that it is filled this much.
const WALL_MM: [f64; 2] = [0.84, 0.6];
const FILLED: f64 = 0.17;
/// Plastic of supports for a mm3 of the room that they take, a mm2 of the sides of that room and a mm2 of what they hold.
const SUPPORTS: [f64; 3] = [0.029, 0.77, 0.31];
/// Seconds for a mm3 of wall, a mm3 inside of the walls, a mm of height and the same three of supports.
const SECONDS: [f64; 6] = [0.465, 0.037, 14.7, 0.0062, 0.196, 0.149];

/// Whether a triangle whose normal goes this much upwards needs something that holds it up. The bed is at z = 0.
pub fn hangs(t: &[[f64; 3]; 3], up: f64) -> bool {
    up < STEEP && t.iter().any(|c| c[2] > ON_BED_MM)
}

/// Whether one lies on the bed.
pub fn touches_bed(t: &[[f64; 3]; 3], up: f64) -> bool {
    up < -0.99 && t.iter().all(|c| c[2] < ON_BED_MM)
}

/// Rounder than this no nozzle prints.
const ERROR_MM: f64 = 0.02;
/// What touches the bed with less than the square of a fifth of its height is knocked over by the nozzle, or gets a brim that has to be cut
/// off: without any its height counts twice. An estimate.
const FIRM: f64 = 0.2;
/// Faces of so many directions are tried on the bed, the largest first.
const FACES: usize = 12;
/// Normals closer than this are those of one face.
const ONE_FACE: f64 = 0.9995;
/// Supports are looked for in columns of this width.
const CELL_MM: f64 = 1.0;

/// The best way for a solid of filament, the one that its source asks for with `down`, or as it is drawn if it bears a load: how strong it is across its layers was computed for that. None
/// if no filament printer makes it, or none that has room for it.
pub fn lay(spec: &SolidSpec, solid: &Solid) -> Result<Option<Laid>, Diag> {
    let Some(room) = room(spec) else {
        if spec.down.is_some() {
            let what = format!("{} is not printed from filament, so no side of it lies on the bed of a printer", spec.name);
            return Err(Diag::error("M006", what).about(&spec.name).help("leave `down` away, or take a material that is, such as PLA"));
        }
        return Ok(None);
    };
    let up = match spec.down {
        _ if !spec.loads.is_empty() => Some([0.0, 0.0, 1.0]),
        Some((axis, forwards)) => Some([0, 1, 2].map(|i| {
            if i != axis {
                0.0
            } else if forwards {
                -1.0
            } else {
                1.0
            }
        })),
        None => None,
    };
    let laid = best(&solid.mesh(ERROR_MM)?, room, up);
    if laid.is_none() && spec.down.is_some() {
        let [x, y, z] = room;
        let what = format!("{} does not fit into a printer of {x} x {y} x {z} mm with the side down that `down` says", spec.name);
        return Err(Diag::error("M006", what)
            .about(&spec.name)
            .help("take another side, or leave `down` away: the program then looks for a way"));
    }
    Ok(laid)
}

fn best(mesh: &Mesh, room_mm: [f64; 3], up: Option<V>) -> Option<Laid> {
    let up = up.map_or_else(|| ups(mesh), |up| vec![up]);
    let volume = mesh.volume();
    let ways = up.into_iter().filter_map(|up| frame(mesh, up, room_mm)).map(|(pose, size)| {
        let laid = work(mesh, volume, pose, size);
        let firm = (FIRM * size[2]).powi_(2);
        (laid.seconds + SECONDS[2] * size[2] * (1.0 - (laid.touches_mm2 / firm).min(1.0)), laid)
    });
    // Of two that are as good the first is taken.
    ways.reduce(|a, b| if b.0 < a.0 { b } else { a }).map(|x| x.1)
}

/// What there is to print of a solid that lies like this.
fn work(mesh: &Mesh, volume: f64, pose: Pose, size: V) -> Laid {
    let at: Vec<V> = mesh.corners.iter().map(|c| pose.point(*c)).collect();
    let [nx, ny] = [size[0], size[1]].map(|s| (s / CELL_MM).ceil() as usize + 2);
    let columns = Columns { nx, ny, from: [-size[0] / 2.0, -size[1] / 2.0] };
    let (mut upright, mut flat, mut touches) = (0.0, 0.0, 0.0);
    let mut faces: Vec<(usize, f64, f64)> = Vec::new();
    for t in &mesh.triangles {
        let t = t.map(|i| at[i as usize]);
        let twice = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let long = length(twice);
        if long < 1e-12 {
            continue;
        }
        let (area, out) = (long / 2.0, twice[2] / long);
        upright += area * (1.0 - out * out).max(0.0).sqrt();
        flat += area * out.abs();
        if touches_bed(&t, out) {
            touches += area;
        }
        columns.pierce(&t, twice[2], |column, z| faces.push((column, z, out)));
    }
    // Triangles that share an edge are pierced in the order of the file: the last keys only make that no matter.
    faces.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.total_cmp(&b.2)));
    let [held, sides, below] = columns.supports(&faces);
    let walls = volume.min(WALL_MM[0] * upright + WALL_MM[1] * flat);
    let what = [walls, volume - walls, size[2], below, sides, held];
    Laid {
        pose,
        size_mm: size,
        hangs_mm2: held,
        touches_mm2: touches,
        filament_mm3: walls + FILLED * (volume - walls),
        supports_mm3: SUPPORTS[0] * below + SUPPORTS[1] * sides + SUPPORTS[2] * held,
        seconds: SECONDS.iter().zip(what).map(|(a, b)| a * b).sum(),
    }
}

/// Upright lines through the middles of cells.
struct Columns {
    nx: usize,
    ny: usize,
    from: [f64; 2],
}

impl Columns {
    /// Calls `f` with each column that goes through the triangle, and at which height. `turns` is twice its area seen from above, with a sign.
    fn pierce(&self, t: &[V; 3], turns: f64, mut f: impl FnMut(usize, f64)) {
        // Not quite the middle, for much that is drawn has its edges there.
        const MIDDLE: [f64; 2] = [0.4931, 0.5077];
        if turns.abs() < 1e-9 {
            return;
        }
        let cells = |axis: usize, most: usize| {
            let along = t.map(|c| (c[axis] - self.from[axis]) / CELL_MM - MIDDLE[axis]);
            let (low, high) = (along[0].min(along[1]).min(along[2]), along[0].max(along[1]).max(along[2]));
            (low.ceil().max(0.0) as usize)..((high.floor() + 1.0).max(0.0) as usize).min(most)
        };
        let [a, b, c] = t;
        for i in cells(0, self.nx) {
            let x = self.from[0] + (i as f64 + MIDDLE[0]) * CELL_MM - a[0];
            for j in cells(1, self.ny) {
                let y = self.from[1] + (j as f64 + MIDDLE[1]) * CELL_MM - a[1];
                let u = (x * (c[1] - a[1]) - (c[0] - a[0]) * y) / turns;
                let v = ((b[0] - a[0]) * y - x * (b[1] - a[1])) / turns;
                if u >= 0.0 && v >= 0.0 && u + v < 1.0 {
                    f(i * self.ny + j, a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]));
                }
            }
        }
    }

    /// Of all faces by column and from below: mm2 that hang over, mm2 of the sides and mm3 of the room between them and what is below.
    fn supports(&self, faces: &[(usize, f64, f64)]) -> [f64; 3] {
        let mut rooms: Vec<Vec<(f64, f64)>> = vec![Vec::new(); self.nx * self.ny];
        for column in faces.chunk_by(|a, b| a.0 == b.0) {
            let mut below = 0.0;
            for (k, z, out) in column {
                if *out < STEEP && *z > ON_BED_MM {
                    rooms[*k].push((below, z.max(below)));
                } else if *out > 0.0 {
                    below = *z;
                }
            }
        }
        let long = |r: &[(f64, f64)]| r.iter().map(|(a, b)| b - a).sum::<f64>();
        let both = |r: &[(f64, f64)], s: &[(f64, f64)]| {
            let one = |a: &(f64, f64)| s.iter().map(|b| (a.1.min(b.1) - a.0.max(b.0)).max(0.0)).sum::<f64>();
            r.iter().map(one).sum::<f64>()
        };
        let (mut held, mut sides, mut all) = (0.0, 0.0, 0.0);
        for (k, r) in rooms.iter().enumerate() {
            held += r.len() as f64;
            all += long(r);
            // The last row and column are empty, so the first of a row has an empty one before it. Only the very first has none.
            for next in [k + 1, k + self.ny].into_iter().filter_map(|n| rooms.get(n)) {
                sides += long(r) + long(next) - 2.0 * both(r, next);
            }
            sides += (usize::from(k < self.ny) + usize::from(k == 0)) as f64 * long(r);
        }
        [held * CELL_MM * CELL_MM, sides * CELL_MM, all * CELL_MM * CELL_MM]
    }
}

/// Which way may be up: along the axes and between them, and with a large face down.
fn ups(mesh: &Mesh) -> Vec<V> {
    let (low, high) = crate::drawn::ends(mesh);
    let spots: Vec<Spot> = spots(mesh, &vec![(0, 0); mesh.triangles.len()], length(sub(high, low)) / 60.0);
    let mut out: Vec<V> = vec![[0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0]];
    let all = (0..27).map(|k| [k / 9, k / 3 % 3, k % 3].map(|i| f64::from(i) - 1.0));
    out.extend(all.filter(|v| v.iter().filter(|c| **c != 0.0).count() > 1).map(unit));
    let mut faces: Vec<(V, f64)> = Vec::new();
    for s in &spots {
        match faces.iter_mut().find(|f| dot(f.0, s.out) > ONE_FACE) {
            Some(f) => f.1 += s.area,
            None => faces.push((s.out, s.area)),
        }
    }
    faces.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (normal, _) in faces.into_iter().take(FACES) {
        let up = scale(normal, -1.0);
        if !out.iter().any(|o| dot(*o, up) > ONE_FACE) {
            out.push(up);
        }
    }
    out
}

/// The way there, with the longer side along x, and how large it is then. None if that is more than there is room for.
fn frame(mesh: &Mesh, up: V, room: [f64; 3]) -> Option<(Pose, V)> {
    const STEPS: u32 = 18;
    let z = [0.0, 0.0, 1.0];
    let base = if up[2] < -1.0 + 1e-12 {
        Pose::default().turned([1.0, 0.0, 0.0], 180.0)
    } else {
        let (axis, c) = (cross(up, z), dot(up, z));
        let long = (2.0 * (1.0 + c)).sqrt();
        Pose { at_mm: [0.0; 3], quat: [long / 2.0, axis[0] / long, axis[1] / long, axis[2] / long] }
    };
    let mut best: Option<(f64, Pose, V)> = None;
    for step in 0..STEPS {
        let (s, c) = (f64::from(step) * std::f64::consts::PI / f64::from(STEPS) / 2.0).sin_cos_();
        let turn = Pose { at_mm: [0.0; 3], quat: [c, 0.0, 0.0, s] };
        let pose = base.then(&turn);
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in mesh.corners.iter().map(|p| pose.point(*p)) {
            (0..3).for_each(|i| (low[i], high[i]) = (low[i].min(p[i]), high[i].max(p[i])));
        }
        let size = sub(high, low);
        let fits = size[0] >= size[1] && (0..3).all(|i| size[i] <= room[i]);
        if fits && best.as_ref().is_none_or(|b| size[0] * size[1] < b.0 - 1e-6) {
            let at = [-(low[0] + high[0]) / 2.0, -(low[1] + high[1]) / 2.0, -low[2]];
            best = Some((size[0] * size[1], Pose { at_mm: at, ..pose }, size));
        }
    }
    best.map(|(_, pose, size)| (pose, size))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build;
    use nihilo_ir::solid::{Form, Load, Made, Push};

    const ROOM: [f64; 3] = [300.0, 250.0, 250.0];

    fn table() -> SolidSpec {
        // A plate of 60 x 60 x 4 mm on one leg: 30 mm of room below all of the plate but the leg.
        SolidSpec::new("Table", "PLA").add("leg", Form::Box { low: [-5.0, -5.0, 0.0], high: [5.0, 5.0, 30.0] }, &[Pose::default()]).add(
            "plate",
            Form::Box { low: [-30.0, -30.0, 30.0], high: [30.0, 30.0, 34.0] },
            &[Pose::default()],
        )
    }

    #[test]
    fn a_table_lies_on_its_plate() {
        let (spec, close) = (table(), |a: f64, b: f64| (a - b).abs() < 0.01 * b);
        let solid = build(&spec).unwrap();
        let laid = lay(&spec, &solid).unwrap().unwrap();
        assert_eq!((laid.hangs_mm2, laid.supports_mm3), (0.0, 0.0), "{laid:?}");
        assert!(close(laid.touches_mm2, 3600.0) && close(laid.size_mm[2], 34.0), "{laid:?}");
        // The upper side of the plate is on the bed, the end of the leg above.
        assert!(laid.pose.point([0.0, 0.0, 34.0])[2].abs() < 1e-9 && (laid.pose.point([0.0, 0.0, 0.0])[2] - 34.0).abs() < 1e-9);
        // 960 mm2 of the plate stand upright and 1200 of the leg, 7200 lie flat.
        let walls = 0.84 * 2160.0 + 0.6 * 7200.0;
        assert!(close(laid.filament_mm3, walls + 0.17 * (17_400.0 - walls)), "{laid:?}");
        // As drawn, by hand: 3500 mm2 hang 30 mm above the bed, and the room below has sides of 280 mm around.
        let drawn = best(&solid.mesh(0.02).unwrap(), ROOM, Some([0.0, 0.0, 1.0])).unwrap();
        assert!(
            close(drawn.hangs_mm2, 3500.0)
                && close(drawn.supports_mm3, 0.029 * 105_000.0 + 0.77 * 8400.0 + 0.31 * 3500.0)
                && close(drawn.touches_mm2, 100.0),
            "{drawn:?}"
        );
        assert!(drawn.seconds > 1.3 * laid.seconds);
    }

    #[test]
    fn what_bears_a_load_or_is_not_of_filament_is_not_turned() {
        let mut spec = table();
        let solid = build(&spec).unwrap();
        spec.loads.push(Load { name: "hand".into(), push: Push::Force([0.0, 0.0, -1.0]), on: vec!["plate.top".into()], span: None });
        assert_eq!(lay(&spec, &solid).unwrap().unwrap().pose.quat, Pose::default().quat);
        for other in [SolidSpec { material: "PA12".into(), ..table() }, SolidSpec { made: Made::Milled, ..table() }] {
            assert_eq!(lay(&other, &solid).unwrap(), None);
        }
    }

    /// The source knows which side people look at: that one is not to be where the supports are.
    #[test]
    fn the_source_says_which_side_lies_down() {
        let solid = build(&table()).unwrap();
        let on = |down| lay(&SolidSpec { down: Some(down), ..table() }, &solid).unwrap().unwrap();
        // As it is drawn, whatever that takes, and lying on a side of the plate.
        assert_eq!((on((2, false)).pose.quat, on((2, false)).hangs_mm2.round()), (Pose::default().quat, 3500.0));
        for (down, low) in [((2, true), [0.0, 0.0, 34.0]), ((0, true), [30.0, 0.0, 32.0]), ((1, false), [0.0, -30.0, 32.0])] {
            let laid = on(down);
            assert!(laid.pose.point(low)[2].abs() < 1e-9, "{down:?} {laid:?}");
        }
        assert_eq!(lay(&SolidSpec { down: Some((2, true)), ..table() }, &solid), lay(&table(), &solid));
        // A mast that is longer than the printer is high lies askew, but does not stand.
        let form = Form::Box { low: [0.0; 3], high: [8.0, 8.0, 280.0] };
        let mast = SolidSpec { down: Some((2, false)), ..SolidSpec::new("Mast", "").add("mast", form, &[Pose::default()]) };
        let wrong = lay(&mast, &build(&mast).unwrap()).unwrap_err();
        assert_eq!(wrong.code, "M006");
        let powder = SolidSpec { down: Some((2, false)), material: "PA12".into(), ..table() };
        assert_eq!(lay(&powder, &solid).unwrap_err().code, "M006");
        assert!(lay(&SolidSpec { down: None, ..mast.clone() }, &build(&mast).unwrap()).unwrap().is_some());
    }

    /// A rod of 320 mm goes into a printer of 300 x 250 only askew, and one longer than from corner to corner not at all.
    #[test]
    fn what_is_long_lies_askew() {
        let rod = |long: f64| {
            let form = Form::Box { low: [0.0; 3], high: [long, 8.0, 8.0] };
            let spec = SolidSpec::new("Rod", "PLA").add("rod", form, &[Pose::default()]);
            lay(&spec, &build(&spec).unwrap()).unwrap()
        };
        let laid = rod(320.0).unwrap();
        assert!((0..3).all(|i| laid.size_mm[i] <= ROOM[i]) && laid.size_mm[2] < 8.1, "{laid:?}");
        assert_eq!(rod(480.0), None);
    }

    /// None of these was among the pieces that the numbers were fitted to. PrusaSlicer 2.7.2, `--layer-height 0.2 --first-layer-height 0.2
    /// --nozzle-diameter 0.4 --fill-density 15% --perimeters 2 --support-material --support-material-auto --support-material-style grid`.
    #[test]
    fn a_slicer_comes_to_much_the_same() {
        let here = [Pose::default()];
        let one = |name: &str, form: Form| SolidSpec::new(name, "PLA").add("a", form, &here);
        let hollow = Form::Cylinder { radius: 28.0, height: 60.0 };
        let all = [
            (one("cube", Form::Box { low: [0.0; 3], high: [40.0; 3] }), true, 4501.0, 16.09),
            (one("plate", Form::Box { low: [0.0; 3], high: [100.0, 80.0, 3.0] }), true, 6037.0, 12.96),
            (one("cup", Form::Cylinder { radius: 30.0, height: 60.0 }).cut("b", hollow, &[Pose::at(0.0, 0.0, 2.0)]), true, 7731.0, 24.90),
            (table(), false, 3877.0, 8.01),
            (table(), true, 5569.0, 16.51),
        ];
        for (spec, as_drawn, seconds, wants_cm3) in all {
            let l = best(&build(&spec).unwrap().mesh(0.02).unwrap(), ROOM, as_drawn.then_some([0.0, 0.0, 1.0])).unwrap();
            let (cm3, name) = ((l.filament_mm3 + l.supports_mm3) / 1000.0, &spec.name);
            assert!((cm3 / wants_cm3 - 1.0).abs() < 0.15, "{name} {as_drawn}: {cm3} cm3 instead of {wants_cm3}");
            assert!((l.seconds / seconds - 1.0).abs() < 0.45, "{name} {as_drawn}: {} s instead of {seconds}", l.seconds);
        }
    }
}
