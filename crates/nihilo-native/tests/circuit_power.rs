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
use nihilo_ir::PinKind;
use script::*;
use std::f64::consts::PI;
use switching::{Deck, Leg};

const BOTH: [&str; 2] = ["fast", "exact"];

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

/// The controller of a converter thinks anew every few periods. What stands for the mean of the periods goes to where
/// the new share puts it and does not follow an edge that is not there, picosecond by picosecond.
#[test]
fn a_share_that_changes_all_the_time() {
    let leg = Leg { name: "x", high: "vin", mid: "sw", duty: &[0.3], hertz: 500e3, ohms: [0.03, 0.02], vf: 0.8, dead: 20e-9 };
    let mut b = buck(&leg, 1.0);
    // The capacitor for its upper gate, and what the gate takes.
    b.element("boot", Capacitor, &["BOOT", "SW"], &[("farads", 100e-9), ("esr", 0.01)]);
    b.resistor("gate", "BOOT", "SW", 1e4);
    let d = Device::of(&b);
    let (duty, out) = (d.param("leg.e.duty"), d.net("OUT"));
    let (steps, each) = (300, 6e-6);
    let mut text = String::new();
    for n in 0..steps {
        let t = f64::from(n) * each;
        let share = 0.3 + 0.02 * (2.0 * PI * 2e3 * t).sin();
        text += &format!("{} param {duty} {share:?} 0 1\n{} volts {out}\n", ps(t), ps(t + 0.99 * each));
    }
    text += &format!("{} end\n", ps(f64::from(steps) * each));
    let (exact, fast) = (d.run(&text, &["exact"]), d.run(&text, &["fast", "time"]));
    assert_eq!((exact.error(), fast.error()), (None, None));
    // Not while the output comes up from nothing.
    let course = |r: &Run| r.volts().iter().skip(100).map(|v| v.1[0]).collect::<Vec<_>>();
    let (want, got) = (course(&exact), course(&fast));
    let (low, high) = want.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(high - low > 0.3, "{low} V to {high} V");
    // The mean goes without the ripple of 10 mV, half of which may be there at any moment.
    for (n, (got, want)) in got.iter().zip(&want).enumerate() {
        close(&format!("V after step {n}"), *got, *want, 0.02);
    }
    let solves = fast.time().solves / f64::from(steps);
    println!("{solves:.1} calls of a solver for each");
    assert!(solves < 20.0, "{solves} calls of a solver for each");
}

/// A bridge drives a motor in pulses, and in between all its switches are open: the current runs out through the diodes,
/// and then the coil rings with the picofarads at its ends. A real one has its iron against that, this one a few ohms:
/// some 150 swings until the next pulse, which say nothing about the motor.
#[test]
fn a_motor_that_is_let_go_between_pulses() {
    let (period, on, periods) = (50e-6, 15e-6, 20);
    let (from, to) = (10.0 * period, f64::from(periods) * period);
    let mut deck = Deck::new();
    deck.line("Vs s 0 12\nRs s vm 0.05\nCm vm 0 10u IC=12\nVg g 0 PULSE(0 1 0 10n 10n 14.99u 50u)");
    deck.line(".model sw SW(RON=0.5 ROFF=1e8 VT=0.5 VH=0.1)\n.model d D(IS=1e-12 RS=0.1)");
    deck.line("S1 vm a g 0 sw\nS2 b 0 g 0 sw\nDa1 a vm d\nDa2 0 a d\nDb1 b vm d\nDb2 0 b d");
    deck.line("Ca a 0 5p\nCb b 0 5p\nVm a x 0\nLm x y 1m IC=0\nRm y e 2\nVe e b 3");
    // Which part of a swing the next pulse meets is chance, and moves the mean by up to 2 %.
    deck.mean("i(Vm)", from, to);
    let judge = deck.run("let_go", 20e-9, to);

    let mut b = Bench::new();
    b.supply("VM", 12.0).source("source", "VM", 12.0, 0.05);
    b.capacitor("cm", "VM", "GND", 10e-6);
    for (name, a, c) in [("high", "VM", "A"), ("low", "B", "GND")] {
        b.element(name, Switch, &[a, c], &[("ron", 0.5), ("roff", 1e8), ("closed", 0.0)]);
    }
    for (name, a, c) in [("d1", "A", "VM"), ("d2", "GND", "A"), ("d3", "B", "VM"), ("d4", "GND", "B")] {
        b.element(name, Diode, &[a, c], &[("is", 1e-12), ("rs", 0.1)]);
    }
    b.element("coil", Inductor, &["A", "E"], &[("henries", 1e-3), ("dcr", 2.0)]);
    b.outside("turns", Supply, &["E", "B"], &[("volts", 3.0), ("ohms", 1e-3)]);
    let d = Device::of(&b);
    let (high, low, coil) = (d.param("high.e.closed"), d.param("low.e.closed"), d.part("coil"));
    let mut text = String::new();
    for n in 0..periods {
        let t = f64::from(n) * period;
        if n == 10 {
            text += &format!("{} reset\n", ps(t));
        }
        for (at, closed) in [(t, 1), (t + on, 0)] {
            text += &format!("{0} param {high} {closed} 0 0\n{0} param {low} {closed} 0 0\n", ps(at));
        }
    }
    text += &format!("{0} stats\n{0} end\n", ps(to));
    for way in BOTH {
        let r = d.run(&text, &[way, "time"]);
        assert_eq!(r.error(), None);
        let amps = r.part(coil).coulombs / (to - from);
        if let Some(want) = &judge {
            close(&format!("{way} amperes"), amps, want[0], 0.02);
        }
        let solves = r.time().solves / f64::from(periods);
        println!("{way}: {solves:.0} calls of a solver for each period, {:.3} mA", 1e3 * amps);
        assert!(way == "exact" || solves < 200.0, "{solves} calls of a solver for each period");
    }
}

/// A chip that holds its high side closed loses its supply: the switches open with it, and nothing goes through any
/// more. Closed for good there is no edge to come at which that could be noticed.
#[test]
fn a_bridge_opens_with_the_supply_of_its_chip() {
    let mut b = Bench::new();
    b.supply("V5", 5.0).supply("LOGIC", 3.3).source("source", "V5", 5.0, 0.01);
    b.source("logic", "LOGIC", 3.3, 0.1);
    let pins = [
        (pin("VDD", PinKind::PowerIn), Some("LOGIC")),
        (pin("VIN", PinKind::PowerIn), Some("V5")),
        (pin("SW", PinKind::Passive), Some("SW")),
        (pin("VSS", PinKind::Ground), Some("GND")),
    ];
    let chip = b.chip("u", Some("VDD"), 2.5, 2.4, &pins);
    let params = [("duty", 0.0), ("hertz", 500e3), ("ron_high", 0.05), ("ron_low", 0.05), ("on", 0.0)];
    b.inside(chip, "stage", Bridge, &["VIN", "SW", "VSS"], &params);
    b.element("coil", Inductor, &["SW", "OUT"], &[("henries", 4.7e-6), ("dcr", 0.015)]);
    b.capacitor("cout", "OUT", "GND", 10e-6);
    b.resistor("load", "OUT", "GND", 10.0);
    let d = Device::of(&b);
    for duty in [1.0, 0.5] {
        let mut s = Script::default();
        for (name, value) in [("duty", duty), ("on", 1.0)] {
            let param = d.param(&format!("u.stage.{name}"));
            s.at(0.1e-3, Change::Param { param, value, until: 0.0, tuned: true });
        }
        s.at(1e-3, Change::Param { param: d.param("logic.e.volts"), value: 0.0, until: 0.0, tuned: false });
        let out = d.net("OUT");
        let text = s.text() + &format!("{0} volts {out}\n{1} volts {out}\n{1} end\n", ps(0.9e-3), ps(3e-3));
        for way in BOTH {
            let run = d.run(&text, &[way]);
            assert_eq!(run.error(), None);
            let volts: Vec<f64> = run.volts().iter().map(|v| v.1[0]).collect();
            close(&format!("{way} {duty} on"), volts[0], 5.0 * duty, 0.03);
            assert!(volts[1].abs() < 0.01, "{way} {duty} off: {} V", volts[1]);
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

/// Resistances of large transistors and of contacts are below a milliohm: 50 A through 0.4 mΩ.
#[test]
fn less_than_a_milliohm() {
    let mut b = Bench::new();
    b.supply("V5", 5.0).source("source", "V5", 5.0, 0.4e-3);
    b.element("link", Switch, &["V5", "X"], &[("closed", 1.0), ("ron", 0.4e-3), ("roff", 1e9)]);
    b.resistor("load", "X", "GND", 0.0992);
    let d = Device::of(&b);
    for way in BOTH {
        let r = d.run(&asking(&Script::default(), 1e-3, 2e-3, &[]), &[way]);
        assert_eq!(r.error(), None);
        close(way, r.part(d.part("link")).peak_volts, 0.02, 1e-3);
    }
}

/// Volts of a net at some moments, for both fidelities.
fn volts_at(d: &Device, script: &Script, net: &str, times: &[f64], way: &str) -> Vec<f64> {
    let mut text = script.text();
    for t in times {
        text += &format!("{} volts {}\n", ps(*t), d.net(net));
    }
    text += &format!("{} end\n", ps(times[times.len() - 1]) + 1);
    let r = d.run(&text, &[way]);
    assert_eq!(r.error(), None);
    let other = d.run(&text, &[way, "slice=5", "move=7", "ask=3"]);
    assert_eq!(other.lines, r.lines, "{way}");
    r.volts().iter().map(|(_, v)| v[0]).collect()
}

const CELL: [(&str, f64); 12] = [
    ("v0", 3.0),
    ("v20", 3.5),
    ("v40", 3.7),
    ("v60", 3.8),
    ("v80", 3.95),
    ("v100", 4.2),
    ("ohms", 0.05),
    ("r1", 0.03),
    ("c1", 200.0),
    ("coulombs", 3600.0),
    ("charge", 0.5),
    ("charging", 1.0),
];

/// Its voltage follows the charge that is left, falls by I R at once and by I r1 within
/// r1 c1, comes back when the load goes, and rises when it is charged, if it may be.
#[test]
fn a_battery() {
    let mut b = Bench::new();
    b.net("BAT");
    b.element("cell", Battery, &["BAT", "GND"], &CELL);
    b.resistor("far", "BAT", "FAR", 1000.0);
    b.outside("load", Supply, &["FAR", "GND"], &[("volts", 3.75), ("ohms", 1e-3)]);
    let d = Device::of(&b);
    let (load, charging) = (d.param("load.e.volts"), d.param("cell.e.charging"));
    let mut script = Script::default();
    let amps = |t: f64, amps: f64, script: &mut Script| {
        script.at(t, Change::Param { param: load, value: 3.75 - 1000.0 * amps, until: 0.0, tuned: false });
    };
    amps(1.0, 2.0, &mut script);
    amps(301.0, 0.0, &mut script);
    amps(400.0, -1.0, &mut script);
    amps(450.0, 0.0, &mut script);
    script.at(450.0, Change::Param { param: charging, value: 0.0, until: 0.0, tuned: false });
    script.at(451.0, Change::Inject(d.net("BAT"), Injected::Source { volts: 4.0, ohms: 1.0 }));
    let asks = format!("{}301000000000000 charge {charging}\n301000000000001 end\n", script.text());
    let times = [0.9, 1.0001, 7.0, 300.9, 399.9, 449.9, 460.0];
    for way in BOTH {
        let got = volts_at(&d, &script, "BAT", &times, way);
        let left = d.run(&asks, &[way]).answers("charge", charging)[0].1[0];
        assert!((left - 1.0 / 3.0).abs() < 1e-3, "{way}: {left} is left");
        // 600 C of 3600 are a sixth: from 50 % to 33.3 %.
        let (half, third) = (3.75, 3.5 + 0.2 * (1.0 / 3.0 - 0.2) / 0.2);
        let slope = |t: f64| 2.0 * (t - 1.0) / 3600.0 * 0.5;
        let want = [
            half,
            half - 0.1,
            half - slope(7.0) - 0.1 - 0.06 * (1.0 - (-1f64).exp()),
            third - 0.16 + 0.1 * 2.0 / 3600.0,
            third,
            third + 50.0 / 3600.0 + 0.08,
            4.0,
        ];
        for ((t, got), want) in times.iter().zip(got).zip(want) {
            assert!((got - want).abs() < 0.006, "{way}: {got} V instead of {want} V at {t} s");
        }
    }
}

/// An amplifier in the referee: an integrator whose current is limited and that is held between
/// the rails, and a resistor behind it.
fn amplifier_in(deck: &mut Deck, nets: [&str; 5], [gain, gbw, slew, ohms, low, high]: [f64; 6]) {
    let [plus, minus, out, vcc, _] = nets;
    let (fast, leak) = (2.0 * PI * gbw, 2.0 * PI * gbw / gain);
    deck.line("Cx x 0 1 IC=0").line(&format!(
        "Bx 0 x I=max(min({fast:e}*(v({plus})-v({minus}))+{leak:e}*(v({vcc})/2-v(x)),{slew:e}),-{slew:e})\
         +1e9*max({low:e}-v(x),0)-1e9*max(v(x)-v({vcc})+{high:e},0)"
    ));
    deck.line(&format!("Bo xo 0 V=v(x)\nRo xo {out} {ohms:e}"));
}

/// Ten times, upside down, around 2.5 V: a small step with the bandwidth that feedback leaves, a
/// large one with the slew rate, one that ends at the rail, and the way back.
#[test]
fn an_amplifier_against_the_referee() {
    let values = [2e5, 1e6, 0.5e6, 100.0, 0.02, 0.05];
    let steps = [(20e-6, 2.52), (80e-6, 2.3), (160e-6, 2.0), (260e-6, 2.6)];
    let mut b = Bench::new();
    b.supply("V5", 5.0).source("source", "V5", 5.0, 0.01);
    b.supply("VREF", 2.5).source("half", "VREF", 2.5, 0.01);
    b.outside("signal", Supply, &["IN", "GND"], &[("volts", 2.5), ("ohms", 1.0)]);
    let names = ["gain", "gbw", "slew", "ohms", "low", "high"];
    let params: Vec<(&str, f64)> = names.into_iter().zip(values).collect();
    b.element("amp", Opamp, &["VREF", "M", "OUT", "V5", "GND"], &params);
    b.resistor("rin", "IN", "M", 1e3);
    b.resistor("rf", "M", "OUT", 10e3);
    b.resistor("rl", "OUT", "GND", 2e3);
    let d = Device::of(&b);
    let mut script = Script::default();
    let mut deck = Deck::new();
    deck.line("Vcc vcc 0 5\nVref ref 0 2.5\nRin in m 1k\nRf m out 10k\nRl out 0 2k\nCm m 0 1f");
    let mut wave = "0 2.5".to_string();
    for (t, volts) in steps {
        script.at(t, Change::Param { param: d.param("signal.e.volts"), value: volts, until: 0.0, tuned: false });
        let before = wave.rsplit(' ').next().unwrap().to_string();
        wave += &format!(" {:e} {before} {t:e} {volts}", t - 1e-9);
    }
    deck.line(&format!("Vin in 0 PWL({wave})"));
    amplifier_in(&mut deck, ["ref", "m", "out", "vcc", "0"], values);
    let times = [19e-6, 21e-6, 22e-6, 25e-6, 79e-6, 81e-6, 83e-6, 90e-6, 159e-6, 162e-6, 170e-6, 259e-6, 262e-6, 266e-6, 330e-6];
    for t in times {
        deck.mean("v(out)", t - 20e-9, t + 20e-9);
    }
    let Some(want) = deck.run("amplifier", 10e-9, 340e-6) else { return };
    for way in BOTH {
        let got = volts_at(&d, &script, "OUT", &times, way);
        for ((t, got), want) in times.iter().zip(&got).zip(&want) {
            assert!((got - want).abs() < 0.02, "{way}: {got} V instead of {want} V at {t} s\n{got:?}\n{want:?}");
        }
    }
}

/// 20 A in either direction through 1 mOhm at the high side, fifty times, around half the supply.
#[test]
fn an_amplifier_for_a_shunt() {
    let mut b = Bench::new();
    b.supply("V24", 24.0).source("source", "V24", 24.0, 1e-3);
    b.supply("V3V3", 3.3).source("logic", "V3V3", 3.3, 1e-3);
    b.supply("VREF", 1.65).source("half", "VREF", 1.65, 1e-3);
    b.resistor("shunt", "V24", "MOTOR", 1e-3);
    b.outside("load", Supply, &["MOTOR", "GND"], &[("volts", 24.0 - 20.0 * 100.002), ("ohms", 100.0)]);
    b.element("sense", Sense, &["V24", "MOTOR", "OUT", "VREF", "V3V3", "GND"], &[("gain", 50.0), ("gbw", 20e6), ("iq", 1e-3)]);
    b.resistor("rl", "OUT", "GND", 10e3);
    let d = Device::of(&b);
    let mut script = Script::default();
    script.at(1e-3, Change::Param { param: d.param("load.e.volts"), value: 24.0 + 20.0 * 100.002, until: 0.0, tuned: false });
    for way in BOTH {
        let got = volts_at(&d, &script, "OUT", &[0.9e-3, 1.9e-3], way);
        for (got, want) in got.iter().zip([1.65 + 1.0, 1.65 - 1.0]) {
            // 10 Ohm of its output before 10 kOhm.
            assert!((got - want).abs() < 0.004, "{way}: {got} V instead of {want} V");
        }
    }
}

/// Both kinds as switches with resistors before their bases, and a follower that amplifies:
/// volts while they conduct, block and change over.
#[test]
fn bipolar_transistors_against_the_referee() {
    let values = [("is", 7e-15), ("bf", 200.0), ("br", 4.0), ("vaf", 60.0), ("rb", 20.0), ("cbe", 8e-12), ("cbc", 3e-12)];
    let mut b = Bench::new();
    b.supply("V5", 5.0).source("source", "V5", 5.0, 0.01);
    b.outside("signal", Supply, &["IN", "GND"], &[("volts", 0.0), ("ohms", 50.0)]);
    b.resistor("rb", "IN", "B", 4.7e3);
    b.element("low", Npn, &["C", "B", "GND"], &values);
    b.resistor("rc", "V5", "C", 1e3);
    b.resistor("rp", "C", "BP", 10e3);
    b.element("high", Pnp, &["CP", "BP", "V5"], &values);
    b.resistor("rl", "CP", "GND", 470.0);
    b.element("follower", Npn, &["V5", "IN", "E"], &values);
    b.resistor("re", "E", "GND", 1e3);
    let mut deck = Deck::new();
    let model = "is=7e-15 bf=200 br=4 vaf=60 rb=20 cje=8p mje=0 cjc=3p mjc=0";
    deck.line(&format!(".model n npn({model})\n.model p pnp({model})\nVcc s 0 5\nRs s vcc 0.01\nRin i in 50\nRb in b 4.7k"));
    deck.line("Qn c b 0 n\nRc vcc c 1k\nRp c bp 10k\nQp cp bp vcc p\nRl cp 0 470\nQf vcc in e n\nRe e 0 1k");
    let d = Device::of(&b);
    let mut script = Script::default();
    let mut wave = "0 0".to_string();
    let mut before = 0.0;
    for (t, volts) in [(5e-6, 3.3), (15e-6, 0.72), (25e-6, 0.0), (35e-6, 5.0), (45e-6, -1.0)] {
        script.at(t, Change::Param { param: d.param("signal.e.volts"), value: volts, until: 0.0, tuned: false });
        wave += &format!(" {:e} {before} {t:e} {volts}", t - 1e-9);
        before = volts;
    }
    deck.line(&format!("Vin i 0 PWL({wave})"));
    let times = [4e-6, 5.1e-6, 14e-6, 15.5e-6, 24e-6, 25.4e-6, 34e-6, 44e-6, 45.5e-6, 54e-6];
    let nets = [("C", "c"), ("CP", "cp"), ("E", "e"), ("B", "b")];
    for (_, node) in nets {
        for t in times {
            deck.mean(&format!("v({node})"), t - 5e-9, t + 5e-9);
        }
    }
    let Some(want) = deck.run("bipolar", 5e-9, 55e-6) else { return };
    for way in BOTH {
        for ((net, _), want) in nets.iter().zip(want.chunks(times.len())) {
            let got = volts_at(&d, &script, net, &times, way);
            for ((t, got), want) in times.iter().zip(&got).zip(want) {
                assert!((got - want).abs() < 0.03, "{way}: {got} V instead of {want} V at {net}, {t} s");
            }
        }
    }
}

/// A follower behind 12 V, as `transistor/bipolar` describes an MMBT3904: a diode beside its base takes gain away at high
/// currents. Between cold and hot both have to go the same way, or the diode takes all of the base current.
#[test]
fn a_follower_in_the_cold_and_in_the_heat() {
    let mut b = Bench::new();
    b.supply("V20", 20.0).source("source", "V20", 20.0, 0.01);
    b.supply("V12", 12.0).source("clamp", "V12", 12.0, 0.01);
    b.resistor("feed", "V12", "B", 330.0);
    let values = [("is", 9.78e-15), ("bf", 234.0), ("br", 1.47), ("vaf", 110.0), ("cbe", 7.3e-12), ("cbc", 2e-12)];
    b.element("q", Npn, &["C", "B", "IN"], &values);
    b.element("crowd", Diode, &["B", "IN"], &[("is", 9.22e-38), ("n", 0.38)]);
    b.resistor("rc", "V20", "C", 0.684);
    b.resistor("re", "IN", "OUT", 0.705);
    b.resistor("load", "OUT", "GND", 275.0);
    b.capacitor("c", "OUT", "GND", 1e-9);
    for celsius in [-40.0, 0.0, 25.0, 60.0, 85.0] {
        let mut deck = Deck::new();
        deck.line(&format!(".options tnom=25\n.temp {celsius}\nVs s 0 20\nVc k 0 12\nRf k b 330.01\nRc s c 0.694"));
        deck.line("Q c b e n\n.model n npn(is=9.78e-15 bf=234 br=1.47 vaf=110 cje=7.3p mje=0 cjc=2p mjc=0)");
        // ngspice takes no `is` below 1e-28: the diode is its law written out, with 1.11 eV and an exponent of 3.
        let (warm, room, n) = (celsius + 273.15, 298.15, 0.38);
        let volts = 1.380649e-23 * warm / 1.602176634e-19 * n;
        let is = 9.22e-38_f64.ln() + (warm / room - 1.0) * 1.11 / volts + 3.0 / n * (warm / room).ln();
        deck.line(&format!("Bd b e I=exp({is}+v(b,e)/{volts})\nRe e o 0.705\nRl o 0 275\nCl o 0 1n"));
        deck.mean("v(o)", 0.8e-3, 1e-3);
        deck.mean("v(b)", 0.8e-3, 1e-3);
        let Some(want) = deck.run(&format!("follower{celsius}"), 1e-6, 1e-3) else { return };
        let d = Device::at(&b, celsius);
        for way in BOTH {
            let [out, base] = ["OUT", "B"].map(|net| volts_at(&d, &Script::default(), net, &[1e-3], way)[0]);
            // 2 mV less for each degree at every current, where SPICE has 1.4 mV at 40 mA.
            let off = 0.01 + 0.6e-3 * (celsius - 25.0_f64).abs();
            assert!((out - want[0]).abs() < off, "{way}, {celsius}: {out} V instead of {} V", want[0]);
            let [got, want] = [base, want[1]].map(|v| (12.0 - v) / 330.0);
            assert!((got / want - 1.0).abs() < 0.1, "{way}, {celsius}: {got} A into the base instead of {want} A");
        }
    }
}

/// A device that sleeps empties its battery all the same: 5 mA for 10000 s, behind a capacitor,
/// too, which makes the net a supply. Nobody waits long for that.
#[test]
fn a_battery_while_nothing_happens() {
    for farads in [None, Some(10e-6)] {
        let mut b = Bench::new();
        b.supply("BAT", 3.7);
        b.element("cell", Battery, &["BAT", "GND"], &CELL);
        b.outside("load", Load, &["BAT", "GND"], &[("amps", 5e-3)]);
        if let Some(farads) = farads {
            b.capacitor("c", "BAT", "GND", farads);
        }
        let d = Device::of(&b);
        let (cell, net) = (d.param("cell.e.ohms"), d.net("BAT"));
        for way in BOTH {
            let end = ps(10000.0);
            let r = d.run(&format!("{end} charge {cell}\n{end} volts {net}\n{} end\n", end + 1), &[way, "time"]);
            assert_eq!(r.error(), None);
            let left = r.answers("charge", cell)[0].1[0];
            assert!((left - (0.5 - 50.0 / 3600.0)).abs() < 1e-5, "{way}: {left} is left, {farads:?}");
            let want = 3.75 - 0.5 * 50.0 / 3600.0 - 5e-3 * 0.08;
            assert!((r.volts()[0].1[0] - want).abs() < 2e-4, "{way}: {:?} instead of {want}", r.volts());
            assert!(r.time().solves < 2e5, "{way}: {:?}, {farads:?}", r.time());
        }
    }
}

/// Highest voltage at a capacitor of 1 uF that is plugged into 18 V behind 1.5 uH.
fn plugged_in(half: f64, floor: f64, fidelity: &str) -> f64 {
    let mut b = Bench::new();
    b.supply("BENCH", 18.0).supply("VIN", 18.0).source("bench", "BENCH", 18.0, 1e-3);
    b.element("plug", Switch, &["BENCH", "A"], &[("ron", 0.22), ("roff", 1e9), ("closed", 0.0)]);
    b.element("cable", Inductor, &["A", "VIN"], &[("henries", 1.5e-6)]);
    b.element("c", Capacitor, &["VIN", "GND"], &[("farads", 1e-6), ("v_half", half), ("floor", floor)]);
    let d = Device::of(&b);
    let mut script = Script::default();
    script.at(1e-6, Change::Param { param: d.param("plug.e.closed"), value: 1.0, until: 0.0, tuned: false });
    let r = d.run(&asking(&script, 0.0, 60e-6, &[]), &[fidelity]);
    assert!(r.error().is_none(), "{:?}", r.error());
    r.part(d.part("c")).peak_volts
}

/// Texas Instruments, SLLY019: 18 V through a metre of cable of some 1.5 uH onto 1 uF. The one for
/// 100 V rings to 32.67 V, one for 50 V to 56.31 V. Which one that was is not said: the two that the
/// catalogue has lie on both sides of it. 0.22 Ohm fit the first.
#[test]
fn a_ceramic_in_a_live_cable() {
    for way in BOTH {
        close(way, plugged_in(0.0, 0.0, way), 32.67, 0.05);
        let [large, small] = [plugged_in(29.65, 0.042, way), plugged_in(6.85, 0.045, way)];
        assert!(large < 56.31 && 56.31 < small && small < 1.35 * 56.31, "{way}: {large:.1} V in 0805, {small:.1} V in 0603");
    }
}

/// A bridge holds a motor at 24 V through 7 milliohm, and somebody takes a little more at once, and lets go again: 2.4 mA behind the
/// bridge, where the output falls by 17 uV within picoseconds and stays there, or 5 A before it, where it follows the supply. Between
/// the points of the solver the drop is no larger than at them, for a driver that measures there takes half a volt for a short circuit.
#[test]
fn an_output_that_steps_a_little() {
    for (net, ohms) in [("OUT", 10e3), ("V24", 5.0)] {
        let mut b = Bench::new();
        b.supply("V24", 24.0).supply("PLUG", 24.0).source("source", "PLUG", 24.0, 1e-3);
        b.element("cable", Inductor, &["PLUG", "V24"], &[("henries", 1e-6), ("dcr", 0.04)]);
        b.element("bulk", Capacitor, &["V24", "GND"], &[("farads", 150e-6), ("esr", 0.01)]);
        b.capacitor("small", "V24", "GND", 1e-7);
        b.element("up", Diode, &["OUT", "V24"], &[("is", 1e-12), ("rs", 3e-3)]);
        b.element("down", Diode, &["GND", "OUT"], &[("is", 1e-12), ("rs", 3e-3)]);
        b.element("high", Switch, &["V24", "OUT"], &[("ron", 7e-3), ("roff", 1e8), ("closed", 1.0)]);
        b.element("low", Switch, &["OUT", "GND"], &[("ron", 7e-3), ("roff", 1e8), ("closed", 0.0)]);
        b.element("motor", Inductor, &["OUT", "M"], &[("henries", 1e-3)]);
        b.resistor("winding", "M", "GND", 5.0);
        b.element("look", Switch, &[net, "GND"], &[("ron", ohms), ("roff", 1e8), ("closed", 0.0)]);
        let d = Device::of(&b);
        let mut script = Script::default();
        // The steps after a jump are as long as the last jumps say, and that takes some.
        let begins = |i: usize| 2e-3 + i as f64 * 25e-6;
        for i in 0..40 {
            let value = ((i + 1) % 2) as f64;
            script.at(begins(i), Change::Param { param: d.param("look.e.closed"), value, until: 0.0, tuned: false });
        }
        let times: Vec<f64> = (32..40).flat_map(|i| (0..500).map(move |j| begins(i) + j as f64 * 1e-9)).collect();
        for way in BOTH {
            let volts = volts_at(&d, &script, "OUT", &times, way);
            let supply = volts_at(&d, &script, "V24", &times, way);
            // The motor takes 4.8 A at most.
            let drops = volts.iter().zip(&supply).map(|(out, v24)| v24 - out);
            let (least, most) = drops.fold((f64::MAX, f64::MIN), |(a, b), d| (a.min(d), b.max(d)));
            assert!(least > 0.030 && most < 0.036, "{net} {way}: {least} to {most} V across the switch");
        }
    }
}
