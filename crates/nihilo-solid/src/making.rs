//! Whether somebody can make a solid the way its source says.
//!
//! The rules are those that makers publish; what they are held against is measured on the surface
//! itself: rays from many points of it find how thick the wall is there, and from where a tool
//! could reach it.

use crate::Solid;
use crate::rays::{Rays, V, add, cross, dot, length, scale, sub, unit};
use nihilo_ir::math::Exact as _;
use nihilo_ir::solid::{Form, Loop, Made, SolidSpec, Work};
use nihilo_ir::{Diag, Diags};
use std::collections::BTreeMap;

/// How far the triangles may lie from the solid.
const ERROR_MM: f64 = 0.005;
/// From one point that is looked at to the next, as a part of the diagonal of the solid.
const SPACING: f64 = 1.0 / 60.0;
/// So far off the surface a ray begins.
const OFF_MM: f64 = 1e-3;

/// Largest part and thinnest wall by JLC3DP, "3D Printing Design Guideline" of 2026-11-04.
struct Printer {
    name: &'static str,
    most_mm: [f64; 3],
    /// Wall for a part of so many millimetres.
    walls: &'static [(f64, f64)],
    /// Whether what hangs over needs something below it. Powder carries it.
    supports: bool,
}

const NYLON: &[(f64, f64)] = &[(5.0, 1.0), (10.0, 1.2), (50.0, 1.5), (100.0, 2.0), (200.0, 2.0)];
const FILAMENT: &[(f64, f64)] = &[(50.0, 1.6), (100.0, 2.0), (200.0, 2.5)];

fn printer(material: &str) -> Printer {
    match material {
        "PA12" => Printer { name: "a powder printer (MJF)", most_mm: [370.0, 360.0, 276.0], walls: NYLON, supports: false },
        "ABS" | "ASA" => Printer { name: "a large filament printer", most_mm: [580.0, 480.0, 480.0], walls: FILAMENT, supports: true },
        _ => Printer { name: "a filament printer", most_mm: [300.0, 250.0, 250.0], walls: FILAMENT, supports: true },
    }
}

/// The room in a printer of filament, if one makes this solid.
pub(crate) fn room(spec: &SolidSpec) -> Option<[f64; 3]> {
    let p = printer(&spec.material);
    (spec.stock.is_none() && spec.made == Made::Printed && p.supports).then_some(p.most_mm)
}

/// Of the wall that the guideline recommends for a size. An estimate: it names no least wall. 0.5 mm of 50 mm, one line of the usual
/// nozzle, and 0.6 of 100.
const LEAST_PRINT: f64 = 0.3;
/// Not where two sides run together in an edge, as at the end of a feather: only between sides less than 3 degrees apart, and
/// only if there is more of it than a printer rounds off.
const PARALLEL: f64 = 0.9986;
const FLIMSY_MM2: f64 = 20.0;
/// In a form from a file no feature says what is a wall. Where a disc of twice this lies flat on it and it is thin below all of the
/// disc, there is one; narrower it is a lip, a crease or the splinter between two faces. An estimate.
const BROAD_MM: f64 = 3.0;
/// Below the rim of the disc a curved wall is met askew.
const ASKEW: f64 = 1.1;

/// Largest block, and walls that are recommended and that are the least, for metal and for plastic: JLCCNC,
/// "CNC Machining Design Guideline" of 2025-08-20 and its ordering guidelines.
const BLOCK_MM: [f64; 3] = [1100.0, 600.0, 500.0];
const METAL_WALL: [f64; 2] = [0.8, 0.5];
const PLASTIC_WALL: [f64; 2] = [1.5, 1.0];

/// A point of the surface, how it is turned, how much of the surface it stands for and
/// the feature that made it.
pub(crate) struct Spot {
    pub at: [f64; 3],
    pub out: [f64; 3],
    pub area: f64,
    pub feature: usize,
}

const WAYS: [[f64; 3]; 6] = [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]];

/// What a maker would send back, as `M006`, and what he would make although it cannot be meant, `M014`.
pub fn judge(spec: &SolidSpec, solid: &Solid) -> Result<Diags, Diag> {
    let mut out = Diags::default();
    if let (Some(d), Some(healed)) = (spec.drawn(), &solid.healed) {
        let what = format!("{} had {healed}: that was mended to close it", d.file);
        let mut said = Diag::note("M016", what).about(format!("{}/{}", spec.name, spec.features[0].name));
        said.span.clone_from(&spec.features[0].span);
        out.push(said.help("look whether it still is what was drawn: `nihilo solids` says its size and volume"));
    }
    if spec.drawn().is_some() && spec.features.len() > 1 {
        out.extend(not_there(spec, &Rays::new(&solid.mesh(ERROR_MM)?)));
    }
    out.extend(sent_back(spec, solid)?);
    Ok(out)
}

/// Radius of a hole beyond the cone for a head, and between which depths it is as wide as that.
fn narrow(form: &Form) -> Option<[f64; 3]> {
    let (radius, ends) = bore(form)?;
    let begins = match form {
        Form::Turned { outline } => {
            let Loop::Path { pieces, .. } = &outline.outer else { return None };
            pieces.iter().filter(|p| p.to[0] == radius).map(|p| p.to[1]).fold(ends, f64::min)
        }
        _ => 0.0,
    };
    Some([radius, begins, ends])
}

/// Holes of which the source says that a file has them, and it has not.
fn not_there(spec: &SolidSpec, rays: &Rays) -> Diags {
    /// So far beside the edge there is the wall of a hole, which may be chamfered or wider at its mouth.
    const WALL_MM: f64 = 0.8;
    /// At its ends nobody looks.
    const END_MM: f64 = 0.2;
    let mut out = Diags::default();
    for f in &spec.features {
        let Work::Cut { form, places } = &f.work else { continue };
        let Some([radius, begins, ends]) = narrow(form) else { continue };
        let wrong = places.iter().find_map(|p| {
            // Of twelve lines around the axis, so far from it, how many meet something before the hole ends.
            let meet = |far: f64| {
                let meets = |hour: &i32| {
                    let (s, c) = ((f64::from(*hour) + 0.27) / 12.0 * std::f64::consts::TAU).sin_cos_();
                    let way = p.direction([0.0, 0.0, 1.0]);
                    let from = p.point([far * c, far * s, 0.0]);
                    let back = 2.0 * rays.reach(from) + 1.0;
                    let runs = rays.through(sub(from, scale(way, back)), way);
                    runs.iter().any(|r| r[1] - back > begins + END_MM && r[0] - back < ends - END_MM)
                };
                (0..12).filter(meets).count()
            };
            if meet(0.0) + meet(0.8 * radius) > 0 {
                Some((p, "there is material in it"))
            } else {
                (meet(radius + WALL_MM) < 7).then_some((p, "there is no wall around it"))
            }
        });
        if let Some((p, what)) = wrong {
            let [x, y, z] = p.at_mm;
            let text = format!("{} has no hole {} of {} mm at {x} {y} {z} mm: {what}", spec.name, f.name, 2.0 * radius);
            let mut d = Diag::error("M016", text).about(format!("{}/{}", spec.name, f.name));
            d.span.clone_from(&f.span);
            out.push(d.help("a hole beside `file` is one that the file has: `at` is where it begins, in the axes of the file, `from` where a screw comes from"));
        }
    }
    out
}

fn sent_back(spec: &SolidSpec, solid: &Solid) -> Result<Diags, Diag> {
    // What is bought was made already.
    if spec.stock.is_some() {
        return Ok(Diags::default());
    }
    let (mesh, owners) = solid.faceted(ERROR_MM)?;
    let rays = Rays::new(&mesh);
    let blocked = blocked(spec, &rays, &owners);
    if spec.made == Made::Sheet {
        let mut diags = crate::sheet::judge(spec);
        diags.extend(blocked);
        if let Some((name, _)) = spec.thin.first() {
            let what = format!("{} is as thick as its sheet, so `thin {name}` says nothing", spec.name);
            diags.push(Diag::warning("M006", what).about(&spec.name).help("leave it out, or choose a thinner sheet"));
        }
        return Ok(diags);
    }
    let name = |feature: usize| format!("{}/{}", spec.name, spec.features[feature].name);
    let mut diags = blocked;
    let (low, high) = solid.bounds()?;
    let size = sub(high, low);
    let spots = spots(&mesh, &owners, length(size) * SPACING);
    let told = |what: String, help: &str| Diag::warning("M006", format!("{} {what}", spec.name)).about(&spec.name).help(help);
    let place = |p: [f64; 3]| format!("{:.1} {:.1} {:.1}", p[0], p[1], p[2]);

    let mut sorted = size;
    sorted.sort_by(|a, b| b.total_cmp(a));
    let (maker, most) = match spec.made {
        Made::Printed => (printer(&spec.material).name, printer(&spec.material).most_mm),
        Made::Milled | Made::Sheet => ("the milling machine", BLOCK_MM),
    };
    if (0..3).any(|i| sorted[i] > most[i]) {
        diags.push(told(
            format!(
                "is {:.0} x {:.0} x {:.0} mm, and {maker} takes {:.0} x {:.0} x {:.0}",
                sorted[0], sorted[1], sorted[2], most[0], most[1], most[2]
            ),
            "make two solids of it that are screwed together",
        ));
    }

    // As thin as somebody wants it there, and no thinner than it can be made.
    let meant = |thick: f64, features: [usize; 2]| {
        let least = if spec.made == Made::Milled { least_wall(spec)[1] } else { 0.0 };
        let said = |f: usize| spec.thin.iter().find(|t| t.0 == spec.features[f].name).map(|t| t.1);
        let allowed = features.into_iter().filter_map(said).reduce(f64::min);
        allowed.is_some_and(|mm| thick > mm.max(least) - 2.0 * ERROR_MM)
    };
    let recommended = between(printer(&spec.material).walls, sorted[0]);
    // What was made later is what left so little.
    let (mut thinnest, mut flimsy) = (None::<(f64, V, usize)>, 0.0);
    // The thinnest wall beside each feature, for whoever has to look at all of them.
    let mut walls: BTreeMap<usize, (f64, V)> = BTreeMap::new();
    // A sheet lies flat on the bed and may be one layer. What is thin in two directions stands somewhere.
    let mut flat = None::<V>;
    for s in &spots {
        let Some((thick, triangle)) = wall(&rays, s) else { continue };
        let other = owners[triangle].1;
        if meant(thick, [s.feature, other]) {
            continue;
        }
        let is_flimsy = thick < LEAST_PRINT * recommended - 2.0 * ERROR_MM && dot(rays.normal(triangle), s.out) < -PARALLEL;
        let counts = is_flimsy && flimsy <= FLIMSY_MM2 || thinnest.is_none_or(|t| thick < t.0);
        if spec.drawn().is_some() && !(counts && thick < recommended && is_broad(&rays, s, recommended)) {
            continue;
        }
        if is_flimsy && dot(*flat.get_or_insert(s.out), s.out).abs() < PARALLEL {
            flimsy += s.area;
        }
        let beside = s.feature.max(other);
        if walls.get(&beside).is_none_or(|w| thick < w.0) {
            walls.insert(beside, (thick, s.at));
        }
        if thinnest.is_none_or(|t| thick < t.0) {
            thinnest = Some((thick, s.at, beside));
        }
    }
    if let Some((thick, at, feature)) = thinnest {
        let [good, least] = match spec.made {
            Made::Printed => [recommended, if flimsy > FLIMSY_MM2 { LEAST_PRINT * recommended } else { 0.0 }],
            Made::Milled | Made::Sheet => least_wall(spec),
        };
        if thick < good - 2.0 * ERROR_MM {
            let (beside, help) = if spec.drawn().is_some() {
                (String::new(), "make it thicker there in the program that drew it; if it is meant, write `thin file 0.6mm`")
            } else {
                let help = "make the form thicker or move the cut away from its edge; if it is meant, write `thin NAME 0.6mm` with the name of the feature";
                (format!(", beside {}", name(feature)), help)
            };
            // Each is a wall of its own: allowing one allows no other.
            walls.retain(|f, (mm, _)| *f != feature && *mm < good - 2.0 * ERROR_MM);
            let more: Vec<String> =
                walls.iter().map(|(f, (mm, at))| format!("one of {mm:.2} mm at {}, beside {}", place(*at), name(*f))).collect();
            let more = if more.is_empty() { String::new() } else { format!(", and {}", more.join(", ")) };
            let what = format!("has a wall of {thick:.2} mm at {}{beside}{more}; a part of this size needs {good:.1} mm", place(at));
            let mut d = told(what, help);
            d.subject = vec![name(feature)];
            d.span.clone_from(&spec.features[feature].span);
            if thick < least {
                d.severity = nihilo_ir::Severity::Error;
            }
            diags.push(d);
        }
    }

    match spec.made {
        Made::Printed if printer(&spec.material).supports => {
            // Steeper than 45 degrees a layer holds onto the one below.
            let steep = crate::laid::STEEP;
            let hangs = spots.iter().filter(|s| s.out[2] < steep && s.at[2] > low[2] + 0.1);
            if let Some((feature, _)) = most_of(hangs) {
                let total: f64 = spots.iter().filter(|s| s.out[2] < steep && s.at[2] > low[2] + 0.1).map(|s| s.area).sum();
                diags.push(
                    Diag::note("M006", format!("{} needs supports below {total:.0} mm2, most of it at {}", spec.name, name(feature)))
                        .about(name(feature))
                        .help("z is up in the printer: turn the solid, or let what hangs over rise by 45 degrees")
                        .data(serde_json::json!({ "supports_mm2": total })),
                );
            }
        }
        Made::Printed | Made::Sheet => {}
        Made::Milled => {
            let hidden = spots.iter().filter(|s| !WAYS.iter().any(|w| reaches(&rays, s.at, s.out, *w)));
            if let Some((feature, area)) = most_of(hidden) {
                let mut d = told(
                    format!("has {area:.0} mm2 at {} that no tool reaches along x, y or z", name(feature)),
                    "open it to a side, turn it so that it lies along an axis, or have the solid printed",
                );
                d.subject = vec![name(feature)];
                d.span.clone_from(&spec.features[feature].span);
                diags.push(d);
            }
            if let Some((feature, at, deep)) = corner(&mesh, &owners, &rays) {
                let radius = deep / 10.0 + 0.5;
                let mut d = told(
                    format!("has a sharp inner corner {deep:.1} mm deep at {}, beside {}", place(at), name(feature)),
                    &format!("an end mill is round: round the edge with {radius:.1} mm or more"),
                );
                d.subject = vec![name(feature)];
                d.span.clone_from(&spec.features[feature].span);
                diags.push(d);
            }
        }
    }
    Ok(diags)
}

/// Less than this behind a hole is a rounding error.
const SKIN_MM: f64 = 0.1;

/// Radius and depth of a hole, behind the head of its screw.
fn bore(form: &Form) -> Option<(f64, f64)> {
    match form {
        Form::Cylinder { radius, height } => Some((*radius, *height)),
        Form::Turned { outline } => {
            let Loop::Path { pieces, .. } = &outline.outer else { return None };
            let depth = pieces.iter().map(|p| p.to[1]).reduce(f64::max)?;
            Some((pieces.iter().filter(|p| p.to[1] == depth).map(|p| p.to[0]).fold(0.0, f64::max), depth))
        }
        _ => None,
    }
}

/// Holes that are written as `through` and end before something else, or begin below it, as `M014`.
fn blocked(spec: &SolidSpec, rays: &Rays, owners: &[(usize, usize)]) -> Diags {
    let mut out = Diags::default();
    for f in spec.features.iter().filter(|f| spec.through.contains(&f.name)) {
        let Work::Cut { form, places } = &f.work else { continue };
        let Some((radius, depth)) = bore(form) else { continue };
        // The thickest of what stands in the way, whether that is behind the hole, and what made its far side.
        let mut worst: Option<(f64, bool, usize)> = None;
        for p in places {
            let way = p.direction([0.0, 0.0, 1.0]);
            for k in 0..8 {
                // Beside the middle, where the corners of triangles are, and within the wall.
                let (s, c) = (0.3 + f64::from(k) * std::f64::consts::FRAC_PI_4).sin_cos_();
                let from = p.point([0.7 * radius * c, 0.7 * radius * s, 0.0]);
                // From outside of everything.
                let far = 2.0 * rays.reach(from) + 1.0;
                let start = sub(from, scale(way, far));
                for run in rays.through(start, way).into_iter().map(|r| r.map(|d| d - far)) {
                    let behind = run[0] < depth + SKIN_MM && run[1] > depth + SKIN_MM;
                    let before = run[1] > -SKIN_MM && run[0] < -SKIN_MM;
                    let (thick, end, on) = match (behind, before) {
                        (true, _) => (run[1] - depth, run[1], scale(way, -1.0)),
                        (_, true) => (-run[0], run[0], way),
                        _ => continue,
                    };
                    if worst.is_none_or(|w| thick > w.0) {
                        let outside = sub(add(from, scale(way, end)), scale(on, OFF_MM));
                        let Some((_, triangle)) = rays.first(outside, on) else { continue };
                        worst = Some((thick, behind, owners[triangle].1));
                    }
                }
            }
        }
        let Some((thick, behind, other)) = worst else { continue };
        let (name, other) = (format!("{}/{}", spec.name, f.name), &spec.features[other].name);
        let (what, help) = if behind {
            let what = format!("{name} is `through` and ends {depth:.1} mm deep: behind it lie {thick:.1} mm more, as far as {other}");
            let help = format!(
                "`through` goes as far as the form it begins in; write `depth {:.1}mm` to go through both, or `depth {depth:.1}mm` if it is meant to end there",
                depth + thick
            );
            (what, help)
        } else {
            let what = format!("{name} begins below {thick:.1} mm of the solid, as far as {other}: nothing gets into it from its side");
            (what, format!("begin it in the side of what lies above, or add {other} after it only where the hole is not"))
        };
        let mut d = Diag::warning("M014", what).about(name).help(help);
        d.span.clone_from(&f.span);
        out.push(d);
    }
    out
}

/// What a mill leaves standing well, and at all.
fn least_wall(spec: &SolidSpec) -> [f64; 2] {
    if matches!(spec.material.as_str(), "6061" | "7075" | "") { METAL_WALL } else { PLASTIC_WALL }
}

/// The feature with the largest part of an area, and that part.
fn most_of<'a>(spots: impl Iterator<Item = &'a Spot>) -> Option<(usize, f64)> {
    let mut by: BTreeMap<usize, f64> = BTreeMap::new();
    spots.for_each(|s| *by.entry(s.feature).or_default() += s.area);
    // Less than this is where triangles meet, and no face.
    by.into_iter().filter(|(_, area)| *area > 0.5).max_by(|a, b| a.1.total_cmp(&b.1))
}

fn between(table: &[(f64, f64)], at: f64) -> f64 {
    let Some(i) = table.iter().position(|p| p.0 >= at) else { return table[table.len() - 1].1 };
    if i == 0 {
        return table[0].1;
    }
    let ((a, x), (b, y)) = (table[i - 1], table[i]);
    x + (y - x) * (at - a) / (b - a)
}

/// Distance to the opposite side, where that side looks the other way. Where two sides meet
/// at an edge there is no wall between them.
fn wall(rays: &Rays, s: &Spot) -> Option<(f64, usize)> {
    let inwards = scale(s.out, -1.0);
    let (far, other) = rays.first(add(s.at, scale(inwards, OFF_MM)), inwards)?;
    (dot(rays.normal(other), s.out) < -0.97).then_some((far + OFF_MM, other))
}

/// Whether there is a wall thinner than `good` around a point and not only there.
fn is_broad(rays: &Rays, s: &Spot, good: f64) -> bool {
    let away = if s.out[0].abs() < 0.6 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let x = unit(cross(s.out, away));
    let y = cross(s.out, x);
    let into = scale(s.out, -1.0);
    let is_thin = |r: f64, k: u32| {
        let (sin, cos) = (std::f64::consts::TAU * f64::from(k) / 8.0).sin_cos_();
        let above = add(add(s.at, scale(s.out, r)), add(scale(x, r * cos), scale(y, r * sin)));
        let Some((far, _)) = rays.first(above, into).filter(|(far, _)| *far < 2.0 * r) else { return false };
        let below = add(above, scale(into, far + OFF_MM));
        rays.first(below, into).is_some_and(|(thick, _)| thick < good * ASKEW)
    };
    [BROAD_MM / 2.0, BROAD_MM].into_iter().all(|r| (0..8).all(|k| is_thin(r, k)))
}

fn reaches(rays: &Rays, at: [f64; 3], out: [f64; 3], way: [f64; 3]) -> bool {
    dot(out, way) > -1e-6 && rays.first(add(at, scale(out, 10.0 * OFF_MM)), way).is_none()
}

/// The deepest edge at which two walls meet inside, and that no tool can make with its end.
fn corner(mesh: &crate::Mesh, owners: &[(usize, usize)], rays: &Rays) -> Option<(usize, [f64; 3], f64)> {
    let mut sides: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (i, t) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            sides.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let point = |i: u32| mesh.corners[i as usize];
    let mut worst: Option<(usize, [f64; 3], f64)> = None;
    for ((a, b), both) in &sides {
        let [s, t] = both[..] else { continue };
        // An upright edge is one long side of triangles; the many short ones are where walls
        // cross in a curve, as two bores do, which no tool minds.
        let deep = length(sub(point(*a), point(*b)));
        if owners[s].0 == owners[t].0 || deep < 1.0 {
            continue;
        }
        let (n, m) = (rays.normal(s), rays.normal(t));
        // The third corner of the one triangle lies in front of the other where the edge is inside.
        let third = mesh.triangles[t].into_iter().find(|c| c != a && c != b)?;
        let front = unit(sub(point(third), point(*a)));
        if dot(front, n) < 0.05 || dot(n, m) > 0.94 {
            continue;
        }
        let middle = scale(add(point(*a), point(*b)), 0.5);
        let off = unit(add(n, m));
        // One of the walls is the floor for a tool that comes from its side.
        let floor = |up: [f64; 3], wall: [f64; 3]| {
            WAYS.iter().any(|w| dot(*w, up) > 0.9999 && dot(*w, wall) > -1e-6 && reaches(rays, middle, off, *w))
        };
        // Where nothing gets to at all another message says so.
        if floor(n, m) || floor(m, n) || !WAYS.iter().any(|w| reaches(rays, middle, off, *w)) {
            continue;
        }
        if worst.is_none_or(|w| deep > w.2 + 1e-9) {
            worst = Some((owners[s].1.max(owners[t].1), middle, deep));
        }
    }
    worst
}

/// Points all over a mesh, `spacing` or less from one to the next, or a sixtieth of a large triangle.
pub(crate) fn spots(mesh: &crate::Mesh, owners: &[(usize, usize)], spacing: f64) -> Vec<Spot> {
    let parts = |long: f64| (long / spacing).ceil().clamp(1.0, 60.0) as u32;
    let mut out = Vec::new();
    for (t, (_, feature)) in mesh.triangles.iter().zip(owners) {
        let mut at = t.map(|i| mesh.corners[i as usize]);
        let side = |i: usize| length(sub(at[(i + 1) % 3], at[i]));
        let first = (0..3).fold(0, |best, i| if side(i) > side(best) { i } else { best });
        let long = side(first);
        at.rotate_left(first);
        let [a, b, c] = at;
        let normal = cross(sub(b, a), sub(c, a));
        let area = length(normal) / 2.0;
        if area < 1e-9 {
            continue;
        }
        if long <= spacing {
            out.push(Spot { at: scale(add(add(a, b), c), 1.0 / 3.0), out: unit(normal), area, feature: *feature });
            continue;
        }
        // Cut into strips across its longest side, so that a splinter needs no more points than it is long. On both sides of the
        // foot of the third corner they grow towards that.
        let along = unit(sub(b, a));
        let foot = add(a, scale(along, dot(sub(c, a), along)));
        let (up, high) = (sub(c, foot), 2.0 * area / long);
        for end in [a, b] {
            let base = sub(foot, end);
            let wide = length(base);
            if wide < 1e-9 * long {
                continue;
            }
            let strips = parts(wide);
            for strip in 0..strips {
                let [low, top] = [strip, strip + 1].map(|i| f64::from(i) / f64::from(strips));
                let (whole, cubes) = (top * top - low * low, top * top * top - low * low * low);
                // Its centre, and what it is of the triangle.
                let middle = 2.0 / 3.0 * cubes / whole;
                let rows = parts(high * top);
                for row in 0..rows {
                    out.push(Spot {
                        at: add(end, add(scale(base, middle), scale(up, middle * (f64::from(row) + 0.5) / f64::from(rows)))),
                        out: unit(normal),
                        area: area * wide / long * whole / f64::from(rows),
                        feature: *feature,
                    });
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mesh;

    /// A right triangle, one with an obtuse corner, splinters with the short side at either end and a large one.
    #[test]
    fn spots_lie_everywhere_and_a_splinter_needs_few() {
        let lines = |long: f64| long.ceil() as usize + 1;
        for (b, c) in [
            ([4.0, 0.0, 0.0], [0.0, 3.0, 0.0]),
            ([1.0, 0.0, 0.5], [7.0, 3.0, 0.0]),
            ([40.0, 0.0, 0.0], [0.0, 0.2, 0.0]),
            ([40.0, 0.0, 0.0], [40.0, 0.0, 0.2]),
            ([0.1, 0.1, 0.0], [20.0, 20.0, 0.3]),
            ([30.0, 0.0, 0.0], [10.0, 25.0, 5.0]),
        ] {
            let mesh = Mesh { corners: vec![[0.0; 3], b, c], triangles: vec![[0, 1, 2]] };
            let all = spots(&mesh, &[(0, 3)], 1.0);
            let normal = cross(b, c);
            let area = length(normal) / 2.0;
            let total: f64 = all.iter().map(|s| s.area).sum();
            assert!((total / area - 1.0).abs() < 1e-12, "{b:?} {c:?}: {total}");
            // The same centre, so that a pressure on them has the same moment.
            let mean = all.iter().fold([0.0; 3], |sum, s| add(sum, scale(s.at, s.area / area)));
            assert!(length(sub(mean, scale(add(b, c), 1.0 / 3.0))) < 1e-9, "{b:?} {c:?}: {mean:?}");
            for (i, j) in (0..=40).flat_map(|i| (0..=40 - i).map(move |j| (i, j))) {
                let p = add(scale(b, f64::from(i) / 40.0), scale(c, f64::from(j) / 40.0));
                let near = all.iter().map(|s| length(sub(s.at, p))).fold(f64::INFINITY, f64::min);
                // A corner lies a little beyond the last one.
                assert!(near < 1.25, "{b:?} {c:?}: {near} from {p:?}");
            }
            let long = length(b).max(length(c)).max(length(sub(b, c)));
            assert!(all.len() <= lines(long) * lines(2.0 * area / long) && all.iter().all(|s| s.feature == 3), "{}", all.len());
        }
    }
}
