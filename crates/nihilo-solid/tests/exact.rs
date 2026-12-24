//! Solids against closed formulas and against OpenCASCADE.

use nihilo_ir::sheet::Flange;
use nihilo_ir::solid::{Form, Loop, Outline, Pose, SolidSpec};
use nihilo_solid::{Solid, build};
use std::f64::consts::PI;

fn cylinder(radius: f64, height: f64) -> Form {
    Form::Cylinder { radius, height }
}

/// An L of 60 x 40 x 50 mm, 8 mm thick: four holes, the bend and the upright corners rounded.
fn bracket() -> (SolidSpec, f64) {
    let foot = Form::Box { low: [0.0; 3], high: [60.0, 40.0, 8.0] };
    let wall = Form::Box { low: [0.0; 3], high: [8.0, 40.0, 50.0] };
    let down = [(30.0, 8.0), (52.0, 8.0), (30.0, 32.0), (52.0, 32.0)].map(|(x, y)| Pose::at(x, y, -1.0));
    let s = SolidSpec::new("bracket", "#8090a0")
        .add("foot", foot, &[Pose::default()])
        .add("wall", wall, &[Pose::default()])
        .cut("holes", cylinder(2.75, 10.0), &down)
        .round("bend", 4.0, &[("wall.right", "foot.top")])
        .round("corners", 5.0, &[("foot.right", "foot.front"), ("foot.right", "foot.back")]);
    let corner = |r: f64| (1.0 - PI / 4.0) * r * r;
    let l = 60.0 * 8.0 + 8.0 * 42.0;
    (s, (l + corner(4.0)) * 40.0 - 4.0 * PI * 2.75 * 2.75 * 8.0 - 2.0 * corner(5.0) * 8.0)
}

/// A link of 120 mm with a shaft through its large end and the seat of a bearing 6811
/// (55 x 72 x 9) cut from above, and one for a 6001 (12 x 28 x 8) from below at the small end.
fn link() -> (SolidSpec, f64) {
    let (ra, rb, d, h) = (42.0, 20.0, 120.0, 16.0);
    let bar = Loop::around(&[([0.0; 2], ra), ([d, 0.0], rb)]).unwrap();
    let below = Pose::at(d, 0.0, 8.0).turned([1.0, 0.0, 0.0], 180.0);
    let s = SolidSpec::new("link", "#c0c0c0")
        .add("bar", Form::Prism { outline: bar.into(), height: h }, &[Pose::default()])
        .cut("seat", cylinder(36.0, 10.0), &[Pose::at(0.0, 0.0, h - 9.0)])
        .cut("shaft", cylinder(30.0, 20.0), &[Pose::at(0.0, 0.0, -1.0)])
        .cut("small-seat", cylinder(14.0, 10.0), &[below])
        .cut("small-shaft", cylinder(7.0, 20.0), &[Pose::at(d, 0.0, -1.0)]);
    let half = ((ra - rb) / d).acos();
    // Two sectors and the two trapezoids between the radii to where the sides touch.
    let area = ra * ra * (PI - half) + rb * rb * half + (ra + rb) * d * half.sin();
    let seats = PI * (36.0_f64.powi(2) * 9.0 + 30.0_f64.powi(2) * 7.0 + 14.0_f64.powi(2) * 8.0 + 7.0_f64.powi(2) * 8.0);
    (s, area * h - seats)
}

/// The face of a motor: a disc with a collar, a bore, six screws with sunk heads, and
/// rounded and bevelled rims.
fn flange() -> (SolidSpec, f64) {
    let ring: Vec<Pose> = (0..6)
        .map(|i| {
            let a = f64::from(i) * PI / 3.0;
            Pose::at(24.0 * a.cos(), 24.0 * a.sin(), 0.0)
        })
        .collect();
    let screw = Form::Turned { outline: Loop::polygon(&[[0.0, -1.0], [1.7, -1.0], [1.7, 3.0], [3.2, 3.0], [3.2, 7.0], [0.0, 7.0]]).into() };
    let s = SolidSpec::new("flange", "#404040")
        .add("disc", cylinder(30.0, 6.0), &[Pose::default()])
        .add("collar", cylinder(15.0, 14.0), &[Pose::default()])
        .cut("bore", cylinder(8.0, 16.0), &[Pose::at(0.0, 0.0, -1.0)])
        .cut("screws", screw, &ring)
        .round("neck", 2.0, &[("collar.side", "disc.top")])
        .bevel("rim", 1.0, &[("disc.side", "disc.top")]);
    // Pappus: an area times the way of its centre. The corner between two sides of length r and
    // the arc that touches both has its centre 1 - (1/6) / (1 - pi/4) of r from the arc's
    // centre... counted from the corner: r (10 - 3 pi) / (3 (4 - pi)).
    let corner = (1.0 - PI / 4.0) * 4.0;
    let from_corner = 2.0 * (10.0 - 3.0 * PI) / (3.0 * (4.0 - PI));
    let neck = corner * 2.0 * PI * (15.0 + from_corner);
    let rim = 0.5 * 2.0 * PI * (30.0 - 1.0 / 3.0);
    let screws = 6.0 * PI * (1.7_f64.powi(2) * 3.0 + 3.2_f64.powi(2) * 3.0);
    (s, PI * (900.0 * 6.0 + 225.0 * 8.0 - 64.0 * 14.0) - screws + neck - rim)
}

/// A sheet of 2 mm with a wall bent up on the right, a lip at its end, and a narrow tab bent down in front.
fn clip() -> (SolidSpec, f64) {
    let bend = |name: &str, on: &str, side: &str, length_mm: f64, up: bool, wide_mm: f64| Flange {
        name: name.into(),
        on: on.into(),
        side: side.into(),
        length_mm,
        up,
        angle_deg: 90.0,
        radius_mm: 3.0,
        thick_mm: 2.0,
        wide_mm,
        beside_mm: 0.0,
    };
    let s = SolidSpec::new("clip", "#b0b0b0")
        .add("base", Form::Box { low: [0.0; 3], high: [50.0, 40.0, 2.0] }, &[Pose::default()])
        .flange(bend("wall", "base", "right", 30.0, true, 40.0))
        .flange(bend("lip", "wall", "back", 15.0, false, 40.0))
        .flange(Flange { angle_deg: 50.0, ..bend("tab", "base", "front", 20.0, false, 15.0) })
        .cut("hole", cylinder(3.0, 2.0), &[Pose { at_mm: [53.0, 20.0, 15.0], ..Pose::facing(0, true) }]);
    let half = 25.0_f64.to_radians();
    let area = 50.0 * 40.0 + 40.0 * (25.0 + 10.0) + 15.0 * (20.0 - 5.0 * half.tan());
    let rings = 8.0 * (2.0 * PI / 2.0 * 40.0 + 2.0 * half * 15.0);
    (s, area * 2.0 + rings - 2.0 * 2.0 * 2.0 * 2.0 - PI * 9.0 * 2.0)
}

fn cases() -> Vec<(Solid, f64)> {
    [bracket(), link(), flange(), clip()]
        .into_iter()
        .map(|(s, v)| (build(&s).unwrap_or_else(|e| panic!("{}", e.render(None))), v))
        .collect()
}

#[test]
fn volumes_follow_the_formulas() {
    for (s, volume) in cases() {
        assert!((s.volume() / volume - 1.0).abs() < 1e-9, "{}: {} instead of {volume}", s.name, s.volume());
        let mesh = s.mesh(0.01).unwrap();
        assert!((mesh.volume() / volume - 1.0).abs() < 2e-3, "{}: {} instead of {volume}", s.name, mesh.volume());
    }
}

#[test]
fn the_same_text_gives_the_same_bytes() {
    let bytes = || cases().iter().map(|(s, _)| (s.step().unwrap(), s.mesh(0.05).unwrap().stl(&s.name))).collect::<Vec<_>>();
    assert_eq!(bytes(), bytes());
}

/// A hollow bar: mass, centre and inertia by formula, in kilograms and metres.
#[test]
fn mass_and_inertia() {
    let outline = Outline { outer: Loop::rect([-10.0, -5.0], [10.0, 5.0]), holes: vec![Loop::circle([0.0; 2], 4.0)] };
    let place = Pose::at(0.0, 0.0, 7.0).turned([0.0, 1.0, 0.0], 90.0);
    let s = build(&SolidSpec::new("bar", "").add("bar", Form::Prism { outline, height: 100.0 }, &[place])).unwrap();
    let m = s.mass(2.7);
    // Along x now, 10 wide in y, 20 high in z.
    let (plate, bore) = (0.02 * 0.01 * 0.1 * 2700.0, PI * 0.004_f64.powi(2) * 0.1 * 2700.0);
    let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-12, "{a} instead of {b}");
    close(m.kg, plate - bore);
    close(m.centre_mm[0], 50.0);
    close(m.centre_mm[2], 7.0);
    close(m.inertia[0], plate * (0.02_f64.powi(2) + 0.01_f64.powi(2)) / 12.0 - bore * 0.004_f64.powi(2) / 2.0);
    let tube = |side: f64| plate * (side * side + 0.01) / 12.0 - bore * (3.0 * 0.004_f64.powi(2) + 0.01) / 12.0;
    close(m.inertia[1], tube(0.02));
    close(m.inertia[2], tube(0.01));
    for product in &m.inertia[3..] {
        close(*product, 0.0);
    }
}

/// OpenCASCADE reads every file as one valid solid that measures the same.
#[test]
fn opencascade_agrees() {
    let dir = std::env::temp_dir().join(format!("nihilo-solid-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cases = cases();
    let files: Vec<_> = cases.iter().map(|(s, _)| dir.join(format!("{}.step", s.name))).collect();
    for ((s, _), f) in cases.iter().zip(&files) {
        std::fs::write(f, s.step().unwrap()).unwrap();
    }
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/step.py");
    let out = std::process::Command::new(python).arg(script).args(&files).output();
    let out = out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or("missing".into());
    std::fs::remove_dir_all(&dir).unwrap();
    if out == "missing" {
        eprintln!("skipped: no Python with cadquery-ocp (set NIHILO_PYTHON)");
        return;
    }
    let found: Vec<serde_json::Value> = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
    for ((s, _), f) in cases.iter().zip(found) {
        assert_eq!(f["valid"], true, "{}", s.name);
        assert_eq!(f["solids"], 1, "{}", s.name);
        let near = |what: &str, got: f64, want: f64, by: f64| assert!((got - want).abs() < by, "{} {what}: {got}, we say {want}", s.name);
        near("volume", f["volume"].as_f64().unwrap() / s.volume(), 1.0, 1e-6);
        near("area", f["area"].as_f64().unwrap() / s.area(), 1.0, 1e-6);
        let (low, high) = s.bounds().unwrap();
        for (i, want) in low.into_iter().chain(high).enumerate() {
            near("box", f["box"][i].as_f64().unwrap(), want, 1e-3);
        }
        let m = s.mass(1.0);
        for i in 0..3 {
            near("centre", f["centre"][i].as_f64().unwrap(), m.centre_mm[i], 1e-5);
        }
        for i in 0..6 {
            near("inertia", f["inertia"][i].as_f64().unwrap() * 1e-12 / m.inertia[0], m.inertia[i] / m.inertia[0], 1e-6);
        }
    }
}
