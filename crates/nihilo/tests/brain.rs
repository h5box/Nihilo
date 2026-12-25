//! `examples/brain`: a board without firmware, whose scenarios write what the drivers of Linux write.

use nihilo_ir::{Diag, Fidelity};
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, findings, run_scenario};
use std::path::Path;

fn brain() -> Project {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let mut project = Project::load(&root.join("examples/brain")).unwrap();
    project.registry.add_dir(&root.join("registry"));
    project
}

/// The errors of all scenarios, by their code.
fn errors(project: &Project, fidelity: Fidelity, only: &[&str]) -> Vec<(String, String)> {
    let compiled = compile(project);
    assert!(!compiled.diags.0.iter().any(Diag::is_error), "{:?}", compiled.diags);
    let d = compiled.design.unwrap();
    assert!(d.firmware.is_empty());
    let mut found = nihilo_check::check(&d).0;
    let firmware = build_firmware(project, &d).unwrap();
    let image = build_with(project, &d, firmware.as_ref()).unwrap();
    let play = |sc| {
        let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
        run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap()
    };
    let chosen = d.scenarios.iter().filter(|s| only.is_empty() || only.contains(&s.name.as_str()));
    let played: Vec<_> = chosen.map(play).collect();
    assert_eq!(played.len(), if only.is_empty() { 8 } else { only.len() });
    found.extend(findings(&d, &played).0);
    found.into_iter().filter(Diag::is_error).map(|d| (d.code, d.message)).collect()
}

#[test]
fn it_does_what_its_source_says() {
    assert_eq!(errors(&brain(), Fidelity::Fast, &[]), []);
    // The converter takes a minute for each; `nihilo fab` plays them all this way.
    assert_eq!(errors(&brain(), Fidelity::Exact, &["wakes", "stops", "overruled"]), []);
}

/// With the two wires of one bus crossed at its plug nothing arrives there, and the other goes on.
#[test]
fn a_crossed_bus_is_noticed() {
    let mut project = brain();
    let source = std::fs::read_to_string(project.root.join("hw/main.nhl")).unwrap();
    let mut crossed = source.clone();
    for (old, new) in [("legs.H -- left.plug.P1", "legs.H -- left.plug.P2"), ("legs.L -- left.plug.P2", "legs.L -- left.plug.P1")] {
        assert_eq!(source.matches(old).count(), 1, "{old}");
        crossed = crossed.replace(old, new);
    }
    project.overlay.insert("hw/main.nhl".into(), crossed);
    let found = errors(&project, Fidelity::Fast, &[]);
    assert!(found.iter().any(|(_, text)| text.contains("legs")), "{found:?}");
    assert!(!found.iter().any(|(_, text)| text.contains("arms")), "{found:?}");
}
