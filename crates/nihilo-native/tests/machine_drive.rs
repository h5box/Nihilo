//! A motor on one board, the joint it moves, and what the joint gives back: the equations of a motor
//! with brushes, a rigid gear and a pendulum, integrated here by themselves.

mod machines;

use machines::{Made, made, written};
use nihilo_ir::Fidelity;
use nihilo_ir::machine::{MachineAction, MachineScenario};
use nihilo_motion::machine::{Act, Deed};
use nihilo_native::{Moves, Played};
use std::f64::consts::PI;
use std::sync::LazyLock;

/// Winding, brushes, and the supply that feeds them.
const OHMS: f64 = 2.0 + 0.05 + 0.05;
const KT: f64 = 0.02;
const ROTOR: f64 = 2e-6;
const RATIO: f64 = 20.0;
const MASS: f64 = 0.2;
const LENGTH: f64 = 0.2;
const DAMPING: f64 = 0.01;
const FRICTION: f64 = 0.02;

const PACKAGE: &str = r#"package "1.0.0"
brief "A motor with brushes"
part Brushed {
    class harness
    brief "Turns a shaft"
    param inertia number 2e-6
    pin 1 P passive
    pin 2 N passive
    pin 3 SHAFT analog
    port out shaft { shaft SHAFT }
    model { resistor r P A ohms 2ohm; supply e A N volts 0V ohms 0.05ohm }
    behavior "brushed.c" { symbol brushed }
}
"#;
/// The voltage that turning makes follows the speed 50 us later at the most.
const MODEL: &str = r#"#include "nh_model.h"
#define KT 0.02
static void wake(nh_part *p, void *state) {
    (void)state;
    nh_torque(p, PIN_SHAFT, KT * nh_amps(p, ELEMENT_R));
    nh_tune(p, ELEM_E_VOLTS, KT * nh_speed(p, PIN_SHAFT));
    nh_wake_at(p, nh_now(p) + 50 * NH_US);
}
static void power(nh_part *p, void *state, bool on) {
    if (on) {
        nh_inertia(p, PIN_SHAFT, nh_param(p, PARAM_INERTIA));
        wake(p, state);
    }
}
const nh_model brushed = {.name = "brushed", .power = power, .wake = wake};
"#;
const DRIVE: &str = "use world/bench-supply, test/brushed
device Drive {
    net V 12V
    net GND ground
    net SHAFT
    harness {
        m: Brushed
        m.P -- V
        m.N -- GND
        m.SHAFT -- SHAFT
        bench: BenchSupply
        bench.P -- V
        bench.N -- GND
    }
    limits { supply-current 5A }
}
";
const MACHINE: &str = "use drive
machine Swing {
    link stand { box 80mm x 80mm x 60mm; mass 1kg }
    link arm { box 1mm x 1mm x 200mm; mass 200g }
    joint pivot from stand to arm {
        hinge y
        at 0mm 0mm 60mm
        range -400deg..400deg
        friction 0.02Nm;  damping 0.01Nms/rad
        drive drive/m.SHAFT ratio 20
        safe coast
    }
    drive: Drive { on stand at 0mm 0mm 5mm }
    limits { cable-drop 10% }
}
scenario swings for 400ms {
    pose pivot 170deg
    at 0ms set drive/bench.volts 0V
    at 50ms set drive/bench.volts 6V
}
";

/// The same motor as an element of the circuit.
const ELEMENT: (&str, &str) =
    ("model { resistor r P A ohms 2ohm; supply e A N volts 0V ohms 0.05ohm }", "model { dcmotor m P N ohms 2.05ohm henries 50uH kt 0.02 }");
const WEIGHS: &str = r#"#include "nh_model.h"
static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on) {
        nh_inertia(p, PIN_SHAFT, nh_param(p, PARAM_INERTIA));
    }
}
const nh_model brushed = {.name = "brushed", .power = power};
"#;

static SWING: LazyLock<Made> = LazyLock::new(|| swing("swing", MACHINE, PACKAGE, MODEL));
static ELEMENTAL: LazyLock<Made> = LazyLock::new(|| swing("elemental", MACHINE, &PACKAGE.replace(ELEMENT.0, ELEMENT.1), WEIGHS));

fn swing(name: &str, machine: &str, package: &str, model: &str) -> Made {
    made(&written(
        name,
        &[
            ("nihilo.toml", "[machine]\nname = \"swing\"\n"),
            ("hw/main.nhl", machine),
            ("drive/nihilo.toml", "[device]\nname = \"drive\"\n"),
            ("drive/hw/main.nhl", DRIVE),
            ("drive/packages/test/brushed/package.nhl", package),
            ("drive/packages/test/brushed/brushed.c", model),
        ],
    ))
}

fn play(more: &[(f64, MachineAction)]) -> Played {
    SWING.play(&SWING.with("swings", more), Fidelity::Fast, &[])
}

/// Angle and speed at each of these times, by steps of 5 us; `load` in N m at the joint.
fn referee(times: &[f64], load: impl Fn(f64) -> f64) -> Vec<(f64, f64)> {
    let inertia = MASS * (LENGTH * LENGTH / 3.0 + 1e-6 / 12.0) + ROTOR * RATIO * RATIO;
    let volts = |t: f64| if t < 0.05 { 0.0 } else { 6.0 };
    let acceleration = |t: f64, a: f64, w: f64| {
        let amps = (volts(t) - KT * RATIO * w) / OHMS;
        let pull = RATIO * KT * amps + MASS * 9.81 * LENGTH / 2.0 * a.sin() - DAMPING * w + load(t);
        let rub = if w == 0.0 { pull.clamp(-FRICTION, FRICTION) } else { FRICTION * w.signum() };
        (pull - rub) / inertia
    };
    let (mut t, mut a, mut w) = (0.0, 170f64.to_radians(), 0.0);
    let h = 5e-6;
    let mut out = Vec::new();
    for &until in times {
        while t < until - h / 2.0 {
            let half = w + h / 2.0 * acceleration(t + h / 4.0, a, w);
            w += h * acceleration(t + h / 2.0, a + h / 2.0 * w, half);
            a += h * half;
            t += h;
        }
        out.push((a, w));
    }
    out
}

fn compared(p: &Played, load: impl Fn(f64) -> f64) {
    let track = &p.motion.links[SWING.stand.moving.joints[0]];
    let picked: Vec<usize> = (0..p.motion.at.len()).step_by(20).collect();
    let times: Vec<f64> = picked.iter().map(|&i| p.motion.at[i]).collect();
    let (mut angle, mut speed): (f64, f64) = (0.0, 0.0);
    for (&i, (a, w)) in picked.iter().zip(referee(&times, load)) {
        println!("{:.3} s: {:.4} {:.4} rad, {:.4} {:.4} rad/s", p.motion.at[i], track.angle[i], a, track.speed[i], w);
        angle = angle.max((track.angle[i] - a).abs());
        speed = speed.max((track.speed[i] - w).abs());
    }
    println!("{angle} rad, {speed} rad/s apart; {} s for 0.4 s", p.report.host_seconds);
    assert!(angle < 0.005 && speed < 0.02, "{angle} rad, {speed} rad/s");
}

#[test]
fn a_motor_swings_an_arm() {
    compared(&play(&[]), |_| 0.0);
}

/// What the source says of a unit is there from the start: with the 12 V that the supply has by itself the arm would
/// have moved in the first 50 ms.
#[test]
fn a_unit_as_somebody_set_it() {
    let set = MACHINE
        .replace("on stand at 0mm 0mm 5mm }", "on stand at 0mm 0mm 5mm; set bench.volts 0V }")
        .replace("    at 0ms set drive/bench.volts 0V\n", "");
    let made = swing("set", &set, PACKAGE, MODEL);
    compared(&made.play(&made.with("swings", &[]), Fidelity::Fast, &[]), |_| 0.0);
}

#[test]
fn a_motor_that_is_an_element() {
    let load = MachineAction::Load { joint: 0, torque: -0.5, hold: Some(0.1) };
    let sc = ELEMENTAL.with("swings", &[(0.2, load)]);
    for f in [Fidelity::Fast, Fidelity::Exact] {
        compared(&ELEMENTAL.play(&sc, f, &[]), |t| if (0.2..0.3).contains(&t) { -0.5 } else { 0.0 });
    }
}

/// N m/rad and rad, both at the joint: softer and with more play than anything one would buy.
const SPRING: f64 = 20.0;
const PLAY: f64 = 2.0 * PI / 180.0;

/// The rotor on its own, and between it and the arm a spring that begins behind half of the play.
#[test]
fn a_gear_that_gives_way() {
    gives_way("soft", &PACKAGE.replace(ELEMENT.0, ELEMENT.1), WEIGHS);
}

/// The package does not say how heavy the rotor is, only its model does when it wakes.
#[test]
fn a_gear_behind_a_rotor_that_only_the_model_knows() {
    let package = PACKAGE.replace(ELEMENT.0, ELEMENT.1).replace("    param inertia number 2e-6\n", "");
    gives_way("untold", &package, &WEIGHS.replace("nh_param(p, PARAM_INERTIA)", "2e-6"));
}

fn gives_way(name: &str, package: &str, model: &str) {
    let soft = MACHINE.replace("ratio 20", "ratio 20 stiffness 20Nm/rad backlash 2deg");
    let made = swing(name, &soft, package, model);
    let load = MachineAction::Load { joint: 0, torque: -0.5, hold: Some(0.1) };
    let sc = made.with("swings", &[(0.2, load)]);
    let (rotor, arm) = (ROTOR * RATIO * RATIO, MASS * (LENGTH * LENGTH / 3.0 + 1e-6 / 12.0));
    let slope = |t: f64, [r, u, a, w]: [f64; 4]| {
        let volts = if t < 0.05 { 0.0 } else { 6.0 };
        let pull = RATIO * KT * (volts - KT * RATIO * u) / OHMS;
        let wound = SPRING * ((r - a).abs() - PLAY / 2.0).max(0.0) * (r - a).signum();
        let load = if (0.2..0.3).contains(&t) { -0.5 } else { 0.0 };
        let free = wound + MASS * 9.81 * LENGTH / 2.0 * a.sin() - DAMPING * w + load;
        let rub = if w == 0.0 { free.clamp(-FRICTION, FRICTION) } else { FRICTION * w.signum() };
        [u, (pull - wound) / rotor, w, (free - rub) / arm]
    };
    for f in [Fidelity::Fast, Fidelity::Exact] {
        let p = made.play(&sc, f, &[]);
        let track = &p.motion.links[made.stand.moving.joints[0]];
        let h = 2e-6;
        let (mut x, mut n, mut angle) = ([170f64.to_radians(), 0.0, 170f64.to_radians(), 0.0], 0u64, 0.0f64);
        for (i, &t) in p.motion.at.iter().enumerate() {
            while (n as f64 + 0.5) * h < t {
                let now = (n as f64 + 0.5) * h;
                let on = |k: [f64; 4], h: f64| std::array::from_fn(|i| x[i] + h * k[i]);
                x = on(slope(now, on(slope(now, x), h / 2.0)), h);
                n += 1;
            }
            angle = angle.max((track.angle[i] - x[2]).abs());
            if i % 40 == 0 {
                println!("{t:.3} s: {:.4} {:.4} rad, {:.3} {:.3} rad/s", track.angle[i], x[2], track.speed[i], x[3]);
            }
        }
        println!("{f:?}: {angle} rad apart");
        assert!(angle < 0.005, "{angle} rad");
    }
}

/// A servo that turns its shaft to where it counts 0. Put on with the shaft at 30 degrees it takes the joint 1.5 degrees back, and with the shaft at 0
/// it stays.
#[test]
fn a_shaft_that_somebody_put_on_askew() {
    let package = PACKAGE.replace(ELEMENT.0, ELEMENT.1);
    let servo = WEIGHS.replace(
        "const nh_model brushed = {",
        "static void wake(nh_part *p, void *state) {\n(void)state;\nnh_torque(p, PIN_SHAFT, -0.05 * nh_angle(p, PIN_SHAFT) - 2e-3 * nh_speed(p, PIN_SHAFT));\n\
         nh_wake_at(p, nh_now(p) + 50 * NH_US);\n}\nconst nh_model brushed = {.wake = wake, ",
    );
    let servo = servo.replace("nh_param(p, PARAM_INERTIA));", "nh_param(p, PARAM_INERTIA));\nwake(p, state);");
    let servo = servo.replacen("static void power", "static void wake(nh_part *p, void *state);\nstatic void power", 1);
    let light = MACHINE
        .replace("mass 200g", "mass 100mg")
        .replace("friction 0.02Nm;  damping 0.01Nms/rad", "friction 0Nm;  damping 0Nms/rad")
        .replace("    pose pivot 170deg\n", "")
        .replace("    at 50ms set drive/bench.volts 6V\n", "");
    for (name, zero, ends) in [("straight", "", 0.0), ("askew", " zero 30deg", -1.5f64)] {
        let made = swing(name, &light.replace("ratio 20", &format!("ratio 20{zero}")), &package, &servo);
        let p = made.play(&made.with("swings", &[]), Fidelity::Fast, &[]);
        let angle = p.motion.links[made.stand.moving.joints[0]].angle.last().unwrap().to_degrees();
        println!("{name}: {angle} degrees");
        assert!((angle - ends).abs() < 0.02, "{name}: {angle} degrees");
    }
}

/// A hand pushes from the first moment on, before the model has said how heavy its rotor is. Whoever pushes with M for the time t gives
/// what stood still no more speed than M t / J, and no more energy than J of that.
#[test]
fn a_push_at_the_very_beginning() {
    let package = PACKAGE.replace(ELEMENT.0, ELEMENT.1).replace("    param inertia number 2e-6\n", "");
    let light = MACHINE
        .replace("mass 200g", "mass 100mg")
        .replace("friction 0.02Nm;  damping 0.01Nms/rad", "friction 0Nm;  damping 0Nms/rad")
        .replace("    pose pivot 170deg\n", "")
        .replace("    at 50ms set drive/bench.volts 6V\n", "");
    let made = swing("pushed", &light, &package, &WEIGHS.replace("nh_param(p, PARAM_INERTIA)", "2e-6"));
    let (push, hold) = (0.1, 0.5e-3);
    let sc = made.with("swings", &[(0.0, MachineAction::Load { joint: 0, torque: push, hold: Some(hold) })]);
    let inertia = ROTOR * RATIO * RATIO + 1e-4 * LENGTH * LENGTH / 3.0;
    for f in [Fidelity::Fast, Fidelity::Exact] {
        let p = made.play(&sc, f, &[]);
        let track = &p.motion.links[made.stand.moving.joints[0]];
        let fastest = track.speed.iter().fold(0.0f64, |m, s| m.max(s.abs()));
        let most = push * hold / inertia;
        println!("{f:?}: {fastest} rad/s of {most}");
        assert!(fastest < 1.01 * most && fastest > 0.9 * most, "{f:?}: {fastest} rad/s, {most} at most");
    }
}

/// A part behind the gear tells where its shaft is, as a voltage. It sees the joint, not the motor, and the joint does not feel it:
/// with dry friction in it that no pendulum of this size gets over, the arm swings as without.
#[test]
fn a_shaft_that_goes_along() {
    const SEES: &str = r#"package "1.0.0"
brief "A voltage that follows a shaft"
part Seeing {
    class harness
    brief "0.1 V for each radian"
    pin 1 OUT passive
    pin 2 GND ground
    pin 3 SHAFT analog
    port out shaft { shaft SHAFT }
    model { supply e OUT GND volts 0V ohms 1ohm }
    behavior "seeing.c" { symbol seeing }
}
"#;
    const LOOKS: &str = r#"#include "nh_model.h"
static void wake(nh_part *p, void *state) {
    (void)state;
    nh_friction(p, PIN_SHAFT, 5, 0);
    nh_tune(p, ELEM_E_VOLTS, 0.1 * nh_angle(p, PIN_SHAFT));
    nh_wake_at(p, nh_now(p) + 50 * NH_US);
}
static void power(nh_part *p, void *state, bool on) {
    if (on) {
        wake(p, state);
    }
}
const nh_model seeing = {.name = "seeing", .power = power, .wake = wake};
"#;
    let drive = DRIVE
        .replace("test/brushed", "test/brushed, test/seeing")
        .replace("        bench: Bench", "        s: Seeing\n        s.GND -- GND\n        bench: Bench");
    let drive = drive.replace("    net SHAFT\n", "    net SHAFT\n    net SEEN\n").replace("s.GND", "s.OUT -- SEEN\n        s.GND");
    let machine = MACHINE.replace("        safe coast", "        turns drive/s.SHAFT ratio -2 zero 30deg\n        safe coast");
    let made = made(&written(
        "along",
        &[
            ("nihilo.toml", "[machine]\nname = \"swing\"\n"),
            ("hw/main.nhl", &machine),
            ("drive/nihilo.toml", "[device]\nname = \"drive\"\n"),
            ("drive/hw/main.nhl", &drive),
            ("drive/packages/test/brushed/package.nhl", PACKAGE),
            ("drive/packages/test/brushed/brushed.c", MODEL),
            ("drive/packages/test/seeing/package.nhl", SEES),
            ("drive/packages/test/seeing/seeing.c", LOOKS),
        ],
    ));
    let p = made.play(&made.with("swings", &[]), Fidelity::Exact, &["drive/SEEN"]);
    let free = SWING.play(&SWING.with("swings", &[]), Fidelity::Exact, &[]);
    let link = made.stand.moving.joints[0];
    let (with, without) = (&p.motion.links[link].angle, &free.motion.links[SWING.stand.moving.joints[0]].angle);
    let furthest = with.iter().zip(without).fold(0.0f64, |m, (a, b)| m.max((a - b).abs()));
    assert!(with.len() == without.len() && furthest < 1e-6, "{furthest} rad apart");
    let wave = &p.report.nodes[0].waves[0].points;
    let (mut off, mut swept) = (0.0f64, 0.0f64);
    for (at, angle) in p.motion.at.iter().zip(with).filter(|(at, _)| **at > 1e-3) {
        // The last voltage before that moment, which is 50 us old at the most.
        let volts = wave[wave.partition_point(|w| w.0 <= *at) - 1].1;
        off = off.max((volts / 0.1 - (-2.0 * angle + PI / 6.0)).abs());
        swept = swept.max((angle - with[0]).abs());
    }
    println!("{swept} rad swept, {off} rad off");
    assert!(swept > 1.0 && off < 0.01, "{swept} rad swept, {off} rad off");
}

#[test]
fn a_hand_that_pushes_back() {
    let load = MachineAction::Load { joint: 0, torque: -0.5, hold: Some(0.1) };
    compared(&play(&[(0.2, load)]), |t| if (0.2..0.3).contains(&t) { -0.5 } else { 0.0 });
}

/// From the middle of a step of the bodies, in another process.
#[test]
fn a_swing_in_a_snapshot() {
    let sc = SWING.with("swings", &[(0.2, MachineAction::Load { joint: 0, torque: -0.5, hold: None })]);
    let (stand, d) = (&SWING.stand, &SWING.stand.whole.design);
    let story = stand.whole.scenario(&sc).unwrap();
    let mut one = stand.start(Fidelity::Fast).unwrap();
    one.begin_moving(d, &story, &Default::default(), &stand.moves(&sc).unwrap()).unwrap();
    one.run_until(0.123_456_7).unwrap();
    let there = one.snapshot().unwrap();
    one.run_until(sc.duration).unwrap();
    let straight = stand.motion(&mut one).unwrap();
    let mut other = stand.start(Fidelity::Fast).unwrap();
    other.restore(&there).unwrap();
    other.run_until(0.3).unwrap();
    other.run_until(sc.duration).unwrap();
    assert!(straight.at.len() == 801 && straight == stand.motion(&mut other).unwrap());
}

/// Nothing turns, so all of the voltage falls across the winding.
#[test]
fn a_joint_that_is_blocked() {
    let p = play(&[(0.06, MachineAction::Block { joint: 0, hold: None })]);
    let track = &p.motion.links[SWING.stand.moving.joints[0]];
    let last = track.angle.len() - 1;
    assert!((track.angle[last] - track.angle[last - 400]).abs() < 1e-5);
    let amps = p.report.nodes[0].parts[SWING.stand.whole.design.part_by_path("drive/m").unwrap()].peak_amps;
    assert!((amps - 6.0 / OHMS).abs() < 0.01, "{amps} A");
    assert!((track.torque[last] - RATIO * KT * 6.0 / OHMS).abs() < 0.01, "{} N m", track.torque[last]);
    assert!(track.angle[last] < PI * 2.0);
}

/// Whoever steers the run from outside does what a scenario does, and hears of each moment once.
#[test]
fn a_hand_from_outside() {
    let (stand, d) = (&SWING.stand, &SWING.stand.whole.design);
    let link = stand.moving.joints[0];
    let load = |hold| MachineAction::Load { joint: 0, torque: -0.5, hold };
    let run = |sc: &MachineScenario| {
        let mut s = stand.start(Fidelity::Fast).unwrap();
        s.begin_moving(d, &stand.whole.scenario(sc).unwrap(), &Default::default(), &stand.moves(sc).unwrap()).unwrap();
        s
    };
    let told = SWING.with("swings", &[(0.2, load(Some(0.1)))]);
    let mut one = run(&told);
    one.run_until(0.4).unwrap();
    let whole = stand.motion(&mut one).unwrap();

    // The other one is told of an endless load at 0.1 s that the hand undoes at once, and of one at 0.35 s that it does not touch.
    let twist = |torque, until| Moves { acts: vec![Act { from: 0.0, until, link, deed: Deed::Twist(torque) }], ..Moves::default() };
    let mut other = run(&SWING.with("swings", &[(0.1, load(None)), (0.35, MachineAction::Release { joint: 0 })]));
    let (mut at, mut angle) = (Vec::new(), Vec::new());
    for i in 1..=8 {
        other.run_until(i as f64 * 0.05).unwrap();
        match i {
            2 => other.move_bodies(&twist(0.0, None)).unwrap(),
            4 => other.move_bodies(&twist(-0.5, Some(0.1))).unwrap(),
            _ => {}
        }
        let m = stand.moved(&mut other).unwrap();
        let known = !at.is_empty() as usize;
        assert!(known == 0 || at.last() == Some(&m.at[0]));
        at.extend(&m.at[known..]);
        angle.extend(&m.links[link].angle[known..]);
    }
    assert_eq!(at, whole.at);
    let off = angle.iter().zip(&whole.links[link].angle).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    assert!(off < 1e-9, "{off} rad");

    // Put somewhere it stands there; held it stays, and the next scenario is free of that.
    let there = Moves { pose: vec![(link, 1.0)], places: Vec::new(), acts: vec![Act { from: 0.0, until: None, link, deed: Deed::Hold }] };
    other.move_bodies(&there).unwrap();
    other.run_until(0.5).unwrap();
    let m = stand.moved(&mut other).unwrap();
    assert!((m.links[link].angle.last().unwrap() - 1.0).abs() < 1e-3 && m.links[link].speed.last().unwrap().abs() < 1e-2, "{m:?}");
    let sc = SWING.with("swings", &[]);
    let p = stand.play(&mut other, &sc, &Default::default()).unwrap();
    assert!(p.motion.at[0] == 0.0 && p.motion.at[1] > 0.0);
    assert!(p.motion.links[link].angle.last().unwrap() - p.motion.links[link].angle[0] > 1.0);

    // What there is not.
    for wrong in [
        Moves { pose: vec![(99, 1.0)], ..Moves::default() },
        Moves { pose: vec![(link, f64::NAN)], ..Moves::default() },
        Moves { acts: vec![Act { from: 0.1, until: None, link, deed: Deed::Hold }], ..Moves::default() },
    ] {
        assert_eq!(other.move_bodies(&wrong).unwrap_err().code, "S022");
    }
}
