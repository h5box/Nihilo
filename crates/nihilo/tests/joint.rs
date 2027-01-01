//! The brushless joint with its motor, its firmware on the simulated chip: `examples/joint24`.

mod cli;

use cli::{Dir, nihilo};
use std::path::Path;

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(Result::unwrap).filter(|e| e.file_name() != "build") {
        let to = to.join(e.file_name());
        match e.file_type().unwrap().is_dir() {
            true => copy(&e.path(), &to),
            false => drop(std::fs::copy(e.path(), to).unwrap()),
        }
    }
}

/// Torque at stall within 5 % of kt times current, and what happens when the hub, the magnet, a wire of the
/// motor, the supply or the cooling is gone. `ten-amps` is left to `fab`: two seconds of the device take minutes.
#[test]
fn keeps_what_it_promises() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/joint24");
    let source = std::fs::read_to_string(project.join("hw/main.nhl")).unwrap();
    let names = source.lines().filter_map(|l| l.strip_prefix("scenario ")?.split(' ').next());
    let names: Vec<&str> = names.filter(|n| *n != "ten-amps").collect();
    assert!(names.len() > 10, "{names:?}");
    let dir = Dir::new("joint24");
    copy(&project, &dir.0);
    let v = nihilo(&dir.0, &[&["sim"], &names[..]].concat());
    assert_eq!(v["ok"], true, "{v:#}");
}

/// Duties that the firmware writes too late count one period later, and the current overshoots; `hal_motor.h` tells it with the
/// next period. Here the firmware stands still when it hears that while the bridge is on, and keeps no promise then.
#[test]
fn its_duties_are_in_time() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/joint24");
    let dir = Dir::new("joint24-late");
    copy(&project, &dir.0);
    let main = dir.0.join("fw/main.c");
    let text = std::fs::read_to_string(&main).unwrap();
    let first = "    (void)context;\n";
    assert_eq!(text.matches(first).count(), 1);
    std::fs::write(&main, text.replace(first, "    (void)context;\n    while (now->late && on) {\n    }\n")).unwrap();
    let v = nihilo(&dir.0, &["sim", "strong"]);
    assert_eq!(v["ok"], true, "{v:#}");
}

/// A splash of solder may join either end of the lower coil with ground. Whoever then opens the stop of a joint that turns still gets its whole
/// brake: the upper transistor takes the supply away from the coils.
#[test]
fn a_splash_of_solder_does_not_hold_the_brake_off() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/joint24");
    let dir = Dir::new("joint24-splash");
    copy(&project, &dir.0);
    let main = dir.0.join("hw/main.nhl");
    let mut text = std::fs::read_to_string(&main).unwrap();
    let story = text.split("\nscenario stop-brakes ").nth(1).and_then(|s| s.split("\n}\n").next()).unwrap().to_string();
    let brakes = "    expect volts TORQUE -3.4V..-2.8V from 250ms";
    let kept: Vec<&str> = story.lines().filter(|l| !l.trim_start().starts_with("expect")).collect();
    assert!(story.contains(brakes) && story.contains("at 230ms set brake.stops 1"));
    for (net, name) in [("COIL_END", "low"), ("COIL_MIDDLE", "mid")] {
        let harness = "        brake: Brake\n";
        assert_eq!(text.matches(harness).count(), 1);
        text = text.replace(harness, &format!("{harness}        {name}: Short\n        {name}.A -- {net}\n        {name}.B -- GND\n"));
        text += &format!("\nscenario splash-{name} {}\n    at 220ms set {name}.closed 1\n{brakes}\n}}\n", kept.join("\n"));
    }
    std::fs::write(&main, text).unwrap();
    let v = nihilo(&dir.0, &["sim", "splash-low", "splash-mid"]);
    // With its middle at ground the upper coil gets all of the supply, and is told of until the stop comes.
    let brakes = |run: usize| v["result"]["runs"][run]["checks"][0]["passed"] == true;
    assert!(brakes(0) && brakes(1), "{v:#}");
}

/// The minus of the plug breaks while the motor pushes, and pin 4 of the bus is the only way home. The bridge lets go at once, the hub is told of
/// the stop (fault 10), and who asks the joint to move gets the same answer.
#[test]
fn without_the_minus_of_its_plug_it_goes_off() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/joint24");
    let dir = Dir::new("joint24-minus");
    copy(&project, &dir.0);
    let main = dir.0.join("hw/main.nhl");
    let mut text = std::fs::read_to_string(&main).unwrap();
    let story = text.split("\nscenario silence for 360ms ").nth(1).and_then(|s| s.split("\n}\n").next()).unwrap().to_string();
    let kept: Vec<&str> = story.lines().filter(|l| !l.trim_start().starts_with("expect")).collect();
    let more = r#"    at 230ms set minus.closed 0
    at 240ms send hub "101##12101000000000000c8002c0100000000\n"
    at 300ms send hub "101##13101000000000000c8002c0100000000\n"
    expect volts TORQUE 1.137V..1.271V from 210ms to 230ms
    expect hub "181##1130A" from 230ms to 240ms
    expect hub "181##1330A" from 300ms
    expect volts drv.ENABLE -0.1V..0.8V from 235ms
    expect volts TORQUE -0.05V..0.05V from 240ms"#;
    text += &format!("\nscenario minus-breaks for 360ms {}\n{more}\n}}\n", kept.join("\n"));
    std::fs::write(&main, text).unwrap();
    let v = nihilo(&dir.0, &["sim", "minus-breaks"]);
    assert_eq!(v["ok"], true, "{v:#}");
}

/// How far the two joints of `examples/joint24/pair` are apart at most in a scenario, in rad, and how fast the left one gets, in rad/s.
fn apart(dir: &str, scenario: &str) -> (f64, f64) {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/joint24");
    let dir = Dir::new(dir);
    copy(&project, &dir.0);
    let pair = dir.0.join("pair");
    let v = nihilo(&pair, &["sim", scenario]);
    assert_eq!(v["ok"], true, "{v:#}");
    let table = std::fs::read_to_string(pair.join("build/sim").join(scenario).join("motion.csv")).unwrap();
    let mut lines = table.lines();
    let names: Vec<&str> = lines.next().unwrap().split(',').collect();
    let column = |name: &str| names.iter().position(|n| *n == name).unwrap_or_else(|| panic!("{names:?}"));
    let (left, right, speed) = (column("left.angle"), column("right.angle"), column("left.speed"));
    let rows: Vec<Vec<f64>> = lines.map(|l| l.split(',').map(|x| x.parse().unwrap()).collect()).collect();
    let most = |f: &dyn Fn(&Vec<f64>) -> f64| rows.iter().map(|r| f(r).abs()).fold(0.0, f64::max);
    let (apart, fastest) = (most(&|r| r[left] - r[right]), most(&|r| r[speed]));
    println!("{scenario}: {:.3} mrad apart at most, {fastest:.2} rad/s", apart * 1e3);
    (apart, fastest)
}

/// Two boards with their motors on a bus each, sent somewhere with one beat. One that obeyed a beat later than the other would be 3 mrad behind it:
/// 1.6 rad/s for 2 ms. A tenth of that is asked for.
#[test]
fn joints_on_two_buses_go_as_one() {
    let (apart, fastest) = apart("joint24-pair", "together");
    assert!(fastest > 1.4 && apart < 0.1 * fastest * 2e-3, "{apart} rad, {fastest} rad/s");
}

/// One of them carries 3 Nm more. Its gear passes on 78 % of a torque, and it is held by a spring of 120 Nm/rad: that has to give what nobody has
/// told the hub, all of it or only what the gear keeps.
#[test]
fn a_joint_that_carries_more_lags_by_what_its_spring_gives() {
    let (load, passes, spring) = (3.0, 0.78, 120.0);
    for (scenario, told) in [("unlike", 0.0), ("unlike-and-told", load)] {
        let (apart, _) = apart(&format!("joint24-{scenario}"), scenario);
        let reckoned = (load / passes - told) / spring;
        assert!((apart / reckoned - 1.0).abs() < 0.1, "{scenario}: {apart} rad, and by hand {reckoned}");
    }
}

/// A copy of `examples/joint24` whose scenario `motor-too-hot` plays with a short between two nets, closed at a time, and what `sim` says of it.
fn hot_with_a_short(dir: &str, between: [&str; 2], at: &str) -> serde_json::Value {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/joint24");
    let dir = Dir::new(dir);
    copy(&project, &dir.0);
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    let harness = "        brake: Brake\n";
    assert_eq!(text.matches(harness).count(), 1);
    let [a, b] = between;
    let text = text.replace(harness, &format!("{harness}        solder: Short\n        solder.A -- {a}\n        solder.B -- {b}\n"));
    let (before, story) = text.split_once("scenario motor-too-hot ").unwrap();
    let hot = "    at 200ms set m.iron";
    let story = story.replacen(hot, &format!("    at {at} set solder.closed 1\n{hot}"), 1);
    std::fs::write(&main, format!("{before}scenario motor-too-hot {story}")).unwrap();
    nihilo(&dir.0, &["sim", "motor-too-hot"])
}

/// Solder between the thermometer of the motor and the pin beside it: a hot motor is not pushed on. Either the joint still sees the heat, or it
/// says that it has no thermometer; in both cases its torque is gone at the end.
#[test]
fn solder_beside_the_thermometer_of_the_motor_hides_no_heat() {
    // DS12589, UFQFPN48: pins 11 to 18.
    const ROW: [&str; 8] = ["PA3", "PA4", "PA5", "PA6", "PA7", "PB0", "PB1", "PB2"];
    let lock = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/joint24/nihilo.lock")).unwrap();
    let pin =
        |name: &str| lock.lines().find_map(|l| l.strip_prefix(&format!("\"mcu.{name}\" = [\""))?.strip_suffix("\"]")).unwrap().to_string();
    let place = ROW.iter().position(|p| *p == pin("motor_ntc")).unwrap();
    let uses = [
        ("board_ntc", "mcu.adc(board_ntc)"),
        ("supply", "mcu.adc(supply)"),
        ("zero", "mcu.out(zero)"),
        ("enable", "mcu.out(enable)"),
        ("behind_cs", "mcu.out(behind_cs)"),
    ];
    let free = |p: &str| !lock.contains(&format!("\"{p}\""));
    for beside in [ROW[place - 1], ROW[place + 1]] {
        let Some((name, net)) = uses.iter().find(|(name, _)| pin(name) == beside) else {
            assert!(free(beside), "{beside} beside the thermometer is used, and nobody says here how to join it");
            continue;
        };
        let v = hot_with_a_short(&format!("joint24-solder-{name}"), ["mcu.adc(motor_ntc)", net], "150ms");
        let checks = v["result"]["runs"][0]["checks"].as_array().unwrap();
        let torque = checks.iter().find(|c| c.to_string().contains("volts TORQUE")).unwrap_or_else(|| panic!("{v:#}"));
        assert_eq!(torque["passed"], true, "{beside}, {name}: {v:#}");
    }
}

/// `CAL` of the driver on ground: the pin that lifts it bears that, and the joint works as before.
#[test]
fn cal_on_ground_overloads_nothing() {
    let v = hot_with_a_short("joint24-cal", ["drv.CAL", "GND"], "0ms");
    assert_eq!(v["ok"], true, "{v:#}");
}
