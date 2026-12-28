//! Phase currents from the shunt to the callback of `hal_motor.h`: through a bridge of six transistors, the
//! amplifiers inside an STM32G431 or an AT32M412 and its converters. What the firmware says is held against the currents that the
//! circuit has in the windings.

mod cpu;

use cpu::directory;
use nihilo_ir::{Design, Fidelity};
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
    let none = measures("shunts-at32", |board| at32(board, "hse: 8MHz"));
    for steps in none {
        let volts = steps / 65535.0 * 3.3 / 16.0;
        assert!((volts - 3.3 / 48.0).abs() < 1.7e-3, "{volts} V at the amplifier without a current");
    }
}

/// The board with an AT32M412 instead of the STM32G431
fn at32(board: String, params: &str) -> String {
    let (before, rest) = board.split_once("    mcu: Stm32g431cb").unwrap();
    let after = rest.split_once("mcu.VSSA -- GND\n").unwrap().1;
    let chip =
        format!("    mcu: At32m412cb({params})\n    mcu.PF0 -- crystal: Res(100k) -- mcu.PF1\n    mcu.VDD -- V3V3\n    mcu.VSS -- GND\n");
    format!("{}{chip}{after}", before.replace("use mcu/stm32\n", "use mcu/at32m41x\n"))
}

/// The board with what `chip` makes of it, and a program for it
fn board(name: &str, program: &str, chip: impl Fn(String) -> String) -> (Project, Design) {
    let dir = directory(name);
    std::fs::create_dir_all(dir.join("packages/phase")).unwrap();
    std::fs::write(dir.join("main.nhl"), chip(std::fs::read_to_string(format!("{HERE}/shunts/main.nhl")).unwrap())).unwrap();
    for (from, to) in [(program, "main.c"), ("packages/phase/package.nhl", "packages/phase/package.nhl")] {
        std::fs::copy(format!("{HERE}/shunts/{from}"), dir.join(to)).unwrap();
    }
    std::fs::copy(format!("{HERE}/drivers/say.h"), dir.join("say.h")).unwrap();
    let manifest = "[device]\nname = \"shunts\"\nhardware = \"main.nhl\"\nfirmware = [\"main.c\"]\n";
    std::fs::write(dir.join("nihilo.toml"), manifest).unwrap();
    let p = Project::load(&dir).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let compiled = compile(&p);
    (p, compiled.design.unwrap_or_else(|| panic!("{:#?}", compiled.diags.0)))
}

/// Runs the board with what `chip` makes of it, and returns what the converters give without a current.
fn measures(name: &str, chip: fn(String) -> String) -> Vec<f64> {
    let (p, d) = board(name, "main.c", chip);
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

/// The comparators of the chip against a short circuit between two phases: how long from the moment at which the pin is over
/// the limit until all six outputs are low, while the core has nothing to do with it. By a cable of 1 uH the current is
/// there within half a microsecond, and the model looks at voltages that rest once in a microsecond, so that is all that
/// can be said: at most one more than the real ones take. By one of 7 uH the current climbs to the limit within one pulse, and the
/// model follows it to some 10 ns.
fn a_short_circuit_ends(name: &str, watched: u8, all: &str, takes: [f64; 2], chip: fn(String) -> String) {
    const LIMIT: f64 = 0.1;
    let (mut p, d) = board(name, "over.c", |b| {
        chip(b).replace("        logic: BenchSupply\n", "        U -- short: Short -- W\n        logic: BenchSupply\n")
    });
    let source = std::fs::read_to_string(format!("{HERE}/shunts/over.c")).unwrap();
    p.overlay.insert("main.c".into(), format!("#define LIMIT {LIMIT}f\n#define WATCHED {watched}\n{source}"));
    let firmware = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let image = build_with(&p, &d, firmware.as_ref()).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None }).unwrap();
    s.begin(&d, &d.scenarios[0], &RunOptions::default()).unwrap();
    let part = |path: &str| d.part_by_path(path).unwrap();
    let said = |s: &mut Session| s.report().unwrap()[0].consoles["term"].clone();
    while !said(&mut s).contains("runs") {
        let next = s.now() + 1e-3;
        assert!(next < 0.1, "{}", said(&mut s));
        s.run_until(next).unwrap();
    }
    // Currents of some 1 A, one of them the other way, do nothing.
    s.run_until(s.now() + 5e-3).unwrap();
    assert_eq!(said(&mut s), format!("all {all}\ntoo much -5\nwatched 0\nruns 1\n"));

    let gates = ["HIN1", "LIN1", "HIN2", "LIN2", "HIN3", "LIN3"].map(|pin| d.net_of(part("gate"), pin).unwrap());
    let pin = d.net_of(part("mcu"), "PB0").unwrap();
    let rest = 3.3 / 48.0;
    for (henries, least, most) in [(1e-6, takes[0], takes[1] + 1000.0), (7e-6, takes[0], takes[1])] {
        s.param(None, part("short"), "cable", "henries", henries).unwrap();
        s.param(None, part("short"), "contact", "closed", 1.0).unwrap();
        let begun = s.now();
        let (mut over, mut off, mut top) = (f64::NAN, f64::NAN, 0.0f64);
        while off.is_nan() {
            s.run_until(s.now() + 20e-9).unwrap();
            assert!(s.now() < begun + 100e-6, "it goes on, with {top} V at the shunt");
            let seen = s.volts(0, pin).unwrap() - rest;
            top = top.max(seen);
            over = if seen < LIMIT {
                f64::NAN
            } else if over.is_nan() {
                s.now()
            } else {
                over
            };
            if gates.iter().all(|g| s.volts(0, *g).unwrap() < 0.5) && !over.is_nan() {
                off = s.now();
            }
        }
        println!("{name}, {henries} H: {:.0} ns after the limit, at most {top:.3} V", (off - over) * 1e9);
        assert!((least..most).contains(&((off - over) * 1e9)), "{} ns", (off - over) * 1e9);

        // It stays off, and goes on once the cable is gone.
        s.param(None, part("short"), "contact", "closed", 0.0).unwrap();
        s.run_until(s.now() + 0.5e-3).unwrap();
        assert!(gates.iter().all(|g| s.volts(0, *g).unwrap() < 0.5));
        s.run_until(s.now() + 10e-3).unwrap();
        assert!(said(&mut s).ends_with("runs 1\ntripped\nruns 1\n"), "{}", said(&mut s));
    }
    let report = &s.report().unwrap()[0];
    assert!(report.log.iter().all(|l| !l.fault || l.part != "mcu"), "{:#?}", report.log);
}

/// DS table 73: 16.7 ns for the comparator, and 24 cycles of 170 MHz in the filter; then the steps of the test
#[test]
fn an_stm32g431_ends_a_short_circuit() {
    a_short_circuit_ends("shunts-over", 7, "0", [158.0, 200.0], |board| board);
}

/// Two comparators for three currents: it says so, and watches two. DS table 50: at a gain of 16 the bandwidth of 8.5 MHz
/// leaves the amplifier 0.3 us behind a voltage that climbs; table 49: 40 ns for the comparator; then 24 cycles of 180 MHz.
/// The converter for the threshold has steps of 3.2 mV at the pin, which take 0.13 us of the longer cable, and rounds up.
#[test]
fn an_at32m412_ends_a_short_circuit() {
    a_short_circuit_ends("shunts-over-at32", 5, "-5", [470.0, 620.0], |board| {
        // The outputs of the amplifiers for u and w are at these pins, so nothing else may get them.
        let free = "    mcu.PA2 -- seen_u: TestPoint\n    mcu.PB1 -- seen_w: TestPoint\n    gate: Eg2134\n";
        at32(board, "hse: 8MHz, amplifiers: 1").replace("    gate: Eg2134\n", free)
    });
}
