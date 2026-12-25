//! The board of the brushless joint, `examples/joint24`: round, four layers, 10 A beside a gate driver of half a millimetre.

#[path = "kicad/referee.rs"]
mod referee;

use nihilo_fab::{LayoutOptions, drc, layout};
use nihilo_ir::Diag;
use referee::{Scratch, installed, script};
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
    let l = layout(&d, &LayoutOptions { effort: 2, ..Default::default() }).unwrap();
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
