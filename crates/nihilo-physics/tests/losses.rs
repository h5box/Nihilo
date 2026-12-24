//! Losses of a power stage against ngspice, closed solutions and datasheets.

mod support;

use nihilo_physics::losses::{Fet, Gate, Leg, Unfit, cable_ohms, copper_watts, ripple, with_ripple};
use std::process::Command;
use support::*;

/// Of the size of a transistor for 60 V and 1.5 milliohm in a package of 5 by 6 mm.
fn large() -> Fet {
    Fet {
        vto: 2.8,
        kp: 300.0,
        lambda: 0.02,
        rds: 0.9e-3,
        cgs: 6e-9,
        cgd: 60e-12,
        cds: 1.4e-9,
        body_is: 1e-11,
        body_n: 1.05,
        body_rs: 1.5e-3,
        recovery: None,
    }
}

fn small() -> Fet {
    let d = design(
        "use transistor/ao3400a\ndevice T { net A 5V; net B 5V; net GND ground; q: Ao3400a; q.D -- A; q.G -- B; q.S -- GND; board { size 9mm x 9mm } }",
    );
    Fet::new(&d.parts[part(&d, "q")].elements[0]).expect("it is a transistor")
}

fn leg(fet: Fet, volts: f64, gate: Gate) -> Leg {
    Leg { volts, hertz: 20e3, dead: 0.0, gate, high: fet, low: fet }
}

/// Joules beyond conduction of one edge, on or off. The equations of the transistor are those
/// of `rt/analog.md`, the coil is a source of current.
fn spice(l: &Leg, amps: f64, on: bool) -> f64 {
    let f = l.high;
    let resting = f.on_volts(l.gate.volts, amps).unwrap();
    let start = if on { l.volts + f.diode_volts(amps) } else { resting };
    let (from, to, ohms) = if on { (0.0, l.gate.volts, l.gate.on_ohms) } else { (l.gate.volts, 0.0, l.gate.off_ohms) };
    let deck = format!(
        "one edge\n\
         Vsup v 0 {volts}\nIcoil v d {amps}\nDbody d v body\n.model body D(is={is} n={n} rs={rs} tnom=24.97)\n\
         Vg drive 0 PWL(0 {from} 1n {from} 1.01n {to})\nRg drive g {ohms}\n\
         Cgs g 0 {cgs}\nCgd g d {cgd}\nCds d 0 {cds}\nCoff d v {coff}\n\
         Bov ov 0 V = 0.078 * (max((V(g)-{vto})/0.078, 0) + ln(1 + exp(-abs((V(g)-{vto})/0.078))))\n\
         Bgo go 0 V = V(d) < V(ov) ? {kp}*(V(ov)-V(d)/2)*(1+{lambda}*V(d)) : {kp}/2*V(ov)*V(ov)*(1+{lambda}*V(d))/max(V(d),1e-6)\n\
         Bid d 0 I = V(go)*V(d)/(1+{rds}*V(go))\n\
         .options temp=24.97 abstol=1e-6 vntol=1e-5\n.ic v(v)={volts} v(d)={start} v(g)={from}\n.tran 0.1n 2u 0 0.05n uic\n\
         .control\nrun\nlet p = max(v(go)*v(d)/(1+{rds}*v(go))*v(d) - {steady}, 0)\n\
         meas tran heat integ p from=0 to=2u\nquit\n.endc\n.end\n",
        volts = l.volts,
        is = f.body_is,
        n = f.body_n,
        rs = f.body_rs,
        cgs = f.cgs,
        cgd = f.cgd,
        cds = f.cds,
        coff = f.cds + f.cgd,
        vto = f.vto,
        kp = f.kp,
        lambda = f.lambda,
        rds = f.rds,
        steady = resting * amps,
    );
    let name = format!("nihilo-losses-{}-{amps}-{}-{on}", std::process::id(), l.volts);
    let dir = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("edge.cir"), deck).unwrap();
    // A referee that finds no end is stopped, and then there is no verdict to read.
    let out = Command::new("sh").args(["-c", "ulimit -t 60 && exec ngspice -b edge.cir"]).current_dir(&dir).output().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let said = String::from_utf8_lossy(&out.stderr);
    let found = text.lines().find_map(|l| l.strip_prefix("heat")?.split_whitespace().nth(1)?.parse().ok());
    found.unwrap_or_else(|| panic!("{text}{said}"))
}

#[test]
fn edges_against_ngspice() {
    if Command::new("ngspice").arg("--version").output().is_err() {
        println!("ngspice is missing: nothing compared");
        return;
    }
    let strong = Gate { volts: 10.0, on_ohms: 10.0, off_ohms: 5.0 };
    let weak = Gate { volts: 4.5, on_ohms: 33.0, off_ohms: 33.0 };
    for (name, l, amps) in [
        ("large, 20 A", leg(large(), 24.0, strong), 20.0),
        ("large, 5 A", leg(large(), 24.0, strong), 5.0),
        ("large, 40 A of 48 V", leg(large(), 48.0, strong), 40.0),
        ("small, 3 A", leg(small(), 12.0, weak), 3.0),
        ("small, 0.5 A", leg(small(), 24.0, weak), 0.5),
    ] {
        let ours = l.losses(amps, 0.5, 25.0).unwrap().high;
        let (on, off) = (ours.turn_on / l.hertz, ours.turn_off / l.hertz);
        let (spice_on, spice_off) = (spice(&l, amps, true), spice(&l, amps, false));
        println!("{name}: on {:.3} uJ, ngspice {:.3}; off {:.3} uJ, ngspice {:.3}", on * 1e6, spice_on * 1e6, off * 1e6, spice_off * 1e6);
        for (ours, theirs) in [(on, spice_on), (off, spice_off)] {
            assert!((ours - theirs).abs() < 0.03 * theirs.max(0.02 * (spice_on + spice_off)), "{name}: {ours:e} {theirs:e}");
        }
    }
}

/// AO3400A, revision 3.1: 18 mohm at 10 V, 28 at 125 C, a gate charge of 6 nC at 4.5 V.
#[test]
fn datasheet_of_a_small_one() {
    let q = small();
    let ohms = |celsius: f64| q.at(celsius).on_volts(10.0, 5.7).unwrap() / 5.7 * 1e3;
    let (cold, hot) = (ohms(25.0), ohms(125.0));
    let charge = q.gate_charge(4.5, 15.0) * 1e9;
    println!("{cold:.1} and {hot:.1} mohm, {charge:.2} nC");
    assert!((cold / 18.0 - 1.0).abs() < 0.05 && (hot / 28.0 - 1.0).abs() < 0.05 && (charge / 6.0 - 1.0).abs() < 0.03);
}

/// Without a current each transistor charges the drains of both once per period.
#[test]
fn without_load() {
    let mut l = leg(large(), 24.0, Gate { volts: 10.0, on_ohms: 10.0, off_ohms: 5.0 });
    l.dead = 200e-9;
    let x = l.losses(0.0, 0.5, 25.0).unwrap();
    let farads = 2.0 * (1.4e-9 + 60e-12);
    let each = farads * 24.0 * 24.0 / 2.0 * 20e3;
    println!("{:.4} {:.4} of {each:.4} W", x.high.watts(), x.low.watts());
    assert!((x.high.watts() / each - 1.0).abs() < 0.03 && (x.low.watts() / each - 1.0).abs() < 1e-6);
}

/// Whatever a leg does, its current always runs through one of the two: R I^2 for both.
/// Current into the leg is the same thing with the transistors changed round.
#[test]
fn balance() {
    let mut l = leg(large(), 24.0, Gate { volts: 10.0, on_ohms: 10.0, off_ohms: 5.0 });
    let ohms = large().on_volts(10.0, 20.0).unwrap() / 20.0;
    let p = l.phase(10.0, 0.8, 0.3, 25.0).unwrap();
    let both = p.high.conduction + p.low.conduction;
    assert!((both / (100.0 * ohms) - 1.0).abs() < 0.01, "{both}");
    assert!((p.high.watts() / p.low.watts() - 1.0).abs() < 1e-9);
    l.dead = 300e-9;
    let (out, back) = (l.losses(8.0, 0.3, 60.0).unwrap(), l.losses(-8.0, 0.7, 60.0).unwrap());
    let same = |a: f64, b: f64| assert!((a - b).abs() < 1e-12 * a.abs().max(1.0), "{a} {b}");
    same(out.high.watts(), back.low.watts());
    same(out.low.watts(), back.high.watts());
    same(out.low.diode, 2.0 * 300e-9 * 20e3 * 8.0 * large().at(60.0).diode_volts(8.0));
    // 20 A in 1 mohm.
    same(20.0f64.powi(2) * 1e-3, copper_watts(20.0, 1e-3, 20.0));
}

#[test]
fn unfit() {
    let gate = Gate { volts: 2.5, on_ohms: 10.0, off_ohms: 5.0 };
    assert!(matches!(leg(large(), 24.0, gate).losses(1.0, 0.5, 25.0), Err(Unfit::Starved { most_amps }) if most_amps < 0.1));
    let slow = Gate { volts: 10.0, on_ohms: 10e3, off_ohms: 10e3 };
    let l = Leg { hertz: 50e3, ..leg(large(), 24.0, slow) };
    assert!(matches!(l.losses(10.0, 0.5, 25.0), Err(Unfit::Slow { .. })));
}

/// 1 mm2 of copper has 17.24 ohms per kilometre; a buck converter from 24 to 12 V, 100 uH, 100 kHz.
#[test]
fn wires_and_coils() {
    assert!((cable_ohms(1000.0, 1.0) / (2.0 * 17.24) - 1.0).abs() < 1e-9);
    assert!((copper_watts(1.0, 1.0, 120.0) - 1.393).abs() < 1e-9);
    let r = ripple(24.0, 0.5, 100e-6, 100e3);
    assert!((r - 0.6).abs() < 1e-12 && (with_ripple(3.0, r) - (9.0f64 + 0.03).sqrt()).abs() < 1e-12);
}
