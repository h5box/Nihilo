//! `examples/joint24` in a few numbers: what is left of its board, motor and firmware when somebody only watches how a machine moves.

mod machines;

use machines::{Made, made, written};
use nihilo_ir::machine::MachineAction;
use nihilo_ir::{Action, Fidelity};
use nihilo_motion::watched::{Order, Run, Tried, WATCHED, Watched};
use nihilo_motion::{ENGINE, Motor};
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// One joint with a lever, on a bench. The gear is that of `examples/arm6`.
const MACHINE: &str = "use joint24, line
machine Lever {
    link stand { box 80mm x 80mm x 60mm; mass 2kg }
    link arm { box 20mm x 20mm x 400mm; mass 1kg }
    joint pivot from stand to arm {
        hinge y
        at 0mm 0mm 60mm
        range -170deg..170deg
        drive j/m.SHAFT ratio -15 efficiency 78%
        safe damp
    }
    j: Joint24(REVERSED: 1) { on stand at 0mm 0mm 20mm; mass 40g; without chain button brake bare welded held; set end.number 15; set source.volts 24V; set plug.closed 1; set minus.closed 1 }
    line: Line { on stand at 60mm 0mm 5mm; set supply.volts 3.3V }
    cable c from line/plug to j/out { length 200mm; gauge 26; wire P3 to P3; wire P4 to P4 }
}
scenario moves for 100ms {
    pose pivot 0deg
}
";

/// The line of the emergency stop, closed. On the bench of `examples/joint24` it goes through what stands for the load there.
const LINE: &str = "use connector/jst-gh, world/bench-supply, passive
device Line {
    net FEED
    net STOP
    net GND ground
    plug: Gh4
    FEED -- r: Res(680) -- STOP
    plug.P3 -- STOP
    plug.P4 -- GND
    harness {
        supply: BenchSupply
        supply.P -- FEED
        supply.N -- GND
    }
}
";

/// The first order, and one every 2 ms, as the hub of `examples/arm6` sends them.
const BEGINS: f64 = 0.110;
const EVERY: f64 = 0.002;
/// s of a step of the bodies.
const STEP: f64 = 5e-4;
/// kg m2 of the rotor, as its package says.
const ROTOR: f64 = 0.000056;

fn frame(id: u32, bytes: &[u8]) -> Vec<u8> {
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("{id:x}##1{hex}\n").into_bytes()
}

/// `joint_can_put_command`.
fn told(o: &Order, counter: usize) -> Vec<u8> {
    let mut b = vec![(1 | (counter & 15) << 4) as u8, 1];
    b.extend(((o.position * 1e6).round() as i32).to_le_bytes());
    b.extend([o.speed, o.torque].iter().flat_map(|x| ((x * 100.0).round() as i16).to_le_bytes()));
    b.extend([o.limit * 100.0, o.kp * 10.0, o.kd * 100.0].iter().flat_map(|x| (x.round() as u16).to_le_bytes()));
    frame(0x101, &b)
}

fn lever(name: &str, machine: &str) -> Made {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/joint24");
    let table = format!("[machine]\nname = \"lever\"\n[machine.devices]\njoint24 = {:?}\nline = \"line\"\n", root.canonicalize().unwrap());
    made(&written(
        name,
        &[
            ("nihilo.toml", &table),
            ("hw/main.nhl", machine),
            ("line/nihilo.toml", "[device]\nname = \"line\"\n"),
            ("line/hw/main.nhl", LINE),
        ],
    ))
}

/// N m from outside, from when to when.
type Push = (f64, f64, f64);

/// `more`: what else happens, from the first order on. Whoever changes the supply says so there, and then `amps` are none.
fn played(
    made: &Made,
    from: f64,
    seconds: f64,
    volts: f64,
    order: impl Fn(f64) -> Option<Order>,
    pushes: &[Push],
    also: &[(f64, MachineAction)],
) -> Run {
    let d = &made.machine.designs[0];
    let part = |path: &str| d.part_by_path(path).unwrap();
    let unit = |part, action: fn(nihilo_ir::PartId, Vec<u8>) -> Action, bytes| MachineAction::Unit { unit: 0, action: action(part, bytes) };
    let send = |at: f64, bytes: Vec<u8>| (at, unit(part("hub"), |part, bytes| Action::Send { part, bytes }, bytes));
    // The calibration of `examples/joint24`, scenario `stall`, for a gear that turns the joint the other way.
    let write = |index: u8, bits: u32| {
        let mut b = vec![2, 1, index, 0];
        b.extend(bits.to_le_bytes());
        frame(0x201, &b)
    };
    let mut more = vec![(
        0.0,
        MachineAction::Unit { unit: 0, action: Action::Set { part: part("source"), stimulus: "volts".into(), value: volts, over: 0.0 } },
    )];
    for (i, bits) in [0x3e03126f, 0x37efea08, 7, 0xbf800000, 0, 0x34d9f837].into_iter().enumerate() {
        more.push(send(0.090 + 0.001 * i as f64, write(64 + i as u8, bits)));
    }
    more.push(send(0.097, frame(0x201, &[4, 1, 6, 0, 0, 0, 0, 0])));
    let mut reference = vec![4, 1, 3, 0];
    reference.extend((from as f32).to_le_bytes());
    more.push(send(0.099, frame(0x201, &reference)));
    let count = ((seconds - BEGINS) / EVERY).round() as usize;
    let orders: Vec<Option<Order>> = (0..count).map(|i| order(i as f64 * EVERY)).collect();
    more.extend(orders.iter().enumerate().filter_map(|(i, o)| Some(send(BEGINS + EVERY * i as f64, told(o.as_ref()?, i)))));
    more.extend(also.iter().map(|(at, a)| (BEGINS + at, a.clone())));
    more.extend(
        pushes.iter().map(|(at, until, torque)| (BEGINS + at, MachineAction::Load { joint: 0, torque: *torque, hold: Some(until - at) })),
    );
    let mut sc = made.with("moves", &more);
    sc.duration = seconds;
    sc.pose.insert(0, from);
    let net = &made.stand.whole.design.nets;
    let supply = net
        .iter()
        .find(|n| n.name.ends_with("source.P"))
        .unwrap_or_else(|| panic!("{:?}", net.iter().map(|n| &n.name).collect::<Vec<_>>()));
    let run = made.play(&sc, Fidelity::Fast, &[&supply.name]);
    let m = &run.motion;
    let track = &m.links[made.stand.moving.joints[0]];
    let wave = &run.report.nodes[0].waves[0].points;
    let mut out = Run { every: STEP, around: sc.ambient_c, ..Run::default() };
    if let Some(MachineAction::Ambient { celsius, .. }) = also.iter().map(|a| &a.1).find(|a| matches!(a, MachineAction::Ambient { .. })) {
        out.around = *celsius;
    }
    let every = (EVERY / STEP).round() as usize;
    for i in 0..count * every - 1 {
        let (from, to) = (BEGINS + i as f64 * STEP, BEGINS + (i + 1) as f64 * STEP);
        out.orders.push(if i % every == 0 { orders[i / every] } else { None });
        out.angle.push(m.read_at(&track.angle, from));
        out.speed.push(m.read_at(&track.speed, from));
        out.torque.push(m.read_at(&track.torque, to));
        // The mean of a curve of straight lines.
        let inside = wave.partition_point(|p| p.0 < from)..wave.partition_point(|p| p.0 < to);
        let (mut sum, mut last) = (0.0, (from, wave[inside.start.max(1) - 1].1));
        for p in &wave[inside] {
            sum += (p.0 - last.0) * last.1;
            last = (p.0, p.1);
        }
        out.volts.push((sum + (to - last.0) * last.1) / STEP);
    }
    if !also.iter().any(|a| matches!(a.1, MachineAction::Unit { .. })) {
        out.amps = out.volts.iter().map(|v| (volts - v) / 0.05).collect();
    }
    out
}

/// What stands in the source: `CONFIG` in fw/main.c, `registry/motor/brushless`, `registry/firmware/foc` for the torque of the greatest current
/// and for the fault of silence. The rest is where the search begins.
fn known() -> Watched {
    Watched {
        delay: 3e-4,
        parts: 0.015,
        wakes: 0.03,
        shorted: 1.0,
        most: 8.0,
        able: 20.0 * 0.0273 * 15.0,
        warm: 65.0,
        hot: 80.0,
        fast: 3.4,
        low: 15.0,
        drops: 0.01,
        patience: 0.1,
        damping: 2.0,
        rest: 0.4,
        idle: 2.0,
        ohms: 1.5 * 0.047 / (0.0273f64 * 15.0).powi(2),
        housing: 4.55,
        holds: 164.59,
        winding: 0.5,
        follows: 20.0,
        dry: 0.01289 * 15.0,
        viscous: 0.00002338 * 225.0,
    }
}

/// What the joint does by itself with the bodies of the machine, from the first order to the end: angle, N m of the gear, A.
fn alone(made: &Made, joint: &Watched, run: &Run, pushes: &[Push]) -> Vec<[f64; 3]> {
    let mut bodies = made.stand.moving.bodies.clone();
    let link = made.stand.moving.joints[0];
    let axis = bodies.links[link].joint.axis_mut().unwrap();
    let m = axis.motor.as_mut().unwrap();
    (m.rotor, m.friction, m.damping) = (ROTOR, joint.dry, joint.viscous);
    let main = format!(
        "#include \"nh_bodies.h\"\n#include \"nh_watched.h\"\n#include <stdio.h>\n#include <stdlib.h>\nextern const nh_machine machine;\nextern const nh_watched joint;
int main(void) {{
    nh_bodies *b = calloc(1, nh_bodies_size(&machine));
    static nh_watched_state s;
    nh_order o;
    double angle, speed, volts, around, push;
    const double ratio = machine.link[{link}].ratio;
    int told;
    nh_bodies_start(&machine, b);
    if (scanf(\"%lf %lf %lf\", &angle, &speed, &around) != 3)
        return 1;
    nh_bodies_place(&machine, b, {link}, angle, speed);
    while (scanf(\"%d %lf %lf %lf %lf %lf %lf %lf %lf\", &told, &o.position, &o.speed, &o.torque, &o.limit, &o.kp, &o.kd, &volts, &push) == 9) {{
        const nh_link_state *l = &b->link[{link}];
        printf(\"%.17g \", l->angle);
        // Its encoder sits at the shaft of the motor, before the play of the gear.
        nh_bodies_shaft(&machine, b, {link}, &angle, &speed);
        nh_bodies_motor(b, {link}, nh_watched_step(&joint, &s, told ? &o : NULL, angle / ratio, speed / ratio, volts, around, {STEP}) / ratio);
        nh_bodies_twist(b, {link}, push);
        nh_bodies_step(&machine, b, {STEP});
        printf(\"%.17g %.17g\\n\", l->passed, s.amps);
    }}
    return 0;
}}
"
    );
    let cc = Cc::shared(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("cache")).unwrap();
    let mut files: Vec<(&str, String)> = ENGINE.iter().chain(WATCHED).map(|(n, t)| (*n, t.to_string())).collect();
    files.push(("nh_math.h", include_str!("../rt/nh_math.h").into()));
    files.push(("nh_math.c", include_str!("../rt/nh_math.c").into()));
    files.extend([("main.c", main), ("machine.c", bodies.table("machine")), ("joint.c", joint.table("joint"))]);
    let at = cc.directory(files).unwrap();
    let flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).collect();
    let units: Vec<_> = ["nh_bodies.c", "nh_watched.c", "nh_math.c", "main.c", "machine.c", "joint.c"]
        .iter()
        .map(|f| (at.join(f), flags.clone()))
        .collect();
    let objects: Vec<PathBuf> = cc.objects(&units, Key::Path).unwrap_or_else(|d| panic!("{d:#?}")).into_iter().map(|b| b.path).collect();
    let exe = cc.link(&objects, &["-O2", "-fuse-ld=lld", "-lm"], "exe").unwrap_or_else(|d| panic!("{d:#?}"));
    let mut script = format!("{} {} {}\n", run.angle[0], run.speed[0], run.around);
    for (i, order) in run.orders.iter().enumerate() {
        let o = order.unwrap_or_default();
        let t = i as f64 * STEP;
        let push: f64 = pushes.iter().filter(|p| (p.0 - 1e-9..p.1 - 1e-9).contains(&t)).map(|p| p.2).sum();
        script += &format!(
            "{} {} {} {} {} {} {} {} {push}\n",
            u8::from(order.is_some()),
            o.position,
            o.speed,
            o.torque,
            o.limit,
            o.kp,
            o.kd,
            run.volts[i]
        );
    }
    let mut child = Command::new(&exe).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let out = std::thread::scope(|s| {
        s.spawn(move || stdin.write_all(script.as_bytes()).unwrap());
        child.wait_with_output().unwrap()
    });
    assert!(out.status.success());
    let line = |l: &str| -> [f64; 3] { l.split(' ').map(|x| x.parse().unwrap()).collect::<Vec<_>>().try_into().unwrap() };
    String::from_utf8(out.stdout).unwrap().lines().map(line).collect()
}

/// Degrees at the worst moment; torque of the gear and current of the supply over 10 ms, root of the mean square, beside the same of the run.
fn apart(run: &Run, ours: &[[f64; 3]]) -> (f64, [f64; 2], [f64; 2]) {
    assert_eq!(ours.len(), run.angle.len());
    let degrees = ours.iter().zip(&run.angle).map(|(o, t)| (o[0] - t).abs().to_degrees()).fold(0.0, f64::max);
    let means = |ours: Vec<f64>, theirs: &[f64]| {
        let n = 20;
        let mean = |x: &[f64]| x.iter().sum::<f64>() / n as f64;
        let pairs: Vec<(f64, f64)> = ours.chunks_exact(n).zip(theirs.chunks_exact(n)).map(|(a, b)| (mean(a), mean(b))).collect();
        let root = |f: &dyn Fn(&(f64, f64)) -> f64| (pairs.iter().map(|p| f(p).powi(2)).sum::<f64>() / pairs.len().max(1) as f64).sqrt();
        [root(&|p| p.0 - p.1), root(&|p| p.1)]
    };
    (degrees, means(ours.iter().map(|o| o[1]).collect(), &run.torque), means(ours.iter().map(|o| o[2]).collect(), &run.amps))
}

/// What happens in a run beside the orders: N m from outside, and what else.
type Beside = (Vec<Push>, Vec<(f64, MachineAction)>);

fn run(made: &Made, name: &str) -> (Run, Beside) {
    let near = |position| Some(Order { position, speed: 0.0, torque: 0.0, limit: 8.0, kp: 60.0, kd: 1.5 });
    // Moves with a speed of its own, stiffer.
    let along = |t: f64| {
        let position = -0.5 + 0.5 * (4.0 * t).sin() + 0.1 * (17.0 * t).sin();
        Some(Order { position, speed: 2.0 * (4.0 * t).cos() + 1.7 * (17.0 * t).cos(), torque: 0.0, limit: 6.0, kp: 120.0, kd: 4.0 })
    };
    let source = made.machine.designs[0].part_by_path("source").unwrap();
    let falls = MachineAction::Unit { unit: 0, action: Action::Set { part: source, stimulus: "volts".into(), value: 8.0, over: 0.8 } };
    let warm = MachineAction::Ambient { celsius: 72.0, over: 0.0 };
    let (from, seconds, volts, beside): (f64, f64, f64, Beside) = match name {
        "steps" => (0.0, 1.3, 24.0, Default::default()),
        "sweep" => (0.3, 1.3, 24.0, Default::default()),
        "falls" => (0.3, 1.5, 24.0, (vec![], vec![(0.3, falls)])),
        "silent" => (0.3, 1.2, 24.0, Default::default()),
        "other" | "play" => (-0.5, 1.6, 21.0, (vec![(0.5, 0.7, 3.0), (1.0, 1.05, -5.0)], vec![])),
        "warm" => (0.3, 1.3, 24.0, (vec![], vec![(0.0, warm)])),
        _ => unreachable!(),
    };
    let order = |t: f64| match name {
        "steps" => near([0.0, 0.03, 0.6, -0.4][[0.1, 0.3, 0.7].iter().filter(|x| t >= **x).count()]),
        "sweep" => near(0.3 + 0.15 * (t * (4.0 + 25.0 * t)).sin()),
        "falls" => near(0.3 + 0.15 * (t * 20.0).sin()),
        "silent" if t < 0.4 => near(0.3 + 0.2 * (t * 10.0).sin()),
        "silent" => None,
        "warm" => near(0.3 + 0.4 * (t * 20.0).sin()),
        _ => along(t),
    };
    (played(made, from, seconds, volts, order, &beside.0, &beside.1), beside)
}

/// The numbers of `examples/joint24` as they are kept, with where they come from.
#[derive(Debug, Serialize, Deserialize)]
struct Kept {
    /// For a person.
    about: String,
    /// kg m2 at the shaft, as its package says.
    rotor: f64,
    /// Turns of the shaft for one of the joint: the rest is as seen behind it.
    ratio: f64,
    numbers: Watched,
    tried: Tried,
    /// Of the runs of which the fit knew nothing. Degrees at the worst moment; torque and current as shares of what they were, root of the mean square.
    apart: BTreeMap<String, [f64; 3]>,
    /// How `nihilo sim` plays the full joint for a machine that is too large; nothing here makes it.
    alone: serde_json::Value,
    /// The device that stands for it where somebody else is played; its part has these numbers once more, and `nihilo sim` refuses others.
    stand_in: serde_json::Value,
}

/// `nihilo sim` puts examples/joint24/numbers in the place of a joint in a large machine, and refuses it after minutes if it says other numbers.
#[test]
fn the_device_of_numbers_says_the_same() {
    let joint = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/joint24");
    let read = |file: &str| std::fs::read_to_string(joint.join(file)).unwrap();
    let (watched, device): (serde_json::Value, String) =
        (serde_json::from_str(&read("watched.json")).unwrap(), read("numbers/hw/main.nhl"));
    let said = device.split_once("WatchedJoint(").unwrap().1.split_once(')').unwrap().0;
    let said: BTreeMap<&str, f64> =
        said.split(',').map(|n| n.split_once(':').unwrap()).map(|(n, x)| (n.trim(), x.trim().parse().unwrap())).collect();
    for (name, x) in watched["numbers"].as_object().unwrap() {
        // How fast it may go each unit says for itself, `SPEED_MAX`.
        assert!(
            name == "fast" || said.get(name.as_str()) == x.as_f64().as_ref(),
            "{name} is {x} in watched.json, and {:?} in the device",
            said.get(name.as_str())
        );
    }
}

/// Four runs tell the numbers. In the next ones, with another supply, stiffness and hands that push, and with play in its gear, the joint moves by itself.
/// `NIHILO_KEEP=1` writes them down anew.
#[test]
fn a_joint_in_a_few_numbers() {
    let (made, loose) =
        (lever("lever", MACHINE), lever("loose", &MACHINE.replace("efficiency 78%", "efficiency 78% stiffness 500Nm/rad backlash 0.5deg")));
    let names = ["steps", "sweep", "falls", "silent", "other", "warm", "play"];
    let runs: Vec<(Run, Beside)> = std::thread::scope(|s| {
        let all: Vec<_> =
            names.iter().map(|n| (n, if *n == "play" { &loose } else { &made })).map(|(n, m)| s.spawn(move || run(m, n))).collect();
        all.into_iter().map(|r| r.join().unwrap()).collect()
    });
    let motor = made.stand.moving.bodies.links[made.stand.moving.joints[0]].joint.axis().unwrap().motor.clone().unwrap();
    let motor = Motor { rotor: ROTOR, ..motor };
    let known_to_it: Vec<Run> = runs[..4].iter().map(|r| r.0.clone()).collect();
    let (joint, said) = known().fitted(&motor, &known_to_it);
    let joint = joint.unwrap();
    assert!(said.0.is_empty(), "{said:?}");
    println!("{joint:?}");
    // The package of the motor says how hard it turns without a load.
    assert!((joint.dry / (0.01289 * 15.0) - 1.0).abs() < 0.1, "{}", joint.dry);

    let mut far = BTreeMap::new();
    for (name, (run, beside)) in names.iter().zip(&runs) {
        let on = if *name == "play" { &loose } else { &made };
        let (degrees, torque, amps) = apart(run, &alone(on, &joint, run, &beside.0));
        let share = |[off, of]: [f64; 2]| if of > 0.0 { off / of } else { 0.0 };
        println!("{name}: {degrees:.2} degrees; torque {:.3} of {:.2} N m, {:.3} of {:.2} A", torque[0], torque[1], amps[0], amps[1]);
        far.insert(name.to_string(), [degrees, share(torque), share(amps)]);
    }
    for name in ["other", "play"] {
        let [degrees, torque, _] = far[name];
        assert!(degrees < 1.0 && torque < 0.1, "{name}: {degrees} {torque}");
    }
    // Its thermometers get to 72 C some 30 ms after the start, and until then it pushes as if it were cold.
    assert!(far["warm"][0] < 3.0, "{:?}", far["warm"]);

    // One that is wrong is seen in the same runs.
    let (other, beside) = &runs[4];
    for (what, wrong) in [
        ("slower", Watched { fast: 0.9 * joint.fast, ..joint }),
        ("weaker", Watched { able: 0.5 * joint.able, ..joint }),
        ("later", Watched { delay: 2.9e-3, wakes: 0.045, ..joint }),
    ] {
        let (degrees, torque, _) = apart(other, &alone(&made, &wrong, other, &beside.0));
        println!("{what}: {degrees:.2} degrees, {torque:?}");
        assert!(degrees > 1.0 || torque[0] > 0.1 * torque[1], "{what}");
    }

    let about = "examples/joint24 for watching: crates/nihilo-native/tests/joint_watched.rs makes these numbers out of full runs. They never say that something passes.";
    // The supply that falls counts until the board gives up.
    let mut falls = runs[2].0.clone();
    let until = falls.volts.iter().position(|v| *v < 1.01 * joint.low).unwrap();
    for values in [&mut falls.angle, &mut falls.speed, &mut falls.torque, &mut falls.volts] {
        values.truncate(until);
    }
    falls.orders.truncate(until);
    let (degrees, torque, _) = apart(&falls, &alone(&made, &joint, &falls, &[]));
    println!("until it gives up: {degrees:.2} degrees, {torque:?}");
    assert!(degrees < 1.0 && torque[0] < 0.1 * torque[1]);
    // Only what is as near as that: not the warm air, nor what the brake does.
    let good: Vec<Run> = [0, 1, 3, 4, 6].into_iter().map(|i| runs[i].0.clone()).chain([falls]).collect();
    let tried = Tried::of(&good);
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/joint24/watched.json");
    let old: Kept = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let kept = Kept {
        about: about.into(),
        rotor: ROTOR,
        ratio: 15.0,
        numbers: joint,
        tried,
        apart: far.into_iter().filter(|(n, _)| ["other", "play", "warm"].contains(&n.as_str())).collect(),
        alone: old.alone.clone(),
        stand_in: old.stand_in.clone(),
    };
    if std::env::var_os("NIHILO_KEEP").is_some() {
        std::fs::write(&file, serde_json::to_string_pretty(&kept).unwrap() + "\n").unwrap();
    }
    // Who changes a digit of the simulation does not have to write it anew, who changes the joint does.
    let [now, then] = [&kept.numbers, &old.numbers].map(|n| serde_json::to_value(n).unwrap());
    for (name, x) in now.as_object().unwrap() {
        let (x, was) = (x.as_f64().unwrap(), then[name].as_f64().unwrap());
        assert!((x - was).abs() <= 0.05 * was.abs() + 1e-4, "{name} is {x}, and {} says {was}", file.display());
    }
    for (name, now) in &kept.apart {
        let then = &old.apart[name];
        assert!(now.iter().zip(then).all(|(a, b)| *a <= 1.1 * b + 0.005), "{name} is {now:?} apart, and {} says {then:?}", file.display());
    }
}
