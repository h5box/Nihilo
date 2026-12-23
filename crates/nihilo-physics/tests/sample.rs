//! The sample with a finished layout.

mod support;

use nihilo_physics::*;
use support::*;

#[test]
fn nothing_to_complain_about() {
    let (d, l) = sentinel();
    let (watts, amps, runs) = (sentinel_watts(&d), sentinel_amps(&d), [sentinel_run(&d)]);
    let clock = std::time::Instant::now();
    let r = report(&d, &l, &watts, &amps, &runs);
    println!("{:?}", clock.elapsed());
    show(&d, &r);
    let found = findings(&d, &r);
    assert!(found.0.is_empty(), "{:?}", found.0);
}

/// Seconds this thread has computed: other programs do not count.
fn busy() -> f64 {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
    text.split(' ').next().and_then(|t| t.parse::<f64>().ok()).unwrap_or(0.0) * 1e-9
}

#[test]
fn timing() {
    let (d, l) = sentinel();
    let (watts, amps, runs) = (sentinel_watts(&d), sentinel_amps(&d), [sentinel_run(&d)]);
    for _ in 0..3 {
        let start = busy();
        heat(&d, &l, &watts, 50.0);
        let heat = busy();
        rail_drop(&d, &l, &amps);
        let rails = busy();
        emissions(&d, &l, &runs);
        println!("heat {:.3} s, rails {:.3} s, emissions {:.3} s", heat - start, rails - heat, busy() - rails);
    }
}
