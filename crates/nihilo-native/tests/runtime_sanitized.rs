//! The whole runtime, models and circuit of the tests under gcc's sanitizers:
//! every access to memory and every calculation is one that C defines.

mod fake;

use fake::Random;
use nihilo_native::session::Tweaks;
use nihilo_native::{Injection, RunOptions, Session};

#[test]
fn nothing_undefined() {
    let p = fake::project(fake::EVERYTHING);
    let d = fake::compile(&p);
    let Some(image) = fake::build_sanitized(&p, &d, Some(fake::program("chaos", &[]))) else {
        println!("there is no gcc with sanitizers: nothing was tested");
        return;
    };
    let mut r = Random(5);
    let nets: Vec<usize> = (0..d.nets.len()).filter(|&net| net != d.ground).collect();
    for name in ["everything", "chain"] {
        let sc = fake::scenario(&d, name);
        let tweaks = Tweaks { witness: true, ..Tweaks::default() };
        let mut s = Session::start_with(&image, &d, &fake::options(sc), &tweaks).unwrap();
        let options = RunOptions { waves: nets.clone(), frames_every: Some(1e-3), ..RunOptions::default() };
        s.run_until(1e-3).unwrap();
        s.begin(&d, sc, &options).unwrap();
        let mut kept = s.snapshot().unwrap();
        for i in 1..=60 {
            s.run_until(1e-3 + sc.duration * i as f64 / 60.0).unwrap();
            let net = *r.pick(&nets);
            match r.below(12) {
                0 => kept = s.snapshot().unwrap(),
                1 => s.restore(&kept).unwrap(),
                2 => drop(s.finish().unwrap()),
                3 => s.inject(None, net, Injection::Sine { offset: 2.0, amplitude: 2.0, hertz: 3e3, ohms: 10.0 }).unwrap(),
                4 => s.inject(None, net, Injection::Discharge { volts: 500.0, farads: 1e-10, ohms: 330.0 }).unwrap(),
                5 => s.inject(None, net, Injection::None).unwrap(),
                6 => s.hold_core(None, true).unwrap(),
                7 | 8 => s.hold_core(None, false).unwrap(),
                9 => s.reset_stats().unwrap(),
                10 => drop(s.volts(0, net).unwrap()),
                _ => s.send(None, d.part_by_path("term").unwrap(), b"some text").unwrap(),
            }
        }
        let seen: usize = s.seen().unwrap().iter().map(Vec::len).sum();
        println!("{name}: {seen} events");
        assert!(seen > 1000);
        // Once more from the beginning, over what is there.
        s.begin(&d, sc, &options).unwrap();
        s.run_until(s.now() + sc.duration).unwrap();
        s.finish().unwrap();
    }
}
