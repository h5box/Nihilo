//! Real devices that are touched from outside all the time: what is left behind depends
//! neither on the pieces a run is cut into nor on snapshots on the way.

mod fake;

use fake::Random;
use nihilo_ir::{Design, Scenario};
use nihilo_native::{Image, Injection, RunOptions, Session, Snapshot};

/// What somebody does at a moment.
#[derive(Clone, Debug)]
enum Touch {
    Set(usize, String, f64, f64),
    Pulse(usize, String, f64, f64),
    Ambient(f64, f64),
    Send(usize, Vec<u8>),
    Param(usize, String, String, f64),
    Inject(usize, Injection),
    Hold(bool),
    Forget,
}

type Moment = (f64, Option<usize>, Touch);

fn touch(d: &Design, r: &mut Random) -> Touch {
    let length = |r: &mut Random| *r.pick(&[0.0, 1e-12, 7e-9, 1e-6, 0.4e-3, 13e-3, 0.1]);
    let knobs: Vec<(usize, &str, f64, f64)> = (0..d.parts.len())
        .flat_map(|p| {
            d.def(p).stimuli.iter().map(move |s| (p, s.name.as_str(), s.range.map_or(0.0, |r| r.min), s.range.map_or(1.0, |r| r.max)))
        })
        .collect();
    let (part, name, min, max) = *r.pick(&knobs);
    let value = if r.below(3) == 0 { *r.pick(&[min, max]) } else { min + (max - min) * r.below(1000) as f64 / 999.0 };
    let net = loop {
        let net = r.below(d.nets.len() as u64) as usize;
        if net != d.ground {
            break net;
        }
    };
    let ohms = *r.pick(&[0.5, 330.0, 1e6]);
    match r.below(12) {
        0..=2 => Touch::Set(part, name.into(), value, length(r)),
        3..=4 => Touch::Pulse(part, name.into(), value, length(r).max(1e-12)),
        5 => Touch::Ambient(r.below(120) as f64 - 40.0, length(r)),
        6 => {
            let reader = d.parts.iter().position(|p| p.path == "term").unwrap();
            Touch::Send(reader, (0..=r.below(5)).map(|_| r.below(256) as u8).collect())
        }
        7 => {
            let elements: Vec<_> = (0..d.parts.len()).flat_map(|p| d.parts[p].elements.iter().map(move |e| (p, e))).collect();
            let resistors: Vec<_> = elements.iter().filter(|(_, e)| e.params.contains_key("ohms") && e.params["ohms"] > 0.0).collect();
            let (part, e) = r.pick(&resistors);
            Touch::Param(*part, e.name.clone(), "ohms".into(), e.params["ohms"] * *r.pick(&[0.5, 1.0, 3.0]))
        }
        8 => Touch::Inject(net, Injection::Discharge { volts: *r.pick(&[-8000.0, 2000.0]), farads: 100e-12, ohms: 1500.0 }),
        9 => {
            let hertz = *r.pick(&[1e3, 77e3]);
            let what = [
                Injection::None,
                Injection::Source { volts: r.below(100) as f64 / 10.0 - 2.0, ohms },
                Injection::Sine { offset: 1.0, amplitude: 2.0, hertz, ohms },
            ];
            Touch::Inject(net, *r.pick(&what))
        }
        10 => Touch::Hold(r.below(2) == 0),
        _ => Touch::Forget,
    }
}

fn apply(s: &mut Session, node: Option<usize>, what: &Touch) {
    match what.clone() {
        Touch::Set(part, name, value, over) => s.stimulus(node, part, &name, value, over),
        Touch::Pulse(part, name, value, hold) => s.pulse(node, part, &name, value, hold),
        Touch::Ambient(celsius, over) => s.ambient(node, celsius, over),
        Touch::Send(part, bytes) => s.send(node, part, &bytes),
        Touch::Param(part, element, param, value) => s.param(node, part, &element, &param, value),
        Touch::Inject(net, what) => s.inject(node, net, what),
        Touch::Hold(hold) => s.hold_core(node, hold),
        Touch::Forget => s.reset_stats(),
    }
    .unwrap_or_else(|e| panic!("{what:?}: {e:?}"));
}

fn outcome(s: &mut Session) -> (String, Vec<u8>) {
    let mut r = s.finish().unwrap();
    r.host_seconds = 0.0;
    (serde_json::to_string(&r).unwrap(), s.snapshot().unwrap().bytes().unwrap().to_vec())
}

/// In up to so many pieces, with a snapshot here and there that goes on in the other session.
fn go(s: &mut Session, other: &mut Session, to: f64, pieces: u64, r: &mut Random) {
    let from = s.now();
    let mut stops: Vec<f64> =
        (0..r.below(pieces + 1)).map(|_| from + (to - from) * (r.below(1 << 30) as f64 / (1u64 << 30) as f64)).collect();
    stops.sort_by(f64::total_cmp);
    for t in stops {
        s.run_until(t.max(s.now())).unwrap();
        if r.below(8) == 0 {
            let kept: Snapshot = s.snapshot().unwrap();
            // What happens here after the snapshot is nobody's business.
            s.run_until(s.now() + 1e-3).unwrap();
            other.restore(&kept).unwrap();
            std::mem::swap(s, other);
        }
    }
    s.run_until(to).unwrap();
}

fn touched((d, image): &(Design, Image), sc: &Scenario, end: f64, seeds: std::ops::Range<u64>) {
    for seed in seeds {
        let mut r = Random(0x70cc_4ed0 + seed * 0x9e37_79b9);
        let mut story: Vec<Moment> = (0..25)
            .map(|_| {
                let node = (r.below(3) > 0).then(|| r.below(sc.nodes as u64) as usize);
                (end * r.below(1_000_000) as f64 / 1e6, node, touch(d, &mut r))
            })
            .collect();
        story.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut run = |pieces: u64| {
            let options = RunOptions { waves: (1..d.nets.len()).collect(), frames_every: Some(0.003), ..RunOptions::default() };
            let mut s = fake::start(image, d, sc);
            let mut other = fake::start(image, d, sc);
            s.begin(d, sc, &options).unwrap();
            for (at, node, what) in &story {
                go(&mut s, &mut other, *at, pieces, &mut r);
                apply(&mut s, *node, what);
            }
            go(&mut s, &mut other, end, pieces, &mut r);
            outcome(&mut s)
        };
        let (whole, cut) = (run(0), run(12));
        if whole != cut {
            let differs = whole.0.bytes().zip(cut.0.bytes()).position(|(a, b)| a != b);
            let near = differs.map(|i| {
                (&whole.0[i.saturating_sub(200)..(i + 60).min(whole.0.len())], &cut.0[i.saturating_sub(200)..(i + 60).min(cut.0.len())])
            });
            let state = whole.1.iter().zip(&cut.1).position(|(a, b)| a != b);
            panic!(
                "seed {seed}: reports differ at {differs:?}: {near:#?}\nstates at {state:?} of {} and {}\n{story:#?}",
                whole.1.len(),
                cut.1.len()
            );
        }
    }
}

#[test]
fn the_example() {
    if let Some(device) = fake::example() {
        touched(&device, fake::scenario(&device.0, "boot"), 0.5, 0..fake::rounds(2));
    }
}

#[test]
fn three_of_them() {
    if let Some(device) = fake::example() {
        touched(&device, fake::scenario(&device.0, "relay"), 0.4, 0..fake::rounds(1));
    }
}
