//! A whole converter against ngspice: the TPS54202 of the registry, whose model looks at the current
//! once in a period and in `fast` sees only the mean of it, and a circuit that makes every pulse with a
//! comparator and a latch. Both know the same gain, limit and losses; what is compared is what
//! the looking and the averaging leave out.

use nihilo_ir::{Design, Fidelity};
use nihilo_lang::{Project, Registry, compile};
use nihilo_native::{Image, RunOptions, Session, SessionOptions, build_with, final_word, run_scenario, windows};
use std::path::{Path, PathBuf};
use std::process::Command;

type Wave = Vec<(f64, f64)>;

const PERIOD: f64 = 2e-6;

fn here() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/converter")
}

/// `bench` is the part whose bench it uses.
fn project(dir: &Path, bench: &str) -> (Project, Design) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry");
    let mut project = Project::load(dir).unwrap_or_else(|d| panic!("{:?}", d.0));
    let mut registry = Registry::default();
    registry.add_dir(&root);
    registry.add_dir(&root.join("power").join(bench).join("test/packages"));
    project.registry = registry;
    let compiled = compile(&project);
    let d = compiled.design.unwrap_or_else(|| panic!("{:?}", compiled.diags.0));
    (project, d)
}

/// The device and its simulator.
fn built() -> (Design, Image) {
    let (project, d) = project(&here(), "tps54202");
    let image = build_with(&project, &d, &[]).unwrap_or_else(|d| panic!("{:?}", d.0));
    (d, image)
}

/// OUT and MAIN.
fn ours(fidelity: Fidelity) -> [Wave; 2] {
    let (d, image) = built();
    let sc = &d.scenarios[0];
    let net = |name: &str| d.nets.iter().position(|n| n.name == name).unwrap();
    let nets = [net("VOUT"), net("MAIN")];
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: sc.nodes, chain: sc.chain }).unwrap();
    let report = run_scenario(&mut s, &d, sc, &RunOptions { waves: nets.to_vec(), frames_every: None, ..RunOptions::default() }).unwrap();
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
    for fidelity in [Fidelity::Fast, Fidelity::Fine, Fidelity::Exact] {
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

/// Whether the mean may stand for the pulses is found out from the same state both ways. That what is compared are pulses
/// shows at SW, which goes from below ground to the supply only with them.
#[test]
fn the_mean_leaves_out_nothing_but_pulses() {
    let (d, image) = built();
    assert_eq!(final_word(&d), Fidelity::Fine);
    let sc = &d.scenarios[0];
    let net = |name: &str| d.nets.iter().position(|n| n.name == name).unwrap();
    let found = windows(&image, &d, sc, &|_| Ok(())).unwrap();
    println!("{found:?}");
    // It comes up after 1 ms, and the heaviest load is the last.
    assert_eq!(found.len(), 2);
    assert!(found[0].at < 2e-3 && found[1].at + found[1].seconds > 8.5e-3, "{found:?}");
    for w in &found {
        let (worst, share) = w.worst(&d).unwrap();
        assert!(share < 0.02, "{share} at {}", d.nets[worst].name);
        assert!(w.amps[0] > 0.0 && (w.amps[1] / w.amps[0] - 1.0).abs() < 0.03, "{:?}", w.amps);
        assert!(w.nets.iter().any(|(_, [mean, pulses])| mean != pulses), "nothing was switched");
    }

    let options = SessionOptions { fidelity: Fidelity::Fine, nodes: sc.nodes, chain: sc.chain };
    let mut s = Session::start(&image, &d, &options).unwrap();
    s.begin(&d, sc, &RunOptions::default()).unwrap();
    s.run_until(6.2e-3).unwrap();
    let state = s.snapshot().unwrap();
    for pulses in [false, true, false] {
        s.restore(&state).unwrap();
        if pulses {
            s.every_pulse().unwrap();
        }
        s.reset_stats().unwrap();
        s.run_until(6.4e-3).unwrap();
        let report = &s.report().unwrap()[0];
        // Which circuit keeps the processor busy, and that it is the pulses.
        println!("{:?}", report.laborious);
        if let Some(l) = &report.laborious {
            assert_eq!(l.bridges, [d.parts.iter().position(|p| p.path == "u").unwrap()]);
            // The rest is the supply, which follows each pulse.
            assert!(l.share > 0.5 && l.share < 1.0);
        }
        assert_eq!(pulses, report.laborious.as_ref().is_some_and(|l| l.pace > 5.0));
        let sw = &report.nets[net("SW")];
        println!("{pulses}: {} V to {} V", sw.min_volts, sw.max_volts);
        assert_eq!(pulses, sw.min_volts < 0.0 && sw.max_volts > 11.0);
        // 5.1 V of the divider, and what 0.5 A lose in the coil.
        assert!((sw.avg_volts - 5.11).abs() < 0.05, "{}", sw.avg_volts);
    }
}

/// The highest voltage at the output, that at the end, the lowest at SW and the largest current of the chip.
fn started(dir: &Path, fidelity: Fidelity) -> [f64; 4] {
    let (project, d) = project(dir, "lmr14050");
    let image = build_with(&project, &d, &[]).unwrap_or_else(|d| panic!("{:?}", d.0));
    let sc = &d.scenarios[0];
    let net = |name: &str| d.nets.iter().position(|n| n.name == name).unwrap();
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: sc.nodes, chain: sc.chain }).unwrap();
    let report =
        run_scenario(&mut s, &d, sc, &RunOptions { waves: vec![net("VOUT"), net("SW")], frames_every: None, ..RunOptions::default() })
            .unwrap();
    let wave = |n: usize| &report.nodes[0].waves.iter().find(|w| w.net == n).unwrap().points;
    let out = wave(net("VOUT"));
    let highest = out.iter().map(|p| p.1).fold(f64::MIN, f64::max);
    let lowest = wave(net("SW")).iter().map(|p| p.1).fold(f64::MAX, f64::min);
    // Two capacitors of 22 uF: what fills them comes through the coil on top of the load.
    let steepest = out.windows(2).filter(|w| w[1].0 - w[0].0 > 1e-6).map(|w| (w[1].1 - w[0].1) / (w[1].0 - w[0].0)).fold(0.0, f64::max);
    [highest, mean(out, 15e-3, 16e-3), lowest, steepest * 44e-6]
}

/// With its diode outside and a small capacitor at the output it comes up without a leap, although the steps of its frequency lie on
/// the way, and the mean says the same as the pulses. Equation 1 of the datasheet: 0.75 V at the divider are 5.025 V.
#[test]
fn it_starts_into_a_load_without_a_leap() {
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        let [highest, end, lowest, fills] = started(&here().join("diode"), fidelity);
        println!("{fidelity:?}: {highest:.3} V at most, {end:.3} V at the end, SW {lowest:.3} V, {fills:.2} A into the capacitors");
        assert!(highest < 5.15, "{fidelity:?}: {highest} V");
        assert!((end - 5.025).abs() < 0.03, "{fidelity:?}: {end} V");
        assert!(lowest > -1.0, "{fidelity:?}: {lowest} V at SW");
        // The limit of the chip is 7.9 A, and 2 A go into the load.
        assert!(fills < 5.9, "{fidelity:?}: {fills} A");
    }
}

/// Without the diode nothing carries the current of the coil while the switch is open: SW goes below what the chip bears, -3 V,
/// also where only the mean is computed.
#[test]
fn a_diode_that_is_missing_shows() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-diode");
    std::fs::create_dir_all(&dir).unwrap();
    let from = here().join("diode");
    std::fs::copy(from.join("nihilo.toml"), dir.join("nihilo.toml")).unwrap();
    let text = std::fs::read_to_string(from.join("main.nhl")).unwrap();
    let without: Vec<&str> = text.lines().filter(|l| !l.trim_start().starts_with("d.") && !l.contains("BenchSchottky")).collect();
    assert_eq!(without.len() + 3, text.lines().count());
    std::fs::write(dir.join("main.nhl"), without.join("\n")).unwrap();
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        let [.., lowest, _] = started(&dir, fidelity);
        println!("{fidelity:?}: SW {lowest:.3} V");
        assert!(lowest < -3.0, "{fidelity:?}: {lowest} V at SW");
    }
}

/// A converter on its bench, when `efficient` loads it fully, and of that: V at the input and the output, A, V that its switch and its coil
/// then keep by their documents.
type Loaded = (&'static str, f64, [f64; 5]);

/// The diode on the board gets its current and its heat from the mean, too, and the chip keeps what is its own. Judged by the
/// run that computes each pulse, in which the diode itself carries the current while the switch is open, and by the share of
/// the period for which it does: that in which the volt-seconds of the coil come to nothing.
#[test]
fn the_diode_outside_gets_its_heat_from_the_mean_too() {
    let loaded: [Loaded; 4] = [
        ("lmr16030", 17e-3, [24.0, 5.0, 3.0, 0.465, 0.06]),
        ("lmr16030", 27e-3, [48.0, 5.0, 3.0, 0.465, 0.06]),
        ("tps54331", 17e-3, [14.0, 3.3, 3.0, 0.24, 0.06]),
        ("xl1509", 10e-3, [12.0, 5.0, 2.0, 1.2, 0.08]),
    ];
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/power");
    for (name, from, [input, output, amps, switch, coil]) in loaded {
        let (project, d) = project(&root.join(name).join("test"), name);
        let image = build_with(&project, &d, &[]).unwrap_or_else(|d| panic!("{:?}", d.0));
        let sc = d.scenarios.iter().find(|s| s.name == "efficient").unwrap();
        let [chip, diode] = ["u", "d"].map(|path| d.parts.iter().position(|p| p.path == path).unwrap());
        let [fast, exact] = [Fidelity::Fast, Fidelity::Exact].map(|fidelity| {
            let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: sc.nodes, chain: sc.chain }).unwrap();
            s.begin(&d, sc, &RunOptions::default()).unwrap();
            s.run_until(from).unwrap();
            s.reset_stats().unwrap();
            s.run_until(from + 1e-3).unwrap();
            s.report().unwrap()[0].parts.clone()
        });
        let [own, whole] = [&fast, &exact].map(|r| [r[chip].avg_watts, r[diode].avg_watts, r[diode].avg_amps, r[diode].peak_volts]);
        let drop = whole[1] / whole[2];
        let share = amps * (input - switch - output - coil) / (input - switch + drop);
        println!(
            "{name} from {input} V, mean and pulses: chip {:.3} and {:.3} W, diode {:.3} and {:.3} W",
            own[0], whole[0], own[1], whole[1]
        );
        println!("    diode {:.3} and {:.3} A, {share:.3} A by the coil; {:.1} and {:.1} V", own[2], whole[2], own[3], whole[3]);
        let near = |what: &str, a: f64, b: f64, most: f64| assert!((a / b - 1.0).abs() < most, "{name}: {what}: {a}, not {b}");
        near("W of the chip", own[0], whole[0], 0.1);
        near("W of the diode", own[1], whole[1], 0.01);
        near("A of the diode", own[2], whole[2], 0.01);
        near("A of the diode by the coil", own[2], share, 0.02);
        near("V that the diode blocks", own[3], whole[3], 0.05);
    }
}

/// Where nothing goes by a mean the final word stays what it was: every device without a bridge that drives a coil.
#[test]
fn without_a_bridge_nothing_changes() {
    let (_, d) = project(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../nihilo-lab/tests/plan/blink"), "tps54202");
    assert_eq!(final_word(&d), Fidelity::Exact);
}

/// The input climbs while the first pulses tell the converter what its coil is, and the pauses at the lower frequencies
/// what the divider at FB is. Whatever it takes them for then, it has to come up and to stand still.
#[test]
fn an_input_that_comes_up_slowly() {
    let (project, d) = project(&here().join("slow"), "lmr16030");
    let image = build_with(&project, &d, &[]).unwrap_or_else(|d| panic!("{:?}", d.0));
    let net = |name: &str| d.nets.iter().position(|n| n.name == name).unwrap();
    // 0.75 V at FB behind 151 and 10 kohm.
    let due = 0.75 * (1.0 + 151.0 / 10.0);
    for sc in &d.scenarios {
        let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain }).unwrap();
        let options = RunOptions { waves: vec![net("VOUT"), net("SW")], frames_every: None, ..RunOptions::default() };
        let report = run_scenario(&mut s, &d, sc, &options).unwrap();
        let ends = |name: &str| {
            let w = report.nodes[0].waves.iter().find(|w| w.net == net(name)).unwrap();
            let last = w.points.iter().filter(|p| p.0 > sc.duration - 2e-3).map(|p| p.1);
            last.fold([f64::MAX, f64::MIN], |[low, high], v| [low.min(v), high.max(v)])
        };
        let (out, sw) = (ends("VOUT"), ends("SW"));
        println!("{}: {out:?} V, SW {sw:?} V", sc.name);
        assert!(out.iter().all(|v| (v / due - 1.0).abs() < 0.01), "{}: {out:?} V instead of {due}", sc.name);
        assert!(sw[1] - sw[0] < 1.0, "{}: the mean at SW swings within {sw:?} V", sc.name);
    }
}
