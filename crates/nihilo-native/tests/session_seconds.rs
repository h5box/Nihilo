//! What a part has to bear for a few seconds does not depend on how long the scenario goes on.

mod fake;

use nihilo_ir::NodeReport;
use nihilo_native::{Image, RunOptions, findings, run_scenario};

const DEVICE: &str = r#"
use passive
use world/usb-host
device Heater {
    net VBUS 5V
    net GND ground
    VBUS -- r: Res(1k) -- GND
    harness { host: UsbHost }
    host.VBUS -- VBUS
    host.GND -- GND
    host.CC1 -- rcc: Res(5.1k) -- GND
}
scenario brief for 5s { at 1500ms pulse host.volts 12V for 3s }
scenario long for 60s { at 1500ms pulse host.volts 12V for 3s }
"#;

#[test]
fn a_short_overload_in_a_long_scenario() {
    let p = fake::project(DEVICE);
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    for sc in &d.scenarios {
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        let load = r.nodes[0].parts[d.part_by_path("r").unwrap()];
        assert!((load.second_watts - 0.144).abs() < 0.002, "{}: {load:?}", sc.name);
        assert!((load.second_amps - 0.012).abs() < 0.0002, "{}: {load:?}", sc.name);
        let found = findings(&d, &[r]);
        assert!(found.0.iter().any(|x| x.code == "S003" && x.message.starts_with("r: heat of 14")), "{}: {found:?}", sc.name);
    }
}

const PLUG: &str = r#"
use diode/m7
use passive
use world/usb-host
device Plug {
    net VBUS 5V
    net VIN 4.5V
    net GND ground
    VBUS -- d: M7 -- VIN
    VIN -- c: Cap(10uF) -- GND
    VIN -- r: Res(1k) -- GND
    harness { host: UsbHost }
    host.VBUS -- VBUS
    host.GND -- GND
    host.CC1 -- rcc: Res(5.1k) -- GND
}
scenario plugs for 1s { }
"#;

/// What a capacitor takes through a resistance `R` from a supply of `U` leaves `C U^2 / 2` there, whatever `R` is:
/// the integral of the square of the current is `C U^2 / 2R`. The heat of the diode tells no less.
#[test]
fn a_diode_bears_the_capacitor_behind_it() {
    let p = fake::project(PLUG);
    let mut d = fake::compile(&p);
    let (part, c) = (d.part_by_path("d").unwrap(), d.part_by_path("c").unwrap());
    let run = |d: &nihilo_ir::Design| {
        let image = nihilo_native::build(&p, d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        run_scenario(&mut fake::start(&image, d, &d.scenarios[0]), d, &d.scenarios[0], &RunOptions::default()).unwrap()
    };
    // The peak is above the rating of a diode that is no better than this, and its heat is that of a moment.
    let id = d.parts[part].def;
    d.defs[id].ratings.peak_amps = Some(5.0);
    let r = run(&d);
    let load = r.nodes[0].parts[part];
    // All of it in the 73 mohm of the diode, and the 4 V that its threshold leaves: the most that it can be.
    let squares = 10e-6 * 4.0 * 4.0 / (2.0 * 0.073);
    assert!(load.burst_joules / 0.073 > squares, "{load:?}");
    assert!(load.peak_amps > 5.0 && load.peak_amps < 15.0);
    assert!(findings(&d, std::slice::from_ref(&r)).0.is_empty(), "{:?}", findings(&d, &[r]));
    // Without the time of its test the rating is the highest of all.
    let surge = d.defs[id].ratings.surge_seconds.take();
    assert!(surge.is_some());
    let r = run(&d);
    assert!(findings(&d, &[r]).0.iter().any(|x| x.code == "S003" && x.message.starts_with("d: peak current")));
    // A thousand times the charge takes a thousand times as long.
    d.defs[id].ratings.surge_seconds = surge;
    for e in &mut d.parts[c].elements {
        e.params.entry("farads".into()).and_modify(|f| *f *= 1000.0);
    }
    let r = run(&d);
    assert!(findings(&d, &[r]).0.iter().any(|x| x.code == "S003" && x.message.starts_with("d: peak current")));
}

const TURNS: &str = r#"
use passive
use world/usb-host
device Turns {
    net VBUS 5V
    net VB 5V
    net GND ground
    VBUS -- r: Res(1k) -- GND
    VB -- q: Res(470) -- GND
    harness { host: UsbHost; other: UsbHost }
    host.VBUS -- VBUS
    host.GND -- GND
    other.VBUS -- VB
    other.GND -- GND
    host.CC1 -- rcc: Res(5.1k) -- GND
    other.CC1 -- rdd: Res(5.1k) -- GND
}
scenario turns for 9s {
    at 2500ms pulse host.volts 12V for 2s
    at 5500ms pulse other.volts 12V for 2s
}
scenario steady for 20s { }
"#;

/// Two parts that take turns take most in different seconds, and never both at once.
#[test]
fn busy_seconds_tell_what_flows_at_one_time() {
    let p = fake::project(TURNS);
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    let run = |name: &str| {
        let sc = fake::scenario(&d, name);
        run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap().nodes.remove(0)
    };
    let [r, q] = ["r", "q"].map(|p| d.part_by_path(p).unwrap());
    let n = run("turns");
    let most = |i: usize| n.busy.iter().map(|b| b[i]).fold(0.0, f64::max);
    for (i, amps) in [(r, 12e-3), (q, 12.0 / 470.0)] {
        assert!((most(i) - amps).abs() < 0.02 * amps && (n.parts[i].second_amps - amps).abs() < 0.02 * amps, "{:?}", n.busy);
    }
    assert!(n.busy.iter().all(|b| b[r] < 6e-3 || b[q] < 11e-3) && n.busy.len() <= d.parts.len() + 1, "{:?}", n.busy);
    // The worst second has 12 V at the smaller resistor and 5 V at the other. The rest is what
    // the hosts give through their pull-ups on CC.
    let supply = n.supply.second_amps - (12.0 / 470.0 + 5.0 / 1000.0);
    assert!((0.0..0.5e-3).contains(&supply) && n.supply.second_amps > 1.4 * n.supply.avg_amps, "{:?}", n.supply);
    // While the supply comes up less flows, which 20 seconds make up for.
    assert_eq!(run("steady").busy, Vec::<Vec<f64>>::new());
}

/// The numbers alone are those of the report.
#[test]
fn counts_are_those_of_the_report() {
    let (d, image) = fake::example().unwrap();
    let sc = fake::scenario(&d, "boot");
    let mut s = fake::start(&image, &d, sc);
    s.begin(&d, sc, &RunOptions { waves: (1..d.nets.len()).collect(), frames_every: Some(0.1), ..RunOptions::default() }).unwrap();
    for t in [0.0, 0.7, 1.3] {
        s.run_until(t).unwrap();
        let recorded = |n: NodeReport| NodeReport {
            log: vec![],
            consoles: n.consoles.keys().map(|k| (k.clone(), String::new())).collect(),
            lines: n.lines.keys().map(|k| (k.clone(), vec![])).collect(),
            frames: vec![],
            waves: vec![],
            ..n
        };
        let whole = s.report().unwrap();
        assert!(t == 0.0 || !whole[0].waves.is_empty() && !whole[0].frames.is_empty() && !whole[0].consoles.is_empty());
        assert_eq!(s.counts().unwrap(), whole.into_iter().map(recorded).collect::<Vec<_>>());
    }
}

/// A transistor that opens slowly in front of a capacitor leaves `C U^2 / 2` in itself, however slowly it does so. Its current stays small, its
/// second is cool, and nobody has asked whether it bears that at 24 V: so it is said. With a small one nothing is.
#[test]
fn a_transistor_that_opens_slowly_is_named() {
    let source = "use passive
use transistor/ao4407a
use world/bench-supply
device Slow {
    net VIN 24V
    net OUT
    net GATE
    net GND ground
    q: Ao4407a
    q.S -- VIN
    q.D -- OUT
    q.G -- GATE
    VIN -- rs: Res(100k) -- GATE
    VIN -- cg: Cap(1uF, volts: 25V) -- GATE
    GATE -- rg: Res(100k) -- GND
    OUT -- load: Cap(22uF, volts: 25V) -- GND
    harness { bench: BenchSupply }
    bench.P -- VIN
    bench.N -- GND
}
scenario opens for 2s { set bench.volts 24V }
";
    let p = fake::project(source);
    let of = |times: f64| {
        let mut d = fake::compile(&p);
        let load = d.part_by_path("load").unwrap();
        for e in &mut d.parts[load].elements {
            e.params.entry("farads".into()).and_modify(|f| *f *= times);
            // The formula is that of a capacitor that keeps its size.
            e.params.insert("v_half".into(), 0.0);
        }
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let r = run_scenario(&mut fake::start(&image, &d, &d.scenarios[0]), &d, &d.scenarios[0], &RunOptions::default()).unwrap();
        let q = d.part_by_path("q").unwrap();
        let heat = r.nodes[0].parts[q].burst_joules;
        // The worst 20 ms are counted elsewhere, and lie between two of the widths.
        let within = |width: f64| r.nodes[0].strains.iter().find(|s| s.part == q && s.seconds == width).unwrap();
        let (short, long) = (within(1e-4 * 128.0), within(1e-4 * 256.0));
        assert!(short.joules < 1.01 * heat && heat < 1.01 * long.joules, "{short:?}, {heat} J, {long:?}");
        assert!(long.volts > 8.0 && long.volts < 24.0, "{long:?}");
        let found: Vec<_> = findings(&d, &[r]).0.into_iter().filter(|x| x.code != "S033").collect();
        (heat, found)
    };
    let (heat, found) = of(100.0);
    println!("{heat} J: {found:?}");
    let whole = 22e-6 * 100.0 * 24.0 * 24.0 / 2.0;
    assert!(heat > 0.8 * whole && heat < 1.02 * whole, "{heat} of {whole} J");
    assert_eq!(found.iter().map(|x| x.code.as_str()).collect::<Vec<_>>(), ["S051"], "{found:?}");
    assert!(found[0].message.starts_with("q turns 59"), "{found:?}");
    let (heat, found) = of(1.0);
    assert!(heat < 1.02 * whole / 100.0 && found.is_empty(), "{heat} J: {found:?}");
}

const BREEZE: &str = r#"
use passive
use world/usb-host
part Chip {
    class other
    pin 1 A passive
    pin 2 B passive
    model { resistor inner A B ohms 1000ohm }
    rating { theta-ja 600C/W; theta-jb 5C/W; junction ..100C }
    footprint "F" { pad 1 rect 1mm x 1mm at -1mm 0mm; pad 2 rect 1mm x 1mm at 1mm 0mm }
    body 2mm x 2mm x 1mm
}
device Breeze {
    net VBUS 5V
    net GND ground
    r: Chip
    r.A -- VBUS
    r.B -- GND
    harness { host: UsbHost }
    host.VBUS -- VBUS
    host.GND -- GND
    host.CC1 -- rcc: Res(5.1k) -- GND
}
scenario comes-and-goes for 4s {
    at 1s pulse host.volts 12V for 500ms
    at 500ms air 5m/s
    at 3.2s air 0m/s
}
scenario still for 1s { set host.volts 12V }
scenario windy for 1s { set host.volts 12V; air 5m/s }
scenario stops for 2s { set host.volts 12V; air 5m/s; at 1s air 0m/s }
scenario notices for 2s { set host.volts 12V; air 5m/s; at 1s air 0m/s; at 1.4s set host.volts 0V }
"#;

/// 1 kohm takes 25 mW from 5 V and 144 mW from 12 V. What it takes counts for the air in which it does.
#[test]
fn every_stretch_of_air_has_its_own_load() {
    let p = fake::project(BREEZE);
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    let run = |name: &str| {
        let sc = d.scenarios.iter().find(|s| s.name == name).unwrap();
        run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap()
    };
    let part = d.part_by_path("r").unwrap();
    let r = run("comes-and-goes");
    let airs = &r.nodes[0].airs;
    let near =
        |mw: f64, watts: f64| assert!((watts * 1e3 - mw).abs() < 0.01 * mw + 0.001, "{} mW, {mw} mW are right: {airs:#?}", watts * 1e3);
    assert_eq!(airs.iter().map(|a| (a.at, a.speed)).collect::<Vec<_>>(), [(0.0, 0.0), (0.5, 5.0), (3.2, 0.0)]);
    // A host gives nothing before it has seen the cable for a while.
    assert!((5e-3..25e-3).contains(&airs[0].parts[part].avg_watts), "{airs:#?}");
    near((25.0 * 2.2 + 144.0 * 0.5) / 2.7, airs[1].parts[part].avg_watts);
    // Its first second begins with it, half a second before the load.
    near((25.0 + 144.0) / 2.0, airs[1].parts[part].second_watts);
    near(25.0, airs[1].end.watts[part]);
    assert_eq!((airs[0].parts[part].second_watts, airs[2].parts[part].second_watts), (0.0, 0.0));
    near(25.0, airs[2].end.watts[part]);
    let whole = airs.iter().map(|a| a.seconds * a.parts[part].avg_watts).sum::<f64>() / 4.0;
    near(whole * 1e3, r.nodes[0].parts[part].avg_watts);
    // 144 mW and 600 K/W are 86 K, which this chip does not bear in still air. How warm it gets in a wind its data sheet does not say.
    let hot = |name: &str| findings(&d, &[run(name)]).0.iter().any(|x| x.code == "S003" && x.message.contains("hottest day"));
    assert_eq!(["still", "windy", "stops", "notices"].map(hot), [true, false, true, false]);
    assert!(run("still").nodes[0].airs.is_empty());
}

/// A look at a hundredth of a second is for the heat of the few parts that a surge may break. A device of three hundred parts that is
/// attacked for twenty minutes keeps 750 MB of answers otherwise.
#[test]
fn looks_for_bursts_are_small() {
    let p = fake::project(PLUG);
    let d = fake::compile(&p);
    let dir = fake::own_file("bursts");
    let _ = std::fs::remove_dir_all(&dir);
    let answers = Some(nihilo_native::session::Keeping { dir: dir.clone(), check: None });
    let image = Image { answers, ..nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default()))) };
    let mut s = fake::start(&image, &d, &d.scenarios[0]);
    let r = run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap();
    drop(s);
    let own = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
    let size: u64 = std::fs::read_dir(&own).unwrap().map(|f| f.unwrap().metadata().unwrap().len()).sum();
    println!("{size} bytes for 100 looks");
    assert!(size < 100 * 100, "{size} bytes for 100 looks");
    let looked = |path: &str| r.nodes[0].parts[d.part_by_path(path).unwrap()].burst_joules > 0.0;
    assert_eq!((looked("d"), looked("rcc")), (true, false));
    let _ = std::fs::remove_dir_all(&dir);
}
