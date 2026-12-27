//! Phase currents from the shunt to the callback of `hal_motor.h`: through a bridge of six transistors, the
//! amplifiers inside an STM32G431 or an AT32M412 and its converters. What the firmware says is held against the currents that the
//! circuit has in the windings.

mod cpu;

use cpu::directory;
use nihilo_ir::Fidelity;
use nihilo_lang::{Project, compile};
use nihilo_native::elf::Elf;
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
    measures("shunts", |board| board);
}

/// The factory leaves its amplifiers up to 6.5 mV off, and the driver trims them: 1.5 mV is what the datasheet gives then
/// (table 50).
#[test]
fn an_at32m412_measures_the_same() {
    let none = measures("shunts-at32", |board| {
        let (before, rest) = board.split_once("    mcu: Stm32g431cb").unwrap();
        let after = rest.split_once("mcu.VSSA -- GND\n").unwrap().1;
        let chip =
            "    mcu: At32m412cb(hse: 8MHz)\n    mcu.PF0 -- crystal: Res(100k) -- mcu.PF1\n    mcu.VDD -- V3V3\n    mcu.VSS -- GND\n";
        format!("{}{chip}{after}", before.replace("use mcu/stm32\n", "use mcu/at32m41x\n"))
    });
    for steps in none {
        let volts = steps / 65535.0 * 3.3 / 16.0;
        assert!((volts - 3.3 / 48.0).abs() < 1.7e-3, "{volts} V at the amplifier without a current");
    }
}

/// Runs the board with what `chip` makes of it, and returns what the converters give without a current.
fn measures(name: &str, chip: fn(String) -> String) -> Vec<f64> {
    let dir = directory(name);
    std::fs::create_dir_all(dir.join("packages/phase")).unwrap();
    std::fs::write(dir.join("main.nhl"), chip(std::fs::read_to_string(format!("{HERE}/shunts/main.nhl")).unwrap())).unwrap();
    for file in ["main.c", "packages/phase/package.nhl"] {
        std::fs::copy(format!("{HERE}/shunts/{file}"), dir.join(file)).unwrap();
    }
    std::fs::copy(format!("{HERE}/drivers/say.h"), dir.join("say.h")).unwrap();
    let manifest = "[device]\nname = \"shunts\"\nhardware = \"main.nhl\"\nfirmware = [\"main.c\"]\n";
    std::fs::write(dir.join("nihilo.toml"), manifest).unwrap();

    let p = Project::load(&dir).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let compiled = compile(&p);
    let d = compiled.design.unwrap_or_else(|| panic!("{:#?}", compiled.diags.0));
    let firmware = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    // What runs in every period does not wait for the flash.
    let elf = Elf::parse(&std::fs::read(&firmware[0].elf).unwrap()).unwrap();
    for name in ["ADC1_2_IRQHandler", "hal_motor_duty", "hal_motor_on"] {
        let at = elf.symbols.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("{name}")).address;
        assert_eq!(at >> 28, 2, "{name} at {at:#x}");
    }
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
    let none = text.lines().find_map(|l| l.strip_prefix("none ")).unwrap();
    none.split(' ').map(|n| n.parse().unwrap()).collect()
}
