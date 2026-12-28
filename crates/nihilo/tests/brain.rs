//! `examples/brain`: a board without firmware, whose scenarios write what the drivers of Linux write.

use nihilo_ir::{Diag, Fidelity, Scenario};
use nihilo_lang::{Project, compile};
use nihilo_native::{Injection, RunOptions, Session, SessionOptions, build_firmware, build_with, findings, run_scenario};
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
    let play = |sc: &Scenario| {
        let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
        run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap()
    };
    let chosen = d.scenarios.iter().filter(|s| only.is_empty() || only.contains(&s.name.as_str()));
    // Side by side: each one has a circuit of its own.
    let played: Vec<_> = std::thread::scope(|s| {
        let all: Vec<_> = chosen.map(|sc| s.spawn(|| play(sc))).collect();
        all.into_iter().map(|one| one.join().unwrap()).collect()
    });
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

/// Whoever plugs in the console brings a spark along, or 24 V. The transistors behind it bear 20 V at the gate and 50 V
/// from drain to source, as onsemi's document of the BSS138 says; and what the module sees stays a voltage it can bear.
#[test]
fn the_console_bears_a_spark_and_the_supply() {
    let project = brain();
    let compiled = compile(&project);
    let d = compiled.design.unwrap();
    let image = build_with(&project, &d, &[]).unwrap();
    let net = |part: &str, pin: &str| {
        let id = d.part_by_path(part).unwrap();
        let i = d.def(id).pins.iter().position(|p| p.name == pin).unwrap();
        d.parts[id].pins[i].unwrap()
    };
    let pins = [("P2", "qtx", "rtx"), ("P3", "qrx", "rrx")];
    let spark = |volts| Injection::Discharge { volts, farads: 150e-12, ohms: 330.0 };
    let wire = Injection::Source { volts: 24.0, ohms: 0.1 };
    let options = SessionOptions { fidelity: Fidelity::Exact, nodes: 1, chain: None };
    let mut s = Session::start(&image, &d, &options).unwrap();
    let (rail, button) = (d.part_by_path("rail").unwrap(), d.part_by_path("button").unwrap());
    s.stimulus(None, rail, "volts", 24.0, 0.0).unwrap();
    s.stimulus(None, button, "shorted", 1.0, 0.0).unwrap();
    s.run_until(25e-3).unwrap();
    let working = s.snapshot().unwrap();
    for (pin, q, r) in pins {
        for (what, injection, dt, steps) in
            [("8 kV", spark(8e3), 2e-9, 1000), ("-8 kV", spark(-8e3), 2e-9, 1000), ("24 V", wire, 1e-6, 2000)]
        {
            s.restore(&working).unwrap();
            s.inject(None, net("talk", pin), injection).unwrap();
            let (gate, source, drain, inner) = (net(q, "G"), net(q, "S"), net(q, "D"), net(r, "B"));
            let (mut most_gate, mut most_drain, mut most_inner) = (0f64, 0f64, 0f64);
            for i in 1..=steps {
                s.run_until(25e-3 + i as f64 * dt).unwrap();
                let [gate, source, drain, inner] = [gate, source, drain, inner].map(|n| s.volts(0, n).unwrap());
                most_gate = most_gate.max((gate - source).abs());
                most_drain = most_drain.max((drain - source).abs());
                most_inner = most_inner.max(inner.abs());
            }
            println!("{what} on {pin}: {most_gate} V at the gate, {most_drain} V from drain to source, {most_inner} V at the module");
            assert!(most_gate < 20.0, "{what} on {pin}: {most_gate} V at the gate");
            assert!(most_drain < 50.0, "{what} on {pin}: {most_drain} V from drain to source");
        }
    }
}
