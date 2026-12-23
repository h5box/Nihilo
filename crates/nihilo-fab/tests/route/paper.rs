//! Layouts on paper: as numbers for KiCad and for whoever draws them.

use nihilo_geom::{Shape, place};
use nihilo_ir::*;
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;

/// Everything on the board in board coordinates.
pub fn numbers(d: &Design, l: &Layout) -> Value {
    let ring = |s: Shape| s.polygon(0.005);
    let part = |p: &Placement| {
        let fp = d.footprint(p.part);
        let pads: Vec<Value> = p
            .pads(fp)
            .map(|(pad, at, rot)| {
                json!({
                    "num": pad.num, "kind": pad.kind, "shape": pad.shape, "at": at, "size": (pad.w, pad.h), "rot": rot,
                    "drill": pad.drill, "layer": p.layer, "net": d.pad_net(p.part, pad),
                })
            })
            .collect();
        let keepouts: Vec<Value> = fp
            .keepouts
            .iter()
            .map(|k| json!({ "ring": ring(place::rect(p, &k.area)), "layer": p.layer, "tracks": k.tracks, "vias": k.vias, "pour": k.pour }))
            .collect();
        let body = d.body(p.part);
        let (x, y, z) = body.offset_mm;
        let body = Shape::rect(p.apply((x, y)), (body.size_mm.0, body.size_mm.1), p.rot_deg, 0.0);
        json!({
            "name": d.parts[p.part].refdes, "path": d.parts[p.part].path, "at": (p.x_mm, p.y_mm), "layer": p.layer, "pads": pads,
            "keepouts": keepouts, "body": ring(body), "raised": z > 0.5,
        })
    };
    let screw = |h: &BoardHole| {
        let at = (h.x_mm, h.y_mm);
        json!({ "at": at, "drill": h.drill_mm, "ring": ring(Shape::disc(at, h.keepout_mm)) })
    };
    let b = &d.board;
    json!({
        "width": b.width_mm, "height": b.height_mm, "corner": b.corner_mm, "rules": b.rules,
        "nets": d.nets.iter().map(|n| &n.name).collect::<Vec<_>>(),
        "kinds": d.nets.iter().map(|n| n.kind).collect::<Vec<_>>(),
        "parts": l.placements.iter().map(part).collect::<Vec<_>>(),
        "screws": b.holes.iter().map(screw).collect::<Vec<_>>(),
        "tracks": l.tracks, "vias": l.vias, "pours": l.pours, "unrouted": l.unrouted,
    })
}

/// Findings as pairs of kind and description, by name of the board.
pub type Findings = Vec<(String, Vec<(String, String)>)>;

/// What KiCad finds on the boards in a directory; `None` where KiCad is not
/// installed.
pub fn kicad(dir: &Path) -> Option<Findings> {
    let python = "/usr/bin/python3";
    let there = Command::new(python).args(["-c", "import pcbnew"]).output().is_ok_and(|o| o.status.success());
    if !there {
        eprintln!("KiCad is not installed, its rule check is left out");
        return None;
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/route/kicad.py");
    // KiCad 7 itself crashes now and then; that says nothing about the boards.
    let run = || Command::new(python).arg(&script).arg(dir).output().expect("python runs");
    let o = (0..4).map(|_| run()).find(|o| o.status.code().is_some()).expect("KiCad does not crash every time");
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(o.status.success(), "{text}\n{}", String::from_utf8_lossy(&o.stderr));
    let line = |l: &str| {
        let v: Value = serde_json::from_str(l).expect("a line of JSON");
        let found: Vec<(String, String)> = serde_json::from_value(v["found"].clone()).expect("pairs");
        (v["name"].as_str().expect("a name").to_string(), found)
    };
    Some(text.lines().filter(|l| l.starts_with('{')).map(line).collect())
}
