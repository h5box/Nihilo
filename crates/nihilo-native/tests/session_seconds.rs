//! What a part has to bear for a few seconds does not depend on how long the scenario goes on.

mod fake;

use nihilo_ir::NodeReport;
use nihilo_native::{RunOptions, findings, run_scenario};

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
    s.begin(&d, sc, &RunOptions { waves: (1..d.nets.len()).collect(), frames_every: Some(0.1) }).unwrap();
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
