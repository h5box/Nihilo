//! Motors among the elements of a part turn its shaft and feel it: against the equations of a motor
//! with the inertia, the friction and the load that hang on it.

mod fake;

use nihilo_ir::{Design, Fidelity};
use nihilo_native::{Image, RunOptions, Session, SessionOptions, run_scenario};

const HEAD: &str = "use test/spin, world/bench-supply, passive, diode/1n4148w, transistor/ao3400a\n";

fn source(board: &str, harness: &str, story: &str) -> String {
    format!(
        "{HEAD}device Spin {{
    net VDD 5V
    net GND ground
{board}
    harness {{
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
{harness}
    }}
}}
scenario it for 200ms {{
{story}
}}
"
    )
}

fn built(board: &str, harness: &str, story: &str) -> (Design, Image) {
    let p = fake::project(&source(board, harness, story));
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    (d, image)
}

/// What the motor says at every look.
fn said(d: &Design, image: &Image, fidelity: Fidelity) -> Vec<Vec<f64>> {
    let mut s = Session::start(image, d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
    let r = run_scenario(&mut s, d, &d.scenarios[0], &RunOptions::default()).unwrap();
    println!("{fidelity:?}: {:.3} s for {} s", r.host_seconds, r.seconds);
    r.nodes[0].log.iter().map(|l| l.text.split(' ').map(|w| w.parse().unwrap()).collect()).collect()
}

/// Angle and speed at every look.
fn looks(d: &Design, image: &Image, fidelity: Fidelity) -> Vec<[f64; 2]> {
    said(d, image, fidelity).iter().map(|l| [l[0], l[1]]).collect()
}

/// A motor of the books, whose equations are those of one with brushes.
struct Books {
    ohms: f64,
    henries: f64,
    /// Newton metres per ampere, and volts per rad/s.
    kt: f64,
    ke: f64,
    inertia: f64,
    dry: f64,
    viscous: f64,
}

impl Books {
    /// Amperes, angle and speed at each time, with these volts and this load from outside.
    fn at(&self, times: &[f64], volts: impl Fn(f64) -> f64, load: impl Fn(f64) -> f64) -> Vec<[f64; 2]> {
        let slope = |t: f64, [i, _, w]: [f64; 3]| {
            let turns = self.kt * i + load(t);
            let rubs = if w == 0.0 { turns.clamp(-self.dry, self.dry) } else { self.dry * w.signum() };
            [(volts(t) - self.ohms * i - self.ke * w) / self.henries, w, (turns - rubs - self.viscous * w) / self.inertia]
        };
        let (h, mut x, mut n, mut out) = (1e-6, [0.0; 3], 0u64, Vec::new());
        for t in times {
            while (n as f64 + 0.5) * h < *t {
                // The middle of the step, so that nothing that changes at its ends is seen from the wrong side.
                let now = (n as f64 + 0.5) * h;
                let on = |x: [f64; 3], k: [f64; 3], h: f64| [x[0] + h * k[0], x[1] + h * k[1], x[2] + h * k[2]];
                let a = slope(now, x);
                x = on(x, slope(now, on(x, a, h / 2.0)), h);
                n += 1;
            }
            out.push([x[1], x[2]]);
        }
        out
    }
}

const TIMES: [f64; 9] = [0.5e-3, 1e-3, 2e-3, 5e-3, 20e-3, 99e-3, 101e-3, 105e-3, 190e-3];

fn story(what: &str, part: &str) -> String {
    let looks = TIMES.iter().map(|t| format!("at {}us set {part}.look {}", (t * 1e6).round(), (t * 1e3 * 2.0).round() + 1.0));
    std::iter::once(what.to_string()).chain(looks).collect::<Vec<_>>().join("\n")
}

fn agree(what: &str, got: &[[f64; 2]], want: &[[f64; 2]], speed: f64, angle: f64) {
    let fastest = want.iter().map(|w| w[1].abs()).fold(0.0, f64::max);
    let off = |n: usize| got.iter().zip(want).map(|(g, w)| (g[n] - w[n]).abs()).fold(0.0, f64::max);
    println!("{what}: speed within {:.2e} of {fastest:.4}, angle within {:.2e} rad", off(1) / fastest, off(0));
    assert_eq!(got.len(), want.len());
    assert!(off(1) <= speed * fastest && off(0) <= angle, "{what}\n{got:?}\n{want:?}");
}

/// From the socket to idling, then under load: (V - T R / kt) / kt in the end.
#[test]
fn a_motor_with_brushes_starts_and_is_loaded() {
    let (d, image) = built(
        "",
        "m: Brushed(inertia: 1e-6, dry: 0.002, viscous: 2e-6)\nm.GND -- GND\nm.A -- VDD\nm.B -- GND",
        &story("at 100ms set m.load -0.02", "m"),
    );
    let books = Books { ohms: 2.05, henries: 1e-3, kt: 0.02, ke: 0.02, inertia: 1e-6, dry: 0.002, viscous: 2e-6 };
    let want = books.at(&TIMES, |_| 5.0, |t| if t < 0.1 { 0.0 } else { -0.02 });
    // It idles at V / k less what its friction takes, and slows down by T R / k^2.
    assert!((want[8][1] - (5.0 - 2.05 * 0.022 / 0.02) / (0.02 + 2e-6 * 2.05 / 0.02)).abs() < 0.01);
    for f in [Fidelity::Fast, Fidelity::Exact] {
        let said = said(&d, &image, f);
        agree(&format!("{f:?}"), &said.iter().map(|l| [l[0], l[1]]).collect::<Vec<_>>(), &want, 1e-3, 0.02);
        // Its current in the end carries the load and what rubs.
        let amps = (0.02 + 0.002 + 2e-6 * said[8][1]) / 0.02;
        assert!((said[8][2] - amps).abs() < 1e-3 * amps, "{} A, not {amps}", said[8][2]);
    }
}

/// Soldered together its terminals brake it, to ground as well as to a supply.
#[test]
fn a_motor_whose_terminals_touch_brakes() {
    for net in ["GND", "VDD"] {
        let motor = format!("m: Brushed(inertia: 1e-6, viscous: 5e-5)\nm.GND -- GND\nm.A -- {net}\nm.B -- {net}");
        let (d, image) = built("", &motor, &story("at 1us set m.load 0.018", "m"));
        let books = Books { ohms: 2.0, henries: 1e-3, kt: 0.02, ke: 0.02, inertia: 1e-6, dry: 0.0, viscous: 5e-5 };
        let want = books.at(&TIMES, |_| 0.0, |_| 0.018);
        assert!((want[8][1] - 0.018 / (0.02f64.powi(2) / 2.0 + 5e-5)).abs() < 0.01);
        for f in [Fidelity::Fast, Fidelity::Exact] {
            // Between shaft and circuit goes a mean over each look: 0.2 rad/s while it speeds up.
            agree(&format!("{net} {f:?}"), &looks(&d, &image, f), &want, 3e-3, 0.02);
        }
    }
}

/// Switches that share no rhythm with the questions between motor and shaft: the ripple of the current, a fifth of what
/// flows, takes no momentum along. The leg gives 0.6 of the supply. Its 50 mohm count 0.6 times where the leg switches,
/// because all of the current flows through them then, and 0.36 times where only means flow.
#[test]
fn a_motor_behind_a_switching_leg() {
    for hertz in ["19.7kHz", "50.1kHz"] {
        let (d, image) =
            built("", &format!("m: Switched(hertz: {hertz})\nm.GND -- GND\nm.A -- VDD"), &story("at 100ms set m.load -0.005", "m"));
        for (f, share) in [(Fidelity::Fast, 0.36), (Fidelity::Exact, 0.6)] {
            let ohms = 2.05 + 0.05 * share;
            let books = Books { ohms, henries: 1e-4, kt: 0.02, ke: 0.02, inertia: 1e-6, dry: 0.002, viscous: 2e-6 };
            let want = books.at(&TIMES, |_| 3.0, |t| if t < 0.1 { 0.0 } else { -0.005 });
            agree(&format!("{hertz} {f:?}"), &looks(&d, &image, f), &want, 1.5e-3, 0.02);
        }
    }
}

/// With current across the magnets only, a motor with three phases is one with brushes: `kt` for each ampere of
/// amplitude, and two thirds of it in volts.
#[test]
fn a_motor_with_magnets_starts_and_is_loaded() {
    let (d, image) = built("", "m: Phased\nm.GND -- GND", &story("at 0us set m.volts 10\nat 100ms set m.load -1", "m"));
    let books = Books { ohms: 0.101, henries: 50e-6, kt: 0.05, ke: 0.05 / 1.5, inertia: 1e-4, dry: 0.0, viscous: 0.0 };
    let want = books.at(&TIMES, |_| 10.0, |t| if t < 0.1 { 0.0 } else { -1.0 });
    assert!((want[5][1] - 10.0 * 1.5 / 0.05).abs() < 0.01 && (want[8][1] - (300.0 - 0.101 * 1.5 / 0.05f64.powi(2))).abs() < 0.01);
    for f in [Fidelity::Fast, Fidelity::Exact] {
        agree(&format!("{f:?}"), &looks(&d, &image, f), &want, 2e-3, 0.05);
    }
}

/// Neither pieces nor a snapshot that another process goes on with change a byte.
#[test]
fn where_a_run_is_cut_changes_nothing() {
    let (d, image) = built("", "m: Phased\nm.GND -- GND", "at 0us set m.volts 10\nat 3ms set m.load -1");
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        let begun = || {
            let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
            s.begin(&d, &d.scenarios[0], &RunOptions::default()).unwrap();
            s
        };
        let outcome = |s: &mut Session| (s.report().unwrap(), s.snapshot().unwrap().bytes().unwrap().to_vec());
        let mut whole = begun();
        whole.run_until(5e-3).unwrap();
        let mut pieces = begun();
        for n in 1..=50 {
            pieces.run_until((n as f64 * 1e-4 + 1.37e-6).min(5e-3)).unwrap();
            if n % 9 == 0 {
                let kept = pieces.snapshot().unwrap();
                pieces = begun();
                pieces.restore(&kept).unwrap();
            }
        }
        pieces.run_until(5e-3).unwrap();
        let (whole, pieces) = (outcome(&mut whole), outcome(&mut pieces));
        assert!(whole.0 == pieces.0 && whole.1 == pieces.1, "{fidelity:?}");
    }
}

#[test]
fn a_motor_without_a_shaft_is_refused() {
    let p = fake::project(&source("", "m: Bare\nm.A -- VDD\nm.B -- GND", "at 1ms set power.volts 5V"));
    let e = nihilo_native::build(&p, &fake::compile(&p)).unwrap_err();
    assert_eq!(e.0.iter().map(|d| (d.code.as_str(), d.subject[0].as_str())).collect::<Vec<_>>(), [("S015", "m")]);
}

/// Energy is neither made nor lost: what the supply gives warms it by its resistance, and the motor by its copper, its friction
/// and the load that brakes it, or is in the turning rotor at the end.
#[test]
fn all_that_a_motor_takes_becomes_heat_or_motion() {
    let (d, image) = built(
        "",
        "m: Brushed(inertia: 1e-5, dry: 0.002, viscous: 2e-5)\nm.GND -- GND\nm.A -- VDD\nm.B -- GND",
        &story("at 100ms set m.load -0.02\nat 199.999ms set m.look 999", "m"),
    );
    for f in [Fidelity::Fast, Fidelity::Exact] {
        let mut s = Session::start(&image, &d, &SessionOptions { fidelity: f, nodes: 1, chain: None }).unwrap();
        let r = run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap();
        let n = &r.nodes[0];
        let last: Vec<f64> = n.log.last().unwrap().text.split(' ').map(|w| w.parse().unwrap()).collect();
        let heat = n.parts.iter().map(|p| p.avg_watts).sum::<f64>() * r.seconds;
        let motion = 1e-5 * last[1] * last[1] / 2.0 + 1e-3 * last[2] * last[2] / 2.0;
        assert!(motion > 0.05 * heat, "{motion} J of {heat} J");
        assert!((heat + motion - n.supply.joules).abs() < 1e-3 * n.supply.joules, "{f:?}: {heat} + {motion}, not {} J", n.supply.joules);
    }
}

/// A drive that gives 0.02 N m at some hundred rad/s has 0.5 W to lose, whatever it takes from the supply; and what it gives
/// becomes heat where it rubs.
#[test]
fn what_leaves_through_a_shaft_warms_nobody_there() {
    let harness = "m: Brushed(inertia: 1e-6, dry: 0.002, viscous: 5e-5)\nm.GND -- GND\nm.A -- LOOSE\nm.B -- GND";
    let board = "u: Drives\nu.VM -- VDD\nu.GND -- GND\nu.out -- m.out\nnet LOOSE\nLOOSE -- r: Res(10k) -- GND";
    let (d, image) = built(board, harness, "at 1ms set u.torque 0.02");
    for f in [Fidelity::Fast, Fidelity::Exact] {
        let mut s = Session::start(&image, &d, &SessionOptions { fidelity: f, nodes: 1, chain: None }).unwrap();
        let r = run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap();
        let n = &r.nodes[0];
        let [drive, motor] = ["u", "m"].map(|p| n.parts[d.part_by_path(p).unwrap()].avg_watts);
        // Towards 0.018 / 5e-5 rad/s with J / 5e-5 s; what the rotor has at the end is no heat yet.
        let (speed, tau, t) = (0.018 / 5e-5, 1e-6 / 5e-5, 0.199f64);
        let left = 1.0 - (-t / tau).exp();
        let given = 0.02 * speed * (t - tau * left) - 1e-6 * (speed * left).powi(2) / 2.0;
        assert!((drive - 0.5).abs() < 0.01, "{f:?}: {drive} W in the drive");
        assert!((motor * r.seconds / given - 1.0).abs() < 5e-3, "{f:?}: {} J in the motor, not {given}", motor * r.seconds);
    }
}
