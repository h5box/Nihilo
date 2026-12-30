//! Packets through the air: who hears them, when, and that no cut in a run changes it.

mod fake;

use nihilo_ir::{Design, NodeReport};
use nihilo_native::{Image, RunOptions, Session};

const DEVICE: &str = r#"
use test/ether, world/bench-supply
device Talk {
    net VDD 5V
    net GND ground
    set: Portable
    set.VDD -- VDD
    set.VSS -- GND
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
        a: Ether
        b: Ether
    }
}
scenario talk for 10ms {
    at 1ms send a "one."
    at 1ms send b "two."
    at 1050us send a "three."
    at 3ms send b "?."
    // It hears nothing while it is off, not even what was sent before.
    at 4950us send a "late."
    at 5ms set power.volts 0V
    at 6ms send a "gone."
    at 7ms set power.volts 5V
    at 8ms send a "back."
}
scenario apart for 3ms {
    nodes 2
    at 1ms node 0 send a "one."
}
"#;

fn built() -> (Design, Image) {
    fake::bench(DEVICE, None)
}

/// Microseconds, part and text.
fn heard(n: &NodeReport) -> Vec<(u64, String, String)> {
    n.log.iter().map(|l| ((l.at * 1e6).round() as u64, l.part.clone(), l.text.clone())).collect()
}

#[test]
fn everybody_else_hears_it_a_little_later() {
    let (d, image) = built();
    let r = fake::run(&image, &d, "talk");
    let expected = [
        (1100, "b", "one."),
        (1100, "set", "one."),
        (1100, "a", "two."),
        (1100, "set", "two."),
        (1150, "b", "three."),
        (1150, "set", "three."),
        (3100, "a", "?."),
        (3100, "set", "?."),
        // Both answer, and hear each other.
        (3200, "b", "yes."),
        (3200, "set", "yes."),
        (3200, "a", "yes."),
        (3200, "b", "yes."),
        (5050, "b", "late."),
        (6100, "b", "gone."),
        (8100, "b", "back."),
        (8100, "set", "back."),
    ];
    // Who of several hears a packet first has the order of the parts.
    let order = |v: &mut Vec<(u64, String, String)>| v.sort();
    let mut got = heard(&r.nodes[0]);
    let mut want: Vec<_> = expected.iter().map(|(t, p, w)| (*t, p.to_string(), w.to_string())).collect();
    order(&mut got);
    order(&mut want);
    assert_eq!(got, want);
}

#[test]
fn another_device_hears_nothing() {
    let (d, image) = built();
    let r = fake::run(&image, &d, "apart");
    assert_eq!(heard(&r.nodes[0]).len(), 2);
    assert_eq!(heard(&r.nodes[1]), []);
}

/// Also while packets are on their way, and in another process.
#[test]
fn a_run_cut_into_pieces() {
    let (d, image) = built();
    let sc = fake::scenario(&d, "talk");
    let begun = || {
        let mut s = fake::witnessed(&image, &d, sc);
        s.begin(&d, sc, &RunOptions::default()).unwrap();
        s
    };
    let end = |s: &mut Session| {
        s.run_until(sc.duration).unwrap();
        (heard(&s.report().unwrap()[0]), s.snapshot().unwrap().bytes().unwrap().to_vec())
    };
    let whole = end(&mut begun());
    for at in [1.00005e-3, 1.07e-3, 3.15e-3, 4.99e-3] {
        let mut one = begun();
        one.run_until(at).unwrap();
        let there = one.snapshot().unwrap();
        let mut other = begun();
        other.restore(&there).unwrap();
        assert!(end(&mut one) == whole && end(&mut other) == whole, "cut at {at}");
    }
}
