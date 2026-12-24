//! Boards of others as problems for our placer and router. They are read by KiCad from a
//! directory that is not ours: <https://github.com/PCBench/PCBench>, where each board has
//! an owner and a licence of its own.

use crate::plain::{PlainPart, class_of, design};
use nihilo_geom::place;
use nihilo_ir::*;
use serde_json::Value;
use std::collections::BTreeMap;

pub struct Foreign {
    pub design: Design,
    /// Where the designer put the parts.
    pub placements: Vec<Placement>,
    /// The designer's own tracks: millimetres and vias.
    pub drawn: (f64, usize),
    pub layers: u64,
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

fn pair(v: &Value) -> (f64, f64) {
    (number(&v[0]), number(&v[1]))
}

fn area(v: &Value) -> RectMm {
    RectMm { x0: number(&v[0]), y0: number(&v[1]), x1: number(&v[2]), y1: number(&v[3]) }
}

fn pad(v: &Value) -> Pad {
    let ((x, y), (w, h)) = (pair(&v["at"]), pair(&v["size"]));
    Pad {
        num: v["num"].as_str().unwrap_or("").into(),
        kind: match v["kind"].as_str() {
            Some("npth") => PadKind::Npth,
            Some("tht") => PadKind::Tht,
            _ => PadKind::Smd,
        },
        shape: match v["shape"].as_str() {
            Some("circle") => PadShape::Circle,
            Some("oval") => PadShape::Oval,
            Some("round_rect") => PadShape::RoundRect,
            _ => PadShape::Rect,
        },
        x,
        y,
        w,
        h,
        drill: v["drill"].is_array().then(|| pair(&v["drill"])),
        paste: v["kind"] == "smd",
    }
}

/// Height of a body, of which such a board says nothing.
fn height(class: PartClass) -> f64 {
    match class {
        PartClass::Resistor => 0.6,
        PartClass::Capacitor => 1.0,
        PartClass::Connector | PartClass::Switch => 5.0,
        _ => 1.5,
    }
}

/// Why a board is of no use, or the board. Some are drawn without a ground, some have
/// an outline that is no rectangle.
pub fn foreign(v: &Value) -> Result<Foreign, String> {
    if let Some(why) = v.as_str() {
        return Err(why.into());
    }
    let name = v["name"].as_str().unwrap_or("");
    let outline = area(&v["outline"]);
    let (width_mm, height_mm) = (outline.width(), outline.height());
    // What the corners of a rounded rectangle lack.
    let lacks = (1.0 - number(&v["filled"])).max(0.0) * width_mm * height_mm;
    let corner_mm = (lacks / (4.0 - std::f64::consts::PI)).sqrt();
    if corner_mm > 0.25 * width_mm.min(height_mm) {
        return Err("its outline is no rectangle".into());
    }
    let mut parts: Vec<(PlainPart, Placement)> = Vec::new();
    let all = v["parts"].as_array().ok_or("it has no parts")?;
    let mut names: BTreeMap<String, usize> = BTreeMap::new();
    for p in all {
        let pads: Vec<Pad> = p["pads"].as_array().unwrap().iter().map(pad).collect();
        if pads.is_empty() {
            continue;
        }
        // Several holes or logos are often called the same.
        let mut refdes: String = p["ref"].as_str().unwrap_or("").chars().filter(char::is_ascii_alphanumeric).collect();
        let count = names.entry(refdes.clone()).or_default();
        *count += 1;
        if *count > 1 || refdes.is_empty() {
            refdes = format!("{refdes}x{count}");
        }
        let nets = p["pads"].as_array().unwrap().iter().filter(|x| x["kind"] != "npth");
        let nets = nets.map(|x| (x["num"].as_str().unwrap_or("").to_string(), x["net"].as_str().unwrap_or("").to_string()));
        let nets: BTreeMap<String, String> = nets.collect();
        let class = class_of(&refdes);
        let courtyard = area(&p["yard"]);
        let body = RectMm { x0: courtyard.x0 + 0.25, y0: courtyard.y0 + 0.25, x1: courtyard.x1 - 0.25, y1: courtyard.y1 - 0.25 };
        let footprint = Footprint {
            name: p["footprint"].as_str().unwrap_or("").into(),
            pads,
            courtyard,
            body: Some(Body {
                size_mm: (body.width().max(0.1), body.height().max(0.1), height(class)),
                offset_mm: ((body.x0 + body.x1) / 2.0, (body.y0 + body.y1) / 2.0, 0.0),
                leads_mm: 0.0,
                ..Body::default()
            }),
            ..Footprint::default()
        };
        let (x, y) = pair(&p["at"]);
        let below = p["below"] == true;
        let placement = Placement {
            part: parts.len(),
            x_mm: x - outline.x0,
            y_mm: y - outline.y0,
            rot_deg: number(&p["turn"]),
            layer: if below { Layer::Bottom } else { Layer::Top },
        };
        let hints = if below { vec![PlacementHint::Bottom] } else { Vec::new() };
        parts.push((PlainPart { refdes, footprint, class, nets, hints }, placement));
    }
    let track_mm = number(&v["track"]).clamp(0.15, 0.25);
    let rules = DesignRules {
        track_mm,
        power_track_mm: track_mm.max(0.3),
        clearance_mm: number(&v["clearance"]).clamp(0.15, 0.2),
        edge_mm: 0.3,
        ..DesignRules::default()
    };
    let board = BoardSpec { width_mm, height_mm, corner_mm, rules, ..BoardSpec::default() };
    wish(&board, &mut parts);
    let (parts, placements): (Vec<PlainPart>, Vec<Placement>) = parts.into_iter().unzip();
    let design = design(name, board, parts).ok_or("it has no ground")?;
    let drawn = (number(&v["track_mm"]), v["vias"].as_u64().unwrap_or(0) as usize);
    Ok(Foreign { design, placements, drawn, layers: v["layers"].as_u64().unwrap_or(0) })
}

/// What the source of such a board would say. The mechanics are given: holes, connectors,
/// switches and what reaches over the edge stay where they are. And capacitors belong to the pins that the designer
/// put them beside.
fn wish(board: &BoardSpec, parts: &mut [(PlainPart, Placement)]) {
    let fixed = |p: &PlainPart| {
        matches!(p.class, PartClass::Connector | PartClass::Switch) || p.footprint.pads.iter().all(|x| x.kind == PadKind::Npth)
    };
    let inside = place::outline(board, 0.0);
    let over = |p: &PlainPart, at: &Placement| {
        let b = place::rect(at, &p.footprint.courtyard).bounds();
        [b.min, b.max].iter().any(|q| inside.distance_to(*q) > 0.3)
    };
    for (p, at) in parts.iter_mut().filter(|(p, at)| fixed(p) || over(p, at)) {
        p.hints.push(PlacementHint::At { x_mm: at.x_mm, y_mm: at.y_mm, rot_deg: at.rot_deg });
        reach_out(board, p, at);
    }
    /// A capacitor farther from every pin than this buffers the whole board.
    const BESIDE_MM: f64 = 5.0;
    let caps: Vec<usize> = (0..parts.len()).filter(|i| parts[*i].0.class == PartClass::Capacitor).collect();
    for c in caps {
        let mut best: Option<(f64, usize, usize)> = None;
        for (i, (p, at)) in parts.iter().enumerate().filter(|(_, (p, _))| p.class == PartClass::Logic && p.nets.len() > 2) {
            for (_, own, _) in parts[c].1.pads(&parts[c].0.footprint).filter(|(x, ..)| !is_ground(&parts[c].0, x)) {
                let net = |p: &PlainPart, x: &Pad| p.nets.get(&x.num).cloned().filter(|n| !n.is_empty());
                let own_net = parts[c].1.pads(&parts[c].0.footprint).find(|(_, q, _)| *q == own).and_then(|(x, ..)| net(&parts[c].0, x));
                for (x, there, _) in at.pads(&p.footprint).filter(|(x, ..)| own_net.is_some() && net(p, x) == own_net) {
                    let far = (own.0 - there.0).hypot(own.1 - there.1);
                    let pin = p.nets.keys().position(|k| *k == x.num).unwrap();
                    if far < BESIDE_MM && best.is_none_or(|b| far < b.0) {
                        best = Some((far, i, pin));
                    }
                }
            }
        }
        if let Some((far, part, pin)) = best {
            parts[c].0.hints.push(PlacementHint::Near { part, pin: Some(pin), within_mm: (far + 1.0).max(3.0) });
        }
    }
}

fn is_ground(p: &PlainPart, pad: &Pad) -> bool {
    p.nets.get(&pad.num).is_some_and(|n| n.to_uppercase().contains("GND"))
}

/// A connector that hangs over an edge of its board does so on purpose.
fn reach_out(board: &BoardSpec, p: &mut PlainPart, at: &Placement) {
    if at.rot_deg % 90.0 != 0.0 {
        return;
    }
    let b = place::rect(at, &p.footprint.courtyard).bounds();
    let over = [
        (Side::Left, -b.min.0, at.x_mm),
        (Side::Right, b.max.0 - board.width_mm, board.width_mm - at.x_mm),
        (Side::Bottom, -b.min.1, at.y_mm),
        (Side::Top, b.max.1 - board.height_mm, board.height_mm - at.y_mm),
    ];
    let Some((side, by, offset_mm)) = over.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)) else { return };
    if by <= 0.0 {
        return;
    }
    // The side of the footprint that lies there.
    let angle = |s: Side| match s {
        Side::Right => 0.0,
        Side::Top => 90.0,
        Side::Left => 180.0,
        Side::Bottom => 270.0,
    };
    let faces = |s: &Side| {
        let s = match (s, at.layer) {
            (Side::Left, Layer::Bottom) => Side::Right,
            (Side::Right, Layer::Bottom) => Side::Left,
            (s, _) => *s,
        };
        (angle(s) + at.rot_deg - angle(side)).rem_euclid(360.0) == 0.0
    };
    let faces = [Side::Left, Side::Right, Side::Top, Side::Bottom].into_iter().find(faces).expect("one of four");
    p.footprint.edge = Some(EdgeMount { faces, offset_mm });
    let along = if matches!(side, Side::Left | Side::Right) { at.y_mm } else { at.x_mm };
    p.hints.retain(|h| !matches!(h, PlacementHint::At { .. }));
    p.hints.push(PlacementHint::Edge { side, at_mm: Some(along) });
}
