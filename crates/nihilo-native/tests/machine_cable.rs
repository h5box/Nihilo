//! A long thin cable between a battery and a load that comes and goes. The referee knows both of its
//! wires, each with its resistance and half of the inductance, and so also the shift of the ground.

mod machines;

use machines::{cut, made, written};
use nihilo_ir::machine::MachineAction;
use nihilo_ir::{Action, Fidelity};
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

/// Volts at the load against its own ground, at these times.
fn referee(ohms: f64, henries: f64, damping: f64, times: &[f64], stop: f64) -> Option<Vec<f64>> {
    let mut text = String::from("* cable\nVs s 0 PWL(0 0 1n 12)\nRs s a 0.05\n");
    for (name, from, to) in [("p", "a", "b"), ("n", "g", "0")] {
        text +=
            &format!("R{name} {from} m{name} {ohms}\nL{name} m{name} {to} {}\nRz{name} m{name} {to} {}\n", henries / 2.0, damping / 2.0);
    }
    text += "Rc b k 0.02\nC k g 10u IC=0\n";
    text += "Iload b g PWL(0 0 400u 0 400.01u 2 700u 2 700.01u 0)\n.options reltol=1e-5\n";
    text += &format!(
        ".tran 100n {stop} 0 100n UIC\n.control\nrun\nset wr_singlescale\nset numdgt=9\nwrdata out.txt v(b,g)\nquit\n.endc\n.end\n"
    );
    let dir = written("referee-cable", &[("cable.cir", &text)]);
    let out = Command::new("ngspice").current_dir(&dir).args(["-b", "cable.cir"]).output().ok()?;
    let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    let table = std::fs::read_to_string(dir.join("out.txt")).unwrap_or_else(|_| panic!("{said}"));
    let points: Vec<(f64, f64)> = (table.lines())
        .filter_map(|l| {
            let mut n = l.split_whitespace().map(|x| x.parse::<f64>());
            Some((n.next()?.ok()?, n.next()?.ok()?))
        })
        .collect();
    Some(times.iter().map(|t| at(&points, *t)).collect())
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
    let Some(right) = referee(ohms, henries, damping, &times, sc.duration) else { return println!("no ngspice") };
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
    }
    // Interrupted under load: no spark of kilovolts, and the load is dead.
    let sc = m.with("loaded", &[(400e-6, amps(2.0)), (600e-6, cut(0, Some(1), None))]);
    let p = m.play(&sc, Fidelity::Fast, &["drain/V12"]);
    assert!(at(&p.report.nodes[0].waves[0].points, 990e-6) < 1.0);
    assert!(p.report.nodes[0].nets.iter().all(|n| n.max_volts < 25.0 && n.min_volts > -13.0));
}
