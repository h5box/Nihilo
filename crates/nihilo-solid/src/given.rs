//! A solid whose shape a file brings: STL, which is triangles, or STEP, which is as exact as what is made here.

use crate::Mesh;
use crate::build::{Shape, Solid, broken};
use crate::kernel::{Measured, Refusal, Shaped};
use crate::rays::{V, add, cross, dot, length, scale, sub};
use nihilo_ir::Diag;
use nihilo_ir::solid::{Given, SolidSpec};
use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) fn read(spec: &SolidSpec, given: &Given) -> Result<Solid, Diag> {
    let fail = |(what, help): Wrong| {
        Diag::error("M016", format!("{}: {} {what}", spec.name, given.file)).about(&spec.name).at_opt(given.span.as_ref()).help(help)
    };
    match given.unit_mm {
        Some(unit) => {
            let mesh = triangles(&given.bytes, unit).map_err(fail)?;
            closed(&mesh).map_err(fail)?;
            let m = measured(&mesh).map_err(fail)?;
            Ok(Solid::new(spec, Shape::Triangles(Arc::new(mesh)), m))
        }
        None => {
            let text = std::str::from_utf8(&given.bytes).map_err(|_| fail(("is not text, and no STEP file".into(), STEP)))?;
            let (shape, m) = exact(text).map_err(|e| match e {
                Refusal::Other(why) => fail((why, STEP)),
                e => broken(&spec.name, &e),
            })?;
            Ok(Solid::new(spec, Shape::Exact(Box::new(shape)), m))
        }
    }
}

/// What is wrong with a file, and what to do.
type Wrong = (String, &'static str);

const STEP: &str = "save one solid as STEP AP214 or AP242, not as a mesh in a STEP file; or save it as STL";
const REPAIR: &str = "repair it in the program that made it, or in one for meshes, until it encloses a volume";

fn exact(text: &str) -> Result<(Shaped, Measured), Refusal> {
    let shape = Shaped::read(text)?;
    shape.verify(true)?;
    let m = shape.measure()?;
    Ok((shape, m))
}

/// Of an STL in either form. Corners at the same place are one.
fn triangles(bytes: &[u8], unit_mm: f64) -> Result<Mesh, Wrong> {
    let corners = match counted(bytes) {
        Some(count) => binary(&bytes[84..], count),
        None => written(bytes)?,
    };
    if corners.is_empty() {
        return Err(("has no triangles".into(), "save the solid again as STL"));
    }
    let mut mesh = Mesh::default();
    let mut known: BTreeMap<[u32; 3], u32> = BTreeMap::new();
    for t in &corners {
        if !t.iter().flatten().all(|v| v.is_finite()) {
            return Err(("has a corner that is no number".into(), "save the solid again as STL"));
        }
        let t = t.map(|p| {
            // -0 and 0 are the same place.
            *known.entry(p.map(|v| (v + 0.0).to_bits())).or_insert_with(|| {
                mesh.corners.push(p.map(|v| f64::from(v) * unit_mm));
                mesh.corners.len() as u32 - 1
            })
        });
        // One that has shrunk to a line encloses nothing, and its two sides close on each other.
        if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
            mesh.triangles.push(t);
        }
    }
    Ok(mesh)
}

/// How many triangles a binary STL has. Its header may begin with `solid` all the same: its length decides.
fn counted(bytes: &[u8]) -> Option<usize> {
    let count = u32::from_le_bytes(bytes.get(80..84)?.try_into().ok()?) as usize;
    (count.checked_mul(50)?.checked_add(84)? == bytes.len()).then_some(count)
}

fn binary(bytes: &[u8], count: usize) -> Vec<[[f32; 3]; 3]> {
    let number = |b: &[u8], i: usize| f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    // Behind the normal, which the corners say as well.
    let one = |b: &[u8; 50]| [0, 1, 2].map(|c| [0, 1, 2].map(|k| number(b, 12 + 12 * c + 4 * k)));
    bytes.as_chunks::<50>().0.iter().take(count).map(one).collect()
}

fn written(bytes: &[u8]) -> Result<Vec<[[f32; 3]; 3]>, Wrong> {
    let none = || ("is no STL".to_string(), "it is neither as long as a binary one says, nor text that begins with `solid`: save it again");
    let text = std::str::from_utf8(bytes).map_err(|_| none())?;
    if !text.trim_start().starts_with("solid") {
        return Err(none());
    }
    let mut points: Vec<[f32; 3]> = Vec::new();
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let mut words = line.split_ascii_whitespace();
        match words.next() {
            Some("vertex") => {
                let numbers: Vec<f32> = words.map_while(|w| w.parse().ok()).collect();
                let [x, y, z] = numbers[..] else {
                    return Err((format!("has no three numbers in line {}", i + 1), "save the solid again as STL"));
                };
                points.push([x, y, z]);
            }
            Some("endfacet") => {
                let [a, b, c] = points[..] else {
                    return Err((format!("has no triangle in the facet that ends in line {}", i + 1), "save the solid again as STL"));
                };
                out.push([a, b, c]);
                points.clear();
            }
            _ => {}
        }
    }
    if !points.is_empty() {
        return Err(("ends within a triangle".into(), "the file is cut off: save or copy it again"));
    }
    Ok(out)
}

/// Every edge has to be walked as often one way as the other: otherwise there is a hole, or a triangle looks the wrong way.
fn closed(mesh: &Mesh) -> Result<(), Wrong> {
    let mut walked: BTreeMap<(u32, u32), i32> = BTreeMap::new();
    for t in &mesh.triangles {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *walked.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
        }
    }
    let open: Vec<(u32, u32)> = walked.into_iter().filter(|x| x.1 != 0).map(|x| x.0).collect();
    let Some((a, b)) = open.first() else { return Ok(()) };
    let [x, y, z] = scale(add(mesh.corners[*a as usize], mesh.corners[*b as usize]), 0.5).map(|v| (v * 10.0).round() / 10.0 + 0.0);
    let edges = if open.len() == 1 { "1 edge has".into() } else { format!("{} edges have", open.len()) };
    Err((format!("is not closed: {edges} no triangle on one side, or one that looks the wrong way; one is at {x} {y} {z} mm"), REPAIR))
}

/// Of the tetrahedra between a point in the middle of it and each triangle, which add up exactly.
fn measured(mesh: &Mesh) -> Result<Measured, Wrong> {
    let (low, high) = mesh.bounds();
    let middle = scale(add(low, high), 0.5);
    let (mut volume, mut area, mut first, mut second) = (0.0, 0.0, [0.0; 3], [[0.0; 3]; 3]);
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| sub(mesh.corners[i as usize], middle));
        let six = dot(a, cross(b, c));
        let sum: V = add(add(a, b), c);
        area += length(cross(sub(b, a), sub(c, a))) / 2.0;
        volume += six / 6.0;
        for i in 0..3 {
            first[i] += six / 24.0 * sum[i];
            for k in 0..3 {
                second[i][k] += six / 120.0 * (sum[i] * sum[k] + a[i] * a[k] + b[i] * b[k] + c[i] * c[k]);
            }
        }
    }
    if volume < 0.0 {
        return Err(("is inside out: all its triangles look inwards".into(), "turn the normals round in the program that made it"));
    }
    // As flat as rounding makes a sheet of paper.
    if volume <= 1e-9 * area * length(sub(high, low)) {
        return Err(("encloses nothing".into(), REPAIR));
    }
    let off = first.map(|v| v / volume);
    let about = |i: usize, k: usize| second[i][k] - volume * off[i] * off[k];
    let trace = about(0, 0) + about(1, 1) + about(2, 2);
    let inertia = [0, 1, 2].map(|i| [0, 1, 2].map(|k| if i == k { trace - about(i, i) } else { -about(i, k) }));
    Ok(Measured { volume, area, centre: add(middle, off), inertia })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build;
    use nihilo_ir::solid::{Form, Pose};

    fn given(file: &str, unit_mm: Option<f64>, bytes: Vec<u8>) -> SolidSpec {
        let given = Given { file: file.into(), unit_mm, sha256: String::new(), bytes: bytes.into(), span: None };
        SolidSpec { given: Some(given), ..SolidSpec::new("Skin", "#f6e2a0") }
    }

    /// Not alike in any direction, and with a hole.
    fn model() -> Solid {
        let body = Form::Box { low: [1.0, 2.0, 3.0], high: [31.0, 22.0, 13.0] };
        let bore = Form::Cylinder { radius: 4.0, height: 30.0 };
        build(&SolidSpec::new("model", "").add("body", body, &[Pose::default()]).cut("bore", bore, &[Pose::at(9.0, 9.0, -5.0)])).unwrap()
    }

    fn near(a: f64, b: f64, part: f64) {
        assert!((a - b).abs() <= part * b.abs().max(1e-12), "{a} and {b}");
    }

    fn alike(a: &Solid, b: &Solid, part: f64) {
        near(a.volume(), b.volume(), part);
        near(a.area(), b.area(), part);
        let (a, b) = (a.mass(1.0), b.mass(1.0));
        let most = b.inertia[0].max(b.inertia[1]).max(b.inertia[2]);
        (0..3).for_each(|i| near(a.centre_mm[i], b.centre_mm[i], part));
        (0..6).for_each(|i| assert!((a.inertia[i] - b.inertia[i]).abs() < part * most, "{:?} {:?}", a.inertia, b.inertia));
    }

    fn text_of(mesh: &Mesh) -> Vec<u8> {
        let mut out = String::from("solid model\n");
        for t in &mesh.triangles {
            out += "facet normal 0 0 0\n outer loop\n";
            t.iter().map(|i| mesh.corners[*i as usize]).for_each(|[x, y, z]| out += &format!("  vertex {x:e} {y:e} {z:e}\n"));
            out += " endloop\nendfacet\n";
        }
        (out + "endsolid model\n").into_bytes()
    }

    /// The kernel measures its own faces, this adds up triangles: the same to what the triangles are off.
    #[test]
    fn a_file_has_the_mass_of_the_solid_that_it_was_made_from() {
        let model = model();
        let mesh = model.mesh(0.001).unwrap();
        for bytes in [mesh.stl("model"), text_of(&mesh)] {
            alike(&build(&given("skin.stl", Some(1.0), bytes)).unwrap(), &model, 1e-3);
        }
        let step = build(&given("skin.step", None, model.step().unwrap().into_bytes())).unwrap();
        alike(&step, &model, 1e-9);
        assert!(step.is_exact());
    }

    /// Formulas, with nothing of ours between: a tetrahedron on the axes with legs a, b, c has abc/6, and a tenth of that times
    /// a squared less a sixteenth about its centre.
    #[test]
    fn a_tetrahedron_is_what_the_books_say_and_the_unit_counts() {
        let [a, b, c] = [0.02_f64, 0.03, 0.05];
        let p = [[0.0; 3], [a, 0.0, 0.0], [0.0, b, 0.0], [0.0, 0.0, c]];
        let mesh = Mesh { corners: p.to_vec(), triangles: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]] };
        let s = build(&given("skin.stl", Some(1000.0), mesh.stl("t"))).unwrap();
        near(s.volume(), a * b * c / 6.0 * 1e9, 1e-6);
        let m = s.mass(1.0);
        (0..3).for_each(|i| near(m.centre_mm[i], [a, b, c][i] / 4.0 * 1e3, 1e-6));
        near(m.inertia[0], m.kg * 3.0 / 80.0 * (b * b + c * c), 1e-5);
        near(m.inertia[3], m.kg * a * b / 80.0, 1e-5);
    }

    #[test]
    fn what_is_wrong_with_a_file_is_said() {
        let mesh = model().mesh(0.1).unwrap();
        let said = |bytes: Vec<u8>| {
            let d = build(&given("skin.stl", Some(1.0), bytes)).unwrap_err();
            assert!(d.code == "M016" && d.help.is_some(), "{d:?}");
            d.message
        };
        let mut holed = mesh.clone();
        holed.triangles.pop();
        assert!(said(holed.stl("x")).contains("is not closed: 3 edges have"));
        let mut one = mesh.clone();
        one.triangles[0].swap(0, 1);
        assert!(said(one.stl("x")).contains("is not closed"));
        let mut inwards = mesh.clone();
        inwards.triangles.iter_mut().for_each(|t| t.swap(0, 1));
        assert!(said(inwards.stl("x")).contains("inside out"));
        let whole = mesh.stl("x");
        assert!(said(whole[..whole.len() - 7].to_vec()).contains("is no STL"));
        let text = text_of(&mesh);
        assert!(said(text[..text.len() - 30].to_vec()).contains("ends within a triangle"));
        assert!(said(b"solid nothing\nendsolid".to_vec()).contains("no triangles"));
        assert!(said(Vec::new()).contains("is no STL"));
        let d = build(&given("skin.step", None, b"ISO-10303-21; nonsense".to_vec())).unwrap_err();
        assert!(d.code == "M016" && d.help.is_some(), "{d:?}");
    }

    /// A hollow shell weighs its walls.
    #[test]
    fn a_shell_within_a_shell_is_a_hollow() {
        let block =
            |s: f64| build(&SolidSpec::new("b", "").add("b", Form::Box { low: [-s; 3], high: [s; 3] }, &[Pose::default()])).unwrap();
        let (mut both, inner) = (block(10.0).mesh(0.1).unwrap(), block(8.0).mesh(0.1).unwrap());
        let n = both.corners.len() as u32;
        both.corners.extend(inner.corners);
        both.triangles.extend(inner.triangles.iter().map(|t| [t[1] + n, t[0] + n, t[2] + n]));
        near(build(&given("skin.stl", Some(1.0), both.stl("x"))).unwrap().volume(), 8000.0 - 4096.0, 1e-9);
    }
}
