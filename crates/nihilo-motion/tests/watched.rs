//! The joint for watching: C and Rust, and a fit of runs whose numbers are known.

mod common;

use common::*;
use nihilo_motion::Motor;
use nihilo_motion::watched::{Order, Run, State, WATCHED, Watched};
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use std::path::{Path, PathBuf};

const JOINT: Watched = Watched {
    delay: 7e-4,
    parts: 0.015,
    wakes: 0.03,
    shorted: 2.0,
    most: 8.0,
    able: 7.0,
    warm: 30.0,
    hot: 60.0,
    fast: 3.4,
    low: 15.0,
    drops: 0.011,
    patience: 0.1,
    damping: 2.0,
    rest: 1.0,
    idle: 3.0,
    ohms: 0.6,
    housing: 4.0,
    holds: 5.0,
    winding: 0.5,
    follows: 2.0,
    dry: 0.2,
    viscous: 0.01,
};
const STEP: f64 = 5e-4;

fn motor() -> Motor {
    Motor { ratio: 15.0, rotor: 5.6e-5, efficiency: 0.8, efficiency_back: 0.75, ..Motor::default() }
}

/// What this joint does to a lever of 0.06 kg m2, by itself.
fn plays(joint: &Watched, seconds: f64, order: impl Fn(f64) -> Option<Order>, volts: impl Fn(f64) -> f64) -> Run {
    let m = motor();
    let (mut angle, mut speed, mut s) = (0.0, 0.3, State::default());
    let mut out = Run { every: STEP, around: 25.0, ..Run::default() };
    for i in 0..(seconds / STEP) as usize {
        let t = i as f64 * STEP;
        let (o, u) = (order(t).filter(|_| i % 4 == 0), volts(t));
        let torque = joint.step(&mut s, o.as_ref(), angle, speed, u, 25.0, STEP);
        out.orders.push(o);
        out.angle.push(angle);
        out.speed.push(speed);
        out.volts.push(u);
        out.amps.push(s.amps);
        // The gear by the law of the bodies: a share of what the rotor has left arrives, or more comes back. Which of them it is hangs on the acceleration.
        let way = if speed < 0.0 { -1.0 } else { 1.0 };
        let rotor = m.rotor * m.ratio * m.ratio;
        let left = torque - joint.dry * way - joint.viscous * speed;
        let through = |share: f64| left * share / (0.06 + rotor * share);
        let forward = through(m.efficiency);
        let faster = if (left - rotor * forward) * way > 0.0 { forward } else { through(1.0 / m.efficiency_back) };
        out.torque.push(0.06 * faster);
        speed += STEP * faster;
        angle += STEP * speed;
    }
    out
}

/// The numbers that no document says come out of runs again.
#[test]
fn finds_the_values_of_a_known_joint() {
    let to = |position| Some(Order { position, limit: 8.0, kp: 60.0, kd: 1.5, ..Order::default() });
    let runs = [
        plays(&JOINT, 1.0, |t| to(0.3 * (t * (5.0 + 20.0 * t)).sin()), |_| 24.0),
        plays(&JOINT, 0.8, |t| to(0.5 * (t * 12.0).sin()), |t| 24.0 - 15.0 * t),
    ];
    let begin = Watched {
        delay: 4e-4,
        parts: 0.01,
        wakes: 0.02,
        shorted: 1.0,
        low: 12.0,
        drops: 0.005,
        rest: 2.0,
        idle: 1.0,
        ohms: 0.3,
        dry: 0.1,
        viscous: 0.02,
        ..JOINT
    };
    let (found, said) = begin.fitted(&motor(), &runs);
    let found = found.unwrap();
    println!("{found:?}\n{:?} {:?}", found.apart(&motor(), &runs), JOINT.apart(&motor(), &runs));
    assert!(said.0.is_empty());
    for (what, ours, theirs, share) in [
        ("delay", found.delay, JOINT.delay, 0.1),
        ("parts", found.parts, JOINT.parts, 0.05),
        ("wakes", found.wakes, JOINT.wakes, 0.03),
        ("shorted", found.shorted, JOINT.shorted, 0.05),
        ("low", found.low, JOINT.low, 0.01),
        ("drops", found.drops, JOINT.drops, 0.1),
        ("dry", found.dry, JOINT.dry, 0.1),
        ("rest", found.rest, JOINT.rest, 0.1),
        ("idle", found.idle, JOINT.idle, 0.05),
        ("ohms", found.ohms, JOINT.ohms, 0.05),
    ] {
        assert!((ours / theirs - 1.0).abs() < share, "{what}: {ours} instead of {theirs}");
    }
    let (nothing, said) = begin.fitted(&motor(), &[]);
    assert!(nothing.is_none() && said.0[0].code == "B006");
}

/// The C that runs in a machine gives the same bits as the Rust that was fitted.
#[test]
fn c_and_rust_agree_to_the_bit() {
    let mut r = Random(27);
    for (delay, low) in [(7e-4, 0.0), (0.0, 0.0), (1.0, 0.0), (7e-4, 17.0)] {
        let joint = Watched { delay, low, ..JOINT };
        let (mut script, mut ours, mut s) = (String::new(), Vec::new(), State::default());
        for i in 0..5000 {
            // Later nothing comes any more.
            let order = (i % 3 == 1 && i < 4000).then(|| Order {
                position: r.range(-1.0, 1.0),
                speed: r.range(-3.0, 3.0),
                torque: r.range(-2.0, 2.0),
                limit: r.range(0.0, 9.0),
                kp: r.range(0.0, 100.0),
                kd: r.range(0.0, 4.0),
            });
            let (angle, speed, volts) = (r.range(-1.0, 1.0), r.range(-4.0, 4.0), r.range(if i > 3000 { 16.0 } else { 18.0 }, 26.0));
            let o = order.unwrap_or_default();
            let numbers = [o.position, o.speed, o.torque, o.limit, o.kp, o.kd, angle, speed, volts].map(|x| x.to_string());
            script += &format!("{} {}\n", u8::from(order.is_some()), numbers.join(" "));
            let torque = joint.step(&mut s, order.as_ref(), angle, speed, volts, 23.0, 1e-3);
            ours.push([torque, s.amps, s.body, s.copper, f64::from(u8::from(s.believable(&joint, 23.0)))]);
        }
        let main = "#include \"nh_watched.h\"\n#include <stddef.h>\n#include <stdio.h>\nextern const nh_watched joint;\nint main(void) {\n    static nh_watched_state s;\n    nh_order o;\n    int told;\n    double a, v, u;\n    while (scanf(\"%d %lf %lf %lf %lf %lf %lf %lf %lf %lf\", &told, &o.position, &o.speed, &o.torque, &o.limit, &o.kp, &o.kd, &a, &v, &u) == 10) {\n        double t = nh_watched_step(&joint, &s, told ? &o : NULL, a, v, u, 23, 1e-3);\n        printf(\"%.17g %.17g %.17g %.17g %d\\n\", t, s.amps, s.body, s.copper, nh_watched_believable(&joint, &s, 23));\n    }\n    return 0;\n}\n";
        let cache = std::env::var_os("NIHILO_CACHE").map_or(Path::new(env!("CARGO_TARGET_TMPDIR")).join("cache"), PathBuf::from);
        let cc = Cc::new(&cache).unwrap();
        let mut files: Vec<(&str, String)> = WATCHED.iter().map(|(n, t)| (*n, t.to_string())).collect();
        files.extend([("main.c", main.to_string()), ("joint.c", joint.table("joint"))]);
        let at = cc.directory(files).unwrap();
        let flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).collect();
        let units: Vec<_> = ["nh_watched.c", "main.c", "joint.c"].iter().map(|f| (at.join(f), flags.clone())).collect();
        let built = cc.objects(&units, Key::Path).unwrap_or_else(|d| panic!("{d:#?}"));
        assert!(built.iter().all(|b| b.warnings.0.is_empty()));
        let objects: Vec<PathBuf> = built.into_iter().map(|b| b.path).collect();
        let exe = cc.link(&objects, &["-O2", "-fuse-ld=lld", "-lm"], "exe").unwrap_or_else(|d| panic!("{d:#?}"));
        let theirs: Vec<Vec<f64>> = run(&exe, &[], &script).lines().map(|l| l.split(' ').map(|x| x.parse().unwrap()).collect()).collect();
        assert_eq!(theirs.len(), 5000);
        assert!(ours.iter().zip(&theirs).all(|(a, b)| a[..] == b[..]));
        assert!(ours.iter().any(|o| o[0] != 0.0) && ours.iter().any(|o| o[4] == 0.0));
    }
}
