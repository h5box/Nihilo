//! What a part has to bear for a few seconds does not depend on how long the scenario goes on.

mod fake;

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
