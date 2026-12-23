//! First steps of the circuit: what can be computed by hand.

#[path = "circuit/bench.rs"]
mod bench;
#[path = "circuit/device.rs"]
#[allow(dead_code)]
mod device;

use bench::*;
use device::*;

#[test]
fn a_capacitor_charges_through_a_resistor() {
    let mut b = Bench::new();
    b.supply("V5", 5.0);
    b.source("host", "V5", 5.0, 0.05);
    b.capacitor("bulk", "V5", "GND", 10e-6);
    b.resistor("r", "V5", "OUT", 1e3);
    b.capacitor("c", "OUT", "GND", 100e-9);
    let d = Device::of(&b);
    let (v5, out) = (d.net("V5"), d.net("OUT"));
    let mut script = String::new();
    for i in 0..=20 {
        script += &format!("{} volts {v5} {out}\n", 50_000_000 * i);
    }
    script += "1000000000 stats\n1000000000 end\n";
    let r = d.run(&script, &["exact"]);
    for l in &r.lines {
        println!("{l}");
    }
    assert_eq!(r.error(), None);
}
