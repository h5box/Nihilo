//! Reduced joints against whole ones whose values are known.

mod common;

use common::*;
use nihilo_motion::model::Motor;
use nihilo_motion::reduced::{REDUCED, Reduced, Run, State};
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use std::path::{Path, PathBuf};

/// The bus servo STS3215 at 12 V as Rhoban measured it (github.com/Rhoban/bam, arXiv 2410.08650), step by step: a
/// winding on a bridge, a loop that turns the error into a duty, a target that moves at a limited rate. Winding:
/// ohms at the joint. Nothing here knows of the reduced joint.
struct Servo {
    volts: f64,
    kt: f64,
    ohms: f64,
    /// duty per rad
    gain: f64,
    duty: f64,
    rate: f64,
    /// rad/s2 of the target, 0 for no limit
    change: f64,
    delay: f64,
    /// rad of one step of the encoder
    encoder: f64,
    /// s between two rounds of the loop
    round: f64,
    /// s between two samples of the record
    every: f64,
    /// N m that hang on the joint when it is level
    weight: f64,
}

const STS3215: Servo = Servo {
    volts: 12.0,
    kt: 2.23,
    ohms: 4.06,
    gain: 32.0 * 0.166,
    duty: 0.97,
    rate: 5.21,
    change: 0.0,
    delay: 0.0041,
    encoder: 0.0,
    round: 1e-4,
    every: 1e-3,
    weight: 0.4,
};

const INERTIA: f64 = 0.028 + 0.02;

/// Steps, ramps and waves, small and large.
fn orders(t: f64) -> f64 {
    match t {
        t if t < 0.3 => 0.0,
        t if t < 0.8 => 0.02,
        t if t < 1.6 => 1.5,
        t if t < 2.4 => -0.5,
        t if t < 4.4 => -0.5 + 0.3 * ((t - 2.4) * (4.0 + 6.0 * (t - 2.4))).sin(),
        _ => 0.05 * ((t - 4.4) * 25.0).sin(),
    }
}

impl Servo {
    fn play(&self, seconds: f64, orders: fn(f64) -> f64, warm: Option<(f64, f64)>) -> Run {
        const DT: f64 = 1e-5;
        let every = (self.every / DT).round() as usize;
        let mut out = Run { every: self.every, ..Run::default() };
        let (mut angle, mut speed, mut target, mut duty, mut kelvin) = (0.0f64, 0.0f64, 0.0f64, 0.0, 0.0);
        let mut fast = 0.0f64;
        // A command holds until the next one comes over the bus, once per millisecond.
        let held = |t: f64| orders(((t + 1e-9) * 1e3).floor() / 1e3);
        let round = (self.round / DT).round() as usize;
        for i in 0..(seconds / DT) as usize {
            let t = i as f64 * DT;
            if i % round == 0 {
                let way = self.rate * self.round;
                let left = held((t - self.delay).max(0.0)) - target;
                target += if self.change > 0.0 {
                    // The highest speed from which it can still brake: v2 = 2 a s.
                    let most = (2.0 * self.change * left.abs()).sqrt().min(self.rate).min(left.abs() / self.round);
                    let step = self.change * self.round;
                    fast += (most.copysign(left) - fast).clamp(-step, step);
                    fast * self.round
                } else {
                    left.clamp(-way, way)
                };
                let seen = if self.encoder > 0.0 { (angle / self.encoder).round() * self.encoder } else { angle };
                duty = (self.gain * (target - seen)).clamp(-self.duty, self.duty);
            }
            let ohms = self.ohms * (1.0 + 0.00393 * kelvin);
            let amps = (duty * self.volts - self.kt * speed) / ohms;
            let torque = self.kt * amps;
            if i % every == 0 {
                out.command.push(held(t));
                out.angle.push(angle);
                out.speed.push(speed);
                out.torque.push(0.0);
                if warm.is_some() {
                    out.warm.push(kelvin);
                }
            }
            *out.torque.last_mut().unwrap() += torque / every as f64;
            let rubs = 0.2 * (speed / 0.01).tanh() + 0.0385 * speed;
            let weight = self.weight * angle.cos();
            speed += DT * (torque - rubs - weight) / INERTIA;
            angle += DT * speed;
            if let Some((farads, kelvin_per_watt)) = warm {
                kelvin += DT * (amps * amps * ohms - kelvin / kelvin_per_watt) / farads;
            }
        }
        out
    }
}

fn near(ours: f64, theirs: f64, share: f64) {
    assert!((ours / theirs - 1.0).abs() < share, "{ours} instead of {theirs}");
}

#[test]
fn finds_the_values_of_a_known_servo() {
    // Within a step of 1 ms the arm gets so much faster that the best stiffness is 1 % less.
    let s = Servo { every: 5e-4, ..STS3215 };
    let run = [s.play(6.0, orders, None)];
    let (joint, said) = Reduced::fit(&run, true);
    let joint = joint.unwrap();
    println!("{joint:.4?}\n{:.5?}", joint.apart(&run, INERTIA));
    assert!(said.0.is_empty(), "{said:?}");
    // What the formulas of a motor on a bridge say.
    near(joint.kp, s.gain * s.volts * s.kt / s.ohms, 0.01);
    near(joint.kd, s.kt * s.kt / s.ohms, 0.02);
    near(joint.stall, s.duty * s.volts * s.kt / s.ohms, 0.01);
    near(joint.free, s.duty * s.volts / s.kt, 0.01);
    near(joint.rate, s.rate, 0.01);
    assert!((joint.delay - s.delay).abs() < 2e-4 && joint.most == 0.0);
    let apart = joint.apart(&run, INERTIA);
    assert!(apart.angle < 0.2 * DEGREE, "{apart:?}");
}

/// Many servos also limit how fast the speed of their target changes; without that a fit is far off.
#[test]
fn finds_the_acceleration_of_a_target() {
    let s = Servo { every: 5e-4, change: 39.0, delay: 0.0011, ..STS3215 };
    let run = [s.play(6.0, orders, None)];
    let joint = Reduced::fit(&run, true).0.unwrap();
    println!("{joint:.4?}\n{:.5?}", joint.apart(&run, INERTIA));
    near(joint.change, s.change, 0.02);
    near(joint.rate, s.rate, 0.01);
    near(joint.kp, s.gain * s.volts * s.kt / s.ohms, 0.02);
    let other = [s.play(4.0, |t| 0.8 * (1.7 * t).sin() + 0.25 * (6.1 * t).sin(), None)];
    assert!(joint.apart(&other, INERTIA).angle < 0.3 * DEGREE);
    let without = Reduced { change: 0.0, ..joint };
    assert!(without.apart(&run, INERTIA).angle > 10.0 * DEGREE);
}

/// A way s at the speed v with the acceleration a takes s / v + v / a, a short one 2 sqrt(s / a), and neither goes
/// too far.
#[test]
fn a_target_speeds_up_and_brakes() {
    // Stiffness 1 against a joint that stands at 0: the torque is the target.
    let joint = Reduced { kp: 1.0, rate: 5.0, change: 40.0, ..Reduced::default() };
    for (way, takes) in [(1.5f64, 1.5 / 5.0 + 5.0 / 40.0), (-1.5, 1.5 / 5.0 + 5.0 / 40.0), (0.3, 2.0 * (0.3f64 / 40.0).sqrt())] {
        let mut state = State::default();
        joint.step(&mut state, 0.0, 0.0, 0.0, 1.0, 1e-3);
        let mut there = None;
        for i in 0..1000 {
            let target = joint.step(&mut state, way, 0.0, 0.0, 1.0, 1e-3) / way;
            assert!(target < 1.0 + 1e-9, "{target}");
            if there.is_none() && target > 1.0 - 1e-6 {
                there = Some(f64::from(i) * 1e-3);
            }
        }
        assert!((there.unwrap() - takes).abs() < 3e-3, "{there:?} instead of {takes}");
    }
}

/// An encoder with steps and a slow loop: what the reduced joint does not know shows as a distance,
/// also in a run that it was not fitted to.
#[test]
fn says_how_far_it_is_from_a_real_loop() {
    let coarse = Servo { encoder: std::f64::consts::TAU / 4096.0, round: 1e-3, ..STS3215 };
    let run = [coarse.play(6.0, orders, None)];
    let (joint, _) = Reduced::fit(&run, true);
    let joint = joint.unwrap();
    near(joint.kp, coarse.gain * coarse.volts * coarse.kt / coarse.ohms, 0.02);
    let other = [coarse.play(4.0, |t| 0.8 * (3.0 * t).sin() + 0.3 * (11.0 * t).sin(), None)];
    let (own, foreign) = (joint.apart(&run, INERTIA), joint.apart(&other, INERTIA));
    println!("own {own:.5?}\nother {foreign:.5?}");
    assert!(own.angle > 1e-5 && own.angle < 0.5 * DEGREE && foreign.angle < 0.5 * DEGREE);
    // Another joint is seen to be another one.
    let weak = Reduced { kp: joint.kp / 3.0, ..joint };
    assert!(weak.apart(&run, INERTIA).angle > 5.0 * own.angle);
}

#[test]
fn heat_is_that_of_the_winding() {
    let (joules_per_kelvin, kelvin_per_watt) = (0.5, 4.0);
    let hard: fn(f64) -> f64 = |t| if t % 4.0 < 2.0 { 0.6 } else { -0.4 };
    let run = [Servo { weight: 3.0, ..STS3215 }.play(20.0, hard, Some((joules_per_kelvin, kelvin_per_watt)))];
    let joint = Reduced::fit(&run, true).0.unwrap();

    // I2 R / C with I = torque / kt
    near(joint.warming, STS3215.ohms / STS3215.kt.powi(2) / joules_per_kelvin, 0.02);
    near(joint.cooling, 1.0 / (joules_per_kelvin * kelvin_per_watt), 0.05);
    let apart = joint.apart(&run, INERTIA);
    println!("{:.1} K at the end, {apart:.4?}", run[0].warm.last().unwrap());
    assert!(run[0].warm.last().unwrap() > &10.0 && apart.warm < 0.5, "{apart:?}");
}

#[test]
fn says_what_a_run_does_not_show() {
    let gentle = STS3215.play(3.0, |t| 0.03 * (5.0 * t).sin() * t, None);
    let (joint, said) = Reduced::fit(&[gentle], true);
    let joint = joint.unwrap();
    assert!((joint.most, joint.stall, joint.free) == (0.0, 0.0, 0.0), "{joint:?}");
    assert!(said.0.len() == 1 && said.0[0].code == "B006", "{said:?}");
    near(joint.kp, 32.0 * 0.166 * 12.0 * 2.23 / 4.06, 0.03);
    let still =
        Run { every: 1e-3, command: vec![0.0; 99], angle: vec![0.0; 99], speed: vec![0.0; 99], torque: vec![0.0; 99], warm: vec![] };
    for runs in [vec![], vec![still.clone()], vec![Run { angle: vec![0.0; 9], ..still }]] {
        let (joint, said) = Reduced::fit(&runs, true);
        assert!(joint.is_none() && said.has_errors() && said.0[0].code == "B006");
    }
}

/// The C that runs in a machine gives the same bits as the Rust that was fitted.
#[test]
fn c_and_rust_agree_to_the_bit() {
    let whole = Reduced {
        kp: 35.0,
        kd: 1.2,
        open: false,
        delay: 0.0041,
        rate: 5.2,
        change: 0.0,
        lag: 0.002,
        most: 6.0,
        stall: 6.4,
        free: 5.2,
        warming: 0.1,
        cooling: 0.04,
    };
    for joint in [
        whole,
        Reduced { change: 30.0, ..whole },
        Reduced { open: true, ..whole },
        Reduced { rate: 0.0, most: 0.0, lag: 0.0, delay: 0.0, ..whole },
    ] {
        let mut r = Random(16);
        let mut script = String::new();
        let mut ours = Vec::new();
        let mut state = State::default();
        let mut command = 0.0;
        for i in 0..5000 {
            if i % 200 == 0 {
                command = r.range(-2.0, 2.0);
            }
            let (angle, speed, supply) = (r.range(-1.0, 1.0), r.range(-4.0, 4.0), r.range(0.7, 1.1));
            script += &format!("{command} {angle} {speed} {supply}\n");
            ours.push([joint.step(&mut state, command, angle, speed, supply, 1e-3), state.warm]);
        }
        let main = "#include <stdio.h>\n#include \"nh_reduced.h\"\nextern const nh_reduced joint;\nint main(void) {\n    static nh_reduced_state s;\n    double c, a, v, u;\n    while (scanf(\"%lf %lf %lf %lf\", &c, &a, &v, &u) == 4) {\n        double t = nh_reduced_step(&joint, &s, c, a, v, u, 1e-3);\n        printf(\"%.17g %.17g\\n\", t, s.warm);\n    }\n    return 0;\n}\n";
        let cache = std::env::var_os("NIHILO_CACHE").map_or(Path::new(env!("CARGO_TARGET_TMPDIR")).join("cache"), PathBuf::from);
        let cc = Cc::new(&cache).unwrap();
        let mut files: Vec<(&str, String)> = REDUCED.iter().map(|(n, t)| (*n, t.to_string())).collect();
        files.extend([("main.c", main.to_string()), ("joint.c", joint.table("joint"))]);
        let at = cc.directory(files).unwrap();
        let flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).collect();
        let units: Vec<_> = ["nh_reduced.c", "main.c", "joint.c"].iter().map(|f| (at.join(f), flags.clone())).collect();
        let built = cc.objects(&units, Key::Path).unwrap_or_else(|d| panic!("{d:#?}"));
        assert!(built.iter().all(|b| b.warnings.0.is_empty()));
        let objects: Vec<PathBuf> = built.into_iter().map(|b| b.path).collect();
        let exe = cc.link(&objects, &["-O2", "-fuse-ld=lld", "-lm"], "exe").unwrap_or_else(|d| panic!("{d:#?}"));
        let theirs = run(&exe, &[], &script);
        let theirs: Vec<Vec<f64>> = theirs.lines().map(|l| l.split(' ').map(|x| x.parse().unwrap()).collect()).collect();
        assert_eq!(theirs.len(), 5000);
        assert!(ours.iter().zip(&theirs).all(|(a, b)| a[..] == b[..]));
    }
}

#[test]
fn describes_itself_to_a_robot() {
    let joint = Reduced { kp: 35.0, kd: 1.2, delay: 0.004, lag: 0.001, most: 5.0, stall: 6.4, free: 5.2, rate: 5.0, ..Reduced::default() };
    let mut m = Motor { ratio: -10.0, rotor: 1e-4, ..Motor::default() };
    let said = joint.describe("elbow", &mut m);
    let servo = m.servo.unwrap();
    assert!((servo.kp, servo.kd, m.torque, m.rotor) == (35.0, 1.2, Some(0.5), 1e-4) && (m.delay - 0.005).abs() < 1e-15);
    let text = &said.0[0];
    assert!(
        text.code == "B004" && text.message.contains("rate or acceleration of its target, the torque that falls with the speed"),
        "{text:?}"
    );
    let plain = Reduced { rate: 0.0, stall: 0.0, free: 0.0, ..joint };
    assert!(plain.describe("elbow", &mut m).0.is_empty());
}
