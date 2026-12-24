//! A whole converter against ngspice: the TPS54202 of the registry, whose model looks at the current
//! once in a period and in `fast` sees only the mean of it, and a circuit that makes every pulse with a
//! comparator and a latch. Both know the same gain, limit and losses; what is compared is what
//! the looking and the averaging leave out.

use nihilo_ir::Fidelity;
use nihilo_lang::{Project, Registry, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_with, run_scenario};
use std::path::{Path, PathBuf};
use std::process::Command;

type Wave = Vec<(f64, f64)>;

const PERIOD: f64 = 2e-6;

fn here() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/converter")
}

/// OUT and MAIN.
fn ours(fidelity: Fidelity) -> [Wave; 2] {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry");
    let mut project = Project::load(&here()).unwrap_or_else(|d| panic!("{:?}", d.0));
    let mut registry = Registry::default();
    registry.add_dir(&root);
    registry.add_dir(&root.join("power/tps54202/test/packages"));
    project.registry = registry;
    let compiled = compile(&project);
    let d = compiled.design.unwrap_or_else(|| panic!("{:?}", compiled.diags.0));
    let image = build_with(&project, &d, &[]).unwrap_or_else(|d| panic!("{:?}", d.0));
    let sc = &d.scenarios[0];
    let net = |name: &str| d.nets.iter().position(|n| n.name == name).unwrap();
    let nets = [net("VOUT"), net("MAIN")];
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: sc.nodes, chain: sc.chain }).unwrap();
    let report = run_scenario(&mut s, &d, sc, &RunOptions { waves: nets.to_vec(), frames_every: None }).unwrap();
    nets.map(|n| report.nodes[0].waves.iter().find(|w| w.net == n).unwrap().points.clone())
}

/// `None` without a referee.
fn theirs() -> Option<[Wave; 2]> {
    if !Command::new("ngspice").arg("--version").output().is_ok_and(|o| o.status.success()) {
        println!("ngspice is not installed: nothing is compared");
        return None;
    }
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("converter");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(here().join("buck.cir"), dir.join("buck.cir")).unwrap();
    let out = Command::new("ngspice").args(["-b", "buck.cir"]).current_dir(&dir).output().unwrap();
    let text = std::fs::read_to_string(dir.join("waves.txt")).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stderr)));
    let rows: Vec<Vec<f64>> = text.lines().map(|l| l.split_whitespace().map(|x| x.parse().unwrap()).collect()).collect();
    Some([1, 3].map(|column| rows.iter().map(|r| (r[0], r[column])).collect()))
}

/// Mean voltage between two times.
fn mean(w: &Wave, from: f64, to: f64) -> f64 {
    let at = |t: f64| {
        let i = w.partition_point(|p| p.0 <= t);
        match (i.checked_sub(1).map(|i| w[i]), w.get(i)) {
            (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0),
            (Some(a), None) => a.1,
            (None, b) => b.unwrap().1,
        }
    };
    let (first, last) = (w.partition_point(|p| p.0 <= from), w.partition_point(|p| p.0 < to));
    let mut points = vec![(from, at(from))];
    points.extend(&w[first..last.max(first)]);
    points.push((to, at(to)));
    points.windows(2).map(|p| (p[1].0 - p[0].0) * (p[0].1 + p[1].1) / 2.0).sum::<f64>() / (to - from)
}

#[test]
fn a_whole_converter_does_what_every_pulse_of_it_does() {
    let Some(theirs) = theirs() else { return };
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        let ours = ours(fidelity);
        // The mean of every period, and by how many volts it may differ. The first 0.3 ms of the start are
        // left out: there the shortest pulse of the comparator decides, which the chip does not name.
        let parts = [
            ("starts", 0.65e-3, 6.0e-3, 0.03),
            ("holds", 6.0e-3, 6.5e-3, 0.015),
            ("steps", 6.5e-3, 8.5e-3, 0.02),
            ("is at its limit", 8.5e-3, 8.8e-3, 0.04),
        ];
        for (what, from, to, most) in parts {
            let count = ((to - from) / PERIOD).round() as usize;
            let gap = |i: usize| {
                let t = from + i as f64 * PERIOD;
                (mean(&ours[0], t, t + PERIOD) - mean(&theirs[0], t, t + PERIOD), t)
            };
            let (volts, at) = (0..count).map(gap).max_by(|a, b| a.0.abs().total_cmp(&b.0.abs())).unwrap();
            println!("{fidelity:?} {what}: {:.1} mV at {:.3} ms", volts * 1e3, at * 1e3);
            assert!(volts.abs() < most, "{fidelity:?} {what}: {volts} V at {at} s");
        }
        for (load, from) in [("0.5 A", 6.3e-3), ("1.5 A", 7.3e-3)] {
            let amps = [&ours, &theirs].map(|w| (12.0 - mean(&w[1], from, from + 0.2e-3)) / 0.05);
            println!("{fidelity:?} takes {:.1} mA for {load}, {:.1} mA in ngspice", amps[0] * 1e3, amps[1] * 1e3);
            assert!((amps[0] / amps[1] - 1.0).abs() < 0.015, "{fidelity:?} takes {} A for {load}, not {}", amps[0], amps[1]);
        }
    }
}
