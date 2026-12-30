//! What things cost. The numbers are printed; only what would hurt is demanded,
//! and that by a wide margin, because the machine may have other things to do.

mod fake;

use nihilo_ir::Design;
use nihilo_native::{Image, RunOptions, Session, run_scenario};
use std::time::{Duration, Instant};

const DEVICE: &str = r#"
use test/chip, test/memory, test/display, test/terminal, test/button, test/witness, passive, world/bench-supply
device Bench {
    net VDD 5V
    net GND ground
    net SDA
    net SCL
    chip: Chip
    chip.VDD -- VDD
    chip.VSS -- GND
    chip.P0 -- led: Res(1k) -- GND
    chip.P1 -- key: Button -- GND
    VDD -- rsda: Res(1k) -- SDA
    VDD -- rscl: Res(1k) -- SCL
    chip.P4 -- SDA
    chip.P5 -- SCL
    oled: Display
    oled.VDD -- VDD
    oled.VSS -- GND
    oled.SDA -- SDA
    oled.SCL -- SCL
    w: Witness(PERIOD, 1)
    w.VDD -- VDD
    w.VSS -- GND
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
        term: Terminal
        term.GND -- GND
        term.RX -- chip.P2
        term.TX -- chip.P3
    }
}
scenario rest for 1s { }
"#;

fn device(period: &str, program: &str, defines: &[(&str, u64)]) -> (Design, Image) {
    fake::bench(&DEVICE.replace("PERIOD", period), Some(fake::program(program, defines)))
}

/// The least of some attempts: what disturbs them only ever adds.
fn least(mut attempt: impl FnMut() -> Duration) -> f64 {
    (0..5).map(|_| attempt()).min().unwrap().as_secs_f64()
}

/// Host seconds of the simulated ones after `from`.
fn run(d: &Design, image: &Image, from: f64, seconds: f64) -> f64 {
    least(|| {
        let mut s = fake::start(image, d, &d.scenarios[0]);
        s.run_until(from).unwrap();
        let start = Instant::now();
        s.run_until(from + seconds).unwrap();
        start.elapsed()
    })
}

#[test]
fn costs() {
    // Nothing happens but a wake-up of the witness every hour.
    let (d, image) = device("3600s", "idle", &[]);
    let factor = 1e6 / run(&d, &image, 0.01, 1e6);
    println!("an empty device: {factor:.1e} times as fast as time itself");
    assert!(factor > 1e5);
    let slices = least(|| {
        let mut s = fake::start(&image, &d, &d.scenarios[0]);
        let start = Instant::now();
        (1..=10_000).for_each(|ms| s.run_until(ms as f64 * 1e-3).unwrap());
        start.elapsed()
    });
    println!("one run_until without anything to do: {:.1} us", slices / 1e4 * 1e6);
    println!("cut into milliseconds it is {:.0} times as fast as time itself", 10.0 / slices);

    // A million wake-ups, alone and while the core is busy.
    let (d, image) = device("1us", "idle", &[]);
    let alone = run(&d, &image, 0.01, 1.0);
    println!("a callback: {:.0} ns", alone * 1e9 / 1e6);
    assert!(alone < 2.0);
    let (d, image) = device("3600s", "busy", &[]);
    let busy = run(&d, &image, 0.01, 1.0);
    let (d, image) = device("1us", "busy", &[]);
    let both = run(&d, &image, 0.01, 1.0);
    println!("to stop the core for one and let it go on: {:.0} ns more", (both - busy - alone) * 1e9 / 1e6);

    // Pictures of 1024 bytes at 1 MHz, with the circuit of tests/fake.
    let (d, image) = device("3600s", "refresh", &[("CYCLE", 20_833_333), ("QUARTER", 12)]);
    let mut s = fake::witnessed(&image, &d, &d.scenarios[0]);
    s.run_until(0.11).unwrap();
    let bytes = s.seen().unwrap()[0].iter().filter(|e| e.what == 8 && e.at > 10_000_000_000).count() as f64;
    let sent = run(&d, &image, 0.01, 0.1);
    println!("a byte over I2C: {:.2} us; a picture: {:.2} ms", sent / bytes * 1e6, sent / bytes * 1024e3);
    assert!(sent / bytes < 1e-3);
}

#[test]
fn branches() {
    let p = fake::project(fake::EVERYTHING);
    let d = fake::compile(&p);
    let image = fake::build(&p, &d, Some(fake::program("chaos", &[])));
    for name in ["everything", "chain"] {
        let sc = fake::scenario(&d, name);
        let started = least(|| {
            let start = Instant::now();
            fake::start(&image, &d, sc);
            start.elapsed()
        });
        let mut s = fake::start(&image, &d, sc);
        s.begin(&d, sc, &RunOptions::default()).unwrap();
        s.run_until(sc.duration / 2.0).unwrap();
        let times = 300;
        let each = |s: &mut Session, what: &mut dyn FnMut(&mut Session)| {
            least(|| {
                let start = Instant::now();
                (0..times).for_each(|_| what(s));
                start.elapsed()
            }) / times as f64
                * 1e6
        };
        let taken = each(&mut s, &mut |s| drop(s.snapshot().unwrap()));
        let kept = s.snapshot().unwrap();
        let restored = each(&mut s, &mut |s| s.restore(&kept).unwrap());
        let volts = each(&mut s, &mut |s| assert!(s.volts(0, 0).is_ok()));
        println!(
            "{name}: {} devices of {} parts and {} nets: started in {:.1} ms; a snapshot of {:.1} KiB in {taken:.0} us, \
             restored in {restored:.0} us; volts in {volts:.1} us",
            sc.nodes,
            d.parts.len(),
            d.nets.len(),
            started * 1e3,
            kept.bytes().unwrap().len() as f64 / 1024.0
        );
        assert!(taken + restored < 50_000.0);

        // Several hundred ways to go on, each a millisecond long, each with a voltage
        // of its own on some net.
        let ways = 500;
        let net = d.nets.iter().position(|n| n.name == "VDD").unwrap();
        let start = Instant::now();
        for i in 0..ways {
            s.restore(&kept).unwrap();
            s.inject(None, net, nihilo_native::Injection::Source { volts: 5.0 * i as f64 / ways as f64, ohms: 0.1 }).unwrap();
            s.run_until(s.now() + 1e-3).unwrap();
            s.volts(0, net).unwrap();
        }
        println!("{name}: {ways} branches of 1 ms in {:.2} s", start.elapsed().as_secs_f64());
    }
}

/// The host time that a report gives is that of the runs, not of the pauses, and it is
/// the same again on a branch.
#[test]
fn host_seconds() {
    let (d, image) = device("1us", "idle", &[]);
    let sc = &d.scenarios[0];
    let mut s = fake::start(&image, &d, sc);
    let start = Instant::now();
    let r = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap();
    assert!(r.host_seconds > 0.0 && r.host_seconds <= start.elapsed().as_secs_f64());
    s.begin(&d, sc, &RunOptions::default()).unwrap();
    std::thread::sleep(Duration::from_millis(2));
    assert_eq!(s.finish().unwrap().host_seconds, 0.0);
    s.run_until(1.5).unwrap();
    let (kept, half) = (s.snapshot().unwrap(), s.finish().unwrap().host_seconds);
    s.run_until(2.0).unwrap();
    assert!(half > 0.0 && s.finish().unwrap().host_seconds > half);
    s.restore(&kept).unwrap();
    assert_eq!(s.finish().unwrap().host_seconds, half);
}
