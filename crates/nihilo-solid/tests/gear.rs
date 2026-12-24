//! The parts of a gear fit into each other, while it turns.

mod common;

use common::{Bodies, about_z, compiled, geared, on_ring, output, pin, shared};
use nihilo_ir::gear::GearPart;
use nihilo_ir::solid::Pose;
use nihilo_lang::Compiled;
use nihilo_solid::{Solid, build};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

/// The gear of the guide.
fn guide() -> (Compiled, BTreeMap<String, Solid>) {
    let text = include_str!("../../../docs/LANGUAGE.md");
    let from = text.find("gear Reducer {").unwrap();
    let c = compiled(&text[from..from + text[from..].find("\n```").unwrap()]);
    let solids = c.solids.iter().map(|s| (s.name.clone(), build(s).unwrap_or_else(|e| panic!("{e:#?}")))).collect();
    (c, solids)
}

#[test]
fn nothing_collides_and_what_is_turned_too_far_does() {
    let (c, solids) = guide();
    let g = &c.gears[0];
    let bodies = Bodies::new("gear");
    solids.values().for_each(|s| bodies.put(s));
    // A hair thinner than their seats, so that these do not count.
    bodies.put(&pin("roller", g.roller_mm - 1e-3, g.roller_length_mm));
    bodies.put(&pin("output-pin", g.output_mm - 1e-3, g.output_length_mm));
    let at = |part: GearPart, then: &Pose| {
        let (name, pose) = geared(&c, part, then);
        bodies.at(&name, &pose)
    };
    let [floor, seat] = g.seats_mm();

    let mut pairs = Vec::new();
    for (k, crank) in [0.0, 1.0, 2.3, 4.4].into_iter().enumerate() {
        let housing = at(GearPart::Ring, &Pose::default());
        let cranks = at(GearPart::Crank, &about_z(crank));
        let cap = at(GearPart::Cap, &Pose::at(0.0, 0.0, g.gap_mm + g.thick_mm).then(&about_z(crank)));
        let slow = at(GearPart::Output, &output(g, crank));
        let discs = [0, 1].map(|d| at(GearPart::Disc, &g.disc_pose(d, crank)));
        // A quarter of the rollers and half of the pins, others each time.
        let rollers = (0..g.rollers()).filter(|i| (i + k as u32).is_multiple_of(4));
        let rollers: Vec<Value> = rollers.map(|i| bodies.at("roller", &on_ring(g.rollers(), g.ring_mm, i, 0.0, -floor))).collect();
        let pins = (0..g.outputs).filter(|i| (i + k as u32).is_multiple_of(2));
        let low = g.depth_mm() + seat - g.output_length_mm;
        let behind = -crank / f64::from(g.lobes);
        let pins: Vec<Value> = pins.map(|i| bodies.at("output-pin", &on_ring(g.outputs, g.output_ring_mm, i, behind, low))).collect();
        for d in &discs {
            for other in [&housing, &cranks, &cap, &slow].into_iter().chain(&rollers).chain(&pins) {
                pairs.push(json!([d, other]));
            }
        }
        pairs.extend([json!([discs[0], discs[1]]), json!([cranks, cap]), json!([cranks, housing]), json!([cap, slow])]);
        pairs.extend(pins.iter().map(|p| json!([p, slow])).chain(rollers.iter().map(|r| json!([r, housing]))));
    }
    let apart = pairs.len();
    // Turned by a little more than the play lets it, a disc is in the rollers.
    let free = g.play_mm / (g.offset_mm * f64::from(g.lobes));
    for by in [0.9, 1.3] {
        let far = at(GearPart::Disc, &about_z(by * free).then(&g.disc_pose(0, 1.0)));
        pairs.extend((0..g.rollers()).map(|i| json!([far, bodies.at("roller", &on_ring(g.rollers(), g.ring_mm, i, 0.0, -floor))])));
    }

    let Some(found) = shared(&pairs) else { return };
    for (pair, shared) in pairs.iter().zip(&found).take(apart) {
        assert!(shared.abs() < 1e-6, "{shared} mm3 are shared by {pair}");
    }
    let (within, beyond) = found[apart..].split_at(g.rollers() as usize);
    assert!(within.iter().all(|v| v.abs() < 1e-6), "{within:?}");
    assert!(beyond.iter().any(|v| *v > 1e-4), "{beyond:?}");
}

/// Area of the disc by Holditch-like sum: the flank lies inside of the path of the rollers by a
/// constant, so its area is that of the path less length times distance, plus pi distance squared.
#[test]
fn a_disc_has_the_area_of_the_curve() {
    let (c, solids) = guide();
    let g = &c.gears[0];
    let (r, e, n) = (g.ring_mm / 2.0, g.offset_mm, f64::from(g.rollers()));
    let path = PI * (r * r + n * e * e);
    // Length of the path by the trapezoid rule, which is exact for periodic curves.
    let steps = 200_000;
    let speed = |i: i32| (r * r + n * n * e * e - 2.0 * r * n * e * ((n - 1.0) * TAU * f64::from(i) / f64::from(steps)).cos()).sqrt();
    let length = (0..steps).map(speed).sum::<f64>() * TAU / f64::from(steps);
    let by = g.roller_mm / 2.0 + g.play_mm;
    let lobes = path - length * by + PI * by * by;
    let [bore, outer, width] = g.bearing_mm;
    let circle = |across: f64| PI * across * across / 4.0;
    let holes = f64::from(g.outputs) * circle(g.window_mm()) * g.thick_mm
        + circle(outer) * width
        + circle((bore + 3.0 + outer) / 2.0) * (g.thick_mm - width);
    let want = lobes * g.thick_mm - holes;
    // The arcs are within a thousandth of a millimetre of a flank 250 mm long.
    let disc = &solids["Disc"];
    assert!((disc.volume() / want - 1.0).abs() < 5e-5, "{} instead of {want}", disc.volume());
}

/// The parts of the guide can be made the way it says.
#[test]
fn makers_take_the_gear() {
    let (c, solids) = guide();
    for s in &c.solids {
        let found = nihilo_solid::judge(s, &solids[&s.name]).unwrap();
        assert!(found.0.is_empty(), "{found:#?}");
    }
}
