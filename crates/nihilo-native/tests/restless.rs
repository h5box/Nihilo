//! How long a program goes without a rest at most: a loop that is late for its own beat shows there, and hardly in the
//! share of time in which the core is busy.

mod cpu;

use nihilo_ir::{Fidelity, Restless};
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, run_scenario};

const CHIPS: [(&str, &str); 2] = [
    ("stm32g031", "use mcu/stm32\ndevice A {\nnet V3 3.3V\nnet GND ground\nmcu: Stm32g031g8\nmcu.VDD -- V3\nmcu.VSS -- GND\n"),
    ("ch32v003", "use mcu/ch32v003\ndevice A {\nnet V3 3.3V\nnet GND ground\nmcu: Ch32v003\nmcu.VDD -- V3\nmcu.VSS -- GND\n"),
];

/// What it says of a program, and which of these promises are kept.
fn runs(name: &str, device: &str, program: &str, promises: &str) -> (Restless, Vec<(bool, String)>) {
    let mut p = Project::detached();
    p.root = cpu::directory(&format!("restless-{name}"));
    p.manifest.device.firmware = vec!["main.c".into()];
    let rest =
        "harness {\nsupply: BenchSupply\nsupply.P -- V3\nsupply.N -- GND\n}\n}\nscenario it for 60ms {\nat 0s set supply.volts 3.3V\n";
    p.overlay.insert("hw/main.nhl".into(), format!("use world/bench-supply\n{device}{rest}{promises}}}\n"));
    p.overlay.insert("main.c".into(), format!("#include \"hal.h\"\nint main(void) {{\n{program}}}\n"));
    let compiled = compile(&p);
    let d = compiled.design.unwrap_or_else(|| panic!("{:#?}", compiled.diags.0));
    let firmware = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let image = build_with(&p, &d, firmware.as_ref()).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let sc = &d.scenarios[0];
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: sc.chain }).unwrap();
    let r = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap();
    (r.nodes[0].firmware[0].restless, r.checks.into_iter().map(|c| (c.passed, c.measured)).collect())
}

#[test]
fn the_longest_time_without_a_rest() {
    let until = "for (uint32_t ms = 20; hal_millis() < ms;)\n        hal_idle();\n";
    for (name, device) in CHIPS {
        // The start-up takes what it takes. Then the core works for 3 ms, for 9 and for 2, and rests in between.
        let late = until.replace("20", "40");
        let program = format!(
            "    hal_delay_us(12000);\n    {until}    hal_delay_us(3000);\n    hal_idle();\n    hal_delay_us(9000);\n    {late}    hal_delay_us(2000);\n    for (;;)\n        hal_idle();\n"
        );
        let (r, kept) = runs(name, device, &program, "expect busy ..9.2ms\nexpect busy mcu ..8.8ms\nexpect busy ..4ms from 52ms\n");
        assert!((r.longest - 9e-3).abs() < 0.2e-3 && (r.other - 3e-3).abs() < 0.2e-3 && r.times == 1, "{name}: {r:?}");
        // It began behind the 3 ms that began at 20 by its own clock, which starts some ms later than the supply.
        assert!(r.at > 23e-3 && r.at < 40e-3, "{name}: {r:?}");
        assert_eq!(kept.iter().map(|k| k.0).collect::<Vec<_>>(), [true, false, true], "{name}: {kept:?}");
        assert!(kept[1].1.starts_with("9.0") && kept[1].1.ends_with("ms"), "{name}: {kept:?}");
        // Another one that is nearly as long does not hide it.
        let r = runs(
            name,
            device,
            &format!("    {until}    hal_delay_us(9000);\n    hal_idle();\n    hal_delay_us(7000);\n    for (;;)\n        hal_idle();\n"),
            "",
        )
        .0;
        assert!((r.longest - 9e-3).abs() < 0.2e-3 && r.times == 2 && r.other < 1e-3, "{name}: {r:?}");
        // What goes on when the scenario ends counts as well.
        let forever = format!("    {until}    for (;;) {{\n    }}\n");
        let (r, kept) =
            runs(name, device, &forever, "expect busy ..1s\nexpect busy ..5ms from 45ms to 49ms\nexpect busy ..3ms from 45ms to 49ms\n");
        // Of a window only what lies in it counts.
        assert_eq!(kept[1..], [(true, "4ms".into()), (false, "4ms".into())], "{name}");
        assert!(kept[0].0, "{name}: {kept:?}");
        assert!(r.longest > 25e-3 && r.at + r.longest > 59.9e-3 && r.other < 1e-3 && r.times == 1, "{name}: {r:?}");
        // Nobody expects a rest of a program that knows none.
        let never = runs(name, device, "    for (;;) {\n    }\n", "expect busy ..1s\n");
        assert_eq!(never, (Restless::default(), vec![(false, "it never rests".into())]), "{name}");
    }
}
