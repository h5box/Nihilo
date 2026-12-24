//! Bridges, motors and what goes with them, against ngspice and against formulas.

#[path = "circuit/bench.rs"]
#[allow(dead_code)]
mod bench;
#[path = "circuit/device.rs"]
#[allow(dead_code)]
mod device;
#[path = "circuit/script.rs"]
#[allow(dead_code)]
mod script;
#[path = "circuit/switching.rs"]
mod switching;

use bench::*;
use device::*;
use nihilo_ir::ElementKind::*;
use script::*;
use std::f64::consts::PI;
use switching::{Deck, Leg};

const BOTH: [&str; 2] = ["fast", "exact"];

/// What has a name and no equations is refused, with the name of the part.
#[test]
fn what_is_not_known_yet_is_refused() {
    let mut b = Bench::new();
    b.supply("V24", 24.0).source("source", "V24", 24.0, 0.1);
    b.element("amp", Opamp, &["A", "GND", "OUT", "V24", "GND"], &[("gbw", 1e6)]);
    let said = nihilo_native::circuit::source(&b.design).unwrap_err();
    assert_eq!(said.0.iter().map(|d| (d.code.as_str(), d.subject[0].as_str())).collect::<Vec<_>>(), [("S014", "amp")]);
}

#[track_caller]
fn close(what: &str, got: f64, want: f64, share: f64) {
    let off = (got - want).abs();
    assert!(off <= share * want.abs(), "{what}: {got:.6e} instead of {want:.6e}, off by {:.3} %", 100.0 * off / want.abs());
}

/// A script with these questions at its end.
fn asking(script: &Script, from: f64, to: f64, questions: &[String]) -> String {
    let mut text = script.text();
    text += &format!("{} reset\n{} stats\n", ps(from), ps(to));
    for q in questions {
        text += &format!("{} {q}\n", ps(to));
    }
    text + &format!("{} end\n", ps(to) + 1)
}

/// 12 V to about 3.5 V. `amps` are drawn from the output or, below 0, pushed into it.
fn buck(leg: &Leg, amps: f64) -> Bench {
    let mut b = Bench::new();
    b.supply("V12", 12.0).supply("OUT", 3.5).source("source", "V12", 12.0, 0.01);
    b.capacitor("cin", "V12", "GND", 100e-6);
    let params = [
        ("duty", leg.duty[0]),
        ("hertz", leg.hertz),
        ("ron_high", leg.ohms[0]),
        ("ron_low", leg.ohms[1]),
        ("vf", leg.vf),
        ("dead", leg.dead),
    ];
    b.element("leg", Bridge, &["V12", "SW", "GND"], &params);
    b.element("coil", Inductor, &["SW", "OUT"], &[("henries", 4.7e-6), ("dcr", 0.015)]);
    b.element("cout", Capacitor, &["OUT", "GND"], &[("farads", 22e-6), ("esr", 0.003)]);
    b.resistor("load", "OUT", "GND", 10.0);
    // A source far above drives the same current whatever the output does.
    b.outside("push", Supply, &["OUT", "GND"], &[("volts", -1000.0 * amps), ("ohms", 1000.0)]);
    b
}

/// Mean current in the coil, heat in the bridge and volts at the output, while it delivers much,
/// takes much back, and while its current is less than half the ripple.
#[test]
fn a_converter_against_switches() {
    for (name, amps, dead) in [("gives", 4.0, 20e-9), ("waits", 4.0, 80e-9), ("takes", -4.0, 80e-9), ("idles", 0.0, 80e-9)] {
        let leg = Leg { name: "x", high: "vin", mid: "sw", duty: &[0.3], hertz: 500e3, ohms: [0.03, 0.02], vf: 0.8, dead };
        let (from, to) = (1.2e-3, 1.4e-3);
        let mut deck = Deck::new();
        deck.line("Vs s 0 12\nRs s vin 0.01\nCin vin 0 100u IC=12").leg(&leg, to);
        deck.line("L sw x 4.7u IC=0\nRl x out 0.015\nCo out y 22u IC=3.5\nRc y 0 0.003\nRo out 0 10");
        deck.line(&format!("Io out 0 {:e}", amps));
        deck.mean("i(Vmx)", from, to).mean(&Deck::heat(&leg), from, to).mean("v(out)", from, to);
        let judge = deck.run(name, 20e-9, to);
        let d = Device::of(&buck(&leg, amps));
        let (coil, part, out) = (d.part("coil"), d.part("leg"), d.net("OUT"));
        for way in BOTH {
            let r = d.run(&asking(&Script::default(), from, to, &[]), &[way]);
            assert_eq!(r.error(), None);
            let got = [r.part(coil).coulombs, r.part(part).joules, r.net(out).volt_seconds].map(|x| x / (to - from));
            let Some(want) = &judge else { continue };
            close(&format!("{name} {way} volts"), got[2], want[2], 0.005);
            if amps != 0.0 {
                close(&format!("{name} {way} amperes"), got[0], want[0].abs(), 0.02);
                close(&format!("{name} {way} heat"), got[1], want[1], 0.05);
            }
        }
    }
}

const POLES: f64 = 14.0;
const KT: f64 = 0.05;
const PHASE: [(&str, f64); 4] = [("ohms", 0.1), ("henries", 50e-6), ("kt", KT), ("poles", POLES)];

/// The formula for a motor whose magnets induce sines: phases from their direct and quadrature
/// parts (Park), the magnets along phase u at angle 0.
fn phases(d: f64, q: f64, angle: f64) -> [f64; 3] {
    [0.0, 1.0, 2.0].map(|n| {
        let x = angle * POLES / 2.0 - n * 2.0 * PI / 3.0;
        d * x.cos() - q * x.sin()
    })
}

/// Currents along the magnets turn nothing; those across them do with `kt`, at every angle.
#[test]
fn torque_of_a_standing_motor() {
    let mut b = Bench::new();
    b.supply("V5", 5.0).source("source", "V5", 5.0, 0.1);
    for net in ["U", "V", "W"] {
        b.outside(&format!("push{net}"), Supply, &[net, "GND"], &[("volts", 0.0), ("ohms", 0.01)]);
    }
    b.element("motor", Pmsm, &["U", "V", "W"], &PHASE);
    let d = Device::of(&b);
    let motor = d.param("motor.e.kt");
    for way in BOTH {
        for (id, iq, angle) in [(0.0, 3.0, 0.0), (2.0, 0.0, 0.3), (-1.0, 2.0, 1.1), (1.5, -4.0, 25.7)] {
            let mut script = Script::default();
            for (net, amps) in ["U", "V", "W"].iter().zip(phases(id, iq, angle)) {
                let volts = d.param(&format!("push{net}.e.volts"));
                script.at(0.0, Change::Param { param: volts, value: amps * 0.11, until: 0.0, tuned: false });
            }
            script.at(0.0, Change::Turn { param: motor, angle, speed: 0.0 });
            let r = d.run(&asking(&script, 0.02, 0.03, &[format!("torque {motor}")]), &[way]);
            assert_eq!(r.error(), None);
            let torque = r.answers("torque", motor)[0].1[0];
            assert!((torque - KT * iq).abs() < 1e-4 * KT * 5.0, "{way}: {torque} N m from {id} A and {iq} A at {angle} rad");
        }
    }
}

/// What it induces when somebody else turns it: `kt / 1.5` for each phase to the star.
#[test]
fn a_motor_as_a_generator() {
    let mut b = Bench::new();
    b.supply("V5", 5.0).source("source", "V5", 5.0, 0.1);
    b.element("motor", Pmsm, &["U", "V", "GND"], &PHASE);
    b.resistor("load", "U", "V", 1e6);
    let d = Device::of(&b);
    let (motor, u, v) = (d.param("motor.e.kt"), d.net("U"), d.net("V"));
    let (angle, speed) = (0.2, 80.0);
    let mut script = Script::default();
    script.at(0.0, Change::Turn { param: motor, angle, speed });
    let mut text = script.text();
    let times: Vec<f64> = (1..60).map(|n| n as f64 * 0.37e-3).collect();
    for t in &times {
        text += &format!("{} volts {u} {v}\n", ps(*t));
    }
    for way in BOTH {
        let r = d.run(&(text.clone() + "30000000000 end\n"), &[way]);
        assert_eq!(r.error(), None);
        for (t, (_, volts)) in times.iter().zip(r.volts()) {
            let want = phases(0.0, KT / 1.5 * speed, angle + speed * t);
            for (got, want) in [(volts[0], want[0] - want[2]), (volts[1], want[1] - want[2])] {
                assert!((got - want).abs() < 0.01, "{way}: {got} V instead of {want} V at {t} s");
            }
        }
    }
}

/// (V - kt w) / R once the current has risen, L / R before that, and kt i on the shaft.
#[test]
fn a_motor_with_brushes() {
    let (volts, ohms, henries, kt, speed) = (6.0, 2.0, 1e-3, 0.02, 150.0);
    let mut b = Bench::new();
    b.supply("V6", volts).source("source", "V6", volts, 1e-3);
    b.element("motor", Dcmotor, &["V6", "GND"], &[("ohms", ohms), ("henries", henries), ("kt", kt)]);
    let d = Device::of(&b);
    let motor = d.param("motor.e.kt");
    let mut script = Script::default();
    // It is told while it stands still and full current flows.
    script.at(0.01, Change::Turn { param: motor, angle: 0.0, speed });
    let mut text = script.text();
    let times = [0.2e-3, 0.5e-3, 1e-3, 9e-3, 10.3e-3, 10.8e-3, 20e-3];
    for t in times {
        text += &format!("{} torque {motor}\n", ps(t));
    }
    let (still, turning) = (volts / (ohms + 1e-3), (volts - kt * speed) / (ohms + 1e-3));
    for way in BOTH {
        let r = d.run(&(text.clone() + "20000000001 end\n"), &[way]);
        assert_eq!(r.error(), None);
        for (t, (_, torque)) in times.iter().zip(r.answers("torque", motor)) {
            let fades = |from: f64| (-(t - from) * ohms / henries).exp();
            let amps = if *t < 0.01 { still * (1.0 - fades(0.0)) } else { turning + (still - turning) * fades(0.01) };
            assert!((torque[0] - kt * amps).abs() < 0.01 * kt * still, "{way}: {} N m instead of {} at {t} s", torque[0], kt * amps);
        }
    }
}

/// Three bridges drive a motor that turns: the mean of its torque, and the heat in the bridges
/// and in its copper.
#[test]
fn three_bridges_and_a_motor() {
    let (hertz, supply, angle, speed) = (20e3, 24.0, 0.1, 2.0 * PI * 125.0 / 7.0);
    let (from, to, periods) = (4e-3, 12e-3, 240);
    // New shares for each period, for its middle, a little ahead of what is induced.
    let duty = |n: usize| phases(0.4, 4.4, angle + speed * (n as f64 + 0.5) / hertz).map(|v| 0.5 + v / supply);
    let mut b = Bench::new();
    b.supply("V24", supply).source("source", "V24", supply, 0.01);
    b.capacitor("bulk", "V24", "GND", 470e-6);
    let mut script = Script::default();
    let mut deck = Deck::new();
    deck.line("Vs s 0 24\nRs s vin 0.01\nCin vin 0 470u IC=24");
    let courses: Vec<Vec<f64>> = (0..3).map(|phase| (0..periods).map(|n| duty(n)[phase]).collect()).collect();
    let mids = ["pa", "pb", "pc"];
    let leg = |n: usize| Leg {
        name: ["a", "b", "c"][n],
        high: "vin",
        mid: mids[n],
        duty: &courses[n],
        hertz,
        ohms: [0.02, 0.015],
        vf: 0.8,
        dead: 400e-9,
    };
    let mut heat = Vec::new();
    for n in 0..3 {
        let l = leg(n);
        deck.leg(&l, to);
        heat.push(Deck::heat(&l));
        let params =
            [("duty", l.duty[0]), ("hertz", hertz), ("ron_high", l.ohms[0]), ("ron_low", l.ohms[1]), ("vf", l.vf), ("dead", l.dead)];
        b.element(&format!("leg{n}"), Bridge, &["V24", ["U", "V", "W"][n], "GND"], &params);
    }
    b.element("motor", Pmsm, &["U", "V", "W"], &PHASE);
    deck.motor(mids, PHASE.map(|p| p.1), angle, speed);
    deck.mean(&Deck::torque(KT, POLES, angle, speed), from, to).mean(&heat.join("+"), from, to);
    deck.mean("0.1*(i(Va0)*i(Va0)+i(Va1)*i(Va1)+i(Va2)*i(Va2))", from, to).mean("i(Vha)+i(Vhb)+i(Vhc)", from, to);
    let judge = deck.run("drive", 100e-9, to);

    let d = Device::of(&b);
    let motor = d.param("motor.e.kt");
    script.at(0.0, Change::Turn { param: motor, angle, speed });
    for n in 1..periods {
        for (phase, value) in duty(n).into_iter().enumerate() {
            let param = d.param(&format!("leg{phase}.e.duty"));
            script.at(n as f64 / hertz, Change::Param { param, value, until: 0.0, tuned: false });
        }
    }
    let mut text = asking(&script, from, to, &[]);
    for n in 80..240 {
        text += &format!("{} torque {motor}\n", ps((n as f64 + 0.5) / hertz));
    }
    for way in BOTH {
        let r = d.run(&text, &[way]);
        assert_eq!(r.error(), None);
        let torques = r.answers("torque", motor);
        let torque = torques.iter().map(|(_, v)| v[0]).sum::<f64>() / torques.len() as f64;
        let seconds = to - from;
        let legs = (0..3).map(|n| r.part(d.part(&format!("leg{n}"))).joules).sum::<f64>() / seconds;
        let copper = r.part(d.part("motor")).joules / seconds;
        let drawn = r.part(d.part("source")).coulombs / seconds;
        let Some(want) = &judge else { continue };
        close(&format!("{way} torque"), torque, want[0], 0.02);
        close(&format!("{way} heat of the bridges"), legs, want[1], 0.05);
        close(&format!("{way} heat of the copper"), copper, want[2], 0.05);
        close(&format!("{way} supply"), drawn, want[3], 0.02);
    }
}

/// Two bridges and a motor with brushes, forwards and backwards: (V (d1 - d2) - kt w) / R less what
/// the switches take, which carry the current all the time without dead time. Off, the motor feeds
/// nothing as long as it induces less than the supply.
#[test]
fn a_motor_between_two_bridges() {
    let (ohms, kt, speed) = (1.0, 0.03, 100.0);
    let mut b = Bench::new();
    b.supply("V12", 12.0).source("source", "V12", 12.0, 1e-3);
    b.capacitor("bulk", "V12", "GND", 100e-6);
    for (n, mid) in ["A", "B"].iter().enumerate() {
        let params = [("duty", 0.5), ("hertz", 50e3), ("ron_high", 0.05), ("ron_low", 0.05)];
        b.element(&format!("leg{n}"), Bridge, &["V12", mid, "GND"], &params);
    }
    b.element("motor", Dcmotor, &["A", "B"], &[("ohms", ohms), ("henries", 200e-6), ("kt", kt)]);
    let d = Device::of(&b);
    let motor = d.param("motor.e.kt");
    let mut script = Script::default();
    let mut set = |t: f64, path: &str, value: f64| {
        script.at(t, Change::Param { param: d.param(path), value, until: 0.0, tuned: false });
    };
    // In the middle of a period, as a program does it.
    set(5.003e-3, "leg0.e.duty", 0.8);
    set(5.003e-3, "leg1.e.duty", 0.2);
    set(15.007e-3, "leg0.e.duty", 0.3);
    set(15.007e-3, "leg1.e.duty", 0.9);
    set(25e-3, "leg0.e.on", 0.0);
    set(25e-3, "leg1.e.on", 0.0);
    script.at(0.0, Change::Turn { param: motor, angle: 0.0, speed });
    let mut text = script.text();
    let wants = [(4.99e-3, 0.0), (14.99e-3, 0.6), (24.99e-3, -0.6)];
    for (t, _) in wants {
        text += &format!("{} torque {motor}\n", ps(t));
    }
    text += &format!("{} torque {motor}\n{} stats\n{} end\n", ps(29e-3), ps(30e-3), ps(30e-3) + 1);
    for way in BOTH {
        let r = d.run(&text, &[way]);
        assert_eq!(r.error(), None);
        let got = r.answers("torque", motor);
        for ((_, torque), (t, share)) in got.iter().zip(wants) {
            let amps = (12.0 * share - kt * speed) / (ohms + 0.1);
            assert!((torque[0] - kt * amps).abs() < 0.01 * kt * 5.0, "{way}: {} N m instead of {} at {t} s", torque[0], kt * amps);
        }
        assert!(got[3].1[0].abs() < 1e-6, "{way}: {} N m from bridges that are off", got[3].1[0]);
        // Whoever asks in between, stops at any moment or copies the state changes nothing.
        let other = d.run(&text, &[way, "slice=5", "move=7", "ask=3"]);
        assert_eq!(other.lines, r.lines, "{way}");
    }
}
