//! What a rod bears in a scenario: a weight that hangs from a beam, beside the lever and its two boards.

mod machines;

use machines::{Made, made, written};
use nihilo_ir::Fidelity;
use nihilo_ir::machine::MachineExpectation;
use std::path::Path;
use std::sync::LazyLock;

const KG: f64 = 2.0;
const G: f64 = 9.81;
/// As the scenario pushes it down, from 1 s on.
const PUSH: f64 = 30.0;

/// Steel, 2 mm thick and 100 mm long: 6.3 MN/m, and half of its 2.5 g hangs with the weight.
const HANGS: &str = "link weight { box 40mm x 40mm x 40mm; mass 2kg }
joint slide from stand to weight { slide z; at 100mm 0mm 0mm; range -100mm..100mm; speed 1m/s }
rod hanger from stand at 100mm 0mm 100mm to weight at 0mm 0mm 0mm { round 2mm; material 304; force FORCE }
";
const SCENARIO: &str = "scenario hangs for 2s {
at 1s push weight 0N 0N -30N at 100mm 0mm 0mm for 500ms
expect rod hanger 19.5N..19.8N from 500ms to 900ms
expect rod hanger 49N..51N by 1400ms
expect rod hanger ..40N
expect rod hanger ..0N by 2s
}
";

fn machine() -> Made {
    let lever = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lever");
    let of = |path: &str| std::fs::read_to_string(lever.join(path)).unwrap();
    let main = of("hw/main.nhl").replacen("    joint pivot", &format!("{}\n    joint pivot", HANGS.replace("FORCE", "1kN")), 1);
    let main = main.replace("mass 1.2kg", "mass 4kg") + SCENARIO;
    let paths =
        ["nihilo.toml", "hub/nihilo.toml", "hub/hw/main.nhl", "hub/fw/main.c", "tip/nihilo.toml", "tip/hw/main.nhl", "tip/fw/main.c"];
    let rest: Vec<(&str, String)> = paths.iter().map(|p| (*p, of(p))).chain([("hw/main.nhl", main)]).collect();
    made(&written("rod", &rest.iter().map(|(p, t)| (*p, t.as_str())).collect::<Vec<_>>()))
}
static ROD: LazyLock<Made> = LazyLock::new(machine);

/// At rest it bears the weight and half of itself, and while somebody pushes that as well. A push that begins at once takes it to twice
/// as much at most, as every spring.
#[test]
fn a_rod_bears_what_hangs_on_it() {
    let p = ROD.play(&ROD.with("hangs", &[]), Fidelity::Fast, &[]);
    let pulls = &p.motion.rods[0];
    assert_eq!((p.motion.rods.len(), pulls.len(), p.motion.unsolved), (1, p.motion.at.len(), 0));
    let own = std::f64::consts::PI * 1e-6 * 0.1 * 8000.0 / 2.0;
    let weight = (KG + own) * G;
    for (t, is) in [(0.9, weight), (1.45, weight + PUSH), (1.95, weight)] {
        let seen = p.motion.read_at(pulls, t);
        println!("{t} s: {seen} N, by hand {is}");
        assert!((seen / is - 1.0).abs() < 2e-3, "{t} s: {seen} N, by hand {is}");
    }
    let most = pulls.iter().copied().fold(0.0, f64::max);
    assert!((weight + PUSH..weight + 2.0 * PUSH).contains(&most), "{most} N");

    let checks: Vec<(bool, &str)> = p.checks.iter().flatten().map(|c| (c.passed, c.measured.as_str())).collect();
    assert_eq!(checks.iter().map(|c| c.0).collect::<Vec<_>>(), [true, true, false, false], "{checks:?}");
    assert!(checks[2].1.contains(", first ") && matches!(ROD.machine.scenarios[2].expects[2].check, MachineExpectation::Bears { .. }));
}
