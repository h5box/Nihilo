//! The drive of `gear/cycloid-mj5208` with everything bought in its place.

mod common;

use common::{Bodies, about_z, bearing, compiled, geared, on_ring, output, pin, shared};
use nihilo_ir::gear::GearPart;
use nihilo_ir::solid::{Form, Pose, SolidSpec};
use nihilo_solid::{build, judge, strength};
use serde_json::{Value, json};
use std::f64::consts::PI;

#[test]
fn it_can_be_put_together() {
    let c = compiled("use gear/cycloid-mj5208");
    let drive = common::assembled(&c);
    assert_eq!(drive.name, "Drive");
    let count = |name: &str| drive.bought.iter().find(|x| x.0.starts_with(name)).map_or(0, |x| x.1);
    let want = [("bearing 61811", 2), ("bearing 61805", 2), ("bearing 61800", 1), ("dowel pin 8", 16), ("dowel pin 6", 8)];
    assert_eq!(want.map(|(name, _)| count(name)), want.map(|x| x.1));
    assert_eq!(["M3 x 6 ", "M3 x 10 ", "M3 x 16 ", "M3 x 35 "].map(|s| count(&format!("screw {s}"))), [4, 4, 8, 3]);
    assert_eq!(drive.made.iter().find(|x| x.0 == "Disc").unwrap().1, 2);
    // Its own parts weigh 0.934 kg by their volumes, the motor 0.193; what turns stands on the axis.
    let m = drive.mass.unwrap();
    assert!((1.55..1.65).contains(&m.kg), "{}", m.kg);
    assert!(m.centre_mm[0].abs() < 0.1 && m.centre_mm[1].abs() < 0.1, "{:?}", m.centre_mm);
}

#[test]
fn everything_fits_and_can_be_made() {
    let c = compiled("use gear/cycloid-mj5208");
    let g = &c.gears[0];
    let bodies = Bodies::new("drive");
    std::thread::scope(|s| {
        for spec in &c.solids {
            let bodies = &bodies;
            s.spawn(move || {
                let solid = build(spec).unwrap_or_else(|e| panic!("{e:#?}"));
                let found = judge(spec, &solid).unwrap();
                assert!(found.0.is_empty(), "{found:#?}");
                let (holds, weak) = strength(spec, &solid).unwrap();
                assert!(holds.len() == spec.loads.len() && weak.0.is_empty(), "{weak:#?}");
                bodies.put(&solid);
            });
        }
    });
    let screw = |name: &str, length: f64| {
        // Cylinder head of ISO 4762: 5.5 mm wide and 3 mm high for M3. It hangs from its head, upside down.
        let form = |across: f64, height: f64| Form::Cylinder { radius: across / 2.0, height };
        let low = Pose::at(0.0, 0.0, -length);
        build(&SolidSpec::new(name, "").add("thread", form(3.0, length), &[low]).add("head", form(5.5, 3.0), &[Pose::default()])).unwrap()
    };
    let gear_bearing = g.bearing_mm;
    for s in [
        // Without the threads that the screws go into.
        pin("motor", 63.0, 25.0 - 4.0),
        pin("rotor", 6.0, 4.0),
        // Its shaft with the magnet, through the plate.
        pin("magnet", 6.0, 4.5),
        bearing("front", [55.0, 72.0, 9.0]),
        bearing("cam", gear_bearing),
        bearing("end", [10.0, 19.0, 5.0]),
        screw("long", 35.0),
        screw("short", 16.0),
        pin("roller", g.roller_mm - 1e-3, g.roller_length_mm),
        pin("output-pin", g.output_mm - 1e-3, g.output_length_mm),
    ] {
        bodies.put(&s);
    }

    let (_, housing) = geared(&c, GearPart::Ring, &Pose::default());
    let back = housing.at_mm[2];
    let rim = g.depth_mm();
    let [floor, seat] = g.seats_mm();
    let mut pairs = Vec::new();
    for crank in [0.4, 3.9] {
        let at = |part: GearPart, then: &Pose| {
            let (name, pose) = geared(&c, part, then);
            bodies.at(&name, &pose)
        };
        // The output stands half a millimetre off the rim, on its shoulder.
        let up = Pose::at(0.0, 0.0, 0.5);
        let on_crank = |disc: u32| {
            let side = if disc == 0 { g.offset_mm } else { -g.offset_mm };
            Pose::at(side, 0.0, g.disc_at_mm(disc) + g.thick_mm - gear_bearing[2]).then(&about_z(crank))
        };
        let slow = -crank / f64::from(g.lobes);
        let mut all: Vec<Value> = vec![
            bodies.at("Housing", &housing),
            bodies.at("BackPlate", &Pose::at(0.0, 0.0, back - 5.0)),
            bodies.at("Cover", &Pose::at(0.0, 0.0, rim)),
            bodies.at("motor", &Pose::at(0.0, 0.0, back)),
            bodies.at("magnet", &Pose::at(0.0, 0.0, back - 4.5)),
            bodies.at("rotor", &Pose::at(0.0, 0.0, back + 25.0 - 4.0)),
            at(GearPart::Crank, &about_z(crank)),
            at(GearPart::Cap, &Pose::at(0.0, 0.0, g.gap_mm + g.thick_mm).then(&about_z(crank))),
            at(GearPart::Disc, &g.disc_pose(0, crank)),
            at(GearPart::Disc, &g.disc_pose(1, crank)),
            at(GearPart::Output, &output(g, crank).then(&up)),
            bodies.at("cam", &on_crank(0)),
            bodies.at("cam", &on_crank(1)),
            bodies.at("front", &Pose::at(0.0, 0.0, rim + 11.5)),
            bodies.at("front", &Pose::at(0.0, 0.0, rim + 20.5)),
            bodies.at("end", &Pose::at(0.0, 0.0, rim + 0.5 + 2.5)),
            bodies.at("short", &on_ring(8, 99.0, 1, PI / 16.0, rim + 32.5 - 21.0)),
            bodies.at("roller", &on_ring(g.rollers(), g.ring_mm, 1, 0.0, -floor)),
            bodies.at("output-pin", &on_ring(g.outputs, g.output_ring_mm, 2, slow, rim + 0.5 + seat - g.output_length_mm)),
        ];
        all.extend((0..3).map(|i| bodies.at("long", &on_ring(3, 16.5, i, PI / 3.0 + crank, rim - g.gap_mm))));
        for (i, a) in all.iter().enumerate() {
            pairs.extend(all[..i].iter().map(|b| json!([a, b])));
        }
    }
    // Screwed on a tenth of a millimetre too deep the cover would be in the housing.
    pairs.push(json!([bodies.at("Housing", &housing), bodies.at("Cover", &Pose::at(0.0, 0.0, rim - 0.1))]));
    let Some(mut found) = shared(&pairs) else { return };
    assert!(found.pop().unwrap() > 100.0);
    let wrong: Vec<_> = pairs
        .iter()
        .zip(&found)
        .filter(|(_, v)| v.abs() > 1e-6)
        .map(|(p, v)| format!("{v:.4} mm3 in {} and {}", p[0][0], p[1][0]))
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
