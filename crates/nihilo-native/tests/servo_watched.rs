//! The bus servo of `examples/arm6` without its wire and firmware: `rt/nh_servo.c` with the values of its package against the whole servo that hears its
//! goals over the wire.

mod machines;

use machines::{Made, made, written};
use nihilo_ir::machine::MachineAction;
use nihilo_ir::{Action, Fidelity};
use nihilo_motion::servo::{SERVO, Servo};
use nihilo_motion::watched::Tried;
use nihilo_motion::{ENGINE, MATH};
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const DEVICE: &str = "use passive, mcu/ch32v003, firmware/sts-servo, servo/sts3215, world/bench-supply
device Lifter {
    net V3V3 3.3V
    net V12 12V
    net GND ground
    net DATA
    mcu: Ch32v003
    mcu.VDD -- V3V3
    mcu.VSS -- GND
    mcu.uart(bus).tx -- rbus: Res(1k) -- DATA
    mcu.uart(bus).rx -- DATA
    V3V3 -- rup: Res(10k) -- DATA
    one: Sts3215C018(id: 1)
    one.VCC -- V12
    one.GND -- GND
    one.bus -- DATA
    harness {
        logic: BenchSupply
        logic.P -- V3V3
        logic.N -- GND
        motors: BenchSupply
        motors.P -- V12
        motors.N -- GND
    }
}
";
/// As the hub of `examples/arm6` tells its servos: the way to a goal is that of the hub, time and speed 0.
const FIRMWARE: &str = r#"#include "board.h"
#include "hal.h"
#include "sts_servo.h"
static const int16_t WAY[] = {WAY_OF_THE_TEST};
int main(void) {
    static const uint8_t id[] = {1}, most[] = {254};
    uint8_t packet[24];
    hal_init();
    hal_uart_init(BOARD_BUS, 1000000);
    while (hal_millis() < 20)
        hal_sleep_ms(1);
    hal_uart_write(BOARD_BUS, packet, servo_sync_write(packet, id, 1, SERVO_REG_MOST_ACCELERATION, most, 1));
    for (uint32_t i = 0; i < sizeof WAY / sizeof *WAY; i++) {
        while (hal_millis() < 30 + 10 * i)
            hal_sleep_ms(1);
        const uint16_t steps = (uint16_t)(2048 + WAY[i]);
        const uint8_t goal[] = {(uint8_t)steps, (uint8_t)(steps >> 8), 0, 0, 0, 0, LIMIT & 255, LIMIT >> 8};
        hal_uart_write(BOARD_BUS, packet, servo_sync_write(packet, id, 1, SERVO_REG_GOAL, goal, 8));
    }
    for (;;)
        hal_sleep_ms(100);
}
"#;
const MACHINE: &str = "use lifter
machine Lifts {
    link stand { box 80mm x 80mm x 60mm; mass 1kg }
    link bar { box 20mm x 20mm x 200mm; mass 300g }
    joint pivot from stand to bar {
        hinge y
        at 0mm 0mm 60mm
        range -90deg..90deg
        drive lifter/one.OUT ratio 1
        safe coast
    }
    lifter: Lifter { on stand at 0mm 0mm 5mm }
}
scenario moves for 100ms {
    pose pivot 0deg
    at 0ms set lifter/logic.volts 3.3V
}
";
/// When the first goal comes, and one every 10 ms, s.
const BEGINS: f64 = 0.030;
const EVERY: f64 = 0.010;
/// s of a step of the bodies, and that a packet of 17 bytes is on the wire.
const STEP: f64 = 5e-4;
const WIRE: f64 = 170e-6;
const TURN: f64 = std::f64::consts::TAU;

/// What the package says of the servo, its registers as they come from the factory and what the hub writes into them. `limit`: thousandths.
fn known(made: &Made, limit: f64) -> Servo {
    let d = &made.machine.designs[0];
    let part = &d.parts[d.part_by_path("one").unwrap()];
    let value = |name: &str| part.params[name].value;
    Servo {
        kt: value("kt"),
        ohms: value("ohms"),
        viscous: value("viscous"),
        friction: value("friction"),
        by_motor: value("by_motor"),
        by_load: value("by_load"),
        still: value("still"),
        still_by_motor: value("still_by_motor"),
        still_by_load: value("still_by_load"),
        still_by_motor2: value("still_by_motor2"),
        still_by_load2: value("still_by_load2"),
        slow: value("slow"),
        steep: value("steep"),
        gear: value("gear"),
        gain: 32.0 * value("gain"),
        most: limit / 1000.0,
        fast: value("speed"),
        rises: 254.0 * 100.0 * TURN / 4096.0,
        steps: 4096.0,
        dead: 1.0,
        least: 0.016,
        beat: 1e-3,
        low: 3.5,
        blocked: 0.8,
        patience: 2.0,
        holds: 0.2,
        hot: 70.0,
        idle: value("idle"),
        // Estimates of the package: motor.h.
        winding: 2.0,
        follows: 6.0,
        housing: 45.0,
        surrounds: 14.0,
    }
}

/// kg m2 at the shaft.
fn inertia(made: &Made) -> f64 {
    let d = &made.machine.designs[0];
    d.parts[d.part_by_path("one").unwrap()].params["inertia"].value
}

/// `examples/arm6/hub/servo.json`.
#[derive(Debug, Serialize, Deserialize)]
struct Kept {
    /// For a person.
    about: String,
    /// kg m2 at the shaft, as its package says.
    rotor: f64,
    numbers: Servo,
    tried: Tried,
    /// Degrees at the worst moment; torque and current as shares of what they were, root of the mean square over 10 ms.
    apart: BTreeMap<String, [f64; 3]>,
    /// How `nihilo sim` plays the full servo; nothing here makes it.
    alone: serde_json::Value,
}

/// N m from outside, from when to when.
type Push = (f64, f64, f64);

struct Run {
    made: Made,
    limit: f64,
    /// When each has come, s, and rad.
    goals: Vec<(f64, f64)>,
    pushes: Vec<Push>,
    around: f64,
    angle: Vec<f64>,
    speed: Vec<f64>,
    torque: Vec<f64>,
    volts: Vec<f64>,
    amps: Vec<f64>,
}

/// `volts`: what the supply is set to, and when.
fn played(name: &str, seconds: f64, limit: f64, around: f64, volts: &[(f64, f64)], pushes: &[Push], way: impl Fn(f64) -> f64) -> Run {
    let count = ((seconds - BEGINS) / EVERY) as usize;
    let steps: Vec<i32> = (0..count).map(|i| (way(i as f64 * EVERY) * 4096.0 / TURN).round() as i32).collect();
    let table = steps.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
    let firmware = FIRMWARE.replace("WAY_OF_THE_TEST", &table).replace("LIMIT", &format!("{limit}"));
    let made = made(&written(
        &format!("servo-watched-{name}"),
        &[
            ("nihilo.toml", "[machine]\nname = \"lifts\"\n"),
            ("hw/main.nhl", MACHINE),
            ("lifter/nihilo.toml", "[device]\nname = \"lifter\"\nfirmware = [\"fw/main.c\"]\n"),
            ("lifter/hw/main.nhl", DEVICE),
            ("lifter/fw/main.c", &firmware),
        ],
    ));
    let part = made.machine.designs[0].part_by_path("motors").unwrap();
    let mut more = vec![(0.0, MachineAction::Ambient { celsius: around, over: 0.0 })];
    more.extend(volts.iter().map(|(at, v)| {
        (*at, MachineAction::Unit { unit: 0, action: Action::Set { part, stimulus: "volts".into(), value: *v, over: 0.0 } })
    }));
    more.extend(pushes.iter().map(|(at, until, torque)| (*at, MachineAction::Load { joint: 0, torque: *torque, hold: Some(until - at) })));
    let mut sc = made.with("moves", &more);
    sc.duration = seconds;
    let net = |end: &str| made.stand.whole.design.nets.iter().find(|n| n.name.ends_with(end)).unwrap().name.clone();
    let run = made.play(&sc, Fidelity::Fast, &[&net("V12"), &net("DATA")]);
    let m = &run.motion;
    let track = &m.links[made.stand.moving.joints[0]];
    let wave = &run.report.nodes[0].waves[0].points;
    // A packet has come when its line has been quiet since; the first one is that of the acceleration.
    let falls: Vec<f64> =
        run.report.nodes[0].waves[1].points.windows(2).filter(|w| w[0].1 >= 1.5 && w[1].1 < 1.5 && w[1].0 > 0.02).map(|w| w[1].0).collect();
    let came = std::iter::once(0).chain((1..falls.len()).filter(|i| falls[*i] - falls[*i - 1] > 1e-3)).map(|i| falls[i] + WIRE);
    let goals: Vec<(f64, f64)> = came.skip(1).zip(&steps).map(|(at, s)| (at, f64::from(*s) * TURN / 4096.0)).collect();
    assert!(goals.len() + 3 >= steps.len(), "{} of {}", goals.len(), steps.len());
    let mut out = Run {
        limit,
        goals,
        pushes: pushes.to_vec(),
        around,
        angle: vec![],
        speed: vec![],
        torque: vec![],
        volts: vec![],
        amps: vec![],
        made,
    };
    for i in 0..(seconds / STEP).round() as usize - 1 {
        let (from, to) = (i as f64 * STEP, (i + 1) as f64 * STEP);
        out.angle.push(m.read_at(&track.angle, from));
        out.speed.push(m.read_at(&track.speed, from));
        out.torque.push(m.read_at(&track.torque, to));
        let v = wave[wave.partition_point(|p| p.0 <= from + STEP / 2.0).max(1) - 1].1;
        let set = volts.iter().rev().find(|s| s.0 <= from).map_or(0.0, |s| s.1);
        out.volts.push(v);
        out.amps.push((set - v) / 0.05);
    }
    out
}

/// What the servo does with the bodies of the machine alone: angle, N m of the gear, A, and whether it says that it is to be believed.
fn alone(run: &Run, servo: &Servo) -> Vec<[f64; 4]> {
    let mut bodies = run.made.stand.moving.bodies.clone();
    let link = run.made.stand.moving.joints[0];
    let m = bodies.links[link].joint.axis_mut().unwrap().motor.as_mut().unwrap();
    (m.rotor, m.friction, m.damping) = (inertia(&run.made), 0.0, 0.0);
    let main = format!(
        "#include \"nh_bodies.h\"\n#include \"nh_servo.h\"\n#include <stdio.h>\n#include <stdlib.h>\nextern const nh_machine machine;\nextern const nh_servo servo;
int main(void) {{
    nh_bodies *b = calloc(1, nh_bodies_size(&machine));
    static nh_servo_state s;
    static nh_lent lent[NH_LINKS];
    double goal, volts, around, push;
    int told;
    nh_bodies_start(&machine, b);
    if (scanf(\"%lf\", &around) != 1)
        return 1;
    while (scanf(\"%d %lf %lf %lf\", &told, &goal, &volts, &push) == 4) {{
        printf(\"%.17g \", b->link[{link}].angle);
        nh_bodies_twist(b, {link}, push);
        nh_bodies_lend(&machine, b, {STEP}, lent);
        nh_bodies_take(b, {STEP}, {link}, &lent[{link}], nh_servo_step(&servo, &s, told ? &goal : NULL, &lent[{link}], volts, around, {STEP}));
        nh_bodies_step(&machine, b, {STEP});
        printf(\"%.17g %.17g %d\\n\", b->link[{link}].passed, s.amps, nh_servo_believable(&servo, &s, around));
    }}
    return 0;
}}
"
    );
    let cc = Cc::shared(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("cache")).unwrap();
    let mut files: Vec<(&str, String)> = [ENGINE, MATH, SERVO].iter().flat_map(|f| f.iter()).map(|(n, t)| (*n, t.to_string())).collect();
    files.extend([("main.c", main), ("machine.c", bodies.table("machine")), ("servo.c", servo.table("servo"))]);
    let at = cc.directory(files).unwrap();
    let flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).collect();
    let units: Vec<_> =
        ["nh_bodies.c", "nh_servo.c", "nh_math.c", "main.c", "machine.c", "servo.c"].iter().map(|f| (at.join(f), flags.clone())).collect();
    let objects: Vec<PathBuf> = cc.objects(&units, Key::Path).unwrap_or_else(|d| panic!("{d:#?}")).into_iter().map(|b| b.path).collect();
    let exe = cc.link(&objects, &["-O2", "-fuse-ld=lld", "-lm"], "exe").unwrap_or_else(|d| panic!("{d:#?}"));
    let mut script = format!("{}\n", run.around);
    for (i, volts) in run.volts.iter().enumerate() {
        let t = i as f64 * STEP;
        let goal = run.goals.iter().find(|g| (t - STEP..t).contains(&g.0)).map(|g| g.1);
        let push: f64 = run.pushes.iter().filter(|p| (p.0 - 1e-9..p.1 - 1e-9).contains(&t)).map(|p| p.2).sum();
        script += &format!("{} {} {volts} {push}\n", u8::from(goal.is_some()), goal.unwrap_or(0.0));
    }
    let mut child = Command::new(&exe).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let out = std::thread::scope(|s| {
        s.spawn(move || stdin.write_all(script.as_bytes()).unwrap());
        child.wait_with_output().unwrap()
    });
    assert!(out.status.success());
    let line = |l: &str| -> [f64; 4] { l.split(' ').map(|x| x.parse().unwrap()).collect::<Vec<_>>().try_into().unwrap() };
    String::from_utf8(out.stdout).unwrap().lines().map(line).collect()
}

/// Degrees at the worst moment; torque of the gear and current of the supply over 10 ms, root of the mean square, as shares of what they were.
/// Only of the steps in which the servo says that it is to be believed.
fn apart(run: &Run, ours: &[[f64; 4]]) -> [f64; 3] {
    assert_eq!(ours.len(), run.angle.len());
    let good = |i: usize| ours[i][3] != 0.0;
    let degrees = (0..ours.len()).filter(|i| good(*i)).map(|i| (ours[i][0] - run.angle[i]).abs().to_degrees()).fold(0.0, f64::max);
    let share = |which: usize, theirs: &[f64]| {
        let (mut off, mut of) = (0.0, 0.0);
        for from in (0..ours.len() - 20).step_by(20).filter(|from| (*from..from + 20).all(good)) {
            let (a, b) = (from..from + 20).fold((0.0, 0.0), |(a, b), i| (a + ours[i][which], b + theirs[i]));
            (off, of) = (off + (a - b) * (a - b), of + b * b);
        }
        (off / of).sqrt()
    };
    [degrees, share(1, &run.torque), share(2, &run.amps)]
}

/// Nothing is fitted here, so every run is one that it has not seen. `NIHILO_KEEP=1` writes the numbers down anew.
#[test]
fn a_servo_in_a_few_numbers() {
    let wave = |t: f64| 0.6 * (1.8 * t).sin();
    let both = |t: f64| 0.4 * (2.6 * t).sin() + 0.1 * (9.0 * t).sin();
    let steps = |t: f64| [0.0, 0.05, 0.6, -0.4][[0.1, 0.4, 1.2].iter().filter(|x| t >= **x).count()];
    let on = [(0.0, 12.0)];
    let runs: Vec<(&str, Run)> = std::thread::scope(|s| {
        let all = [
            ("wave", s.spawn(|| played("wave", 1.5, 330.0, 25.0, &[(0.0, 12.6)], &[], wave))),
            ("steps", s.spawn(|| played("steps", 2.0, 330.0, 40.0, &on, &[], steps))),
            ("pushed", s.spawn(|| played("pushed", 1.6, 330.0, 25.0, &[(0.0, 11.0)], &[(0.4, 0.7, 0.8), (1.0, 1.2, -1.2)], both))),
            ("strong", s.spawn(|| played("strong", 1.6, 1000.0, 45.0, &on, &[(0.5, 0.9, -1.2)], steps))),
            ("blocked", s.spawn(|| played("blocked", 3.6, 1000.0, 25.0, &on, &[(0.5, 3.6, -3.5)], |t| if t < 0.4 { 0.0 } else { 1.0 }))),
            ("falls", s.spawn(|| played("falls", 1.5, 330.0, 25.0, &[(0.0, 12.0), (0.7, 2.0), (0.9, 12.0)], &[], wave))),
        ];
        all.into_iter().map(|(n, r)| (n, r.join().unwrap())).collect()
    });
    // A step of its encoder is 0.09 degrees. With all of its supply it turns three times as fast, and there the two steps of the wave that tells its
    // volts to this one show.
    let near = |name: &str| if name == "strong" { [1.0, 0.03, 0.12] } else { [0.12, 0.015, 0.07] };
    let mut far = BTreeMap::new();
    for (name, run) in &runs {
        let servo = known(&run.made, run.limit);
        let ours = alone(run, &servo);
        let off = apart(run, &ours);
        println!("{name}: {off:?}");
        assert!(off.iter().zip(near(name)).all(|(a, b)| *a < b), "{name}: {off:?}");
        far.insert(name.to_string(), off);

        // It says itself when it is not to be believed: before the first goal, and since its supply was gone.
        let trusted =
            |from: f64, to: f64, yes: bool| ours[(from / STEP) as usize..(to / STEP) as usize].iter().all(|o| (o[3] != 0.0) == yes);
        assert!(trusted(0.0, 0.03, false), "{name}");
        match *name {
            "blocked" => {
                // Its protection takes most of the current away after 2 s, in both at the same time, and the next goal brings it back.
                let tired = |amps: &mut dyn Iterator<Item = f64>| {
                    amps.enumerate().skip((1.0 / STEP) as usize).find(|(_, a)| *a < 0.5).unwrap().0 as f64 * STEP
                };
                let both = [tired(&mut run.amps.iter().copied()), tired(&mut ours.iter().map(|o| o[2]))];
                assert!(both[0] > 2.4 && (both[0] - both[1]).abs() < 0.011, "{both:?}");
            }
            "falls" => assert!(trusted(0.71, 1.4, false)),
            _ => assert!(trusted(0.06, 1.4, true), "{name}"),
        }
    }

    // One that is wrong is seen in the same runs.
    let run = &runs[2].1;
    let servo = known(&run.made, run.limit);
    for (what, wrong) in [
        ("its gears rub the same whatever is on them", Servo { by_load: 0.0, still_by_load: 0.0, ..servo }),
        ("weaker", Servo { kt: 0.9 * servo.kt, ..servo }),
        ("softer", Servo { gain: 0.8 * servo.gain, ..servo }),
        ("more of the supply", Servo { most: 0.4, ..servo }),
    ] {
        let off = apart(run, &alone(run, &wrong));
        println!("{what}: {off:?}");
        assert!(off.iter().zip(near("pushed")).any(|(a, b)| *a > b), "{what}: {off:?}");
    }

    // As the hub of `examples/arm6` orders it, with a third of its supply.
    let good: Vec<&Run> = runs.iter().filter(|r| ["wave", "steps", "pushed"].contains(&r.0)).map(|r| &r.1).collect();
    let after = (0.05 / STEP) as usize;
    let most = |f: fn(&Run) -> &Vec<f64>| good.iter().flat_map(|r| &f(r)[after..]).fold(0.0, |m: f64, x| m.max(x.abs()));
    let volts = good.iter().flat_map(|r| &r.volts[after..]).fold([f64::INFINITY, 0.0], |[a, b], v| [v.min(a), v.max(b)]);
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/arm6/hub/servo.json");
    let old: Kept = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let kept = Kept {
        about: "The bus servo STS3215-C018 as the hub of examples/arm6 orders it, for watching: the values of registry/servo/sts3215 and of the registers that the hub writes, held against full runs by crates/nihilo-native/tests/servo_watched.rs. They never say that something passes.".into(),
        rotor: inertia(&runs[0].1.made),
        numbers: known(&runs[0].1.made, 330.0),
        tried: Tried { volts, speed: most(|r| &r.speed), torque: most(|r| &r.torque), around: [25.0, 40.0] },
        apart: far.into_iter().filter(|(n, _)| ["wave", "steps", "pushed"].contains(&n.as_str())).collect(),
        alone: old.alone.clone(),
    };
    if std::env::var_os("NIHILO_KEEP").is_some() {
        std::fs::write(&file, serde_json::to_string_pretty(&kept).unwrap() + "\n").unwrap();
    }
    let old: Kept = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!((kept.numbers, kept.rotor), (old.numbers, old.rotor), "NIHILO_KEEP=1 writes {} anew", file.display());
    for (name, now) in &kept.apart {
        let then = &old.apart[name];
        assert!(now.iter().zip(then).all(|(a, b)| *a <= 1.1 * b + 0.01), "{name} is {now:?} apart, and {} says {then:?}", file.display());
    }
}
