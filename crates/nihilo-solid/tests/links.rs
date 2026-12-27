//! The links of `link/arm-mj5208` between two drives of `gear/cycloid-mj5208`.

mod common;

use common::{Bodies, about_z, compiled, geared, on_ring, output, shared};
use nihilo_ir::gear::GearPart;
use nihilo_ir::solid::{Form, Pose, SolidSpec};
use nihilo_solid::{build, judge, strength};
use serde_json::json;
use std::f64::consts::PI;

/// From axis to axis, and from the last axis but one to the flange.
const UPPER_MM: f64 = 120.0;
const FORE_MM: f64 = 120.0;
const NOD_MM: f64 = 59.5;
/// Of the servo, along its shaft: the side with the four holes above the gears, the other side, the outer faces of the
/// two discs.
const GEARS_MM: f64 = 6.4;
const BACK_MM: f64 = -25.6;
const DISCS_MM: [f64; 2] = [-27.65, 9.6];

fn block(name: &str, blocks: &[([f64; 3], [f64; 3])], discs: &[(f64, f64, f64)]) -> SolidSpec {
    let mut s = SolidSpec::new(name, "");
    for (i, (a, b)) in blocks.iter().enumerate() {
        s = s.add(&format!("block{i}"), Form::Box { low: *a, high: *b }, &[Pose::default()]);
    }
    for (i, (across, low, high)) in discs.iter().enumerate() {
        s = s.add(&format!("disc{i}"), Form::Cylinder { radius: across / 2.0, height: high - low }, &[Pose::at(0.0, 0.0, *low)]);
    }
    s
}

/// The servo with its shaft on z, the gears up and its case along x, as the maker's drawing and model have it. A hair is
/// taken off where something rests on it. How long the plugs are is an estimate.
fn servo(name: &str, second_disc: bool) -> SolidSpec {
    let hair = 1e-3;
    let blocks = [
        ([-10.11, -12.36, -24.1], [35.11, 12.36, 4.9]),
        ([6.23, -11.8, BACK_MM + hair], [34.3, 11.8, GEARS_MM - hair]),
        ([9.57, -6.72, 0.0], [33.67, 6.72, 7.5]),
        ([19.77, -8.74, -27.5], [29.2, 8.74, 0.0]),
        ([11.45, -10.0, -29.5], [16.45, 10.0, -20.5]),
    ];
    let mut discs = vec![(9.0, 0.0, 7.5), (19.2, 7.1, DISCS_MM[1] - hair)];
    if second_disc {
        discs.extend([(9.0, -26.0, 0.0), (19.2, DISCS_MM[0] + hair, -25.45), (5.5, -28.2, 0.0)]);
    }
    block(name, &blocks, &discs)
}

/// The machine in its README has the masses of the assemblies, and stands as they do.
fn what_the_package_tells_a_machine(all: &[nihilo_solid::Assembled]) {
    let guide = include_str!("../../../registry/link/arm-mj5208/README.md");
    let text = guide.split("```\n").nth(1).unwrap();
    let dir = std::env::temp_dir().join(format!("nihilo-arm-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("nihilo.toml"), "[machine]\nname = \"arm\"\n").unwrap();
    let nihilo_lang::Found::Machine(mut project) = nihilo_lang::Found::load(&dir).unwrap() else { panic!("no machine") };
    std::fs::remove_dir_all(&dir).unwrap();
    project.overlay.insert(project.manifest.hardware.clone(), text.into());
    let c = nihilo_lang::compile_machine(&project);
    assert!(c.diags.0.is_empty(), "{:#?}", c.diags.0);
    let machine = c.machine.unwrap();
    let mut compared = 0;
    for link in &machine.links {
        let line = text.lines().find(|l| l.trim_start().starts_with(&format!("link {} ", link.name))).unwrap();
        let name = line.rsplit("// ").next().unwrap();
        let Some(m) = all.iter().find(|a| a.name == name).map(|a| a.mass.as_ref().unwrap()) else { continue };
        // As the guide rounds them.
        assert!((link.mass_kg - m.kg).abs() < 6e-4, "{name}: {} kg", m.kg);
        assert!((0..3).all(|k| (link.centre_mm[k] - m.centre_mm[k]).abs() < 0.06), "{name}: {:?}", m.centre_mm);
        let most = m.inertia.iter().fold(0.0_f64, |a, b| a.max(b.abs()));
        assert!((0..6).all(|k| (link.inertia[k] - m.inertia[k]).abs() < 0.006 * most), "{name}: {:?}", m.inertia);
        compared += 1;
    }
    assert_eq!(compared, 6);
}

#[test]
fn an_arm_can_be_put_together() {
    let mut all = common::all_assembled(&compiled("use link/arm-mj5208"));
    what_the_package_tells_a_machine(&all);
    let arm = all.pop().unwrap();
    assert_eq!(arm.name, "Arm");
    let count = |name: &str| arm.bought.iter().filter(|x| x.0.starts_with(name)).map(|x| x.1).sum::<usize>();
    assert_eq!([count("motor"), count("servo"), count("bearing 61811")], [3, 3, 6]);
}

/// Somebody puts the board of `examples/joint24` behind the drive, and its plugs in.
#[test]
fn the_board_and_its_plugs_have_room() {
    // Of that source: a circle of 76 mm, M3 on a circle of 68 mm, power at the top, the two plugs of the bus side by side below.
    let source = include_str!("../../../examples/joint24/hw/main.nhl");
    let places = ["place power edge top", "place in at 24mm 8mm\n", "place out at 52mm 8mm\n"];
    for line in ["circle 76mm", "screws \"M3\" circle 68mm count 4 from 45deg"].into_iter().chain(places) {
        assert!(source.contains(line), "the board is not the one of this test any more: {line}");
    }
    let c = compiled("use gear/cycloid-mj5208\nuse link/arm-mj5208");
    let bodies = Bodies::new("board");
    for spec in c.solids.iter().filter(|s| ["Foot", "Stand", "BackPlate"].contains(&s.name.as_str())) {
        bodies.put(&build(spec).unwrap());
    }
    // In the axes of the board: the middle at 0, z up from the side that looks at the motor, power along y. An XT30 is 11.5 mm x
    // 6.5 mm with the hand's room that its package gives it, and comes in straight. The housing of a GH looks out by 3.1 mm of its
    // header, measured in the maker's drawing (eGH.pdf, page 2, 4.05 mm are the header), and 3 mm are for wires to bend.
    let mut board = block(
        "board",
        &[
            ([-5.75, 30.0, 1.6 + 2.5 - 3.25], [5.75, 90.0, 1.6 + 2.5 + 3.25]),
            ([-18.2, -38.6, 1.6], [-9.8, -25.5, 6.1]),
            ([9.8, -38.6, 1.6], [18.2, -25.5, 6.1]),
        ],
        &[(76.0, 0.0, 1.6)],
    );
    let screws: Vec<Pose> = (0..4).map(|i| on_ring(4, 68.0, i, PI / 4.0, -8.0)).collect();
    // On spacers of 3 mm, and as thick as the hole for the tap.
    board = board.add("screws", Form::Cylinder { radius: 1.24, height: 9.0 }, &screws);
    bodies.put(&build(&board).unwrap());
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let plate = [0.0, 0.0, 34.0];
    // Upside down below the plate of the base, and upright behind the stand.
    let in_foot = Pose { at_mm: [0.0, 0.0, 34.0 - 3.0], quat: [0.0, 0.0, 1.0, 0.0] };
    let behind = Pose { at_mm: [-44.0 - 3.0, 0.0, 74.0], quat: [half, 0.0, -half, 0.0] };
    let turned = about_z(-PI / 2.0).then(&behind);
    let upright = Pose { at_mm: [-44.0, 0.0, 74.0], quat: [half, 0.0, half, 0.0] };
    let pairs = [
        json!([bodies.at("board", &in_foot), bodies.at("Foot", &Pose::default())]),
        json!([bodies.at("board", &in_foot), bodies.at("BackPlate", &Pose { at_mm: plate, ..Pose::default() })]),
        json!([bodies.at("board", &turned), bodies.at("Stand", &Pose::default())]),
        json!([bodies.at("board", &turned), bodies.at("BackPlate", &upright)]),
        // It does reach the plate: a tenth of a turn, and its screws are in the metal.
        json!([bodies.at("board", &about_z(0.2).then(&in_foot)), bodies.at("BackPlate", &Pose { at_mm: plate, ..Pose::default() })]),
    ];
    let Some(found) = shared(&pairs) else { return };
    assert!(found[..4].iter().all(|v| v.abs() < 1e-6) && found[4] > 10.0, "{found:?}");
}

#[test]
fn an_arm_moves_without_touching_itself() {
    let c = compiled("use gear/cycloid-mj5208\nuse link/arm-mj5208");
    let g = &c.gears[0];
    let bodies = Bodies::new("links");
    std::thread::scope(|scope| {
        for spec in &c.solids {
            let bodies = &bodies;
            scope.spawn(move || {
                let solid = build(spec).unwrap_or_else(|e| panic!("{e:#?}"));
                if spec.name.starts_with("Wrist") || ["Foot", "Stand", "UpperArm", "Forearm"].contains(&spec.name.as_str()) {
                    let found = judge(spec, &solid).unwrap();
                    assert!(found.0.is_empty(), "{found:#?}");
                    let (holds, weak) = strength(spec, &solid).unwrap();
                    let names: std::collections::BTreeSet<_> = spec.loads.iter().map(|l| &l.name).collect();
                    assert!(holds.len() == names.len() && weak.0.is_empty(), "{weak:#?}");
                }
                bodies.put(&solid);
            });
        }
    });
    // Cylinder heads of ISO 4762: 7 mm wide and 4 mm high for M4. They hang from their heads. What goes into aluminium is
    // drawn as wide as the hole for the tap, what goes into an insert not at all.
    for (name, across, length) in [("m4x12", 3.2, 12.0), ("m4x20", 3.2, 20.0), ("m4x8", 4.0, 8.0)] {
        let form = |across: f64, height: f64| Form::Cylinder { radius: across / 2.0, height };
        let low = Pose::at(0.0, 0.0, -length);
        let screw = SolidSpec::new(name, "").add("thread", form(across, length), &[low]).add("head", form(7.0, 4.0), &[Pose::default()]);
        bodies.put(&build(&screw).unwrap());
    }
    // Button heads of ISO 7380 for M3: 5.7 mm wide, 1.65 mm high.
    bodies.put(&common::pin("m3", 5.7, 1.65));
    bodies.put(&build(&servo("servo", true)).unwrap());
    bodies.put(&build(&servo("last", false)).unwrap());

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
    let half = std::f64::consts::FRAC_1_SQRT_2;
    // The drive of the base, seen from that of the shoulder: the stand has its axis on x, 74 mm up, and holds the back plate
    // 44 mm behind its own axis. The screws of the stand sit in the neck of the drive below.
    let (_, housing_at) = geared(&c, GearPart::Ring, &Pose::default());
    let behind = housing_at.at_mm[2] - 5.0;
    let between = f64::midpoint(DISCS_MM[0], DISCS_MM[1]);
    let mut pairs = Vec::new();
    // How far the arm leans from upright, the elbow, and how far the wrist nods and turns aside: its ends, alone and together.
    let poses: [[f64; 4]; 8] = [
        [0.0, 0.0, 0.0, 0.0],
        [100.0, 0.0, 0.0, 0.0],
        [-100.0, -90.0, 90.0, 80.0],
        [-90.0, 150.0, 0.0, 0.0],
        [30.0, -150.0, 90.0, 80.0],
        [-45.0, 100.0, 90.0, -80.0],
        [0.0, 100.0, 90.0, 80.0],
        [60.0, -100.0, -90.0, 80.0],
    ];
    for [lean, bend, nod, aside] in poses {
        // The base as the upper arm sees it.
        let leans = about_z(holes + PI - lean.to_radians());
        let from_stand = |p: Pose| p.then(&Pose { at_mm: [74.0, 0.0, behind + 44.0], quat: [half, 0.0, -half, 0.0] }).then(&leans);
        let below = |p: Pose| from_stand(p.then(&Pose::at(0.0, 0.0, -ring)).then(&about_z(-holes)));
        // The crank of the elbow, and everything on its output, in the axes of the shoulder.
        let crank = -bend.to_radians() * f64::from(g.lobes);
        let turned = |p: Pose| p.then(&elbow);
        let fore = about_z(holes + bend.to_radians()).then(&Pose::at(0.0, 0.0, ring));
        let (housing, base) = geared(&c, GearPart::Ring, &Pose::default());
        let cover = Pose::at(0.0, 0.0, rim);
        let mut all = vec![
            bodies.at(&housing, &base.then(&leans)),
            bodies.at("Cover", &cover.then(&leans)),
            bodies.at("Output", &still),
            bodies.at("UpperArm", &upper),
            bodies.at(&housing, &turned(base)),
            bodies.at("Cover", &turned(cover)),
            bodies.at("Output", &turned(geared(&c, GearPart::Output, &output(g, crank).then(&up)).1)),
            bodies.at("Forearm", &turned(fore)),
        ];
        all.extend([
            bodies.at("Stand", &from_stand(Pose::default())),
            bodies.at(&housing, &below(base)),
            bodies.at("Cover", &below(cover)),
            bodies.at("Output", &below(still)),
            bodies.at("BackPlate", &below(Pose::at(0.0, 0.0, behind))),
            bodies.at("BackPlate", &Pose::at(0.0, 0.0, behind).then(&leans)),
            bodies.at("Foot", &below(Pose::at(0.0, 0.0, behind - 34.0))),
        ]);
        all.extend((0..6).map(|i| bodies.at("m4x20", &from_stand(on_ring(6, 40.0, i, 0.0, 16.0 - 4.4)))));
        let sunk = |thick: f64| ring + thick - 4.4;
        for i in 0..6 {
            all.push(bodies.at("m4x12", &on_ring(6, 40.0, i, holes, sunk(10.0))));
            all.push(bodies.at("m4x20", &turned(on_ring(6, 40.0, i, holes + bend.to_radians(), sunk(15.0)))));
        }
        for i in 0..8 {
            all.push(bodies.at("m4x8", &turned(on_ring(8, 92.0, i, 3.0 * PI / 16.0, face + 6.0 - 4.4))));
        }
        // The wrist: the first servo upside down on the forearm, 15 mm above its lowest side.
        let on_fore = |p: Pose| turned(p.then(&fore));
        let lies = 15.0 + GEARS_MM;
        all.push(bodies.at("servo", &on_fore(Pose { at_mm: [FORE_MM, 0.0, lies], quat: [0.0, 0.0, 1.0, 0.0] })));
        let nods = |p: Pose| on_fore(p.then(&about_z(nod.to_radians())).then(&Pose::at(FORE_MM, 0.0, lies - between)));
        all.push(bodies.at("WristNod", &nods(Pose::default())));
        all.push(bodies.at("servo", &nods(Pose { at_mm: [NOD_MM, -between, 0.0], quat: [0.0, 0.0, half, half] })));
        let asides =
            |p: Pose| nods(p.then(&about_z(aside.to_radians())).then(&Pose { at_mm: [NOD_MM, 0.0, 0.0], quat: [half, half, 0.0, 0.0] }));
        all.push(bodies.at("WristTurn", &asides(Pose::default())));
        all.push(bodies.at("last", &asides(Pose { at_mm: [25.0 - BACK_MM, 0.0, 0.0], quat: [0.5; 4] })));
        for i in 0..4 {
            for z in [22.725, -22.225 - 1.65] {
                all.push(bodies.at("m3", &nods(on_ring(4, 14.0, i, 0.0, z))));
                all.push(bodies.at("m3", &asides(on_ring(4, 14.0, i, 0.0, z))));
            }
        }
        for (i, a) in all.iter().enumerate() {
            pairs.extend(all[..i].iter().map(|b| json!([a, b, [lean, bend, nod, aside]])));
        }
    }
    // Between those ends the drive of the elbow passes the side plates of the stand, which reach out of the circle on which it
    // hangs. Left and right are alike.
    for lean in (0..=50).map(|i| f64::from(2 * i)) {
        let leans = about_z(holes + PI - lean.to_radians());
        let stand = Pose { at_mm: [74.0, 0.0, behind + 44.0], quat: [half, 0.0, -half, 0.0] }.then(&leans);
        let (housing, base) = geared(&c, GearPart::Ring, &Pose::default());
        for part in [bodies.at(&housing, &base.then(&elbow)), bodies.at("BackPlate", &Pose::at(0.0, 0.0, behind).then(&elbow))] {
            pairs.push(json!([bodies.at("Stand", &stand), part, [lean, 0.0, 0.0, 0.0]]));
        }
    }
    // A forearm 1.1 mm lower would rub on the upper arm.
    let low = Pose::at(0.0, 0.0, ring - 1.1).then(&elbow);
    pairs.push(json!([bodies.at("UpperArm", &upper), bodies.at("Forearm", &low)]));
    // And a back plate a tenth of a millimetre further back would be in the stand, which holds it upright.
    let leans = about_z(holes + PI);
    let stand = Pose { at_mm: [74.0, 0.0, behind + 44.0], quat: [half, 0.0, -half, 0.0] }.then(&leans);
    pairs.push(json!([bodies.at("Stand", &stand), bodies.at("BackPlate", &Pose::at(0.0, 0.0, behind - 0.1))]));
    let plain: Vec<_> = pairs.iter().map(|p| json!([p[0], p[1]])).collect();
    let Some(mut found) = shared(&plain) else { return };
    assert!(found.pop().unwrap() > 100.0 && found.pop().unwrap() > 1.0);
    let name = |v: &serde_json::Value| v[0].as_str().unwrap().rsplit('/').next().unwrap().to_string();
    let wrong: Vec<_> = pairs
        .iter()
        .zip(&found)
        .filter(|(_, v)| v.abs() > 1e-6)
        .map(|(p, v)| format!("{v:.4} mm3 in {} and {} at {}", name(&p[0]), name(&p[1]), p[2]))
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
