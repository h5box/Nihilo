//! The example with its real parts, touched from outside. Passes with a word about it
//! as long as one of the parts has not been written.

mod fake;

use fake::Random;
use nihilo_ir::{Design, ElementKind, NetId, Node, Part};
use nihilo_native::{Image, Injection, RunOptions, Session};

/// Ready to go through the scenario `boot`.
fn booting(d: &Design, image: &Image) -> Session {
    let sc = fake::scenario(d, "boot");
    let mut s = fake::start(image, d, sc);
    s.begin(d, sc, &RunOptions::default()).unwrap();
    s
}

/// The bytes of the flash do what the sources do, to the last bit.
#[test]
fn an_image_without_sources() {
    let Some((d, image)) = fake::example() else { return };
    let mut p = fake::example_project();
    let bytes = nihilo_native::build_firmware(&p, &d).unwrap().remove(0).image;
    std::fs::write(p.root.join("fw/found.bin"), bytes).unwrap();
    p.manifest.device.firmware = vec!["fw/found.bin".into()];
    let alone = nihilo_native::build(&p, &fake::compile(&p)).unwrap();
    let report = |image: &Image| {
        let mut s = booting(&d, image);
        s.run_until(1.2).unwrap();
        let mut nodes = s.report().unwrap();
        nodes.iter_mut().flat_map(|n| &mut n.firmware).for_each(|f| f.ram_bytes = 0);
        serde_json::to_string(&nodes).unwrap()
    };
    assert_eq!(report(&alone), report(&image));
}

/// By how much a spark moves its net within so many seconds.
fn moved_by(s: &mut Session, net: NetId, spark: Injection, seconds: f64) -> f64 {
    let kept = s.snapshot().unwrap();
    let volts = [Injection::None, spark].map(|what| {
        s.restore(&kept).unwrap();
        s.inject(None, net, what).unwrap();
        s.run_until(s.now() + seconds).unwrap();
        s.volts(0, net).unwrap()
    });
    s.restore(&kept).unwrap();
    volts[1] - volts[0]
}

/// A spark of two femtocoulombs moves a net of a picofarad by two millivolts and any
/// other by less, whatever the circuit was doing.
#[test]
fn a_spark_too_small_to_matter() {
    let Some((d, image)) = fake::example() else { return };
    let mut s = booting(&d, &image);
    let spark = Injection::Discharge { volts: 2.0, farads: 1e-15, ohms: 330.0 };
    let mut r = Random(5);
    let mut moments: Vec<f64> = (0..20).map(|_| r.below(1000) as f64 * 1e-3 + r.below(1000) as f64 * 1e-9).collect();
    moments.sort_by(f64::total_cmp);
    for at in moments {
        s.run_until(at).unwrap();
        for net in (0..d.nets.len()).filter(|n| *n != d.ground) {
            for seconds in [10e-12, 1e-9, 1e-6] {
                let moved = moved_by(&mut s, net, spark, seconds);
                assert!(moved.abs() < 5e-3, "{at} s, {}: {moved} V within {seconds} s", d.nets[net].name);
            }
        }
    }
}

/// Farads between a net and ground at `volts`, without what is plugged in: a spark
/// meets the open connector.
fn farads(d: &Design, net: NetId, volts: f64) -> f64 {
    let ends = |p: &Part, nodes: &[Node]| -> Vec<Option<NetId>> {
        nodes.iter().map(|n| if let Node::Pin(pin) = n { p.pins[*pin] } else { None }).collect()
    };
    let own = d.real_parts().flat_map(|(_, p)| p.elements.iter().map(move |e| (p, e)));
    let between = own.filter(|(p, e)| e.kind == ElementKind::Capacitor && ends(p, &e.nodes) == [Some(net), Some(d.ground)]);
    let left = |farads: f64, half: f64, floor: f64| {
        if half > 0.0 { farads * (floor + (1.0 - floor) / (1.0 + (volts / half).powi(2))) } else { farads }
    };
    between.map(|(_, e)| left(e.params["farads"], e.params["v_half"], e.params["floor"])).sum()
}

/// The charge of a person ends up in the capacitors of the supply, first in the one at the
/// regulator, and then through the damping resistor in the other.
#[test]
fn a_spark_into_the_supply() {
    let Some((d, image)) = fake::example() else { return };
    let mut s = booting(&d, &image);
    let [net, damp] = ["VBUS", "usb.damp"].map(|name| d.nets.iter().position(|n| n.name == name).unwrap());
    let (ohms, farads_of_a_person, seconds) = (1500.0, 100e-12, 1e-6);
    for at in [0.03, 0.150001, 0.2500013, 0.301, 0.9] {
        s.run_until(at).unwrap();
        let before = s.volts(0, net).unwrap();
        let (near, far) = (farads(&d, net, before), farads(&d, damp, before));
        let (arrives, shares) = (ohms * farads_of_a_person, 0.56 * near * far / (near + far));
        let left = shares / (shares - arrives) * ((-seconds / shares).exp() - (-seconds / arrives).exp());
        // Meanwhile no source feeds the board. What it draws is the same after either spark.
        let [up, down] =
            [2000.0, -2000.0].map(|volts| moved_by(&mut s, net, Injection::Discharge { volts, farads: farads_of_a_person, ohms }, seconds));
        let moved = (up - down) / 2.0;
        let expected = 2000.0 * farads_of_a_person / (near + far) * (1.0 + far / near * left);
        assert!((moved / expected - 1.0).abs() < 0.05, "{at} s: moved by {moved} V, not {expected} V");
    }
}

/// Until the USB source has seen the device it gives what flows through 22 kohm on CC,
/// and nothing for itself: `peak_amps` is what the device takes.
#[test]
fn a_source_that_waits_gives_nothing() {
    let Some((d, image)) = fake::example() else { return };
    let mut s = booting(&d, &image);
    s.run_until(0.14).unwrap();
    let waiting = s.report().unwrap()[0].supply.peak_amps;
    assert!(waiting < 1e-3, "{waiting} A before the source switches on");
    // From nothing, ngspice gives 5.39 A behind the low-pass of 1 us. The terminal has
    // charged the board a little by then.
    s.run_until(0.2).unwrap();
    let plugged = s.report().unwrap()[0].supply.peak_amps;
    assert!((3.0..5.4).contains(&plugged), "{plugged} A into the capacitors behind the plug");
}
