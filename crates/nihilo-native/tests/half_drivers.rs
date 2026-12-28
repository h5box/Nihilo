//! Gate drivers that tell the circuit of the mean over a period: what the mean says against the same
//! device switched edge by edge.

mod fake;

use nihilo_ir::{Design, Fidelity, NodeReport, SimReport};
use nihilo_native::{Image, RunOptions, Session, SessionOptions, run_scenario};
use std::path::PathBuf;

const PERIOD: f64 = 50e-6;

/// The first stage of `gate-driver/drv8323/test`, with nobody who counts edges.
fn stage(story: &str) -> (Design, Image) {
    let mut p = fake::project(&format!(
        "use passive, rig
device Bench {{
    net VBUS 24V
    net V3V3 3.3V
    net GND ground
    net FAULT
    stage: Stage
    stage.vbus -- VBUS
    stage.v3v3 -- V3V3
    stage.gnd -- GND
    stage.fault -- FAULT
    stage.idrive -- r1: Res(47k) -- r2: Res(22k) -- r3: Res(5.1k) -- GND
}}
scenario it for 6ms {{
    set stage.bench.volts 24V
    set stage.logic.volts 3.3V
    set stage.cmd.enable 1
    set stage.cmd.duty-a 55%
    set stage.cmd.duty-b 44%
    set stage.cmd.duty-c 50%
    at 1.5ms set stage.cmd.run 1
{story}
}}
"
    ));
    p.registry.add_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../registry/gate-driver/drv8323/test/packages"));
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    (d, image)
}

fn net(d: &Design, name: &str) -> usize {
    d.nets.iter().position(|n| n.name == name).unwrap_or_else(|| panic!("no net {name}: {:?}", names(d)))
}

fn names(d: &Design) -> Vec<&str> {
    d.nets.iter().map(|n| n.name.as_str()).collect()
}

const SEEN: [&str; 4] = ["stage.u.SOA", "stage.u.SOB", "stage.SHA", "FAULT"];

fn run(d: &Design, image: &Image, fidelity: Fidelity) -> SimReport {
    let waves = SEEN.iter().map(|n| net(d, n)).collect();
    let mut s = Session::start(image, d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
    let r = run_scenario(&mut s, d, &d.scenarios[0], &RunOptions { waves, ..Default::default() }).unwrap();
    println!("{fidelity:?}: {:.3} s", r.host_seconds);
    r
}

fn volts(d: &Design, r: &NodeReport, name: &str, at: f64) -> f64 {
    let points = &r.waves.iter().find(|w| w.net == net(d, name)).unwrap().points;
    points[..points.partition_point(|p| p.0 <= at)].last().unwrap().1
}

/// How often the voltage goes up through 12 V.
fn edges(d: &Design, r: &NodeReport, from: f64, to: f64) -> usize {
    let points = &r.waves.iter().find(|w| w.net == net(d, "stage.SHA")).unwrap().points;
    points.windows(2).filter(|w| w[1].0 >= from && w[1].0 < to && w[0].1 < 12.0 && w[1].1 >= 12.0).count()
}

fn close(what: &str, got: f64, want: f64, within: f64) {
    println!("{what}: {got:.6} for {want:.6}");
    assert!((got - want).abs() <= within, "{what}: {got} for {want}, {within} at most");
}

#[test]
fn the_mean_of_a_drv8323_is_that_of_its_edges() {
    let (d, image) = stage("    at 3.51ms set stage.cmd.duty-a 58%\n    at 3.51ms set stage.cmd.duty-b 40%");
    let [exact, fast] = [Fidelity::Exact, Fidelity::Fast].map(|f| run(&d, &image, f));
    let [exact, fast] = [&exact, &fast].map(|r| &r.nodes[0]);
    // Else nothing of this would be about the mean.
    assert_eq!(edges(&d, exact, 2e-3, 6e-3), 80);
    assert_eq!(edges(&d, fast, 2e-3, 6e-3), 0);
    // What firmware measures in the middle of the low side: 0.1 V are an ampere.
    for period in 50..119 {
        let at = f64::from(period) * PERIOD;
        for name in ["stage.u.SOA", "stage.u.SOB"] {
            let [want, got] = [exact, fast].map(|r| volts(&d, r, name, at));
            close(&format!("{name} after {period} periods"), got, want, 0.01);
        }
    }
    for (i, part) in d.parts.iter().enumerate() {
        let [want, got] = [exact, fast].map(|r| &r.parts[i]);
        let is = |names: &[&str]| names.iter().any(|n| part.path.starts_with(n));
        let chip = part.path == "stage.u";
        if chip || is(&["stage.q", "stage.motor", "stage.bench", "stage.rs"]) {
            close(&format!("A of {}", part.path), got.avg_amps, want.avg_amps, 0.04 * want.avg_amps + 0.015);
        }
        // It contains the ripple, which three coils in a star share.
        if is(&["stage.q"]) {
            close(&format!("A at most in {}", part.path), got.peak_amps, want.peak_amps, 0.08 * want.peak_amps + 0.15);
        }
        // The heat of the ripple in copper and in the supply is missing, as docs/LIMITS.md says.
        if chip || is(&["stage.q", "stage.rs"]) {
            close(&format!("W of {}", part.path), got.avg_watts, want.avg_watts, 0.06 * want.avg_watts + 2e-3);
        }
    }
}

#[test]
fn a_wire_that_touches_ends_the_mean() {
    let (d, image) = stage("    at 3.512ms set stage.short.closed 1");
    for fidelity in [Fidelity::Exact, Fidelity::Fast] {
        let r = run(&d, &image, fidelity);
        let fault = &r.nodes[0].waves.iter().find(|w| w.net == net(&d, "FAULT")).unwrap().points;
        let at = fault.iter().find(|p| p.0 > 2e-3 && p.1 < 1.0).map(|p| p.0);
        println!("{fidelity:?}: {at:?}");
        assert!(at.is_some_and(|t| t > 3.512e-3 && t < 3.512e-3 + 1.2 * PERIOD), "{at:?}");
    }
}

/// Edges tell of a new width when part of its period is over. What the bridge gave too little until then it gives in
/// the rest of that period: the current in the middle of the low side goes as with the pulses from the first one on.
#[test]
fn a_new_width_counts_from_its_period_on() {
    let (d, image) = stage("    at 3.51ms set stage.cmd.duty-a 58%\n    at 3.51ms set stage.cmd.duty-b 40%");
    let [exact, fast] = [Fidelity::Exact, Fidelity::Fast].map(|f| run(&d, &image, f));
    assert_eq!(edges(&d, &fast.nodes[0], 2e-3, 6e-3), 0);
    for period in 71..80 {
        for name in ["stage.u.SOA", "stage.u.SOB"] {
            let gone = |r: &SimReport| {
                let [before, after] = [70, period].map(|n| volts(&d, &r.nodes[0], name, f64::from(n) * PERIOD));
                after - before
            };
            // The first step is some 20 mV; a quarter of it was missing.
            close(&format!("{name} {} periods later", period - 70), gone(&fast), gone(&exact), 1e-3);
        }
    }
}

/// A timer may take a new width in the middle of the high side as well, so that a pulse has two unequal halves, and a current loop may ask for a
/// twentieth of a period behind a half. What the mean gave too much or too little until the edge that says so comes back later, by the edges
/// themselves if need be: left out, it was up to 2 V over a period, and a current of 10 A that nobody had asked for.
#[test]
fn a_width_that_jumps_loses_no_volts() {
    let jumps = [
        (3.525, "a", 85),
        (3.575, "a", 55),
        (4.2, "b", 5),
        (4.25, "b", 44),
        (4.8, "a", 90),
        (4.85, "a", 55),
        (5.425, "a", 15),
        (5.475, "a", 55),
    ];
    let story: String = jumps.iter().map(|(at, k, duty)| format!("    at {at}ms set stage.cmd.duty-{k} {duty}%\n")).collect();
    let (d, image) = stage(&story);
    let [exact, fast] = [Fidelity::Exact, Fidelity::Fast].map(|f| run(&d, &image, f));
    assert!(edges(&d, &fast.nodes[0], 2e-3, 6e-3) < 40);
    let off = |period: i32, name: &str| {
        let at = f64::from(period) * PERIOD;
        volts(&d, &fast.nodes[0], name, at) - volts(&d, &exact.nodes[0], name, at)
    };
    let all: Vec<_> = (60..119).map(|n| (n, off(n, "stage.u.SOA"), off(n, "stage.u.SOB"))).collect();
    all.iter().for_each(|(n, a, b)| println!("{n}: {:.1} {:.1} mV", a * 1e3, b * 1e3));
    // 0.1 V are an ampere. A jump is known at its edge, and firmware may read the current before it is made up for: so 0.4 A are missing at
    // the first reading behind some, and at 97 the low side is on for 2.5 us alone. From then on it is as with the pulses.
    let first = [71, 85, 97];
    assert!(all.iter().all(|(n, a, b)| first.contains(n) || a.abs().max(b.abs()) < 0.01), "{all:?}");
    assert!(all.iter().all(|(n, a, b)| *n == 97 || a.abs().max(b.abs()) < 0.05), "{all:?}");
}

/// A mean begins in the middle of a pulse, and just then the timer takes a longer one: the mean is over before a single edge has come. How far it is to the next
/// middle of the low side was known from an edge only, and the simulation died of a division by zero.
#[test]
fn the_first_mean_may_end_before_an_edge() {
    // The first is before any mean, and what the coil carries later is the same whenever it began.
    let mut want = None;
    for n in 0..12 {
        let at = 1.525 + 0.05 * f64::from(n);
        let (d, image) = stage(&format!("    at {at:.3}ms set stage.cmd.duty-a 90%"));
        let r = run(&d, &image, Fidelity::Fast);
        let amps = volts(&d, &r.nodes[0], "stage.u.SOA", 5.5e-3);
        close(&format!("from {at:.3} ms on"), amps, *want.get_or_insert(amps), 0.01);
    }
}

/// Whoever pulls ENABLE down to stop a motor may leave the pulses at the inputs as they are.
#[test]
fn a_stop_that_leaves_the_pulses_ends_the_mean() {
    let (d, image) = stage("    at 3.512ms set stage.cmd.enable 0\n    expect current stage.bench -5mA..5mA from 3.8ms");
    for fidelity in [Fidelity::Exact, Fidelity::Fast] {
        let r = run(&d, &image, fidelity);
        println!("{fidelity:?}: {:?}", r.checks);
        assert!(!r.checks.is_empty() && r.checks.iter().all(|c| c.passed), "{fidelity:?}: {:?}", r.checks);
        // The chip lets go of gates that are still closed, which it tells whoever designs with it.
        let told = r.nodes[0].log.iter().any(|l| l.text.contains("ENABLE has been low for 50 us and transistor"));
        assert!(told, "{fidelity:?}: {:?}", r.nodes[0].log);
    }
}

/// Pulses and ENABLE end in the same moment, as in an emergency stop: with nothing left that switches, the mean must
/// not go on driving the motor.
#[test]
fn an_emergency_stop_ends_the_mean() {
    for at in ["4ms", "4.013ms", "4.025ms"] {
        let (d, image) = stage(&format!(
            "    at {at} set stage.cmd.run 0
    at {at} set stage.cmd.enable 0
    expect current stage.motor 1A..3A from 3.7ms to 3.9ms
    expect current stage.motor ..50mA from 4.5ms"
        ));
        for fidelity in [Fidelity::Exact, Fidelity::Fast] {
            let r = run(&d, &image, fidelity);
            for c in &r.checks {
                println!("{at}: {} {}", c.text, c.measured);
            }
            assert!(r.checks.len() == 2 && r.passed, "{at}, {fidelity:?}");
        }
    }
}

/// Without pulses a current ends within microseconds, and whoever stops a motor measures it then. The amplifiers follow
/// it however rarely the driver looked at the supplies before.
#[test]
fn amplifiers_follow_a_current_that_ends() {
    let (d, image) = stage("    at 4.013ms set stage.cmd.run 0");
    let [exact, fast] = [Fidelity::Exact, Fidelity::Fast].map(|f| run(&d, &image, f));
    for k in 1..40 {
        let at = 4.013e-3 + f64::from(k) * 5e-6;
        // Beside the 2 us between two looks.
        let near = |r: &SimReport, name: &str| [at - 2e-6, at, at + 2e-6].map(|t| volts(&d, &r.nodes[0], name, t));
        for name in ["stage.u.SOA", "stage.u.SOB"] {
            let (got, want) = (near(&fast, name)[1], near(&exact, name));
            let least = want.iter().cloned().fold(f64::INFINITY, f64::min);
            let most = want.iter().cloned().fold(0.0, f64::max);
            println!("{name} {:.0} us later: {got:.4} for {least:.4}..{most:.4}", f64::from(k) * 5.0);
            assert!(got > least - 5e-3 && got < most + 5e-3, "{name} at {at}: {got} for {least}..{most}");
        }
    }
}

/// Pulses go on without ENABLE: the driver lets go of a gate that is on, and says so in both.
#[test]
fn a_gate_that_is_on_without_enable_is_told_of() {
    let (d, image) = stage("    at 4ms set stage.cmd.enable 0");
    for fidelity in [Fidelity::Exact, Fidelity::Fast] {
        let r = run(&d, &image, fidelity);
        let told: Vec<_> = r.nodes[0].log.iter().filter(|l| l.fault).map(|l| l.text.as_str()).collect();
        println!("{fidelity:?}: {told:#?}");
        assert!(told.iter().any(|m| m.contains("ENABLE has been low for 50 us")), "{told:#?}");
    }
}

/// The same transistors, shunts and windings behind a driver whose upper gates stand on capacitors that go up and down with the phases.
fn boots(story: &str) -> (Design, Image) {
    let leg = |x: &str| {
        let k = x.to_lowercase();
        format!(
            "    net PHASE_{x} amps 5A\n    net SHUNT_{x} amps 5A
    u.SH{x} -- PHASE_{x}
    q{k}h: Bsc014n06ns
    q{k}l: Bsc014n06ns
    q{k}h.D -- VBUS
    q{k}h.G -- u.GH{x}
    q{k}h.S -- PHASE_{x}
    q{k}l.D -- PHASE_{x}
    q{k}l.G -- u.GL{x}
    q{k}l.S -- SHUNT_{x}
    SHUNT_{x} -- rs{k}: Shunt -- GND
    net MOTOR_{x} amps 5A
    PHASE_{x} -- ri{k}: Shunt -- MOTOR_{x}
    u.BST{x} -- boot{k}: Cap(1uF, volts: 25V) {{ near u.BST{x} }} -- PHASE_{x}\n"
        )
    };
    let mut p = fake::project(&format!(
        "use passive, rig
use gate-driver/half-bridge
use transistor/mosfet
use world/bench-supply
device Bench {{
    net VBUS 24V
    net V12 12V
    net V3V3 3.3V
    net GND ground
    u: Drv8300d
    u.GVDD -- V12
    u.GND -- GND
    u.PAD -- GND
    VBUS -- cbus: Cap(10uF, volts: 50V) -- GND
{}{}{}
    harness {{
        bench: BenchSupply
        bench.P -- VBUS
        bench.N -- GND
        gates: BenchSupply
        gates.P -- V12
        gates.N -- GND
        logic: BenchSupply
        logic.P -- V3V3
        logic.N -- GND
        cmd: Commander
        cmd.VCC -- V3V3
        cmd.GND -- GND
        motor: Coils
        motor.U -- MOTOR_A
        motor.V -- MOTOR_B
        motor.W -- MOTOR_C
        cmd.INHA -- u.INHA
        cmd.INLA -- u.INLA
        cmd.INHB -- u.INHB
        cmd.INLB -- u.INLB
        cmd.INHC -- u.INHC
        cmd.INLC -- u.INLC
    }}
}}
scenario it for 20ms {{
    set bench.volts 24V
    set gates.volts 12V
    set logic.volts 3.3V
    set cmd.duty-a 55%
    set cmd.duty-b 44%
    set cmd.duty-c 50%
    at 1.5ms set cmd.run 1
{story}
}}
",
        leg("A"),
        leg("B"),
        leg("C")
    ));
    p.registry.add_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../registry/gate-driver/drv8323/test/packages"));
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    (d, image)
}

/// Into the motor, through 5 milliohm.
fn phase_amps(r: &NodeReport, k: usize, t: f64) -> f64 {
    (between(r, [2, 4][k], t) - between(r, k, t)) / 5e-3
}

const BOOTED: [&str; 5] = ["MOTOR_A", "MOTOR_B", "PHASE_A", "u.BSTA", "PHASE_B"];

fn run_booted(d: &Design, image: &Image) -> [SimReport; 2] {
    let at = |n: &str| d.nets.iter().position(|x| x.name == n).unwrap_or_else(|| panic!("no net {n}: {:?}", names(d)));
    [Fidelity::Exact, Fidelity::Fast].map(|fidelity| {
        let waves = BOOTED.iter().map(|n| at(n)).collect();
        let mut s = Session::start(image, d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
        let r = run_scenario(&mut s, d, &d.scenarios[0], &RunOptions { waves, ..Default::default() }).unwrap();
        println!("{fidelity:?}: {:.3} s", r.host_seconds);
        r
    })
}

/// How often the first phase goes up through 12 V.
fn ups(r: &NodeReport, from: f64) -> usize {
    r.waves[2].points.windows(2).filter(|w| w[1].0 >= from && w[0].1 < 12.0 && w[1].1 >= 12.0).count()
}

/// A wave has few points while little happens, and goes straight between them.
fn between(r: &NodeReport, k: usize, t: f64) -> f64 {
    let points = &r.waves[k].points;
    let n = points.partition_point(|p| p.0 <= t);
    let Some([a, b]) = points.get(n - 1..n + 1) else { return points[n - 1].1 };
    a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0)
}

/// A driver with floating supplies on capacitors takes the mean as well. The supplies stay as full as edge by edge, over more time than they would last without
/// their diodes, and currents and heat are the same.
#[test]
fn the_mean_of_a_driver_with_bootstrap_is_that_of_its_edges() {
    let (d, image) = boots("    at 8.01ms set cmd.duty-a 58%\n    at 8.01ms set cmd.duty-b 40%");
    let runs = run_booted(&d, &image);
    let [exact, fast] = runs.each_ref().map(|r| &r.nodes[0]);
    assert_eq!((ups(exact, 3e-3), ups(fast, 3e-3)), (340, 0));
    for period in 60..399 {
        let t = f64::from(period) * PERIOD;
        for k in 0..2 {
            close(&format!("A of phase {k} after {period} periods"), phase_amps(fast, k, t), phase_amps(exact, k, t), 0.08);
        }
        // The capacitor sags by 0.1 V in each period.
        let floats = |r: &NodeReport| between(r, 3, t) - between(r, 2, t);
        close(&format!("V of the floating supply after {period} periods"), floats(fast), floats(exact), 0.1);
    }
    for (i, part) in d.parts.iter().enumerate() {
        let [want, got] = [exact, fast].map(|r| &r.parts[i]);
        let is = |names: &[&str]| names.iter().any(|n| part.path.starts_with(n));
        if part.path == "u" || is(&["q", "motor", "bench", "gates", "rs"]) {
            close(&format!("A of {}", part.path), got.avg_amps, want.avg_amps, 0.04 * want.avg_amps + 0.015);
        }
        if part.path == "u" || is(&["q", "rs"]) {
            close(&format!("W of {}", part.path), got.avg_watts, want.avg_watts, 0.06 * want.avg_watts + 2e-3);
        }
    }
}

/// Where the pulses are not those of the mean the edges count again, and the capacitors are as full as they were. Widths that jump far, all six gates off
/// while amperes flow, and pulses again.
#[test]
fn a_driver_with_bootstrap_goes_back_to_its_edges() {
    let jumps = [(4.025, "a", 85), (4.075, "a", 55), (7.2, "b", 5), (7.25, "b", 44), (10.425, "a", 15), (10.475, "a", 55)];
    let mut story: String = jumps.iter().map(|(at, k, duty)| format!("    at {at}ms set cmd.duty-{k} {duty}%\n")).collect();
    story += "    at 14.013ms set cmd.run 0\n    at 15ms set cmd.run 1\n";
    let (d, image) = boots(&story);
    let runs = run_booted(&d, &image);
    let [exact, fast] = runs.each_ref().map(|r| &r.nodes[0]);
    assert!(ups(fast, 3e-3) < 280, "{} of {} edges are left", ups(fast, 3e-3), ups(exact, 3e-3));
    // Two readings behind a jump are off, as long as it has not been made up for, and while a current without pulses rings with the transistors. What is
    // made up for a period later is a little too much: meanwhile the coils have lost some of what was too much by themselves.
    let first = [81, 145, 146, 209, 281, 282, 283, 284];
    for period in 60..399 {
        let t = f64::from(period) * PERIOD;
        let within = if first.contains(&period) {
            0.5
        } else if (147..=148).contains(&period) {
            0.15
        } else {
            0.1
        };
        for k in 0..2 {
            close(&format!("A of phase {k} after {period} periods"), phase_amps(fast, k, t), phase_amps(exact, k, t), within);
        }
        let floats = |r: &NodeReport| between(r, 3, t) - between(r, 2, t);
        // When the edges come back in the middle of a pulse the gate is charged once more, 0.1 V of 1 uF.
        let within = if first.contains(&period) { 0.25 } else { 0.1 };
        close(&format!("V of the floating supply after {period} periods"), floats(fast), floats(exact), within);
    }
}
