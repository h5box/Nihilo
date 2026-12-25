//! Phase currents from the shunt to the callback of `hal_motor.h`: through a bridge of six transistors, the
//! amplifiers inside an STM32G431 and its converters. What the firmware says is held against the currents that the
//! circuit has in the windings.

mod cpu;

use cpu::directory;
use nihilo_ir::Fidelity;
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, run_scenario};

const HERE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");

/// `637.6mA` or `1.07A` in mA
fn milliamps(measured: &str) -> f64 {
    let (number, factor) = match measured.strip_suffix("mA") {
        Some(n) => (n, 1.0),
        None => (measured.strip_suffix('A').unwrap(), 1000.0),
    };
    number.parse::<f64>().unwrap_or_else(|_| panic!("{measured}")) * factor
}

#[test]
fn amplifiers_of_the_chip_measure_what_flows_in_the_motor() {
    let dir = directory("shunts");
    std::fs::create_dir_all(dir.join("packages/phase")).unwrap();
    for file in ["main.nhl", "main.c", "packages/phase/package.nhl"] {
        std::fs::copy(format!("{HERE}/shunts/{file}"), dir.join(file)).unwrap();
    }
    std::fs::copy(format!("{HERE}/drivers/say.h"), dir.join("say.h")).unwrap();
    let manifest = "[device]\nname = \"shunts\"\nhardware = \"main.nhl\"\nfirmware = [\"main.c\"]\n";
    std::fs::write(dir.join("nihilo.toml"), manifest).unwrap();

    let p = Project::load(&dir).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let compiled = compile(&p);
    let d = compiled.design.unwrap_or_else(|| panic!("{:#?}", compiled.diags.0));
    let firmware = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let image = build_with(&p, &d, firmware.as_ref()).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let sc = &d.scenarios[0];
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain }).unwrap();
    let report = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap_or_else(|e| panic!("{e:#?}"));
    let node = &report.nodes[0];
    assert!(node.log.iter().all(|l| !l.fault), "{:#?}", node.log);

    let text = &node.consoles["term"];
    let mut said = Vec::new();
    for line in text.lines().filter_map(|l| l.strip_prefix("mA ")) {
        let (means, spans) = line.split_once(" within ").unwrap();
        let numbers = |t: &str| t.split(' ').map(|n| n.parse::<f64>().unwrap()).collect::<Vec<_>>();
        said.extend(numbers(means));
        // Every single sample is good: 0.6 steps of noise, so hardly ever more than 3 to either side.
        assert!(numbers(spans).iter().all(|s| *s <= 6.0 * 16.0), "{text}");
    }
    let flows: Vec<f64> = report.checks.iter().map(|c| milliamps(&c.measured)).collect();
    assert_eq!((said.len(), flows.len()), (9, 9), "{text}");
    for (k, (said, flows)) in said.iter().zip(&flows).enumerate() {
        // 1 step of the converter is 5 mA here. The middle of the period has the mean of the current only as far as
        // the current rises and falls in straight lines, and the winding takes only two periods to follow.
        assert!((said.abs() - flows).abs() < 10.0 + 0.02 * flows, "{k}: {said} mA said, {flows} mA flow\n{text}");
    }
    // `expect` knows no direction: what leaves the bridge comes back to it.
    for three in said.chunks(3) {
        assert!(three.iter().sum::<f64>().abs() < 30.0, "{three:?}");
    }
    assert!(said[0] > 0.0 && said[3] < 0.0 && said[6] < 0.0, "{said:?}");
}
