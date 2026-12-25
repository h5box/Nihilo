//! The mean of a bridge laid beside its pulses, and both beside the formulas of a step-down converter.

use nihilo_lang::{Package, Project, compile};
use nihilo_native::{build, windows};

const VOLTS: f64 = 12.0;
const SHARE: f64 = 0.4;
const HERTZ: f64 = 200e3;
const HENRIES: f64 = 22e-6;
const FARADS: f64 = 47e-6;
const ESR: f64 = 5e-3;
/// Of either switch.
const RON: f64 = 20e-3;
const LOAD: f64 = 2.4;

/// A bridge whose share stands still, its coil, capacitor and load. The load comes slowly, so that nothing rings.
#[test]
fn a_step_down_converter() {
    let mut p = Project::detached();
    let mut part = |name: &str, text: String| {
        let text = format!("package \"1.0.0\"\npart {name} {{\n class harness\n {text}\n}}\n");
        let path = format!("lab/{}", name.to_lowercase());
        p.registry.insert(Package { path, files: [("package.nhl".to_string(), text.into_bytes().into())].into() });
    };
    part(
        "Stage",
        format!(
            "pin 1 VIN passive\n pin 2 HALF passive\n pin 3 G passive\n \
             model {{ capacitor c VIN G farads 200uF esr 1mohm; bridge stage VIN HALF G duty {SHARE} hertz {HERTZ} ron_high {RON} ron_low {RON} }}"
        ),
    );
    part(
        "Rest",
        format!(
            "pin 1 HALF passive\n pin 2 OUT passive\n pin 3 G passive\n stimulus drain 240ohm 1ohm..1Mohm \"what it draws\"\n \
             model {{ inductor l HALF OUT henries {HENRIES} dcr 1mohm; capacitor c OUT G farads {FARADS} esr {ESR}; resistor load OUT G ohms drain }}"
        ),
    );
    let source = "use lab/stage\nuse lab/rest\nuse world/bench-supply\ndevice X {\n net VIN 12V\n net OUT 4.8V\n net HALF\n net GND ground\n \
                  harness { supply: BenchSupply; supply.P -- VIN; supply.N -- GND; q: Stage; q.VIN -- VIN; q.HALF -- HALF; q.G -- GND; \
                  rest: Rest; rest.HALF -- HALF; rest.OUT -- OUT; rest.G -- GND }\n}\nscenario works for 400ms {\n set supply.volts 12V over 10ms\n \
                  at 20ms set rest.drain 3ohm over 20ms\n at 45ms set rest.drain 2.4ohm over 200ms\n}\n";
    p.overlay.insert(p.manifest.device.hardware.clone(), source.into());
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let image = build(&p, &d).unwrap_or_else(|e| panic!("{e:?}"));
    let seen = windows(&image, &d, &d.scenarios[0], &|_| Ok(())).unwrap();
    println!("{seen:?}");
    let w = seen.last().unwrap();
    assert!(w.at > 30e-3, "with the load, not before");

    // Neither resistance takes much: the current of the load, and the triangle of the coil on top of it.
    let volts = VOLTS * SHARE * LOAD / (LOAD + RON + 1e-3);
    let amps = volts / LOAD;
    let ripple = VOLTS * SHARE * (1.0 - SHARE) / (HENRIES * HERTZ);
    let out = w.nets.iter().position(|(n, _)| *n == d.net_by_name("OUT").unwrap()).unwrap();
    for v in w.nets[out].1 {
        assert!((v - volts).abs() < 0.01 * volts, "{v} V, not {volts} V");
    }
    // What the capacitor and its resistance make of the triangle lies a quarter of a period apart.
    let (charge, across) = (ripple / (8.0 * HERTZ * FARADS), ripple * ESR);
    let [still, moves] = w.swing[out];
    assert!(moves > charge && moves < 1.1 * (charge + across), "{moves} V from low to high, wanted {charge} V to {} V", charge + across);
    assert!(still < 0.5 * moves, "the mean has no ripple: {still} V beside {moves} V");
    // The switches heat with the square of the current, the triangle among it.
    let heat = RON * (amps * amps + ripple * ripple / 12.0);
    println!("{volts:.4} V, {amps:.4} A, ripple {ripple:.4} A, {charge:.5} V and {across:.5} V, switches {heat:.4} W");
    let (part, watts) = w.heat.unwrap();
    println!("{} {watts:?}", d.parts[part].path);
    assert_eq!(d.parts[part].path, "q");
    for w in watts {
        assert!((w - heat).abs() < 0.01 * heat, "{w} W, not {heat} W");
    }
}
