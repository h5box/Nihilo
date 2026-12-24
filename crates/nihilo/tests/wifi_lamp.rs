//! `examples/wifi-lamp`: its scenarios on both fidelities, and what the driver of its module has to notice.

use nihilo_ir::{Diag, Fidelity};
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, findings, run_scenario};
use std::path::Path;

/// The errors of a run, with something in the driver replaced.
fn errors(change: Option<(&str, &str)>, scenario: &str) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let mut project = Project::load(&root.join("examples/wifi-lamp")).unwrap();
    project.registry.add_dir(&root.join("registry"));
    if let Some((old, new)) = change {
        let mut package = project.registry.get("radio/esp-at").unwrap().clone();
        let file = package.files.get_mut("esp_at_drv.c").unwrap();
        let text = std::str::from_utf8(file).unwrap().to_string();
        assert_eq!(text.matches(old).count(), 1, "{old}");
        *file = text.replace(old, new).into_bytes().into();
        project.registry.insert(package);
    }
    let compiled = compile(&project);
    assert!(!compiled.diags.0.iter().any(Diag::is_error), "{:?}", compiled.diags);
    let d = compiled.design.unwrap();
    let firmware = build_firmware(&project, &d).unwrap();
    let image = build_with(&project, &d, firmware.as_ref()).unwrap();
    let sc = d.scenarios.iter().find(|s| s.name == scenario).unwrap();
    let played: Vec<_> = [Fidelity::Fast, Fidelity::Exact]
        .map(|fidelity| {
            let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
            run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap()
        })
        .into();
    findings(&d, &played).0.into_iter().filter(Diag::is_error).map(|d| d.message).collect()
}

#[test]
fn it_does_what_its_source_says() {
    assert_eq!(errors(None, "switched"), [""; 0]);
    assert_eq!(errors(None, "gone-and-back"), [""; 0]);
}

/// A driver that overhears that the connection has gone waits for the server for ever.
#[test]
fn a_driver_that_does_not_listen() {
    assert!(!errors(Some((r#"begins(m, "CLOSED")"#, r#"begins(m, "nothing")"#)), "gone-and-back").is_empty());
}
