//! The links of `link/arm-mj5208` between two drives of `gear/cycloid-mj5208`.

mod common;

use common::{Bodies, about_z, compiled, geared, on_ring, output, shared};
use nihilo_ir::gear::GearPart;
use nihilo_ir::solid::{Form, Pose, SolidSpec};
use nihilo_solid::{build, judge, strength};
use serde_json::json;
use std::f64::consts::PI;

/// From axis to axis.
const UPPER_MM: f64 = 150.0;

#[test]
fn an_arm_turns_between_its_drives() {
    let c = compiled("use gear/cycloid-mj5208\nuse link/arm-mj5208");
    let g = &c.gears[0];
    let bodies = Bodies::new("links");
    for spec in &c.solids {
        let solid = build(spec).unwrap_or_else(|e| panic!("{e:#?}"));
        if ["UpperArm", "Forearm"].contains(&spec.name.as_str()) {
            let found = judge(spec, &solid).unwrap();
            assert!(found.0.is_empty(), "{found:#?}");
            let (holds, weak) = strength(spec, &solid).unwrap();
            assert!(holds.len() == spec.loads.len() && weak.0.is_empty(), "{weak:#?}");
        }
        bodies.put(&solid);
    }
    // Cylinder heads of ISO 4762: 7 mm wide and 4 mm high for M4. They hang from their heads. What goes into aluminium is
    // drawn as wide as the hole for the tap, what goes into an insert not at all.
    for (name, across, length) in [("m4x12", 3.2, 12.0), ("m4x20", 3.2, 20.0), ("m4x8", 4.0, 8.0)] {
        let form = |across: f64, height: f64| Form::Cylinder { radius: across / 2.0, height };
        let low = Pose::at(0.0, 0.0, -length);
        let screw = SolidSpec::new(name, "").add("thread", form(across, length), &[low]).add("head", form(7.0, 4.0), &[Pose::default()]);
        bodies.put(&build(&screw).unwrap());
    }

    let rim = g.depth_mm();
    let up = Pose::at(0.0, 0.0, 0.5);
    // The inner ring of the front bearing, on which a link stands, and the face of the cover.
    let (ring, face) = (rim + 29.5, rim + 32.5);
    // As it stands in the axes of a drive whose output is at rest: a link is turned with the holes in the neck.
    let (_, still) = geared(&c, GearPart::Output, &output(g, 0.0).then(&up));
    let neck = still.direction([1.0, 0.0, 0.0]);
    let holes = neck[1].atan2(neck[0]);
    let upper = about_z(holes).then(&Pose::at(0.0, 0.0, ring));
    let elbow = Pose::at(UPPER_MM, 0.0, ring + 4.0 - face).then(&about_z(holes));
    let mut pairs = Vec::new();
    for bend in [0.0, 70.0, 150.0, 180.0, 300.0] {
        // The crank of the elbow, and everything on its output, in the axes of the shoulder.
        let crank = -f64::to_radians(bend) * f64::from(g.lobes);
        let turned = |p: Pose| p.then(&elbow);
        let fore = about_z(holes + f64::to_radians(bend)).then(&Pose::at(0.0, 0.0, ring));
        let (housing, base) = geared(&c, GearPart::Ring, &Pose::default());
        let cover = Pose::at(0.0, 0.0, rim);
        let mut all = vec![
            bodies.at(&housing, &base),
            bodies.at("Cover", &cover),
            bodies.at("Output", &still),
            bodies.at("UpperArm", &upper),
            bodies.at(&housing, &turned(base)),
            bodies.at("Cover", &turned(cover)),
            bodies.at("Output", &turned(geared(&c, GearPart::Output, &output(g, crank).then(&up)).1)),
            bodies.at("Forearm", &turned(fore)),
        ];
        let sunk = |thick: f64| ring + thick - 4.4;
        for i in 0..6 {
            all.push(bodies.at("m4x12", &on_ring(6, 40.0, i, holes, sunk(10.0))));
            all.push(bodies.at("m4x20", &turned(on_ring(6, 40.0, i, holes + f64::to_radians(bend), sunk(15.0)))));
        }
        for i in 0..8 {
            all.push(bodies.at("m4x8", &turned(on_ring(8, 92.0, i, 3.0 * PI / 16.0, face + 6.0 - 4.4))));
        }
        for (i, a) in all.iter().enumerate() {
            pairs.extend(all[..i].iter().map(|b| json!([a, b])));
        }
    }
    // A forearm 1.1 mm lower would rub on the upper arm.
    let low = Pose::at(0.0, 0.0, ring - 1.1).then(&elbow);
    pairs.push(json!([bodies.at("UpperArm", &upper), bodies.at("Forearm", &low)]));
    let Some(mut found) = shared(&pairs) else { return };
    assert!(found.pop().unwrap() > 1.0);
    let wrong: Vec<_> = pairs
        .iter()
        .zip(&found)
        .filter(|(_, v)| v.abs() > 1e-6)
        .map(|(p, v)| format!("{v:.4} mm3 in {} and {}", p[0][0], p[1][0]))
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
