//! Boards with other rules than usual: whatever a source may ask for, the layout
//! keeps it.

use nihilo_fab::{LayoutOptions, drc, layout};
use nihilo_geom::Shape;
use nihilo_ir::{Face, Via};

#[allow(dead_code)]
#[path = "layout/devices.rs"]
mod devices;
#[path = "kicad/referee.rs"]
mod referee;
use devices::*;

/// Lays a board out with these rules and lets nothing pass that is wrong with it.
fn sound(name: &str, rules: &str) {
    let r = recipes().into_iter().find(|r| r.name == name).expect("a board of this name");
    let board = Box::leak(format!("{}\nrules {{ {rules} }}", r.board).into_boxed_str());
    let d = Recipe { board, density: r.density.min(0.35), ..r }.design();
    let l = layout(&d, &LayoutOptions { seed: 1, effort: 2 }).unwrap_or_else(|e| panic!("{name}: {}", e.render(&Default::default())));
    let found = drc(&d, &l);
    assert!(found.0.is_empty(), "{name} with {rules}: {}", found.render(&Default::default()));
}

/// The ring of a small via is narrower than what the drill may wander: copper that
/// keeps `clearance` from the ring can still be too close to the hole.
#[test]
fn copper_keeps_away_from_the_holes_of_small_vias() {
    sound("blinker", "track 0.1mm; clearance 0.1mm; via 0.26mm drill 0.16mm; hole-to-hole 0.45mm");
    sound("two-chips-bench", "clearance 0.1mm; track 0.1mm; via 0.3mm drill 0.2mm");
}

/// Pads with a hole hang on the areas by spokes, also where these are no wider than
/// the narrowest neck of an area.
#[test]
fn supply_tracks_may_be_as_thin_as_others() {
    sound("relay", "track 0.2mm; power-track 0.2mm");
    sound("blinker", "track 0.2mm; power-track 0.15mm");
}

/// Copper keeps `edge` from the edge, and so do the pads of parts nobody placed.
#[test]
fn parts_keep_a_wide_edge_free() {
    sound("loads", "edge 1mm");
}

/// The dots beside pin 1 make way for the larger openings, and other parts for the dots.
#[test]
fn dots_beside_pins_stay_whole_with_a_mask_margin() {
    for margin in ["0.03mm", "0.05mm"] {
        for name in ["thermometer", "strip-8", "alarm"] {
            sound(name, &format!("mask-margin {margin}"));
        }
    }
}

/// The pads of the socket end 0.5 mm and some more inside the edge that it reaches over.
#[test]
fn a_socket_says_that_the_rule_at_the_edge_is_too_wide() {
    for place in ["", "place usb.j edge left at 14mm"] {
        let board = Box::leak(format!("{place}\nrules {{ edge 1.5mm }}").into_boxed_str());
        let d = design_of(&Recipe { board, ..Recipe::default() }.source((40.0, 30.0)));
        let e = layout(&d, &LayoutOptions { seed: 1, effort: 1 }).unwrap_err();
        let text = e.render(&Default::default());
        assert!(e.0[0].code == "F001" && text.contains("usb.j") && text.contains("`edge` in `rules` wants 1.5 mm"), "{text}");
        // And what it proposes helps.
        let edge = e.0[0].help.as_deref().unwrap().split('`').nth(1).unwrap();
        let board = Box::leak(format!("{place}\nrules {{ {edge} }}").into_boxed_str());
        let d = design_of(&Recipe { board, ..Recipe::default() }.source((40.0, 30.0)));
        let l = layout(&d, &LayoutOptions { seed: 1, effort: 2 }).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
        assert!(drc(&d, &l).0.is_empty(), "{}", drc(&d, &l).render(&Default::default()));
    }
}

/// Holes below the tab of a regulator lead its heat into copper on the other side. The net of this one has nothing else there.
#[test]
fn heat_goes_through_the_vias_of_a_tab_into_copper() {
    let source = "use passive\nuse power/ht75xx\nuse connector/header\ndevice X {\n net VIN 12V\n net V3V3 3.3V\n net GND ground\n \
                  j: Header4\n j.P1 -- VIN\n j.P2 -- V3V3\n j.P3 -- GND\n j.P4 -- GND\n ldo: Ht7533\n ldo.VIN -- VIN\n ldo.VOUT -- V3V3\n ldo.GND -- GND\n \
                  VIN -- c1: Cap(1uF) -- GND\n V3V3 -- c2: Cap(1uF) -- GND\n board { size 24mm x 20mm; layers 2 }\n}\n";
    let d = design_of(source);
    let l = layout(&d, &LayoutOptions { seed: 1, effort: 1 }).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    assert!(drc(&d, &l).0.is_empty(), "{}", drc(&d, &l).render(&Default::default()));
    let ldo = d.part_by_path("ldo").unwrap();
    let (vin, face) = (d.net_by_name("VIN").unwrap(), l.placement(ldo).unwrap().face);
    let back = d.board.copper(if face == Face::Top { Face::Bottom } else { Face::Top });
    let tab: Vec<Shape> = d.footprint(ldo).pads.iter().map(|p| nihilo_geom::place::pad(l.placement(ldo).unwrap(), p)).collect();
    let holes: Vec<&Via> = l.vias.iter().filter(|v| v.net == vin && tab.iter().any(|t| t.distance_to((v.x_mm, v.y_mm)) == 0.0)).collect();
    assert!(holes.len() > 2, "{holes:?}");
    let areas = |net| l.pours.iter().filter(move |p| p.layer == back && p.net == net).flat_map(|p| &p.polygons);
    for v in &holes {
        assert!(areas(vin).any(|p| nihilo_geom::contains(std::slice::from_ref(p), (v.x_mm, v.y_mm))), "{v:?}");
    }
    if referee::installed() {
        // KiCad says of a via with copper on one side only that it dangles.
        let scratch = referee::Scratch::new("tab");
        let paths = scratch.dir.join("boards.txt");
        std::fs::write(&paths, format!("{}\n", scratch.export(&d, &l, "tab").display())).unwrap();
        let found = referee::script("check.py", &[&paths]);
        assert!(found[0].as_array().unwrap().iter().all(|x| x[1] != "error" && x[0] != "via_dangling"), "{found:#}");
    }
    // More than what the holes themselves are lined with, and ground has the rest.
    let mm2 = |net| areas(net).map(|p| nihilo_geom::area(std::slice::from_ref(p))).sum::<f64>();
    assert!(mm2(vin) > 25.0 && mm2(d.ground) > 200.0, "{} {}", mm2(vin), mm2(d.ground));
}
