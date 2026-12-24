//! The parts of a gear fit into each other, while it turns.

use nihilo_ir::gear::{Cycloid, GearPart};
use nihilo_ir::solid::{Form, Pose, SolidSpec};
use nihilo_lang::{Compiled, Project, compile};
use nihilo_solid::{Solid, build};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};
use std::io::Write as _;
use std::process::{Command, Stdio};

const DEVICE: &str = "device Lamp {\nnet V 3.3V\nnet GND ground\nV -- r: Res(1k) -- GND\n}\n";

fn compiled(text: &str) -> Compiled {
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), format!("{DEVICE}{text}"));
    compile(&project)
}

/// The gear of the guide.
fn guide() -> (Cycloid, BTreeMap<String, Solid>) {
    let text = include_str!("../../../docs/LANGUAGE.md");
    let from = text.find("gear Reducer {").unwrap();
    let c = compiled(&text[from..from + text[from..].find("\n```").unwrap()]);
    assert!(!c.diags.has_errors(), "{:#?}", c.diags.0);
    let solids = c.solids.iter().map(|s| (s.name.clone(), build(s).unwrap_or_else(|e| panic!("{e:#?}")))).collect();
    (c.gears[0].clone(), solids)
}

/// Rows of three directions and a place.
fn rows(p: &Pose) -> Value {
    let m = p.matrix();
    json!([0, 1, 2].map(|i| [m[i][0], m[i][1], m[i][2], p.at_mm[i]]))
}

#[test]
fn nothing_collides_and_what_is_turned_too_far_does() {
    let (g, mut solids) = guide();
    let pin = |name: &str, across: f64, length: f64| {
        build(&SolidSpec::new(name, "").add("pin", Form::Cylinder { radius: across / 2.0, height: length }, &[Pose::default()])).unwrap()
    };
    // A hair thinner than their seats, so that these do not count.
    solids.insert("roller".into(), pin("roller", g.roller_mm - 1e-3, g.roller_length_mm));
    solids.insert("output-pin".into(), pin("output-pin", g.output_mm - 1e-3, g.output_length_mm));
    let dir = std::env::temp_dir().join(format!("nihilo-gear-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, s) in &solids {
        std::fs::write(dir.join(name), s.step().unwrap()).unwrap();
    }
    let c = compiled_guide();
    let place = |part: GearPart| {
        let (solid, own) = c.solids.iter().flat_map(|s| s.geared.iter().map(move |x| (s, x))).find(|(_, x)| x.part == part).unwrap();
        (solid.name.clone(), inverse(&own.pose))
    };
    let body = |name: &str, p: &Pose| json!([dir.join(name), rows(p)]);
    let [floor, seat] = g.seats_mm();
    let ring = |count: u32, across: f64, i: u32, z: f64| {
        let (s, c) = (TAU * f64::from(i) / f64::from(count)).sin_cos();
        Pose::at(across / 2.0 * c, across / 2.0 * s, z)
    };
    let about_z = |radians: f64| Pose::default().turned([0.0, 0.0, 1.0], radians.to_degrees());

    let mut pairs = Vec::new();
    let mut apart = 0;
    for (k, crank) in [0.0, 1.0, 2.3, 4.4].into_iter().enumerate() {
        let slow = about_z(-crank / f64::from(g.lobes));
        let at = |part: GearPart, then: Pose| {
            let (name, p) = place(part);
            body(&name, &p.then(&then))
        };
        let housing = at(GearPart::Ring, Pose::default());
        let cranks = at(GearPart::Crank, about_z(crank));
        let cap = at(GearPart::Cap, Pose::at(0.0, 0.0, g.gap_mm + g.thick_mm).then(&about_z(crank)));
        // Upside down, its pins reaching into the discs.
        let over = Pose::default().turned([1.0, 0.0, 0.0], 180.0).then(&Pose::at(0.0, 0.0, g.depth_mm()));
        let output = at(GearPart::Output, over.then(&slow));
        let discs = [0, 1].map(|d| at(GearPart::Disc, g.disc_pose(d, crank)));
        // The ones on which the load lies.
        let rollers = (0..g.rollers()).filter(|i| (i + k as u32).is_multiple_of(4));
        let rollers: Vec<Value> = rollers.map(|i| body("roller", &ring(g.rollers(), g.ring_mm, i, -floor))).collect();
        let pins = (0..g.outputs).filter(|i| (i + k as u32).is_multiple_of(2));
        let low = g.depth_mm() + seat - g.output_length_mm;
        let pins: Vec<Value> = pins.map(|i| body("output-pin", &ring(g.outputs, g.output_ring_mm, i, low).then(&slow))).collect();
        for d in &discs {
            for other in [&housing, &cranks, &cap, &output].into_iter().chain(&rollers).chain(&pins) {
                pairs.push(json!([d, other]));
            }
        }
        pairs.extend([json!([discs[0], discs[1]]), json!([cranks, cap]), json!([cranks, housing]), json!([cap, output])]);
        pairs.extend(pins.iter().map(|p| json!([p, output])).chain(rollers.iter().map(|r| json!([r, housing]))));
        apart = pairs.len();
    }
    // Turned by a little more than the play lets it, a disc is in the rollers.
    let free = g.play_mm / (g.offset_mm * f64::from(g.lobes));
    for (by, _) in [(0.9, false), (1.3, true)] {
        let far = about_z(by * free).then(&g.disc_pose(0, 1.0));
        let (name, p) = place(GearPart::Disc);
        pairs.extend(
            (0..g.rollers()).map(|i| json!([body(&name, &p.then(&far)), body("roller", &ring(g.rollers(), g.ring_mm, i, -floor))])),
        );
    }

    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    // Four at a time: each pair stands for itself.
    let run = |some: &[Value]| {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/overlap.py");
        let mut p = Command::new(&python).arg(script).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
        // Without the program it goes away before it has read this.
        let _ = p.stdin.take().unwrap().write_all(Value::from(some).to_string().as_bytes());
        let out = String::from_utf8(p.wait_with_output().unwrap().stdout).unwrap();
        (out.trim() != "missing").then(|| serde_json::from_str::<Vec<Option<f64>>>(&out).unwrap_or_else(|e| panic!("{e}: {out}")))
    };
    let part = pairs.len().div_ceil(4);
    let found: Option<Vec<Vec<_>>> = std::thread::scope(|s| {
        let all: Vec<_> = pairs.chunks(part).map(|c| s.spawn(move || run(c))).collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    std::fs::remove_dir_all(&dir).unwrap();
    let Some(found) = found else {
        eprintln!("skipped: no Python with cadquery-ocp (set NIHILO_PYTHON)");
        return;
    };
    let found: Vec<f64> = found.concat().into_iter().map(|v| v.expect("two bodies can be compared")).collect();
    for (pair, shared) in pairs.iter().zip(&found).take(apart) {
        assert!(shared.abs() < 1e-6, "{shared} mm3 are shared by {pair}");
    }
    let n = g.rollers() as usize;
    let (within, beyond) = (&found[apart..apart + n], &found[apart + n..]);
    assert!(within.iter().all(|v| v.abs() < 1e-6), "{within:?}");
    assert!(beyond.iter().any(|v| *v > 1e-4), "{beyond:?}");
}

fn compiled_guide() -> Compiled {
    let text = include_str!("../../../docs/LANGUAGE.md");
    let from = text.find("gear Reducer {").unwrap();
    compiled(&text[from..from + text[from..].find("\n```").unwrap()])
}

fn inverse(p: &Pose) -> Pose {
    let [w, x, y, z] = p.quat;
    let back = Pose { at_mm: [0.0; 3], quat: [w, -x, -y, -z] };
    Pose { at_mm: back.direction(p.at_mm.map(|v| -v)), ..back }
}

/// Area of the disc by Holditch-like sum: the flank lies inside of the path of the rollers by a
/// constant, so its area is that of the path less length times distance, plus pi distance squared.
#[test]
fn a_disc_has_the_area_of_the_curve() {
    let (g, solids) = guide();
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
    let (_, solids) = guide();
    for s in &compiled_guide().solids {
        let found = nihilo_solid::judge(s, &solids[&s.name]).unwrap();
        assert!(found.0.is_empty(), "{found:#?}");
    }
}
