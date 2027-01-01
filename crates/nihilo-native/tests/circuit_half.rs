//! Two transistors whose driver says how they switch, against the same two switched edge by edge.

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
#[allow(dead_code)]
mod switching;

use bench::*;
use device::*;
use nihilo_ir::ElementKind::*;
use nihilo_ir::{PartClass, PinKind};
use script::*;
use std::fmt::Write;
use switching::Deck;

/// A transistor for 60 V and 1.4 mOhm.
const FET: [(&str, f64); 10] = [
    ("vto", 3.6),
    ("kp", 400.0),
    ("lambda", 0.02),
    ("rds", 1.0e-3),
    ("cgs", 6.3e-9),
    ("cgd", 60e-12),
    ("cds", 1.4e-9),
    ("body_is", 1e-10),
    ("body_n", 1.1),
    ("body_rs", 1.5e-3),
];
const VOLTS: f64 = 11.0;
const HERTZ: f64 = 20e3;

#[derive(Clone, Copy, Debug)]
struct Case {
    on: [f64; 2],
    /// Behind the coil and 0.1 Ohm.
    against: f64,
    up: f64,
    down: f64,
    gate_ohms: f64,
}

fn half(c: &Case) -> Bench {
    half_at(24.0, c)
}

fn half_at(volts: f64, c: &Case) -> Bench {
    let mut b = Bench::new();
    b.supply("VM", volts).source("source", "VM", volts, 5e-3);
    b.capacitor("bulk", "VM", "GND", 470e-6);
    let pins: Vec<_> = ["VM", "GND", "SH", "GH", "GL", "VCP", "VGL"].map(|n| (pin(n, PinKind::Passive), Some(n))).into();
    let driver = b.modelled("drv", PartClass::Other, Some("VM"), 4.0, 3.0, &pins);
    let load = [("amps", 0.0), ("volts_min", 0.5)];
    b.inside(driver, "hd", Load, &["GH", "SH"], &load);
    b.inside(driver, "ld", Load, &["GL", "GND"], &load);
    b.inside(driver, "hu", Load, &["VCP", "GH"], &load);
    b.inside(driver, "lu", Load, &["VGL", "GL"], &load);
    b.supply("VCP", 35.0);
    b.outside("cp", Supply, &["VCP", "VM"], &[("volts", VOLTS), ("ohms", 0.1)]);
    b.supply("VGL", VOLTS).source("gl", "VGL", VOLTS, 0.1);
    for (name, at) in [("high", ["VM", "G1", "SH"]), ("low", ["SH", "G2", "S"])] {
        b.transistor(name, Nmos, &at, &FET);
    }
    b.resistor("rh", "GH", "G1", c.gate_ohms);
    b.resistor("rl", "GL", "G2", c.gate_ohms);
    b.resistor("shunt", "S", "GND", 1e-3);
    b.element("coil", Inductor, &["SH", "X"], &[("henries", 50e-6)]);
    b.outside("back", Supply, &["X", "GND"], &[("volts", c.against), ("ohms", 0.1)]);
    b
}

/// One transistor on or off at each edge, as a driver does it.
fn edges(d: &Device, c: &Case, until: f64) -> Script {
    let mut s = Script::default();
    edges_of(&mut s, d, c, until, "", |_| c.on);
    s
}

/// `on` says how long each one conducts in which period.
fn edges_of(s: &mut Script, d: &Device, c: &Case, until: f64, arm: &str, on: impl Fn(usize) -> [f64; 2]) {
    let mut go = |at: f64, side: usize, on: bool| {
        let [up, down] = [["drv.hu", "drv.hd"], ["drv.lu", "drv.ld"]][side];
        for (name, amps) in [(up, if on { c.up } else { 0.0 }), (down, if on { 0.0 } else { c.down })] {
            s.at(at, Change::Param { param: d.param(&format!("{name}{arm}.amps")), value: amps, until: 0.0, tuned: false });
        }
    };
    go(0.0, 0, false);
    go(0.0, 1, c.on[0] == 0.0);
    for n in 1..(until * HERTZ) as usize {
        let (start, period) = (n as f64 / HERTZ, 1.0 / HERTZ);
        let [high, low] = on(n);
        let (first, last) = ((1.0 - high) / 2.0 * period, low / 2.0 * period);
        if high > 0.0 {
            go(start + last, 1, false);
            go(start + first, 0, true);
            go(start + period - first, 0, false);
            go(start + period - last, 1, true);
        }
    }
}

/// A mean begins while amperes flow through a diode, and with long pauses between the pulses the middle lies far from where their
/// widths alone would have it. On the way there the current passes the bends of the mean.
#[test]
fn a_mean_begins_with_a_current() {
    for n in 0..60 {
        let [a, b, c] = [n % 5, n / 5 % 6, n / 30].map(f64::from);
        let (volts, on) = (5.0 + 2.0 * b, [0.118 + 0.21 * c, 0.396 - 0.3 * c]);
        let c = Case { on, against: -1.6 + 0.18 * a, up: 0.12, down: 0.24, ..BASE };
        let d = Device::of(&half_at(volts, &c));
        let [high, low] = ["drv.GH", "drv.GL"].map(|p| d.pin(p));
        let end = format!("{t} now {high}\n{t} volts {}\n{t} end\n", d.net("SH"), t = ps(8e-3));
        let run = d.run(&(held(&d, &c) + &format!("{} {}{end}", ps(1e-3), told(&c, high, low))), &["fast"]);
        let (amps, middle) = (run.numbers("now", 8_000_000_000)[2], run.volts()[0].1[0]);
        println!("{volts} V, {:.2} V, {on:?}: {amps:.3} A at {middle:.3} V", c.against);
        // It rests where the resistance behind the coil says.
        close("V", middle, c.against + 0.1 * amps, 1e-3);
    }
}

#[track_caller]
fn close(what: &str, got: f64, want: f64, off: f64) {
    assert!((got - want).abs() <= off, "{what}: {got:.6} instead of {want:.6}");
}

fn told(c: &Case, high: usize, low: usize) -> String {
    format!("half {high} {low} {HERTZ} {} {} {VOLTS} {} {} 0\n", c.on[0], c.on[1], c.up, c.down)
}

/// What the driver does once: it holds both gates low.
fn held(d: &Device, c: &Case) -> String {
    let hold = |name: &str| format!("0 param {} {:?} 0 0\n", d.param(&format!("{name}.amps")), c.down);
    ["drv.hd", "drv.ld"].map(hold).concat()
}

/// What a transistor bears is asked of one that opens slowly. Of a bridge that switches there is the heat of its channel in every width, and
/// of one that stands for the mean of its pulses nothing at all: its edges are not there.
#[test]
fn a_mean_does_not_say_what_its_transistors_bear() {
    let d = Device::of(&half(&BASE));
    let [high, low] = ["drv.GH", "drv.GL"].map(|p| d.pin(p));
    let end = format!("{} reset\n{t} strains\n{t} end\n", ps(1.5e-3), t = ps(4e-3));
    let mean = d.run(&(held(&d, &BASE) + &format!("{} {}{end}", ps(1e-3), told(&BASE, high, low))), &["fast"]);
    let switched = d.run(&(edges(&d, &BASE, 4e-3).text() + &end), &["exact"]);
    for part in ["high", "low"].map(|n| d.part(n)) {
        let joules = |r: &Run| r.answers("strain", part).iter().map(|(_, x)| x[1]).collect::<Vec<_>>();
        assert_eq!(joules(&mean), [0.0; 11]);
        // About 10 A, half of the time.
        let ohms = joules(&switched)[3] / 0.8e-3 * 2.0 / 100.0;
        assert!((1e-3..0.1).contains(&ohms), "{ohms} ohm");
    }
}

const DEAD: f64 = 200e-9 * HERTZ;
const BASE: Case = Case { on: [0.5 - DEAD, 0.5 - DEAD], against: 11.0, up: 0.26, down: 0.52, gate_ohms: 0.001 };

/// 24 V over what is in the way of the current through both, for as long as both gates are up.
#[test]
fn both_at_once() {
    let on = [
        ("vto", 2.0),
        ("kp", 400.0),
        ("rds", 1e-3),
        ("cgs", 20e-12),
        ("cgd", 1e-12),
        ("cds", 5e-12),
        ("body_is", 1e-10),
        ("body_n", 1.1),
        ("body_rs", 1e-3),
    ];
    for upper in [Nmos, Pmos] {
        let mut b = Bench::new();
        b.supply("VM", 24.0).source("source", "VM", 24.0, 50e-3);
        b.capacitor("bulk", "VM", "GND", 100e-6);
        let (idle, active) = if upper == Nmos { (0.0, 40.0) } else { (24.0, -20.0) };
        b.element("high", upper, &if upper == Nmos { ["T", "GH", "SH"] } else { ["SH", "GH", "T"] }, &on);
        b.element("low", Nmos, &["SH", "GL", "GND"], &on);
        b.resistor("way", "VM", "T", 0.5);
        // It flows into the middle all the time, and through one of them only.
        b.element("coil", Inductor, &["SH", "X"], &[("henries", 1e-3)]);
        b.outside("back", Supply, &["X", "GND"], &[("volts", 1.0), ("ohms", 1.0)]);
        b.outside("gh", Supply, &["GH", "GND"], &[("volts", idle), ("ohms", 1.0)]);
        b.outside("gl", Supply, &["GL", "GND"], &[("volts", 0.0), ("ohms", 1.0)]);
        let d = Device::of(&b);
        let mut s = Script::default();
        let mut go = |at: f64, name: &str, value: f64| {
            s.at(at, Change::Param { param: d.param(&format!("{name}.e.volts")), value, until: 0.0, tuned: false });
        };
        for n in 0..20 {
            let t = 1e-3 + f64::from(n) * 20e-6;
            go(t, "gh", active);
            go(t + 10e-6, "gl", 10.0);
            go(t + 10.34e-6, "gh", idle);
            go(t + 15e-6, "gl", 0.0);
        }
        let run = d.run(&(s.text() + &format!("{t} stats\n{t} end\n", t = ps(2e-3))), &["exact"]);
        let seen = run.part(d.part("high")).together;
        println!("{upper:?}: {seen:?}");
        assert_eq!((seen.times, seen.with), (20.0, d.part("low") as f64));
        assert_eq!(run.part(d.part("low")).together.times, 0.0, "it is told once");
        close("ns", seen.seconds * 1e9, 340.0, 5.0);
        close("A", seen.amps, 24.0 / 0.502, 0.6);
        // Both together are some milliohms.
        let ohms = seen.joules / (20.0 * 340e-9) / seen.amps.powi(2);
        assert!(ohms > 2e-3 && ohms < 8e-3, "{ohms}");
    }
}

/// Currents within 2 %, heat within 5 %, and what lies below 50 mA and 2.5 mW is not looked at.
#[test]
fn as_if_switched() {
    let cases = [
        BASE,
        Case { against: 10.0, ..BASE },
        Case { against: 14.0, ..BASE },
        // Without a mean current, and where one of the edges finds hardly any.
        Case { against: 12.0, ..BASE },
        Case { against: 11.8, ..BASE },
        Case { against: 12.4, ..BASE },
        Case { on: [0.2, 0.8 - 2.0 * DEAD], against: 3.0, ..BASE },
        Case { on: [0.9, 0.1 - 2.0 * DEAD], against: 20.0, ..BASE },
        Case { up: 1.0, down: 2.0, gate_ohms: 4.7, ..BASE },
        Case { on: [0.0, 1.0], against: 1.0, ..BASE },
    ];
    for c in cases {
        let d = Device::of(&half(&c));
        let (from, to) = (10e-3, 12e-3);
        let [high, low] = ["drv.GH", "drv.GL"].map(|p| d.pin(p));
        let (back, shunt) = (d.net("X"), d.net("S"));
        let ends = |script: &Script| {
            let asks = format!("{} reset\n{t} now {high}\n{t} volts {shunt}\n{t} stats\n{} end\n", ps(from), ps(to) + 1, t = ps(to));
            script.text() + &asks
        };
        let exact = d.run(&ends(&edges(&d, &c, to)), &["exact"]);
        assert_eq!(exact.error(), None);
        let text = ends(&Script::default()) + &held(&d, &c) + &format!("{} {}", ps(50e-6), told(&c, high, low));
        let fast = d.run(&text, &["fast"]);
        assert_eq!(fast.error(), None);
        assert_eq!(fast.answers("half", high)[0].1, [1.0], "it is accepted");
        assert_eq!(d.run(&text, &["fast", "slice=5", "move=7", "ask=3"]).lines, fast.lines);

        let mean = |r: &Run| (r.net(back).volt_seconds / (to - from) - c.against) / 0.1;
        let (want, got) = (mean(&exact), mean(&fast));
        close(&format!("{c:?}: A"), got, want, 0.02 * want.abs() + 0.05);
        let watts = |r: &Run, name| r.part(d.part(name)).joules / (to - from);
        for r in [&exact, &fast] {
            assert_eq!(r.part(d.part("high")).together.times, 0.0, "{c:?}: the pause is long enough");
        }
        for name in ["high", "low", "shunt"] {
            let (want, got) = (watts(&exact, name), watts(&fast, name));
            close(&format!("{c:?}: W in {name}"), got, want, 0.05 * want + 2.5e-3);
        }
        // A rating is held against the highest current. With the ripple it is a little more here.
        for name in ["high", "low"] {
            let [want, got] = [&exact, &fast].map(|r| r.part(d.part(name)));
            let [flows, shown] = [want, got].map(|p| p.coulombs / (to - from));
            close(&format!("{c:?}: A on the average in {name}"), shown, flows, 0.03 * flows + 0.05);
            assert!(got.peak_amps >= want.peak_amps - 0.02 && got.peak_amps < 1.1 * want.peak_amps + 1.2, "{c:?}: {got:?} {want:?}");
            close(&format!("{c:?}: V across {name}"), got.peak_volts, want.peak_volts, 0.9);
        }
        // In the middle of the lower one's pulse, where firmware measures.
        let now = &fast.answers("now", high)[0].1;
        close(&format!("{c:?}: V at the shunt"), now[4], exact.volts()[0].1[0], 0.02 * want.abs() * 1e-3 + 50e-6);
        assert!((now[1] * 1e-3 + now[4]).abs() < 1e-9, "{now:?}");
    }
}

/// The same against ngspice, with gates that are driven through 4.7 Ohm.
#[test]
fn as_the_referee_switches() {
    let c = Case { up: 0.0, down: 0.0, gate_ohms: 4.7, ..BASE };
    let (from, to) = (1e-3, 1.5e-3);
    let of = |name: &str| FET.iter().find(|(n, _)| *n == name).unwrap().1;
    let mut deck = Deck::new();
    deck.line(".options method=gear abstol=1e-9 vntol=1e-5\nVs s 0 24\nRs s vm 5m\nCb vm 0 470u ic=24\nLc sh x 50u ic=8.6\nRb x b 0.1\nVb b 0 11\nRshunt lo 0 1m");
    let (period, off, on) = (1.0 / HERTZ, (1.0 - c.on[0]) / 2.0, c.on[1] / 2.0);
    for (name, drain, source, edges) in
        [("h", "vm", "sh", [(off, VOLTS), (1.0 - off, 0.0)]), ("l", "sh", "lo", [(on, 0.0), (1.0 - on, VOLTS)])]
    {
        let first = VOLTS - edges[0].1;
        let mut wave = format!("0 {first}");
        for n in 0..(to * HERTZ).round() as usize {
            for (i, (at, volts)) in edges.iter().enumerate() {
                let t = (n as f64 + at) * period;
                let _ = write!(wave, "{}{t:.12e} {} {:.12e} {volts}", if i == 0 { "\n+ " } else { " " }, VOLTS - volts, t + 1e-10);
            }
        }
        deck.line(&format!("V{name} d{name} {source} PWL({wave})\nRg{name} d{name} g{name} {}", c.gate_ohms));
        deck.line(&format!("Vd{name} {drain} e{name} 0\nM{name} e{name} g{name} {source} {source} fet w=1 l=1"));
        deck.line(&format!(
            "D{name} {source} e{name} body\nCs{name} g{name} {source} {:e}\nCd{name} g{name} e{name} {:e}\nCo{name} e{name} {source} {:e}",
            of("cgs"),
            of("cgd"),
            of("cds")
        ));
    }
    deck.line(&format!(".model fet nmos(level=1 vto={} kp={} lambda={} rd={} is=1e-30)", of("vto"), of("kp"), of("lambda"), of("rds")));
    deck.line(&format!(".model body d(is={} n={} rs={})", of("body_is"), of("body_n"), of("body_rs")));
    deck.mean("i(Lc)", from, to).mean("v(vm,sh)*i(Vdh)", from, to).mean("v(sh,lo)*i(Vdl)", from, to);
    let Some(want) = deck.run("half", 2e-9, to) else { return };

    let d = Device::of(&half(&c));
    let [high, low] = ["drv.GH", "drv.GL"].map(|p| d.pin(p));
    let mut text = held(&d, &Case { down: 0.5, ..c }) + &format!("{} {}", ps(50e-6), told(&c, high, low));
    let _ = write!(text, "{} reset\n{t} now {high}\n{t} stats\n{} end\n", ps(10e-3), ps(12e-3) + 1, t = ps(12e-3));
    let r = d.run(&text, &["fast"]);
    assert_eq!(r.error(), None);
    close("A", r.answers("now", high)[0].1[1], want[0], 0.02 * want[0]);
    for (name, want) in ["high", "low"].into_iter().zip(&want[1..]) {
        close(&format!("W in {name}"), r.part(d.part(name)).joules / 2e-3, *want, 0.05 * want);
    }
}

/// As `half`, but what opens the upper gate is a capacitor on the middle, which a diode fills from the rail of the lower gate.
fn floating(c: &Case) -> Bench {
    let mut b = Bench::new();
    b.supply("VM", 24.0).source("source", "VM", 24.0, 5e-3);
    b.capacitor("bulk", "VM", "GND", 470e-6);
    let pins: Vec<_> = ["VM", "GND", "SH", "GH", "GL", "BOOT", "VGL"].map(|n| (pin(n, PinKind::Passive), Some(n))).into();
    let driver = b.modelled("drv", PartClass::Other, Some("VM"), 4.0, 3.0, &pins);
    let load = [("amps", 0.0), ("volts_min", 0.5)];
    b.inside(driver, "hd", Load, &["GH", "SH"], &load);
    b.inside(driver, "ld", Load, &["GL", "GND"], &load);
    b.inside(driver, "hu", Load, &["BOOT", "GH"], &load);
    b.inside(driver, "lu", Load, &["VGL", "GL"], &load);
    b.inside(driver, "q", Load, &["BOOT", "SH"], &[("amps", QUIET), ("volts_min", 0.5)]);
    b.supply("VGL", VOLTS).source("gl", "VGL", VOLTS, 0.1);
    b.element("fills", Diode, &["VGL", "BOOT"], &[("is", 1e-9), ("rs", 1.0), ("bv", 100.0)]);
    b.capacitor("boot", "BOOT", "SH", 1e-6);
    for (name, at) in [("high", ["VM", "G1", "SH"]), ("low", ["SH", "G2", "S"])] {
        b.element(name, Nmos, &at, &FET);
    }
    b.resistor("rh", "GH", "G1", c.gate_ohms);
    b.resistor("rl", "GL", "G2", c.gate_ohms);
    b.resistor("shunt", "S", "GND", 1e-3);
    b.element("coil", Inductor, &["SH", "X"], &[("henries", 50e-6)]);
    b.outside("back", Supply, &["X", "GND"], &[("volts", c.against), ("ohms", 0.1)]);
    b
}

/// What the driver takes from the floating supply for itself, A.
const QUIET: f64 = 2e-3;

/// The supply of the upper gate goes up and down with the middle, and is filled only while the lower transistor conducts. On the mean it lies on the mean
/// of the middle, where a diode that knew nothing of the pulses would never conduct again, and the supply would be empty after some milliseconds.
#[test]
fn a_floating_supply_is_filled_while_the_lower_one_conducts() {
    let cases = [
        BASE,
        Case { on: [0.2, 0.8 - 2.0 * DEAD], against: 3.0, ..BASE },
        Case { on: [0.9, 0.1 - 2.0 * DEAD], against: 20.0, ..BASE },
        Case { against: 14.0, ..BASE },
    ];
    let of = |name: &str| FET.iter().find(|(n, _)| *n == name).unwrap().1;
    for c in cases {
        let d = Device::of(&floating(&c));
        let (from, to) = (20e-3, 22e-3);
        let [high, low] = ["drv.GH", "drv.GL"].map(|p| d.pin(p));
        let (back, boot, middle) = (d.net("X"), d.net("BOOT"), d.net("SH"));
        let ends = |script: &Script| script.text() + &format!("{} reset\n{t} stats\n{} end\n", ps(from), ps(to) + 1, t = ps(to));
        let exact = d.run(&ends(&edges(&d, &c, to)), &["exact"]);
        assert_eq!(exact.error(), None);
        // The gate is filled once in each period, and its side towards the drain sees all of the supply.
        let gate = (of("cgs") + of("cgd")) * VOLTS + of("cgd") * 24.0;
        let takes = QUIET + gate * HERTZ;
        let begins = format!("{b} param {} {takes:?} 0 0\n{b} {}", d.param("drv.q.amps"), told(&c, high, low), b = ps(1e-3));
        // Both have been switched edge by edge before, or nothing would have filled it.
        let text = ends(&edges(&d, &c, 1e-3)) + &format!("{} param {} 0.0 0 0\n", ps(1e-3), d.param("drv.hu.amps"));
        let text = text + &format!("{} param {} 0.0 0 0\n", ps(1e-3), d.param("drv.lu.amps")) + &begins;
        let hold = |name: &str| format!("{} param {} {:?} 0 0\n", ps(1e-3), d.param(&format!("{name}.amps")), c.down);
        let fast = d.run(&(text + &["drv.hd", "drv.ld"].map(hold).concat()), &["fast"]);
        assert_eq!(fast.error(), None);
        assert_eq!(fast.answers("half", high)[0].1, [1.0], "it is accepted");

        let volts = |r: &Run, n: usize| r.net(n).volt_seconds / (to - from);
        let floats = |r: &Run| volts(r, boot) - volts(r, middle);
        let mean = |r: &Run| (volts(r, back) - c.against) / 0.1;
        // All that is taken comes back through the diode within the share of the lower one, at 25 C, and the middle is as much below ground as that
        // one drops. While neither conducts a current out of the middle goes through the diode of the lower one, and fills it higher.
        let amps = takes / c.on[1];
        let ohms = of("rds") + 1.0 / (of("kp") * (VOLTS - of("vto")));
        let filled = VOLTS - 0.02569 * (amps / 1e-9).ln() - amps + ohms * mean(&fast);
        println!("{c:?}: {:.3} V edge by edge, {:.3} V on the mean, {filled:.3} V by the formula", floats(&exact), floats(&fast));
        // What the gate takes at once is 71 mV of 1 uF.
        close("V of the floating supply", floats(&fast), floats(&exact), 0.1);
        if mean(&fast) < -10.0 {
            close("V by the formula", floats(&fast), filled, 0.02);
        } else {
            assert!(floats(&fast) > filled - 0.02);
        }
        close("A", mean(&fast), mean(&exact), 0.02 * mean(&exact).abs() + 0.05);
        let watts = |r: &Run, name| r.part(d.part(name)).joules / (to - from);
        close("W in the diode", watts(&fast, "fills"), watts(&exact, "fills"), 0.1 * watts(&exact, "fills"));
        let backwards = |r: &Run| r.part(d.part("fills")).peak_volts;
        close("V backwards", backwards(&fast), backwards(&exact), 1.0);
    }
}

const ARMS: [&str; 3] = ["u", "v", "w"];

/// Three such pairs with a motor between them.
fn three(c: &Case) -> Bench {
    three_to(c, ["SHu", "SHv", "SHw"])
}

/// The same with the motor somewhere else.
fn three_to(c: &Case, motor_at: [&str; 3]) -> Bench {
    with_motor(bridges(c), motor_at)
}

fn bridges(c: &Case) -> Bench {
    let mut b = Bench::new();
    b.supply("VM", 24.0).source("source", "VM", 24.0, 5e-3);
    b.capacitor("bulk", "VM", "GND", 470e-6);
    b.supply("VCP", 35.0);
    b.outside("cp", Supply, &["VCP", "VM"], &[("volts", VOLTS), ("ohms", 0.1)]);
    b.supply("VGL", VOLTS).source("gl", "VGL", VOLTS, 0.1);
    let nets: Vec<String> = ARMS.iter().flat_map(|x| ["SH", "GH", "GL"].map(|n| format!("{n}{x}"))).collect();
    let all = ["VM", "GND", "VCP", "VGL"].into_iter().chain(nets.iter().map(String::as_str));
    let pins: Vec<_> = all.map(|n| (pin(n, PinKind::Passive), Some(n))).collect();
    let driver = b.modelled("drv", PartClass::Other, Some("VM"), 4.0, 3.0, &pins);
    let load = [("amps", 0.0), ("volts_min", 0.5)];
    for x in ARMS {
        let [sh, gh, gl, high, low, source] = ["SH", "GH", "GL", "HG", "LG", "S"].map(|n| format!("{n}{x}"));
        b.inside(driver, &format!("hd{x}"), Load, &[&gh, &sh], &load);
        b.inside(driver, &format!("ld{x}"), Load, &[&gl, "GND"], &load);
        b.inside(driver, &format!("hu{x}"), Load, &["VCP", &gh], &load);
        b.inside(driver, &format!("lu{x}"), Load, &["VGL", &gl], &load);
        b.element(&format!("high{x}"), Nmos, &["VM", &high, &sh], &FET);
        b.element(&format!("low{x}"), Nmos, &[&sh, &low, &source], &FET);
        b.resistor(&format!("rh{x}"), &gh, &high, c.gate_ohms);
        b.resistor(&format!("rl{x}"), &gl, &low, c.gate_ohms);
        b.resistor(&format!("shunt{x}"), &source, "GND", 1e-3);
    }
    b
}

fn with_motor(mut b: Bench, at: [&str; 3]) -> Bench {
    let motor = [("ohms", 0.1), ("henries", 50e-6), ("kt", 0.05), ("poles", 14.0)];
    b.element("motor", Pmsm, &at, &motor);
    b
}

/// A motor made of its coils, as packages write one: the iron beside each coil is a resistor to an edge.
fn with_coils(mut b: Bench, at: [&str; 3]) -> Bench {
    for (x, from) in ARMS.iter().zip(at) {
        let end = format!("end{x}");
        b.element(&format!("coil{x}"), Inductor, &[from, &end], &[("henries", 50e-6)]);
        b.resistor(&format!("iron{x}"), from, &end, 150.0);
        b.outside(&format!("back{x}"), Supply, &[&end, "star"], &[("volts", 0.0), ("ohms", 0.1)]);
    }
    b
}

/// The ripple of each phase depends on what the other two do. The heat of the ripple in copper is
/// what docs/LIMITS.md says is missing, so the motor's is not compared.
#[test]
fn three_pairs_and_a_motor() {
    as_three_that_switch(three, [0.06, 0.01, -0.07]);
}

const NO: [(&str, f64); 3] = [("ron", 0.1), ("roff", 100e6), ("closed", 1.0)];
const NC: [(&str, f64); 3] = [("ron", 0.1), ("roff", 100e6), ("closed", 0.0)];

/// Two relays between the bridges and the motor, which short the motor when they fall back. One of them may weld.
fn with_relays(c: &Case) -> Bench {
    relays(three_to(c, ["Mu", "SHv", "Mw"]))
}

fn relays(mut b: Bench) -> Bench {
    for x in ["u", "w"] {
        let (motor, bridge) = (format!("M{x}"), format!("SH{x}"));
        b.element(&format!("no{x}"), Switch, &[&motor, &bridge], &NO);
        b.element(&format!("nc{x}"), Switch, &[&motor, "SHv"], &NC);
    }
    b.element("welded", Switch, &["SHu", "Mu"], &NC);
    b
}

/// The same with wires that may touch, one past the relay and one from the motor to ground. They ring at every edge, which
/// takes long where each edge is calculated.
fn with_wires(c: &Case) -> Bench {
    let mut b = with_relays(c);
    for (name, from, to) in [("past", "SHu", "Mu"), ("bare", "Mu", "GND")] {
        let end = format!("{name}_end");
        b.element(&format!("{name}_wire"), Inductor, &[from, &end], &[("henries", 0.5e-6)]);
        b.element(name, Switch, &[&end, to], &[("ron", 5e-3), ("roff", 1e9), ("closed", 0.0)]);
    }
    b
}

#[test]
fn a_motor_behind_contacts() {
    as_three_that_switch(with_relays, [0.06, 0.01, -0.07]);
    // So little that the ripple decides whether a current changes its sign, and with it what the dead times take.
    as_three_that_switch(|c| relays(with_coils(bridges(c), ["Mu", "SHv", "Mw"])), [0.012, -0.006, -0.006]);
    // A contact that is closed is its resistance.
    let c = BASE;
    let currents = |b: &Bench| {
        let d = Device::of(b);
        let mut text = String::new();
        let pins = ARMS.map(|x| ["GH", "GL"].map(|n| d.pin(&format!("drv.{n}{x}"))));
        for (more, [high, low]) in [0.06, 0.01, -0.07].into_iter().zip(pins) {
            text += &format!("{} {}", ps(50e-6), told(&Case { on: [0.5 - DEAD + more, 0.5 - DEAD - more], ..c }, high, low));
        }
        pins.iter().for_each(|[high, _]| text += &format!("{} now {high}\n", ps(3e-3)));
        let r = d.run(&(text + &format!("{} end\n", ps(3e-3) + 1)), &["fast"]);
        assert_eq!(r.error(), None);
        pins.map(|[high, _]| (r.answers("half", high)[0].1[0], r.answers("now", high)[0].1[1]))
    };
    let mut plain = three_to(&c, ["Mu", "SHv", "Mw"]);
    plain.resistor("nou", "Mu", "SHu", 0.1);
    plain.resistor("now", "Mw", "SHw", 0.1);
    for (got, want) in currents(&with_wires(&c)).into_iter().zip(currents(&plain)) {
        assert_eq!((got.0, want.0), (1.0, 1.0));
        close("A behind a contact", got.1, want.1, 1e-3 * want.1.abs() + 1e-3);
    }
}

/// A contact that opens, one that has welded beside it, and one that joins two phases, while the bridge is told its shares
/// again and again.
#[test]
fn contacts_that_move() {
    let c = BASE;
    let d = Device::of(&with_wires(&c));
    let pins = ARMS.map(|x| ["GH", "GL"].map(|n| d.pin(&format!("drv.{n}{x}"))));
    let set = |name: &str, closed: f64, at: f64| format!("{} param {} {closed:?} 0 0\n", ps(at), d.param(&format!("{name}.e.closed")));
    let all = |at: f64| pins.map(|[high, low]| format!("{} {}", ps(at), told(&c, high, low))).concat();
    let mut text = String::new();
    for x in ARMS {
        for name in ["hd", "ld"] {
            text += &format!("0 param {} {:?} 0 0\n", d.param(&format!("drv.{name}{x}.amps")), c.down);
        }
    }
    let steps =
        [set("nou", 0.0, 0.2e-3), set("welded", 1.0, 0.3e-3), set("ncw", 1.0, 0.4e-3), set("ncw", 0.0, 0.5e-3), set("bare", 1.0, 0.6e-3)];
    text += &all(0.1e-3);
    for (i, step) in steps.iter().enumerate() {
        text += step;
        text += &all((i + 2) as f64 * 0.1e-3 + 0.05e-3);
    }
    let r = d.run(&(text + &format!("{} end\n", ps(0.7e-3))), &["fast"]);
    assert_eq!(r.error(), None);
    let said = pins.map(|[high, _]| r.answers("half", high).iter().map(|a| a.1[0]).collect::<Vec<_>>());
    assert_eq!(said, [vec![1.0, 0.0, 1.0, 1.0, 1.0, 0.0], vec![1.0, 1.0, 1.0, 0.0, 1.0, 1.0], vec![1.0, 1.0, 1.0, 0.0, 1.0, 1.0]]);
}

fn as_three_that_switch(bench: fn(&Case) -> Bench, more: [f64; 3]) {
    let on = more.map(|more| [0.5 - DEAD + more, 0.5 - DEAD - more]);
    let c = BASE;
    let d = Device::of(&bench(&c));
    let (from, to) = (6e-3, 8e-3);
    let mut script = Script::default();
    let mut text = String::new();
    for (x, on) in ARMS.iter().zip(on) {
        edges_of(&mut script, &d, &c, to, x, |_| on);
        for name in ["hd", "ld"] {
            text += &format!("0 param {} {:?} 0 0\n", d.param(&format!("drv.{name}{x}.amps")), c.down);
        }
    }
    let pins = ARMS.map(|x| ["GH", "GL"].map(|n| d.pin(&format!("drv.{n}{x}"))));
    for (on, [high, low]) in on.into_iter().zip(pins) {
        text += &format!("{} {}", ps(50e-6), told(&Case { on, ..c }, high, low));
    }
    let mut asks = format!("{} reset\n", ps(from));
    for [high, _] in pins {
        asks += &format!("{} now {high}\n", ps(to));
    }
    for x in ARMS {
        asks += &format!("{} volts {}\n", ps(to), d.net(&format!("S{x}")));
    }
    asks += &format!("{} stats\n{} end\n", ps(to), ps(to) + 1);
    let exact = d.run(&(script.text() + &asks), &["exact"]);
    let fast = d.run(&(text.clone() + &asks), &["fast"]);
    assert_eq!((exact.error(), fast.error()), (None, None));
    assert_eq!(d.run(&(text + &asks), &["fast", "slice=5", "move=7", "ask=3"]).lines, fast.lines);
    for (n, x) in ARMS.iter().enumerate() {
        // In the middle of the lower one's pulse, as firmware measures it.
        let (want, got) = (-exact.volts()[n].1[0] / 1e-3, fast.answers("now", pins[n][0])[0].1[1]);
        close(&format!("A in {x}"), got, want, 0.02 * want.abs() + 0.05);
        for name in ["high", "low", "shunt"] {
            let [want, got] = [&exact, &fast].map(|r| r.part(d.part(&format!("{name}{x}"))).joules / (to - from));
            close(&format!("W in {name}{x}"), got, want, 0.05 * want + 2.5e-3);
        }
    }
}

/// Firmware that regulates a current gives other shares in every period, and measures in the middle
/// of the lower one's pulse.
#[test]
fn other_shares_in_every_period() {
    in_every_period(0.05, 15.0, 20.0);
}

/// One that holds its current changes them by a count of its timer or two, which the coil hardly notices.
#[test]
fn hardly_other_shares_in_every_period() {
    in_every_period(0.0005, 0.5, 12.0);
}

/// The shares swing by so much, and that makes at least so many amperes. For a period there are no more steps than that.
#[track_caller]
fn in_every_period(swing: f64, least: f64, steps: f64) {
    let c = BASE;
    let d = Device::of(&half(&c));
    let [high, low] = ["drv.GH", "drv.GL"].map(|p| d.pin(p));
    let shunt = d.net("S");
    let on = |n: usize| {
        let more = swing * (2.0 * std::f64::consts::PI * n as f64 / 80.0).sin();
        [0.5 - DEAD + more, 0.5 - DEAD - more]
    };
    let last = 320;
    let mut switched = Script::default();
    edges_of(&mut switched, &d, &c, (last + 1) as f64 / HERTZ, "", on);
    let mut exact = switched.text();
    let mut even = held(&d, &c);
    for n in 1..last {
        let t = ps(n as f64 / HERTZ);
        exact += &format!("{t} volts {shunt}\n");
        even += &format!("{t} now {high}\n{t} {}", told(&Case { on: on(n), ..c }, high, low));
    }
    let end = format!("{t} stats\n{t} end\n", t = ps(last as f64 / HERTZ));
    let (exact, fast) = (d.run(&(exact + &end), &["exact"]), d.run(&(even + &end), &["fast", "time"]));
    assert_eq!((exact.error(), fast.error()), (None, None));
    let (want, got) = (exact.volts(), fast.answers("now", high));
    let mut most = 0f64;
    for n in 160..last - 1 {
        let amps = -want[n].1[0] / 1e-3;
        most = most.max(amps.abs());
        close(&format!("A in period {n}"), got[n].1[1], amps, 0.02 * amps.abs() + 0.1);
    }
    assert!(most > least, "{most} A at most");
    let solves = fast.time().solves / last as f64;
    println!("{most} A at most, {solves} steps in a period");
    assert!(solves < steps, "{solves} steps in a period");
}

/// Whoever cannot be told the mean is told so, and nothing has changed then.
#[test]
fn what_has_to_be_switched() {
    let c = BASE;
    let answer = |b: &Bench, c: &Case, way: &str| {
        let d = Device::of(b);
        let [high, low] = ["drv.GH", "drv.GL"].map(|p| d.pin(p));
        let r =
            d.run(&(held(&d, c) + &format!("{} {}{} now {high}\n{} end\n", ps(1e-3), told(c, high, low), ps(1.1e-3), ps(1.2e-3))), &[way]);
        assert_eq!(r.error(), None);
        let (said, even) = (r.answers("half", high)[0].1[0], r.answers("now", high)[0].1[0]);
        assert_eq!(said, even);
        said == 1.0
    };
    assert!(answer(&half(&c), &c, "fast"));
    assert!(!answer(&half(&c), &c, "exact"));
    // Both would conduct for a while: 95 ns to close and to open, and 40 ns between.
    let slow = Case { up: 5.0, down: 0.2, on: [0.5 - 0.2 * DEAD, 0.5 - 0.2 * DEAD], ..c };
    assert!(!answer(&half(&slow), &slow, "fast"));
    let alone = Case { on: [0.0, 0.5], ..c };
    assert!(!answer(&half(&alone), &alone, "fast"));
    let with = |change: fn(&mut Bench)| {
        let mut b = half(&c);
        change(&mut b);
        answer(&b, &c, "fast")
    };
    assert!(with(|b| _ = b.resistor("bleeder", "G2", "GND", 10e3)));
    // A wire that may touch the middle, and one that does; and somebody who counts its edges.
    fn wire(b: &mut Bench, closed: f64) {
        b.element("wire", Inductor, &["SH", "W"], &[("henries", 2e-6)]);
        b.element("touch", Switch, &["W", "GND"], &[("ron", 5e-3), ("roff", 1e9), ("closed", closed)]);
    }
    assert!(with(|b| wire(b, 0.0)));
    assert!(!with(|b| wire(b, 1.0)));
    fn touch(b: &mut Bench, closed: f64) {
        b.element("touch", Switch, &["SH", "GND"], &[("ron", 5e-3), ("roff", 1e9), ("closed", closed)]);
    }
    assert!(with(|b| touch(b, 0.0)));
    assert!(!with(|b| touch(b, 1.0)));
    // The same with the losses that a wire has at high frequencies.
    fn lossy(b: &mut Bench, closed: f64) {
        wire(b, closed);
        b.resistor("skin", "SH", "W", 10e3);
    }
    assert!(with(|b| lossy(b, 0.0)));
    assert!(!with(|b| lossy(b, 1.0)));
    // The other end of a wire that may touch two middles: here the contact comes first.
    fn end_of_wire(b: &mut Bench, closed: f64) {
        b.element("touch", Switch, &["W", "SH"], &[("ron", 5e-3), ("roff", 1e9), ("closed", closed)]);
        b.element("wire", Inductor, &["W", "GND"], &[("henries", 0.5e-6)]);
    }
    assert!(with(|b| end_of_wire(b, 0.0)));
    assert!(!with(|b| end_of_wire(b, 1.0)));
    assert!(!with(|b| _ = b.element("second", Inductor, &["SH", "GND"], &[("henries", 50e-6)])));
    assert!(!with(|b| _ = b.modelled("counter", PartClass::Other, None, 4.0, 3.0, &[(pin("X", PinKind::Input), Some("SH"))])));
    assert!(!with(|b| _ = b.element("faster", Diode, &["G1", "GH"], &[("is", 1e-9)])));
    assert!(!with(|b| _ = b.capacitor("slower", "G1", "SH", 1e-9)));
    assert!(!with(|b| _ = b.capacitor("bootstrap", "SH", "VCP", 100e-9)));
    assert!(!with(|b| _ = b.element("second", Nmos, &["VM", "G1", "SH"], &FET)));
    assert!(!with(|b| {
        b.resistor("snubs", "SH", "Y", 2.2);
        b.capacitor("snubber", "Y", "GND", 1e-9);
    }));
}

/// A resistor takes from the middle what the coil does not have, and Newton's method, which starts with the current of the
/// coil, has a long way to go over the bends of the mean. The voltage of the middle against that of the edges.
#[test]
fn a_load_beside_the_coil() {
    for (n, ohms) in [0.5, 1.0, 2.0, 3.0].into_iter().enumerate() {
        let c = Case { on: [0.5 - DEAD - 0.02 * n as f64, 0.5 - DEAD + 0.02 * n as f64], ..BASE };
        let mut b = half(&c);
        b.resistor("load", "SH", "GND", ohms);
        let d = Device::of(&b);
        let [high, low] = ["drv.GH", "drv.GL"].map(|p| d.pin(p));
        let (middle, end) = (d.net("SH"), format!("{} end\n", ps(1.3e-3)));
        // Four periods.
        let looks: String = (0..2000).map(|n| format!("{} volts {middle}\n", ps(1.05005e-3 + 0.1e-6 * f64::from(n)))).collect();
        let mean = d.run(&(held(&d, &c) + &format!("{} {}{looks}{end}", ps(0.05e-3), told(&c, high, low))), &["fast", "time"]);
        let switched = edges(&d, &c, 1.3e-3).text() + &looks;
        let mut lines: Vec<&str> = switched.lines().collect();
        lines.sort_by_key(|l| l.split(' ').next().unwrap().parse::<u64>().unwrap());
        let switched = d.run(&(lines.join("\n") + "\n" + &end), &["exact"]);
        assert_eq!((mean.error(), switched.error()), (None, None));
        let [got, want] = [&mean, &switched].map(|r| r.volts().iter().map(|v| v.1[0]).sum::<f64>() / 2000.0);
        println!("{ohms} Ohm: {got:.4} V for {want:.4} V, {} solves", mean.time().solves);
        close(&format!("V at {ohms} Ohm"), got, want, 0.1);
        assert!(mean.time().solves < 1000.0, "{} solves", mean.time().solves);
    }
}

/// What the magnets of a motor induce comes from its model in steps of 10 us. The circuit goes on
/// over them and does not begin anew at each.
#[test]
fn stairs_behind_a_coil() {
    on_stairs(7.0, 2.0, 0.0, 8.0);
}

/// A joint of a robot turns slowly: each stair is a millivolt or two, and the current has no corner that anybody sees.
#[test]
fn low_stairs_behind_a_coil() {
    on_stairs(0.1, 0.05, 0.0, 3.0);
}

/// Beside it a chip takes a little more or less every time, from a capacitor that holds the supply.
#[test]
fn low_stairs_and_a_load_that_varies() {
    on_stairs(0.1, 0.05, 0.3e-3, 6.0);
}

/// The induced voltage swings by `swing`, and that makes at least so many volts at the shunt. A load on the supply
/// changes by `amps` every time. For each stair there are no more steps than that.
#[track_caller]
fn on_stairs(swing: f64, least: f64, amps: f64, steps_of_each: f64) {
    let mut b = Bench::new();
    b.supply("VM", 24.0).source("source", "VM", 24.0, 5e-3);
    b.capacitor("bulk", "VM", "GND", 10e-6);
    let pins: Vec<_> = ["VM", "OUT"].map(|n| (pin(n, PinKind::Passive), Some(n))).into();
    let motor = b.modelled("motor", PartClass::Other, Some("VM"), 4.0, 3.0, &pins);
    b.inside(motor, "l", Inductor, &["VM", ".a"], &[("henries", 28.6e-6)]);
    b.inside(motor, "iron", Resistor, &["VM", ".a"], &[("ohms", 150.0)]);
    b.inside(motor, "e", Supply, &[".a", "OUT"], &[("volts", 24.0), ("ohms", 0.05)]);
    b.inside(motor, "own", Load, &["VM", "OUT"], &[("amps", 2e-3), ("volts_min", 0.5)]);
    b.resistor("shunt", "OUT", "GND", 0.1);
    b.capacitor("filter", "OUT", "GND", 100e-9);
    let d = Device::of(&b);
    let (volts, own, out) = (d.param("motor.e.volts"), d.param("motor.own.amps"), d.net("OUT"));
    let mut text = String::new();
    let steps = 700;
    for n in 0..steps {
        let t = f64::from(n) * 10e-6;
        let induced = 24.0 - swing / 7.0 + swing * (2.0 * std::f64::consts::PI * 280.0 * t).sin();
        if amps > 0.0 {
            text += &format!("{} param {own} {:?} 0 1\n", ps(t), 2e-3 + amps * f64::from(n % 3));
        }
        text += &format!("{} param {volts} {induced:?} 0 1\n{} volts {out}\n", ps(t), ps(t + 9.9e-6));
    }
    text += &format!("{t} stats\n{t} end\n", t = ps(f64::from(steps) * 10e-6));
    let (exact, fast) = (d.run(&text, &["exact"]), d.run(&text, &["fast", "time"]));
    assert_eq!((exact.error(), fast.error()), (None, None));
    let mut most = 0f64;
    for ((t, want), (_, got)) in exact.volts().iter().zip(fast.volts()) {
        most = most.max(want[0].abs());
        close(&format!("V at {t}"), got[0], want[0], 5e-3f64.min(0.02 * least));
    }
    assert!(most > least, "{most} V at most");
    let watts = |r: &Run| r.part(motor).joules;
    close("J in the motor", watts(&fast), watts(&exact), 0.01 * watts(&exact));
    let solves = fast.time().solves / f64::from(steps);
    println!("{solves:.1} steps for each");
    assert!(solves < steps_of_each, "{solves} steps for each");
}
