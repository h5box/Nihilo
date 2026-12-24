//! Placement lists count from other corners, in other units and in another sense of
//! rotation, and some show the solder side from below. The pads tell which it is, so
//! the board that comes back is the same.

mod common;

use common::compare::{compiled, difference, rendered};
use common::devices::{design, source};
use common::factory::{Labels, PLAIN, Style, files};
use common::layout::{Wish, lay_out};
use nihilo_decompile::decompile;
use nihilo_geom::Point;
use nihilo_ir::{CplFrame, Design, Footprint, Layer, Layout, Placement};
use nihilo_lang::Registry;
use std::fmt::Write;

struct Way {
    of: &'static str,
    /// First line, then what stands before and after place, side and angle.
    head: &'static str,
    /// Millimetres in one unit.
    mm: f64,
    /// Where the list has its origin on the board.
    origin: Point,
    /// Shows the solder side as one sees it from below.
    mirrored: bool,
    /// Counts from the drawing of the assembler, else from that of the registry.
    drawing: bool,
    /// Angle on the solder side, from that of the source.
    below: fn(f64) -> f64,
}

const WAYS: [Way; 5] = [
    Way {
        of: "KiCad",
        head: "Ref,Val,Package,PosX,PosY,Rot,Side",
        mm: 1.0,
        origin: (0.0, 0.0),
        mirrored: false,
        drawing: false,
        below: |r| r + 180.0,
    },
    Way {
        of: "Altium",
        head: "Designator,Comment,Footprint,Center-X(mil),Center-Y(mil),Rotation,Layer",
        mm: 0.0254,
        origin: (-50.8, -25.4),
        mirrored: false,
        drawing: true,
        below: |r| r,
    },
    Way {
        of: "nobody says the unit",
        head: "Designator,Comment,Footprint,X,Y,Rotation,Side",
        mm: 25.4,
        origin: (3.0, 4.0),
        mirrored: false,
        drawing: false,
        below: |r| -r,
    },
    Way {
        of: "seen from below",
        head: "Designator,Comment,Footprint,Mid X,Mid Y,Rotation,Layer",
        mm: 1.0,
        origin: (0.0, 0.0),
        mirrored: true,
        drawing: true,
        below: |r| -r,
    },
    Way {
        of: "clockwise",
        head: "Designator,Comment,Footprint,Mid X,Mid Y,Rotation,Layer",
        mm: 1.0,
        origin: (60.0, 50.0),
        mirrored: false,
        drawing: false,
        below: |r| 90.0 - r,
    },
];

fn list(design: &Design, layout: &Layout, way: &Way) -> String {
    let mut out = format!("{}\n", way.head);
    for p in &layout.placements {
        let part = &design.parts[p.part];
        let frame = part.source.cpl.filter(|_| way.drawing).unwrap_or_default();
        let (x, y, _) = p.cpl(&CplFrame { rot_deg: 0.0, ..frame });
        let below = p.layer == Layer::Bottom;
        let x = (x - way.origin.0) * if below && way.mirrored { -1.0 } else { 1.0 };
        let rot = if below { (way.below)(p.rot_deg) } else { p.rot_deg } + frame.rot_deg;
        let value = part.value.map_or_else(|| part.source.mpn.clone(), |v| v.to_string());
        let place = format!("{:.6},{:.6}", x / way.mm, (y - way.origin.1) / way.mm);
        let (rot, side) = (rot.rem_euclid(360.0), if below { "Bottom" } else { "Top" });
        let _ = writeln!(out, "{},\"{value}\",{},{place},{rot:.4},{side}", part.refdes, design.footprint(p.part).name);
    }
    out
}

/// Whether the pads look the same after half or a quarter of a turn.
fn turnable(f: &Footprint) -> bool {
    [90.0, 180.0, 270.0].into_iter().any(|rot_deg| {
        let turned = Placement { part: 0, x_mm: 0.0, y_mm: 0.0, rot_deg, layer: Layer::Top };
        f.pads.iter().all(|p| {
            let at = turned.apply((p.x, p.y));
            f.pads.iter().any(|q| (q.x - at.0).abs() < 0.05 && (q.y - at.1).abs() < 0.05)
        })
    })
}

/// A board on which both sides have a part that can stand in one way only, for
/// nothing else can tell how a list counts.
fn board() -> (Design, Layout) {
    let one = |seed| lay_out(design(&source(seed)), &Wish { seed, odd_angles: true, both_sides: true, pour: false, screws: true });
    let shows = |(d, l): &(Design, Layout)| {
        let on = |side| l.placements.iter().any(|p| p.layer == side && !turnable(d.footprint(p.part)));
        on(Layer::Top) && on(Layer::Bottom)
    };
    (1..).map(one).find(shows).expect("the seeds do not end")
}

#[test]
fn every_way_of_counting() {
    let (old, layout) = board();
    let style = Style { labels: Labels::None, ..PLAIN };
    let mut all = files(&old, &layout, &style);
    all.retain(|(n, _)| !n.ends_with("cpl.csv"));
    for way in WAYS {
        let mut given = all.clone();
        given.push(("board-pos.csv".into(), list(&old, &layout, &way).into_bytes()));
        let found = decompile(&given, &Registry::standard()).unwrap_or_else(|e| panic!("{}: {}", way.of, rendered(&e)));
        let new = compiled(&found);
        let new = new.design.unwrap_or_else(|| panic!("{}: {}", way.of, new.diags.render(&new.sources)));
        assert_eq!(difference(&old, &layout, &new), None, "{}\n{}", way.of, rendered(&found.notes));
        assert!(!found.notes.0.iter().any(|d| d.code == "D014"), "{}\n{}", way.of, rendered(&found.notes));
    }
}

/// Whoever wrote the list writes nothing into the source: a comment there ends with the
/// line, and a cell may have several.
#[test]
fn a_cell_of_several_lines() {
    let (old, layout) = board();
    let mut all = files(&old, &layout, &Style { labels: Labels::None, ..PLAIN });
    all.retain(|(n, _)| !n.ends_with(".csv"));
    let cells = |line: &str| {
        let quoted: Vec<&str> = line.splitn(3, '"').collect();
        if let [name, _, rest] = quoted[..] { format!("{name}\"evil\n}}\ndevice Evil {{\"{rest}") } else { line.into() }
    };
    let list: Vec<String> = list(&old, &layout, &WAYS[0]).lines().map(cells).collect();
    all.push(("board-pos.csv".into(), list.join("\n").into_bytes()));
    let found = decompile(&all, &Registry::standard()).unwrap_or_else(|e| panic!("{}", rendered(&e)));
    let new = compiled(&found);
    assert!(new.design.is_some(), "{}", new.diags.render(&new.sources));
    assert!(new.sources.values().all(|text| text.lines().all(|l| !l.starts_with("device Evil"))));
}
