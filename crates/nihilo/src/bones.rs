//! `build/solids/bones`: what somebody has to know who draws a skin around a machine.

use crate::frame::{self, Frame};
use crate::openings;
use nihilo_ir::Diag;
use nihilo_ir::machine::{Joint, JointKind, Machine};
use nihilo_solid::{Mesh, Way, swept};
use serde_json::{Value, json};

/// How far triangles lie from a solid.
const ERROR_MM: f64 = 0.05;

fn round(v: f64) -> f64 {
    (v * 1e4).round() / 1e4 + 0.0
}

fn of_axis(v: [f64; 3]) -> [f64; 3] {
    v.map(|v| (v * 1e6).round() / 1e6 + 0.0)
}

fn joined(all: &[Mesh]) -> Mesh {
    let mut out = Mesh::default();
    for m in all {
        let first = out.corners.len() as u32;
        out.corners.extend(&m.corners);
        out.triangles.extend(m.triangles.iter().map(|t| t.map(|i| i + first)));
    }
    out
}

fn ends(m: &Mesh) -> Option<[[f64; 3]; 2]> {
    let first = *m.corners.first()?;
    let both =
        m.corners.iter().fold([first, first], |[low, high], c| [[0, 1, 2].map(|i| low[i].min(c[i])), [0, 1, 2].map(|i| high[i].max(c[i]))]);
    Some(both.map(|p| p.map(|v| (v * 100.0).round() / 100.0 + 0.0)))
}

/// Degrees or millimetres. A hinge without ends goes once around; of a slide without ends there is none.
pub fn ends_of(j: &Joint) -> Option<[f64; 2]> {
    let ends = [j.range.min, j.range.max];
    match j.kind {
        JointKind::Slide => Some(ends.map(|v| v * 1e3)).filter(|e| e.iter().all(|v| v.is_finite())),
        _ if ends.iter().all(|v| v.is_finite()) => Some(ends.map(f64::to_degrees)),
        _ => Some([0.0, 360.0]),
    }
}

/// The files by name. All of them in the axes of the link that stands still, with every joint at 0. A skin that is there already
/// is not in them.
pub fn files(f: &Frame, m: &Machine) -> Result<Vec<(String, Vec<u8>)>, Diag> {
    let zero = m.at_zero();
    let mut out = Vec::new();
    let (mut links, mut parts, mut whole): (Vec<Value>, Vec<Value>, Vec<Mesh>) = Default::default();
    for (id, l) in m.links.iter().enumerate() {
        let mut own: Vec<Mesh> = Vec::new();
        for (name, mesh) in f.bones(m, id, ERROR_MM)? {
            let mesh = mesh.placed(&zero[id]);
            parts.extend(ends(&mesh).map(|e| json!({ "part": name, "of": l.name, "box_mm": e })));
            own.push(mesh);
        }
        let Some(size) = ends(&joined(&own)) else { continue };
        let file = format!("bones/links/{}.stl", l.name);
        out.push((file.clone(), joined(&own).stl(&l.name)));
        let matrix = zero[id].matrix().map(of_axis);
        let mut told = json!({ "link": l.name, "file": file, "box_mm": size, "at_mm": zero[id].at_mm.map(round), "turned": matrix, "kg": m.mass(id).kg });
        let joint = m.joints.iter().find(|j| j.child == id && j.kind != JointKind::Fixed);
        let way = joint.and_then(|j| {
            let [from, to] = ends_of(j)?;
            let axis = zero[id].direction(j.axis);
            Some(match j.kind {
                JointKind::Slide => Way::Slides { axis, from, to },
                _ => Way::Turns { at_mm: zero[id].at_mm, axis, from, to },
            })
        });
        if let Some((room, more)) = way.and_then(|w| swept(&own, w)) {
            let file = format!("bones/rooms/{}.stl", l.name);
            told["room"] = json!({ "file": file, "larger_mm": round(more) });
            out.push((file, room.stl(&l.name)));
        }
        links.push(told);
        whole.extend(own);
    }
    for (_, solid, at) in frame::rods(m)? {
        whole.push(solid.mesh(ERROR_MM)?.placed(&at));
    }
    let rods: Vec<Value> = (m.rods.iter())
        .map(|r| {
            let ends = r.ends.map(|e| json!({ "link": m.links[e.link].name, "at_mm": zero[e.link].point(e.at_mm).map(round) }));
            json!({ "rod": r.name, "ends": ends, "length_mm": round(r.length_mm), "round_mm": r.round_mm })
        })
        .collect();
    let joints: Vec<Value> = (m.joints.iter())
        .map(|j| {
            let mut told = json!({
                "joint": j.name, "from": m.links[j.parent].name, "moves": m.links[j.child].name, "kind": j.kind,
                "at_mm": zero[j.child].at_mm.map(round), "axis": of_axis(zero[j.child].direction(j.axis)),
            });
            let unit = if j.kind == JointKind::Slide { "range_mm" } else { "range_deg" };
            if j.kind != JointKind::Fixed {
                told[unit] = json!(ends_of(j).map(|e| e.map(round)));
            }
            told
        })
        .collect();
    let wanted: Vec<Value> = (m.units.iter().enumerate())
        .filter_map(|(id, u)| u.mount.as_ref().map(|(link, at)| (id, *link, at)))
        .flat_map(|(id, link, at)| {
            let all = openings::of_unit(m, id, &at.then(&zero[link]));
            let of = &m.links[link].name;
            all.into_iter().map(move |w| {
                json!({
                    "part": w.part, "of": of, "kind": w.word(), "at_mm": w.at_mm.map(round), "towards": of_axis(w.axes[2]), "across": of_axis(w.axes[0]),
                    "size_mm": [round(w.size_mm.0), round(w.size_mm.1)], "round": w.round,
                })
            })
        })
        .collect();
    let unknown: Vec<String> = (m.units.iter().enumerate())
        .filter(|(_, u)| u.mount.is_some())
        .flat_map(|(id, u)| {
            let d = &m.designs[u.design];
            openings::known(d)
                .1
                .into_iter()
                .filter(move |p| !openings::is_cabled(m, id, *p))
                .map(move |p| format!("{}/{}", u.name, d.parts[p].path))
        })
        .collect();
    out.push(("bones/whole.stl".into(), joined(&whole).stl(&m.name)));
    let table = json!({
        "machine": m.name, "version": m.version,
        "axes": "millimetres and degrees, in the axes of the link that stands still, with all joints at 0; `turned` has the axes of a link as columns",
        "joints": joints, "links": links, "rods": rods, "parts": parts, "openings": wanted, "openings_without_a_place": unknown,
    });
    out.push(("bones/bones.json".into(), (serde_json::to_string_pretty(&table).unwrap_or_default() + "\n").into_bytes()));
    Ok(out)
}
