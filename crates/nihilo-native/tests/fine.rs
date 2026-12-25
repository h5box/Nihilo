//! What reads microvolts gets them: converters of 24 bits behind a bridge, and beside a shunt.

use nihilo_ir::*;
use nihilo_lang::{Package, Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build, findings, run_scenario};
use std::path::PathBuf;

const FIDELITIES: [Fidelity; 2] = [Fidelity::Fast, Fidelity::Exact];

fn project(name: &str) -> Project {
    Project::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fine").join(name)).unwrap_or_else(|e| panic!("{e:?}"))
}

/// What the terminal reads, line by line.
fn said(p: &Project, fidelity: Fidelity) -> Vec<(f64, String)> {
    let c = compile(p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let image = build(p, &d).unwrap_or_else(|e| panic!("{e:?}"));
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
    let r = run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let n = &r.nodes[0];
    n.lines["term"].iter().copied().zip(n.consoles["term"].lines().map(str::to_string)).collect()
}

/// A gram is a microvolt. While nets were solved to a millivolt, 500, 502, 1000, 500 and 0 g were 503, 503,
/// 998, 482 and -12.
#[test]
fn a_kitchen_scale() {
    let p = project("scale");
    for fidelity in FIDELITIES {
        let all = said(&p, fidelity);
        // One line in 0.4 s: the last before the next weight has nothing of the one before.
        let at = |end: f64| all.iter().rfind(|(t, _)| *t < end).map(|(_, text)| text.parse::<f64>().unwrap()).unwrap();
        let seen = [2.0, 4.0, 6.0, 8.0, 10.0].map(at);
        println!("{fidelity:?}: {seen:?}");
        for (g, wanted) in seen.into_iter().zip([500.0, 502.0, 1000.0, 500.0, 0.0]) {
            assert!((g - wanted).abs() <= 1.0, "{fidelity:?}: {seen:?}");
        }
        assert!(seen[1] > seen[0], "{fidelity:?}: 2 g more are seen: {seen:?}");
    }
}

/// 12 V behind 50 mohm on VIN, two more supplies S and L, and an eye that tells `fine` on nets P and N apart and brings the rest
/// of the circuit along.
fn bench(fine: &str, model: &str) -> (Session, Design) {
    bench_at(fine, model, Fidelity::Fast)
}
fn bench_at(fine: &str, model: &str, fidelity: Fidelity) -> (Session, Design) {
    let mut p = Project::detached();
    let eye = format!(
        "package \"1.0.0\"\npart Eye {{\n class harness\n pin 1 VIN passive\n pin 2 G passive\n pin 3 P analog resolution {fine}\n \
         pin 4 N analog resolution {fine}\n pin 5 S passive\n pin 6 L passive\n stimulus drain 12kohm 1ohm..1Mohm \"what it draws\"\n model {{ {model} }}\n}}\n"
    );
    p.registry.insert(Package { path: "lab/eye".into(), files: [("package.nhl".to_string(), eye.into_bytes().into())].into() });
    let source = "use lab/eye\nuse world/bench-supply\ndevice X {\n net VIN 12V\n net GND ground\n net P\n net N\n net S 12V\n net L 12V\n \
                  harness { supply: BenchSupply; supply.P -- VIN; supply.N -- GND; eye: Eye; eye.VIN -- VIN; eye.G -- GND; \
                  eye.P -- P; eye.N -- N; eye.S -- S; eye.L -- L }\n}\nscenario still for 300ms { set supply.volts 12V }\n\
                  scenario moves for 300ms {\n set supply.volts 12V\n at 200ms set eye.drain 900ohm\n}\n";
    p.overlay.insert(p.manifest.device.hardware.clone(), source.into());
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let image = build(&p, &d).unwrap_or_else(|e| panic!("{e:?}"));
    (Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap(), d)
}

fn volts(s: &mut Session, d: &Design, net: &str) -> f64 {
    s.volts(0, d.net_by_name(net).unwrap()).unwrap()
}

/// The voltage of a shunt is the current through it times its resistance, whatever load comes and goes.
#[test]
fn a_shunt_in_the_supply() {
    let (mut s, d) = bench(
        "78nV",
        "resistor link VIN P ohms 1mohm; resistor shunt P N ohms 10mohm; capacitor c N G farads 100uF; resistor load N G ohms 1200ohm",
    );
    let part = |path: &str| d.part_by_path(path).unwrap();
    s.stimulus(None, part("supply"), "volts", 12.0, 5e-3).unwrap();
    s.run_until(0.2).unwrap();
    for ohms in [1200.0, 12.0, 6.0, 12.01, 600.0, 1201.0, 1e5] {
        s.param(None, part("eye"), "load", "ohms", ohms).unwrap();
        s.run_until(s.now() + 0.05).unwrap();
        let (p, n) = (volts(&mut s, &d, "P"), volts(&mut s, &d, "N"));
        let wanted = n / ohms * 10e-3;
        println!("{ohms} ohm: {:.4} uV, wanted {:.4} uV", (p - n) * 1e6, wanted * 1e6);
        assert!((p - n - wanted).abs() < 78e-9 + 1e-4 * wanted, "{ohms} ohm: {} V, wanted {wanted} V", p - n);
    }
}

/// Four times 1 kohm, of which one bends by 1 mV/V, and 1 nF between the inputs of a converter that
/// tells 27 nV apart (CS1237): by the formula of the bridge, in steps of 500 g and of 2 g of 1 kg.
#[test]
fn a_bridge_of_one_kilohm() {
    let model = "resistor a VIN P ohms 1kohm; resistor b P G ohms drain; resistor c VIN N ohms 1kohm; resistor d N G ohms 1kohm; \
                 capacitor f P N farads 1nF";
    for fidelity in FIDELITIES {
        let (mut s, d) = bench_at("27nV", model, fidelity);
        let part = |path: &str| d.part_by_path(path).unwrap();
        s.stimulus(None, part("supply"), "volts", 12.0, 5e-3).unwrap();
        for grams in [500.0, 502.0, 500.0, 1000.0, 998.0, 0.0, 2.0] {
            // 1 mV/V at 1 kg: one arm alone has to give four times what each of four would.
            let ohms = 1e3 * (1.0 + 4e-3 * grams / 1e3);
            s.stimulus(None, part("eye"), "drain", ohms, 0.0).unwrap();
            s.run_until(s.now() + 0.05).unwrap();
            let vin = volts(&mut s, &d, "VIN");
            let (seen, wanted) = (volts(&mut s, &d, "P") - volts(&mut s, &d, "N"), vin * (ohms / (ohms + 1e3) - 0.5));
            println!("{fidelity:?} {grams} g: {:.3} uV, {:.3} by the formula", seen * 1e6, wanted * 1e6);
            assert!((seen - wanted).abs() < 27e-9, "{fidelity:?} {grams} g: {seen:e} V, not {wanted:e} V");
        }
    }
}

/// One net of a divider: it follows its supply, which every load moves by less than a millivolt.
#[test]
fn a_divider_on_a_loaded_supply() {
    let (mut s, d) = bench(
        "7.8uV",
        "resistor top VIN P ohms 90kohm; resistor low P G ohms 10kohm; capacitor c P G farads 10nF; resistor short N G ohms 1kohm; resistor load VIN G ohms 12kohm",
    );
    let part = |path: &str| d.part_by_path(path).unwrap();
    s.stimulus(None, part("supply"), "volts", 12.0, 5e-3).unwrap();
    s.run_until(0.2).unwrap();
    for ohms in [12e3, 6e3, 1200.0, 1000.0, 1200.0, 3e3, 12e3] {
        s.param(None, part("eye"), "load", "ohms", ohms).unwrap();
        s.run_until(s.now() + 0.05).unwrap();
        // 50 mohm in the supply.
        let wanted = 1.2 / (1.0 + 0.05 * (1.0 / ohms + 1e-5));
        let p = volts(&mut s, &d, "P");
        println!("{ohms} ohm: {p:.7} V, wanted {wanted:.7} V");
        assert!((p - wanted).abs() < 7.8e-6, "{ohms} ohm: {p} V, wanted {wanted} V");
    }
}

/// The same while the supply never rests: a load that comes and goes a thousand times a second.
#[test]
fn a_divider_on_a_supply_that_moves() {
    let (mut s, d) = bench(
        "7.8uV",
        "resistor top VIN P ohms 90kohm; resistor low P G ohms 10kohm; resistor short N G ohms 1kohm; resistor load VIN G ohms 12kohm; capacitor c VIN G farads 1mF",
    );
    let part = |path: &str| d.part_by_path(path).unwrap();
    s.stimulus(None, part("supply"), "volts", 12.0, 5e-3).unwrap();
    s.run_until(0.2).unwrap();
    let mut worst: f64 = 0.0;
    for i in 0..400 {
        s.param(None, part("eye"), "load", "ohms", [12e3, 1200.0, 2e3, 900.0][i % 4]).unwrap();
        for _ in 0..7 {
            s.run_until(s.now() + 17e-6).unwrap();
            worst = worst.max((volts(&mut s, &d, "P") - volts(&mut s, &d, "VIN") / 10.0).abs());
        }
    }
    println!("worst {:.3} uV", worst * 1e6);
    assert!(worst < 7.8e-6, "{worst} V");
}

/// Where a net is not known as well as the pin reads it, somebody has to be told, and nobody else.
#[test]
fn what_is_not_computed_is_told() {
    let alone = "resistor top VIN P ohms 10kohm; resistor low P G ohms 10kohm; resistor short N G ohms 1kohm; \
                 resistor load VIN G ohms drain; capacitor c VIN G farads 1mF";
    let divider = "resistor top VIN mid ohms 10kohm; resistor low mid G ohms 10kohm; resistor in mid P ohms 1kohm; resistor short N G ohms 1kohm; \
                   resistor load VIN G ohms drain; capacitor c VIN G farads 1mF";
    let bridge = "resistor a VIN P ohms 1000ohm; resistor b P G ohms 1001ohm; resistor e VIN N ohms 1000ohm; \
                  resistor f N G ohms 1000ohm; resistor load VIN G ohms drain; capacitor c VIN G farads 1mF";
    for (fine, model, moves, wanted) in [
        ("7.8uV", alone, true, 0),
        ("7.8uV", divider, true, 1),
        ("7.8uV", divider, false, 0),
        ("40uV", divider, true, 0),
        ("50nV", bridge, true, 0),
    ] {
        let (mut s, d) = bench(fine, model);
        let sc = d.scenarios.iter().find(|sc| sc.name == if moves { "moves" } else { "still" }).unwrap();
        let r = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap();
        let found: Vec<_> = findings(&d, &[r]).0.into_iter().filter(|x| x.code == "S025").map(|x| x.message).collect();
        assert_eq!(found.len(), wanted, "{fine} {model}: {found:?}");
        if wanted > 0 {
            assert!(found[0].starts_with("eye.P tells 7.8uV apart, and its net is only computed to 25uV while VIN moves"), "{found:?}");
        }
    }
}

/// A shunt between two supplies, 10 ohm before each input of what looks at it, and a leak so small that
/// the common voltage takes seconds to climb. The two inputs must not hear of that one after the other:
/// S lies between supplies, switch here and diode there, and is solved with them, as P behind it is; N is not.
/// 0.5 mV between them are 250 mA at 2 mohm: a board took that for a dead transistor and never started.
#[test]
fn two_pins_that_belong_together() {
    let model = "switch off VIN S ron 1mohm roff 20Mohm closed 0; resistor shunt S L ohms 2mohm; diode back L S is 1nA n 1 rs 10mohm; capacitor big L G farads 1uF; \
                 resistor pp S P ohms 22ohm; resistor pn L N ohms 22ohm; resistor load VIN G ohms drain";
    for fidelity in FIDELITIES {
        let (mut s, d) = bench_at("2.5uV", model, fidelity);
        s.stimulus(None, d.part_by_path("supply").unwrap(), "volts", 12.0, 5e-3).unwrap();
        let (mut worst, mut last): (f64, f64) = (0.0, 0.0);
        for _ in 0..2000 {
            s.run_until(s.now() + 0.71e-3).unwrap();
            let (p, n) = (volts(&mut s, &d, "P"), volts(&mut s, &d, "N"));
            worst = worst.max((p - n).abs());
            last = n;
        }
        println!("{fidelity:?}: {last} V, worst {:.3} uV", worst * 1e6);
        assert!(last > 0.5, "it does not climb");
        assert!(worst < 2.5e-6, "{fidelity:?}: {worst} V");
    }
}

/// A shunt between supplies which a load moves without end, by the current through it. What two pins tell
/// apart is no reason to solve all supplies as finely: the arm board got ten times slower by that.
#[test]
fn a_shunt_between_supplies() {
    let model = "switch on VIN S ron 10mohm roff 1Gohm closed 1; resistor shunt S L ohms 2mohm; diode back L S is 1nA n 1 rs 10mohm; capacitor big L G farads 1mF esr 10mohm; \
                 resistor pp S P ohms 22ohm; resistor pn L N ohms 22ohm; resistor load L G ohms drain";
    let (mut s, d) = bench("2.5uV", model);
    let eye = d.part_by_path("eye").unwrap();
    s.stimulus(None, d.part_by_path("supply").unwrap(), "volts", 12.0, 5e-3).unwrap();
    s.run_until(0.1).unwrap();
    for ohms in [12e3, 6.0, 12.0, 1200.0, 3.0, 12e3] {
        s.stimulus(None, eye, "drain", ohms, 0.0).unwrap();
        s.run_until(s.now() + 0.05).unwrap();
        let (p, n) = (volts(&mut s, &d, "P"), volts(&mut s, &d, "N"));
        let wanted = volts(&mut s, &d, "L") / ohms * 2e-3;
        println!("{ohms} ohm: {:.3} uV, wanted {:.3} uV", (p - n) * 1e6, wanted * 1e6);
        assert!((p - n - wanted).abs() < 2.5e-6, "{ohms} ohm: {} V, wanted {wanted} V", p - n);
    }
}
