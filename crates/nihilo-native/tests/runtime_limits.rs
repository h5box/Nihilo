//! What is kept of a run that is too long to keep everything. With a thousandth of the
//! usual room it has to agree with the same run that had enough.

mod fake;

use nihilo_ir::{Action, Design, Expect, Expectation, Frame, NodeReport, Range, Scenario, Step, Wave};
use nihilo_native::session::Tweaks;
use nihilo_native::{Image, Injection, RunOptions, Session};

const DEVICE: &str = r#"
use test/witness, test/rogue, test/display, passive, world/bench-supply
device Long {
    net VDD 5V
    net GND ground
    net FAST
    net SLOW
    fast: Witness(1us)
    fast.VDD -- VDD
    fast.VSS -- GND
    fast.OUT -- FAST
    slow: Witness(70us)
    slow.VDD -- VDD
    slow.VSS -- GND
    slow.OUT -- SLOW
    sign: Sign
    sign.VDD -- VDD
    sign.VSS -- GND
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
        rogue: Rogue
        rogue.X -- VDD
        rogue.GND -- GND
    }
}
scenario long for 40ms { }
"#;

const TIGHT: usize = 1000;
/// Of all curves of a device, with that.
const POINTS: usize = (4 << 20) / TIGHT;

fn device() -> (Design, Image) {
    fake::bench(DEVICE, None)
}

/// `sine`: for a while SLOW is a sine instead of what drives it.
fn run(d: &Design, image: &Image, sc: &Scenario, tight: usize, every: Option<f64>, waves: &[&str], sine: bool) -> NodeReport {
    let tweaks = Tweaks { tight, ..Tweaks::default() };
    let mut s = Session::start_with(image, d, &fake::options(sc), &tweaks).unwrap();
    let waves = waves.iter().map(|n| d.net_by_name(n).unwrap()).collect();
    s.begin(d, sc, &RunOptions { waves, frames_every: every, ..RunOptions::default() }).unwrap();
    if sine {
        s.run_until(0.0123).unwrap();
        let sine = Injection::Sine { offset: 2.0, amplitude: 1.5, hertz: 37e3, ohms: 1.0 };
        s.inject(None, d.net_by_name("SLOW").unwrap(), sine).unwrap();
        s.run_until(0.0234).unwrap();
        s.inject(None, d.net_by_name("SLOW").unwrap(), Injection::None).unwrap();
    }
    s.run_until(sc.duration).unwrap();
    s.finish().unwrap().nodes.remove(0)
}

/// Less than a tick apart is the same moment, s.
const SAME: f64 = 1e-13;

/// Lowest, highest and mean voltage between two moments. What happens at exactly these
/// moments is not between them.
fn between(points: &[(f64, f64)], from: f64, to: f64) -> (f64, f64, f64) {
    let (mut low, mut high, mut area) = (f64::MAX, f64::MIN, 0.0);
    let first = points.partition_point(|p| p.0 < from).saturating_sub(1);
    for p in points[first..].windows(2).take_while(|p| p[0].0 <= to) {
        let ((t0, v0), (t1, v1)) = (p[0], p[1]);
        let at = |t: f64| if t1 > t0 { v0 + (v1 - v0) * (t - t0) / (t1 - t0) } else { v0 };
        let (a, b) = (t0.max(from), t1.min(to));
        if b > a + SAME {
            (low, high) = (low.min(at(a)).min(at(b)), high.max(at(a)).max(at(b)));
            area += (at(a) + at(b)) / 2.0 * (b - a);
        } else if t0 == t1 && t0 > from + SAME && t0 < to - SAME {
            (low, high) = (low.min(v0).min(v1), high.max(v0).max(v1));
        }
    }
    (low, high, area / (to - from))
}

/// Every piece is as the truth, every step of a stretch comes down to the same three
/// numbers. How much time the pieces cover.
fn agrees(kept: &Wave, truth: &Wave) -> f64 {
    assert!(truth.pulses.is_none() && kept.net == truth.net);
    assert_eq!((kept.points.first(), kept.points.last()), (truth.points.first(), truth.points.last()));
    let mut whole = 0.0;
    for (_, piece) in kept.pieces() {
        let begin = truth.points.partition_point(|p| p.0 < piece[0].0);
        let same = (begin..begin + 4).any(|b| truth.points.get(b..b + piece.len()) == Some(piece));
        assert!(same, "{} points from {} s on are not those of the truth", piece.len(), piece[0].0);
        whole += piece[piece.len() - 1].0 - piece[0].0;
    }
    let step = kept.pulses.as_ref().unwrap().step;
    for (from, to) in kept.gaps() {
        let mut t = from;
        while t < to {
            let next = (((t / step + 1e-6).floor() + 1.0) * step).min(to);
            let (a, b) = (between(&kept.points, t, next), between(&truth.points, t, next));
            let near = |x: f64, y: f64| (x - y).abs() < 1e-6;
            assert!(near(a.0, b.0) && near(a.1, b.1) && near(a.2, b.2), "from {t} to {next} s it is {a:?}, not {b:?}");
            t = next;
        }
    }
    whole
}

fn set(d: &Design, at: f64, part: &str, stimulus: &str, value: f64, over: f64) -> Step {
    let part = d.part_by_path(part).unwrap();
    Step { at, node: None, action: Action::Set { part, stimulus: stimulus.into(), value, over } }
}

#[test]
fn curves_are_thinned_out() {
    let (d, image) = device();
    let mut sc = d.scenarios[0].clone();
    // One moment of each kind: a step, a complaint a little later, a verdict.
    sc.steps = vec![set(&d, 0.017, "rogue", "mood", 22.0, 0.0)];
    let range = Range::new(4.9, 5.1);
    sc.expects = vec![Expect {
        node: None,
        check: Expectation::Volts { net: d.net_by_name("VDD").unwrap(), range, from: 0.001, to: 0.029 },
        text: "supplied".into(),
        origin: None,
    }];
    let nets = ["VDD", "FAST", "SLOW"];
    let of = |tight| run(&d, &image, &sc, tight, None, &nets, true);
    let (truth, kept) = (of(1), of(TIGHT));
    // Nothing but the curves is different.
    assert_eq!(NodeReport { waves: truth.waves.clone(), ..kept.clone() }, truth);
    let count = |n: &NodeReport| n.waves.iter().map(|w| w.points.len()).sum::<usize>();
    assert!(count(&truth) > 15 * POINTS && count(&kept) <= POINTS, "{} and {} points", count(&truth), count(&kept));
    let faults: Vec<f64> = kept.log.iter().filter(|l| l.fault).map(|l| l.at).collect();
    assert_eq!(faults.len(), 6, "{:?}", kept.log);
    for (w, t) in kept.waves.iter().zip(&truth.waves) {
        if w.pulses.is_none() {
            assert_eq!(w, t);
            continue;
        }
        let whole = agrees(w, t);
        assert!(whole > 0.0 && whole < 0.03, "{whole} s of it are whole");
        let close = |t: f64| w.pieces().any(|(_, p)| p[0].0 <= t && p[p.len() - 1].0 > t);
        for t in [0.0, 0.017, faults[0], faults[1], 0.029, 0.0399] {
            assert!(close(t), "nothing whole of net {} at {t} s", d.nets[w.net].name);
        }
    }
    assert!(kept.waves.iter().filter(|w| w.pulses.is_some()).count() >= 1);
}

#[test]
fn looks_become_rarer() {
    let (d, image) = device();
    let mut sc = d.scenarios[0].clone();
    // The lamps go on and off one by one, faster and faster.
    let mut at = 0.0;
    for i in 0..60 {
        let over = 1.5e-3 / (1.0 + f64::from(i) / 8.0);
        sc.steps.push(set(&d, at, "sign", "lamps", if i % 2 == 0 { 32.0 } else { 0.0 }, over));
        at += over * 1.01;
    }
    assert!(at < sc.duration, "{at}");
    let every = 7e-6;
    let frames = |times: i32, tight| -> Vec<Frame> { run(&d, &image, &sc, tight, Some(every * f64::from(times)), &[], false).frames };
    let kept = frames(1, TIGHT);
    assert!(kept.len() > 100 && kept.len() < 300, "{} pictures", kept.len());
    let as_if = (0..12).map(|k| 1 << k).find(|times| frames(*times, 1) == kept);
    assert!(as_if.is_some_and(|times| times > 1), "pictures of no such run: as if {as_if:?}");
}

/// A log goes round through a hundred pages of a flash, and another one through as many. Of the sixty-four that had a place each was the one that
/// had rested longest when it came around again: all had been erased once.
#[test]
fn every_page_that_wears_is_counted() {
    let device = "use test/worn, passive, world/bench-supply
device Logs {
    net VDD 5V
    net GND ground
    one: Worn
    one.VDD -- VDD
    one.VSS -- GND
    other: Worn(pages: 50)
    other.VDD -- VDD
    other.VSS -- GND
    harness { power: BenchSupply; power.P -- VDD; power.N -- GND }
}
scenario long for 10.005ms { }";
    let (d, image) = fake::bench(device, None);
    let worn = run(&d, &image, &d.scenarios[0], 1, None, &[], false).worn;
    let times: Vec<u64> = worn.iter().map(|w| w.times).collect();
    let (one, other) = times.split_at(100);
    // A thousand times 10 us, less the start of the supply.
    assert!(one.iter().all(|t| (9..=10).contains(t)) && one.iter().sum::<u64>() >= 990, "{one:?}");
    assert!(other.len() == 50 && other.iter().all(|t| (19..=20).contains(t)), "{other:?}");
}
