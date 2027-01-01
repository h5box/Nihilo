//! The board of the brushless joint, `examples/joint24`: round, four layers, 10 A beside a gate driver of half a millimetre.
//! It takes minutes on two processors at most, so it is laid out beside the pairs, which use the others.

use crate::referee::{Scratch, installed, script};
use nihilo_fab::{LayoutOptions, Shown, drc, layout_for};
use nihilo_ir::Diag;
use std::path::Path;

/// Every connection is made, and neither we nor KiCad find an error.
#[test]
fn is_routed_and_kicad_has_nothing_against_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let mut project = nihilo_lang::Project::load(&root.join("examples/joint24")).unwrap();
    project.registry.add_dir(&root.join("registry"));
    let compiled = nihilo_lang::compile(&project);
    assert!(!compiled.diags.0.iter().any(Diag::is_error), "{:?}", compiled.diags);
    let d = compiled.design.unwrap();
    assert_eq!(d.board.coppers().count(), 4);
    // What its scenarios show, rounded up: a plug that is pushed in under voltage, and gates above their supply.
    let volts = [("VIN", 43.0), ("VBUS", 31.0), ("LET", 31.0), ("let_in.VCAP", 56.0), ("LET_GATE", 43.0), ("drv.VCP", 42.0)];
    let gates = ["drv.GHA", "drv.GHB", "drv.GHC"].map(|n| (n, 35.0));
    // A relay that opens under current draws an arc. These two keep 0.8 mm, and the gates only 0.3 mm as before.
    let arcs = [("MOTOR_U", -120.0), ("MOTOR_W", 80.0)];
    let volts =
        volts.into_iter().chain(gates).chain(arcs).map(|(n, v)| (d.net_by_name(n).unwrap_or_else(|| panic!("no net {n}")), v)).collect();
    let shown = Shown { volts, ..Default::default() };
    let l = layout_for(&d, &shown, &LayoutOptions { effort: 1, ..Default::default() }, &mut |_| {}).unwrap();
    assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
    let wrong: Vec<_> = drc(&d, &l).0.into_iter().filter(Diag::is_error).map(|x| x.message).collect();
    assert_eq!(wrong, [""; 0]);
    if !installed() {
        return;
    }
    let scratch = Scratch::new("joint24");
    let file = scratch.export(&d, &l, "joint24");
    let list = scratch.dir.join("boards.txt");
    std::fs::write(&list, format!("{}\n", file.display())).unwrap();
    assert_eq!(script("check.py", &[&list]), serde_json::json!([[]]));
}
