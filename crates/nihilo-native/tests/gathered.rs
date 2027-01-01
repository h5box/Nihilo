//! What a converter gathers during a conversion is the integral of the voltage at its pin: against the formulas for a capacitor that is charged and
//! for a load behind a resistor.

mod fake;

use nihilo_ir::Fidelity;
use nihilo_native::{Session, SessionOptions, build_firmware, small};

const DEVICE: &str = "
use passive
use test/gather, world/bench-supply, world/bench-load, world/bench-parts
device Den {
    net VDD 3V
    net SLOW
    net LOW
    net GND ground
    VDD -- r: Res(10k) -- SLOW
    VDD -- rl: Res(100) -- LOW
    harness {
        s: BenchSupply
        s.P -- VDD
        s.N -- GND
        c: BenchFarads(100nF)
        c.A -- SLOW
        c.B -- GND
        load: BenchLoad
        load.P -- LOW
        load.N -- GND
        slow: Gather
        slow.X -- SLOW
        slow.GND -- GND
        low: Gather
        low.X -- LOW
        low.GND -- GND
    }
}
scenario all for 6ms {
    set s.volts 0V
    at 1ms set s.volts 3V
    at 2.03ms set load.amps 10mA
    at 2.08ms set load.amps 0mA
    at 4ms set load.amps 5mA
}
";

#[test]
fn volts_times_seconds() {
    let p = fake::project(DEVICE);
    let d = fake::compile(&p);
    let firmware = build_firmware(&p, &d).unwrap();
    let [full, form] = [nihilo_native::build(&p, &d).unwrap(), small::build(&p, &d, &firmware).unwrap()];
    // V that the curve of the capacitor itself may be off in the mean: that is not for the integral to repair.
    let ways = [("fast", &full, Fidelity::Fast, 6e-3), ("exact", &full, Fidelity::Exact, 1.5e-3), ("small", &form, Fidelity::Fast, 3e-3)];
    for (name, image, fidelity, curve) in ways {
        let mut s = Session::start(image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
        let r = nihilo_native::run_scenario(&mut s, &d, &d.scenarios[0], &nihilo_native::RunOptions::default()).unwrap();
        let mut seen = [0, 0];
        for l in &r.nodes[0].log {
            let (at, said) = (l.at, l.text.parse::<f64>().unwrap());
            let since = (at - 1e-3).max(0.0);
            // 100 ohm and the 50 mohm of the bench take 1 V for 50 us, and half a volt from 4 ms on.
            let gone = 100.05 * (10e-3 * (at - 2.03e-3).clamp(0.0, 50e-6) + 5e-3 * (at - 4e-3).max(0.0));
            let tau = 10e3 * 100e-9;
            let right = if l.part == "slow" { 3.0 * (since - tau * (1.0 - (-since / tau).exp())) } else { 3.0 * since - gone };
            seen[usize::from(l.part == "low")] += 1;
            // The small form does not tell a load of the last 3 mV of its supply.
            let most = if name == "small" { 5e-7 } else { 1e-7 } + if l.part == "slow" { curve * since } else { 0.0 };
            assert!((said - right).abs() <= most, "{name}: {} at {at}: {said}, {right}", l.part);
        }
        assert!(seen.iter().all(|n| *n > 45), "{name}: {seen:?}");
    }
}

const SHUNT: &str = "
use passive
use test/gather, world/bench-supply, world/bench-load, world/bench-parts
device Den {
    net RAW 12V
    net LINE 12V
    net OUT 12V
    net GND ground
    RAW -- r: Res(1) -- LINE
    OUT -- rl: Res(10) -- GND
    harness {
        s: BenchSupply
        s.P -- RAW
        s.N -- GND
        c: BenchFarads(470uF)
        c.A -- LINE
        c.B -- GND
        shunt: BenchOhms(5mohm)
        shunt.A -- LINE
        shunt.B -- OUT
        chip: BenchLoad
        chip.P -- LINE
        chip.N -- GND
        m: Across
        m.P -- LINE
        m.N -- OUT
        m.GND -- GND
    }
}
scenario all for 60ms {
    set s.volts 0V
    at 1ms set s.volts 12V over 3ms
    at 20.3ms set chip.amps 8mA
    at 20.9ms set chip.amps 1mA
    at 33.33ms set chip.amps 8mA
    at 33.37ms set chip.amps 1mA
    at 45ms set chip.amps 300mA over 9ms
}
";

/// What lies across 5 mohm is what flows into 10 ohm behind it, also while their supply comes up and drifts: across one in the
/// supply of a board it is thousandths of what the supply moves by unnoticed.
#[test]
fn both_ends_of_a_shunt_go_together() {
    let p = fake::project(SHUNT);
    let d = fake::compile(&p);
    let firmware = build_firmware(&p, &d).unwrap();
    let [full, form] = [nihilo_native::build(&p, &d).unwrap(), small::build(&p, &d, &firmware).unwrap()];
    for (name, image, fidelity) in [("fast", &full, Fidelity::Fast), ("exact", &full, Fidelity::Exact), ("small", &form, Fidelity::Fast)] {
        let mut s = Session::start(image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
        let r = nihilo_native::run_scenario(&mut s, &d, &d.scenarios[0], &nihilo_native::RunOptions::default()).unwrap();
        let ends = |text: &str| text.split_once(' ').map(|(p, n)| (p.parse::<f64>().unwrap(), n.parse::<f64>().unwrap())).unwrap();
        let said: Vec<_> = r.nodes[0].log.iter().map(|l| (l.at, ends(&l.text))).collect();
        assert!(said.len() > 45, "{name}: {}", said.len());
        for w in said.windows(2) {
            let ((from, (p0, n0)), (to, (p1, n1))) = (w[0], w[1]);
            // Volts in the mean of these 1.1 ms: an INA226 has steps of 2.5 uV.
            let (across, behind) = ((p1 - p0 - (n1 - n0)) / (to - from), (n1 - n0) / (to - from));
            let off = across - behind * 5e-3 / 10.0;
            assert!(off.abs() < 2.5e-6, "{name}: {across} V across the shunt until {to}, {off} V too much");
        }
    }
}
