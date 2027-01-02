//! What the circuit reports beyond voltages, against values computed by hand:
//! events, measurements, balances. And what has no effect: how time is cut, where
//! the state lies, who asks.

#[path = "circuit/bench.rs"]
#[allow(dead_code)]
mod bench;
#[path = "circuit/books.rs"]
mod books;
#[path = "circuit/cases.rs"]
#[allow(dead_code)]
mod cases;
#[path = "circuit/compare.rs"]
#[allow(dead_code)]
mod compare;
#[path = "circuit/device.rs"]
#[allow(dead_code)]
mod device;
#[path = "circuit/random.rs"]
mod random;
#[path = "circuit/script.rs"]
#[allow(dead_code)]
mod script;
#[allow(dead_code)]
mod spice;

use bench::*;
use device::*;
use nihilo_ir::ElementKind::*;
use nihilo_ir::{Interface, Node, PartClass, PinDef, PinFunction, PinKind, PinRef, Threshold};
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use script::*;
use std::collections::BTreeMap;

const BOTH: [&str; 2] = ["fast", "exact"];

#[track_caller]
fn near(what: &str, got: f64, want: f64, off: f64) {
    assert!((got - want).abs() <= off, "{what}: {got:.9e} instead of {want:.9e}, off by {:.3e} of {off:.3e}", (got - want).abs());
}
/// Within a share of the value.
#[track_caller]
fn close(what: &str, got: f64, want: f64, share: f64) {
    near(what, got, want, share * want.abs());
}

fn fixed(volts: f64) -> Option<Threshold> {
    Some(Threshold { ratio: 0.0, offset: volts })
}
/// An input that switches at 2 V and 0.8 V, whatever its supply.
fn input(name: &str) -> PinDef {
    PinDef { vih: fixed(2.0), vil: fixed(0.8), ..pin(name, PinKind::Input) }
}
fn at_once(param: usize, value: f64) -> Change {
    Change::Param { param, value, until: 0.0, tuned: false }
}
fn ramp(param: usize, value: f64, until: f64) -> Change {
    Change::Param { param, value, until, tuned: false }
}
/// The script, then the measurements at the end.
fn measured(s: &Script, seconds: f64) -> String {
    format!("{}{t} stats\n{t} end\n", s.text(), t = ps(seconds))
}
/// A series resistance of a microohm gives a net a second time constant, and a capacitance
/// that is half at a billion volts makes it a matter for the solver. Neither changes
/// anything else.
const WAYS: [(&str, [(&str, f64); 2]); 3] = [
    ("closed form", [("esr", 0.0), ("v_half", 0.0)]),
    ("two modes", [("esr", 1e-6), ("v_half", 0.0)]),
    ("solver", [("esr", 1e-6), ("v_half", 1e9)]),
];

/// 5 V that hardly sags: 10 ns to follow its source.
fn stiff() -> Bench {
    let mut b = Bench::new();
    b.supply("V5", 5.0);
    b.source("host", "V5", 5.0, 0.01);
    b.capacitor("bulk", "V5", "GND", 1e-6);
    b
}

// ------------------------------------------------------------- measurements

/// A net in closed form is exact but for what its supply does; steps are as good as
/// their tolerance.
fn share(way: &str, fidelity: &str) -> f64 {
    match (way, fidelity) {
        ("closed form" | "two modes", _) => 2e-4,
        (_, "exact") => 3e-3,
        _ => 1e-2,
    }
}

/// 5 V behind 1 kilohm charges 100 nF at an input, and discharges it again.
#[test]
fn measurements_of_a_net() {
    for (way, kind) in WAYS {
        let mut b = stiff();
        b.resistor("r", "V5", "IN", 1e3);
        b.element("c", Capacitor, &["IN", "GND"], &[("farads", 100e-9), kind[0], kind[1]]);
        b.chip("u", None, 0.0, 0.0, &[(input("P"), Some("IN"))]);
        let d = Device::of(&b);
        let volts = d.param("host.e.volts");
        // The input has 5 pF, each of three connected pins 2 pF.
        let tau = 1e3 * (100e-9 + 5e-12 + 3.0 * 2e-12);
        let charged = |t: f64| 5.0 * (1.0 - (-t / tau).exp());
        for fidelity in BOTH {
            let share = share(way, fidelity);
            let up = d.run(&measured(Script::default().at(1e-3, at_once(volts, 0.0)), 0.5e-3), &[fidelity]).net(d.net("IN"));
            near("min", up.min, 0.0, 1e-9);
            close("max", up.max, charged(0.5e-3), share);
            close("last", up.last, charged(0.5e-3), share);
            close("integral", up.volt_seconds, 5.0 * 0.5e-3 - tau * charged(0.5e-3), share);
            // 30 and 70 % of 3.3 V.
            close("rise", up.rise, tau * ((5.0 - 0.99) / (5.0 - 2.31f64)).ln(), share);
            assert_eq!((up.fall, up.rises, up.falls), (0.0, 1.0, 0.0));
            near("highest low", up.highest_low, 0.0, 1e-3);
            assert!(up.lowest_high.is_nan() && up.settled_at.is_nan());

            let all = d.run(&measured(Script::default().at(1e-3, at_once(volts, 0.0)), 1.5e-3), &[fidelity]).net(d.net("IN"));
            close("max", all.max, charged(1e-3), share);
            near("last", all.last, charged(1e-3) * (-0.5e-3 / tau).exp(), 5.0 * share);
            close("integral", all.volt_seconds, 5.0 * 1e-3 - tau * all.last, share);
            close("fall", all.fall, tau * (0.7f64 / 0.3).ln(), share);
            assert_eq!((all.rises, all.falls), (1.0, 1.0));
            close("lowest high", all.lowest_high, charged(1e-3), share);
            near("highest low", all.highest_low, 0.0, 1e-3);
        }
    }
}

/// 3.3 V behind 10 ohms and 10 uF: when it came within 5 % for good, and where it
/// has been since.
#[test]
fn a_supply_settles() {
    let mut b = Bench::new();
    b.supply("V3V3", 3.3);
    b.source("host", "V3V3", 3.3, 10.0);
    b.capacitor("bulk", "V3V3", "GND", 10e-6);
    b.outside("load", Load, &["V3V3", "GND"], &[("amps", 0.0)]);
    let d = Device::of(&b);
    let (amps, net) = (d.param("load.e.amps"), d.net("V3V3"));
    let tau = 10.0 * (10e-6 + 3.0 * 2e-12);
    let entered = tau * 20f64.ln();
    for fidelity in BOTH {
        let mut s = Script::default();
        // It leaves the band once before it has been inside for a millisecond.
        s.at(0.5e-3, at_once(amps, 50e-3)).at(0.7e-3, at_once(amps, 0.0));
        s.at(3e-3, at_once(amps, 10e-3)).at(5e-3, at_once(amps, 30e-3));
        let early = d.run(&measured(&s, 1.5e-3), &[fidelity]).net(net);
        assert!(early.settled_at.is_nan(), "{early:?}");
        let n = d.run(&measured(&s, 8e-3), &[fidelity]).net(net);
        // Down to 2.8 V and back up into the band.
        let low = 3.3 - 0.5 * (1.0 - (-0.2e-3 / tau).exp());
        let again = 0.7e-3 + tau * ((3.3 - low) / 0.165).ln();
        assert!(again > entered);
        close("settled at", n.settled_at, again + 1e-3, 1e-3);
        close("lowest since", n.settled_min, 3.0, 1e-3);
        close("highest since", n.settled_max, 3.3, 1e-3);
        close("lowest", n.min + 1.0, 1.0, 1e-9);
    }
}

/// 40 kilohm charge 100 nF until an input turns, as the pin for the reset of a controller does, from a supply that comes up and that a load
/// pulls down for half of each 50 us. All clocks of the device count from there, so it is held to microseconds. The judge is
/// the formula of Runge and Kutta for the two voltages.
#[test]
fn an_input_that_turns_late_does_so_in_time() {
    const HALF: f64 = 25e-6;
    let (ohms, bulk, pull, amps) = (10.0, 10e-6, 40e3, 20e-3);
    // The input has 5 pF, each of three connected pins 2 pF.
    let (half_at, floor) = (6.85, 0.045);
    let slope = |v: [f64; 2], load: f64| {
        let over = (v[0] - v[1]) / pull;
        let farads = 100e-9 * (floor + (1.0 - floor) / (1.0 + (v[1] / half_at).powi(2))) + 5e-12 + 3.0 * 2e-12;
        [((3.3 - v[0]) / ohms - over - load) / bulk, over / farads]
    };
    let (mut v, mut late, steps) = ([0.0f64; 2], 0.0, 250);
    let h = HALF / steps as f64;
    'all: for half in 0.. {
        let load = if half >= 20 && half % 2 == 0 { amps } else { 0.0 };
        for i in 0..steps {
            let on = |k: [f64; 2], h: f64| [v[0] + h * k[0], v[1] + h * k[1]];
            let k1 = slope(v, load);
            let k2 = slope(on(k1, h / 2.0), load);
            let k3 = slope(on(k2, h / 2.0), load);
            let k4 = slope(on(k3, h), load);
            let next = [0, 1].map(|n| v[n] + h / 6.0 * (k1[n] + 2.0 * k2[n] + 2.0 * k3[n] + k4[n]));
            if next[1] >= 2.0 {
                late = (half as f64) * HALF + h * (i as f64 + (2.0 - v[1]) / (next[1] - v[1]));
                break 'all;
            }
            v = next;
        }
    }
    for esr in [0.0, 1e-6, 0.02] {
        let mut b = Bench::new();
        b.supply("V3V3", 3.3);
        b.source("host", "V3V3", 3.3, ohms);
        b.capacitor("bulk", "V3V3", "GND", bulk);
        b.outside("load", Load, &["V3V3", "GND"], &[("amps", 0.0)]);
        b.resistor("pull", "V3V3", "RESET", pull);
        b.element("late", Capacitor, &["RESET", "GND"], &[("farads", 100e-9), ("esr", esr), ("v_half", half_at), ("floor", floor)]);
        b.chip("u", None, 0.0, 0.0, &[(input("P"), Some("RESET"))]);
        let d = Device::of(&b);
        let load = d.param("load.e.amps");
        let mut s = Script::default();
        for half in 20..400 {
            s.at(half as f64 * HALF, at_once(load, if half % 2 == 0 { amps } else { 0.0 }));
        }
        for fidelity in BOTH {
            let run = d.run(&measured(&s, 10e-3), &[fidelity]);
            let turns = run.events().iter().find(|e| !e.power && e.high).unwrap().at as f64 * 1e-12;
            near(&format!("{esr} ohm, {fidelity}"), turns, late, 1e-6);
        }
    }
}

/// Voltages at the moment a level ends, and how often it was in doubt.
#[test]
fn levels_of_a_signal() {
    for (way, kind) in WAYS {
        let mut b = stiff();
        for (name, ohms) in [("high", 1e3), ("weak", 1e3)] {
            b.element(name, Switch, &["V5", "IN"], &[("ron", ohms), ("roff", 1e12)]);
        }
        b.resistor("low", "IN", "GND", 1e3);
        b.element("c", Capacitor, &["IN", "GND"], &[("farads", 1e-9), kind[0], kind[1]]);
        // Of a comparator the levels hang on what it compares with. These are where the others are.
        b.supply("REF", 3.3);
        b.source("reference", "REF", 3.3, 0.01);
        b.capacitor("steady", "REF", "GND", 1e-6);
        let mut compares = PinDef { supply: Some("VREF".into()), ..input("COMPARES") };
        for level in [&mut compares.vih, &mut compares.vil] {
            *level = level.map(|l| Threshold { ratio: 1.0, offset: l.offset - 3.3 });
        }
        let pins = [
            (input("P"), Some("IN")),
            (input("MEASURES"), Some("IN")),
            (compares, Some("IN")),
            (pin("VREF", PinKind::PowerIn), Some("REF")),
            (pin("VSS", PinKind::Ground), Some("GND")),
        ];
        let u = b.chip("u", None, 0.0, 0.0, &pins);
        b.design.functions.push(PinFunction {
            part: u,
            label: "level".into(),
            interface: Interface::Adc,
            pins: vec![("in".into(), 1)],
            peripheral: String::new(),
            channel: None,
            remap: BTreeMap::new(),
            attrs: BTreeMap::new(),
            origin: None,
        });
        let d = Device::of(&b);
        let (high, weak, volts) = (d.param("high.e.closed"), d.param("weak.e.closed"), d.param("host.e.volts"));
        let mut s = Script::default();
        // 0 V, 3.333 V, 2.5 V, 0 V. Then a high that sags to 1.5 V twice without being
        // low, and a low that rises to 1.25 V.
        s.at(10e-6, at_once(high, 1.0)).at(10e-6, at_once(weak, 1.0)).at(40e-6, at_once(weak, 0.0));
        s.at(70e-6, at_once(high, 0.0));
        s.at(100e-6, at_once(high, 1.0));
        s.at(120e-6, at_once(volts, 3.0)).at(140e-6, at_once(volts, 5.0));
        s.at(160e-6, at_once(volts, 3.0)).at(180e-6, at_once(volts, 5.0));
        s.at(200e-6, at_once(high, 0.0));
        s.at(220e-6, at_once(volts, 2.5)).at(230e-6, at_once(high, 1.0)).at(250e-6, at_once(high, 0.0));
        for fidelity in BOTH {
            let run = d.run(&measured(&s, 300e-6), &[fidelity]);
            let (n, p) = (run.net(d.net("IN")), run.pin(d.pin("u.P")));
            let share = share(way, fidelity);
            assert_eq!((n.rises, n.falls), (2.0, 2.0), "{way} {fidelity}");
            close("lowest high", n.lowest_high, 2.5, share);
            near("highest low", n.highest_low, 0.0, 1e-3);
            assert_eq!(p.doubtful, 3.0, "{way} {fidelity}");
            for calm in ["u.MEASURES", "u.COMPARES"] {
                assert_eq!(run.pin(d.pin(calm)).doubtful, 0.0, "{calm} {way} {fidelity}");
            }
        }
    }
}

/// The rim of a slot passes a light barrier in twenty steps, up and down: the levels are where the net stays before and
/// after, none of the steps on its way. One that is large and goes on through what no input can tell apart is an
/// edge, and the level before that counts.
#[test]
fn a_slow_pass_has_no_levels_of_its_own() {
    for (way, kind) in WAYS {
        let mut b = Bench::new();
        b.supply("V3V3", 3.3);
        b.source("host", "V3V3", 3.3, 0.01);
        b.capacitor("bulk", "V3V3", "GND", 1e-6);
        b.source("light", "IN", 0.0, 1e3);
        b.element("c", Capacitor, &["IN", "GND"], &[("farads", 1e-9), kind[0], kind[1]]);
        let pins = [
            (pin("VDD", PinKind::PowerIn), Some("V3V3")),
            (pin("VSS", PinKind::Ground), Some("GND")),
            (io("P", PinKind::Input), Some("IN")),
        ];
        b.chip("u", Some("VDD"), 2.0, 1.8, &pins);
        let d = Device::of(&b);
        let light = d.param("light.e.volts");
        let mut s = Script::default();
        for step in 1..=20 {
            let (at, volts) = (f64::from(step) * 100e-6, f64::from(step) * 0.165);
            s.at(at, at_once(light, volts)).at(5e-3 + at, at_once(light, 3.3 - volts));
        }
        for fidelity in BOTH {
            let run = d.run(&measured(&s, 8e-3), &[fidelity]);
            let (n, what) = (run.net(d.net("IN")), format!("{way} {fidelity}"));
            assert_eq!((n.rises, n.falls), (1.0, 1.0), "{what}");
            near(&what, n.lowest_high, 3.3, 5e-3);
            near(&what, n.highest_low, 0.0, 5e-3);
        }
        // A lamp takes the high down to 2.6 V before somebody pulls it to ground.
        let mut s = Script::default();
        s.at(1e-3, at_once(light, 3.3)).at(2e-3, at_once(light, 2.6)).at(3e-3, at_once(light, 0.0));
        for fidelity in BOTH {
            let n = d.run(&measured(&s, 4e-3), &[fidelity]).net(d.net("IN"));
            near(&format!("{way} {fidelity}"), n.lowest_high, 2.6, 5e-3);
        }
    }
}

/// A line with a resistor to its supply goes up from 10 mV, and on its way something else that hangs on it switches, which the line does not feel. The
/// level that it left is the 10 mV, not where it was just then; likewise on its way down from 3.3 V. Where somebody holds it at 0.7 V, that is its level.
#[test]
fn what_switches_beside_an_edge_ends_no_level() {
    for (way, kind) in WAYS {
        let mut b = Bench::new();
        b.supply("V3V3", 3.3);
        b.source("host", "V3V3", 3.3, 0.01);
        b.capacitor("bulk", "V3V3", "GND", 1e-6);
        b.resistor("up", "V3V3", "IN", 10e3);
        b.element("c", Capacitor, &["IN", "GND"], &[("farads", 1e-9), kind[0], kind[1]]);
        b.resistor("hold", "IN", "HELD", 30.4);
        b.element("sink", Switch, &["HELD", "GND"], &[("ron", 0.01), ("roff", 1e12), ("closed", 1.0)]);
        b.resistor("half", "IN", "WEAK", 2692.0);
        b.element("weak", Switch, &["WEAK", "GND"], &[("ron", 0.01), ("roff", 1e12), ("closed", 0.0)]);
        b.resistor("slow", "IN", "SLOW", 1e3);
        b.element("slowly", Switch, &["SLOW", "GND"], &[("ron", 0.01), ("roff", 1e12), ("closed", 0.0)]);
        b.resistor("far", "IN", "BESIDE", 1e7);
        b.element("beside", Switch, &["BESIDE", "GND"], &[("ron", 0.01), ("roff", 1e12), ("closed", 0.0)]);
        b.resistor("burden", "V3V3", "LOAD", 330.0);
        b.element("load", Switch, &["LOAD", "GND"], &[("ron", 0.01), ("roff", 1e12), ("closed", 0.0)]);
        let pins = [
            (pin("VDD", PinKind::PowerIn), Some("V3V3")),
            (pin("VSS", PinKind::Ground), Some("GND")),
            (io("P", PinKind::Input), Some("IN")),
        ];
        b.chip("u", Some("VDD"), 2.3, 0.764, &pins);
        let d = Device::of(&b);
        let closed = |name: &str| d.param(&format!("{name}.e.closed"));
        let (sink, weak, slowly, beside) = (closed("sink"), closed("weak"), closed("slowly"), closed("beside"));
        let load = closed("load");
        let up = |volts: f64| -10e-6 * (1.0 - volts / 3.3f64).ln();
        for fidelity in BOTH {
            let level = |s: &Script| d.run(&measured(s, 3e-3), &[fidelity]).net(d.net("IN"));
            for volts in [0.1, 0.3, 0.5, 0.7] {
                let mut s = Script::default();
                s.at(1e-3, at_once(sink, 0.0))
                    .at(1e-3 + up(volts), at_once(beside, 1.0))
                    .at(1e-3 + up(volts) + 0.1e-6, at_once(beside, 0.0));
                let n = level(&s);
                assert_eq!((n.rises, n.falls), (1.0, 0.0));
                near(&format!("{way} {fidelity}, beside at {volts} V"), n.highest_low, 0.01, 1e-3);
            }
            // 10 mA from its supply.
            let mut s = Script::default();
            s.at(1e-3, at_once(sink, 0.0)).at(1e-3 + up(0.7), at_once(load, 1.0));
            near(&format!("{way} {fidelity}, a load"), level(&s).highest_low, 0.01, 1e-3);
            // 1 kilohm takes it down from 3.3 V, and at 2.8 V something switches.
            let mut s = Script::default();
            let down = 1e-6 / 1.1 * (3.0f64 / 2.5).ln();
            s.at(0.1e-3, at_once(sink, 0.0)).at(1e-3, at_once(slowly, 1.0)).at(1e-3 + down, at_once(beside, 1.0));
            near(&format!("{way} {fidelity}, down"), level(&s).lowest_high, 3.3, 5e-3);
            // Held at 0.7 V, whatever switches there, until it is let go.
            let mut s = Script::default();
            s.at(1e-3, at_once(weak, 1.0)).at(1e-3, at_once(sink, 0.0)).at(1.5e-3, at_once(beside, 1.0));
            s.at(2e-3, at_once(weak, 0.0));
            near(&format!("{way} {fidelity}, held"), level(&s).highest_low, 0.7, 2e-3);
            // Somebody catches it at 0.3 V on its way up, or at 0.8 V, and holds it at 0.7 V: that is a level all the same.
            for volts in [0.3, 0.8] {
                let mut s = Script::default();
                s.at(1e-3, at_once(sink, 0.0)).at(1e-3 + up(volts), at_once(weak, 1.0)).at(2e-3, at_once(weak, 0.0));
                near(&format!("{way} {fidelity}, caught at {volts} V"), level(&s).highest_low, 0.7, 2e-3);
            }
        }
    }
}

/// Somebody puts 2.6 V on a line with 100 pF behind a cable of 5 uH and 10 ohm. It is a tank and swings there, 2.6 V - 2.6 V exp(-t R / 2 L) cos(w t):
/// down to 0.34 V, to 0.64 V and then to 0.89, which is no low for an input that asks for 0.8. So one edge is meant and four are swings, and none of the
/// voltages at which it turned is a level. At 0 V again it goes there once, for the clamps of the input take the rest. Driven to 0.7 V and back through a
/// resistor it makes as many edges as quickly, and each of them was meant.
#[test]
fn where_a_line_turns_while_it_swings_is_no_level() {
    for (way, kind) in WAYS {
        let mut b = Bench::new();
        b.supply("V5", 5.0);
        b.source("host", "V5", 5.0, 0.01);
        b.capacitor("bulk", "V5", "GND", 1e-6);
        b.source("line", "FAR", 0.0, 0.01);
        b.element("cable", Inductor, &["FAR", "IN"], &[("henries", 5e-6), ("dcr", 10.0)]);
        b.element("c", Capacitor, &["IN", "GND"], &[("farads", 100e-12), kind[0], kind[1]]);
        b.source("other", "CALM", 0.0, 1e3);
        b.element("d", Capacitor, &["CALM", "GND"], &[("farads", 100e-12), kind[0], kind[1]]);
        for (name, net) in [("u", "IN"), ("calm", "CALM")] {
            let input = PinDef { vil: fixed(0.8), vih: fixed(2.0), ..pin("P", PinKind::Input) };
            let pins = [(pin("VDD", PinKind::PowerIn), Some("V5")), (pin("VSS", PinKind::Ground), Some("GND")), (input, Some(net))];
            b.chip(name, Some("VDD"), 2.0, 1.8, &pins);
        }
        let d = Device::of(&b);
        let (line, other) = (d.param("line.e.volts"), d.param("other.e.volts"));
        for fidelity in BOTH {
            let what = format!("{way} {fidelity}");
            let mut s = Script::default();
            s.at(1e-3, at_once(line, 2.6)).at(2e-3, at_once(line, 0.0));
            for (i, volts) in [3.3, 0.7, 3.3, 0.7, 3.3, 0.0].into_iter().enumerate() {
                s.at(1e-3 + 1e-6 * i as f64, at_once(other, volts));
            }
            let run = d.run(&measured(&s, 3e-3), &[fidelity]);
            let (n, calm) = (run.net(d.net("IN")), run.net(d.net("CALM")));
            assert_eq!((n.rises, n.falls, n.swings), (3.0, 3.0, 4.0), "{what}");
            near(&what, n.lowest_high, 2.6, 5e-3);
            near(&what, n.highest_low, 0.0, 5e-3);
            assert_eq!((calm.rises, calm.falls, calm.swings), (3.0, 3.0, 0.0), "{what}");
            near(&what, calm.highest_low, 0.7, 5e-3);
        }
    }
}

/// Two inputs at one line, of which one takes 0.7 V for a low and the other does not. That is the level of the line whichever of the two comes first in
/// the source, and so is a high of 2 V that only one of them believes. A third input, at 6 V, never hears of the line and has no say.
#[test]
fn the_level_of_a_line_with_a_strict_input() {
    let strict = |name: &str| PinDef { vil: fixed(0.6), vih: fixed(2.3), ..pin(name, PinKind::Input) };
    let easy = |name: &str| PinDef { vil: fixed(0.8), vih: fixed(1.8), ..pin(name, PinKind::Input) };
    for swap in [false, true] {
        let mut b = Bench::new();
        b.supply("V3V3", 3.3);
        b.source("host", "V3V3", 3.3, 0.01);
        b.capacitor("bulk", "V3V3", "GND", 1e-6);
        b.source("line", "IN", 0.0, 1e3);
        b.capacitor("c", "IN", "GND", 1e-9);
        let mut inputs = [strict("P"), easy("P")];
        if swap {
            inputs.reverse();
        }
        for (i, input) in inputs.into_iter().enumerate() {
            let pins = [(pin("VDD", PinKind::PowerIn), Some("V3V3")), (pin("VSS", PinKind::Ground), Some("GND")), (input, Some("IN"))];
            b.chip(&format!("u{i}"), Some("VDD"), 2.0, 1.8, &pins);
        }
        let far = PinDef { vil: fixed(5.9), vih: fixed(6.0), ..pin("P", PinKind::Input) };
        b.chip(
            "far",
            Some("VDD"),
            2.0,
            1.8,
            &[(pin("VDD", PinKind::PowerIn), Some("V3V3")), (pin("VSS", PinKind::Ground), Some("GND")), (far, Some("IN"))],
        );
        let d = Device::of(&b);
        let line = d.param("line.e.volts");
        for fidelity in BOTH {
            let mut s = Script::default();
            // Once properly low, then once at 0.7 V, and once at 2 V.
            for (n, volts) in [3.3, 0.0, 3.3, 0.7, 3.3, 0.0, 2.0, 0.0].into_iter().enumerate() {
                s.at(1e-4 * (n + 1) as f64, at_once(line, volts));
            }
            let n = d.run(&measured(&s, 1e-3), &[fidelity]).net(d.net("IN"));
            assert_eq!((n.rises, n.falls), (4.0, 4.0), "{fidelity} {swap}");
            near(&format!("low, {fidelity} {swap}"), n.highest_low, 0.7, 2e-3);
            near(&format!("high, {fidelity} {swap}"), n.lowest_high, 2.0, 2e-3);
        }
    }
}

/// A sensor has a supply pin for its lamp besides the one for the rest. What it takes at both is its current if they hang on one net, as it is
/// its heat; on another net it is told of by that net.
#[test]
fn a_part_with_two_supply_pins() {
    for (lamp, amps) in [("V5", 21e-3), ("VLAMP", 1e-3)] {
        let mut b = stiff();
        b.source("beside", "VLAMP", 5.0, 0.01);
        b.capacitor("c", "VLAMP", "GND", 1e-6);
        let pins = [
            (pin("VDD", PinKind::PowerIn), Some("V5")),
            (pin("VDDH", PinKind::PowerIn), Some(lamp)),
            (pin("VSS", PinKind::Ground), Some("GND")),
        ];
        let chip = b.chip("u", Some("VDD"), 2.0, 1.8, &pins);
        let d = Device::of(&b);
        let mut s = Script::default();
        s.when_on(chip, Change::Load(d.pin("u.VDD"), 1e-3)).when_on(chip, Change::Load(d.pin("u.VDDH"), 20e-3));
        for fidelity in BOTH {
            let part = d.run(&measured(&s, 10e-3), &[fidelity]).part(d.part("u"));
            close(&format!("{lamp} {fidelity}: charge"), part.coulombs, amps * 10e-3, 0.02);
            close(&format!("{lamp} {fidelity}: heat"), part.joules, 21e-3 * 5.0 * 10e-3, 0.02);
        }
    }
}

/// A contact joins a charged wire with an input that lies at ground: that is high within a picosecond, and was low all the same.
#[test]
fn a_contact_that_closes_ends_the_level_before_it() {
    for (way, kind) in WAYS {
        let mut b = Bench::new();
        b.supply("V3V3", 3.3);
        b.source("host", "V3V3", 3.3, 0.01);
        b.capacitor("bulk", "V3V3", "GND", 1e-6);
        b.source("feed", "X", 12.0, 8.2e3);
        b.element("cx", Capacitor, &["X", "GND"], &[("farads", 1e-10), kind[0], kind[1]]);
        b.element("contact", Switch, &["X", "IN"], &[("ron", 0.01), ("roff", 1e12), ("closed", 1.0)]);
        b.resistor("r", "IN", "GND", 3.9e3);
        b.element("c", Capacitor, &["IN", "GND"], &[("farads", 1e-10), kind[0], kind[1]]);
        let pins = [
            (pin("VDD", PinKind::PowerIn), Some("V3V3")),
            (pin("VSS", PinKind::Ground), Some("GND")),
            (io("P", PinKind::Input), Some("IN")),
        ];
        b.chip("u", Some("VDD"), 1.24, 1.14, &pins);
        let d = Device::of(&b);
        let closed = d.param("contact.e.closed");
        let mut s = Script::default();
        s.at(1e-3, at_once(closed, 0.0)).at(2e-3, at_once(closed, 1.0));
        for fidelity in BOTH {
            let (n, what) = (d.run(&measured(&s, 3e-3), &[fidelity]).net(d.net("IN")), format!("{way} {fidelity}"));
            near(&what, n.highest_low, 0.0, 5e-3);
            close(&what, n.lowest_high, 12.0 * 3.9 / 12.1, 0.01);
        }
    }
}

/// The pin of a charge pump or a bootstrap stands far more above its supply than a diode leaves it: 13.3 V on the net of
/// a pin at 3.3 V are 13.3 V where its datasheet says so, and 3.3 V + 0.65 V + 2 ohm where it says up to 1 V.
#[test]
fn a_pin_that_stands_far_above_its_supply() {
    let absolute = Some(nihilo_ir::Range { min: -0.3, max: 60.0 });
    for (over, absolute, clamped) in [
        (Some(0.3), None, true),
        (Some(1.0), absolute, true),
        (Some(1.5), absolute, false),
        (Some(10.5), absolute, false),
        (Some(10.5), None, false),
    ] {
        let mut b = Bench::new();
        b.supply("V3V3", 3.3);
        b.source("host", "V3V3", 3.3, 0.01);
        b.source("pump", "CP", 13.3, 1e3);
        let pins = [
            (pin("VDD", PinKind::PowerIn), Some("V3V3")),
            (pin("VSS", PinKind::Ground), Some("GND")),
            (PinDef { absolute, absolute_over_supply: over, ..io("CP", PinKind::Analog) }, Some("CP")),
        ];
        b.chip("u", Some("VDD"), 2.0, 1.8, &pins);
        let d = Device::of(&b);
        for fidelity in BOTH {
            let run = d.run(&measured(&Script::default(), 1e-3), &[fidelity]);
            let (volts, what) = (run.net(d.net("CP")).max, format!("{over:?} {absolute:?} {fidelity}"));
            let amps = 9.35 / 1002.01;
            near(&what, volts, if clamped { 13.3 - 1e3 * amps } else { 13.3 }, 5e-3);
        }
    }
}

/// An input is in doubt that went from a level that is sure into the band and came back: not one that has just got out
/// of the band, or was in it when its part came on, or goes up behind its supply. One stays where it is while its
/// supply changes: that one is.
#[test]
fn levels_that_are_no_doubt() {
    for (way, kind) in WAYS {
        let mut b = Bench::new();
        b.supply("V3V3", 3.3);
        b.source("host", "V3V3", 0.0, 0.01);
        b.capacitor("bulk", "V3V3", "GND", 1e-6);
        b.source("hand", "IN", 1.5, 1e3);
        b.element("c", Capacitor, &["IN", "GND"], &[("farads", 1e-10), kind[0], kind[1]]);
        b.resistor("pull", "V3V3", "UP", 1e4);
        b.element("cu", Capacitor, &["UP", "GND"], &[("farads", 1e-10), kind[0], kind[1]]);
        b.source("still", "HELD", 3.3, 1e3);
        let pins = [
            (pin("VDD", PinKind::PowerIn), Some("V3V3")),
            (pin("VSS", PinKind::Ground), Some("GND")),
            (io("P", PinKind::Input), Some("IN")),
            (io("Q", PinKind::Input), Some("UP")),
            (io("R", PinKind::Input), Some("HELD")),
        ];
        b.chip("u", Some("VDD"), 2.0, 1.8, &pins);
        let d = Device::of(&b);
        let (host, hand) = (d.param("host.e.volts"), d.param("hand.e.volts"));
        let mut calm = Script::default();
        // The levels are 0.99 V and 2.31 V. It comes on with 1.5 V and goes down, crosses the upper level by a hair, falls back
        // below it by another, and goes on.
        calm.at(1e-6, ramp(host, 3.3, 80e-6)).at(90e-6, at_once(hand, 0.0));
        calm.at(100e-6, at_once(hand, 2.313)).at(120e-6, at_once(hand, 2.307)).at(140e-6, at_once(hand, 3.3));
        let mut wild = Script::default();
        // The same with a tenth of a volt, and a supply that goes up to 5 V and back.
        wild.at(1e-6, ramp(host, 3.3, 80e-6)).at(90e-6, at_once(hand, 0.0));
        wild.at(100e-6, at_once(hand, 2.313)).at(120e-6, at_once(hand, 2.21)).at(140e-6, at_once(hand, 3.3));
        wild.at(200e-6, at_once(hand, 5.0)).at(210e-6, at_once(host, 5.0)).at(250e-6, at_once(host, 3.3));
        for fidelity in BOTH {
            for (s, expected) in [(&calm, [0.0, 0.0, 0.0]), (&wild, [1.0, 0.0, 1.0])] {
                let run = d.run(&measured(s, 300e-6), &[fidelity]);
                let seen = ["u.P", "u.Q", "u.R"].map(|p| run.pin(d.pin(p)).doubtful);
                assert_eq!(seen, expected, "{way} {fidelity}");
            }
        }
    }
}

/// A transistor that lets 2 A through at (4 V - 2 V)^2 / 2, whatever lies across it.
const STEADY: [(&str, f64); 3] = [("vto", 2.0), ("kp", 1.0), ("lambda", 0.0)];

/// The worst window of each width: s, J, V averaged by the heat, and s at which it began.
fn strains(run: &Run, part: usize) -> Vec<[f64; 4]> {
    let mine = run.answers("strain", part).into_iter().map(|(_, x)| x);
    mine.map(|x| [1e-4 * 2f64.powi(x[0] as i32), x[1], x[2], x[3]]).collect()
}

/// Whoever asks every millisecond asks a hundred thousand times.
#[test]
fn a_question_leaves_nothing_behind() {
    let mut b = Bench::new();
    b.supply("V", 24.0);
    b.source("host", "V", 24.0, 1e-3);
    let pins =
        vec![(pin("G", PinKind::Passive), Some("GND")), (pin("D", PinKind::Passive), Some("V")), (pin("S", PinKind::Passive), Some("GND"))];
    b.assembly("off", PartClass::Transistor, &pins, &[(Nmos, &["D", "G", "S"], &STEADY)]);
    let d = Device::of(&b);
    let asked = |times: usize| "1000000000 strains\n".repeat(times) + "1000000000 memory\n";
    let run = d.run(&(asked(100) + &asked(20_000) + "1000000000 end\n"), &["fast"]);
    let held: Vec<f64> = run.answers("memory", 0).into_iter().map(|(_, x)| x[0]).collect();
    // A copy of even this circuit has several kilobytes: twenty thousand of them would be many times what the program needs.
    assert!(held.len() == 2 && held[1] < 1.5 * held[0], "{held:?}");
}

/// 24 V and 2 A for 2 ms: each window that fits in has 48 W, and each wider one all of the 96 mJ. A capacitor of 470 uF behind the same
/// transistor gets 24 V at 2 A as well, which ends after 5.64 ms, and leaves C V^2 / 2 in the transistor as in any other.
#[test]
fn volts_and_amperes_at_once() {
    const FARADS: f64 = 470e-6;
    for fidelity in BOTH {
        let mut b = Bench::new();
        b.supply("V", 24.0);
        b.source("host", "V", 24.0, 1e-3);
        b.source("hand", "G", 0.0, 10.0);
        let pins = |d| {
            vec![(pin("G", PinKind::Passive), Some("G")), (pin("D", PinKind::Passive), Some(d)), (pin("S", PinKind::Passive), Some("GND"))]
        };
        let short = b.assembly("short", PartClass::Transistor, &pins("V"), &[(Nmos, &["D", "G", "S"], &STEADY)]);
        let fills = b.assembly("fills", PartClass::Transistor, &pins("D"), &[(Nmos, &["D", "G", "S"], &STEADY)]);
        b.capacitor("c", "V", "D", FARADS);
        b.resistor("r", "V", "D", 1e6);
        let d = Device::of(&b);
        let hand = d.param("hand.e.volts");
        let mut s = Script::default();
        s.at(300.33e-3, at_once(hand, 4.0)).at(302.33e-3, at_once(hand, 0.0));
        let run = d.run(&format!("{}399900000000 strains\n", measured(&s, 400e-3)), &[fidelity]);
        assert_eq!(run.error(), None);
        let seen = strains(&run, short);
        assert_eq!(seen.len(), 11);
        for [width, joules, volts, from] in seen {
            let what = format!("{fidelity}, {width} s");
            close(&what, joules, 48.0 * width.min(2e-3), 2e-3);
            close(&what, volts, 24.0, 1e-3);
            assert!(
                from <= 300.33e-3 + 2e-3 - width.min(2e-3) + 0.02 * width && from + width >= 300.33e-3 + 0.98 * width.min(2e-3),
                "{what}: {from}"
            );
        }
        // The capacitor for as long as it is on, from 24 V down to 24 V - 2 A x 2 ms / C.
        for [width, joules, volts, _] in strains(&run, fills) {
            let (t, slope) = (width.min(2e-3), 2.0 / FARADS);
            let what = format!("{fidelity}, {width} s, a capacitor");
            close(&what, joules, 2.0 * (24.0 * t - slope * t * t / 2.0), 0.02);
            let square = 24.0 * 24.0 * t - 24.0 * slope * t * t + slope * slope * t * t * t / 3.0;
            close(&what, volts, square / (24.0 * t - slope * t * t / 2.0), 0.01);
        }
        let mut s = Script::default();
        s.at(300.33e-3, at_once(hand, 4.0));
        let run = d.run(&format!("{}499900000000 strains\n", measured(&s, 500e-3)), &[fidelity]);
        let all = strains(&run, fills)[7];
        close("all that a capacitor costs, J", all[1], FARADS * 24.0 * 24.0 / 2.0, 0.02);
    }
}

/// Whoever asks to be called when a pin has moved is called once, at the moment that the formula of an RC network names, whichever way
/// that is solved, and on a supply that a load pulls down as well. The final word looks for itself.
#[test]
fn a_pin_that_has_moved_calls() {
    for (way, kind) in WAYS {
        let mut b = Bench::new();
        b.supply("V3V3", 3.3);
        b.source("host", "V3V3", 3.3, 1.0);
        b.capacitor("bulk", "V3V3", "GND", 100e-6);
        b.element("load", Load, &["V3V3", "GND"], &[("amps", 0.0), ("volts_min", 0.1)]);
        b.source("hand", "IN", 1.0, 1e3);
        b.element("c", Capacitor, &["IN", "GND"], &[("farads", 1e-6), kind[0], kind[1]]);
        let pins = |i| {
            vec![(pin("VDD", PinKind::PowerIn), Some("V3V3")), (pin("VSS", PinKind::Ground), Some("GND")), (io("P", PinKind::Input), i)]
        };
        let (u, w) = (b.chip("u", Some("VDD"), 2.0, 1.8, &pins(Some("IN"))), b.chip("w", Some("VDD"), 2.0, 1.8, &pins(None)));
        let d = Device::of(&b);
        let mut s = Script::default();
        // tau = 1 ms: from 1 V to 1.5 V on the way to 3 V, and 100 mV of a supply on its way down by 0.3 A x 1 ohm with 0.1 ms.
        s.at(10e-3, at_once(d.param("hand.e.volts"), 3.0)).at(20e-3, at_once(d.param("load.e.amps"), 0.3));
        let asks =
            format!("9900000000 eye {} 0.5\n9900000000 eye {} 0.1\n9900000000 eye {} 0.1\n", d.pin("u.P"), d.pin("w.VDD"), d.pin("w.P"));
        let text = format!("{}{asks}", measured(&s, 30e-3));
        let run = d.run(&text, &["fast"]);
        assert_eq!(run.error(), None, "{way}");
        let (first, second) = (run.answers("moved", u), run.answers("moved", w));
        assert_eq!((first.len(), second.len()), (1, 1), "{way}: {first:?} {second:?}");
        near(way, first[0].0 as f64 * 1e-12, 10e-3 + 1e-3 * (2.0f64 / 1.5).ln(), 0.5e-6);
        near(way, second[0].0 as f64 * 1e-12, 20e-3 + 0.1e-3 * (0.3f64 / 0.2).ln(), 1e-6);
        let exact = d.run(&text, &["exact"]);
        assert!(exact.answers("moved", u).is_empty() && exact.answers("eye", d.pin("u.P"))[0].1 == [0.0], "{way}");
    }
}

/// On its way up a supply takes its signals along; what they do then says nothing
/// about their drivers.
#[test]
fn levels_while_a_supply_comes_up() {
    for (way, kind) in WAYS {
        let mut b = Bench::new();
        b.supply("V3V3", 3.3);
        b.source("host", "V3V3", 2.4, 0.01);
        b.capacitor("bulk", "V3V3", "GND", 1e-6);
        b.source("hand", "IN", 1.2, 1e3);
        b.element("c", Capacitor, &["IN", "GND"], &[("farads", 1e-9), kind[0], kind[1]]);
        let pins = [
            (pin("VDD", PinKind::PowerIn), Some("V3V3")),
            (pin("VSS", PinKind::Ground), Some("GND")),
            (io("P", PinKind::Input), Some("IN")),
        ];
        b.chip("u", Some("VDD"), 2.0, 1.8, &pins);
        let d = Device::of(&b);
        let (host, hand) = (d.param("host.e.volts"), d.param("hand.e.volts"));
        let mut s = Script::default();
        // Levels between 0.72 V and 1.68 V nobody guarantees, a slow edge, and a high
        // that sags.
        s.at(10e-6, at_once(hand, 0.9)).at(20e-6, ramp(hand, 2.4, 120e-6));
        s.at(150e-6, at_once(hand, 1.5)).at(170e-6, at_once(hand, 2.4));
        // Then the supply is there and all is well.
        s.at(300e-6, at_once(host, 3.3)).at(300e-6, at_once(hand, 3.3));
        s.at(400e-6, at_once(hand, 0.0)).at(450e-6, at_once(hand, 3.3));
        for fidelity in BOTH {
            let run = d.run(&measured(&s, 500e-6), &[fidelity]);
            let n = run.net(d.net("IN"));
            // A source that moves is solved in steps in both ways.
            let share = share("solver", fidelity);
            assert_eq!((n.rises, n.falls, run.pin(d.pin("u.P")).doubtful), (2.0, 1.0, 0.0), "{way} {fidelity}");
            close("lowest high", n.lowest_high, 3.3, share);
            near("highest low", n.highest_low, 0.0, 1e-3);
            close("rise", n.rise, 1e3 * (1e-9 + 5e-12 + 2.0 * 2e-12) * (0.7f64 / 0.3).ln(), share);
        }
    }
}

/// Two chips on 3.3 V. One drives a line, the other listens; both have pull-ups.
/// A net that goes down with the supply of its driver leaves its level where that switches,
/// not where the way down began. Whoever reads it has a supply of his own.
#[test]
fn levels_of_a_driver_whose_supply_sinks() {
    for (way, kind) in WAYS {
        let mut b = stiff();
        b.supply("V3V3", 3.3);
        b.source("sinks", "V3V3", 3.3, 0.01);
        b.capacitor("bulk33", "V3V3", "GND", 1e-6);
        let pins = [
            (pin("VDD", PinKind::PowerIn), Some("V3V3")),
            (pin("VSS", PinKind::Ground), Some("GND")),
            (io("P1", PinKind::Bidir), Some("NEAR")),
        ];
        let driver = b.chip("u1", Some("VDD"), 2.0, 1.8, &pins);
        b.resistor("r", "NEAR", "FAR", 1e3);
        b.resistor("down", "FAR", "GND", 1e6);
        b.element("c", Capacitor, &["FAR", "GND"], &[("farads", 1e-9), kind[0], kind[1]]);
        b.chip(
            "u2",
            Some("VDD"),
            2.0,
            1.8,
            &[(pin("VDD", PinKind::PowerIn), Some("V5")), (pin("VSS", PinKind::Ground), Some("GND")), (input("P"), Some("FAR"))],
        );
        let d = Device::of(&b);
        let (p1, volts) = (d.pin("u1.P1"), d.param("sinks.e.volts"));
        // It pulls the net down at once, or lets go and leaves that to the resistor, which
        // hardly moves it in the first step.
        for end in [Out::Low, Out::Z] {
            let mut s = Script::default();
            s.when_on(driver, Change::Drive(p1, Out::High));
            s.at(1e-3, ramp(volts, 1.9, 3e-3)).at(2e-3, Change::Drive(p1, end));
            for fidelity in BOTH {
                let run = d.run(&measured(&s, 5e-3), &[fidelity]);
                let (far, what) = (run.net(d.net("FAR")), format!("{way} {fidelity} {end:?}"));
                assert_eq!((far.rises, far.falls), (1.0, 1.0), "{what}");
                near(&what, far.lowest_high, 2.6 * 1e3 / 1001.04, 2e-3);
            }
        }
    }
}

fn two_chips() -> Bench {
    let mut b = Bench::new();
    b.supply("V3V3", 3.3);
    b.source("host", "V3V3", 3.3, 0.01);
    b.capacitor("bulk", "V3V3", "GND", 1e-6);
    let pins = |line| {
        [
            (pin("VDD", PinKind::PowerIn), Some("V3V3")),
            (pin("VSS", PinKind::Ground), Some("GND")),
            (io("P1", PinKind::Bidir), Some(line)),
            (io("P2", PinKind::Bidir), None),
        ]
    };
    b.chip("u1", Some("VDD"), 2.0, 1.8, &pins("OUT"));
    b.chip("u2", Some("VDD"), 2.0, 1.8, &pins("IN"));
    b
}

/// What leaves an output stage: the largest current after a low-pass of 1 us, so not
/// the 80 mA with which it charges the picofarads of its net.
#[test]
fn currents_of_an_output() {
    for (way, kind) in WAYS {
        let mut b = two_chips();
        b.resistor("load", "OUT", "GND", 1e3);
        b.element("c", Capacitor, &["OUT", "GND"], &[("farads", 100e-12), kind[0], kind[1]]);
        let d = Device::of(&b);
        let p1 = d.pin("u1.P1");
        let mut s = Script::default();
        s.at(100e-6, Change::Drive(p1, Out::High)).at(200e-6, Change::Drive(p1, Out::Low));
        s.at(300e-6, Change::Pull(p1, Out::High)).at(300e-6, Change::Drive(p1, Out::Z));
        for fidelity in BOTH {
            let share = share(way, fidelity);
            let run = d.run(&measured(&s, 400e-6), &[fidelity]);
            let (pin, chip, load) = (run.pin(p1), run.part(d.part("u1")), run.part(d.part("load")));
            // 40 ohms into 1 kilohm; the charge of the capacitor, which comes within
            // 5 ns, adds a decline of 1 us to the low-pass.
            let steady = 3.3 / 1040.0;
            let charge = (100e-12 + 7e-12 + 2.0 * 2e-12) * 3.3 * 1000.0 / 1040.0 * (1000.0f64 / 1040.0);
            close("drive", pin.drive_amps, steady, 0.02);
            // Everything that enters its supply pin: the stage while it drives high,
            // then the pull-up.
            let pulled = 3.3 / 46e3;
            let coulombs = steady * 100e-6 + charge + pulled * 100e-6;
            close("coulombs", chip.coulombs, coulombs, 1e-3 + share);
            close("peak", chip.peak_amps, steady, 0.02);
            close("volts", chip.peak_volts, 3.3, 1e-3);
            close("coulombs of the load", load.coulombs, steady * 100e-6 + pulled * 100e-6, 1e-3 + share);
            close("heat of the load", load.joules, 1e3 * (steady * steady + pulled * pulled) * 100e-6, 1e-3 + 2.0 * share);
            close("its peak", load.peak_watts, 1e3 * steady * steady, 1e-3 + share);
        }
    }
}

/// Protection of a pin that is held at 6 V, then at -3 V, for 2 ms each.
#[test]
fn currents_of_protection() {
    for (way, kind) in WAYS {
        let mut b = two_chips();
        b.element("c", Capacitor, &["OUT", "GND"], &[("farads", 10e-12), kind[0], kind[1]]);
        let d = Device::of(&b);
        let (p1, out) = (d.pin("u1.P1"), d.net("OUT"));
        let source = |volts| Change::Inject(out, Injected::Source { volts, ohms: 1e3 });
        let mut s = Script::default();
        s.at(1e-3, source(6.0)).at(3e-3, Change::Inject(out, Injected::None));
        s.at(10e-3, source(-3.0)).at(12e-3, Change::Inject(out, Injected::None));
        for fidelity in BOTH {
            let share = 1e-3 + share(way, fidelity);
            let run = d.run(&measured(&s, 9e-3), &[fidelity]);
            let pin = run.pin(p1);
            // Through 1 kilohm and 2 ohms into the supply 0.65 V above it. A step that is
            // off by a millivolt is off by half a milliampere here.
            let above = (6.0 - 3.95) / 1002.0;
            let rough = if fidelity == "fast" { 0.5e-3 } else { 0.1e-3 };
            near("peak", pin.clamp_amps, above, rough);
            close("sustained", pin.clamp_sustained_amps, above * (1.0 - (-2.0f64).exp()), share);
            close("charge", pin.clamp_coulombs, above * 2e-3, share);
            close("highest", pin.max, 3.95 + 2.0 * above, share);
            near("over the supply", pin.over_supply, 0.65 + 2.0 * above, 1e-3);
            // The source delivers at the net; the charge goes back into the supply.
            let supply = run.supply();
            let host = 3.3 * (1e-6 + 6e-12 * 2.0);
            close("charge delivered", supply[0], host, 2e-3);

            let run = d.run(&measured(&s, 20e-3), &[fidelity]);
            let pin = run.pin(p1);
            let below = (3.0 - 0.65) / 1002.0;
            near("peak", pin.clamp_amps, below, rough);
            close("charge", pin.clamp_coulombs, (above + below) * 2e-3, share);
            close("lowest", pin.min, -0.65 - 2.0 * below, share);
        }
    }
}

/// A source of a milliohm goes straight to 5 V and back within 2 ms, past the 3.95 V at
/// which the protection of a pin begins. The supply behind it has 10 milliohms.
#[test]
fn protection_on_a_slope() {
    let mut b = two_chips();
    b.source("slope", "OUT", 0.0, 0.001);
    let d = Device::of(&b);
    let (volts, p1) = (d.param("slope.e.volts"), d.pin("u1.P1"));
    let mut s = Script::default();
    s.at(1e-3, ramp(volts, 5.0, 2e-3)).at(2e-3, ramp(volts, 0.0, 3e-3));
    let (most, span) = ((5.0 - 3.95) / 2.011, 2e-3 * (5.0 - 3.95) / 5.0);
    let heat = span * (0.65 * most / 2.0 + 2.0 * most * most / 3.0);
    for (fidelity, share) in [("fast", 0.02), ("exact", 5e-3)] {
        let run = d.run(&measured(&s, 4e-3), &[fidelity]);
        let pin = run.pin(p1);
        close(&format!("{fidelity}: peak"), pin.clamp_amps, most, 1e-3);
        close(&format!("{fidelity}: charge"), pin.clamp_coulombs, most * span / 2.0, share);
        close(&format!("{fidelity}: over the supply"), pin.over_supply, 0.65 + 2.0 * most, 1e-3);
        close(&format!("{fidelity}: heat"), run.part(d.part("u1")).joules, heat, share);
    }
}

/// What still goes through the protection of a pin that pulls its net out of it: 8 V
/// are switched off, 1 uF is left at 4.44 V.
#[test]
fn the_end_of_protection() {
    for (way, kind) in WAYS {
        let mut b = Bench::new();
        for (name, volts) in [("V3V3", 3.3), ("V8", 8.0)] {
            b.supply(name, volts);
            b.source(&format!("{name}.source"), name, volts, 1e-3);
            b.capacitor(&format!("{name}.bulk"), name, "GND", 100e-6);
        }
        let pins = [
            (pin("VDD", PinKind::PowerIn), Some("V3V3")),
            (pin("VSS", PinKind::Ground), Some("GND")),
            (io("P1", PinKind::Bidir), Some("OUT")),
        ];
        let u = b.chip("u1", Some("VDD"), 2.5, 2.4, &pins);
        b.element("c", Capacitor, &["OUT", "GND"], &[("farads", 1e-6), kind[0], kind[1]]);
        b.element("sw", Switch, &["V8", "OUT"], &[("ron", 10.0), ("roff", 1e12), ("closed", 1.0)]);
        let d = Device::of(&b);
        let p1 = d.pin("u1.P1");
        let mut s = Script::default();
        s.when_on(u, Change::Drive(p1, Out::Low));
        s.at(1e-3, at_once(d.param("sw.e.closed"), 0.0));
        // 40 ohms to ground, 2 ohms to 3.95 V, and at first 10 ohms to 8 V.
        let start = (8.0 / 10.0 + 3.95 / 2.0) / (0.1 + 0.025 + 0.5);
        let (goal, tau) = (3.95 / 2.0 / 0.525, 1e-6 / 0.525);
        let until = tau * f64::ln((start - goal) / (3.95 - goal));
        let charge = ((goal - 3.95) * until + (start - 3.95) * tau) / 2.0;
        for fidelity in BOTH {
            let text = format!("{}{} reset\n{t} stats\n{t} end\n", s.text(), ps(1e-3), t = ps(1.1e-3));
            let pin = d.run(&text, &[fidelity]).pin(p1);
            close(&format!("{way} {fidelity}: peak"), pin.clamp_amps, (start - 3.95) / 2.0, 2e-3);
            close(&format!("{way} {fidelity}: charge"), pin.clamp_coulombs, charge, 5e-3);
        }
    }
}

/// The sheet of an AP2112K (Diodes, page 4) has 55 uA for one that works and 0.01 uA for one that is switched off:
/// what a cell in a drawer lives on.
#[test]
fn a_regulator_that_is_off_takes_nothing_for_itself() {
    let mut b = Bench::new();
    b.source("cell", "BAT", 3.7, 0.1);
    b.source("knob", "EN", 0.0, 1e3);
    let ldo = [("volts", 3.3), ("dropout_ohms", 0.4), ("limit", 0.4), ("iq", 55e-6), ("en_volts", 1.0)];
    b.element("ldo", Ldo, &["BAT", "V3V3", "GND", "EN"], &ldo);
    let d = Device::of(&b);
    for (knob, amps) in [(0.0, 0.0), (0.4, 0.0), (3.0, 55e-6)] {
        let mut s = Script::default();
        s.at(1e-6, at_once(d.param("knob.e.volts"), knob));
        for fidelity in BOTH {
            let run = d.run(&measured(&s, 10e-3), &[fidelity]);
            near(&format!("from the cell with {knob} V at EN"), run.supply()[0], amps * 10e-3, 2e-9);
        }
    }
}

/// Its supply is torn off, its output shorted, and 5 V come through 47 kilohms to its enable pin, whose diode charges what is left of the supply. A
/// regulator that asked for nothing but the volts at that pin was on, had pulled both down within a nanosecond, was off again, and so on for ever.
/// With as little as that no chip conducts: it lets through what comes, some 83 uA, and stands still between half a volt and one.
#[test]
fn a_regulator_that_is_fed_through_its_enable_pin_stands_still() {
    let mut b = Bench::new();
    b.supply("V5", 5.0).supply("VIN", 5.0);
    b.source("bus", "V5", 5.0, 0.1);
    b.resistor("up", "V5", "EN", 47e3);
    b.resistor("down", "EN", "GND", 100e3);
    b.resistor("leak", "VIN", "GND", 10e6);
    b.capacitor("stray", "VIN", "GND", 5e-12);
    b.capacitor("pin", "EN", "GND", 5e-12);
    b.element("clamp", Diode, &["EN", "VIN"], &[("is", 1e-14), ("n", 1.0), ("rs", 10.0)]);
    let ldo = [("volts", 3.3), ("dropout_ohms", 1.3), ("limit", 0.6), ("iq", 40e-6), ("en_volts", 0.75)];
    b.element("ldo", Ldo, &["VIN", "OUT", "GND", "EN"], &ldo);
    b.resistor("short", "OUT", "GND", 10e-3);
    let d = Device::of(&b);
    for fidelity in BOTH {
        let run = d.run(&measured(&Script::default(), 5e-3), &[fidelity, "time"]);
        assert!(run.error().is_none(), "{:?}", run.error());
        let solves = run.time().solves;
        println!("{fidelity}: {solves} calls of a solver, VIN {:?} EN {:?}", run.net(d.net("VIN")), run.net(d.net("EN")));
        assert!(solves < 2000.0, "{fidelity}: {solves} calls of a solver");
        // What comes through 47 kilohms less what 100 take away goes through the diode and out at the short.
        let (vin, en) = (run.net(d.net("VIN")).last, run.net(d.net("EN")).last);
        let through = (5.0 - en) / 47e3 - en / 100e3;
        near("volts of the diode", en - vin, 0.02585 * (through / 1e-14).ln() + 10.0 * through, 5e-3);
        assert!(vin > 0.5 && vin < 0.6, "{fidelity}: {vin} V");
    }
}

/// The far side of an isolator wakes up: a switch that lets 10 mA through feeds the upper transistor of an output, and nothing holds the volts
/// between both. First the transistor has to stand far in its bend to take 10 mA, for the line is still low. From below that bend a round of
/// Newton leads to the supply, from there back below it, and with every sixth round going half its way that was a circle of six, for ever.
#[test]
fn a_switch_at_its_limit_wakes_up_in_front_of_a_transistor() {
    let mut b = Bench::new();
    b.source("supply", "IN", 2.5, 0.05);
    b.source("knob", "EN", 0.0, 1.0);
    b.source("far", "FAR", 0.0, 0.05);
    let pins: Vec<_> = ["IN", "EN", "OUT", "GND"].into_iter().map(|name| (pin(name, PinKind::Passive), Some(name))).collect();
    let switch = [("volts", 10.0), ("dropout_ohms", 1.0), ("limit", 10e-3), ("en_volts", 1.0)];
    let elements: [Inside; 3] = [
        (Ldo, &["IN", "on", "GND", "EN"], &switch),
        (Resistor, &["on", "GND"], &[("ohms", 100e3)]),
        (Pmos, &["OUT", "GND", "on"], &[("vto", 1.0), ("kp", 5.0), ("rds", 49.0)]),
    ];
    b.assembly("u1", PartClass::Other, &pins, &elements);
    b.resistor("load", "OUT", "FAR", 1e3);
    let d = Device::of(&b);
    for volts in (0..14).map(|n| 2.0 + 0.1 * f64::from(n)) {
        for far in (0..10).map(|n| 0.1 * f64::from(n)) {
            let mut s = Script::default();
            s.at(0.0, at_once(d.param("supply.e.volts"), volts)).at(0.0, at_once(d.param("far.e.volts"), far));
            s.at(1e-6, at_once(d.param("knob.e.volts"), 3.0));
            // The channel, its resistance and the load share what the switch leaves.
            let [mut amps, mut channel] = [0.0, 0.0];
            for _ in 0..50 {
                let on = volts - 1.05 * amps;
                channel = amps / (5.0 * (on - 1.0 - channel / 2.0));
                amps = (on - channel - far) / 1049.05;
            }
            for fidelity in BOTH {
                let run = d.run(&measured(&s, 1e-4), &[fidelity]);
                let what = format!("behind the transistor, {volts} V over {far} V, {fidelity}");
                assert!(run.error().is_none(), "{what}: {:?}", run.error());
                near(&what, run.net(d.net("OUT")).last, far + 1000.05 * amps, 1e-3);
            }
        }
    }
}

/// A switch with a supply of its own, as the VBIAS of a TPS22860 is one, lets 0.3 V through as well as 5 V: it draws nothing from its input for itself.
#[test]
fn a_switch_with_a_supply_of_its_own_lets_little_through() {
    for (iq, wanted) in [(0.0, 0.3 * 100.0 / 100.92), (1e-6, 0.0)] {
        let mut b = Bench::new();
        b.supply("IN", 0.3).supply("BIAS", 3.3);
        b.source("low", "IN", 0.3, 1e-3);
        b.source("bias", "BIAS", 3.3, 0.1);
        let pass =
            [("volts", 6.6), ("dropout_ohms", 0.92), ("limit", 4.0), ("iq", iq), ("en_volts", 1.57), ("out_ohms", 1e-4), ("line", 0.0)];
        b.element("pass", Ldo, &["IN", "OUT", "GND", "BIAS"], &pass);
        b.resistor("load", "OUT", "GND", 100.0);
        let d = Device::of(&b);
        for fidelity in BOTH {
            let run = d.run(&measured(&Script::default(), 1e-3), &[fidelity]);
            near("behind the switch", run.net(d.net("OUT")).last, wanted, 1e-4);
        }
    }
}

/// No chip draws anything from the 0.2 V of a meter: neither a regulator, with an enable
/// or without, nor a load, nor what a model asks for. From 0.5 V to 1 V they wake up.
#[test]
fn nothing_works_below_half_a_volt() {
    let mut b = Bench::new();
    b.supply("V5", 5.0).supply("V3V3", 3.3);
    b.source("meter", "V5", 0.2, 1000.0);
    let ldo = [("volts", 3.3), ("dropout_ohms", 0.4), ("limit", 0.4), ("iq", 1e-3)];
    b.element("ldo", Ldo, &["V5", "V3V3", "GND", "V5"], &ldo);
    b.resistor("behind", "V3V3", "GND", 100.0);
    b.element("load", Load, &["V5", "GND"], &[("amps", 2e-3)]);
    // Its model asks for current from 0.1 V on.
    let u = b.chip("u1", Some("VDD"), 0.1, 0.05, &[(pin("VDD", PinKind::PowerIn), Some("V5")), (pin("VSS", PinKind::Ground), Some("GND"))]);
    let d = Device::of(&b);
    let mut s = Script::default();
    s.when_on(u, Change::Load(d.pin("u1.VDD"), 4e-3));
    for fidelity in BOTH {
        let run = d.run(&measured(&s, 1e-3), &[fidelity]);
        near("what a meter leaves on the supply", run.net(d.net("V5")).last, 0.2, 20e-6);
        near("behind the regulator", run.net(d.net("V3V3")).last, 0.0, 20e-6);
    }
    for (volts, share) in [(0.49, 0.0), (0.75, 0.5), (0.95, 0.9)] {
        let mut s = s.clone();
        s.at(1e-6, at_once(d.param("meter.e.ohms"), 1e-3)).at(1e-6, at_once(d.param("meter.e.volts"), volts));
        for fidelity in BOTH {
            let run = d.run(&measured(&s, 10e-3), &[fidelity]);
            for (part, amps) in [("ldo", 0.0), ("load", 2e-3), ("u1", 4e-3)] {
                near(&format!("{part} at {volts} V"), run.part(d.part(part)).coulombs, share * amps * 10e-3, 2e-3 * amps * 10e-3 + 1e-9);
            }
            // All together, the regulator for itself included.
            near(&format!("the source at {volts} V"), run.supply()[0], share * 7e-3 * 10e-3, 2e-7);
        }
    }
}

/// Half a microsecond of current makes 1 - 1/sqrt(e) of a peak.
#[test]
fn peaks_of_short_pulses() {
    let mut b = two_chips();
    b.outside("sink", Load, &["V3V3", "GND"], &[("amps", 0.0)]);
    b.outside("heater", Switch, &["OUT", "GND"], &[("ron", 100.0), ("roff", 1e12)]);
    let d = Device::of(&b);
    let (sink, heater, vdd) = (d.param("sink.e.amps"), d.param("heater.e.closed"), d.pin("u2.VDD"));
    let mut s = Script::default();
    s.at(100e-6, at_once(sink, 0.1)).at(100.5e-6, at_once(sink, 0.0));
    s.at(200e-6, Change::Load(vdd, 0.05)).at(200.5e-6, Change::Load(vdd, 0.0));
    s.at(300e-6, Change::Drive(d.pin("u1.P1"), Out::High));
    s.at(400e-6, at_once(heater, 1.0)).at(400.5e-6, at_once(heater, 0.0));
    let part = 1.0 - (-0.5f64).exp();
    for fidelity in BOTH {
        let run = d.run(&measured(&s, 500e-6), &[fidelity]);
        let (sink, chip, heater) = (run.part(d.part("sink")), run.part(d.part("u2")), run.part(d.part("heater")));
        close("peak of a load", sink.peak_amps, 0.1 * part, 5e-3);
        close("its charge", sink.coulombs, 0.1 * 0.5e-6, 1e-3);
        close("its heat", sink.peak_watts, 3.3 * 0.1 * part, 0.01);
        close("peak of a chip", chip.peak_amps, 0.05 * part, 5e-3);
        close("its charge", chip.coulombs, 0.05 * 0.5e-6, 5e-3);
        // 40 ohms of the pin and 100 of the heater.
        close("peak through a pin", heater.peak_amps, 3.3 / 140.0 * part, 0.02);
        close("volts", heater.peak_volts, 3.3, 5e-3);
    }
}

/// An output charges 109 pF through 40 ohms, once, and nobody looks for a long time. What
/// the low-pass makes of that turns after some 20 ns.
#[test]
fn peaks_of_pulses_long_over() {
    for (way, kind) in WAYS {
        let mut b = two_chips();
        b.element("c", Capacitor, &["OUT", "GND"], &[("farads", 100e-12), kind[0], kind[1]]);
        let d = Device::of(&b);
        let mut s = Script::default();
        s.at(100e-6, Change::Drive(d.pin("u1.P1"), Out::High));
        let (farads, lag) = (109e-12, 1e-6);
        // a (e^(-t/tau) - e^(-t/lag)) where its two parts fall equally fast.
        let crest = |tau: f64, a: f64| {
            let turn = f64::ln(lag / tau) * lag * tau / (lag - tau);
            a * tau / (lag - tau) * ((-turn / lag).exp() - (-turn / tau).exp())
        };
        let tau = 40.0 * farads;
        let (amps, watts) = (crest(tau, 3.3 / 40.0), crest(tau / 2.0, 3.3 * 3.3 / 40.0));
        for fidelity in BOTH {
            for later in [30e-9, 1e-6, 50e-6, 5e-3] {
                let run = d.run(&measured(&s, 100e-6 + later), &[fidelity]);
                let (pin, chip) = (run.pin(d.pin("u1.P1")), run.part(d.part("u1")));
                close(&format!("{way} {fidelity}: stage after {later} s"), pin.drive_amps, amps, 0.01);
                close(&format!("{way} {fidelity}: supply after {later} s"), chip.peak_amps, amps, 0.01);
                close(&format!("{way} {fidelity}: heat after {later} s"), chip.peak_watts, watts, 0.01);
            }
        }
    }
}

/// A current between two nets starts from nothing, grows and dies away until only a trickle
/// is left, and so does what a meter behind the low-pass shows of it, again and again on top
/// of what is there. Whoever asks on the way sees it as high as it is by then. Against a count
/// in small steps.
#[test]
fn peaks_between_two_nets() {
    const STEP: f64 = 1e-9;
    const TRICKLE: f64 = 1e6;
    const ENDS: [f64; 4] = [10.1e-6, 10.4e-6, 12.1e-6, 30e-6];
    let long = vec![(10e-6, Out::High)];
    let short =
        [(10.0, Out::High), (10.3, Out::Low), (10.5, Out::High), (12.0, Out::Low), (12.2, Out::High), (12.4, Out::Z), (15.0, Out::Low)];
    let short = short.map(|(at, out)| (at * 1e-6, out)).to_vec();
    let burst = (0..40).map(|n| (10e-6 + n as f64 * 350e-9, if n % 2 == 0 { Out::High } else { Out::Low })).collect();
    for (pattern, changes) in [("long", long), ("short", short), ("burst", burst)] {
        for (big, ohms) in [(1e-9, 330.0), (1e-9, 2e3), (100e-12, 1e3), (100e-12, 4.7e3)] {
            // Two pins of 2 pF and one of a chip with 7 at each net, 40 ohms in the output.
            let (farads, stage) = (big + 11e-12, 40.0);
            // Both voltages, and behind their low-passes the current and heat of the output,
            // those of the resistor, and the current from the supply.
            let mut x = [0.0f64; 7];
            let (mut peak, mut charge, mut heat) = ([0.0f64; 7], 0.0, 0.0);
            let mut seen = Vec::new();
            for n in 0..=(30e-6 / STEP) as usize {
                let t = n as f64 * STEP;
                if ENDS.iter().any(|end| (end - t).abs() < STEP / 2.0) {
                    seen.push((peak, charge, heat));
                }
                let out = changes.iter().rev().find(|(at, _)| *at <= t + STEP / 2.0).map_or(Out::Z, |(_, out)| *out);
                let flows = |x: &[f64; 7]| {
                    let drive = match out {
                        Out::High => (3.3 - x[0]) / stage,
                        Out::Low => -x[0] / stage,
                        _ => 0.0,
                    };
                    (drive, (x[0] - x[1]) / ohms)
                };
                let slope = |x: &[f64; 7]| {
                    let (i, j) = flows(x);
                    let supply = if out == Out::High { i } else { 0.0 };
                    let low = [i, i * i * stage, j, j * j * ohms, supply];
                    let mut k = [(i - j) / farads, (j - x[1] / TRICKLE) / (farads + 2e-12), 0.0, 0.0, 0.0, 0.0, 0.0];
                    (0..5).for_each(|m| k[2 + m] = (low[m] - x[2 + m]) / 1e-6);
                    k
                };
                let ahead = |by: f64, k: &[f64; 7]| std::array::from_fn(|i| x[i] + by * k[i]);
                let k1 = slope(&x);
                let k2 = slope(&ahead(STEP / 2.0, &k1));
                let k3 = slope(&ahead(STEP / 2.0, &k2));
                let k4 = slope(&ahead(STEP, &k3));
                let next: [f64; 7] = std::array::from_fn(|i| x[i] + STEP / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]));
                let (a, b) = (flows(&x).1, flows(&next).1);
                charge += (a.abs() + b.abs()) / 2.0 * STEP;
                heat += (a * a + b * b) / 2.0 * ohms * STEP;
                x = next;
                (0..7).for_each(|i| peak[i] = peak[i].max(x[i].abs()));
            }
            for (way, kind) in WAYS {
                let mut b = two_chips();
                b.element("ca", Capacitor, &["OUT", "GND"], &[("farads", big), kind[0], kind[1]]);
                b.element("cb", Capacitor, &["IN", "GND"], &[("farads", big), kind[0], kind[1]]);
                b.resistor("r", "OUT", "IN", ohms);
                b.resistor("trickle", "IN", "GND", TRICKLE);
                let d = Device::of(&b);
                let mut s = Script::default();
                for (at, out) in &changes {
                    s.at(*at, Change::Drive(d.pin("u1.P1"), *out));
                }
                for ((end, (peak, charge, heat)), fidelity) in ENDS.iter().zip(&seen).flat_map(|e| BOTH.map(|f| (e, f))) {
                    let run = d.run(&measured(&s, *end), &[fidelity]);
                    let (pin, chip, r) = (run.pin(d.pin("u1.P1")), run.part(d.part("u1")), run.part(d.part("r")));
                    let off = if way == "solver" { 2e-2 } else { 4e-3 };
                    let what = |name: &str| format!("{way} {fidelity}, {pattern}, {big} F, {ohms} ohms, {end} s: {name}");
                    close(&what("stage"), pin.drive_amps, peak[2], off);
                    close(&what("heat of the chip"), chip.peak_watts, peak[3], off);
                    close(&what("current of the resistor"), r.peak_amps, peak[4], off);
                    close(&what("heat of the resistor"), r.peak_watts, peak[5], off);
                    close(&what("supply"), chip.peak_amps, peak[6], off);
                    close(&what("charge"), r.coulombs, *charge, off);
                    close(&what("energy"), r.joules, *heat, off);
                }
            }
        }
    }
}

/// A part without a supply pin takes what its first element takes. One that was left out (`only PARAM`) takes nothing, and is not
/// the first.
#[test]
fn what_is_left_out_is_not_counted() {
    let mut b = stiff();
    let pins = [("A", "V5"), ("B", "GND"), ("C", "MID")].map(|(name, net)| (pin(name, PinKind::Passive), Some(net)));
    let elements: [Inside; 3] =
        [(Resistor, &["A", "C"], &[("ohms", 1.0)]), (Resistor, &["A", "B"], &[("ohms", 1e3)]), (Resistor, &["C", "B"], &[("ohms", 1e3)])];
    let part = b.assembly("part", PartClass::Harness, &pins, &elements);
    b.design.parts[part].elements[0].leave_out();
    let d = Device::of(&b);
    for fidelity in BOTH {
        let run = d.run(&measured(&Script::default(), 1e-3), &[fidelity]);
        close(fidelity, run.part(part).peak_amps, 5.0 / 1e3, 2e-3);
    }
}

/// Something is connected to a net of an output while its current rises, so that from then
/// on the net is solved in steps: the peaks know nothing of it, whichever way a part lies.
#[test]
fn peaks_go_on_when_steps_begin() {
    let mut b = two_chips();
    b.resistor("there", "OUT", "GND", 1e3);
    b.resistor("back", "GND", "OUT", 1e3);
    let d = Device::of(&b);
    let mut s = Script::default();
    s.at(100e-6, Change::Drive(d.pin("u1.P1"), Out::High));
    s.at(100.5e-6, Change::Inject(d.net("OUT"), Injected::Source { volts: 0.0, ohms: 1e12 }));
    // Half a microsecond each way. The output has 40 ohms.
    let volts = 3.3 * 500.0 / 540.0;
    let amps = volts / 1e3 * (1.0 - (-1.0f64).exp());
    for fidelity in BOTH {
        let run = d.run(&measured(&s, 101e-6), &[fidelity]);
        for name in ["there", "back"] {
            let part = run.part(d.part(name));
            close(&format!("{fidelity}: {name}"), part.peak_amps, amps, 5e-3);
            close(&format!("{fidelity}: heat of {name}"), part.peak_watts, amps * volts, 5e-3);
            close(&format!("{fidelity}: charge of {name}"), part.coulombs, volts / 1e3 * 1e-6, 5e-3);
        }
        close(&format!("{fidelity}: the output"), run.pin(d.pin("u1.P1")).drive_amps, 2.0 * amps, 5e-3);
        close(&format!("{fidelity}: its chip"), run.part(d.part("u1")).peak_amps, 2.0 * amps, 5e-3);
    }
}

/// What flows through a part with two ends is all that enters at one of them, however many elements hang there and
/// whichever way each of them lies.
#[test]
fn all_that_flows_through_two_ends() {
    let text = format!("{0} reset\n{1} stats\n{1} end\n", ps(10e-6), ps(110e-6));
    let ohms = |a, b, ohms| (Resistor, vec![a, b], vec![("ohms", ohms)]);
    let closed = |a, b, ron| (Switch, vec![a, b], vec![("ron", ron), ("roff", 1e9), ("closed", 1.0)]);
    let diode = |a, b| (Diode, vec![a, b], vec![("is", 1e-14), ("n", 1.0), ("rs", 1.0)]);
    let inside = [
        // As a load on the bench that a contact shorts.
        ("shorted", vec![ohms("P", "N", 1e9), closed("P", "N", 100.0)], 100.0),
        ("turned", vec![ohms("P", "N", 300.0), closed("N", "P", 150.0)], 100.0),
        ("behind", vec![ohms("m", "N", 50.0), ohms("P", "m", 150.0), closed("N", "P", 200.0)], 100.0),
    ];
    for (what, elements, inner) in &inside {
        let elements: Vec<Inside> = elements.iter().map(|(k, n, p)| (*k, &n[..], &p[..])).collect();
        for nets in [&["IN"][..], &["IN", "A"], &["IN", "A", "B"]] {
            for ends in [["P", "N"], ["N", "P"]] {
                let mut b = Bench::new();
                b.supply("IN", 5.0).source("host", "IN", 5.0, 0.001);
                for (i, n) in nets.iter().enumerate().skip(1) {
                    b.resistor(&format!("r{i}"), nets[i - 1], n, 50.0);
                    b.capacitor(&format!("c{i}"), n, "GND", 1e-9);
                }
                let pins = [ends[0], ends[1]].map(|n| pin(n, PinKind::Passive));
                let part = b.assembly(
                    "part",
                    PartClass::Harness,
                    &[(pins[0].clone(), nets.last().copied()), (pins[1].clone(), Some("GND"))],
                    &elements,
                );
                let d = Device::of(&b);
                let amps = 5.0 / (inner + 50.0 * (nets.len() - 1) as f64);
                for fidelity in BOTH {
                    let r = d.run(&text, &[fidelity]).part(part);
                    let what = format!("{what}, {} nets, {} first, {fidelity}", nets.len(), ends[0]);
                    close(&format!("{what}: charge"), r.coulombs, amps * 100e-6, 5e-3);
                    close(&format!("{what}: peak"), r.peak_amps, amps, 5e-3);
                }
            }
        }
    }
    // A diode is measured by itself: 4.2 V at 1001 ohm beside 5 V at 1 kohm.
    let mut b = Bench::new();
    b.supply("IN", 5.0).source("host", "IN", 5.0, 0.001);
    let elements = [ohms("N", "P", 1e3), ohms("P", "m", 1e3), diode("m", "N")];
    let elements: Vec<Inside> = elements.iter().map(|(k, n, p)| (*k, &n[..], &p[..])).collect();
    let part = b.assembly(
        "part",
        PartClass::Harness,
        &[(pin("P", PinKind::Passive), Some("IN")), (pin("N", PinKind::Passive), Some("GND"))],
        &elements,
    );
    let d = Device::of(&b);
    let forward = 25.69e-3 * (4.3e-3f64 / 1e-14).ln();
    let amps = 5e-3 + (5.0 - forward) / 1001.0;
    for fidelity in BOTH {
        close(fidelity, d.run(&text, &[fidelity]).part(part).coulombs, amps * 100e-6, 5e-3);
    }
}

/// Voltages rise and fall in straight lines, whatever flows. The currents that run away
/// with them are added up here in small pieces.
#[test]
fn currents_that_follow_a_voltage() {
    let diode = [("is", 1e-9), ("n", 1.5), ("rs", 0.5)];
    let transistor = [("vto", 1.6), ("kp", 0.4), ("lambda", 0.02), ("rds", 1.0)];
    let (none, one) = (0.0, 1.0);
    for (kind, params, most, drain) in
        [(Diode, &diode[..], 0.7, none), (Nmos, &transistor[..], 3.0, one), (Pmos, &transistor[..], -3.0, -one)]
    {
        let mut b = Bench::new();
        b.source("host", "A", 0.0, 0.001);
        b.source("bench", "D", drain, 0.001);
        let nets: &[&str] = if kind == Diode { &["A", "GND"] } else { &["D", "A", "GND"] };
        let part = b.element("part", kind, nets, params);
        let values = b.design.parts[part].elements[0].params.clone();
        let d = Device::of(&b);
        let (volts, from, span) = (d.param("host.e.volts"), 10e-6, 20e-6);
        let mut s = Script::default();
        s.at(from, ramp(volts, most, from + span)).at(from + span, ramp(volts, 0.0, from + 2.0 * span));
        let (pieces, mut charge, mut heat, mut low, mut peak) = (40_000, 0.0, 0.0, 0.0, 0.0f64);
        let h = 2.0 * span / pieces as f64;
        for i in 0..pieces {
            let share = 2.0 * (i as f64 + 0.5) / pieces as f64;
            let source = most * if share < 1.0 { share } else { 2.0 - share };
            let at = if kind == Diode { vec![source, 0.0] } else { vec![drain, source, 0.0] };
            let amps = books::Values(&|name| values[name]).conducts(kind, &at, 25.0);
            charge += amps.abs() * h;
            heat += amps * at[0] * h;
            low += (amps - low) * h / 1e-6;
            peak = peak.max(low.abs());
        }
        for (fidelity, share) in [("fast", 1e-2), ("exact", 5e-3)] {
            let run = d.run(&measured(&s, 60e-6), &[fidelity]).part(part);
            close(&format!("{kind:?} {fidelity}: charge"), run.coulombs, charge, share);
            close(&format!("{kind:?} {fidelity}: peak"), run.peak_amps, peak, share);
            close(&format!("{kind:?} {fidelity}: heat"), run.joules, heat, share);
        }
    }
}

/// A load on 5 V behind an ohm: what the source delivers, where it turns into heat.
/// Forgetting everything in the middle halves it.
#[test]
fn a_supply_and_what_it_feeds() {
    let mut b = Bench::new();
    b.supply("V5", 5.0);
    b.source("host", "V5", 5.0, 1.0);
    b.capacitor("bulk", "V5", "GND", 1e-6);
    b.resistor("r", "V5", "GND", 9.0);
    let d = Device::of(&b);
    for fidelity in BOTH {
        let t = [1e-3, 2e-3].map(ps);
        let run = d.run(&format!("{0} reset\n{1} stats\n{1} coulombs {2}\n{1} end\n", t[0], t[1], d.part("r")), &[fidelity]);
        let [coulombs, peak, joules, _] = run.supply();
        close("charge", coulombs, 0.5e-3, 1e-3);
        close("peak", peak, 0.5, 1e-3);
        close("energy", joules, 2.5e-3, 1e-3);
        let (host, r) = (run.part(d.part("host")), run.part(d.part("r")));
        close("heat in the source", host.joules, 0.25e-3, 2e-3);
        close("heat in the load", r.joules, 2.25e-3, 2e-3);
        close("its power", r.peak_watts, 2.25, 2e-3);
        // The running total knows nothing of a reset. 5 V behind 1 ohm, 9 ohm, 1 uF.
        let all = run.answers("coulombs", d.part("r"))[0].1[0];
        close("charge since the start", all, 0.5 * (2e-3 - 0.9e-6), 1e-3);
    }
}

/// What a load draws goes up and down all the time, but hardly moves the supplies. They
/// rest, and still all that flows through the parts in front of it is counted.
#[test]
fn a_supply_rests_while_its_load_changes() {
    let mut b = stiff();
    b.supply("V3V3", 3.3);
    let regulator = [("volts", 3.3), ("dropout_ohms", 0.4), ("limit", 0.6), ("iq", 50e-6), ("out_ohms", 0.01), ("line", 0.0)];
    b.element("reg", Ldo, &["V5", "V3V3", "GND", "V5"], &regulator);
    b.capacitor("c33", "V3V3", "GND", 10e-6);
    let pins = [(pin("VDD", PinKind::PowerIn), Some("V3V3")), (pin("VSS", PinKind::Ground), Some("GND"))];
    let u = b.chip("u", Some("VDD"), 2.5, 2.4, &pins);
    let d = Device::of(&b);
    let vdd = d.pin("u.VDD");
    let mut s = Script::default();
    // 2 mA to 32 mA, every 7 us another one, and for a while more on average.
    let amps = |i: usize| 2e-3 + 1e-3 * (i * i % 31) as f64 * if (3000..5000).contains(&i) { 1.0 } else { 0.3 };
    let (count, every) = (7000, 7e-6);
    for i in 0..count {
        s.at(5e-3 + i as f64 * every, Change::Load(vdd, amps(i)));
    }
    let (from, until) = (5e-3, 5e-3 + count as f64 * every);
    let text = format!("{}{} reset\n{2} stats\n{2} end\n", s.text(), ps(from), ps(until));
    let charge = (0..count).map(amps).sum::<f64>() * every;
    let squares = (0..count).map(|i| amps(i) * amps(i)).sum::<f64>() * every;
    for fidelity in BOTH {
        let run = d.run(&text, &[fidelity, "time"]);
        let all = charge + 50e-6 * (until - from);
        let (load, reg, host) = (run.part(u), run.part(d.part("reg")), run.supply());
        // What is still in the capacitors when it ends: 1 mV of 10 uF.
        close(&format!("{fidelity} charge of the load"), load.coulombs, charge, 1e-6);
        close(&format!("{fidelity} charge of the source"), host[0], all, 1e-3);
        close(&format!("{fidelity} heat of the load"), load.joules, 3.3 * charge - 0.01 * squares, 1e-3);
        close(&format!("{fidelity} heat of the regulator"), reg.joules, 1.7 * charge + 5.0 * 50e-6 * (until - from), 2e-3);
        close(&format!("{fidelity} energy of the source"), host[2], 5.0 * all, 1e-3);
        // 30 mA through 10 milliohm are less than the band of one, and more than that of the other.
        let most = if fidelity == "fast" { 0.1 } else { 5.0 } * count as f64;
        assert!(run.time().solves < most, "{fidelity}: {} calls of a solver", run.time().solves);
    }
}

/// A supply net between two others needs no capacitor to be solved together with them: one step
/// takes as many rounds as where it has one, which is no more than two.
#[test]
fn a_supply_between_two_others() {
    let solves = |farads: f64, fidelity: &str| {
        let case = cases::supply_in_between(farads, 20e-6, 20e-3);
        Device::of(&case.bench).run(&format!("{}{} end\n", case.script.text(), ps(case.seconds)), &[fidelity, "time"]).time().solves
    };
    for fidelity in BOTH {
        let (bare, with) = (solves(0.0, fidelity), solves(100e-9, fidelity));
        println!("{fidelity}: {bare} calls of a solver, with a capacitor {with}");
        assert!(bare < 1.3 * with, "{fidelity}: {bare} calls of a solver, with a capacitor {with}");
    }
}

/// What a load draws for a moment, and what for longer, on a supply at rest that it moves by less
/// than the band: a short pulse may be missing in the peak of the source, a long one is not.
#[test]
fn pulses_on_a_supply_at_rest() {
    let (volts, ohms, farads, always) = (3.3, 0.1, 10e-6, 5e-3);
    // The mean current of an element in a step is that of its curve, the one of what is
    // injected that of the formula of the step, which lags behind while it rises.
    for (fed_from_outside, share) in [(false, 0.01), (true, 0.03)] {
        let mut b = Bench::new();
        b.supply("V3V3", volts);
        if !fed_from_outside {
            b.source("host", "V3V3", volts, ohms);
        }
        b.capacitor("bulk", "V3V3", "GND", farads);
        let mut pins = vec![(pin("VDD", PinKind::PowerIn), Some("V3V3")), (pin("VSS", PinKind::Ground), Some("GND"))];
        for i in 0..7 {
            pins.push((io(&format!("P{i}"), PinKind::Bidir), None));
        }
        b.chip("u", Some("VDD"), 2.5, 2.4, &pins);
        let d = Device::of(&b);
        let vdd = d.pin("u.VDD");
        for (fidelity, band) in [("fast", 1e-3), ("exact", 0.1e-3)] {
            let more = 0.8 * band / ohms;
            for long in [1e-6, 2.5e-6, 10e-6, 100e-6] {
                let mut s = Script::default();
                if fed_from_outside {
                    s.at(0.0, Change::Inject(d.net("V3V3"), Injected::Source { volts, ohms }));
                }
                s.at(1e-3, Change::Load(vdd, always));
                s.at(3e-3, Change::Load(vdd, always + more)).at(3e-3 + long, Change::Load(vdd, always));
                let run = d.run(&format!("{}{} reset\n{2} stats\n{2} end\n", s.text(), ps(2e-3), ps(4e-3)), &[fidelity]);
                // The capacitor and the low-pass of the meter have the same time constant.
                let n = long / (ohms * farads);
                let there = 1.0 - (-n).exp();
                let peak = always + more * there * (-n * (-n).exp() / there).exp();
                let what = format!("{fidelity}, {long:e} s, fed from outside: {fed_from_outside}");
                let missing = if long < 3e-6 { band / ohms } else { share * more };
                let got = run.supply()[1];
                assert!(got > peak - missing && got < peak + 0.01 * more, "{what}: {got:.6e} instead of {peak:.6e}");
                // The rest of the charge is still in the capacitor.
                let charge = always * 2e-3 + more * long;
                near(&format!("{what}, charge"), run.supply()[0], charge, farads * band + 1e-4 * charge);
            }
        }
    }
}

/// What the capacitor of a supply gives when a load comes, and takes when it goes, makes its
/// average current, as far as the voltage of the supply is known.
#[test]
fn current_to_and_fro_in_a_capacitor() {
    let (volts, ohms, farads, count) = (3.3, 0.5, 10e-6, 10);
    let mut b = Bench::new();
    b.supply("V3V3", volts);
    b.source("host", "V3V3", volts, ohms);
    b.capacitor("bulk", "V3V3", "GND", farads);
    let pins = [(pin("VDD", PinKind::PowerIn), Some("V3V3")), (pin("VSS", PinKind::Ground), Some("GND"))];
    b.chip("u", Some("VDD"), 2.5, 2.4, &pins);
    let d = Device::of(&b);
    let (vdd, bulk, tau) = (d.pin("u.VDD"), d.part("bulk"), ohms * farads);
    for (fidelity, band) in [("fast", 1e-3), ("exact", 0.1e-3)] {
        for drop in [0.05e-3, 0.3e-3, 0.8e-3, 2.5e-3, 25e-3, 250e-3] {
            for long in [0.5 * tau, 2.0 * tau, 10.0 * tau] {
                let amps = drop / ohms / (1.0 - (-long / tau).exp());
                let mut s = Script::default();
                for i in 0..count {
                    let t = 1e-3 + i as f64 * (long + 20.0 * tau);
                    s.at(t, Change::Load(vdd, amps)).at(t + long, Change::Load(vdd, 0.0));
                }
                let run = d.run(&format!("{} reset\n{}", ps(0.9e-3), measured(&s, 4e-3)), &[fidelity]);
                let changes = 2.0 * count as f64;
                let what = format!("{fidelity}, {drop:e} V in {long:e} s");
                let off = band + 0.3e-3 + 2e-3 * drop;
                near(&what, run.part(bulk).coulombs, changes * farads * drop, changes * farads * off);
            }
        }
    }
}

/// Charges that leave a supply at once and so often that it cannot stay where it is. It gets
/// up for them, but not without end at one and the same moment.
#[test]
fn charges_that_get_a_supply_up() {
    let (volts, farads, every, count) = (3.3, 10e-6, 10e-6, 100);
    let mut b = Bench::new();
    b.supply("V3V3", volts);
    b.source("host", "V3V3", volts, 1.0);
    b.capacitor("bulk", "V3V3", "GND", farads);
    let pins =
        [(pin("VDD", PinKind::PowerIn), Some("V3V3")), (pin("VSS", PinKind::Ground), Some("GND")), (io("P", PinKind::Bidir), Some("OUT"))];
    b.chip("u", Some("VDD"), 2.5, 2.4, &pins);
    b.capacitor("c", "OUT", "GND", 300e-12);
    let d = Device::of(&b);
    let mut s = Script::default();
    for i in 0..count {
        let t = 1e-3 + i as f64 * every;
        s.at(t, Change::Drive(d.pin("u.P"), Out::High)).at(t + every / 2.0, Change::Drive(d.pin("u.P"), Out::Low));
    }
    for (fidelity, band) in [("fast", 1e-3), ("exact", 0.1e-3)] {
        let run = d.run(&format!("{} reset\n{}{2} stats\n{2} end\n", ps(0.9e-3), s.text(), ps(4e-3)), &[fidelity]);
        let charge = count as f64 * (300e-12 + 7e-12 + 2e-12) * volts;
        near(&format!("{fidelity} charge of the source"), run.supply()[0], charge, farads * band);
    }
}

/// A load comes on a supply at rest. Whoever asks at that very moment hears that the capacitor
/// still holds the voltage, whether or not anybody else has looked before.
#[test]
fn a_supply_at_rest_gets_a_load() {
    let (volts, ohms, farads, on) = (3.3, 0.1, 10e-6, 2e-3);
    let mut b = Bench::new();
    b.supply("V3V3", volts);
    b.source("host", "V3V3", volts, ohms);
    b.capacitor("bulk", "V3V3", "GND", farads);
    let pins = [(pin("VDD", PinKind::PowerIn), Some("V3V3")), (pin("VSS", PinKind::Ground), Some("GND"))];
    b.chip("u", Some("VDD"), 2.5, 2.4, &pins);
    let d = Device::of(&b);
    let mut s = Script::default();
    s.at(on, Change::Load(d.pin("u.VDD"), 0.1));
    let net = d.net("V3V3");
    let later = [0.0, 0.2e-6, 1e-6, 3e-6, 20e-6];
    let questions: String = later.iter().map(|h| format!("{} volts {net}\n", ps(on + h))).collect();
    for (fidelity, band) in [("fast", 1e-3), ("exact", 0.1e-3)] {
        for looks in [String::new(), format!("{} look\n", ps(on))] {
            let run = d.run(&format!("{}{looks}{questions}{} end\n", s.text(), ps(on + 1e-3)), &[fidelity]);
            for (h, (t, v)) in later.iter().zip(run.volts()) {
                let right = volts - 0.1 * ohms * (1.0 - (-h / (ohms * farads)).exp());
                // Afterwards the supply goes in steps, with those of `Exact` in both.
                let most = if *h == 0.0 { band } else { band + 200e-6 };
                near(&format!("{fidelity} at {t}"), v[0], right, most);
            }
        }
    }
}

/// Behind a transistor that is still off a supply gives way at once, behind one that is on it hardly
/// does. What was found out at rest before the switch must not be believed after it.
#[test]
fn a_supply_at_rest_behind_a_switch() {
    let mut b = Bench::new();
    b.supply("VIN", 12.0);
    b.supply("RAIL", 12.0);
    b.source("host", "VIN", 12.0, 0.05);
    b.supply("V3V3", 3.3);
    b.source("logic", "V3V3", 3.3, 0.05);
    b.resistor("off", "G", "VIN", 10e3);
    b.resistor("on", "G", "D", 1e3);
    b.element("qon", Nmos, &["D", "K", "GND"], &[("vto", 1.7), ("kp", 0.8), ("cgs", 42.5e-12)]);
    b.capacitor("cg", "G", "RAIL", 100e-9);
    b.element("q", Pmos, &["RAIL", "G", "VIN"], &[("vto", 2.766), ("kp", 73.6), ("rds", 4.31e-3), ("cgs", 2.43e-9)]);
    b.resistor("empty", "RAIL", "GND", 4.7e3);
    let pins = [(pin("VDD", PinKind::PowerIn), Some("RAIL")), (pin("GND", PinKind::Ground), Some("GND"))];
    b.chip("u", Some("VDD"), 4.0, 3.5, &pins);
    let pins =
        [(pin("VDD", PinKind::PowerIn), Some("V3V3")), (pin("GND", PinKind::Ground), Some("GND")), (io("P1", PinKind::Output), Some("K"))];
    b.chip("mcu", Some("VDD"), 2.5, 2.4, &pins);
    let d = Device::of(&b);
    let (vcc, net) = (d.pin("u.VDD"), d.net("RAIL"));
    let mut s = Script::default();
    s.at(1e-6, Change::Drive(d.pin("mcu.P1"), Out::Low)).at(50e-3, Change::Drive(d.pin("mcu.P1"), Out::High));
    let amps = |i: usize| 35e-3 + 0.1e-3 * (i * 7 % 11) as f64;
    let mut questions = String::new();
    for i in 0..200 {
        let t = 60e-3 + i as f64 * 1e-3;
        s.at(t, Change::Load(vcc, amps(i)));
        questions += &format!("{} volts {net}\n", ps(t + 0.9e-3));
    }
    for fidelity in BOTH {
        let run = d.run(&format!("{}{questions}{} end\n", s.text(), ps(300e-3)), &[fidelity]);
        assert_eq!(run.volts().len(), 200);
        for (i, (t, v)) in run.volts().into_iter().enumerate() {
            // The source and some milliohms of the transistor.
            near(&format!("{fidelity} at {t}"), v[0], 12.0 - 0.055 * (amps(i) + 12.0 / 4.7e3 + 12.0 / 11e3), 2e-3);
        }
    }
}

/// A supply on which a load comes and goes from the start never stands still. If that moves it
/// by less than the band it rests nevertheless, and what the load does costs next to nothing.
#[test]
fn a_supply_that_never_stands_still() {
    let (volts, ohms, farads, every) = (3.3, 0.1, 10e-6, 2e-6);
    // On the way up the steps of the supply have an error of their own: compare from `up` on.
    let (up, count) = (20, 3000);
    let mut b = Bench::new();
    b.supply("V3V3", volts);
    b.source("host", "V3V3", volts, ohms);
    b.capacitor("bulk", "V3V3", "GND", farads);
    let pins = [(pin("VDD", PinKind::PowerIn), Some("V3V3")), (pin("VSS", PinKind::Ground), Some("GND"))];
    b.chip("u", Some("VDD"), 2.5, 2.4, &pins);
    let d = Device::of(&b);
    for (fidelity, band) in [("fast", 1e-3), ("exact", 0.1e-3)] {
        let amps = |i: usize| if i.is_multiple_of(2) { 0.8 * band / ohms } else { 0.0 };
        // The first change comes long before the supply is up.
        let at = |i: usize| 2e-6 + i as f64 * every;
        let mut s = Script::default();
        for i in 0..count {
            s.at(at(i), Change::Load(d.pin("u.VDD"), amps(i)));
        }
        let mut text = s.text();
        for i in (up..count).step_by(7) {
            text += &format!("{} volts {}\n", ps(at(i) + 0.3 * every), d.net("V3V3"));
        }
        let run = d.run(&format!("{text}{0} reset\n{1} stats\n{1} end\n", ps(at(up)), ps(at(count))), &[fidelity, "time"]);
        // From one change to the next the voltage goes to where that load would leave it.
        let left = |seconds: f64| (-seconds / (ohms * farads)).exp();
        let after = |v: f64, i: usize, seconds: f64| {
            let goal = volts - amps(i) * ohms;
            goal + (v - goal) * left(seconds)
        };
        let mut course = vec![volts * (1.0 - left(at(0)))];
        for i in 0..count {
            course.push(after(course[i], i, every));
        }
        for (i, (t, v)) in (up..count).step_by(7).zip(run.volts()) {
            near(&format!("{fidelity} at {t}"), v[0], after(course[i], i, 0.3 * every), band);
        }
        let taken = (up..count).map(|i| amps(i) * every).sum::<f64>();
        let all = taken + farads * (course[count] - course[up]);
        near(&format!("{fidelity} charge of the source"), run.supply()[0], all, farads * band / 2.0);
        let work = run.time().work / count as f64;
        assert!(work < 30.0, "{fidelity}: {work} for each change");

        // In the end it stays for longer. That is a higher peak than all the pulses made.
        s.at(at(count), Change::Load(d.pin("u.VDD"), amps(0)));
        s.at(at(count) + 10.0 * every, Change::Load(d.pin("u.VDD"), 0.0));
        let reset = format!("{} reset\n", ps(at(up)));
        let run = d.run(&format!("{}{reset}{1} stats\n{1} end\n", s.text(), ps(at(count + 1000))), &[fidelity]);
        close(&format!("{fidelity} peak of the source"), run.supply()[1], amps(0), 0.01);
    }
}

/// A supply comes up slowly. What hangs on it hears of that in stairs, which are as long too low
/// as too high.
#[test]
fn a_supply_that_comes_up_slowly() {
    const EVERY: f64 = 100e-6;
    for (way, kind) in WAYS {
        let mut b = Bench::new();
        b.supply("V3V3", 3.3);
        b.source("slow", "V3V3", 3.3, 1e3);
        b.capacitor("bulk", "V3V3", "GND", 10e-6);
        b.resistor("up", "V3V3", "A", 10e3);
        b.resistor("down", "A", "GND", 20e3);
        b.element("c", Capacitor, &["A", "GND"], &[("farads", 1e-9), kind[0], kind[1]]);
        let p = PinDef { vih: fixed(1.0), vil: fixed(0.5), ..input("P") };
        b.chip("u", None, 0.0, 0.0, &[(p, Some("A"))]);
        let d = Device::of(&b);
        let nets = [d.net("V3V3"), d.net("A")];
        // The net follows the supply, less what that moves within the time constant of the net.
        let tau = (1e-9 + 5e-12 + 4.0 * 2e-12) * 10e3 * 20e3 / 30e3;
        let behind = |v: f64| 2.0 / 3.0 * (v - ((3.3 - v) / 1e3 - v / 30e3) / 10e-6 * tau);

        let mut s = Script::default();
        s.at(0.0, at_once(d.param("slow.e.volts"), 0.0)).at(1e-3, at_once(d.param("slow.e.volts"), 3.3));
        let asked = |t: f64| format!("{} volts {} {}\n", ps(t), nets[0], nets[1]);
        let course: String = (1..=500).map(|i| asked(1e-3 + i as f64 * EVERY)).collect();
        let end = format!("{0} stats\n{0} end\n", ps(51e-3));
        for (fidelity, band) in [("fast", 1e-3), ("exact", 0.1e-3)] {
            let what = |name: &str| format!("{way} {fidelity} {name}");
            let run = d.run(&format!("{}{course}{end}", s.text()), &[fidelity]);
            let (mut charge, mut amps) = (0.0, -behind(0.0) / 10e3);
            for (t, v) in run.volts() {
                near(&what(&format!("net at {t}")), v[1], behind(v[0]), band);
                let next = (v[0] - behind(v[0])) / 10e3;
                charge += (amps + next) / 2.0 * EVERY;
                amps = next;
            }
            close(&what("charge"), run.part(d.part("up")).coulombs, charge, 2e-4);
            let high = run.events().iter().find(|e| !e.power && e.high).unwrap().at as f64 * 1e-12;
            let there = d.run(&format!("{}{}{end}", s.text(), asked(high)), &[fidelity]);
            near(&what("supply at the level"), behind(there.volts()[0].1[0]), 1.0, band);
        }
    }
}

/// Everything measured in circuits put together at random, against sums over their
/// voltages. In 5331 and 5757 pins were once hundreds of volts above a supply that they
/// never left. `NIHILO_SEEDS` chooses others, `NIHILO_SHOW` prints all values.
#[test]
fn measurements_follow_from_the_voltages() {
    let mut bad = Vec::new();
    for seed in random::seeds(&[0, 1, 2, 3, 4, 5, 5331, 5757]) {
        let case = random::circuit(seed);
        for fidelity in BOTH {
            match books::check(&case, fidelity) {
                Err(e) => println!("books {seed} {fidelity}: {e}"),
                Ok(all) => {
                    let worst = all.iter().max_by(|a, b| a.share().total_cmp(&b.share())).unwrap();
                    println!("books {seed} {fidelity}: {} values, worst {:.3} {}", all.len(), worst.share(), worst.what);
                    if std::env::var("NIHILO_SHOW").is_ok() {
                        for e in &all {
                            println!("  {} {:.6e} {:.6e} {:.3}", e.what, e.circuit, e.books, e.share());
                        }
                    }
                    let wrong = all.iter().filter(|e| e.share().is_nan() || e.share() > 1.0);
                    bad.extend(wrong.map(|e| format!("{seed} {fidelity} {}: {:.6e} instead of {:.6e}", e.what, e.circuit, e.books)));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Behind a regulator, 10 uF and a chip that sleeps most of the time. While the regulator starts,
/// more flows into its output than is drawn there, so that it blocks. Nothing of what a load does
/// then may be left when the supplies are at rest: 3.3 V once became 8.15 V.
#[test]
fn a_regulator_that_blocks_for_a_moment() {
    let mut b = Bench::new();
    b.supply("VBAT", 3.8).supply("V3V3", 3.3);
    b.source("cell", "VBAT", 3.8, 0.05);
    b.capacitor("cin", "VBAT", "GND", 10e-6);
    let regulator = [("volts", 3.3), ("dropout_ohms", 0.4), ("limit", 0.6), ("iq", 50e-6), ("out_ohms", 0.01), ("line", 0.0)];
    b.element("reg", Ldo, &["VBAT", "V3V3", "GND", "VBAT"], &regulator);
    b.capacitor("cout", "V3V3", "GND", 10e-6);
    let feeds = b.element("feeds", Load, &["VBAT", "V3V3"], &[("amps", 1e-3), ("volts_min", 0.1)]);
    let pins = [(pin("VDD", PinKind::PowerIn), Some("V3V3")), (pin("VSS", PinKind::Ground), Some("GND"))];
    b.chip("u", Some("VDD"), 2.5, 2.4, &pins);
    let d = Device::of(&b);
    let (vdd, feeds) = (d.pin("u.VDD"), d.numbers.param(&d.design, feeds, "e", "amps").unwrap());
    let mut s = Script::default();
    s.at(200e-6, at_once(feeds, 0.0));
    let mut text = String::new();
    for i in 0..400 {
        let start = 10e-3 + i as f64 * 1e-3;
        s.at(start, Change::Load(vdd, 7.7e-3)).at(start + 20e-6, Change::Load(vdd, 0.2e-3));
        text += &format!("{} volts {} {}\n", ps(start + 500e-6), d.net("VBAT"), d.net("V3V3"));
    }
    for fidelity in BOTH {
        for (t, volts) in d.run(&format!("{}{text}{} end\n", s.text(), ps(420e-3)), &[fidelity]).volts() {
            near(&format!("{fidelity} VBAT at {t}"), volts[0], 3.8, 2e-3);
            near(&format!("{fidelity} V3V3 at {t}"), volts[1], 3.3, 2e-3);
        }
    }
}

/// The gates of three transistors at once take exactly the current to which a regulator limits
/// itself, and nothing holds the net between them. That is where its voltage hangs on nothing.
#[test]
fn loads_that_take_all_that_a_regulator_gives() {
    for (limit, amps) in [(3.0, 1.0), (3.0, 1.2), (12.5e-3, 6e-3), (12.5e-3, 12.5e-3 / 3.0)] {
        let mut b = Bench::new();
        b.supply("VM", 25.2);
        b.source("bench", "VM", 25.2, 0.05);
        b.capacitor("bulk", "VM", "GND", 10e-6);
        let regulator = [("volts", 11.0), ("dropout_ohms", 0.5), ("dropout_volts", 1.0), ("limit", limit), ("en_volts", 2.0)];
        let pins: Vec<_> = ["VM", "GND", "G0", "G1", "G2"].map(|n| (pin(n, PinKind::Passive), Some(n))).into();
        let up = [("amps", 0.0), ("volts_min", 0.5)];
        let inside: [Inside; 4] = [
            (Ldo, &["VM", "inner", "GND", "VM"], &regulator),
            (Load, &["inner", "G0"], &up),
            (Load, &["inner", "G1"], &up),
            (Load, &["inner", "G2"], &up),
        ];
        let part = b.assembly("driver", PartClass::Other, &pins, &inside);
        let mut s = Script::default();
        for (i, gate) in ["G0", "G1", "G2"].into_iter().enumerate() {
            b.capacitor(&format!("gate{i}"), gate, "GND", 10e-9);
            let param = b.numbers().param(&b.design, part, &format!("e{}", i + 1), "amps").unwrap();
            s.at(1e-3, at_once(param, amps)).at(1.5e-3, at_once(param, amps / 2.0)).at(2e-3, at_once(param, 1e-3 * amps));
        }
        let run = survives(&format!("{limit} A, {amps} A"), &b, &s.text());
        let end = &run.volts()[19].1;
        near("a gate", end[b.design.net_by_name("G1").unwrap()], 11.0, 0.6);
    }
}

/// Where neither a coil nor a capacitor between two moving nets lifts anything, nothing is above
/// the highest source nor below the lowest one, whatever the loads do. In 376 the 3.3 V were
/// once at two billion volts, in 670 at -194 V. `NIHILO_SEEDS` chooses other circuits.
#[test]
fn nothing_leaves_the_range_of_its_sources() {
    let mut bad = Vec::new();
    for seed in random::seeds(&[0, 1, 2, 3, 4, 5, 6, 7, 73, 175, 376, 670]) {
        let (case, range) = random::level_circuit(seed);
        let d = Device::of(&case.bench);
        let nets = d.numbers.net_count();
        let list = (0..nets).map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
        let asks: String = (1..=2000).map(|i| format!("{} volts {list}\n", ps(case.seconds * i as f64 / 2000.0))).collect();
        let text = format!("{}{asks}{1} stats\n{1} end\n", case.script.text(), ps(case.seconds));
        if std::env::var("NIHILO_SHOW").is_ok() {
            println!("{}\n{text}", d.program().display());
        }
        for fidelity in BOTH {
            let run = match d.try_run(&text, &[fidelity]) {
                Ok(run) if run.error().is_none() => run,
                Ok(run) => {
                    println!("level {seed} {fidelity}: {}", run.error().unwrap());
                    continue;
                }
                Err(e) => {
                    bad.push(format!("{seed} {fidelity}: {e}"));
                    continue;
                }
            };
            let mut off = 0.0f64;
            for net in 0..nets {
                let asked = run.volts().into_iter().map(|(_, v)| v[net]);
                let (least, most) = asked.fold((run.net(net).min, run.net(net).max), |(a, b), v| (a.min(v), b.max(v)));
                let out = (range.min - least).max(most - range.max);
                off = off.max(out);
                if out.is_nan() || out > 10e-3 {
                    let name = &d.design.nets[net].name;
                    bad.push(format!(
                        "{seed} {fidelity} {name}: {least:.4} V to {most:.4} V, sources {:.4} V to {:.4} V",
                        range.min, range.max
                    ));
                }
            }
            println!("level {seed} {fidelity}: at most {:.3} mV outside", off * 1e3);
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The supply jumps, and the clusters around it get it told. No curve leads through where it
/// was before that: pins would be 7.8 V above a supply that they never left.
#[test]
fn no_pin_rises_above_a_supply_that_jumps() {
    let all = books::check(&random::circuit(5695), "fast").unwrap();
    let over = all.iter().filter(|e| e.what.ends_with("over supply")).inspect(|e| near(&e.what, e.circuit, e.books, e.allowed));
    assert!(over.count() > 3);
}

/// Extremes between two moments, and totals.
#[test]
fn windows_and_counts() {
    for (way, kind) in WAYS {
        let mut b = two_chips();
        b.resistor("r", "OUT", "GND", 10e3);
        b.element("c", Capacitor, &["OUT", "GND"], &[("farads", 100e-9), kind[0], kind[1]]);
        let d = Device::of(&b);
        let (p1, out) = (d.pin("u1.P1"), d.net("OUT"));
        let mut s = Script::default();
        s.square(p1, 1e-3, 5e-3, 1e3, 0.5);
        let mut text = s.text();
        for (at, what) in [
            (1.2e-3, format!("open 3 {out}")),
            (1.3e-3, "close 3".into()),
            (1.4e-3, format!("open 3 {out}")),
            (1.4e-3, format!("open 63 {}", d.net("V3V3"))),
            (1.6e-3, "close 3".into()),
            (2.6e-3, "close 63".into()),
            (2.9e-3, format!("count {out}")),
            (4.9e-3, format!("count {out}")),
            (4.9e-3, "stats".into()),
            (4.9e-3, "end".into()),
        ] {
            text += &format!("{} {what}\n", ps(at));
        }
        for fidelity in BOTH {
            let run = d.run(&text, &[fidelity]);
            let share = 5e-3 + share(way, fidelity);
            let high = 3.3 * 10.0 / 10.04;
            let windows = run.answers("window", 3);
            // Constant, then a fall with 40 ohms into 100 nF.
            for v in &windows[0].1 {
                close("steady", *v, high, share);
            }
            close("highest", windows[1].1[1], high, share);
            near("lowest", windows[1].1[0], 0.0, 1e-3);
            let supply = &run.answers("window", 63)[0].1;
            assert!(supply[0] > 3.25 && supply[1] < 3.31, "{supply:?}");
            assert_eq!(run.answers("count", out).iter().map(|a| a.1.clone()).collect::<Vec<_>>(), [vec![2.0, 2.0], vec![4.0, 4.0]]);
        }
    }
}

// ------------------------------------------------------------------ events

fn edges(run: &Run) -> Vec<(u64, usize, bool)> {
    run.events().iter().filter(|e| !e.power).map(|e| (e.at, e.index, e.high)).collect()
}

/// An input that goes with its supply switches at 70 and 30 % of what that is now,
/// whichever of the two moves.
#[test]
fn levels_follow_the_supply() {
    for (way, kind) in WAYS {
        let mut b = stiff();
        b.supply("VDD", 3.0);
        b.source("bench", "VDD", 3.0, 0.01);
        b.capacitor("c1", "VDD", "GND", 1e-6);
        b.resistor("r", "V5", "IN", 1e3);
        b.element("c", Capacitor, &["IN", "GND"], &[("farads", 10e-12), kind[0], kind[1]]);
        let p1 = PinDef { absolute: Some(nihilo_ir::Range { min: -0.3, max: 9.0 }), ..io("P1", PinKind::Input) };
        let pins = [(pin("VDD", PinKind::PowerIn), Some("VDD")), (pin("VSS", PinKind::Ground), Some("GND")), (p1, Some("IN"))];
        b.chip("u", Some("VDD"), 1.0, 0.9, &pins);
        let d = Device::of(&b);
        let (line, supply, p1) = (d.param("host.e.volts"), d.param("bench.e.volts"), d.pin("u.P1"));
        let mut s = Script::default();
        s.at(0.0, at_once(line, 0.0));
        s.at(1e-3, ramp(line, 5.0, 11e-3)).at(12e-3, ramp(line, 0.0, 22e-3));
        s.at(23e-3, at_once(supply, 4.0)).at(23e-3, at_once(line, 2.1));
        s.at(24e-3, ramp(supply, 2.0, 34e-3)).at(35e-3, ramp(supply, 9.0, 42e-3));
        // 2.1 V at 500 V/s; 0.9 V; 2.1 V of 3 V at 200 V/s; 2.1 V of 7 V at 1000 V/s.
        let wanted = [(5.2e-3, true, 500.0), (20.2e-3, false, 500.0), (29e-3, true, 200.0), (40e-3, false, 1000.0)];
        for fidelity in BOTH {
            let found = edges(&d.run(&measured(&s, 45e-3), &[fidelity]));
            assert_eq!(found.iter().map(|e| (e.1, e.2)).collect::<Vec<_>>(), wanted.map(|w| (p1, w.1)), "{way} {fidelity}");
            for (f, w) in found.iter().zip(wanted) {
                let volts = if fidelity == "fast" { 2e-3 } else { 0.2e-3 };
                near(&format!("{way} {fidelity}"), f.0 as f64 * 1e-12, w.0, volts / w.2);
            }
        }
    }
}

/// The closed form and the solver find the same moments.
#[test]
fn both_ways_see_the_same_edges() {
    let mut found = Vec::new();
    for (_, kind) in WAYS {
        let mut b = stiff();
        b.resistor("up", "V5", "IN", 10e3);
        b.element("c", Capacitor, &["IN", "GND"], &[("farads", 1e-9), kind[0], kind[1]]);
        let level = |i: usize, vih: f64, vil: f64| {
            (PinDef { vih: fixed(vih), vil: fixed(vil), ..pin(&format!("P{i}"), PinKind::Bidir) }, Some("IN"))
        };
        let pins: Vec<_> = (0..8).map(|i| level(i, 1.0 + 0.45 * i as f64, 0.2 + 0.4 * i as f64)).collect();
        b.chip("u", None, 0.0, 0.0, &pins);
        let d = Device::of(&b);
        let mut s = Script::default();
        // Released for longer and longer, pulled low with 40 ohms in between.
        let mut t = 0.0;
        for i in 0..12 {
            s.at(t, Change::Drive(d.pin("u.P0"), Out::Low));
            t += 2e-6;
            s.at(t, Change::Drive(d.pin("u.P0"), Out::Z));
            t += 3e-6 * i as f64;
        }
        found.push(edges(&d.run(&measured(&s, t), &["exact"])));
    }
    let (closed, solved) = (&found[0], &found[1]);
    assert!(closed.len() > 100, "{}", closed.len());
    assert_eq!(closed.len(), solved.len());
    for (a, b) in closed.iter().zip(solved) {
        assert_eq!((a.1, a.2), (b.1, b.2));
        // 1 % of the time constant is 100 ns when it rises.
        near("edge", a.0 as f64, b.0 as f64, 50e3);
    }
}

/// By part and pin when several things happen at once: supplies first, the inputs of
/// each behind it.
#[test]
fn order_of_events() {
    let mut b = Bench::new();
    b.supply("V3V3", 3.3);
    b.source("host", "V3V3", 0.0, 0.1);
    b.capacitor("bulk", "V3V3", "GND", 1e-6);
    b.resistor("ra", "A", "V3V3", 1e3);
    b.resistor("rb", "B", "V3V3", 1e3);
    let power = |on: &'static str| [(pin("VDD", PinKind::PowerIn), Some(on)), (pin("VSS", PinKind::Ground), Some("GND"))];
    let mut u1 = power("V3V3").to_vec();
    u1.extend([(io("P1", PinKind::Bidir), Some("A")), (io("P2", PinKind::Input), Some("C"))]);
    let mut u2 = power("V3V3").to_vec();
    u2.extend([(io("P1", PinKind::Input), Some("B")), (io("P2", PinKind::Input), Some("A"))]);
    b.resistor("rc", "C", "GND", 1e3);
    b.chip("u1", Some("VDD"), 2.0, 1.5, &u1);
    b.chip("u2", Some("VDD"), 2.0, 1.5, &u2);
    b.chip("always", None, 0.0, 0.0, &[(input("P"), Some("A"))]);
    let d = Device::of(&b);
    let volts = d.param("host.e.volts");
    let mut s = Script::default();
    s.at(1e-3, ramp(volts, 3.3, 2e-3));
    s.at(3e-3, Change::Drive(d.pin("u1.P1"), Out::Low));
    s.at(4e-3, ramp(volts, 0.0, 5e-3));
    let (p11, p12, p22) = (d.pin("u1.P1"), d.pin("u2.P1"), d.pin("u2.P2"));
    let (u1, u2, always) = (d.part("u1"), d.part("u2"), d.part("always"));
    let free = d.pin("always.P");
    for fidelity in BOTH {
        let events = d.run(&measured(&s, 6e-3), &[fidelity]).events();
        let said: Vec<_> = events.iter().map(|e| (e.power, e.index, e.high)).collect();
        // Whatever has no supply is there from the start.
        let (start, rest): (Vec<_>, Vec<_>) = said.iter().partition(|e| e.0 && e.1 != u1 && e.1 != u2);
        assert_eq!(start, (0..=always).filter(|p| *p != u1 && *p != u2).map(|p| (true, p, true)).collect::<Vec<_>>());
        assert_eq!(said[..start.len()], start, "{fidelity}: {events:?}");
        let wanted = vec![
            (true, u1, true),
            (false, p11, true),
            (true, u2, true),
            (false, p12, true),
            (false, p22, true),
            // Low, driven by the first.
            (false, p11, false),
            (false, p22, false),
            (true, u1, false),
            (true, u2, false),
        ];
        let mine: Vec<_> = rest.into_iter().filter(|e| e.0 || e.1 != free).collect();
        assert_eq!(mine, wanted, "{fidelity}: {events:?}");
        let mut switched: Vec<u64> = events.iter().filter(|e| e.power).map(|e| e.at).collect();
        switched.dedup();
        assert_eq!(switched.len(), 3, "{events:?}");
    }
}

/// When a part goes off its pins let go, its loads end, what it tuned is forgotten,
/// its inputs read low. None of it comes back with the supply.
#[test]
fn what_ends_with_a_supply() {
    let mut b = Bench::new();
    b.supply("V3V3", 3.3);
    b.source("host", "V3V3", 3.3, 1.0);
    b.capacitor("bulk", "V3V3", "GND", 1e-6);
    b.resistor("r", "OUT", "GND", 1e3);
    b.resistor("up", "IN", "V3V3", 10e3);
    let pins = [
        (pin("VDD", PinKind::PowerIn), Some("V3V3")),
        (pin("VSS", PinKind::Ground), Some("GND")),
        (io("P1", PinKind::Bidir), Some("OUT")),
        (io("P2", PinKind::Bidir), Some("IN")),
    ];
    let chip = b.chip("u", Some("VDD"), 2.5, 2.4, &pins);
    b.inside(chip, "own", Resistor, &["VDD", "VSS"], &[("ohms", 1e3)]);
    let d = Device::of(&b);
    let (host, own) = (d.param("host.e.volts"), d.param("u.own.ohms"));
    let (vdd, p1, p2) = (d.pin("u.VDD"), d.pin("u.P1"), d.pin("u.P2"));
    let mut s = Script::default();
    s.at(1e-3, Change::Drive(p1, Out::High)).at(1e-3, Change::Load(vdd, 0.1));
    s.at(1e-3, Change::Param { param: own, value: 100.0, until: 0.0, tuned: true });
    // Given from outside while the tuned one counts.
    s.at(2e-3, at_once(own, 330.0));
    s.at(3e-3, at_once(host, 0.0)).at(4e-3, at_once(host, 3.3));
    // Nobody listens to a part that is off.
    s.at(3.5e-3, Change::Drive(p1, Out::High)).at(3.5e-3, Change::Load(vdd, 0.1));
    s.at(3.5e-3, Change::Param { param: own, value: 1.0, until: 0.0, tuned: true });
    let asked = format!("volts {} {}", d.net("OUT"), d.net("V3V3"));
    let mut text = s.text();
    for t in [2.9e-3, 3.5e-3, 5e-3] {
        text += &format!("{0} {asked}\n{0} level {p2}\n{0} count {1}\n", ps(t), d.net("IN"));
    }
    text += &format!("{} end\n", ps(5e-3));
    for fidelity in BOTH {
        let run = d.run(&text, &[fidelity]);
        let volts = run.volts();
        // 1 ohm feeds 100 mA, 100 ohms (that is what counts), 1040 and 10 k.
        let v = (3.3 - 0.1) / (1.0 + 0.01 + 1.0 / 1040.0);
        near("supply", volts[0].1[1], v, 2e-3);
        near("driven", volts[0].1[0], v * 1000.0 / 1040.0, 2e-3);
        near("off", volts[1].1[0], 0.0, 1e-3);
        near("released", volts[2].1[0], 0.0, 1e-3);
        near("only what was given from outside", volts[2].1[1], 3.3 / (1.0 + 1.0 / 330.0), 2e-3);
        let levels: Vec<_> = run.answers("level", p2).into_iter().map(|a| a.1[0]).collect();
        assert_eq!(levels, [1.0, 0.0, 1.0]);
        // Its net fell and rose, but nobody was there to see it.
        let counted: Vec<_> = run.answers("count", d.net("IN")).into_iter().map(|a| a.1).collect();
        assert_eq!(counted, [[0.0, 0.0], [0.0, 0.0], [0.0, 0.0]]);
    }
}

/// A model that moves its own resistor for a trial and gives it back: what came from outside before it and during it counts again.
#[test]
fn a_trial_gives_back_what_was_given() {
    let mut b = Bench::new();
    b.source("host", "OUT", 1.0, 1e3);
    b.resistor("r", "OUT", "GND", 1e3);
    let d = Device::of(&b);
    let (r, out) = (d.param("r.e.ohms"), d.net("OUT"));
    let mut s = Script::default();
    s.at(1e-3, at_once(r, 250.0)).at(4e-3, at_once(r, 3000.0));
    let mut text = s.text();
    for (t, by) in [(2e-3, 750.0), (3e-3, 0.0), (3.5e-3, 750.0), (5e-3, 0.0), (6e-3, 0.0)] {
        text += &format!("{} lean {r} {by:?}\n", ps(t));
    }
    for t in [0.5e-3, 1.5e-3, 2.5e-3, 3.2e-3, 5.5e-3, 6.5e-3] {
        text += &format!("{} volts {out}\n", ps(t));
    }
    text += &format!("{} end\n", ps(7e-3));
    for fidelity in BOTH {
        let run = d.run(&text, &[fidelity]);
        let seen: Vec<f64> = run.volts().iter().map(|a| a.1[0]).collect();
        // The divider of 1 kohm above 1000, 250, 250 + 750, 250, 3000 and 3000 ohms.
        for (v, wanted) in seen.iter().zip([0.5, 0.2, 0.5, 0.2, 0.75, 0.75]) {
            // The solver stops at 10 uV.
            near("divider", *v, wanted, 1e-5);
        }
        assert_eq!(seen.len(), 6);
    }
}

// ---------------------------------------------------------------- balances

/// Energy in the capacitances and coils of a design whose nets have these voltages.
/// `amps` is what flows through a part now, `inner` the voltage inside of a capacitor: behind
/// its series resistance it may be far from that of its nets.
fn stored(d: &Device, volts: &[f64], amps: impl Fn(usize) -> f64, inner: impl Fn(usize) -> f64) -> f64 {
    let mut joules = 0.0;
    for (id, part) in d.design.parts.iter().enumerate() {
        let def = d.design.def(id);
        let at = |pin: usize| volts[d.numbers.net(PinRef { part: id, pin })];
        for (pin, q) in def.pins.iter().enumerate() {
            let cell = q.kind.is_digital() || q.kind == PinKind::Analog;
            let own = q.farads.unwrap_or(if cell { 5e-12 } else { 0.0 });
            let trace = if part.pins[pin].is_some() { 2e-12 } else { 0.0 };
            joules += 0.5 * (own + trace) * at(pin).powi(2);
        }
        for e in &part.elements {
            let v = |a: usize, b: usize| {
                let of = |n: &Node| if let Node::Pin(p) = n { at(*p) } else { panic!("a node inside has no known voltage") };
                of(&e.nodes[a]) - of(&e.nodes[b])
            };
            let p = |name: &str| *e.params.iter().find(|(n, _)| *n == name).unwrap().1;
            // Nobody sees less than a millivolt in the balance.
            let behind = || if p("esr") * amps(id) > 1e-3 { inner(id) } else { v(0, 1) };
            joules += match e.kind {
                // The integral of v dq.
                Capacitor if p("v_half") > 0.0 => {
                    let half = p("v_half");
                    let (floor, v) = (p("floor"), behind());
                    0.5 * p("farads") * (floor * v * v + (1.0 - floor) * half * half * (1.0 + (v / half).powi(2)).ln())
                }
                Capacitor => 0.5 * p("farads") * behind().powi(2),
                Inductor => 0.5 * p("henries") * amps(id).powi(2),
                Diode => 0.5 * p("cj") * v(0, 1).powi(2),
                Nmos | Pmos => 0.5 * (p("cgs") * v(1, 2).powi(2) + p("cgd") * v(1, 0).powi(2) + p("cds") * v(0, 2).powi(2)),
                _ => 0.0,
            };
        }
    }
    joules
}

/// Energy delivered, turned into heat, and stored at the end.
fn balance(d: &Device, case: &compare::Case, fidelity: &str) -> Result<[f64; 3], String> {
    let (parts, nets) = (d.design.parts.len(), d.numbers.net_count());
    let list = (0..nets).map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
    let (end, before) = (ps(case.seconds), ps(case.seconds) - 1000);
    let mut text = case.script.text();
    for t in [before, end] {
        for p in 0..parts {
            text += &format!("{t} coulombs {p}\n");
        }
    }
    text += &format!("{end} volts {list}\n{end} stats\n{end} end\n");
    let run = d.try_run(&text, &[fidelity])?;
    if let Some(e) = run.error() {
        return Err(e.into());
    }
    let volts = run.volts().pop().unwrap().1;
    let amps = |part: usize| {
        let q = run.answers("coulombs", part);
        (q[1].1[0] - q[0].1[0]) / 1e-9
    };
    let heat = (0..parts).map(|p| run.part(p).joules).sum();
    let books = std::cell::OnceCell::new();
    let inner = |part: usize| books.get_or_init(|| books::inner(case, fidelity).expect("it has just run"))[part];
    Ok([run.supply()[2], heat, stored(d, &volts, amps, inner)])
}

/// What sources deliver is heat, or stored: in circuits put together at random and
/// with everything the board of the example has.
#[test]
fn energy_is_conserved() {
    let mut judged = 0;
    // In 5223 a large capacitor is far from full behind its series resistance.
    for seed in random::seeds(&Vec::from_iter((0..60).chain([5223]))) {
        let c = random::circuit(seed);
        // Batteries on the board, tones and sparks do not count as supplies.
        let battery = |p: &nihilo_ir::Part| p.elements.iter().any(|e| e.kind == Supply) && !c.bench.design.defs[p.def].is_virtual();
        let foreign = |c: &Change| matches!(c, Change::Inject(_, Injected::Sine { .. } | Injected::Discharge { .. }));
        if c.bench.design.parts.iter().any(battery) || c.script.changes.iter().any(|(_, c)| foreign(c)) {
            continue;
        }
        judged += 1;
        let d = Device::at(&c.bench, c.celsius);
        for fidelity in BOTH {
            let [given, heat, kept] = balance(&d, &c, fidelity).unwrap_or_else(|e| panic!("{seed}: {e}"));
            println!("{seed} {fidelity}: delivered {given:.6e} heat {heat:.6e} stored {kept:.6e} off {:.2e}", (heat + kept) / given - 1.0);
            close(&format!("circuit {seed} {fidelity}"), heat + kept, given, 0.01);
        }
    }
    assert!(judged >= 15, "{judged}");
}

/// A regulator pulls its output and what follows it up a ramp of 20 us. Where that ends
/// nobody owes anybody a charge: the voltage stays.
#[test]
fn a_ramp_ends_where_it_should() {
    let mut b = Bench::new();
    b.supply("V5", 5.0).supply("V3V3", 3.3);
    b.source("host", "V5", 5.0, 0.1);
    b.capacitor("c5", "V5", "GND", 1e-6);
    let ldo = [("volts", 3.3), ("dropout_ohms", 0.4), ("limit", 0.4), ("line", 0.0), ("soft_start", 20e-6)];
    b.element("ldo", Ldo, &["V5", "V3V3", "GND", "V5"], &ldo);
    b.capacitor("c33", "V3V3", "GND", 100e-12);
    let pins = [
        (pin("VDD", PinKind::PowerIn), Some("V3V3")),
        (pin("VSS", PinKind::Ground), Some("GND")),
        (io("P1", PinKind::Output), Some("HIGH")),
    ];
    let u = b.chip("u1", Some("VDD"), 1.0, 0.9, &pins);
    let d = Device::of(&b);
    let mut s = Script::default();
    s.when_on(u, Change::Drive(d.pin("u1.P1"), Out::High));
    for (fidelity, band) in [("fast", 1e-3), ("exact", 0.1e-3)] {
        let mut text = s.text();
        for i in 0..100 {
            text += &format!("{} volts {}\n", ps(20.5e-6 + i as f64 * 0.1e-6), d.net("V3V3"));
        }
        let run = d.run(&format!("{text}{} end\n", ps(31e-6)), &[fidelity]);
        assert!(run.error().is_none());
        for (t, v) in run.volts() {
            println!("{fidelity} {t} {:.6}", v[0]);
            near(&format!("{fidelity} at {t}"), v[0], 3.3, 2.0 * band);
        }
    }
}

/// A supply behind 1 kilohm with 10 nF, and 100 uF from there to a net that a source of
/// 1 V behind 100 ohms lifts: the supply goes up with it at once, because the large
/// capacitor holds nothing against ground.
#[test]
fn a_supply_lifted_by_a_signal() {
    let mut b = Bench::new();
    b.supply("V3V3", 3.3);
    b.source("weak", "V3V3", 3.3, 1e3);
    b.capacitor("c", "V3V3", "GND", 10e-9);
    b.capacitor("large", "V3V3", "OUT", 100e-6);
    b.resistor("r", "OUT", "GND", 1e3);
    let d = Device::of(&b);
    let (v3v3, out) = (d.net("V3V3"), d.net("OUT"));
    let mut s = Script::default();
    s.at(4.0, Change::Inject(out, Injected::Source { volts: 1.0, ohms: 100.0 }));
    // The source sees 500 ohms and 10 nF, and 2 pF for each pin on the two nets.
    let (high, tau) = (1.0 / 1.2, 100.0 / 1.2 * 10.01e-9);
    for (fidelity, band) in [("fast", 1e-3), ("exact", 0.1e-3)] {
        let mut text = s.text();
        for i in 1..50 {
            text += &format!("{} volts {v3v3} {out}\n", ps(4.0 + i as f64 * 0.1e-6));
        }
        let run = d.run(&format!("{text}{} end\n", ps(4.0 + 5e-6)), &[fidelity]);
        assert!(run.error().is_none());
        for (i, (_, v)) in run.volts().iter().enumerate() {
            let expected = high * (1.0 - (-(i as f64 + 1.0) * 0.1e-6 / tau).exp());
            near(&format!("{fidelity}, supply after {}00 ns", i + 1), v[0] - 3.3, expected, 3.0 * band);
            near(&format!("{fidelity}, signal after {}00 ns", i + 1), v[1], expected, 3.0 * band);
        }
    }
}

/// A net is taken along by another one through a capacitor and then goes back by itself.
/// Both have one closed form with two or three time constants, which is compared with short
/// steps of Runge and Kutta's method.
#[test]
fn a_net_that_turns_around() {
    const STEP: f64 = 0.5e-9;
    for esr in [0.0, 1e3] {
        let mut b = stiff();
        b.element("sw", Switch, &["V5", "A"], &[("ron", 100.0), ("roff", 1e12)]);
        b.resistor("ra", "A", "GND", 1e3);
        b.capacitor("ca", "A", "GND", 1e-9);
        b.element("cc", Capacitor, &["A", "B"], &[("farads", 10e-9), ("esr", esr)]);
        b.resistor("rb", "B", "GND", 10e3);
        b.chip("u", None, 0.0, 0.0, &[(input("P"), Some("B"))]);
        let d = Device::of(&b);
        let mut s = Script::default();
        s.at(1e-3, at_once(d.param("sw.e.closed"), 1.0));
        let runs = BOTH.map(|fidelity| (fidelity, d.run(&measured(&s, 1.5e-3), &[fidelity])));

        // Four and three pins at the nets, one of them an input.
        let (ca, cb, cc) = (1e-9 + 4.0 * 2e-12, 5e-12 + 3.0 * 2e-12, 10e-9);
        // Voltages of both nets and inside the capacitor between them, then its current and
        // its heat behind low-passes of 1 us.
        let current = |x: &[f64; 5]| {
            let (into_a, into_b) = ((5.0 - x[0]) / 100.0 - x[0] / 1e3, -x[1] / 10e3);
            if esr > 0.0 { (x[0] - x[1] - x[2]) / esr } else { (into_a / ca - into_b / cb) / (1.0 / ca + 1.0 / cb + 1.0 / cc) }
        };
        let slope = |x: &[f64; 5]| {
            let i = current(x);
            let (into_a, into_b) = ((5.0 - x[0]) / 100.0 - x[0] / 1e3, -x[1] / 10e3);
            [(into_a - i) / ca, (into_b + i) / cb, i / cc, (i - x[3]) / 1e-6, (i * i * esr - x[4]) / 1e-6]
        };
        let ahead = |x: &[f64; 5], by: f64, k: &[f64; 5]| std::array::from_fn(|i| x[i] + by * k[i]);
        let mut x = [0.0f64; 5];
        let (mut up, mut down, mut top, mut area, mut charge, mut heat) = (0.0, 0.0, 0.0f64, 0.0, 0.0, 0.0);
        let (mut amps, mut watts, mut volts) = (0.0f64, 0.0f64, 0.0f64);
        for n in 0..(0.5e-3 / STEP) as usize {
            let k1 = slope(&x);
            let k2 = slope(&ahead(&x, STEP / 2.0, &k1));
            let k3 = slope(&ahead(&x, STEP / 2.0, &k2));
            let k4 = slope(&ahead(&x, STEP, &k3));
            let next: [f64; 5] = std::array::from_fn(|i| x[i] + STEP / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]));
            let passed = |level: f64| 1e-3 + (n as f64 + (level - x[1]) / (next[1] - x[1])) * STEP;
            if x[1] < 2.0 && next[1] >= 2.0 {
                up = passed(2.0);
            }
            if x[1] > 0.8 && next[1] <= 0.8 {
                down = passed(0.8);
            }
            let (i, j) = (current(&x), current(&next));
            area += (x[1] + next[1]) / 2.0 * STEP;
            charge += (i.abs() + j.abs()) / 2.0 * STEP;
            heat += (i * i + j * j) / 2.0 * esr * STEP;
            x = next;
            top = top.max(x[1]);
            volts = volts.max((x[0] - x[1]).abs());
            amps = amps.max(x[3].abs());
            watts = watts.max(x[4]);
        }

        for (fidelity, run) in runs {
            let what = |name: &str| format!("{fidelity}, {esr} ohms: {name}");
            let (n, part) = (run.net(d.net("B")), run.part(d.part("cc")));
            let events: Vec<_> = run.events().iter().filter(|e| !e.power).map(|e| (e.high, e.at as f64 * 1e-12)).collect();
            assert_eq!(events.iter().map(|e| e.0).collect::<Vec<_>>(), [true, false], "{}", what("events"));
            close(&what("time up"), events[0].1 - 1e-3, up - 1e-3, 1e-3);
            close(&what("time down"), events[1].1 - 1e-3, down - 1e-3, 1e-3);
            close(&what("top"), n.max, top, 5e-4);
            close(&what("last"), n.last, x[1], 1e-3);
            close(&what("integral"), n.volt_seconds, area, 5e-4);
            close(&what("charge"), part.coulombs, charge, 1e-3);
            close(&what("peak of the current"), part.peak_amps, amps, 3e-3);
            close(&what("peak of the voltage"), part.peak_volts, volts, 1e-3);
            near(&what("heat"), part.joules, heat, 1e-3 * heat);
            near(&what("peak of the heat"), part.peak_watts, watts, 3e-3 * watts);
        }
    }
}

/// A row of equal resistors with equal capacitors from each joint to ground, which is how a telegraph cable was reckoned first: each mode is a
/// sine along the row, and the end of it has to come to rest without one step of a solver.
/// The capacitors count by themselves, for each may have a resistance inside.
#[test]
fn eight_voltages_have_a_closed_solution() {
    for esr in [0.0, 1e-3] {
        row_of_four(esr);
    }
}

fn row_of_four(esr: f64) {
    const ROW: usize = 4;
    let (ohms, farads, begin) = (1e3, 100e-9, 1e-3);
    let mut b = stiff();
    b.element("sw", Switch, &["V5", "N1"], &[("ron", ohms), ("roff", 1e12)]);
    for i in 1..=ROW {
        b.element(&format!("c{i}"), Capacitor, &[&format!("N{i}"), "GND"], &[("farads", farads), ("esr", esr)]);
        if i < ROW {
            b.resistor(&format!("r{i}"), &format!("N{i}"), &format!("N{}", i + 1), ohms);
        }
    }
    b.chip("u", None, 0.0, 0.0, &[(input("P"), Some(&format!("N{ROW}")))]);
    let d = Device::of(&b);
    let nets: Vec<usize> = (1..=ROW).map(|i| d.net(&format!("N{i}"))).collect();
    let names = nets.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
    let mut s = Script::default();
    s.at(begin, at_once(d.param("sw.e.closed"), 1.0));
    let times: Vec<f64> = [0.1, 0.3, 1.0, 3.0, 10.0, 30.0, 100.0, 300.0].map(|t| t * ohms * farads).to_vec();
    let mut text = s.text();
    for t in &times {
        text += &format!("{} volts {names}\n", ps(begin + t));
    }
    text += &format!("{} end\n", ps(50e-3));
    let volts = |i: usize, t: f64| {
        let mode = |m: usize| {
            let angle = (2 * m - 1) as f64 * std::f64::consts::PI / (2 * ROW + 1) as f64;
            let rate = 4.0 * (angle / 2.0).sin().powi(2) / (ohms * farads);
            2.0 / (2 * ROW + 1) as f64 / (angle / 2.0).tan() * (i as f64 * angle).sin() * (-rate * t).exp()
        };
        5.0 * (1.0 - (1..=ROW).map(mode).sum::<f64>())
    };
    for fidelity in BOTH {
        let run = d.run(&text, &[fidelity, "time"]);
        assert!(run.error().is_none(), "{:?}", run.error());
        for (t, (_, seen)) in times.iter().zip(run.volts()) {
            for (i, v) in seen.iter().enumerate() {
                // The pins of the parts add 4 to 6 pF to 100 nF.
                near(&format!("{fidelity}, {esr} ohm: N{} after {t} s", i + 1), *v, volts(i + 1, *t), 0.5e-3);
            }
        }
        // Those of the supply, more of them where it is looked at closely. With the row in steps there are 400 and more.
        assert!(run.time().solves < 200.0, "{fidelity}, {esr} ohm: {} solves", run.time().solves);
    }
}

/// Ten thousand times 1 nF is charged from 3.3 V and emptied into ground: not a
/// thousandth of the charge gets lost between the supply and the pin.
#[test]
fn charge_is_conserved() {
    for (way, kind) in WAYS {
        let mut b = two_chips();
        b.element("c", Capacitor, &["OUT", "GND"], &[("farads", 1e-9), kind[0], kind[1]]);
        b.resistor("r", "V3V3", "GND", 3.3e3);
        let d = Device::of(&b);
        let periods = if way == "solver" { 1000 } else { 10_000 };
        let mut s = Script::default();
        s.square(d.pin("u1.P1"), 1e-3, 1e-3 + periods as f64 * 1e-6 + 0.5e-6, 1e6, 0.5);
        let end = 2e-3 + periods as f64 * 1e-6;
        for fidelity in BOTH {
            let run = d.run(&measured(&s, end), &[fidelity]);
            let last = run.net(d.net("V3V3")).last;
            // The net of the pin, and what the supply holds at the end.
            let pumped = periods as f64 * 3.3 * (1e-9 + 5e-12 + 2.0 * 2e-12);
            let held = last * (1e-6 + 5.0 * 2e-12);
            let taken = run.net(d.net("V3V3")).volt_seconds / 3.3e3;
            close(&format!("{way} {fidelity}: from the supply"), run.supply()[0], pumped + held + taken, 1e-3);
            close(&format!("{way} {fidelity}: into the chip"), run.part(d.part("u1")).coulombs, pumped, 1e-3);
        }
    }
}

// ------------------------------------------------------------------- state

/// What must have no effect: that time advances in pieces of any length, that the
/// block of the state goes on at another address now and then, that somebody asks
/// questions. Everything said and every byte of the state stay the same.
fn undisturbed(name: &str, d: &Device, script: &str) {
    for fidelity in BOTH {
        let plain = d.run(script, &[fidelity]);
        assert!(plain.error().is_none(), "{name}: {:?}", plain.error());
        for how in [&["slice=1"][..], &["move=2"], &["ask=3"], &["slice=4", "move=5", "ask=6"]] {
            let arguments: Vec<&str> = [fidelity].into_iter().chain(how.iter().copied()).collect();
            alike(&format!("{name} {arguments:?}"), &plain, &d.run(script, &arguments));
        }
    }
}

/// Both said the same, and left the same bytes.
fn alike(what: &str, a: &Run, b: &Run) {
    let first = a.lines.iter().zip(&b.lines).position(|(a, b)| a != b);
    if let Some(line) = first.or((a.lines.len() != b.lines.len()).then_some(0)) {
        panic!("{what} differs in line {line}:\n{}\n{}", a.lines[line], b.lines[line]);
    }
}

/// Every net traced, all measurements ten times, some of them starting anew.
fn observed(c: &compare::Case, nets: usize) -> String {
    let mut text = c.script.text();
    for n in 0..nets {
        text += &format!("0 trace {n} 1\n");
    }
    for i in 1..10 {
        let t = ps(c.seconds * i as f64 / 10.0);
        text += &format!("{t} stats\n{t} volts 1 2 3\n");
        if i % 3 == 0 {
            text += &format!("{t} reset\n");
        }
    }
    format!("{text}{} end\n", ps(c.seconds))
}

#[test]
fn nothing_depends_on_who_looks() {
    let mut all = vec![("bus".into(), cases::bus()), ("buzzer".into(), cases::buzzer()), ("sentinel".into(), cases::sentinel())];
    // From 1036 on with clusters that take their steps together with the supplies.
    let seeds = random::seeds(&[0, 1, 2, 3, 4, 5, 1036, 1041, 2001, 2167]);
    all.extend(seeds.into_iter().map(|seed| (format!("circuit {seed}"), random::circuit(seed))));
    for (name, c) in all {
        let d = Device::at(&c.bench, c.celsius);
        undisturbed(&name, &d, &observed(&c, d.numbers.net_count()));
    }
}

/// Nor does anything depend on what lay on the stack: a compiler that does not optimise
/// stores records with whatever was in their holes, and leaves the same bytes.
#[test]
fn nothing_depends_on_what_lay_there() {
    let plainly: Vec<&str> = HOST_FLAGS.iter().copied().chain(["-O0"]).collect();
    let mut all = vec![("bus".into(), cases::bus()), ("sentinel".into(), cases::sentinel())];
    all.extend(random::seeds(&[2, 5, 1036, 2001]).into_iter().map(|seed| (format!("circuit {seed}"), random::circuit(seed))));
    for (name, c) in all {
        let d = Device::at(&c.bench, c.celsius);
        let other = Device::build(&c.bench.design, c.celsius, &plainly, &[]);
        let script = observed(&c, d.numbers.net_count());
        for fidelity in BOTH {
            alike(&format!("{name} {fidelity}"), &d.run(&script, &[fidelity]), &other.run(&script, &[fidelity, "soil=1"]));
        }
    }
}

// ---------------------------------------------------------------- failures

/// Switched on and off, 20 ms in all. Ends in time, and every number is one.
fn survives(name: &str, b: &Bench, extra: &str) -> Run {
    let d = Device::of(b);
    let mut last = None;
    for fidelity in BOTH {
        let list = (0..d.numbers.net_count()).map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
        let mut text = extra.to_string();
        for i in 1..=20 {
            text += &format!("{} volts {list}\n", ps(i as f64 * 1e-3));
        }
        let run = d.try_run(&format!("{text}{0} stats\n{0} end\n", ps(50e-3)), &[fidelity]).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(run.error().is_none(), "{name} {fidelity}: {:?}", run.error());
        for (t, volts) in run.volts() {
            assert!(volts.iter().all(|v| v.abs() < 100.0), "{name} {fidelity} at {t}: {volts:?}");
        }
        for part in 0..d.design.parts.len() {
            let p = run.part(part);
            assert!(p.coulombs.is_finite() && p.joules.is_finite() && p.peak_amps.is_finite(), "{name} {fidelity}: {p:?}");
        }
        last = Some(run);
    }
    last.unwrap()
}

/// Random circuits with values up to a thousand times away from what anybody would
/// build still have a solution, and it is found in time. Or, in 3272, a chip that finds
/// no rest. `NIHILO_SEEDS` chooses others.
#[test]
fn wild_circuits() {
    let mut bad = Vec::new();
    for seed in random::seeds(&[3000, 3001, 3002, 3003, 3004, 3005, 3272]) {
        let c = random::circuit(seed);
        let d = Device::at(&c.bench, c.celsius);
        for fidelity in BOTH {
            let text = format!("{}{1} stats\n{1} end\n", c.script.text(), ps(c.seconds));
            let begun = std::time::Instant::now();
            let said = match d.try_run(&text, &[fidelity]) {
                Err(e) => e,
                Ok(run) => run.error().unwrap_or("solved").to_string(),
            };
            println!("wild {seed} {fidelity} {:.0} ms: {said}", begun.elapsed().as_secs_f64() * 1e3);
            if said != "solved" && !said.contains("goes on and off without end") {
                bad.push(format!("{seed} {fidelity}: {said}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The supply of a motor behind a transistor that 100 kohm and 1 uF let come slowly, and a stop
/// whose contact lies in the line to its gate. Its gate goes to half the supply.
fn motor_behind_a_stop(volts: f64) -> Bench {
    let mut b = Bench::new();
    b.supply("VIN", volts).supply("VM", volts).supply("V5", 5.0);
    b.element("cin", Capacitor, &["VIN", "GND"], &[("farads", 10e-6), ("esr", 3e-3), ("v_half", 4.8), ("floor", 0.045)]);
    b.element("bulk", Capacitor, &["VIN", "GND"], &[("farads", 100e-6), ("esr", 0.2)]);
    // AO4407A
    let body = [("cgs", 2.4e-9), ("cgd", 0.4e-9), ("cds", 25e-12), ("body_is", 1e-11), ("body_n", 1.1), ("body_rs", 5e-3)];
    let q: Vec<_> = [("vto", 2.2), ("kp", 40.0), ("lambda", 0.01), ("rds", 8e-3)].into_iter().chain(body).collect();
    b.element("q", Pmos, &["VM", "GATE", "VIN"], &q);
    b.resistor("up", "GATE", "VIN", 100e3);
    b.element("slow", Capacitor, &["GATE", "VIN"], &[("farads", 1e-6), ("esr", 11e-3), ("v_half", 6.85), ("floor", 0.045)]);
    b.outside("stop", Switch, &["GATE", "LINE"], &[("ron", 0.05), ("roff", 1e9), ("closed", 1.0)]);
    b.resistor("down", "LINE", "GND", 100e3);
    b.element("cm", Capacitor, &["VM", "GND"], &[("farads", 220e-6), ("esr", 0.1)]);
    b.element("cc", Capacitor, &["VM", "GND"], &[("farads", 10e-6), ("esr", 3e-3), ("v_half", 4.8), ("floor", 0.045)]);
    let reg = [("volts", 5.0), ("dropout_volts", 1.7), ("dropout_ohms", 1.0), ("limit", 0.2), ("iq", 3e-3)];
    b.element("reg", Ldo, &["VIN", "V5", "GND", "VIN"], &reg);
    b.element("c5", Capacitor, &["V5", "GND"], &[("farads", 1e-6), ("esr", 11e-3), ("v_half", 6.85), ("floor", 0.045)]);
    let pins =
        [(pin("VDD", PinKind::PowerIn), Some("V5")), (pin("VSS", PinKind::Ground), Some("GND")), (io("RUN", PinKind::Output), Some("RUN"))];
    let mcu = b.chip("mcu", Some("VDD"), 2.7, 2.5, &pins);
    b.resistor("rg", "RUN", "G", 100.0);
    b.resistor("rgs", "G", "GND", 10e3);
    b.element("low", Nmos, &["D", "G", "GND"], cases::AO3400A);
    b.element("winding", Inductor, &["VM", "W"], &[("henries", 1e-3), ("dcr", volts / 2.0)]);
    b.resistor("rw", "W", "D", 0.1);
    b.element("free", Diode, &["D", "VM"], &[("is", 1e-7), ("n", 1.05), ("rs", 0.05)]);
    assert_eq!(b.design.parts[mcu].path, "mcu");
    b
}

/// Whenever somebody presses the stop and lets it go, the circuit goes on, and a moment later
/// there is little to be seen of another moment.
#[test]
fn a_stop_at_any_moment() {
    let mut bad = Vec::new();
    for volts in [12.0, 24.0] {
        let mut b = motor_behind_a_stop(volts);
        b.source("bench", "VIN", 0.0, 0.05);
        let d = Device::of(&b);
        let run = d.pin("mcu.RUN");
        let mut seed = 0x9e3779b97f4a7c15u64;
        let mut any = |from: f64, to: f64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            from + (to - from) * (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        for i in 0..100 {
            let (press, release) = (any(0.1, 0.9), any(0.0, 0.5));
            let mut s = Script::default();
            s.at(0.0, ramp(d.param("bench.e.volts"), volts, 5e-3));
            s.when_on(d.part("mcu"), Change::Drive(run, Out::High));
            s.at(press, at_once(d.param("stop.e.closed"), 0.0));
            s.at(press + release, at_once(d.param("stop.e.closed"), 1.0));
            let end = 2.0;
            let text = format!("{}{1} stats\n{1} end\n", s.text(), ps(end));
            let begun = std::time::Instant::now();
            let said = match d.try_run(&text, &["fast"]) {
                Err(e) => e,
                Ok(run) => run.error().unwrap_or("solved").to_string(),
            };
            println!("{volts} V, {press:.6} s, {release:.6} s: {said}, {:.0} ms", begun.elapsed().as_secs_f64() * 1e3);
            if said != "solved" {
                bad.push(format!("{volts} V, {i}, {press} s, {release} s: {said}"));
            }
        }
    }
    assert!(bad.is_empty(), "{} failed\n{}", bad.len(), bad.join("\n"));
}

/// The same behind an adapter that takes nothing back. When its plug is pulled, the coil of its
/// cable lifts the contact by kilovolts, and nothing takes them away. When the plug is back they
/// jump onto the supply within a picosecond, and it goes on as if nothing had been.
#[test]
fn a_plug_that_is_out_for_a_moment() {
    let mut b = motor_behind_a_stop(12.0);
    b.supply("PLUG", 12.0);
    b.outside("source", Supply, &["S0", "GND"], &[("volts", 12.0), ("ohms", 0.05)]);
    b.outside("way", Diode, &["S0", "S1"], &[("is", 1e-9), ("n", 1.0), ("rs", 0.01)]);
    b.outside("cable", Inductor, &["S1", "PLUG"], &[("henries", 1e-6), ("dcr", 0.05)]);
    b.outside("plug", Switch, &["PLUG", "VIN"], &[("ron", 0.01), ("roff", 1e9), ("closed", 1.0)]);
    let bv = [("is", 1.74e-11), ("n", 1.36), ("rs", 0.1), ("cj", 1e-9), ("bv", 17.2), ("rbv", 0.232)];
    b.element("tvs", Diode, &["GND", "VIN"], &bv);
    let d = Device::of(&b);
    let mut bad = Vec::new();
    // The regulator takes 3 mA for itself, and both resistors at the gate have 200 kohm.
    let after = 12.0 - 25.69e-3 * ((3e-3 + 12.0 / 200e3) / 1e-9f64).ln();
    for fidelity in BOTH {
        for out in [1e-6, 3e-6, 10e-6, 30e-6, 100e-6, 1e-3] {
            for back in [2e-6, 20e-6, 1e-3] {
                let mut s = Script::default();
                s.at(out, at_once(d.param("plug.e.closed"), 0.0));
                s.at(out + back, at_once(d.param("plug.e.closed"), 1.0));
                let end = ps(1.0);
                let what = format!("{fidelity}, out after {out} s for {back} s");
                match d.try_run(&format!("{}{end} volts {} {}\n{end} end\n", s.text(), d.net("VM"), d.net("GATE")), &[fidelity]) {
                    Err(e) => bad.push(format!("{what}: {e}")),
                    Ok(run) if run.error().is_some() => bad.push(format!("{what}: {}", run.error().unwrap())),
                    Ok(run) => {
                        let volts = &run.volts()[0].1;
                        near(&format!("{what}: supply of the motor"), volts[0], after, 0.02);
                        near(&format!("{what}: gate"), volts[1], volts[0] / 2.0, 0.05);
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} failed\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn hostile_circuits() {
    // Nothing but ground, and a net that nothing is connected to.
    let mut b = Bench::new();
    survives("nothing at all", &b, "");
    b.net("LONELY");
    b.supply("ALONE", 5.0);
    survives("nets without pins", &b, "");

    // A short circuit between supplies, by way of wires.
    let mut b = Bench::new();
    b.supply("A", 5.0).supply("B", 3.0);
    b.source("s1", "A", 5.0, 0.0);
    b.source("s2", "B", 3.0, 0.0);
    b.resistor("wire", "A", "B", 0.0);
    b.resistor("loop1", "A", "X", 0.0);
    b.resistor("loop2", "X", "Y", 0.0);
    b.resistor("loop3", "Y", "A", 0.0);
    b.resistor("self", "X", "X", 0.0);
    b.capacitor("c1", "A", "GND", 1e-6);
    b.capacitor("c2", "B", "GND", 0.0);
    let run = survives("supplies against each other", &b, "");
    // 2 V over three times 1 milliohm.
    near("in the middle", run.volts().last().unwrap().1[1], 5.0 - 2.0 / 3.0, 1e-3);

    // 1 pF next to 1 F, microohms next to gigaohms.
    let mut b = Bench::new();
    b.supply("V", 3.3);
    b.source("s", "V", 3.3, 1e-6);
    b.capacitor("huge", "V", "GND", 1.0);
    b.capacitor("tiny", "V", "GND", 1e-12);
    b.resistor("r1", "V", "P", 1e-6);
    b.capacitor("c1", "P", "GND", 1e-12);
    b.resistor("r2", "P", "Q", 1e9);
    b.capacitor("c2", "Q", "GND", 1.0);
    b.capacitor("c3", "Q", "P", 1e-15);
    b.element("l", Inductor, &["Q", "Z"], &[("henries", 1e-12), ("dcr", 0.0)]);
    b.element("c4", Capacitor, &["Z", "GND"], &[("farads", 1e-12), ("esr", 1e6), ("v_half", 0.01)]);
    survives("far apart", &b, "");

    // The same on a supply net itself, without anything that would hold it.
    let mut b = Bench::new();
    b.supply("V", 5.0).supply("W", 5.0);
    b.source("s", "V", 5.0, 0.5);
    b.capacitor("tiny", "V", "GND", 1e-12);
    b.element("huge", Capacitor, &["V", "GND"], &[("farads", 1.0), ("esr", 0.01)]);
    b.resistor("r1", "V", "P", 0.0);
    b.resistor("r2", "P", "W", 0.0);
    b.capacitor("tiny2", "W", "GND", 1e-12);
    survives("far apart on a supply", &b, "");

    // Nothing leads to ground.
    let mut b = stiff();
    b.capacitor("c1", "F", "G", 1e-9);
    b.capacitor("c2", "V5", "F", 1e-9);
    b.element("d1", Diode, &["F", "H"], &[("is", 1e-14), ("n", 1.0), ("rs", 0.0)]);
    b.element("d2", Diode, &["H", "G"], &[("is", 1e-14), ("n", 1.0), ("rs", 0.0), ("bv", 5.0)]);
    b.element("l1", Inductor, &["I", "J"], &[("henries", 1e-3)]);
    b.element("q1", Nmos, &["K", "L", "M"], &[("vto", 1.0), ("kp", 1.0)]);
    let pins: Vec<Pin> = [PinKind::Bidir, PinKind::Input, PinKind::OpenDrain, PinKind::Analog, PinKind::PowerIn, PinKind::Ground]
        .into_iter()
        .enumerate()
        .map(|(i, kind)| (pin(&format!("P{i}"), kind), None))
        .collect();
    b.chip("loose", None, 0.0, 0.0, &pins);
    b.chip("dead", Some("P4"), 2.0, 1.0, &pins);
    let d = Device::of(&b);
    let extra = format!("5000000 drive {0} h\n6000000 pull {0} l\n7000000 drive {1} l\n", d.pin("loose.P0"), d.pin("loose.P2"));
    survives("floating", &b, &extra);

    // Values at the ends of what somebody may write down.
    let mut b = Bench::new();
    b.supply("V", 5.0);
    b.source("s", "V", 5.0, 0.5);
    b.capacitor("c", "V", "GND", 1e-6);
    b.element("d0", Diode, &["V", "A"], &[("is", 0.0), ("n", 0.0), ("rs", 0.0)]);
    b.element("d1", Diode, &["V", "B"], &[("is", 1.0), ("n", 0.01), ("rs", 0.0), ("bv", 1e-3), ("rbv", 0.0)]);
    b.element("d2", Diode, &["GND", "V"], &[("is", 1e-30), ("n", 1.0), ("rs", 1e-3), ("cj", 1e-6), ("bv", 3.0), ("rbv", 0.0)]);
    b.element("q0", Nmos, &["V", "V", "C"], &[("vto", -5.0), ("kp", 1e6), ("rds", 0.0), ("lambda", 5.0)]);
    b.element("q1", Pmos, &["GND", "GND", "D"], &[("vto", 0.0), ("kp", 0.0)]);
    b.element("l0", Inductor, &["V", "E"], &[("henries", 0.0)]);
    b.element("load", Load, &["E", "GND"], &[("amps", 3.0), ("volts_min", 0.0)]);
    b.element("back", Load, &["F", "GND"], &[("amps", -1e-3), ("volts_min", 1.0)]);
    b.resistor("rf", "F", "GND", -5.0);
    b.element("u", Ldo, &["V", "O", "GND", "O"], &[("volts", 3.3), ("dropout_ohms", 0.0), ("limit", 1.0), ("en_volts", 1.0)]);
    b.element("w", Ldo, &["V", "W", "GND", "V"], &[("volts", 1.8), ("dropout_ohms", 0.0), ("limit", 0.3), ("short", 0.5)]);
    b.element("sw", Switch, &["W", "O"], &[("ron", 0.0), ("roff", 0.0)]);
    survives("odd values", &b, "");
}

/// Supplies with next to no capacitance, and what stands behind a few milliohms: they
/// are solved together, in steps that suit the whole and not the smallest part.
#[test]
fn supplies_without_capacitors_cost_little() {
    let far = cases::remote_reservoir(100e-12, 0.1);
    let series = cases::supplies_in_series(1e-12, 1e-3);
    for (name, c, most) in [("reservoir", far, 150e3), ("in series", series, 350e3), ("random", random::circuit(1036), 10e3)] {
        let d = Device::at(&c.bench, c.celsius);
        for fidelity in BOTH {
            let run = d.run(&format!("{}{} end\n", c.script.text(), ps(c.seconds)), &[fidelity, "time"]);
            assert!(run.error().is_none(), "{name}: {:?}", run.error());
            let solves = run.time().solves;
            println!("{name} {fidelity}: {solves} calls of a solver");
            assert!(solves < most, "{name} {fidelity}: {solves} calls of a solver");
        }
    }
}

/// Times at which a part comes on, and goes off, s.
fn turns(run: &Run, part: usize) -> [Vec<f64>; 2] {
    let of =
        |high: bool| run.events().iter().filter(|e| e.power && e.index == part && e.high == high).map(|e| e.at as f64 * 1e-12).collect();
    [of(true), of(false)]
}

/// How long a part stays off at least, s, and how long it has to be on so that this does not grow.
const PAUSE: f64 = compare::PAUSE as f64 * 1e-12;
const LASTING: f64 = compare::LASTING as f64 * 1e-12;

/// A chip whose own current takes its supply away, on a net without a capacitor. It
/// goes on and off for ever, but pauses each time, longer and longer.
#[test]
fn a_chip_that_starves_itself() {
    let supply = |ohms: f64| {
        let mut b = Bench::new();
        b.supply("V", 3.3);
        b.source("weak", "V", 3.3, ohms);
        let u =
            b.chip("u", Some("VDD"), 2.5, 2.4, &[(pin("VDD", PinKind::PowerIn), Some("V")), (pin("VSS", PinKind::Ground), Some("GND"))]);
        (Device::of(&b), u)
    };
    // 1 kilohm and 2 mA, or 1 ohm and 2 A: it ends at 1.3 V.
    for (ohms, amps) in [(1e3, 2e-3), (1.0, 2.0)] {
        let (d, u) = supply(ohms);
        let mut s = Script::default();
        s.when_on(u, Change::Load(d.pin("u.VDD"), amps));
        for fidelity in BOTH {
            let run = d.run(&measured(&s, 5e-3), &[fidelity]);
            assert!(run.error().is_none(), "{:?}", run.error());
            let [ons, offs] = turns(&run, u);
            // 4 pF from 2.5 V to 2.4 V the first time, and from 3.3 V later.
            let tau = 4e-12 * ohms;
            let (first, later) = (tau * (1.2f64 / 1.1).ln(), tau * (2.0f64 / 1.1).ln());
            near("first", offs[0] - ons[0], first, 0.05 * first + 2e-12);
            // 10 us, 20 us and so on up to 640 us are 1.27 ms, and 1 ms from then on.
            assert_eq!(ons.len(), 11, "{fidelity}");
            for i in 1..offs.len() {
                near("pause", ons[i] - offs[i - 1], LASTING.min(PAUSE * f64::from(1 << (i - 1))), 1e-15);
                near("run", offs[i] - ons[i], later, 0.05 * later + 2e-12);
            }
        }
    }
}

/// Whatever the supply does while a part pauses has no effect, unless it is away again
/// when the pause ends. The first time there is none.
#[test]
fn a_part_pauses() {
    for bulk in [None, Some(100e-12)] {
        let mut b = Bench::new();
        b.supply("V", 3.3);
        b.source("host", "V", 0.0, 1.0);
        if let Some(farads) = bulk {
            b.capacitor("bulk", "V", "GND", farads);
        }
        b.resistor("up", "IN", "V", 1e3);
        let pins =
            [(pin("VDD", PinKind::PowerIn), Some("V")), (pin("VSS", PinKind::Ground), Some("GND")), (io("P", PinKind::Bidir), Some("IN"))];
        let u = b.chip("u", Some("VDD"), 2.5, 2.4, &pins);
        let d = Device::of(&b);
        let (volts, p) = (d.param("host.e.volts"), d.pin("u.P"));
        let mut s = Script::default();
        for (at, v) in [
            (1e-6, 3.3),
            // Back after 3 us, and once more away and back before the pause is over.
            (2.000e-3, 0.0),
            (2.003e-3, 3.3),
            (2.005e-3, 0.0),
            (2.006e-3, 3.3),
            // Away when it ends.
            (4.000e-3, 0.0),
            (4.004e-3, 3.3),
            (4.009e-3, 0.0),
            (4.013e-3, 3.3),
            // Between both levels when it ends: it has not gone.
            (6.000e-3, 0.0),
            (6.004e-3, 3.3),
            (6.008e-3, 2.45),
            // And never there before it ends.
            (8.000e-3, 0.0),
            (8.004e-3, 2.45),
            (8.015e-3, 3.3),
        ] {
            s.at(at, at_once(volts, v));
        }
        s.when_on(u, Change::Drive(p, Out::High));
        let text = measured(&s, 9e-3);
        for fidelity in BOTH {
            let run = d.run(&text, &[fidelity]);
            let [ons, offs] = turns(&run, u);
            let wanted = [1e-6, 2e-3 + PAUSE, 4.013e-3, 6e-3 + PAUSE, 8.015e-3];
            assert_eq!(ons.len(), wanted.len(), "{ons:?}");
            for (got, want) in ons.iter().zip(wanted) {
                near("on", *got, want, 1e-9);
            }
            assert_eq!(offs.len(), 4, "{offs:?}");
            for (i, off) in offs.iter().enumerate() {
                near("off", *off, 2e-3 * (i + 1) as f64, 1e-9);
            }
            near("the end of a pause", ons[1] - offs[0], PAUSE, 1e-15);
            // Its input reads high right after it came on, never while it is off.
            let highs = run.events().iter().filter(|e| !e.power && e.index == p && e.high).count();
            assert_eq!(highs, ons.len());
        }
        undisturbed("a part that pauses", &d, &text);
    }
}

/// A regulator that takes away what enables it does so every few picoseconds. It would
/// take for ever, so that is the end.
#[test]
fn parts_that_find_no_rest() {
    let mut b = Bench::new();
    b.supply("V", 3.3).supply("OUT", 1.8);
    b.source("strong", "V", 3.3, 1.0);
    b.element("reg", Ldo, &["V", "OUT", "GND", "V"], &[("volts", 1.8), ("dropout_ohms", 0.1), ("limit", 2.0), ("en_volts", 2.5)]);
    b.resistor("short", "OUT", "GND", 0.1);
    let d = Device::of(&b);
    for fidelity in BOTH {
        let run = d.run(&measured(&Script::default(), 1e-3), &[fidelity]);
        let e = run.error().expect("it goes on and off all the time");
        assert!(e.starts_with("the regulator reg goes on and off without end") && e.contains("V keeps crossing 2.25 V and 2.5 V"), "{e}");
    }
}

/// A run that cannot go on says why, in a sentence with names.
#[test]
fn failures_are_explained() {
    let mut b = two_chips();
    b.source("star", "HOT", 1e15, 1.0);
    b.capacitor("c", "HOT", "GND", 1e-9);
    let d = Device::of(&b);
    for fidelity in BOTH {
        let run = d.run(&measured(&Script::default(), 1e-3), &[fidelity]);
        let e = run.error().expect("no voltage is that high");
        assert!(e.contains("HOT") && e.contains("no solution"), "{e}");
    }

    let d = Device::of(&two_chips());
    let (vdd, vss, p1, param) = (d.pin("u1.VDD"), d.pin("u1.VSS"), d.pin("u1.P1"), d.param("host.e.volts"));
    let net = d.net("OUT");
    for (command, says) in [
        (format!("drive {vdd} h"), "u1.VDD is driven but has no output stage"),
        (format!("pull {vss} h"), "u1.VSS is pulled but is no digital pin"),
        (format!("load {p1} 0.1"), "u1.P1 cannot draw 0.1 A: it is no supply pin"),
        (format!("load {vdd} nan"), "u1.VDD cannot draw nan A: that is no number"),
        ("drive 99 h".into(), "the circuit has 12 pins, there is no number 99"),
        (format!("param {param} inf 0 0"), "element parameter"),
        ("param 99 1 0 0".into(), "element parameter 99"),
        (format!("inject {net} sine 1 1 0 50"), "nothing can be injected into OUT with these values"),
        (format!("inject {net} discharge 1000 0 330"), "nothing can be injected into OUT with these values"),
        ("inject 99 source 1 1".into(), "nothing can be injected into a net that is not there"),
        ("ambient nan 0".into(), "the ambient temperature is no number"),
        ("open 128 1".into(), "there is no window 128"),
    ] {
        let run = d.run(&format!("{} {command}\n{} end\n", ps(1e-3), ps(2e-3)), &["fast"]);
        assert!(run.error().is_some_and(|e| e.starts_with(says)), "{command}: {:?}", run.error());
    }
}

/// The forward voltage of a diode falls by 2 mV for each kelvin unless its `tc_v` says otherwise. One that stands for an ideal diode has not that
/// much: `is` grew by 10^126 at 100 C, and the run ended at "a million events" of a circuit in which nothing happened. Its name and what to
/// write come instead, and with `tc_v 0` it drops at 100 C what it does at 25 C.
#[test]
fn an_ideal_diode_in_the_heat_is_named() {
    let run = |tc: Option<f64>, celsius: f64, fidelity| {
        let mut b = Bench::new();
        b.source("cells", "P", 5.0, 0.071);
        let mut values = vec![("is", 1e-3), ("n", 0.02), ("rs", 1e-3)];
        values.extend(tc.map(|v| ("tc_v", v)));
        b.element("one_way", Diode, &["P", "OUT"], &values);
        b.resistor("load", "OUT", "GND", 1.0);
        let d = Device::of(&b);
        let mut s = Script::default();
        s.at(1e-6, Change::Ambient { celsius, until: 1e-6 });
        let run = d.run(&measured(&s, 1e-3), &[fidelity]);
        match run.error() {
            Some(e) => Err(e.to_string()),
            None => Ok(run.net(d.net("OUT")).last),
        }
    };
    for fidelity in BOTH {
        let e = run(None, 100.0, fidelity).expect_err("nothing is left of its forward voltage");
        assert!(e.starts_with("a diode in one_way leads in both directions at 100 C") && e.ends_with("`tc_v 0`"), "{e}");
        let [cold, warm] = [25.0, 100.0].map(|celsius| run(Some(0.0), celsius, fidelity).unwrap());
        // 4.67 A through 72 milliohms and n Vt ln(4.67 A / 1 mA) = 4.3 mV of the junction
        near("behind it", cold, (5.0 - 0.02 * 0.02569 * (4.66f64 / 1e-3).ln()) / 1.072, 1e-4);
        assert_eq!(cold, warm, "{fidelity}");
    }
}

// -------------------------------------------------------------------- text

/// Topology is code, values are not: the same text for designs that differ in their
/// values only, and the same every time.
#[test]
fn text_without_values() {
    let make = |scale: f64| {
        let mut b = two_chips();
        b.resistor("r", "OUT", "IN", 1e3 * scale);
        b.element(
            "c",
            Capacitor,
            &["IN", "GND"],
            &[("farads", 1e-9 * scale), ("esr", 0.1 * (scale - 1.0)), ("v_half", 5.0 * (scale - 1.0))],
        );
        b.element("d", Diode, &["IN", "V3V3"], &[("is", 1e-9 * scale), ("n", 1.0), ("rs", 0.5 * scale), ("bv", 30.0 * (scale - 1.0))]);
        b.element("u", Ldo, &["V3V3", "V1", "GND", "OUT"], &[("volts", 1.8 * scale), ("dropout_ohms", 0.4), ("limit", 0.1 * scale)]);
        b.element("sw", Switch, &["V1", "GND"], &[("ron", scale), ("closed", scale - 1.0)]);
        b
    };
    let text = |b: &Bench| nihilo_native::circuit::source(&b.design).unwrap();
    let (one, two) = (text(&make(1.0)), text(&make(2.0)));
    assert_eq!(one, two);
    assert_eq!(one, text(&make(1.0)));
    let mut other = make(1.0);
    other.resistor("more", "IN", "GND", 1e6);
    assert_ne!(one, text(&other));

    let sentinel = || Bench::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sentinel"));
    let mut again = sentinel();
    assert_eq!(text(&sentinel()), text(&again));
    for e in again.design.parts.iter_mut().flat_map(|p| &mut p.elements) {
        for v in e.params.values_mut() {
            *v *= 1.01;
        }
    }
    assert_eq!(text(&sentinel()), text(&again));
}

/// What an event costs depends on what it touches, not on the size of the device.
#[test]
fn quiet_nets_cost_nothing() {
    // The start of `exact` costs seconds with 300 nets.
    for (fidelity, sizes) in [("fast", [30, 300]), ("exact", [10, 80])] {
        let [small, large] = sizes.map(|nets| {
            let c = cases::bus_among(nets);
            let (d, script) = (Device::of(&c.bench), c.script);
            // Whatever has to charge first has done so by then.
            let [start, end] = [2e-3, 5e-3].map(|t| {
                let text = format!("{}{} end\n", script.text(), ps(t));
                d.run(&text, &[fidelity, "time"]).time()
            });
            [end.work - start.work, end.solves - start.solves, end.rounds - start.rounds]
        });
        for (what, (small, large)) in ["work", "solves", "rounds"].iter().zip(small.into_iter().zip(large)) {
            assert!(large <= 1.02 * small + 10.0, "{fidelity}: {what} {small} on the small board, {large} on the large one");
        }
        assert!(small[0] > 1000.0, "{fidelity}: {small:?}");
    }
}

/// Nets that rest at ground hear nothing from a supply that sags and recovers, and what is measured
/// about them is the same: how far they stay below it.
#[test]
fn nets_at_rest_sleep_while_a_supply_moves() {
    for fidelity in BOTH {
        let [small, large] = [2, 60].map(|nets| {
            let mut b = Bench::new();
            b.supply("VDD", 3.3);
            b.source("bench", "VDD", 3.3, 0.5);
            b.capacitor("bulk", "VDD", "GND", 1e-6);
            b.resistor("load", "VDD", "LOW", 100.0);
            b.outside("sw", Switch, &["LOW", "GND"], &[("ron", 0.1), ("closed", 0.0)]);
            let names: Vec<String> = (0..nets).map(|i| format!("Q{i}")).collect();
            let mut pins = vec![(pin("VDD", PinKind::PowerIn), Some("VDD")), (pin("VSS", PinKind::Ground), Some("GND"))];
            pins.extend(names.iter().map(|n| (io(n, PinKind::Input), Some(n.as_str()))));
            b.chip("u", Some("VDD"), 1.0, 0.9, &pins);
            for n in &names {
                b.resistor(&format!("down.{n}"), n, "GND", 10e3);
            }
            let d = Device::of(&b);
            let (switch, mut s) = (d.param("sw.e.closed"), Script::default());
            for i in 0..40 {
                s.at(1e-3 + f64::from(i) * 20e-6, at_once(switch, f64::from(i % 2 == 0)));
            }
            let work = |seconds: f64| d.run(&format!("{}{} end\n", s.text(), ps(seconds)), &[fidelity, "time"]).time().work;
            // Without the way up.
            let text = measured(&s, 2e-3);
            let (before, after) = text.split_at(text.find(&format!("{} ", ps(1e-3))).unwrap());
            let run = d.run(&format!("{before}{} reset\n{after}", ps(0.9e-3)), &[fidelity]);
            assert_eq!(edges(&run), []);
            // 100 ohm behind 0.5 ohm take 16.3 mV from the supply.
            near("above the supply", run.pin(d.pin("u.Q1")).over_supply, -3.3 * 100.1 / 100.6, 3e-3);
            work(2e-3) - work(0.9e-3)
        });
        assert!(large < 1.05 * small, "{fidelity}: work {small} with 2 nets, {large} with 60");
        assert!(small > 1000.0, "{fidelity}: {small}");
    }
}

/// While a diode against sparks blocks it is a capacitor, and costs no more than one.
#[test]
fn a_diode_that_blocks_is_a_capacitor() {
    let capacitor = |b: &mut Bench, path: &str, net: &str| {
        b.capacitor(path, "GND", net, 80e-12);
    };
    let boards = [cases::serial_link(cases::esd_diode), cases::serial_link(capacitor)].map(|c| (Device::of(&c.bench), c.script));
    for fidelity in BOTH {
        let [diode, capacitor] = [&boards[0], &boards[1]].map(|(d, script)| {
            let end = d.run(&format!("{}{1} stats\n{1} end\n", script.text(), ps(5e-3)), &[fidelity, "time"]);
            let nets = ["TX", "RX", "OUT", "IN"].map(|n| format!("{:?}", end.numbers("net", d.net(n))));
            (nets, end.time())
        });
        assert_eq!(diode.0, capacitor.0, "{fidelity}");
        assert!(diode.1.solves <= capacitor.1.solves + 20.0, "{fidelity}: {} and {} steps", diode.1.solves, capacitor.1.solves);
        assert!(diode.1.work <= 1.05 * capacitor.1.work, "{fidelity}: work {} and {}", diode.1.work, capacitor.1.work);
    }
}

/// Functions of nh_math.c against those of the C library, see math.c.
#[test]
fn own_functions() {
    let cc = Cc::shared(&std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("circuit")).unwrap();
    let files: Vec<(&str, &str)> =
        nihilo_native::circuit::FILES.iter().copied().chain([("math.c", include_str!("circuit/math.c"))]).collect();
    let dir = cc.directory(files).unwrap();
    let flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).collect();
    let units = ["nh_math.c", "math.c"].map(|f| (dir.join(f), flags.clone()));
    let objects = cc.objects(&units, Key::Path).unwrap_or_else(|d| panic!("{:#?}", d.0));
    let paths: Vec<_> = objects.into_iter().map(|o| o.path).collect();
    let program = cc.link(&paths, &["-lm"], "exe").unwrap();
    let out = std::process::Command::new(program).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
}

/// Time in which nothing happens costs nothing, for all that the board of the example
/// has on it.
#[test]
fn a_settled_circuit_is_free() {
    let mut c = cases::sentinel();
    // It stays plugged in.
    c.script.changes.retain(|(t, _)| *t < ps(4.1e-3));
    let d = Device::of(&c.bench);
    for fidelity in BOTH {
        let rounds = |seconds: f64| {
            let script = format!("{}{} end\n", c.script.text(), ps(seconds));
            d.run(&script, &[fidelity, "time"]).time().rounds
        };
        let (short, long) = (rounds(1.0), rounds(1000.0));
        assert!(long - short < 10.0, "{fidelity}: {short}, then {long}");
        // On its way up a supply is told to the others whenever it has moved by the band.
        let bands = (5.0 + 3.3) / if fidelity == "fast" { 1e-3 } else { 0.1e-3 };
        assert!(short < 1.5 * bands, "{fidelity}: {short} rounds");
    }
}

/// Lights of which each has its resistor on a common net that a transistor feeds. That net is
/// straight and the lights are bent, and yet they do not all meet in the solver.
#[test]
fn many_lights_on_one_switch() {
    let star = |lights: usize| {
        let mut b = Bench::new();
        b.supply("V5", 5.0);
        b.source("host", "V5", 5.0, 0.1);
        b.outside("on", Switch, &["V5", "COM"], &[("ron", 0.05), ("roff", 1e9), ("closed", 1.0)]);
        for i in 0..lights {
            b.resistor(&format!("r{i}"), "COM", &format!("A{i}"), 1000.0);
            b.element(&format!("d{i}"), Diode, &[&format!("A{i}"), "GND"], &[("is", 1e-18), ("n", 2.0), ("rs", 2.0), ("cj", 20e-12)]);
        }
        b
    };
    let size = |lights: usize| nihilo_native::circuit::source(&star(lights).design).unwrap().len();
    let (few, many) = (size(16), size(64));
    println!("{few} bytes for 16 lights, {many} for 64");
    assert!(many < 5 * few, "{few} bytes for 16 lights, {many} for 64");
    let (b, seconds) = (star(64), 1e-3);
    let d = Device::of(&b);
    for fidelity in BOTH {
        let run = d.run(&measured(&Script::default(), seconds), &[fidelity]);
        assert!(run.error().is_none(), "{:?}", run.error());
        let volts = run.net(d.net("A0")).last;
        near("every light takes the same", run.net(d.net("A63")).last, volts, 1e-3);
        // 64 of them through 0.15 ohm, and each by its own law.
        let amps = (5.0 - volts) / (1000.0 + 64.0 * 0.15);
        near("volts of a light", volts, 2.0 * 25.69e-3 * (amps / 1e-18).ln() + 2.0 * amps, 2e-3);
    }
}

/// A transistor pulls the gate of a load switch down through 100 ohms. While a drain moves its
/// gate stays where it is, a little up and a little down: that is no level that somebody left.
#[test]
fn a_plateau_is_no_level() {
    for (series, ohms, farads, load) in [
        (0.0, 100.0, 10e-6, 100.0),
        (100.0, 100.0, 1e-6, 20.0),
        (100.0, 100.0, 1e-6, 1000.0),
        (1000.0, 100.0, 10e-6, 100.0),
        (1000.0, 100.0, 100e-9, 1000.0),
        (0.0, 1e3, 10e-6, 50.0),
        (10e3, 10.0, 1e-6, 50.0),
    ] {
        let mut b = Bench::new();
        b.supply("V5", 5.0);
        b.source("host", "V5", 5.0, 0.2);
        b.capacitor("bulk", "V5", "GND", 22e-6);
        b.resistor("series", "PIN", "IN", series);
        b.element("q1", Nmos, &["D", "IN", "GND"], cases::AO3400A);
        b.element("q2", Pmos, &["OUT", "GATE", "V5"], cases::AO3401A);
        b.resistor("r", "D", "GATE", ohms);
        b.resistor("up", "GATE", "V5", 100e3);
        b.resistor("down", "IN", "GND", 100e3);
        b.capacitor("c", "OUT", "GND", farads);
        b.resistor("load", "OUT", "GND", load);
        let pins = [
            (pin("VDD", PinKind::PowerIn), Some("V5")),
            (pin("VSS", PinKind::Ground), Some("GND")),
            (io("P1", PinKind::Bidir), Some("PIN")),
            (io("P2", PinKind::Input), Some("IN")),
            (io("P3", PinKind::Input), Some("GATE")),
        ];
        b.chip("u1", Some("VDD"), 2.7, 2.5, &pins);
        let d = Device::of(&b);
        let mut s = Script::default();
        s.square(d.pin("u1.P1"), 5e-3, 85e-3, 50.0, 0.5);
        for fidelity in BOTH {
            let run = d.run(&measured(&s, 90e-3), &[fidelity]);
            for name in ["PIN", "IN", "GATE"] {
                let (n, what) = (run.net(d.net(name)), format!("{name} behind {series} and {ohms} ohm, {farads} F, {fidelity}"));
                assert_eq!((n.rises, n.falls), (4.0, 4.0), "{what}");
                // 100 k make a divider with what lies before a gate.
                assert!(n.highest_low < 0.06 && n.lowest_high > 4.5, "{what}: {n:?}");
            }
        }
    }
}

/// 5 V behind an ohm charge 1 uF, and later a load takes more, or less, than that did.
#[test]
fn when_most_is_drawn() {
    let mut b = Bench::new();
    b.supply("V5", 5.0);
    b.source("host", "V5", 0.0, 1.0);
    b.capacitor("c", "V5", "GND", 1e-6);
    b.outside("load", Load, &["V5", "GND"], &[("amps", 0.0)]);
    let d = Device::of(&b);
    for (amps, at) in [(0.1, 1e-3), (3.0, 3e-3)] {
        let mut s = Script::default();
        s.at(1e-3, at_once(d.param("host.e.volts"), 5.0));
        s.at(3e-3, at_once(d.param("load.e.amps"), amps)).at(4e-3, at_once(d.param("load.e.amps"), 0.0));
        for fidelity in BOTH {
            let [_, peak, _, when] = d.run(&measured(&s, 6e-3), &[fidelity]).supply();
            println!("{amps} A {fidelity}: {peak:.4} A at {when:e} s");
            assert!(when > at && when < at + if amps < 1.0 { 3e-6 } else { 20e-6 }, "{amps} A {fidelity}: {when:e} s");
        }
    }
}

/// A charger whose limits are set anew every 0.2 ms by a few milliamperes. The cell helps the device
/// over a milliohm and a diode that blocks: nothing flows there, though the cell moves by some
/// tenths of a millivolt. In a current both voltages are from the same moment.
#[test]
fn a_current_through_a_milliohm() {
    let mut b = Bench::new();
    b.supply("IN", 5.0).supply("OUT", 4.3).supply("BAT", 3.7).source("port", "IN", 5.0, 0.05);
    b.source("cell", "BAT", 3.7, 0.1);
    for (net, farads) in [("IN", 1e-6), ("OUT", 4.7e-6), ("BAT", 4.7e-6)] {
        b.capacitor(&format!("c{net}"), net, "GND", farads);
    }
    b.element("load", Load, &["OUT", "GND"], &[("amps", 0.9), ("volts_min", 0.5)]);
    let regulator = |volts, limit| [("volts", volts), ("dropout_ohms", 0.1), ("limit", limit), ("iq", 0.0), ("en_volts", 1.0)];
    b.element("front", Ldo, &["IN", "OUT", "GND", "IN"], &regulator(4.3, 1.32));
    let pass = b.element("pass", Ldo, &["OUT", "BAT", "GND", "OUT"], &regulator(4.2, 0.4));
    let passive = |name: &str, net| (pin(name, PinKind::Passive), Some(net));
    let link = b.assembly(
        "link",
        PartClass::Other,
        &[passive("A", "BAT"), passive("O", "OUT")],
        &[
            (Switch, &["A", "held"], &[("ron", 1e-3), ("roff", 1e9), ("closed", 1.0)]),
            (Diode, &["held", "O"], &[("is", 1e-7), ("n", 0.02), ("rs", 0.042)]),
        ],
    );
    let d = Device::of(&b);
    let number = |part, element: &str, name: &str| d.numbers.param(&d.design, part, element, name).unwrap();
    let (limit, link) = (number(pass, "e", "limit"), number(link, "e0", "ron"));
    let mut text = String::new();
    for i in 1..200 {
        let amps = 0.4 + (i * 7 % 5) as f64 * 1e-3;
        text += &format!("{0} param {limit} {amps} 0 0\n{0} amps {link}\n", ps(i as f64 * 0.2e-3));
        text += &format!("{0} amps {link}\n", ps((i as f64 + 0.01) * 0.2e-3));
    }
    for way in BOTH {
        let r = d.run(&format!("{text}{} end\n", ps(41e-3)), &[way]);
        assert_eq!(r.error(), None);
        for (t, amps) in r.answers("amps", link) {
            assert!(amps[0].abs() < 1e-3, "{way}: {} A at {t}", amps[0]);
        }
    }
}

/// Of what a load draws at a low voltage, half of `volts_min` and less take nothing.
#[test]
fn a_current_of_a_load_that_falls_asleep() {
    let mut b = Bench::new();
    b.supply("V1", 1.0).source("source", "V1", 1.0, 1e-3);
    let load = b.element("load", Load, &["V1", "GND"], &[("amps", 0.1), ("volts_min", 0.5)]);
    let d = Device::of(&b);
    let load = b.numbers().param(&b.design, load, "e", "amps").unwrap();
    for way in BOTH {
        for (volts, share) in [(1.0, 1.0), (0.4, 0.6), (0.3, 0.2), (0.2, 0.0)] {
            let source = d.param("source.e.volts");
            let r = d.run(&format!("0 param {source} {volts} 0 0\n{0} amps {load}\n{0} end\n", ps(1e-3)), &[way]);
            let amps = r.answers("amps", load)[0].1[0];
            assert!((amps - 0.1 * share).abs() < 1e-4, "{way}: {amps} A at {volts} V");
        }
    }
}

/// A model whose clock ran ahead tells the circuit of a moment that the next one does not know of
/// yet. Backwards the supplies would find charges that never flowed.
#[test]
fn nobody_goes_back() {
    let mut b = Bench::new();
    b.supply("V", 3.3).source("s", "V", 3.3, 0.1);
    b.element("c", Capacitor, &["V", "GND"], &[("farads", 1e-5)]);
    b.outside("load", Load, &["V", "GND"], &[("amps", 0.01)]);
    let d = Device::of(&b);
    let amps = d.param("load.e.amps");
    for fidelity in BOTH {
        let ask = |back: u64| {
            let from = 1_000_000_000u64;
            let text =
                format!("{from} ahead 4000000000 {amps} 0.02\n{} volts {}\n6000000000 end\n", from + 4_000_000_000 - back, d.net("V"));
            d.try_run(&text, &[fidelity]).unwrap().error().map(str::to_string)
        };
        assert_eq!(ask(0), None);
        let said = ask(1_000_000).expect("it went back");
        assert!(said.contains("go back from 0.005 s to 0.004999 s"), "{said}");
    }
}

/// Where there is no solution, the message says whose current does not settle. 720 kV over some
/// micro-ohms are more than Newton's method gets hold of.
#[test]
fn whose_current_does_not_settle() {
    let mut b = Bench::new();
    b.supply("V", 3.3);
    b.element("s", Supply, &["V", "GND"], &[("volts", 720e3), ("ohms", 330.0)]);
    b.element("amp", Opamp, &["IN", "FB", "OUT", "V", "GND"], &[("gbw", 4e3), ("gain", 5.9), ("ohms", 1.2e-5)]);
    let ldo = [("volts", 24.0), ("dropout_ohms", 3.9e-4), ("limit", 0.67), ("out_ohms", 7.7e-4), ("short", 820e3)];
    b.element("ldo", Ldo, &["V", "OUT", "GND", "V"], &ldo);
    let d = Device::of(&b);
    let run = d.try_run("1000000 end\n", &["fast"]).unwrap();
    let said = run.error().expect("it has a solution");
    assert!(said.contains("the current of amp does not settle"), "{said}");
}

/// A load switch that lets no more than its limit through, into what it feeds: a big capacitor, a
/// load, then a short, and back again when the short is over. Against the formula: the capacitor
/// charges with the limit less the load, on a straight line.
#[test]
fn a_switch_with_a_limit_charges_on_a_line() {
    let (volts, limit, load, farads, ohms) = (5.0, 0.5, 10.0, 100e-6, 0.085);
    let mut b = Bench::new();
    b.supply("V5", volts).supply("OUT", volts).source("s", "V5", volts, 0.01);
    b.element("u", Switch, &["V5", "OUT"], &[("ron", ohms), ("roff", 1e9), ("limit", limit)]);
    b.element("c", Capacitor, &["OUT", "GND"], &[("farads", farads), ("esr", 0.01)]);
    b.resistor("r", "OUT", "GND", load);
    let d = Device::of(&b);
    let (on, out, begins) = (d.param("u.e.closed"), d.net("OUT"), 1e-3);
    for fidelity in BOTH {
        let mut s = Script::default();
        s.at(begins, at_once(on, 1.0));
        let asked = [0.2e-3, 0.5e-3, 1e-3, 1.5e-3, 5e-3];
        let mut text = s.text();
        for t in asked {
            text += &format!("{} volts {out}\n", ps(begins + t));
        }
        text += &format!("{} stats\n{0} end\n", ps(begins + 5e-3));
        let run = d.try_run(&text, &[fidelity]).unwrap();
        assert!(run.error().is_none(), "{:?}", run.error());
        // Up to the resistance of the switch the current is the limit.
        let end = volts * load / (load + ohms + 0.01);
        for ((_, v), t) in run.volts().iter().zip(asked) {
            let filling = limit * load * (1.0 - (-t / (load * farads)).exp());
            let want = if filling < volts - limit * (ohms + 0.01) { filling } else { end };
            near(&format!("{fidelity}, {t} s"), v[0], want, 0.01);
        }
    }
}

/// A gate that lost its driver keeps its charge: what a datasheet says of its leakage is the most,
/// and a hundredth is usual. With nothing but the 1 Tohm to ground its voltage falls as that of any
/// capacitor. A cell of a chip on the same net leaks as before.
#[test]
fn a_gate_without_a_driver_keeps_its_charge() {
    let (volts, farads, leaks) = (5.0, 0.9e-9, 1e-7);
    for cell in [false, true] {
        let mut b = Bench::new();
        b.supply("V", volts).source("s", "V", volts, 0.1);
        b.element("sw", Switch, &["V", "G"], &[("ron", 1.0), ("roff", 1e15), ("closed", 1.0)]);
        b.resistor("r", "V", "D", 1e3);
        let gate = PinDef { leakage_amps: Some(leaks), farads: Some(0.0), ..pin("G", PinKind::Input) };
        let pins = [(gate, Some("G")), (pin("D", PinKind::Passive), Some("D")), (pin("S", PinKind::Passive), Some("GND"))];
        let model = [("vto", 1.0), ("kp", 1.0), ("rds", 0.01), ("cgs", farads), ("cgd", 0.0)];
        b.assembly("q", PartClass::Transistor, &pins, &[(Nmos, &["D", "G", "S"], &model)]);
        if cell {
            let input = PinDef { leakage_amps: Some(leaks), farads: Some(0.0), ..io("IN", PinKind::Input) };
            let supply = [(pin("VDD", PinKind::PowerIn), Some("V")), (pin("VSS", PinKind::Ground), Some("GND"))];
            b.chip("u", Some("VDD"), 2.0, 1.5, &supply.into_iter().chain([(input, Some("G"))]).collect::<Vec<_>>());
        }
        let d = Device::of(&b);
        let g = d.net("G");
        for fidelity in BOTH {
            let mut s = Script::default();
            s.at(1e-3, at_once(d.param("sw.e.closed"), 0.0));
            let text = s.text() + &format!("{} volts {g}\n{0} end\n", ps(1e-3 + 20e-3));
            let run = d.try_run(&text, &[fidelity]).unwrap();
            let siemens = 1e-12 + if cell { leaks / volts } else { 0.0 };
            let want = volts * f64::exp(-20e-3 * siemens / farads);
            near(&format!("{fidelity}, cell {cell}"), run.volts()[0].1[0], want, 0.02);
        }
    }
}

/// A plug goes in under voltage: a short cable and a ceramic capacitor swing with hundreds of volts in a microsecond,
/// and whoever hangs on that supply was told of every tenth of a millivolt of it.
#[test]
fn a_supply_that_swings_is_not_told_step_by_step() {
    let (henries, farads) = (20e-9, 1e-6);
    let mut b = Bench::new();
    b.supply("VS", 24.0).supply("VIN", 24.0).source("s", "VS", 24.0, 1e-3);
    b.outside("sw", Switch, &["VS", "A"], &[("ron", 1e-3), ("closed", 0.0)]);
    b.element("wire", Inductor, &["A", "VIN"], &[("henries", henries), ("dcr", 1e-3)]);
    b.capacitor("c", "VIN", "GND", farads);
    b.resistor("up", "VIN", "MID", 1e3);
    b.resistor("down", "MID", "GND", 1e3);
    let d = Device::of(&b);
    let mut s = Script::default();
    s.at(1e-3, at_once(d.param("sw.e.closed"), 1.0));
    let (mid, vin) = (d.net("MID"), d.net("VIN"));
    // At the top of the third swing, and long after.
    let turn = std::f64::consts::TAU * f64::sqrt(henries * farads);
    let text = s.text() + &format!("{} volts {mid} {vin}\n{1} volts {mid} {vin}\n{1} end\n", ps(1e-3 + 2.5 * turn), ps(2e-3));
    for fidelity in ["fast", "exact"] {
        let run = d.run(&text, &[fidelity, "time"]);
        let work = run.time().rounds;
        assert!(work < 1e6, "{fidelity}: {work}");
        for (_, v) in run.volts() {
            near(fidelity, v[0], v[1] / 2.0, 20e-3);
        }
    }
}

/// Pins that tell microvolts apart beside a shunt between two supplies cost nothing worth mentioning: all
/// supplies were solved as finely for them, and a board with an arm took ten times as long.
#[test]
fn a_shunt_does_not_slow_the_supplies_down() {
    let solves = |fine: Option<f64>| {
        let mut b = Bench::new();
        b.supply("VIN", 12.0).supply("OUT", 12.0).source("s", "VIN", 12.0, 0.05);
        b.capacitor("c1", "VIN", "GND", 100e-6);
        b.capacitor("c2", "OUT", "GND", 470e-6);
        // Between two supplies, with a switch on one side and a diode to the other, SW and what hangs on
        // it are solved with them. N is not.
        b.element("d", Diode, &["OUT", "SW"], &[("is", 1e-9), ("n", 1.0), ("rs", 0.01)]);
        b.element("sw", Switch, &["VIN", "SW"], &[("ron", 3e-3), ("closed", 1.0)]);
        b.resistor("shunt", "SW", "OUT", 2e-3);
        b.resistor("rp", "SW", "P", 22.0);
        b.resistor("rn", "OUT", "N", 22.0);
        let eye = |name: &str| PinDef { resolution: fine, ..pin(name, PinKind::Analog) };
        b.chip("u", None, 0.0, 0.0, &[(eye("INP"), Some("P")), (eye("INN"), Some("N"))]);
        b.outside("load", Load, &["OUT", "GND"], &[("amps", 0.5)]);
        let d = Device::of(&b);
        let mut s = Script::default();
        // 1 Mbit/s of something that takes 30 mA for a one.
        for i in 0..2000 {
            s.at(1e-3 + f64::from(i) * 1e-6, at_once(d.param("load.e.amps"), 0.5 + 0.03 * f64::from(i * 7 % 3 % 2)));
        }
        let text = s.text() + &format!("{} end\n", ps(4e-3));
        let run = d.run(&text, &["fast", "time"]);
        run.time().solves + run.time().events
    };
    let (usual, fine) = (solves(None), solves(Some(2.5e-6)));
    println!("{usual} without, {fine} with `resolution`");
    assert!(fine < 1.3 * usual, "{fine} instead of {usual}");
}

/// Volts of an arc that began so many seconds ago and has `most` when its contact stands open: 12 V at first, a millisecond.
fn arc_volts(seconds: f64, most: f64) -> f64 {
    12.0 + (most - 12.0) * (seconds / 1e-3).min(1.0)
}

/// 1 V and 0.1 Ohm drive a current through a coil with its iron and a contact.
fn coil_and_contact(volts: f64, ohms: f64, henries: f64, arc: f64) -> Device {
    let mut b = Bench::new();
    b.supply("V", volts).source("s", "V", volts, 1e-3);
    b.capacitor("c", "V", "GND", 1000e-6);
    b.resistor("r", "V", "A", ohms);
    b.element("coil", Inductor, &["A", "N"], &[("henries", henries)]);
    b.resistor("iron", "A", "N", 150.0);
    b.capacitor("stray", "N", "GND", 100e-12);
    b.element("contact", Switch, &["N", "GND"], &[("ron", 0.01), ("roff", 1e8), ("closed", 1.0), ("arc", arc)]);
    Device::of(&b)
}

/// A contact opens with 9 A of a motor's coil. The current goes on through an arc and falls as the volts of that take it
/// down, by hand in steps of a nanosecond; what is left at 0.4 A the iron takes, and nobody sees a thousand volts.
#[test]
fn a_contact_that_opens_draws_an_arc() {
    let (henries, most, open) = (100e-6, 30.0, 5e-3);
    let d = coil_and_contact(1.0, 0.1, henries, most);
    let coil = d.net("N");
    let (mut amps, mut joules, mut t) = (1.0 / 0.111, 0.0, 0.0);
    while amps + (arc_volts(t, most) - 1.0) / 150.0 > 0.4 {
        let volts = arc_volts(t, most);
        joules += volts * (amps - (volts - 1.0) / 150.0) * 1e-9;
        amps += (1.0 - 0.1 * amps - volts) / henries * 1e-9;
        t += 1e-9;
    }
    println!("by hand {:.2} us, {:.3} mJ", t * 1e6, joules * 1e3);
    let mut s = Script::default();
    s.at(open, at_once(d.param("contact.e.closed"), 0.0));
    let looks = |from: f64| format!("{} volts {coil}\n", ps(open + from));
    let text = format!(
        "{} reset\n{}{}{}{}{e} stats\n{e} end\n",
        ps(open - 1e-6),
        s.text(),
        looks(0.3 * t),
        looks(0.9 * t),
        looks(1.4 * t),
        e = ps(open + 1e-3)
    );
    let text = {
        let mut lines: Vec<&str> = text.lines().collect();
        lines.sort_by_key(|l| l.split(' ').next().unwrap().parse::<u64>().unwrap());
        lines.join("\n") + "\n"
    };
    for fidelity in ["fast", "exact"] {
        let run = d.run(&text, &[fidelity]);
        assert_eq!(run.error(), None);
        let (volts, net, contact) = (run.volts(), run.net(coil), run.part(d.part("contact")));
        println!("{fidelity}: {volts:?}, {} V at most, {:.3} mJ", net.max, contact.joules * 1e3);
        near(fidelity, volts[0].1[0], arc_volts(0.3 * t, most), 0.6);
        near(fidelity, volts[1].1[0], arc_volts(0.9 * t, most), 0.3);
        assert!(volts[2].1[0] < 5.0, "out: {volts:?}");
        close(fidelity, contact.joules, joules, 0.03);
        assert!(net.max < arc_volts(t, most) + 0.4 * 150.0, "{} V", net.max);
    }
}

/// With 24 V behind it an arc of 30 V goes out when it is long enough to leave 0.4 A, one of 16 V stays for ever. What is
/// less than 0.4 A from the beginning ends at once.
#[test]
fn an_arc_stays_where_the_supply_is_stronger() {
    let open = 1e-3;
    let run = |ohms: f64, arc: f64| {
        let d = coil_and_contact(24.0, ohms, 1e-6, arc);
        let mut s = Script::default();
        s.at(open, at_once(d.param("contact.e.closed"), 0.0));
        // 24 V - 0.4 A x 12 ohm = 19.2 V are there after 0.4 ms.
        let looks: String = [0.38e-3, 0.42e-3, 5e-3].iter().map(|t| format!("{} volts {}\n", ps(open + t), d.net("N"))).collect();
        let run = d.run(&(s.text() + &looks + &format!("{} end\n", ps(open + 6e-3))), &["fast"]);
        assert_eq!(run.error(), None);
        run.volts().iter().map(|v| v.1[0]).collect::<Vec<_>>()
    };
    let (ends, stays, little) = (run(12.0, 30.0), run(12.0, 16.0), run(100.0, 30.0));
    println!("{ends:?} {stays:?} {little:?}");
    near("before it goes out", ends[0], arc_volts(0.38e-3, 30.0), 0.2);
    near("after", ends[1], 24.0, 0.05);
    // 16 V and 50 mohm of its own.
    near("it burns on", stays[2], 16.0 + 8.0 / 12.05 * 0.05, 0.05);
    near("none", little[0], 24.0, 0.05);
}
