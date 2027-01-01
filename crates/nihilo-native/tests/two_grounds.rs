//! A device with two grounds against the same one whose second ground is a net like any other, which floats. There every voltage lies
//! somewhere, and only what is between two nets of one side means something; with `over FGND` that is what each net has.

use nihilo_ir::{Design, Fidelity, NodeReport};
use nihilo_lang::{Project, Registry, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build, run_scenario};
use std::path::Path;

fn project(source: &str) -> Project {
    let mut p = Project::detached();
    p.registry = Registry::default();
    p.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry"));
    p.overlay.insert("hw/main.nhl".into(), source.into());
    p
}

/// The field side has 24 V of its own, a divider, and a bus whose wire is pulled down there and comes over to the other side; another
/// 5 V come through a converter with two windings.
fn board(two: bool) -> String {
    let (ground, over) = if two { ("ground", "over FGND") } else { ("", "") };
    let supply = |volts: &str| if two { format!("{volts} over FGND") } else { String::new() };
    let (f24, f5) = (supply("24V"), supply("5V"));
    format!(
        "use passive\nuse world/bench-supply\nuse world/bench-load\nuse isolator/iso1540\nuse power/b0505s\n\
         device T {{\n net GND ground\n net V5 5V\n net FGND {ground}\n net F24 {f24}\n net F5 {f5}\n net MID {over}\n\
         net FAR_SDA\n net SDA\n\
         F24 -- upper: Res(3kohm) -- MID -- lower: Res(1kohm) -- FGND\n\
         conv: B0505s\n conv.VIN -- V5\n conv.GND -- GND\n conv.VOUT -- F5\n conv.GND_OUT -- FGND\n F5 -- draws: Res(100ohm) -- FGND\n\
         iso: Iso1540dr\n iso.VCC1 -- F5\n iso.GND1 -- FGND\n iso.VCC2 -- V5\n iso.GND2 -- GND\n\
         iso.SDA1 -- FAR_SDA -- near1: Res(2.2kohm) -- F5\n iso.SDA2 -- SDA -- near2: Res(2.2kohm) -- V5\n\
         iso.SCL1 -- near3: Res(2.2kohm) -- F5\n iso.SCL2 -- near4: Res(2.2kohm) -- V5\n\
         harness {{\n v5: BenchSupply\n v5.P -- V5\n v5.N -- GND\n v24: BenchSupply\n v24.P -- F24\n v24.N -- FGND\n\
         pull: BenchLoad\n pull.P -- FAR_SDA\n pull.N -- FGND\n }}\n board {{ test-points none }}\n}}\n\
         scenario low for 20ms {{ set v5.volts 5V; set v24.volts 24V; at 5ms set pull.shorted 1 }}\n\
         scenario high for 20ms {{ set v5.volts 5V; set v24.volts 24V; set pull.shorted 0 }}\n"
    )
}

fn design(p: &Project) -> Design {
    let c = compile(p);
    c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0))
}

fn runs(source: &str, fidelity: Fidelity) -> (Design, Vec<NodeReport>) {
    let p = project(source);
    let d = design(&p);
    let image = build(&p, &d).unwrap();
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
    let all = d.scenarios.iter().map(|sc| run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap().nodes[0].clone()).collect();
    (d, all)
}

fn volts(d: &Design, n: &NodeReport, net: &str) -> f64 {
    n.nets[d.net_by_name(net).unwrap()].final_volts
}

#[test]
fn every_net_has_the_voltage_against_its_own_ground() {
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        let (two, tied) = runs(&board(true), fidelity);
        let (one, floats) = runs(&board(false), fidelity);
        let fgnd = two.net_by_name("FGND").unwrap();
        assert!(two.is_zero(fgnd) && !one.is_zero(one.net_by_name("FGND").unwrap()));
        for (t, f) in tied.iter().zip(&floats) {
            for net in ["V5", "SDA", "F24", "MID", "F5", "FAR_SDA"] {
                let far = two.ground_of(two.net_by_name(net).unwrap()) == fgnd;
                let (is, should) = (volts(&two, t, net), volts(&one, f, net) - if far { volts(&one, f, "FGND") } else { 0.0 });
                println!("{fidelity:?} {net}: {is:.4} V, {should:.4} V");
                assert!((is - should).abs() < 2e-3, "{fidelity:?} {net}: {is} V, not {should} V");
            }
            // 24 V over 3 k and 1 k, whatever the other side does.
            assert!((volts(&two, t, "MID") - 6.0).abs() < 1e-2);
        }
        assert!(volts(&two, &tied[0], "SDA") < 0.1 && volts(&two, &tied[1], "SDA") > 4.9);
    }
}
