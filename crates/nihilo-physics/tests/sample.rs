//! The sample with a finished layout.

mod support;

use nihilo_physics::*;
use support::*;

#[test]
fn numbers() {
    let (d, l) = sentinel();
    let runs = [sentinel_run(&d)];
    let clock = std::time::Instant::now();
    let r = emissions(&d, &l, &runs);
    println!("{:?}", clock.elapsed());
    for e in &r {
        println!("{:12} {:6.1} MHz {:6.1} of {:4.1} dBuV/m", d.nets[e.net].name, e.hertz / 1e6, e.dbuv_per_m, e.limit_dbuv_per_m);
    }
    for e in edges(&d, &runs) {
        println!("{:12} {e:?}", d.nets[e.net].name);
    }
}
