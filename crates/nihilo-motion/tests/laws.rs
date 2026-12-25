//! The engine against what can be worked out by hand.

mod common;

use common::*;
use nihilo_motion::space::norm;
use nihilo_motion::*;

/// One hinge along x at the origin with a mass of 1 kg 0.5 m away from it, hanging down.
fn pendulum() -> Bodies {
    let mass = Mass { kg: 1.0, centre: [0.0, 0.0, -0.5], inertia: [0.0; 6] };
    let joint = Joint::Hinge(Axis::new("swing", [1.0, 0.0, 0.0]));
    let link = Link { name: "arm".into(), parent: None, pose: Pose::NONE, joint, mass, solids: Vec::new() };
    Bodies { name: "pendulum".into(), gravity: [0.0, 0.0, -9.81], links: vec![link], ..Default::default() }
}

fn axis(b: &mut Bodies, link: usize) -> &mut Axis {
    b.links[link].joint.axis_mut().unwrap()
}

/// A wheel of 0.01 kg m2 on a hinge that nothing pulls.
fn wheel() -> Bodies {
    let mut b = pendulum();
    b.links[0].mass = Mass { kg: 1.0, centre: [0.0; 3], inertia: [0.01, 0.01, 0.01, 0.0, 0.0, 0.0] };
    b
}

/// The period with a swing of 120 degrees, from the arithmetic-geometric mean, and the energy.
#[test]
fn a_pendulum_keeps_its_period_and_its_energy() {
    let swing = 120.0 * DEGREE;
    let (mut a, mut g) = (1f64, (swing / 2.0).cos());
    while (a - g).abs() > 1e-15 {
        (a, g) = ((a + g) / 2.0, (a * g).sqrt());
    }
    let period = 2.0 * std::f64::consts::PI * (0.5f64 / 9.81).sqrt() / a;
    let h = 1e-4;
    let half = (period / h / 2.0).round() as usize;
    let script = format!("place 0 {swing} 0\nenergy\n") + &format!("step {half} {h}\nlink 0\nenergy\n").repeat(40);
    let out = Engine::new(&pendulum()).play(&script);
    let total = |v: &[f64]| v[0] + v[1];
    let (start, deepest) = (total(&out[0]), 1.0 * 9.81 * 0.5);
    let mut worst = 0f64;
    for (n, both) in out[1..].chunks(2).enumerate() {
        // At the turning points speed is 0, whatever little the phase is off.
        let side = if n % 2 == 0 { -swing } else { swing };
        assert!((both[0][0] - side).abs() < 2e-3, "after {} halves: {} for {side}", n + 1, both[0][0]);
        worst = worst.max((total(&both[1]) - start).abs() / deepest);
    }
    println!("energy of the pendulum after 20 periods: {worst:.1e} of m g l");
    assert!(worst < 1e-3, "{worst:e}");
}

/// Dry friction holds below its torque and gives way above it; what slides loses m g h.
#[test]
fn dry_friction_holds_and_brakes() {
    let mut b = pendulum();
    axis(&mut b, 0).friction = 3.0;
    let e = Engine::new(&b);
    // 1 kg at 0.5 m weighs 4.905 N m at 90 degrees: 3 N m hold up to 37.7 degrees.
    let limit = (3.0f64 / 4.905).asin();
    let play = |q: f64| e.play(&format!("place 0 {q} 0\nstep 10000 1e-3\nlink 0\nunsolved\n"));
    let below = play(limit - 0.01);
    assert!((below[0][0] - (limit - 0.01)).abs() < 1.1e-5, "it creeps by a micrometre a second: {below:?}");
    let above = play(limit + 0.01);
    assert!(above[0][0] < limit - 0.005 && above[1] == [0.0], "{above:?}");

    // A wheel of 0.01 kg m2 at 10 rad/s under 0.05 N m stands after 2 s and 10 rad.
    let mut b = wheel();
    axis(&mut b, 0).friction = 0.05;
    let out = Engine::new(&b).play("place 0 0 10\nstep 19990 1e-4\nlink 0\nstep 1000 1e-4\nlink 0\n");
    assert!((out[0][1] - 0.005).abs() < 1e-9, "{out:?}");
    assert!((out[1][0] - 10.0).abs() < 1e-3 && out[1][1].abs() < 1e-12, "{out:?}");
}

/// A gear 50:1: the rotor counts 2500 times, the ratio may turn the direction round.
#[test]
fn a_rigid_gear_carries_its_rotor() {
    for ratio in [50.0, -50.0] {
        let mut b = wheel();
        axis(&mut b, 0).motor = Some(Motor { ratio, rotor: 2e-6, ..Default::default() });
        let out = Engine::new(&b).play("motor 0 0.01\nacceleration\nstep 1000 1e-3\nlink 0\nshaft 0\n");
        let expected = 0.01 * ratio / (0.01 + 2e-6 * 2500.0);
        assert!((out[0][0] - expected).abs() < 1e-12, "{out:?}");
        assert!((out[1][1] - expected).abs() < 1e-9 && (out[2][1] - expected * ratio).abs() < 1e-7, "{out:?}");
    }
}

/// Two masses on a spring swing with k (1/a + 1/b); the implicit step damps them by h w / 2.
#[test]
fn an_elastic_gear_swings() {
    let mut b = wheel();
    let gear = Gear { stiffness: 100.0, damping: 0.0, backlash: 0.0 };
    axis(&mut b, 0).motor = Some(Motor { ratio: 10.0, rotor: 5e-5, gear: Some(gear), ..Default::default() });
    let (joint, rotor) = (0.01f64, 0.005f64);
    let rate = (100.0 * (1.0 / joint + 1.0 / rotor)).sqrt();
    let h = 1e-5;
    let quarter = (std::f64::consts::FRAC_PI_2 / rate / h).round();
    let out = Engine::new(&b).play(&format!("rotor 0 0.01 0\nenergy\nstep {quarter} {h}\nlink 0\nstep {quarter} {h}\nlink 0\nenergy\n"));
    // Everything meets at the common centre, then changes sides.
    let centre = 0.01 * rotor / (joint + rotor);
    assert!((out[1][0] - centre).abs() < 1e-5 && (out[1][2] - centre).abs() < 1e-5, "{out:?}");
    assert!((out[2][2] - (centre - (0.01 - centre))).abs() < 5e-5, "{out:?}");
    assert!((out[0][1] - 0.5 * 100.0 * 1e-4).abs() < 1e-15 && (out[3][0] + out[3][1]) > 0.98 * out[0][1], "{out:?}");
}

/// Between the ends of the play the rotor turns alone, then it takes the joint along.
#[test]
fn backlash() {
    let mut b = wheel();
    let gear = Gear { stiffness: 1000.0, damping: 1.0, backlash: 0.02 };
    axis(&mut b, 0).friction = 0.1;
    axis(&mut b, 0).motor = Some(Motor { ratio: 10.0, rotor: 1e-6, gear: Some(gear), ..Default::default() });
    // 0.05 N m at the joint: less than its friction. The rotor of 1e-4 kg m2 falls through 0.01 rad in 6.3 ms.
    let e = Engine::new(&b);
    let out = e.play("motor 0 0.005\nstep 60 1e-4\nlink 0\nstep 2000 1e-4\nlink 0\nmotor 0 -0.005\nstep 5000 1e-4\nlink 0\nmotor 0 0.02\nstep 5000 1e-4\nlink 0\nunsolved\n");
    let (alone, leans, other, takes) = (&out[0], &out[1], &out[2], &out[3]);
    assert!(alone[0] == 0.0 && (alone[2] - 0.5 * 500.0 * 0.006 * 0.0061).abs() < 1e-9 && alone[6] == 0.0, "{alone:?}");
    assert!((leans[2] - leans[0] - (0.01 + 0.05 / 1000.0)).abs() < 1e-7 && (leans[6] - 0.05).abs() < 1e-5, "{leans:?}");
    assert!((other[2] - other[0] + (0.01 + 0.05 / 1000.0)).abs() < 1e-7, "{other:?}");
    assert!((takes[2] - takes[0] - 0.01).abs() < 5e-4 && takes[0] > 0.1, "{takes:?}");
    assert_eq!(out[4], [0.0]);
}

/// The torque at the shaft that just lifts a load, and the one that just lets it down.
#[test]
fn efficiency_counts_in_both_directions() {
    let load = 4.905; // N m, the pendulum at 90 degrees
    for elastic in [false, true] {
        let mut b = pendulum();
        let gear = Gear { stiffness: 5000.0, damping: 5.0, backlash: 0.001 };
        let motor =
            Motor { ratio: 10.0, rotor: 1e-5, efficiency: 0.8, efficiency_back: 0.6, gear: elastic.then_some(gear), ..Default::default() };
        axis(&mut b, 0).motor = Some(motor);
        let e = Engine::new(&b);
        let q = std::f64::consts::FRAC_PI_2;
        // Holds a torque for 0.2 s; where is it then? The load comes on slowly enough to settle.
        let moved = |torque: f64| {
            let hold = load * 0.8 / 10.0;
            let out = e.play(&format!("place 0 {q} 0\nmotor 0 {hold}\nstep 500 1e-4\nlink 0\nmotor 0 {torque}\nstep 2000 1e-4\nlink 0\n"));
            out[1][0] - out[0][0]
        };
        // The motor delivers load / 0.8 to lift and holds with 0.6 of the load.
        assert!(moved(load / 0.8 / 10.0 * 1.03) > 0.004, "{elastic} {}", moved(load / 0.8 / 10.0 * 1.03));
        assert!(moved(load / 0.8 / 10.0 * 0.97).abs() < 2e-3, "{elastic} {}", moved(load / 0.8 / 10.0 * 0.97));
        assert!(moved(load * 0.6 / 10.0 * 1.03).abs() < 2e-3, "{elastic} {}", moved(load * 0.6 / 10.0 * 1.03));
        assert!(moved(load * 0.6 / 10.0 * 0.97) < -0.004, "{elastic} {}", moved(load * 0.6 / 10.0 * 0.97));
    }
}

/// What the motor loses before the gear does not go through it: at a steady speed its torque is damping and friction and only
/// then the load with what the gear takes of it.
#[test]
fn the_gear_loses_nothing_of_what_the_motor_loses_itself() {
    let (load, share, friction, damping, torque) = (1.0, 0.5, 0.2, 1.5, 4.0);
    for elastic in [false, true] {
        let mut b = wheel();
        axis(&mut b, 0).motor = Some(Motor {
            rotor: 0.02,
            friction,
            damping,
            efficiency: share,
            efficiency_back: share,
            gear: elastic.then_some(Gear { stiffness: 500.0, damping: 1.0, backlash: 0.0 }),
            ..Default::default()
        });
        let e = Engine::new(&b);
        let steady =
            |motor: f64, load: f64| e.play(&format!("motor 0 {motor}\npush 0 0 0 0 0 0 0 {load} 0 0\nstep 20000 1e-4\nlink 0\n"))[0][1];
        let (against, along) = (steady(torque, -load), steady(0.0, load));
        assert!((against - (torque - friction - load / share) / damping).abs() < 1e-3, "{elastic} {against}");
        assert!((along - (load * share - friction) / damping).abs() < 1e-3, "{elastic} {along}");
    }
}

/// A gear with less than nothing on the way back holds everything without a motor.
#[test]
fn a_self_locking_gear() {
    let mut b = pendulum();
    axis(&mut b, 0).motor = Some(Motor { ratio: 100.0, rotor: 1e-6, efficiency: 0.4, efficiency_back: -0.5, ..Default::default() });
    let out = Engine::new(&b).play("place 0 1.5 0\nstep 1000 1e-3\nlink 0\n");
    assert!((out[0][0] - 1.5).abs() < 2e-3, "{out:?}");
}

/// What jams a joint holds up to its torque.
#[test]
fn blocked() {
    let e = Engine::new(&wheel());
    let out = e.play("place 0 0 5\nblock 0 1000\nstep 1 1e-3\nlink 0\nmotor 0 1\npush 0 0 0 0 0 0 0 900 0 0\nstep 100 1e-3\nlink 0\nblock 0 0\nstep 10 1e-3\nlink 0\n");
    assert!(out[0][1].abs() <= 1e-6 && out[1][1].abs() <= 1e-6, "{out:?}");
    assert!((out[2][1] - 900.0 / 0.01 * 0.01).abs() < 1e-2, "{out:?}");
}

/// Something thrown and tumbling keeps its energy while its centre falls freely. The error is
/// one of first order: a tenth of the step, a tenth of the error.
#[test]
fn a_thrown_box_tumbles_freely() {
    let mass = Mass { kg: 2.0, centre: [0.1, 0.0, 0.0], inertia: [0.01, 0.02, 0.025, 0.0, 0.0, 0.0] };
    let link = Link { name: "box".into(), parent: None, pose: Pose::NONE, joint: Joint::Free, mass, solids: Vec::new() };
    let e = Engine::new(&Bodies { gravity: [0.0, 0.0, -9.81], links: vec![link], ..Default::default() });
    let run = |steps: usize| {
        let h = 0.5 / steps as f64;
        // The centre starts at rest: the origin moves by -w x r.
        let out = e.play(&format!("free 0 0 0 0 1 0 0 0 0 -0.1 0.8 0.01 8 1\nenergy\nstep {steps} {h}\nenergy\nposes\n"));
        let p = &out[2];
        let [x, y, z] = Pose { at: [p[0], p[1], p[2]], turn: Turn([p[3], p[4], p[5], p[6]]) }.apply([0.1, 0.0, 0.0]);
        let off = norm([x - 0.1, y, z + 0.5 * 9.81 * 0.25]);
        (off, (out[0][0] + out[0][1] - out[1][0] - out[1][1]).abs() / out[0][0])
    };
    let (coarse, fine) = (run(5000), run(50000));
    println!(
        "a thrown box: {:.1e} m and {:.1e} of its energy off at 0.1 ms, {:.1e} m and {:.1e} at 0.01 ms",
        coarse.0, coarse.1, fine.0, fine.1
    );
    assert!(coarse.0 / fine.0 > 8.0 && coarse.1 / fine.1 > 8.0, "{coarse:?} {fine:?}");
    assert!(fine.0 < 1e-3 && fine.1 < 2e-3, "{fine:?}");
}

/// A circuit in steps of 10 us beside bodies in steps of 1 ms: the shaft is where both expect it, and
/// the arm moves as if everything went in the small steps.
#[test]
fn a_circuit_between_two_steps() {
    let mut b = read(SO101);
    let elbow = b.joint("elbow_flex").unwrap();
    let m = axis(&mut b, elbow).motor.as_mut().unwrap();
    // The motor of a small servo: 345:1, 4 ohms, some 6 mN m per ampere.
    (m.ratio, m.rotor, m.torque) = (345.0, 0.028 / 345.0 / 345.0, None);
    let e = Engine::new(&b);
    let run = |step: f64| {
        let count = (0.2 / step).round();
        e.play(&format!("place {elbow} -1 0\ndrive {elbow} 12 4 0.0065 1e-5 {step} {count}\nangles\nunsolved\n"))
    };
    let (coarse, fine) = (run(1e-3), run(1e-5));
    let off = (coarse[1][elbow] - fine[1][elbow]).abs() / DEGREE;
    println!("circuit at 10 us, bodies at 1 ms: {off:.4} degrees off after {:.1}", (fine[1][elbow] + 1.0) / DEGREE);
    assert!(coarse[0][0].abs() < 1e-9 && off < 0.1 && coarse[2] == [0.0], "{coarse:?} {fine:?}");
    assert!(fine[1][elbow] > -0.8, "{fine:?}");

    // Held by dry friction there is nothing to accelerate; else it is torque over inertia.
    let mut b = wheel();
    axis(&mut b, 0).friction = 0.5;
    axis(&mut b, 0).motor = Some(Motor { ratio: 10.0, rotor: 1e-4, ..Default::default() });
    let out = Engine::new(&b).play("motor 0 0.04\nfeel 1e-3\nmotor 0 0.06\nfeel 1e-3\n");
    assert!(out[0][0] > 1.0 && out[1][0].abs() < 1e-3, "{out:?}");
    assert!((out[2][0] - 0.02 / 100.0).abs() < 1e-15 && (out[3][0] + 0.05 / 2e-4).abs() < 1e-9, "{out:?}");
}

/// A moment of inertia said while it runs counts as the one in the table.
#[test]
fn a_rotor_that_is_known_late() {
    let with = |rotor: f64, script: &str| {
        let mut b = wheel();
        axis(&mut b, 0).motor = Some(Motor { ratio: 10.0, rotor, ..Default::default() });
        Engine::new(&b).play(&format!("{script}motor 0 0.05\nstep 200 1e-3\nlink 0\n"))
    };
    let (table, late) = (with(1e-3, ""), with(1e-5, "turns 0 1e-3\n"));
    assert!(table == late && table != with(1e-5, ""), "{table:?} {late:?}");
}

/// Any state at any step: solved to the end, finite, and within the stops.
#[test]
fn nothing_blows_up() {
    let mut b = read(SO101);
    for (n, l) in b.links.iter_mut().enumerate() {
        let Some(a) = l.joint.axis_mut() else { continue };
        let m = a.motor.as_mut().unwrap();
        (m.efficiency, m.efficiency_back) = (0.7, 0.3);
        if n % 2 == 0 {
            m.gear = Some(Gear { stiffness: 2000.0, damping: 0.5, backlash: 0.0175 });
            (m.friction, m.damping) = (0.02, 0.1);
        }
    }
    let e = Engine::new(&b);
    let mut r = Random(5);
    let mut script = String::new();
    for h in [1e-5, 1e-4, 1e-3, 1e-2] {
        for _ in 0..20 {
            script += "start\n";
            for (i, a) in b.axes() {
                let (low, high) = a.range.unwrap();
                let (at, speed, torque, block) = (r.range(low, high), r.range(-20.0, 20.0), r.range(-10.0, 10.0), r.range(-5.0, 5.0));
                script += &format!("place {i} {at} {speed}\nmotor {i} {torque}\nblock {i} {block}\n");
            }
            script += &format!("step 300 {h}\nangles\nunsolved\n");
        }
    }
    for both in e.play(&script).chunks(2) {
        assert_eq!(both[1], [0.0]);
        for (i, a) in b.axes() {
            let (low, high) = a.range.unwrap();
            assert!((low - 0.02..high + 0.02).contains(&both[0][i]), "{} {both:?}", a.name);
        }
    }
}

/// A copy of the state goes on to the same bits, and so does the same run cut elsewhere.
#[test]
fn copies_go_on_alike() {
    let e = Engine::new(&read(SO101));
    let push = "servo 2 998 2.7 0.5 2.94\nservo 3 998 2.7 -0.5 2.94\n";
    let ask = "angles\nlink 2\nlink 3\nposes\n";
    let out = e.play(&format!(
        "{push}step 300 1e-3\nkeep\nstep 700 1e-3\n{ask}back\nstep 350 1e-3\nstep 350 1e-3\n{ask}start\n{push}step 1000 1e-3\n{ask}"
    ));
    assert!(out[0][2] != 0.0);
    assert_eq!(out[..4], out[4..8]);
    assert_eq!(out[..4], out[8..]);
}

/// Nothing is read that was not written, and nothing overflows.
#[test]
fn sanitized() {
    let e = Engine::sanitized(&read(SO101));
    let Some(e) = e else { return println!("there is no gcc with sanitizers: nothing was tested") };
    let more = "servo 2 998 2.7 0.5 2.94\nblock 3 1\npush 5 1 2 3 0 0 0 0 0 0\nload 5 0.1 0 0 0\nstep 500 1e-3\n";
    let out = e.play(&format!("{more}acceleration\nangles\nposes\nenergy\nshaft 2\nlink 2\nunsolved\n"));
    assert_eq!(out[6], [0.0]);
}

/// The step in microseconds; the README of the plan wants it measured.
#[test]
fn speed() {
    let e = Engine::new(&read(SO101));
    let script = format!("{}step 100000 1e-3\nunsolved\n", "servo 2 998 2.7 0.5 2.94\nservo 3 998 2.7 -0.5 2.94\n");
    let start = std::time::Instant::now();
    let out = e.play(&script);
    let took = start.elapsed().as_secs_f64();
    assert_eq!(out[0], [0.0]);
    println!("100 s of the SO-101 in steps of 1 ms: {took:.2} s, {:.1} us a step, {:.0} times real time", took * 10.0, 100.0 / took);
}

/// A load that a rigid gear holds at rest weighs on it with what gravity says, m g l = 4.905 N m, from the first step on, whatever the
/// gear loses.
#[test]
fn a_gear_at_rest_carries_the_load_and_no_more() {
    let load = 4.905;
    for efficiency in [0.35, 0.49, 0.5, 0.51, 0.8] {
        let back = 2.0 - 1.0 / efficiency;
        for rotor in [0.0, 1e-6, 1e-4] {
            let mut b = pendulum();
            axis(&mut b, 0).motor = Some(Motor { ratio: 50.0, rotor, efficiency, efficiency_back: back, ..Default::default() });
            let e = Engine::new(&b);
            // Without a motor where the gear holds by itself, else with the middle between what lifts the load and what lets it down.
            let motor = if back <= 0.0 { 0.0 } else { load * (back + 1.0 / efficiency) / 2.0 / 50.0 };
            for h in [1e-3, 1e-4, 1e-5] {
                let mut play = format!("place 0 {} 0\nmotor 0 {motor}\n", std::f64::consts::FRAC_PI_2);
                (0..200).for_each(|_| play += &format!("step 1 {h}\nlink 0\n"));
                let out = e.play(&play);
                for (i, o) in out.iter().enumerate() {
                    assert!((o[6] - load).abs() < 2e-3 * load, "{efficiency}, rotor {rotor}, step {i} of {h} s: {} N m", o[6]);
                }
                assert!((out[199][0] - std::f64::consts::FRAC_PI_2).abs() < 1e-6, "{efficiency}, rotor {rotor}: {:?}", out[199]);
            }
        }
    }
}

/// What only a motor moves from rest: up once it gives load / efficiency, down once it gives what the gear holds beyond the load, for with
/// a loss of e = 1 / efficiency - 1 times the load on the way back that is e - 1 of it.
#[test]
fn a_self_locking_gear_obeys_its_motor() {
    let (load, efficiency) = (4.905, 0.4);
    let mut b = pendulum();
    let motor = Motor { ratio: 50.0, rotor: 1e-5, efficiency, efficiency_back: 2.0 - 1.0 / efficiency, ..Default::default() };
    axis(&mut b, 0).motor = Some(motor);
    let e = Engine::new(&b);
    let moved = |torque: f64| {
        let start = std::f64::consts::FRAC_PI_2;
        let play = format!("place 0 {start} 0\nstep 100 1e-4\nmotor 0 {}\nstep 1000 1e-4\nlink 0\n", torque / 50.0);
        e.play(&play)[0][0] - start
    };
    let (lifts, lowers) = (load / efficiency, load * (1.0 / efficiency - 2.0));
    assert!(moved(lifts * 0.97).abs() < 1e-5 && moved(lifts * 1.03) > 1e-3, "{} {}", moved(lifts * 0.97), moved(lifts * 1.03));
    assert!(moved(-lowers * 0.97).abs() < 1e-5 && moved(-lowers * 1.03) < -1e-3, "{} {}", moved(-lowers * 0.97), moved(-lowers * 1.03));
}
