//! The mean of a bridge laid beside its pulses, and both beside the formulas of a step-down converter.

mod fake;

use nihilo_ir::{Action, Fidelity, SimReport};
use nihilo_lang::{Package, Project, compile};
use nihilo_native::{Overload, RunOptions, Session, SessionOptions, build, overloads, run_scenario, windows};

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

/// A part, what it has too much of, and how much.
type Beyond = Vec<(String, &'static str, f64)>;

/// 24 V to 5 V and 2 A with the diode of the converter on the board: what is beyond a rating by the mean of the pulses, and
/// what only the pulses say.
fn with_diode(diode: &str, beside: &str, load: &str) -> [Beyond; 2] {
    let mut p = Project::detached();
    let source = format!(
        "use passive, power/lmr16030, diode/b5819w, diode/schottky, model/converter, world/bench-supply, world/bench-load\n\
         part Coil {{\n class harness\n pin 1 A passive\n pin 2 B passive\n model {{ inductor l A B henries 10uH dcr 20mohm }}\n}}\n\
         device Buck {{\n net VIN 24V\n net VOUT 5V\n net SW\n net BOOT\n net FB\n net RT\n net GND ground\n\
         u: Lmr16030; u.VIN -- VIN; u.GND -- GND; u.EP -- GND; u.SW -- SW; u.BOOT -- BOOT; u.FB -- FB; u.EN -- VIN; u.RT_SYNC -- RT\n\
         VIN -- cin: Cap(10uF, volts: 50V) -- GND\n VOUT -- c1: Cap(22uF, volts: 25V) -- GND\n VOUT -- c2: Cap(22uF, volts: 25V) -- GND\n\
         SW -- cb: Cap(100nF) -- BOOT\n VOUT -- up: Res(100k) -- FB -- low: Res(18k) -- GND\n RT -- rt: Res(49.9k) -- GND\n\
         catch: {diode}; catch.K -- SW; catch.A -- GND\n {beside}\n\
         harness {{ psu: BenchSupply; psu.P -- VIN; psu.N -- GND; coil: Coil; coil.A -- SW; coil.B -- VOUT; \
         load: BenchLoad; load.P -- VOUT; load.N -- GND }}\n}}\n\
         scenario works for 40ms {{\n set psu.volts 24V over 1ms\n {load}\n}}\n"
    );
    p.overlay.insert(p.manifest.device.hardware.clone(), source);
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let image = build(&p, &d).unwrap_or_else(|e| panic!("{e:?}"));
    let sc = &d.scenarios[0];
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fine, nodes: sc.nodes, chain: sc.chain }).unwrap();
    let run: SimReport = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap();
    let seen = windows(&image, &d, sc, &|_| Ok(())).unwrap();
    let told = |o: Overload| (o.subject, o.what, o.value);
    [overloads(&d, &run.nodes[0]).into_iter().map(told).collect(), seen.iter().flat_map(|w| w.beyond(&d, &run)).map(told).collect()]
}

/// A diode for 1 A gets (1 - 5 / 24) x 2 A = 1.58 A, and the mean knows.
#[test]
fn a_diode_that_the_mean_burns() {
    let steady = "at 5ms set load.amps 2A over 1ms";
    let [known, more] = with_diode("B5819w", "", steady);
    println!("{known:?} {more:?}");
    let amps = known.iter().find(|(who, what, _)| who == "catch" && *what == "average current").expect("1.6 A through a diode for 1 A").2;
    // It flows for 34.5 of the 40 ms.
    let want = (1.0 - 5.0 / 24.0) * 2.0 * 34.5 / 40.0;
    assert!((amps - want).abs() < 0.05 * want, "{amps} A, not {want} A");
    assert!(known.iter().any(|(who, what, _)| who == "catch" && *what == "heat"), "{known:?}");
    assert_eq!(with_diode("Schottky(3A)", "", steady), [vec![], vec![]]);
    // For 2 ms of 40 it bears that: no word of heat.
    let short = with_diode("B5819w", "", "at 5ms set load.amps 2A over 1ms\n at 8ms set load.amps 0.1A");
    assert!(short.iter().flatten().all(|(_, what, _)| what.starts_with("peak")), "{short:?}");
}

/// Each edge charges or empties 1 nF through the resistor of a snubber, which gets C V2 / 2 = 0.29 uJ of it, whatever its
/// ohms: 0.29 W at 500 kHz, for a resistor of 0.1 W. The mean has no edges.
#[test]
fn a_resistor_that_only_pulses_burn() {
    let beside = "net MID\n SW -- damp: Res(100ohm) -- MID -- small: Cap(1nF, volts: 50V) -- GND\n";
    let [known, more] = with_diode("Schottky(3A)", beside, "at 5ms set load.amps 2A over 1ms");
    println!("{known:?} {more:?}");
    assert!(known.is_empty(), "{known:?}");
    let heat = more.iter().filter(|(who, what, _)| who == "damp" && *what == "heat").map(|(_, _, watts)| *watts);
    let watts = heat.reduce(f64::max).expect("0.29 W in a resistor for 0.1 W");
    // What one stretch shows counts for the scenario by the square of what the supply gives in both, and the load is there
    // for 34.5 of the 40 ms.
    let want = 1e-9 * 24.0 * 24.0 * 500e3 * f64::powi(34.5 / 40.0, 2);
    assert!((watts - want).abs() < 0.1 * want, "{watts} W, not {want} W");
}

/// While the converter comes up a capacitor beside it is charged through a resistor: 10 uF x (24 V)2 / 2 = 2.9 mJ, once. Over
/// the scenario that is less than its 0.1 W, in the stretch that is looked at pulse by pulse ten times as much, and by the
/// mean of the pulses just as much: nothing that they do.
#[test]
fn what_happens_once_is_not_the_pulses() {
    let beside = "net LATE\n net FULL\n LATE -- fills: Res(47) -- FULL -- store: Cap(10uF, volts: 50V) -- GND\n \
                  harness { late: BenchSupply; late.P -- LATE; late.N -- GND }\n";
    let found = with_diode("Schottky(3A)", beside, "at 4ms set late.volts 24V over 0.1ms\n at 5ms set load.amps 2A over 1ms");
    assert_eq!(found, [vec![], vec![]]);
}

/// At a small current the IP2326 steps up in groups of periods with pauses between them. The mean of its pulses is the mean of these as well:
/// it takes and gives what the pulses do, and as nothing moves any more it looks once in a millisecond, not in every one of its 500 periods.
#[test]
fn a_charger_that_has_found_its_current() {
    let p = fake::copied("../../registry/battery/ip2326/test");
    let d = fake::compile(&p);
    let mut sc = fake::scenario(&d, "three").clone();
    sc.expects.clear();
    sc.duration = 40e-3;
    // 90 kV / 225 kohm = 0.4 A.
    for s in &mut sc.steps {
        if let Action::Set { stimulus, value, .. } = &mut s.action
            && *value == 90e3
        {
            assert_eq!(stimulus, "ohms");
            *value = 225e3;
        }
    }
    let image = build(&p, &d).unwrap_or_else(|e| panic!("{e:?}"));
    let play = |fidelity| {
        let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
        s.begin(&d, &sc, &RunOptions::default()).unwrap();
        s.run_until(20e-3).unwrap();
        s.reset_stats().unwrap();
        let before = s.worked().unwrap().0;
        s.run_until(40e-3).unwrap();
        let work = s.worked().unwrap().0 - before;
        let n = s.report().unwrap().swap_remove(0);
        // What comes out of the source for good: between two groups its cable swings with the capacitors, and `avg_amps` counts what goes back, too.
        let source = d.part_by_path("source").unwrap();
        let ohms = d.parts[source].elements[0].params["ohms"];
        let set = s.stimuli(0).unwrap().iter().find(|(p, def, _)| *p == source && def.name == "volts").unwrap().2;
        let amps = (set - n.nets[d.net_by_name("PORT").unwrap()].avg_volts) / ohms;
        (amps, n.parts[d.part_by_path("pack").unwrap()].avg_amps, work)
    };
    let (mean, pulses) = (play(Fidelity::Fast), play(Fidelity::Exact));
    println!("source, pack, work: {mean:?}, by its pulses {pulses:?}");
    assert!((mean.1 - 0.4).abs() < 0.01, "{mean:?}");
    assert!((mean.0 / pulses.0 - 1.0).abs() < 0.03 && (mean.1 / pulses.1 - 1.0).abs() < 0.02, "{mean:?} {pulses:?}");
    assert!(mean.2 < 0.01 * pulses.2, "{mean:?} {pulses:?}");
}
