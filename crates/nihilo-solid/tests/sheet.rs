//! Sheet metal: cut flat, then bent.

use nihilo_ir::Severity;
use nihilo_ir::sheet::Flange;
use nihilo_ir::solid::{Form, Load, Loop, Made, Pose, Push, SolidSpec};
use nihilo_solid::{blank, build, judge, strength};
use std::f64::consts::PI;

const T: f64 = 2.0;

fn base(w: f64, d: f64) -> SolidSpec {
    let s = SolidSpec { material: "5052".into(), made: Made::Sheet, ..SolidSpec::new("Clip", "#c0c0c0") };
    s.add("base", Form::Box { low: [0.0; 3], high: [w, d, T] }, &[Pose::default()])
}

fn flange(name: &str, on: &str, length: f64, up: bool, wide: f64) -> Flange {
    let (on, side) = on.rsplit_once('.').unwrap();
    Flange {
        name: name.into(),
        on: on.into(),
        side: side.into(),
        length_mm: length,
        up,
        angle_deg: 90.0,
        radius_mm: T,
        thick_mm: T,
        wide_mm: wide,
        beside_mm: 0.0,
    }
}

fn hole(across: f64) -> Form {
    Form::Cylinder { radius: across / 2.0, height: T }
}

/// What bends take: a part of a ring.
fn ring(angle: f64, radius: f64, wide: f64) -> f64 {
    angle.to_radians() / 2.0 * ((radius + T).powi(2) - radius * radius) * wide
}

/// Volume, box around it and one middle, with every side, both ways, a bend at a bend and odd angles.
fn cases() -> Vec<(SolidSpec, f64, [[f64; 3]; 2])> {
    let foot = 60.0 * 40.0 * T;
    let right = ring(90.0, T, 40.0) + 26.0 * 40.0 * T;
    let z = base(60.0, 40.0).flange(flange("wall", "base.right", 30.0, true, 40.0)).flange(flange("lip", "wall.back", 14.0, false, 40.0));
    let tray =
        ["left", "right"].into_iter().fold(base(60.0, 40.0), |s, side| s.flange(flange(side, &format!("base.{side}"), 12.0, true, 40.0)));
    let tray = ["front", "back"].into_iter().fold(tray, |s, side| s.flange(flange(side, &format!("base.{side}"), 12.0, false, 60.0)));
    let tab = Flange { angle_deg: 60.0, radius_mm: 5.0, beside_mm: 5.0, ..flange("tab", "base.back", 30.0, true, 20.0) };
    let straight = 30.0 - 7.0 * 30.0_f64.to_radians().tan();
    let (s, c) = 60.0_f64.to_radians().sin_cos();
    vec![
        // Outer faces 60 + 4 mm apart; the second bend starts 30 mm above the ground less nothing.
        (z, foot + right + ring(90.0, T, 40.0) + 10.0 * 40.0 * T, [[0.0, 0.0, 0.0], [64.0 + 12.0, 40.0, 34.0]]),
        (
            tray,
            foot + 2.0 * (ring(90.0, T, 40.0) + 8.0 * 40.0 * T) + 2.0 * (ring(90.0, T, 60.0) + 8.0 * 60.0 * T),
            [[-4.0, -4.0, T - 12.0], [64.0, 44.0, 12.0]],
        ),
        (
            base(60.0, 40.0).flange(tab),
            foot + ring(60.0, 5.0, 20.0) + straight * 20.0 * T - 2.0 * T * T * T,
            [[0.0; 3], [60.0, 40.0 + 7.0 * s + straight * c, 7.0 - 7.0 * c + straight * s + T * c]],
        ),
    ]
}

#[test]
fn bends_are_where_they_should_be() {
    for (spec, volume, around) in cases() {
        let s = build(&spec).unwrap_or_else(|e| panic!("{e:#?}"));
        assert!((s.volume() / volume - 1.0).abs() < 1e-9, "{} instead of {volume}", s.volume());
        let (low, high) = s.bounds().unwrap();
        let close = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6);
        assert!(close(low, around[0]) && close(high, around[1]), "{low:?} {high:?} instead of {around:?}");
        assert_eq!(judge(&spec, &s).unwrap().0, [], "{}", spec.flanges.len());
    }
}

/// The volume of a bent sheet is nearly that of the flat one: the neutral layer lies less than half
/// way through, so the flat one is a little shorter.
#[test]
fn the_flat_sheet() {
    let one = base(60.0, 40.0).flange(flange("wall", "base.right", 30.0, true, 40.0));
    let b = blank(&one).unwrap();
    // 60 and 26 straight, and a quarter turn at 2 + 0.415 x 2 mm.
    let long = 60.0 + 26.0 + PI / 2.0 * 2.83;
    assert!((b.size_mm[0] - long).abs() < 1e-9 && (b.size_mm[1] - 40.0).abs() < 1e-9 && b.thick_mm == T && b.bends == 1, "{b:?}");
    let taken = build(&one).unwrap().volume() / T;
    assert!(taken / (b.size_mm[0] * b.size_mm[1]) - 1.0 > 0.0 && taken / (b.size_mm[0] * b.size_mm[1]) < 1.01);
    // A bend at a bend goes on in the same line, a cross spreads both ways.
    let (z, _, _) = &cases()[0];
    let b = blank(z).unwrap();
    assert!((b.size_mm[0] - long - 10.0 - PI / 2.0 * 2.83).abs() < 1e-9 && (b.size_mm[1] - 40.0).abs() < 1e-9, "{b:?}");
    let (tray, _, _) = &cases()[1];
    let more = 2.0 * (8.0 + PI / 2.0 * 2.83);
    let b = blank(tray).unwrap();
    assert!((b.size_mm[0] - 60.0 - more).abs() < 1e-9 && (b.size_mm[1] - 40.0 - more).abs() < 1e-9 && b.bends == 4, "{b:?}");
}

#[track_caller]
fn one(s: &SolidSpec, severity: Severity, about: &str, text: &str) {
    let all = judge(s, &build(s).unwrap()).unwrap().0;
    let [d] = &all[..] else { panic!("{all:#?}") };
    assert!(d.code == "M006" && d.severity == severity && d.subject == [about] && d.message.contains(text), "{d:#?}");
}

#[test]
fn what_cannot_be_bent() {
    let warn = Severity::Warning;
    let wall = || flange("wall", "base.right", 30.0, true, 40.0);
    let bent = |f: Flange| base(60.0, 40.0).flange(f);
    let drilled = |across: f64, x: f64| bent(wall()).cut("hole", hole(across), &[Pose::at(x, 20.0, 0.0)]);
    let well = |s: &SolidSpec| assert_eq!(judge(s, &build(s).unwrap()).unwrap().0, []);
    // 4 mm to the bend, 3 mm to the edge.
    well(&drilled(5.0, 53.5));
    one(&drilled(5.0, 53.6), warn, "Clip/hole", "is 3.90 mm from a bend of base");
    well(&drilled(5.0, 5.5));
    one(&drilled(5.0, 5.4), warn, "Clip/hole", "is 2.90 mm from the edge of base");
    one(&drilled(1.9, 30.0), warn, "Clip/hole", "a hole of 1.9 mm in a sheet of 2 mm");
    one(&drilled(3.0, 62.0), warn, "Clip/hole", "is 0.00 mm from a bend of base");
    one(&bent(Flange { radius_mm: 1.9, ..wall() }), warn, "Clip/wall", "radius of 1.9 mm");
    one(&bent(flange("wall", "base.right", 5.9, true, 40.0)), warn, "Clip/wall", "too short for the tool");
    let hard = SolidSpec { material: "6061".into(), ..bent(wall()) };
    one(&hard, warn, "Clip/wall", "may crack");
    one(&SolidSpec { material: "PA12".into(), ..base(60.0, 40.0) }, warn, "Clip", "PA12 is not sold for that");
    // In the wall, whose holes lie across.
    let across = Pose { at_mm: [62.0, 20.0, 20.0], ..Pose::facing(0, true) };
    well(&bent(wall()).cut("hole", hole(5.0), &[across]));
    one(
        &bent(wall()).cut("hole", hole(5.0), &[Pose { at_mm: [62.0, 20.0, 10.0], ..across }]),
        warn,
        "Clip/hole",
        "3.50 mm from a bend of wall",
    );
    let blind = Form::Cylinder { radius: 3.0, height: 1.0 };
    one(&base(60.0, 40.0).cut("pocket", blind, &[Pose::at(30.0, 20.0, 1.0)]), warn, "Clip/pocket", "ends inside of base");
    let along = Pose { at_mm: [-1.0, 20.0, 1.0], ..Pose::facing(0, true) };
    let thin = Form::Cylinder { radius: 0.5, height: 20.0 };
    let found = judge(&base(60.0, 40.0).cut("bore", thin.clone(), &[along]), &build(&base(60.0, 40.0)).unwrap()).unwrap().0;
    assert!(found.iter().any(|d| d.message.contains("goes into base along the sheet")), "{found:#?}");
    let head = Loop::polygon(&[[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [4.0, 1.0], [4.0, 2.0], [0.0, 2.0]]);
    let sunk = base(60.0, 40.0).cut("screw", Form::Turned { outline: head.into() }, &[Pose::at(30.0, 20.0, 0.0)]);
    one(&sunk, warn, "Clip/screw", "has a step");
    let cone = Loop::polygon(&[[0.0, 0.0], [2.0, 0.0], [4.0, 2.0], [0.0, 2.0]]);
    well(&base(60.0, 40.0).cut("screw", Form::Turned { outline: cone.into() }, &[Pose::at(30.0, 20.0, 0.0)]));
    one(&base(60.0, 40.0).round("soft", 0.5, &[("base.side", "base.top")]), warn, "Clip/soft", "a laser cuts straight");
    well(&base(60.0, 40.0).round("corners", 5.0, &[("base.side", "base.side")]));
    // What no bending makes.
    let boss = base(60.0, 40.0).add("boss", Form::Cylinder { radius: 8.0, height: 10.0 }, &[Pose::at(30.0, 20.0, 0.0)]);
    one(&boss, Severity::Error, "Clip/boss", "is no part of the sheet");
    // It leans over the foot and meets the wall 60 mm away at a height of about 60 mm.
    let high = bent(flange("wall", "base.right", 90.0, true, 40.0));
    let lean = |length: f64| high.clone().flange(Flange { angle_deg: 135.0, ..flange("lean", "base.left", length, true, 40.0) });
    well(&lean(80.0));
    one(&lean(110.0), Severity::Error, "Clip/lean", "is bent into wall");
    // Bent, both have room; before that they lie across each other beyond the same corner of the foot.
    let two = bent(wall())
        .flange(flange("rear", "base.back", 40.0, true, 60.0))
        .flange(flange("ear", "wall.left", 30.0, false, 10.0))
        .flange(flange("wing", "rear.right", 30.0, false, 10.0));
    one(&two, Severity::Error, "Clip/wing", "and ear need the same piece of the sheet");
    let block =
        SolidSpec { features: Vec::new(), ..base(1.0, 1.0) }.add("cube", Form::Box { low: [0.0; 3], high: [9.0; 3] }, &[Pose::default()]);
    one(&block, Severity::Error, "Clip/cube", "is no sheet");
}

/// A wall bent up 30 mm and pushed at its end by a force across it. The foot is held by its underside, so the
/// wall and its bend are a beam that is clamped where the bend begins: there the moment is that of
/// the whole height.
#[test]
fn a_bent_wall_holds_what_a_beam_does() {
    let mut s = base(60.0, 40.0).flange(flange("wall", "base.right", 60.0, true, 40.0));
    let force = 60.0;
    s.held = vec!["base.bottom".into()];
    s.loads = vec![Load { name: "push".into(), push: Push::Force([force, 0.0, 0.0]), on: vec!["wall.back".into()], span: None }];
    let (holds, _) = strength(&s, &build(&s).unwrap()).unwrap();
    // From the middle of the foot's sheet to the end.
    let bending = 6.0 * force * 59.0 / (40.0 * T * T);
    // Winkler-Bach for a curved beam of radius 2 to 4 mm: on the inside it is larger than in a straight one.
    let (inner, outer) = (T, 2.0 * T);
    let neutral = T / (outer / inner).ln();
    let shift = (inner + outer) / 2.0 - neutral;
    let curved = force * 59.0 * (neutral - inner) / (40.0 * T * shift * inner);
    println!("{} MPa, straight {bending}, curved {curved}", holds[0].stress_mpa);
    assert!(holds[0].stress_mpa > 0.88 * bending && holds[0].stress_mpa < 1.05 * curved, "{holds:?}");
    // Bending of the wall and turning of the bend, both by the theory of slender beams.
    let ei = 70.3e3 * 40.0 * T.powi(3) / 12.0;
    let (l, r) = (56.0_f64, 3.0);
    let straight = force * l.powi(3) / (3.0 * ei);
    // Around the bend the lever is l + r sin a; a force along it does no work that counts.
    let steps = 1000;
    let turning: f64 = (0..steps)
        .map(|i| {
            let a = (f64::from(i) + 0.5) / f64::from(steps) * PI / 2.0;
            force * (l + r * a.sin()).powi(2) / ei * r * PI / 2.0 / f64::from(steps)
        })
        .sum();
    let moves = straight + turning;
    println!("{} mm, by hand {moves}", holds[0].moves_mm());
    assert!((holds[0].moves_mm() / moves - 1.0).abs() < 0.06, "{} instead of {moves}", holds[0].moves_mm());
}
