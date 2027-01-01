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
