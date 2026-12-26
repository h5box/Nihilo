//! Forms that another program has drawn: reads STL and STEP, and says what keeps such a file from being a solid.

use crate::Mesh;
use crate::kernel::{Measured, Shaped};
use crate::rays::{V, add, cross, dot, length, scale, sub};
use nihilo_ir::Diag;
use nihilo_ir::math::Exact as _;
use nihilo_ir::solid::{Drawn, Feature};
use std::collections::BTreeMap;

/// The longest side of whatever stands in a device or a machine lies between these. Beyond them the unit is wrong.
const SIZES_MM: [f64; 2] = [2.0, 2000.0];
/// Of the units that would do the one is offered that brings the longest side closest to this.
const USUAL_MM: f64 = 100.0;
const UNITS: [(&str, f64); 4] = [("mm", 1.0), ("cm", 10.0), ("inch", 25.4), ("m", 1000.0)];
/// Two surfaces of one body that cross each other by less change neither its mass nor its print.
const CROSS_MM: f64 = 0.1;
/// So many lines go through the longest side of a mesh to see where it is inside of itself.
const LINES: f64 = 200.0;

/// What came out of a file.
pub(crate) enum Read {
    Mesh(Mesh),
    Exact(Box<Shaped>, Option<String>),
}

struct Teller<'a> {
    feature: &'a Feature,
    of: &'a str,
    file: &'a str,
}

fn place(p: V) -> String {
    format!("{:.1} {:.1} {:.1}", p[0] + 0.0, p[1] + 0.0, p[2] + 0.0)
}

impl Teller<'_> {
    fn error(&self, what: impl std::fmt::Display, help: impl Into<String>) -> Diag {
        Diag::error("M016", format!("{} {what}", self.file))
            .about(format!("{}/{}", self.of, self.feature.name))
            .at_opt(self.feature.span.as_ref())
            .help(help)
    }

    /// Whether a thing of this size can be meant.
    fn size(&self, (low, high): (V, V), unit_mm: Option<f64>) -> Result<(), Diag> {
        let size = sub(high, low);
        let longest = size.into_iter().fold(0.0, f64::max);
        if (SIZES_MM[0]..=SIZES_MM[1]).contains(&longest) {
            return Ok(());
        }
        let three = |by: f64| size.map(|v| significant(v * by)).join(" x ");
        let help = match unit_mm {
            Some(now) => {
                let far = |mm: f64| (longest / now * mm / USUAL_MM).ln_().abs();
                let other = UNITS.into_iter().min_by(|a, b| far(a.1).total_cmp(&far(b.1))).unwrap_or(UNITS[0]);
                format!("`in {}` would make it {} mm", other.0, three(other.1 / now))
            }
            None => "the program that wrote it has declared another unit than it was drawn in: set it there and save it again".into(),
        };
        Err(self.error(format!("is {} mm large, so its unit is wrong", three(1.0)), help))
    }
}

/// Three digits, as many as somebody compares.
fn significant(v: f64) -> String {
    let digits = if v > 0.0 { (2.0 - v.log10_().floor()).clamp(0.0, 6.0) as usize } else { 0 };
    format!("{v:.digits$}")
}

pub(crate) fn read(solid: &str, feature: &Feature, drawn: &Drawn) -> Result<Read, Diag> {
    let tell = Teller { feature, of: solid, file: &drawn.file };
    let Some(unit) = drawn.unit_mm else { return step(&tell, &drawn.data) };
    let again = "save it again as STL, in the program that drew it";
    let corners = triangles(&drawn.data).map_err(|why| tell.error(format!("cannot be read: {why}"), again))?;
    let mesh = joined(&corners, unit);
    if mesh.triangles.is_empty() {
        return Err(tell.error("has no triangles in it", again));
    }
    tell.size(ends(&mesh), Some(unit))?;
    closed(&tell, &mesh)?;
    if mesh.volume() < 0.0 {
        let help = "let the program that drew it turn all its normals around, and save it again";
        return Err(tell.error("is inside out: its triangles face into the material", help));
    }
    simple(&tell, &mesh)?;
    let bodies = pieces(&mesh);
    if let [first, second, ..] = &bodies[..] {
        let text = format!(
            "holds {} bodies that do not touch: {} mm3 at {}, and {} mm3 at {}{}",
            bodies.len(),
            significant(first.0),
            place(first.1),
            significant(second.0),
            place(second.1),
            if bodies.len() > 2 { ", among them" } else { "" }
        );
        return Err(tell.error(text, "save each as a file of its own and make a `solid` of it; crumbs are left from cutting, delete them"));
    }
    Ok(Read::Mesh(mesh))
}

fn step(tell: &Teller, data: &[u8]) -> Result<Read, Diag> {
    let again = "save it again as STEP, AP214 or AP242, with one solid in it, or as STL, which every form can be";
    let text = std::str::from_utf8(data).map_or_else(|_| data.iter().map(|b| char::from(*b)).collect(), str::to_string);
    let (shaped, healed) = Shaped::read(&text).map_err(|why| tell.error(format!("cannot be read: {why}"), again))?;
    let inside = |e| tell.error(format!("cannot be read: {e:?}"), again);
    tell.size(shaped.bounds().map_err(inside)?, None)?;
    let pieces = shaped.pieces().map_err(inside)?;
    if pieces != 1 {
        return Err(
            tell.error(format!("holds {pieces} bodies that do not touch"), "save each as a file of its own and make a `solid` of it")
        );
    }
    if shaped.measure().map_err(inside)?.volume <= 0.0 {
        return Err(tell.error("is inside out: its faces look into the material", again));
    }
    Ok(Read::Exact(Box::new(shaped), healed))
}

fn number(bytes: &[u8]) -> f32 {
    let mut four = [0; 4];
    four.copy_from_slice(&bytes[..4]);
    f32::from_le_bytes(four)
}

const HEAD: usize = 84;
const EACH: usize = 50;

/// The corners of all triangles, three by three, as they stand in the file.
fn triangles(data: &[u8]) -> Result<Vec<[f32; 3]>, String> {
    let announced = data.get(80..HEAD).map(|n| u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize);
    let fits = announced.is_some_and(|n| data.len() == HEAD + EACH * n);
    // Binary ones may begin with "solid", too.
    let out = if !fits && data.trim_ascii_start().starts_with(b"solid") { ascii(data)? } else { binary(data, announced)? };
    if let Some(i) = out.iter().position(|c| c.iter().any(|v| !v.is_finite())) {
        return Err(format!("a corner of triangle {} is no number", i / 3 + 1));
    }
    Ok(out)
}

fn binary(data: &[u8], announced: Option<usize>) -> Result<Vec<[f32; 3]>, String> {
    let announced = announced.ok_or("it is too short for an STL")?;
    let there = (data.len() - HEAD) / EACH;
    if there < announced {
        return Err(format!("it announces {announced} triangles and ends after {there}, so a part of it is missing or it is no STL"));
    }
    // After the normal, which follows from the corners.
    let corner = |t: &[u8], i: usize| [0, 1, 2].map(|k| number(&t[12 + 12 * i + 4 * k..]));
    let all = data[HEAD..].as_chunks::<EACH>().0.iter().take(announced);
    Ok(all.flat_map(|t| [0, 1, 2].map(|i| corner(t, i))).collect())
}

fn ascii(data: &[u8]) -> Result<Vec<[f32; 3]>, String> {
    let text = String::from_utf8_lossy(data);
    let mut out = Vec::new();
    let mut ended = false;
    for (i, line) in text.lines().enumerate() {
        let mut words = line.split_ascii_whitespace();
        match words.next() {
            Some("vertex") => {
                let mut next = || words.next().and_then(|w| w.parse::<f32>().ok()).ok_or(format!("line {} has no three numbers", i + 1));
                out.push([next()?, next()?, next()?]);
            }
            Some("endfacet") if out.len() % 3 != 0 => return Err(format!("the facet that ends in line {} is no triangle", i + 1)),
            Some("endsolid") => ended = true,
            _ => {}
        }
    }
    if !ended {
        return Err("it ends before its `endsolid`, so a part of it is missing".into());
    }
    if out.len() % 3 != 0 { Err("its last facet is no triangle".into()) } else { Ok(out) }
}

/// Triangles that name their corners: those at exactly the same place are one.
fn joined(all: &[[f32; 3]], unit: f64) -> Mesh {
    // 0 and -0 are the same place.
    let key = |c: &[f32; 3]| c.map(|v| (v + 0.0).to_bits());
    let mut known: BTreeMap<[u32; 3], u32> = BTreeMap::new();
    let mut out = Mesh::default();
    let (threes, _) = all.as_chunks::<3>();
    for t in threes {
        let ids = t.each_ref().map(|c| {
            *known.entry(key(c)).or_insert_with(|| {
                out.corners.push(c.map(|v| f64::from(v + 0.0) * unit));
                out.corners.len() as u32 - 1
            })
        });
        // One that is only a line has no sides that could be missing.
        if ids[0] != ids[1] && ids[1] != ids[2] && ids[2] != ids[0] {
            out.triangles.push(ids);
        }
    }
    out
}

pub(crate) fn ends(mesh: &Mesh) -> (V, V) {
    around(mesh.triangles.iter().flatten().map(|i| mesh.corners[*i as usize]))
}

fn around(points: impl Iterator<Item = V>) -> (V, V) {
    points.fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), |(low, high), p| {
        ([0, 1, 2].map(|i| low[i].min(p[i])), [0, 1, 2].map(|i| high[i].max(p[i])))
    })
}

/// Finds which of so many things belong together.
struct Groups(Vec<usize>);

impl Groups {
    fn new(n: usize) -> Groups {
        Groups((0..n).collect())
    }
    fn of(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.of(a), self.of(b));
        self.0[a.max(b)] = a.min(b);
    }
}

/// Every side of a triangle is that of another one, which runs along it the other way.
fn closed(tell: &Teller, mesh: &Mesh) -> Result<(), Diag> {
    // How often each side is there forwards and backwards.
    let mut sides: BTreeMap<(u32, u32), [u32; 2]> = BTreeMap::new();
    for t in &mesh.triangles {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            sides.entry((a.min(b), a.max(b))).or_default()[usize::from(a > b)] += 1;
        }
    }
    let wrong: Vec<(&(u32, u32), &[u32; 2])> = sides.iter().filter(|(_, n)| n[0] != n[1]).collect();
    if wrong.is_empty() {
        return Ok(());
    }
    // An even number of triangles meets there, but some of them face the other way.
    let open: Vec<(u32, u32)> = wrong.iter().filter(|(_, n)| (n[0] + n[1]) % 2 == 1).map(|x| *x.0).collect();
    let mut groups = Groups::new(mesh.corners.len());
    let some = if open.is_empty() { wrong.iter().map(|x| *x.0).collect() } else { open.clone() };
    some.iter().for_each(|(a, b)| groups.join(*a as usize, *b as usize));
    let mut each: BTreeMap<usize, Vec<V>> = BTreeMap::new();
    for (a, b) in &some {
        let at = |i: &u32| mesh.corners[*i as usize];
        each.entry(groups.of(*a as usize)).or_default().extend([at(a), at(b)]);
    }
    let boxes = each.values().map(|p| around(p.iter().copied()));
    let Some((low, high)) = boxes.max_by(|a, b| length(sub(a.1, a.0)).total_cmp(&length(sub(b.1, b.0)))) else { return Ok(()) };
    let (middle, wide) = (place(scale(add(low, high), 0.5)), length(sub(high, low)));
    if open.is_empty() {
        let text = format!("has triangles that face the wrong way beside others that do not, the most of them around {middle}");
        return Err(tell.error(text, "let the program that drew it make its normals consistent, and save it again"));
    }
    let many = if each.len() == 1 { "a hole".to_string() } else { format!("{} holes", each.len()) };
    let text =
        format!("is not closed: it has {many}{} {wide:.1} mm across around {middle}", if each.len() == 1 { "," } else { ", the largest" });
    Err(tell.error(
        text,
        "triangles are missing there, or two that lie side by side do not share their corners: let the program that drew it repair the mesh, or make it a solid",
    ))
}

/// Which side of the line from `a` to `b` a point is on. The same line gives the same answer from both of its triangles.
fn left(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> bool {
    let of = |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    if (a[0], a[1]) <= (b[0], b[1]) { of(a, b) >= 0.0 } else { of(b, a) < 0.0 }
}

/// Follows lines through the mesh: each goes in, comes out, and is never inside twice nor less than outside.
fn simple(tell: &Teller, mesh: &Mesh) -> Result<(), Diag> {
    let (low, high) = ends(mesh);
    let size = sub(high, low);
    let pitch = size.into_iter().fold(0.0, f64::max) / LINES;
    // Kind, how far, and where in the middle.
    let mut worst: Option<(bool, f64, V)> = None;
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        // Not where edges of triangles are likely to be.
        let line = |i: usize, k: usize, shift: f64| low[k] + (i as f64 + shift) * pitch;
        let first = |x: f64, k: usize, shift: f64| ((x - low[k]) / pitch - shift).ceil().max(0.0) as usize;
        let mut hits: BTreeMap<(usize, usize), Vec<(f64, i32)>> = BTreeMap::new();
        for t in &mesh.triangles {
            let p = t.map(|i| mesh.corners[i as usize]);
            let flat = p.map(|c| [c[u], c[v]]);
            let normal = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            if normal[axis] == 0.0 {
                continue;
            }
            let range = |k: usize, w: usize, shift: f64| {
                let (a, b) = flat.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), c| (a.min(c[w]), b.max(c[w])));
                first(a, k, shift)..first(b, k, shift) + 1
            };
            let up = normal[axis] > 0.0;
            for i in range(u, 0, 0.4142) {
                for j in range(v, 1, 0.5858) {
                    let at = [line(i, u, 0.4142), line(j, v, 0.5858)];
                    let inside = (0..3).all(|k| left(flat[k], flat[(k + 1) % 3], at) == up);
                    if inside {
                        let away = normal[u] * (at[0] - p[0][u]) + normal[v] * (at[1] - p[0][v]);
                        hits.entry((i, j)).or_default().push((p[0][axis] - away / normal[axis], if up { -1 } else { 1 }));
                    }
                }
            }
        }
        for ((i, j), mut on) in hits {
            on.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
            let mut deep = 0;
            for pair in on.windows(2) {
                deep += pair[0].1;
                let long = pair[1].0 - pair[0].0;
                if (0..=1).contains(&deep) || long < CROSS_MM || worst.is_some_and(|w| w.1 >= long) {
                    continue;
                }
                let mut at = [0.0; 3];
                (at[u], at[v], at[axis]) = (line(i, u, 0.4142), line(j, v, 0.5858), (pair[0].0 + pair[1].0) / 2.0);
                worst = Some((deep > 1, long, at));
            }
        }
    }
    match worst {
        None => Ok(()),
        Some((true, long, at)) => {
            let text = format!("has bodies or walls that lie in one another, {long:.1} mm deep at {}", place(at));
            Err(tell.error(text, "unite them in the program that drew it, so that nothing counts twice, and save it again"))
        }
        Some((false, long, at)) => {
            let text = format!("is inside out in a part: {long:.1} mm at {}", place(at));
            Err(tell.error(
                text,
                "one of its bodies faces the wrong way, or its surface crosses itself: turn that body's normals around, or repair it",
            ))
        }
    }
}

/// Volume and middle of each body, the largest first. The wall of a hollow belongs to what is around it.
fn pieces(mesh: &Mesh) -> Vec<(f64, V)> {
    let mut groups = Groups::new(mesh.corners.len());
    for t in &mesh.triangles {
        groups.join(t[0] as usize, t[1] as usize);
        groups.join(t[1] as usize, t[2] as usize);
    }
    let mut each: BTreeMap<usize, Mesh> = BTreeMap::new();
    for t in &mesh.triangles {
        let own = each.entry(groups.of(t[0] as usize)).or_default();
        let first = own.corners.len() as u32;
        own.corners.extend(t.map(|i| mesh.corners[i as usize]));
        own.triangles.push([first, first + 1, first + 2]);
    }
    let one = |m: Mesh| {
        let (low, high) = ends(&m);
        (m.volume(), scale(add(low, high), 0.5))
    };
    let mut out: Vec<(f64, V)> = each.into_values().map(one).filter(|b| b.0 > 0.0).collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out
}

/// By the theorem of Gauss, which is exact for flat sides.
pub(crate) fn measure(mesh: &Mesh) -> Measured {
    // From a corner of its own, so that a place far from the origin costs no digits.
    let from = mesh.triangles.first().map_or([0.0; 3], |t| mesh.corners[t[0] as usize]);
    let (mut volume, mut area, mut first, mut second) = (0.0, 0.0, [0.0; 3], [[0.0; 3]; 3]);
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| sub(mesh.corners[i as usize], from));
        area += length(cross(sub(b, a), sub(c, a))) / 2.0;
        let six = dot(a, cross(b, c));
        let sum = add(add(a, b), c);
        volume += six / 6.0;
        first = add(first, scale(sum, six / 24.0));
        for i in 0..3 {
            for j in 0..3 {
                second[i][j] += six / 120.0 * (sum[i] * sum[j] + a[i] * a[j] + b[i] * b[j] + c[i] * c[j]);
            }
        }
    }
    let centre = scale(first, 1.0 / volume);
    let spread = |i: usize, j: usize| second[i][j] - volume * centre[i] * centre[j];
    let whole: f64 = (0..3).map(|i| spread(i, i)).sum();
    let inertia = [0, 1, 2].map(|i| [0, 1, 2].map(|j| if i == j { whole } else { 0.0 } - spread(i, j)));
    Measured { volume, area, centre: add(from, centre), inertia }
}
