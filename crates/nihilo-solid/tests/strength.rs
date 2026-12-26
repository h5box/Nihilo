//! What a source says a solid holds, against the formulas of the textbook.

mod common;

use common::compiled;
use nihilo_ir::Diag;
use nihilo_solid::{Holds, build, strength};

fn said(text: &str) -> Result<(Vec<Holds>, Vec<String>), Diag> {
    let c = compiled(text);
    let solid = build(&c.solids[0]).unwrap();
    let (holds, diags) = strength(&c.solids[0], &solid)?;
    Ok((holds, diags.0.iter().map(|d| format!("{} {}", d.code, d.message)).collect()))
}

fn near(got: f64, want: f64, by: f64) {
    assert!((got / want - 1.0).abs() < by, "{got} is not {want}");
}

/// Where the wall holds the beam it cannot become narrower either, and von Mises falls below the
/// stress of the formula by the root of 1 - v + v2 at most. A torque bends all of it alike.
#[test]
fn a_bracket_bends() {
    let beam = "solid Beam { material \"6061\"; made milled; box bar from 0mm 0mm 0mm to 80mm 12mm 10mm
        hold bar.left; load tip 200N along back z on bar.right; load pull 3000N along x on bar.right
        load bend 10Nm along y on bar.right }";
    let (holds, diags) = said(beam).unwrap();
    assert!(diags.is_empty(), "{diags:?}");
    let [tip, pull, bend] = &holds[..] else { panic!("{holds:?}") };
    let i = 12.0 * 1000.0 / 12.0;
    let g = 68900.0 / 2.66;
    near(tip.moves_mm(), 200.0 * 80f64.powi(3) / (3.0 * 68900.0 * i) + 200.0 * 80.0 / (5.0 / 6.0 * g * 120.0), 0.02);
    let most = 200.0 * 80.0 * 5.0 / i;
    assert!(tip.stress_mpa < 1.03 * most && tip.stress_mpa > 0.88 * most, "{} {most}", tip.stress_mpa);
    // Down at its free end, which is how somebody sees that a load has the right sign.
    assert!(tip.gives_at_mm[0] > 79.0 && tip.gives_mm[2] < -0.99 * tip.moves_mm(), "{tip:?}");
    assert!(pull.gives_mm[0] > 0.99 * pull.moves_mm(), "{pull:?}");
    near(bend.stress_mpa, 1e4 * 5.0 / i, 0.05);
    near(bend.moves_mm(), 1e4 * 80f64.powi(2) / (2.0 * 68900.0 * i), 0.03);
    near(tip.safety, 276.0 / tip.stress_mpa, 1e-9);
    near(pull.moves_mm(), 3000.0 * 80.0 / (68900.0 * 120.0), 0.02);
    // Beside the held end it cannot become thinner, which adds a little.
    assert!((0.97..1.25).contains(&(pull.stress_mpa / 25.0)), "{}", pull.stress_mpa);
}

/// Shear by torsion is T r / J, and von Mises makes the square root of 3 of it.
#[test]
fn a_shaft_twists() {
    let shaft = "solid Shaft { material \"6061\"; made milled; cylinder rod 12mm x 60mm
        hold rod.bottom; load twist 10Nm along z on rod.top }";
    let (holds, diags) = said(shaft).unwrap();
    assert!(diags.is_empty(), "{diags:?}");
    let j = std::f64::consts::PI * 12f64.powi(4) / 32.0;
    near(holds[0].stress_mpa, 3f64.sqrt() * 1e4 * 6.0 / j, 0.05);
    near(holds[0].moves_mm(), 1e4 * 60.0 / (68900.0 / 2.66 * j) * 6.0, 0.03);
}

/// Peterson, by the formula of Heywood: a plate 40 wide with a hole of 10 has 2.42 times the
/// stress beside the hole that the rest of its section has.
#[test]
fn a_hole_weakens() {
    let plate = "solid Strap { material \"6061\"; made milled; box bar from 0mm 0mm 0mm to 100mm 40mm 6mm
        hole eye 10mm in bar.top through at 50mm 20mm
        hold bar.left; load pull 6000N along x on bar.right }";
    let (holds, _) = said(plate).unwrap();
    let factor = 2.0 + 0.75f64.powi(3);
    near(holds[0].stress_mpa, factor * 6000.0 / (30.0 * 6.0), 0.07);
    let [x, y, _] = holds[0].at_mm;
    assert!((x - 50.0).abs() < 2.0 && ((y - 20.0).abs() - 5.0).abs() < 0.5, "{x} {y}");
}

/// Pulled along z a print comes apart between its layers, along x it does not.
#[test]
fn layers_part_first() {
    let print = |way: &str, held: &str, side: &str| {
        let text = format!(
            "solid Post {{ material \"PETG\"; box bar from 0mm 0mm 0mm to 10mm 10mm 40mm; box arm from 0mm 0mm 0mm to 40mm 10mm 10mm
            hold {held}; load pull 1500N along {way} on {side} }}"
        );
        said(&text).unwrap()
    };
    let (up, warned) = print("z", "bar.bottom", "bar.top");
    let (along, _) = print("x", "bar.left", "arm.right");
    assert!(up[0].between_layers && !along[0].between_layers, "{up:?} {along:?}");
    assert!(up[0].safety < along[0].safety);
    assert!(warned[0].starts_with("M007 Post holds only") && warned[0].contains("pull its layers apart"), "{warned:?}");
}

#[test]
fn what_is_missing_is_said() {
    let of = |rest: &str| said(&format!("solid Bar {{ box bar from 0mm 0mm 0mm to 40mm 10mm 10mm; {rest} }}")).unwrap_err().message;
    assert_eq!(of("load a 10N along x on bar.right"), "Bar has loads and no material");
    assert_eq!(of("material \"PLA\"; load a 10N along x on bar.right"), "Bar has loads and nothing that holds it");
    let gone = "material \"PLA\"; cut box end from 30mm -1mm -1mm to 41mm 11mm 11mm; hold bar.left; load a 10N along x on bar.right";
    assert_eq!(of(gone), "a side that Bar is held or loaded at is not there any more");
    let wrong = "material \"PLA\"; hold bar.left; load a 10N along x on bar.end";
    assert_eq!(of(wrong), "Bar speaks of bar.end, but bar has no side end");
}

/// What stretches like rubber is not reckoned as if it bent like a beam, and holds no screws.
#[test]
fn rubber_is_not_reckoned() {
    let of = |rest: &str| {
        said(&format!(
            "solid Bar {{ box bar from 0mm 0mm 0mm to 40mm 40mm 6mm; hole ring 4.5mm in bar.bottom through grid 2 x 2 by 20mm x 20mm; {rest} }}"
        ))
    };
    let soft = of("material \"TPU\"; hold bar.left; load a 10N along x on bar.right").unwrap_err();
    assert!(soft.message.contains("is of TPU, which gives way like rubber") && soft.help.is_some(), "{soft:?}");
    assert_eq!(soft.severity, nihilo_ir::Severity::Warning);
    let into = |what: &str| format!("material \"PA12\"; hold ring with \"M4\" \"8.8\" into \"{what}\" 8mm; load a 10N along z on bar.top");
    let (_, told) = of(&into("TPU")).unwrap();
    assert!(told.iter().any(|t| t.starts_with("M008") && t.contains("screws in TPU")), "{told:?}");
    let (_, told) = of(&into("PETG")).unwrap();
    assert!(told.iter().all(|t| !t.contains("rubber")), "{told:?}");
}

/// A sharp inner corner has no stress that a finer grid would settle at, and is told.
#[test]
fn a_sharp_corner_is_not_certain() {
    let angle = |round: &str| {
        let text = format!(
            "solid Angle {{ material \"6061\"; made milled; box foot from 0mm 0mm 0mm to 40mm 20mm 5mm; box wall from 0mm 0mm 0mm to 5mm 20mm 40mm
            {round}
            hold foot.right; load push 100N along x on wall.top }}"
        );
        said(&text).unwrap()
    };
    let (sharp, round) = (angle(""), angle("round bend 4mm wall.right foot.top"));
    assert!(sharp.0[0].unsettled > round.0[0].unsettled, "{sharp:?} {round:?}");
    assert!(round.1.is_empty(), "{:?}", round.1);
}
