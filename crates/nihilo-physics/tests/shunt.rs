//! What copper adds to the voltage of a resistor through which a current is measured.

mod support;

use nihilo_ir::*;
use nihilo_physics::{findings, shunts};
use support::*;

/// Ohms per square of 35 um copper at 40 C, the default for the warmest room.
const SQUARE: f64 = 1.724e-8 * (1.0 + 3.93e-3 * 20.0) / 35e-6;
const AMPS: f64 = 10.0;

/// Pads of 1.6 by 3 mm, 5 mm apart, of which the body covers the inner 0.6 mm.
const SHUNT: &str = "part Shunt { class resistor; pin 1 A passive; pin 2 B passive
    model { resistor r A B ohms 1mohm }
    footprint \"S\" { pad 1 rect 1.6mm x 3mm at -2.5mm 0mm; pad 2 rect 1.6mm x 3mm at 2.5mm 0mm }
    body 4.6mm x 3.2mm x 0.6mm }\n";
const AMPLIFIER: &str = "part Amp { class logic; pin 1 P analog; pin 2 N analog; pin 3 GND ground
    footprint \"A\" { pad 1 rect 0.3mm x 0.3mm at -0.5mm 0mm; pad 2 rect 0.3mm x 0.3mm at 0.5mm 0mm; pad 3 rect 0.3mm x 0.3mm at 0mm 1mm }
    body 1mm x 1mm x 1mm }\n";

fn device(wires: &str) -> Design {
    design(&format!(
        "use passive\n{}{SHUNT}{AMPLIFIER}device T {{ net HOT; net COLD; net GND ground
            a: Lug; b: Lug; s: Shunt; u: Amp; a.P -- HOT; s.A -- HOT; s.B -- COLD; b.P -- COLD; u.GND -- GND; {wires}
            board {{ size 60mm x 40mm }} }}",
        lug("Lug", 1.0, 3.0)
    ))
}

/// The current comes and goes on strips as wide as the pads. The taps join them `out` millimetres
/// away from the edge of the body, and between the pads if that is negative.
fn board(d: &Design, out: f64) -> Layout {
    let mut l = Layout::default();
    put(d, &mut l, &[("a", 5.0, 20.0, 0.0), ("s", 30.0, 20.0, 0.0), ("b", 55.0, 20.0, 0.0), ("u", 30.0, 30.0, 0.0)]);
    for (name, from, to) in [("HOT", 5.0, 27.5), ("COLD", 32.5, 55.0)] {
        l.pours.push(Pour { net: net(d, name), layer: Copper::TOP, polygons: vec![rectangle(from, 18.5, to - from, 3.0)] });
    }
    // The body ends at 27.7 and 32.3 mm, the inner edges of the pads lie at 28.3 and 31.7.
    let x = if out < 0.0 { [28.25, 31.75] } else { [27.7 - out, 32.3 + out] };
    for ((name, x), pad) in ["HOT", "COLD"].into_iter().zip(x).zip([29.5, 30.5]) {
        let mut track = |from, to| l.tracks.push(Track { net: net(d, name), layer: Copper::TOP, width_mm: 0.1, from, to });
        track((x, 21.45), (x, 25.0));
        track((x, 25.0), (pad, 30.0));
    }
    l
}

fn measured(d: &Design, l: &Layout) -> ShuntReport {
    let mut run = quiet_run(d, 1.0);
    run.nodes[0].parts[part(d, "s")].avg_amps = AMPS;
    let all = shunts(d, l, &[run]);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!((all[0].shunt, all[0].amps, all[0].ohms), (part(d, "s"), AMPS, 1e-3));
    all[0]
}

fn said(d: &Design, s: ShuntReport) -> Option<Severity> {
    let found = findings(d, &PhysicsReport { shunts: vec![s], ..PhysicsReport::default() }).0;
    assert!(found.len() < 2 && found.iter().all(|f| f.code == "P008"));
    found.first().map(|f| f.severity)
}

/// Both strips add their squares between body and tap to the milliohm.
#[test]
fn taps_on_the_way() {
    let d = device("u.P -- HOT; u.N -- COLD");
    for (out, wanted) in [(1.0, Severity::Error), (5.0, Severity::Error)] {
        let l = board(&d, out);
        let s = measured(&d, &l);
        let exact = 2.0 * AMPS * SQUARE * out / 3.0;
        println!("{out} mm away: {:.4} mV instead of {:.4}, {:.1} %", s.extra_volts * 1e3, exact * 1e3, 100.0 * s.error());
        assert!((s.extra_volts / exact - 1.0).abs() < 0.03);
        assert_eq!(said(&d, s), Some(wanted));
    }
}

/// At the inner edges of the pads no current passes.
#[test]
fn taps_where_they_belong() {
    let d = device("u.P -- HOT; u.N -- COLD");
    let s = measured(&d, &board(&d, -1.0));
    println!("{:.3} %", 100.0 * s.error());
    assert!(s.error().abs() < 1e-3 && said(&d, s).is_none());
}

/// What filters the voltage passes the mistake on: the taps are where its resistors hang.
#[test]
fn behind_a_filter() {
    let d = device("f: Res(100); f.A -- HOT; f.B -- u.P; u.N -- COLD");
    let mut l = board(&d, 1.0);
    // The first resistor sits where the amplifier was.
    put(&d, &mut l, &[("f", 29.5, 34.0, 0.0)]);
    let track = Track { net: net(&d, "HOT"), layer: Copper::TOP, width_mm: 0.1, from: (29.5, 30.0), to: (28.5, 34.0) };
    l.tracks.push(track);
    let s = measured(&d, &l);
    assert_eq!(s.taps, [pin(&d, "f.A"), pin(&d, "u.N")]);
    assert!((s.extra_volts / (2.0 * AMPS * SQUARE / 3.0) - 1.0).abs() < 0.03, "{s:?}");
}

/// Nobody listens, nobody knows the current, or it is no shunt.
#[test]
fn nothing_to_say() {
    let d = device("u.P -- HOT; u.N -- GND");
    assert!(shunts(&d, &board(&d, 1.0), &[quiet_run(&d, 1.0)]).is_empty());
    let d = device("u.P -- HOT; u.N -- COLD");
    assert!(shunts(&d, &board(&d, 1.0), &[quiet_run(&d, 1.0)]).is_empty());
}

/// A driver of three phases has all its lower inputs on ground, and each belongs to one shunt.
#[test]
fn whose_ground_it_is() {
    let pads: String = (1..=7).map(|i| format!("pad {i} rect 0.3mm x 0.3mm at {}mm 0mm; ", i - 4)).collect();
    let made = |names: [&str; 6], more: &str| {
        let pins: String = names.iter().enumerate().map(|(i, n)| format!("pin {} {n} analog; ", i + 1)).collect();
        let wires: String = ["A", "B", "C"]
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let [p, n] = [names[2 * i], names[2 * i + 1]];
                format!("net L{x}; s{i}: Shunt; s{i}.A -- L{x}; s{i}.B -- GND; u.{p} -- L{x}; u.{n} -- GND; ")
            })
            .collect();
        design(&format!(
            "{SHUNT}part Three {{ class logic; {pins} pin 7 GND ground; footprint \"T\" {{ {pads} }}; body 8mm x 1mm x 1mm }}
             device T {{ net GND ground; u: Three; u.GND -- GND; {wires} {more} board {{ size 60mm x 40mm }} }}"
        ))
    };
    let taps = |d: &Design| {
        let mut l = Layout::default();
        put(d, &mut l, &[("u", 30.0, 30.0, 0.0), ("s0", 10.0, 10.0, 0.0), ("s1", 30.0, 10.0, 0.0), ("s2", 50.0, 10.0, 0.0)]);
        l.pours.push(Pour { net: net(d, "GND"), layer: Copper::TOP, polygons: vec![rectangle(1.0, 1.0, 58.0, 38.0)] });
        for (i, name) in ["LA", "LB", "LC"].iter().enumerate() {
            let from = (7.5 + 20.0 * i as f64, 10.0);
            let to = (27.0 + 2.0 * i as f64, 30.0);
            l.tracks.push(Track { net: net(d, name), layer: Copper::TOP, width_mm: 0.2, from, to });
        }
        let mut run = quiet_run(d, 1.0);
        (0..3).for_each(|i| run.nodes[0].parts[part(d, &format!("s{i}"))].avg_amps = AMPS);
        shunts(d, &l, &[run]).iter().map(|s| s.taps).collect::<Vec<_>>()
    };
    // By their names, as on a DRV8323.
    let d = made(["SPA", "SNA", "SPB", "SNB", "SPC", "SNC"], "");
    let right = |d: &Design, names: [[&str; 2]; 3]| names.map(|n| n.map(|n| pin(d, &format!("u.{n}")))).to_vec();
    assert_eq!(taps(&d), right(&d, [["SPA", "SNA"], ["SPB", "SNB"], ["SPC", "SNC"]]));
    // By the source, where names tell nothing.
    let d = made(["H1", "Q", "H2", "W", "H3", "E"], "sense u.Q at s0.B; sense u.W at s1.B; sense u.E at s2.B;");
    assert_eq!(taps(&d), right(&d, [["H1", "Q"], ["H2", "W"], ["H3", "E"]]));
}
