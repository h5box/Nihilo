//! A model that asks the C library for a sine gets the same one on every computer, and what it answers may be kept.

mod fake;

use nihilo_native::Session;

const SUMS: &str = "
use test/sums, world/bench-supply
device Den {
    net VDD 3.3V
    net GND ground
    harness {
        s: BenchSupply
        s.P -- VDD
        s.N -- GND
        sums: Sums
        sums.GND -- GND
        sums.X -- VDD
    }
}
scenario all for 1ms { set s.volts 3.3V }
";

/// The library of this computer is the judge: both are off by less than the last digit or two, and neither is right to the end.
#[test]
fn mathematics_is_the_same_everywhere() {
    nihilo_native::session::keep_answers();
    let (d, image) = fake::bench(SUMS, None);
    assert!(image.answers.is_some(), "it still asks the library of the system");
    let names = std::fs::read(&image.exe).unwrap();
    assert!(!names.windows(5).any(|w| w == b"\0exp\0"), "it asks for `exp`");
    let mut s: Session = fake::start(&image, &d, &d.scenarios[0]);
    let part = d.part_by_path("sums").unwrap();
    for x in [-99.5, -3.0, -0.1, 0.0, 1e-9, 0.7, 1.0, 22.0, 100.0f64] {
        s.stimulus(None, part, "of", x, 0.0).unwrap();
        s.run_until(s.now() + 1e-6).unwrap();
        let (more, share) = (x.abs() + 1.5, x / 128.0);
        #[rustfmt::skip]
        let right = [
            x.sin(), x.cos(), x.tan(), share.asin(), share.acos(), x.atan(), x.atan2(3.0), share.sinh(), share.cosh(), share.tanh(),
            x.asinh(), more.acosh(), share.atanh(), share.exp(), share.exp2(), share.exp_m1(), more.ln(), more.log2(), more.log10(),
            more.ln_1p(), more.powf(share), x.cbrt(), x.hypot(3.0),
        ];
        let said: Vec<f64> = s.hear().unwrap().iter().flat_map(|h| h.log.iter()).map(|l| l.text.parse().unwrap()).collect();
        assert_eq!(said.len(), 27, "{said:?}");
        for (i, (said, right)) in said.iter().zip(right).enumerate() {
            assert!((said - right).abs() <= 1e-15 * right.abs().max(1e-3), "number {i} of {x}: {said:?}, {right:?}");
        }
        // Rust has none of these; the two make 1.
        assert!((said[23] + said[24] - 1.0).abs() < 1e-15, "{x}: {said:?}");
        assert!((said[25] - share.exp()).abs() < 1e-7 * share.exp() && (said[26] - x.sin()).abs() < 1e-5, "{x}: {said:?}");
    }
}

/// For Windows as well, whose library has its own last digits: the program does not ask it.
#[test]
fn windows_is_not_asked_either() {
    let p = fake::project(SUMS);
    let d = fake::compile(&p);
    let cc = nihilo_native::cc::Cc::shared(&fake::own_file("windows")).unwrap();
    let exe = nihilo_native::build::build_for(nihilo_native::Host::Windows, &cc, &p, &d, &[]);
    let program = std::fs::read(exe.unwrap_or_else(|e| panic!("{e:?}"))).unwrap();
    let asks = |name: &[u8]| program.windows(name.len()).any(|w| w == name);
    assert!(asks(b"\0memcpy\0") && asks(b"\0sqrt\0"), "names look otherwise");
    for name in [&b"\0exp\0"[..], b"\0sin\0", b"\0powf\0", b"\0_hypot\0", b"\0erfc\0"] {
        assert!(!asks(name), "it asks for {}", String::from_utf8_lossy(name));
    }
}
