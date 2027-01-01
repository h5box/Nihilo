//! A long thin cable between a battery and a load that comes and goes. The referee knows both of its
//! wires, each with its resistance and half of the inductance, and so also the shift of the ground.

mod machines;

use machines::{cut, made, written};
use nihilo_ir::machine::MachineAction;
use nihilo_ir::{Action, Fidelity, Strain};
use nihilo_native::RunOptions;
use std::process::Command;

const FEED: &str = "use connector/header, world/bench-supply
device Feed {
    net V12 12V
    net GND ground
    out: Header4
    out.P1 -- V12
    out.P4 -- GND
    harness {
        bench: BenchSupply
        bench.P -- V12
        bench.N -- GND
    }
    limits { supply-current 5A }
}
";
/// Its capacitor is an ideal one, or the referee would have to know how those of ceramics fade.
const DRAIN: &str = "use connector/header, world/bench-supply, world/bench-load
part Reservoir {
    class harness
    pin 1 P passive
    pin 2 N passive
    model { capacitor c P N farads 10uF esr 20mohm }
}
device Drain {
    net V12 12V
    net GND ground
    in: Header4
    in.P1 -- V12
    in.P4 -- GND
    harness {
        bench: BenchSupply
        bench.P -- V12
        bench.N -- GND
        c: Reservoir
        c.P -- V12
        c.N -- GND
        load: BenchLoad
        load.P -- V12
        load.N -- GND
    }
    limits { supply-current 2A }
}
";
const MACHINE: &str = "use feed, drain
machine Long {
    feed: Feed
    drain: Drain { without bench }
    cable lead from feed/out to drain/in {
        length 2000mm
        gauge 24
        wire P1 to P1
        wire P4 to P4
    }
    limits { cable-drop 10% }
}
scenario loaded for 1ms {
    at 0ms set feed/bench.volts 12V
}
";

/// Volts at the load against its own ground, at these times, and the most that its ground wire loses in its resistance, over 1 us.
fn referee(ohms: f64, henries: f64, damping: f64, times: &[f64], stop: f64) -> Option<(Vec<f64>, f64)> {
    let mut text = String::from("* cable\nVs s 0 PWL(0 0 1n 12)\nRs s a 0.05\n");
    for (name, from, to) in [("p", "a", "b"), ("n", "g", "0")] {
        text +=
            &format!("R{name} {from} m{name} {ohms}\nL{name} m{name} {to} {}\nRz{name} m{name} {to} {}\n", henries / 2.0, damping / 2.0);
    }
    text += "Rc b k 0.02\nC k g 10u IC=0\n";
    text += "Iload b g PWL(0 0 400u 0 400.01u 2 700u 2 700.01u 0)\n.options reltol=1e-5\n";
    text += &format!(
        ".tran 100n {stop} 0 100n UIC\n.control\nrun\nset wr_singlescale\nset numdgt=9\nwrdata out.txt v(b,g) v(g,mn)\nquit\n.endc\n.end\n"
    );
    let dir = written("referee-cable", &[("cable.cir", &text)]);
    let out = Command::new("ngspice").current_dir(&dir).args(["-b", "cable.cir"]).output().ok()?;
    let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    let table = std::fs::read_to_string(dir.join("out.txt")).unwrap_or_else(|_| panic!("{said}"));
    let rows: Vec<Vec<f64>> = table.lines().map(|l| l.split_whitespace().filter_map(|x| x.parse().ok()).collect()).collect();
    let points: Vec<(f64, f64)> = rows.iter().filter(|r| r.len() == 3).map(|r| (r[0], r[1])).collect();
    // A peak in our reports is a mean over 1 us.
    let lost: Vec<(f64, f64)> = rows.iter().filter(|r| r.len() == 3).map(|r| (r[0], r[2])).collect();
    let mean = |i: usize| (0..20).map(|k| at(&lost, (i as f64 + k as f64 / 2.0) * 1e-7)).sum::<f64>() / 20.0;
    let shift = (0..(stop * 1e7) as usize - 10).map(|i| mean(i).abs()).fold(0.0, f64::max);
    Some((times.iter().map(|t| at(&points, *t)).collect(), shift))
}

fn at(points: &[(f64, f64)], t: f64) -> f64 {
    let i = points.partition_point(|p| p.0 < t).clamp(1, points.len() - 1);
    let (a, b) = (points[i - 1], points[i]);
    if b.0 == a.0 { b.1 } else { a.1 + (b.1 - a.1) * ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) }
}

#[test]
fn the_drop_in_a_cable() {
    let root = written(
        "machine-cable",
        &[
            ("nihilo.toml", "[machine]\nname = \"long\"\n"),
            ("hw/main.nhl", MACHINE),
            ("feed/nihilo.toml", "[device]\nname = \"feed\"\n"),
            ("feed/hw/main.nhl", FEED),
            ("drain/nihilo.toml", "[device]\nname = \"drain\"\n"),
            ("drain/hw/main.nhl", DRAIN),
        ],
    );
    let m = made(&root);
    let d = &m.stand.whole.design;
    let load = m.machine.design(1).part_by_path("load").unwrap();
    let amps = |value| MachineAction::Unit { unit: 1, action: Action::Set { part: load, stimulus: "amps".into(), value, over: 0.0 } };
    let sc = m.with("loaded", &[(400e-6, amps(2.0)), (700e-6, amps(0.0))]);
    let times: Vec<f64> = (1..=1990).map(|i| i as f64 * 0.5e-6).collect();
    // By hand: copper of 0.2047 mm2 has 84.2 mohm a metre, there and back 0.337 ohm.
    let ohms = 84.22e-3 * 2.0;
    let element = |name: &str, param: &str| {
        let lead = &d.parts[d.part_by_path("lead").unwrap()];
        lead.elements.iter().find(|e| e.name == name).unwrap().params[param]
    };
    let (henries, damping) = (element("l0", "henries"), element("z0", "ohms"));
    // Two wires side by side have 0.5 to 1 uH a metre.
    assert!((1e-6..2e-6).contains(&henries), "{henries} H");
    let Some((right, shift)) = referee(ohms, henries, damping, &times, sc.duration) else { return println!("no ngspice") };
    for f in [Fidelity::Fast, Fidelity::Exact] {
        let p = m.play(&sc, f, &["drain/V12"]);
        let wave = &p.report.nodes[0].waves[0].points;
        let steady = at(wave, 690e-6);
        let drop = 2.0 * (2.0 * ohms + 0.05);
        assert!(((12.0 - steady) / drop - 1.0).abs() < 0.02, "{steady} V at 2 A");
        let worst = times.iter().zip(&right).map(|(t, v)| ((at(wave, *t) - v).abs(), *t)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        let peak = |all: &mut dyn Iterator<Item = f64>| all.fold(0.0, f64::max);
        let (ours, theirs) = (peak(&mut wave.iter().map(|p| p.1)), peak(&mut right.iter().copied()));
        println!("{f:?}: {worst:?}, peaks {ours} {theirs}, {} s, {} points", p.report.host_seconds, wave.len());
        assert!(worst.0 < 0.05, "{f:?}: {worst:?}");
        assert!((ours / theirs - 1.0).abs() < 0.02, "{ours} V, {theirs} V");
        let above = m.stand.whole.shifts(&p.report);
        println!("{f:?}: {above:?} V between the grounds, {shift} V");
        // Each board told as if it had run alone: 2 A for 300 us of the whole, and nothing of the other board.
        let [feed, drain] = [0, 1].map(|unit| m.stand.whole.of_unit(unit, &p.report).nodes.remove(0));
        let mut told = p.report.clone();
        let of = |part| Strain { part, element: 0, seconds: 1e-3, joules: part as f64, volts: 12.0, from: 0.0 };
        told.nodes[0].strains = (0..d.parts.len()).map(of).collect();
        let strains = m.stand.whole.of_unit(1, &told).nodes.remove(0).strains;
        let there = d.part_by_path("drain/load").unwrap() as f64;
        assert_eq!(strains.iter().find(|s| s.part == load).map(|s| s.joules), Some(there));
        let mean = 2.0 * 300e-6 / sc.duration;
        assert!((drain.parts[load].avg_amps / mean - 1.0).abs() < 0.02, "{} A, {mean} A", drain.parts[load].avg_amps);
        assert_eq!([feed.parts.len(), drain.parts.len()], [0, 1].map(|unit| m.machine.design(unit).parts.len()));
        let v12 = |unit: usize, n: &nihilo_ir::NodeReport| n.nets[m.machine.design(unit).net_by_name("V12").unwrap()].avg_volts;
        // The far end is lower, by the cable, and by less than that takes at 2 A.
        let lost = v12(0, &feed) - v12(1, &drain);
        assert!((0.1..4.0 * ohms).contains(&lost), "{} V, {} V", v12(0, &feed), v12(1, &drain));
        assert!(above.len() == 1 && (above[0] / shift - 1.0).abs() < 0.05, "{above:?} V, {shift} V");
    }
    // Interrupted under load: no spark of kilovolts, and the load is dead.
    let sc = m.with("loaded", &[(400e-6, amps(2.0)), (600e-6, cut(0, Some(1), None))]);
    let p = m.play(&sc, Fidelity::Fast, &["drain/V12"]);
    assert!(at(&p.report.nodes[0].waves[0].points, 990e-6) < 1.0);
    assert!(p.report.nodes[0].nets.iter().all(|n| n.max_volts < 25.0 && n.min_volts > -13.0));
}

/// A supply that is no better than its cables, with as little behind it as each of the three it feeds.
const TREE: &str = "use passive, connector/header, world/bench-supply
part Reservoir {
    class harness
    pin 1 P passive
    pin 2 N passive
    model { capacitor c P N farads 1uF esr 20mohm }
}
device Feed {
    net V12 12V
    net GND ground
    a: Header4
    b: Header4
    c: Header4
    a.P1 -- V12; b.P1 -- V12; c.P1 -- V12
    a.P4 -- GND; b.P4 -- GND; c.P4 -- GND
    harness {
        bench: BenchSupply
        bench.P -- V12
        bench.N -- GND
        r: Reservoir
        r.P -- V12
        r.N -- GND
    }
    limits { supply-current 9A }
}
";
const THREE: &str = "use feed, drain
machine Tree {
    feed: Feed
    x: Drain { without bench }
    y: Drain { without bench }
    z: Drain { without bench }
    cable la from feed/a to x/in { length 1000mm; gauge 20; wire P1 to P1; wire P4 to P4 }
    cable lb from feed/b to y/in { length 1000mm; gauge 20; wire P1 to P1; wire P4 to P4 }
    cable lc from z/in to feed/c { length 1000mm; gauge 20; wire P1 to P1; wire P4 to P4 }
    limits { cable-drop 20% }
}
scenario loaded for 500us {
    at 0ms set feed/bench.volts 12V
}
";

/// Units behind cables are solved each for itself and tell each other what they draw. What one of them does
/// reaches the others through two cables and rings as it does when all are solved at once, also when the
/// capacitors at both ends of a cable are small and all three go on together.
#[test]
fn what_three_units_feel_of_each_other() {
    let root = written(
        "machine-tree",
        &[
            ("nihilo.toml", "[machine]\nname = \"tree\"\n"),
            ("hw/main.nhl", THREE),
            ("feed/nihilo.toml", "[device]\nname = \"feed\"\n"),
            ("feed/hw/main.nhl", TREE),
            ("drain/nihilo.toml", "[device]\nname = \"drain\"\n"),
            ("drain/hw/main.nhl", &DRAIN.replace("10uF", "1uF")),
        ],
    );
    let m = made(&root);
    let load = m.machine.design(1).part_by_path("load").unwrap();
    // Unit, s, A.
    let steps =
        [(1, 200e-6, 1.0), (2, 230e-6, 1.0), (3, 231e-6, 0.5), (1, 300e-6, 0.0), (2, 300e-6, 0.0), (3, 300e-6, 2.0), (3, 400e-6, 0.0)];
    let set = |(unit, t, value): (usize, f64, f64)| {
        (t, MachineAction::Unit { unit, action: Action::Set { part: load, stimulus: "amps".into(), value, over: 0.0 } })
    };
    let sc = m.with("loaded", &steps.map(set));
    let d = &m.stand.whole.design;
    let element = |name: &str, param: &str| {
        let lead = &d.parts[d.part_by_path("la").unwrap()];
        lead.elements.iter().find(|e| e.name == name).unwrap().params[param]
    };
    // The ground wire is in the resistance and the inductance of the other.
    let (ohms, henries, damping) = (element("w0", "ron"), element("l0", "henries"), element("z0", "ohms"));
    let mut text = String::from("* tree\nVs s 0 PWL(0 0 1n 12)\nRs s a 0.05\nRca a ka 0.02\nCa ka 0 1u IC=0\n");
    for unit in 1..=3 {
        text += &format!("R{unit} a m{unit} {ohms}\nL{unit} m{unit} b{unit} {henries}\nRz{unit} m{unit} b{unit} {damping}\n");
        text += &format!("Rc{unit} b{unit} k{unit} 0.02\nC{unit} k{unit} 0 1u IC=0\nI{unit} b{unit} 0 PWL(0 0");
        let mut now = 0.0;
        for (_, t, amps) in steps.iter().filter(|s| s.0 == unit) {
            text += &format!(" {t:e} {now} {:e} {amps}", t + 10e-9);
            now = *amps;
        }
        text += ")\n";
    }
    text += ".options reltol=1e-5\n.tran 20n 500u 0 20n UIC\n.control\nrun\nset wr_singlescale\nset numdgt=9\nwrdata out.txt v(a) v(b1) v(b2) v(b3)\nquit\n.endc\n.end\n";
    let dir = written("referee-tree", &[("tree.cir", &text)]);
    let Ok(out) = Command::new("ngspice").current_dir(&dir).args(["-b", "tree.cir"]).output() else { return println!("no ngspice") };
    let table = std::fs::read_to_string(dir.join("out.txt")).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stderr)));
    let rows: Vec<Vec<f64>> = table.lines().map(|l| l.split_whitespace().filter_map(|x| x.parse().ok()).collect()).collect();
    for f in [Fidelity::Fast, Fidelity::Exact] {
        let p = m.play(&sc, f, &["feed/V12", "x/V12", "y/V12", "z/V12"]);
        // The voltages swing by 4 V.
        let most = if f == Fidelity::Fast { 0.07 } else { 0.02 };
        for (i, wave) in p.report.nodes[0].waves.iter().enumerate() {
            let right: Vec<(f64, f64)> = rows.iter().filter(|r| r.len() == 5).map(|r| (r[0], r[i + 1])).collect();
            // From before the first step on: how a supply comes up from nothing is another question.
            let off = |t: f64| (at(&wave.points, t) - at(&right, t)).abs();
            let worst = (0..3100).map(|n| 190e-6 + n as f64 * 0.1e-6).map(|t| (off(t), t)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
            let end = |points: &[(f64, f64)]| at(points, 390e-6);
            println!("{f:?} {i}: {worst:?}, {} V {} V, {} points", end(&wave.points), end(&right), wave.points.len());
            assert!(worst.0 < most, "{f:?} {i}: {worst:?}");
            assert!((end(&wave.points) - end(&right)).abs() < 5e-3, "{f:?} {i}: {} V, {} V", end(&wave.points), end(&right));
        }
    }
}

/// What a unit reckons with for the voltage at the other end of its cable may be wrong, and the error must not come
/// back to it through the coil greater than it went. Three units whose currents change by a hundredth every 10 us
/// take long steps in between; a spike that nobody makes is seen at once.
#[test]
fn nobody_shakes_the_supply_of_three() {
    let root = written(
        "machine-shaken",
        &[
            ("nihilo.toml", "[machine]\nname = \"shaken\"\n"),
            ("hw/main.nhl", &THREE.replace("1000mm", "300mm")),
            ("feed/nihilo.toml", "[device]\nname = \"feed\"\n"),
            ("feed/hw/main.nhl", TREE),
            ("drain/nihilo.toml", "[device]\nname = \"drain\"\n"),
            ("drain/hw/main.nhl", &DRAIN.replace("10uF", "100uF")),
        ],
    );
    let m = made(&root);
    let load = m.machine.design(1).part_by_path("load").unwrap();
    let amps = |unit: usize, n: usize| {
        let value = if n.is_multiple_of(2) { 0.12 } else { 0.1212 };
        let t = 1e-3 + (n * 10 + unit) as f64 * 1e-6;
        (t, MachineAction::Unit { unit, action: Action::Set { part: load, stimulus: "amps".into(), value, over: 0.0 } })
    };
    let steps: Vec<_> = (0..600).map(|n| amps(1 + n % 3, n / 3)).collect();
    let mut sc = m.with("loaded", &steps);
    sc.duration = 3e-3;
    let p = m.play(&sc, Fidelity::Fast, &["feed/V12"]);
    let quiet = p.report.nodes[0].waves[0].points.iter().filter(|p| p.0 > 1.5e-3);
    let (low, high) = quiet.fold((f64::MAX, f64::MIN), |(low, high), p| (low.min(p.1), high.max(p.1)));
    println!("{low} V to {high} V, {} points", p.report.nodes[0].waves[0].points.len());
    // 0.36 A through 50 mohm.
    assert!(low > 11.98 && high < 11.984, "{low} V to {high} V");
}

/// A board as it meets a bus: its plug leads through a transistor to a great capacitor.
const GUARDED: &str = "use connector/header, world/bench-supply, world/bench-load
part Guard {
    class harness
    pin 1 P passive
    pin 2 N passive
    pin 3 G ground
    model {
        capacitor plug P G farads 100nF esr 20mohm
        supply pump gate N volts 8V ohms 1kohm
        capacitor cg gate N farads 5nF
        nmos way P gate N vto 2V kp 40 rds 3mohm
    }
}
part Great {
    class harness
    pin 1 P passive
    pin 2 N passive
    model { capacitor c P N farads 460uF esr 10mohm }
}
device Drain {
    net V12 12V
    net VBUS 12V
    net GND ground
    in: Header4
    in.P1 -- V12
    in.P4 -- GND
    harness {
        bench: BenchSupply
        bench.P -- V12
        bench.N -- GND
        guard: Guard
        guard.P -- V12
        guard.N -- VBUS
        guard.G -- GND
        bus: Great
        bus.P -- VBUS
        bus.N -- GND
        load: BenchLoad
        load.P -- VBUS
        load.N -- GND
    }
    limits { supply-current 9A }
}
";

/// What a board that slept behind its cable was off by comes to the others when it wakes. That charge is as old as its sleep: paid within
/// a step of 56 ns it lifted a bus of 24 V by half a volt, another board took that for the end of its own long step, and the run ended
/// with S020. No load here gives anything back, so nothing lifts the supply over the 12 V that it gives.
#[test]
fn an_old_debt_is_no_spike() {
    let root = written(
        "machine-debt",
        &[
            ("nihilo.toml", "[machine]\nname = \"debt\"\n"),
            ("hw/main.nhl", &THREE.replace("1000mm", "300mm")),
            ("feed/nihilo.toml", "[device]\nname = \"feed\"\n"),
            ("feed/hw/main.nhl", TREE),
            ("drain/nihilo.toml", "[device]\nname = \"drain\"\n"),
            ("drain/hw/main.nhl", GUARDED),
        ],
    );
    let m = made(&root);
    let load = m.machine.design(1).part_by_path("load").unwrap();
    let steps: Vec<_> = (0..120)
        .map(|n| {
            let (unit, value) = (1 + n % 3, 0.1 + 0.05 * ((n * 7) % 11) as f64);
            let set = Action::Set { part: load, stimulus: "amps".into(), value, over: 0.0 };
            (20e-3 + n as f64 * 137e-6, MachineAction::Unit { unit, action: set })
        })
        .collect();
    let mut sc = m.with("loaded", &steps);
    sc.duration = 40e-3;
    let p = m.play(&sc, Fidelity::Fast, &["feed/V12"]);
    let settled = p.report.nodes[0].waves[0].points.iter().filter(|p| p.0 > 20e-3);
    let (low, high) = settled.fold((f64::MAX, f64::MIN), |(low, high), p| (low.min(p.1), high.max(p.1)));
    println!("{low} V to {high} V, {} points", p.report.nodes[0].waves[0].points.len());
    // At most 1.65 A in all through the 50 mohm of the supply.
    assert!(low > 11.91 && high < 12.005, "{low} V to {high} V");
}

/// A small net feeds through a diode one that holds its voltage and belongs to what comes behind it.
const BEHIND_A_DIODE: &str = "use connector/header, world/bench-supply, world/bench-load
part Small {
    class harness
    pin 1 P passive
    pin 2 N passive
    model { capacitor c P N farads 2uF esr 20mohm }
}
part Firm {
    class harness
    pin 1 P passive
    pin 2 N passive
    model { capacitor c P N farads 10uF esr 5mohm }
}
part Way {
    class harness
    pin 1 A passive
    pin 2 K passive
    model { diode d A K is 1e-6A n 1.05 rs 20mohm }
}
part Ohm {
    class harness
    pin 1 P passive
    pin 2 N passive
    model { resistor r P N ohms 0.1ohm }
}
device Feed {
    net V12 12V
    net VBUS 12V
    net VIN 12V
    net VOUT 12V
    net GND ground
    out: Header4
    out.P1 -- VOUT
    out.P4 -- GND
    harness {
        bench: BenchSupply
        bench.P -- V12
        bench.N -- GND
        r: Ohm
        r.P -- V12
        r.N -- VBUS
        bus: Small
        bus.P -- VBUS
        bus.N -- GND
        d: Way
        d.A -- VBUS
        d.K -- VIN
        c: Firm
        c.P -- VIN
        c.N -- GND
        load: BenchLoad
        load.P -- VIN
        load.N -- GND
        next: Ohm
        next.P -- VIN
        next.N -- VOUT
        beside: Ohm
        beside.P -- VIN
        beside.N -- VOUT
        last: Small
        last.P -- VOUT
        last.N -- GND
    }
    limits { supply-current 5A }
}
";

/// A unit that takes a long step while the supply it draws from is a millivolt from where it thinks takes that times its conductance and
/// the whole step too much: behind the diode of a converter that were 0.56 uC in 135 us, for which a run ended with S020. Given back at
/// once it moves the net by 10 mV here, where the load makes steps of 2 mV. Right is what the same machine does in fine steps.
#[test]
fn a_supply_that_moves_late_in_a_step() {
    let root = written(
        "machine-late",
        &[
            ("nihilo.toml", "[machine]\nname = \"long\"\n"),
            ("hw/main.nhl", MACHINE),
            ("feed/nihilo.toml", "[device]\nname = \"feed\"\n"),
            ("feed/hw/main.nhl", BEHIND_A_DIODE),
            ("drain/nihilo.toml", "[device]\nname = \"drain\"\n"),
            ("drain/hw/main.nhl", DRAIN),
        ],
    );
    let m = made(&root);
    let load = m.machine.design(0).part_by_path("load").unwrap();
    let bench = m.machine.design(0).part_by_path("bench").unwrap();
    let ramp = Action::Set { part: bench, stimulus: "volts".into(), value: 12.1, over: 90e-3 };
    let steps: Vec<_> = (0..200)
        .map(|n| {
            let value = if n % 2 == 0 { 0.18 } else { 0.172 };
            let set = Action::Set { part: load, stimulus: "amps".into(), value, over: 0.0 };
            (if n == 0 { 1e-4 } else { 10e-3 + n as f64 * 371e-6 }, MachineAction::Unit { unit: 0, action: set })
        })
        .chain([(1e-4, MachineAction::Unit { unit: 0, action: ramp })])
        .collect();
    let mut sc = m.with("loaded", &steps);
    sc.duration = 90e-3;
    let bus = |fidelity| m.play(&sc, fidelity, &["feed/VIN"]).report.nodes[0].waves[0].points.clone();
    let (right, fast) = (bus(Fidelity::Exact), bus(Fidelity::Fast));
    let off = (0..78_000).map(|i| 12e-3 + f64::from(i) * 1e-6).map(|t| ((at(&fast, t) - at(&right, t)).abs(), t));
    let (most, when) = off.fold((0.0, 0.0), |a, b| if b.0 > a.0 { b } else { a });
    println!("{most} V off at {when} s, {} and {} points", right.len(), fast.len());
    assert!(most < 2e-3, "{most} V at {when} s");
}

/// A supply behind the switch of a stop, where nothing holds the voltage while it is open.
const STOPPED: &str = "use passive, connector/header, world/bench-supply
part Reservoir {
    class harness
    pin 1 P passive
    pin 2 N passive
    model { capacitor c P N farads 1uF esr 20mohm }
}
part Stop {
    class harness
    pin 1 P passive
    pin 2 N passive
    through P N
    stimulus closed 0 0..1 \"the button\"
    model { switch way P N ron 2mohm roff 1Mohm closed closed }
}
device Feed {
    net V12 12V
    net OUT
    net GND ground
OUTLETS
    OUT -- empty: Res(22k) -- GND
    harness {
        bench: BenchSupply
        bench.P -- V12
        bench.N -- GND
        r: Reservoir
        r.P -- V12
        r.N -- GND
        stop: Stop
        stop.P -- V12
        stop.N -- OUT
    }
    limits { supply-current 60A }
}
";
/// What comes in reaches a great capacitor, from which something else is fed.
const BOARD: &str = "use connector/header, world/bench-supply, world/bench-load
part Small {
    class harness
    pin 1 P passive
    pin 2 N passive
    model { capacitor c P N farads 1uF esr 20mohm }
}
part Great {
    class harness
    pin 1 P passive
    pin 2 N passive
    model { capacitor c P N farads 100uF esr 20mohm }
}
part Ohm {
    class harness
    pin 1 P passive
    pin 2 N passive
    model { resistor r P N ohms 0.1ohm }
}
device Board {
    net V12 12V
    net VBUS 12V
    net VOUT 12V
    net GND ground
    in: Header4
    in.P1 -- V12
    in.P4 -- GND
    harness {
        bench: BenchSupply
        bench.P -- V12
        bench.N -- GND
        c: Small
        c.P -- V12
        c.N -- GND
        way: Ohm
        way.P -- V12
        way.N -- VBUS
        bus: Great
        bus.P -- VBUS
        bus.N -- GND
        next: Ohm
        next.P -- VBUS
        next.N -- VOUT
        d: Small
        d.P -- VOUT
        d.N -- GND
        load: BenchLoad
        load.P -- VOUT
        load.N -- GND
    }
    limits { supply-current 30A }
}
";

fn stopped(name: &str, units: usize) -> machines::Made {
    let each = |line: &dyn Fn(usize) -> String| (1..=units).map(line).collect::<String>();
    let outlets = each(&|n| format!("    o{n}: Header4; o{n}.P1 -- OUT; o{n}.P4 -- GND\n"));
    let boards = each(&|n| {
        format!(
            "    u{n}: Board {{ without bench }}\n    cable l{n} from feed/o{n} to u{n}/in \
             {{ length 300mm; gauge 20; wire P1 to P1; wire P4 to P4 }}\n"
        )
    });
    let machine = format!(
        "use feed, board\nmachine Stopped {{\n    feed: Feed\n{boards}    limits {{ cable-drop 50% }}\n}}\n\
         scenario loaded for 2ms {{ at 0ms set feed/bench.volts 12V }}\n"
    );
    made(&written(
        name,
        &[
            ("nihilo.toml", "[machine]\nname = \"stopped\"\n"),
            ("hw/main.nhl", &machine),
            ("feed/nihilo.toml", "[device]\nname = \"feed\"\n"),
            ("feed/hw/main.nhl", &STOPPED.replace("OUTLETS", &outlets)),
            ("board/nihilo.toml", "[device]\nname = \"board\"\n"),
            ("board/hw/main.nhl", BOARD),
        ],
    ))
}

fn closes(m: &machines::Made, t: f64, value: f64) -> (f64, MachineAction) {
    let part = m.machine.design(0).part_by_path("stop").unwrap();
    (t, MachineAction::Unit { unit: 0, action: Action::Set { part, stimulus: "closed".into(), value, over: 0.0 } })
}

/// The switch closes on three empty boards, each draws, and it opens again under load: what lies behind it has no
/// capacitor, and each board is solved in two pieces with its great one between them.
#[test]
fn a_switch_before_three_units() {
    let m = stopped("machine-stopped", 3);
    let load = m.machine.design(1).part_by_path("load").unwrap();
    // Unit, s, A.
    let steps = [(1, 1000e-6, 1.0), (2, 1100e-6, 2.0), (3, 1101e-6, 0.5), (1, 1300e-6, 0.0)];
    let mut acts = vec![closes(&m, 100e-6, 1.0)];
    acts.extend(steps.map(|(unit, t, value)| {
        (t, MachineAction::Unit { unit, action: Action::Set { part: load, stimulus: "amps".into(), value, over: 0.0 } })
    }));
    acts.push(closes(&m, 1500e-6, 0.0));
    let sc = m.with("loaded", &acts);
    let d = &m.stand.whole.design;
    let element = |name: &str, param: &str| {
        let lead = &d.parts[d.part_by_path("l1").unwrap()];
        lead.elements.iter().find(|e| e.name == name).unwrap().params[param]
    };
    let (ohms, henries, damping) = (element("w0", "ron"), element("l0", "henries"), element("z0", "ohms"));
    let mut text = String::from("* stopped\nVs s 0 PWL(0 0 1n 12)\nRs s a 0.05\nRca a ka 0.02\nCa ka 0 1u IC=0\n");
    text +=
        "Vc c 0 PWL(0 0 100u 0 100.001u 1 1500u 1 1500.001u 0)\nSw a o c 0 way\n.model way sw(ron=2m roff=1meg vt=0.5 vh=0)\nRe o 0 22k\n";
    for unit in 1..=3 {
        text += &format!("Rw{unit} o m{unit} {ohms}\nL{unit} m{unit} i{unit} {henries}\nRz{unit} m{unit} i{unit} {damping}\n");
        text += &format!("Rc{unit} i{unit} k{unit} 0.02\nC{unit} k{unit} 0 1u IC=0\nRa{unit} i{unit} b{unit} 0.1\n");
        text += &format!("Rd{unit} b{unit} n{unit} 0.02\nCb{unit} n{unit} 0 100u IC=0\n");
        text +=
            &format!("Rb{unit} b{unit} v{unit} 0.1\nRe{unit} v{unit} e{unit} 0.02\nCe{unit} e{unit} 0 1u IC=0\nI{unit} v{unit} 0 PWL(0 0");
        let mut now = 0.0;
        for (_, t, amps) in steps.iter().filter(|s| s.0 == unit) {
            text += &format!(" {t:e} {now} {:e} {amps}", t + 10e-9);
            now = *amps;
        }
        text += ")\n";
    }
    text += ".options reltol=1e-5\n.tran 20n 2m 0 20n UIC\n.control\nrun\nset wr_singlescale\nset numdgt=9\nwrdata out.txt v(a) v(i1) v(b1) v(v1) v(i2) v(b2) v(v2) v(v3)\nquit\n.endc\n.end\n";
    let dir = written("referee-stopped", &[("stopped.cir", &text)]);
    let Ok(out) = Command::new("ngspice").current_dir(&dir).args(["-b", "stopped.cir"]).output() else { return println!("no ngspice") };
    let table = std::fs::read_to_string(dir.join("out.txt")).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stderr)));
    let rows: Vec<Vec<f64>> = table.lines().map(|l| l.split_whitespace().filter_map(|x| x.parse().ok()).collect()).collect();
    let nets = ["feed/V12", "u1/V12", "u1/VBUS", "u1/VOUT", "u2/V12", "u2/VBUS", "u2/VOUT", "u3/VOUT"];
    for f in [Fidelity::Fast, Fidelity::Exact] {
        let p = m.play(&sc, f, &nets);
        // Of 12 V that come up at once.
        let most = if f == Fidelity::Fast { 0.03 } else { 0.01 };
        for (i, wave) in p.report.nodes[0].waves.iter().enumerate() {
            let right: Vec<(f64, f64)> = rows.iter().filter(|r| r.len() == 9).map(|r| (r[0], r[i + 1])).collect();
            let off = |t: f64| (at(&wave.points, t) - at(&right, t)).abs();
            let worst = (0..18900).map(|n| 101e-6 + n as f64 * 0.1e-6).map(|t| (off(t), t)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
            let end = |points: &[(f64, f64)]| at(points, 990e-6);
            println!("{f:?} {}: {worst:?}, {} V {} V, {} points", nets[i], end(&wave.points), end(&right), wave.points.len());
            assert!(worst.0 < most, "{f:?} {}: {worst:?}", nets[i]);
            assert!((end(&wave.points) - end(&right)).abs() < 1e-3, "{f:?} {}: {} V, {} V", nets[i], end(&wave.points), end(&right));
        }
    }
}

/// The feed sleeps, and a board draws an ampere. Microvolts at its plug were too little to wake the feed, but the board reckoned with what
/// the feed would answer to them, and so the ampere came from nowhere.
#[test]
fn a_sleeping_feed_gives_nothing() {
    let m = stopped("machine-asleep", 3);
    let load = m.machine.design(1).part_by_path("load").unwrap();
    let set = Action::Set { part: load, stimulus: "amps".into(), value: 1.0, over: 0.0 };
    let acts = [(20e-3, MachineAction::Unit { unit: 1, action: set })];
    let mut sc = m.with("loaded", &[&[closes(&m, 100e-6, 1.0)], &acts[..]].concat());
    sc.duration = 21e-3;
    let d = &m.stand.whole.design;
    let lead = &d.parts[d.part_by_path("l1").unwrap()];
    let ohms = lead.elements.iter().find(|e| e.name == "w0").unwrap().params["ron"];
    for f in [Fidelity::Fast, Fidelity::Exact] {
        let p = m.play(&sc, f, &["u1/V12", "u1/VOUT"]);
        // Behind the supply, the switch, one wire, and for the output the two resistors of the board. The great capacitor of 100 uF has
        // followed within 20 us, and the others have what they need.
        for (wave, more) in p.report.nodes[0].waves.iter().zip([0.0, 0.2]) {
            let (seen, right) = (at(&wave.points, 20.9e-3), 12.0 - (0.05 + 2e-3 + ohms + more));
            println!("{f:?}: {seen} V, {right} V");
            assert!((seen - right).abs() < 2e-3, "{f:?}: {seen} V, {right} V");
        }
    }
}

/// How much work a second of `units` boards behind one switch is, each with a current that rises slowly all the time.
fn work_behind_a_switch(units: usize) -> f64 {
    let m = stopped(&format!("machine-stopped-{units}"), units);
    let load = m.machine.design(1).part_by_path("load").unwrap();
    let ramp = |unit| {
        let action = Action::Set { part: load, stimulus: "amps".into(), value: 1.0, over: 18e-3 };
        (1e-3 + unit as f64 * 1e-6, MachineAction::Unit { unit, action })
    };
    let mut acts = vec![closes(&m, 100e-6, 1.0)];
    acts.extend((1..=units).map(ramp));
    let mut sc = m.with("loaded", &acts);
    sc.duration = 20e-3;
    let mut s = m.stand.start(Fidelity::Fast).unwrap();
    m.stand.play(&mut s, &sc, &RunOptions::default()).unwrap();
    s.pace().unwrap()
}

/// Units go at their own pace also when what they share is the far side of a switch.
#[test]
fn a_switch_does_not_tie_units_together() {
    let (two, eight) = (work_behind_a_switch(2), work_behind_a_switch(8));
    println!("{two:.3e} and {eight:.3e} for each second, {:.2} times", eight / two);
    assert!(eight < 4.0 * two, "{two} {eight}");
}

/// How much work a second of `units` units on one supply is, each with a current that rises slowly all the time.
fn work_of(units: usize) -> f64 {
    let each = |line: &dyn Fn(usize) -> String| (1..=units).map(line).collect::<String>();
    let feed = format!(
        "use passive, connector/header, world/bench-supply\ndevice Feed {{\n    net V12 12V\n    net GND ground\n{}    \
         V12 -- c: Cap(1uF) -- GND\n    harness {{ bench: BenchSupply; bench.P -- V12; bench.N -- GND }}\n    \
         limits {{ supply-current 9A }}\n}}\n",
        each(&|n| format!("    o{n}: Header4; o{n}.P1 -- V12; o{n}.P4 -- GND\n"))
    );
    let machine = format!(
        "use feed, drain\nmachine Row {{\n    feed: Feed\n{}    limits {{ cable-drop 20% }}\n}}\n\
         scenario loaded for 20ms {{ at 0ms set feed/bench.volts 12V }}\n",
        each(&|n| {
            let wires = "length 300mm; gauge 20; wire P1 to P1; wire P4 to P4";
            format!("    u{n}: Drain {{ without bench }}\n    cable l{n} from feed/o{n} to u{n}/in {{ {wires} }}\n")
        })
    );
    let root = written(
        &format!("machine-row-{units}"),
        &[
            ("nihilo.toml", "[machine]\nname = \"row\"\n"),
            ("hw/main.nhl", &machine),
            ("feed/nihilo.toml", "[device]\nname = \"feed\"\n"),
            ("feed/hw/main.nhl", &feed),
            ("drain/nihilo.toml", "[device]\nname = \"drain\"\n"),
            ("drain/hw/main.nhl", &DRAIN.replace("10uF", "100uF")),
        ],
    );
    let m = made(&root);
    let load = m.machine.design(1).part_by_path("load").unwrap();
    let ramp = |unit| {
        let action = Action::Set { part: load, stimulus: "amps".into(), value: 1.0, over: 18e-3 };
        (1e-3 + unit as f64 * 1e-6, MachineAction::Unit { unit, action })
    };
    let steps: Vec<_> = (1..=units).map(ramp).collect();
    let mut s = m.stand.start(Fidelity::Fast).unwrap();
    m.stand.play(&mut s, &m.with("loaded", &steps), &RunOptions::default()).unwrap();
    s.pace().unwrap()
}

/// Units that share nothing but a supply do not make each other's steps shorter.
#[test]
fn eight_units_are_four_times_the_work_of_two() {
    let (two, eight) = (work_of(2), work_of(8));
    println!("{two:.3e} and {eight:.3e} for each second, {:.2} times", eight / two);
    assert!(eight < 4.0 * two, "{two} {eight}");
}

const HUB: &str = "use connector/header, world/bench-supply, mcu/ch32v003
device Hub {
    net V3V3 3.3V
    net GND ground
    mcu: Ch32v003
    mcu.VDD -- V3V3
    mcu.VSS -- GND
    out: Header4
    out.P1 -- V3V3
    out.P2 -- mcu.in(told)
    out.P4 -- GND
    harness {
        bench: BenchSupply
        bench.P -- V3V3
        bench.N -- GND
    }
    limits { supply-current 5A }
}
";
const TIP: &str = "use connector/header, world/bench-supply, world/bench-load, mcu/ch32v003
device Tip {
    net V3V3 3.3V
    net GND ground
    mcu: Ch32v003
    mcu.VDD -- V3V3
    mcu.VSS -- GND
    in: Header4
    in.P1 -- V3V3
    in.P2 -- mcu.out(say)
    in.P4 -- GND
    harness {
        bench: BenchSupply
        bench.P -- V3V3
        bench.N -- GND
        load: BenchLoad
        load.P -- V3V3
        load.N -- GND
    }
    limits { supply-current 3A }
}
";
const TOLD: &str = "use hub, tip
machine Told {
    hub: Hub
    tip: Tip { without bench }
    cable lead from hub/out to tip/in {
        length 1500mm
        gauge 24
        wire P1 to P1
        wire P2 to P2
        wire P4 to P4
    }
    limits { cable-drop 50% }
}
scenario loaded for 2ms {
    at 0ms set hub/bench.volts 3.3V
    at 1ms set tip/load.amps AMPS over 100us
}
";

/// 1.5 m of 0.2047 mm2 have 126 mohm: 3 A put the ground of the tip 0.38 V above that of the hub.
#[test]
fn a_low_that_is_none_on_the_other_ground() {
    let told = |name: &str, amps: &str| {
        let root = written(
            name,
            &[
                ("nihilo.toml", "[machine]\nname = \"told\"\n"),
                ("hw/main.nhl", &TOLD.replace("AMPS", amps)),
                ("hub/nihilo.toml", "[device]\nname = \"hub\"\n"),
                ("hub/hw/main.nhl", HUB),
                ("tip/nihilo.toml", "[device]\nname = \"tip\"\n"),
                ("tip/hw/main.nhl", TIP),
            ],
        );
        let m = made(&root);
        let p = m.play(&m.with("loaded", &[]), Fidelity::Fast, &[]);
        (m.stand.whole.shifts(&p.report)[0], m.stand.whole.apart(&[p.report]).0)
    };
    // The supply of 3.3 V makes 0.19 * 3.3 V + 0.137 V the highest low, and the output may have 0.4 V: 0.364 V are left.
    let (volts, found) = told("machine-told", "3A");
    assert!((0.378..0.382).contains(&volts), "{volts} V");
    let said: Vec<_> = found.iter().map(|d| (d.code.as_str(), d.subject.join(" "))).collect();
    assert_eq!(said, [("S019", "hub/mcu.PC0".to_string())], "{found:#?}");
    let (volts, found) = told("machine-told-less", "2A");
    assert!((0.252..0.256).contains(&volts) && found.is_empty(), "{volts} V, {found:#?}");
}

/// Two regulators in a row, each with more to ground than the one before, beside a switch that limits what it passes into a cable.
const WALL: &str = "use passive, connector/header, world/bench-supply, world/bench-load
part Log {
    class harness
    pin 1 P passive
    pin 2 N passive
    model { capacitor c P N farads 20uF }
}
part Great {
    class harness
    pin 1 P passive
    pin 2 N passive
    model { capacitor c P N farads 22uF }
}
part Greatest {
    class harness
    pin 1 P passive
    pin 2 N passive
    model { capacitor c P N farads 24uF }
}
part Way {
    class harness
    pin 1 P passive
    pin 2 N passive
    through P N
    stimulus closed 0 0..1 \"what the firmware says\"
    model { switch way P N ron 150mohm roff 1Mohm closed closed limit 1.2A }
}
part Five {
    class harness
    pin 1 IN passive
    pin 2 OUT passive
    pin 3 GND passive
    model { ldo reg IN OUT GND IN volts 5V dropout_volts 1.5V dropout_ohms 1ohm limit 700mA iq 6mA out_ohms 100mohm line 0 }
}
part Three {
    class harness
    pin 1 IN passive
    pin 2 OUT passive
    pin 3 GND passive
    model { ldo reg IN OUT GND IN volts 3.3V dropout_ohms 400mohm limit 600mA iq 55uA out_ohms 7mohm line 0 }
}
device Wall {
    net V24 24V
    net VLOG 24V
    net V5 5V
    net V3V3 3.3V
    net OUT
    net GND ground
    out: Header4
    out.P1 -- OUT
    out.P4 -- GND
    OUT -- empty: Res(22k) -- GND
    harness {
        bench: BenchSupply
        bench.P -- V24
        bench.N -- GND
        way: Way
        way.P -- V24
        way.N -- OUT
        r: Ohm62
        r.P -- V24
        r.N -- VLOG
        c_log: Log
        c_log.P -- VLOG
        c_log.N -- GND
        five: Five
        five.IN -- VLOG
        five.OUT -- V5
        five.GND -- GND
        c_5: Great
        c_5.P -- V5
        c_5.N -- GND
        three: Three
        three.IN -- V5
        three.OUT -- V3V3
        three.GND -- GND
        c_3: Greatest
        c_3.P -- V3V3
        c_3.N -- GND
        load: BenchLoad
        load.P -- V3V3
        load.N -- GND
    }
    limits { supply-current 5A }
}
part Ohm62 {
    class harness
    pin 1 P passive
    pin 2 N passive
    model { resistor r P N ohms 62ohm }
}
";
const FAR: &str = "use connector/header, world/bench-supply
part Bulk {
    class harness
    pin 1 P passive
    pin 2 N passive
    model { capacitor c P N farads 100uF esr 20mohm }
}
device Far {
    net V24 24V
    net GND ground
    in: Header4
    in.P1 -- V24
    in.P4 -- GND
    harness {
        bench: BenchSupply
        bench.P -- V24
        bench.N -- GND
        c: Bulk
        c.P -- V24
        c.N -- GND
    }
    limits { supply-current 5A }
}
";

/// What the 3.3 V lose within a microsecond is not what they lacked for the whole millisecond before. Their regulator
/// is stiff, so whoever takes it so finds charge that nobody gave: 5 V rise to 7 V, and the supply gives 60 A.
#[test]
fn regulators_in_a_row_beside_a_switch() {
    let machine = "use wall, far\nmachine Window {\n    wall: Wall\n    far: Far { without bench }\n    \
        cable lead from wall/out to far/in { length 8000mm; section 0.22mm2; wire P1 to P1; wire P4 to P4 }\n    \
        limits { cable-drop 50% }\n}\nscenario feeds for 25ms { at 0ms set wall/bench.volts 24V }\n";
    let m = made(&written(
        "machine-window",
        &[
            ("nihilo.toml", "[machine]\nname = \"window\"\n"),
            ("hw/main.nhl", machine),
            ("wall/nihilo.toml", "[device]\nname = \"wall\"\n"),
            ("wall/hw/main.nhl", WALL),
            ("far/nihilo.toml", "[device]\nname = \"far\"\n"),
            ("far/hw/main.nhl", FAR),
        ],
    ));
    let part = |name: &str| m.machine.design(0).part_by_path(name).unwrap();
    // Something warms up and draws more and more. Then the controller wakes up, and gives the cable its current.
    let wakes = [(0.0, 0.1, 0.0), (2e-6, 0.13, 0.0), (5e-6, 0.05, 0.0), (9.3e-6, 0.12, 0.0), (300e-6, 0.003, 0.0), (301e-6, 0.03, 1.3e-3)];
    // s, A, s that it takes.
    let mut loads = vec![(1e-3, 0.003, 0.0)];
    loads.extend((0..5).flat_map(|n| wakes.map(|(t, amps, over)| (17e-3 + 1.613e-3 * n as f64 + t, amps, over))));
    let mut acts = vec![(20.2301e-3, "way", "closed", 1.0, 0.0)];
    acts.extend(loads.iter().map(|(t, amps, over)| (*t, "load", "amps", *amps, *over)));
    acts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let acts: Vec<(f64, MachineAction)> = acts
        .iter()
        .map(|(t, name, stimulus, value, over)| {
            let action = Action::Set { part: part(name), stimulus: (*stimulus).into(), value: *value, over: *over };
            (*t, MachineAction::Unit { unit: 0, action })
        })
        .collect();
    let sc = m.with("feeds", &acts);
    let mut steps = String::from("0 3m");
    let mut now = 0.003;
    for (t, amps, over) in &loads[1..] {
        steps += &format!(" {t:e} {now} {:e} {amps}", t + over.max(10e-9));
        now = *amps;
    }
    // It starts where everything has settled.
    let text = format!(
        "* two regulators\nVs s 0 24\nRs s a 0.05\nVc g 0 PWL(0 0 20.2301m 0 20.2302m 1)\n\
         Bw a w I = v(g) * min(v(a,w) / 0.15, 1.2)\nRw w 0 22k\nCw w 0 100u\nR1 a l 62\nCl l 0 20u\nF5 l 0 V5s 1\nI5 l 0 6m\nV5s s5 o5 0\nVr5 s5 0 5\nRo5 o5 b 0.1\n\
         Cb b 0 22u\nF3 b 0 V3s 1\nI3 b 0 55u\nV3s s3 o3 0\nVr3 s3 0 3.3\nRo3 o3 c 7m\nCc c 0 24u\n\
         I1 c 0 PWL({steps})\n.options reltol=1e-6\n.tran 100n 25m 17m 100n\n.control\nrun\nset wr_singlescale\nset numdgt=9\n\
         wrdata out.txt v(l) v(b) v(c)\nquit\n.endc\n.end\n"
    );
    let dir = written("referee-window", &[("window.cir", &text)]);
    let Ok(out) = Command::new("ngspice").current_dir(&dir).args(["-b", "window.cir"]).output() else { return println!("no ngspice") };
    let table = std::fs::read_to_string(dir.join("out.txt")).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stderr)));
    let rows: Vec<Vec<f64>> = table.lines().map(|l| l.split_whitespace().filter_map(|x| x.parse().ok()).collect()).collect();
    let nets = ["wall/VLOG", "wall/V5", "wall/V3V3"];
    for f in [Fidelity::Fast, Fidelity::Exact] {
        let p = m.play(&sc, f, &nets);
        let mut wrong = String::new();
        for (i, wave) in p.report.nodes[0].waves.iter().enumerate() {
            let right: Vec<(f64, f64)> = rows.iter().filter(|r| r.len() == 4).map(|r| (r[0], r[i + 1])).collect();
            let off = |t: f64| (at(&wave.points, t) - at(&right, t)).abs();
            let worst = (0..68000).map(|n| 18e-3 + n as f64 * 0.1e-6).map(|t| (off(t), t)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
            println!("{f:?} {}: {worst:?}, {} points", nets[i], wave.points.len());
            if worst.0 > 0.02 {
                wrong += &format!("{f:?} {}: {worst:?}\n", nets[i]);
            }
        }
        assert!(wrong.is_empty(), "{wrong}");
    }
}

const DESK: &str = "use passive, power/ap63203, inductor/srn4018, connector/plug-3mm81, world/bench-touch
device Desk {
    net V24 24V
    net V3V3 3.3V
    net GND ground
    feed: Plug2
    feed.P1 -- V24
    feed.P2 -- GND
    j: Plug2
    j.P1 -- V24
    j.P2 -- GND
    V24 -- cin: Cap(4.7uF, volts: 50V) -- GND
    buck: Ap63203wu7
    buck.VIN -- V24
    buck.EN -- V24
    buck.GND -- GND
    buck.SW -- coil: Srn4018(4.7uH) -- V3V3
    buck.FB -- V3V3
    V3V3 -- cout1: Cap(22uF, volts: 10V) -- GND
    V3V3 -- cout2: Cap(22uF, volts: 10V) -- GND
    V3V3 -- rload: Res(LOAD) -- GND
    harness {
        psu: Source
        psu.P -- feed.P1
        psu.N -- GND
    }
    limits { supply-current 1A }
}
";
const FAR_END: &str = "use passive, connector/plug-3mm81
device FarEnd {
    net V24 24V
    net GND ground
    j: Plug2
    j.P1 -- V24
    j.P2 -- GND
    V24 -- r: Res(10k) -- GND
    limits { supply-current 5mA }
}
";
const PAIR: &str = "use desk, last
machine Pair {
    desk: Desk { with psu }
    last: FarEnd
    cable tail from desk/j to last/j { length 1000mm; section 0.5mm2; wire P1 to P1; wire P2 to P2 }
    limits { ambient -10C..40C }
}
scenario all for 1s {
    expect volts desk/V3V3 3.2V..3.4V from 60ms
}
";

/// A converter that rests between its bursts beside a cable: the supplies go at paces of their own, and what the coil gives in a long step
/// has to be what the net behind it hears of.
#[test]
fn a_converter_that_rests_beside_a_cable() {
    for load in ["330ohm", "1k", "10k"] {
        let root = written(
            &format!("machine-rests-{load}"),
            &[
                ("nihilo.toml", "[machine]\nname = \"pair\"\n"),
                ("hw/main.nhl", PAIR),
                ("desk/nihilo.toml", "[device]\nname = \"desk\"\n"),
                ("desk/hw/main.nhl", &DESK.replace("LOAD", load)),
                ("last/nihilo.toml", "[device]\nname = \"last\"\n"),
                ("last/hw/main.nhl", FAR_END),
            ],
        );
        let m = made(&root);
        let r = m.play(&m.with("all", &[]), Fidelity::Fast, &["desk/V3V3"]).report;
        println!("{load}: {:?} {:.3} s", r.checks.iter().map(|c| &c.measured).collect::<Vec<_>>(), r.host_seconds);
        assert!(r.passed, "{load}: {:#?}", r.checks);
    }
}
