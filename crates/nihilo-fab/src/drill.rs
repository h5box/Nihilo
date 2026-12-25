//! Drill files after the XNC format, revision 2021.11: Excellon with fewer ways
//! to say a thing. Only slots are written as the reference factory shows them in
//! its own guide, with `G85`, and not routed.

use crate::gerber::text;
use nihilo_geom::Point;
use nihilo_geom::copper::{Origin, holes};
use nihilo_ir::*;
use std::collections::BTreeMap;
use std::fmt::Write;

/// The plated or the unplated holes of a board.
pub fn drill_file(d: &Design, l: &Layout, plated: bool) -> String {
    // What a tool is for, its diameter in micrometres, and the slots it mills or
    // the holes it drills, which begin and end at the same point. Vias and leads
    // never share a tool: the factory gives them different allowances.
    let mut tools: BTreeMap<(&str, u64), Vec<(Point, Point)>> = BTreeMap::new();
    for hole in holes(d, l).into_iter().filter(|h| h.plated == plated) {
        let round = |mm: f64| (mm, mm);
        let (purpose, centre, size, rot_deg) = match hole.origin {
            Origin::Pad(part, i) => {
                let (Some(p), pad) = (l.placement(part), &d.footprint(part).pads[i]) else { continue };
                let purpose = match pad.kind {
                    PadKind::Via => "ViaDrill",
                    PadKind::Tht => "ComponentDrill",
                    PadKind::Smd | PadKind::Npth => "MechanicalDrill",
                };
                (purpose, p.apply((pad.x, pad.y)), pad.drill.unwrap_or_default(), p.rot_deg)
            }
            Origin::Via(i) => ("ViaDrill", (l.vias[i].x_mm, l.vias[i].y_mm), round(l.vias[i].drill_mm), 0.0),
            Origin::Screw(i) => ("MechanicalDrill", (d.board.holes[i].x_mm, d.board.holes[i].y_mm), round(d.board.holes[i].drill_mm), 0.0),
            // Cut-outs are milled with the outline.
            Origin::Track(_) | Origin::Spot(_) | Origin::Cutout(_) | Origin::Beyond(_) | Origin::Window(..) => continue,
        };
        let width_um = (size.0.min(size.1) * 1e3).round() as u64;
        tools.entry((purpose, width_um)).or_default().push(ends(centre, size, rot_deg));
    }

    let mut out = String::from("M48\n");
    let kind = if plated { ("Plated", "PTH") } else { ("NonPlated", "NPTH") };
    let kind = format!("{},1,{},{}", kind.0, d.board.layers, kind.1);
    let _ = writeln!(out, "; {} {}", text(&d.name), text(&d.version));
    let _ = writeln!(out, "; #@! TF.GenerationSoftware,Nihilo,nihilo-fab,{}", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(out, "; #@! TF.SameCoordinates\n; #@! TF.FileFunction,{kind}\nMETRIC");
    let mut last = "";
    for (n, (purpose, um)) in tools.keys().enumerate() {
        if last != *purpose {
            let _ = writeln!(out, "; #@! TA.AperFunction,{purpose}");
            last = purpose;
        }
        let _ = writeln!(out, "T{:02}C{:.3}", n + 1, *um as f64 / 1e3);
    }
    out.push_str("%\nG05\n");
    for (n, hits) in tools.values().enumerate() {
        let _ = writeln!(out, "T{:02}", n + 1);
        for (from, to) in hits {
            let _ = write!(out, "{}", at(*from));
            if from != to {
                let _ = write!(out, "G85{}", at(*to));
            }
            out.push('\n');
        }
    }
    out.push_str("M30\n");
    out
}

fn at(p: Point) -> String {
    // Adding 0 turns -0 into 0.
    let round = |v: f64| (v * 1e4).round() / 1e4 + 0.0;
    format!("X{:.4}Y{:.4}", round(p.0), round(p.1))
}

/// Centres of the round ends of a slot.
fn ends(centre: Point, (w, h): (f64, f64), rot_deg: f64) -> (Point, Point) {
    let (s, c) = sin_cos_deg(rot_deg);
    let half = (w - h) / 2.0;
    // Along the width when that is the longer side, else along the height.
    let (x, y) = if half > 0.0 { (half * c, half * s) } else { (half * s, -half * c) };
    ((centre.0 - x, centre.1 - y), (centre.0 + x, centre.1 + y))
}
