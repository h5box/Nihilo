//! `nihilo sim` of a machine that is too large to be computed in full in minutes: a program of its own, for `few` measures how fast it is, and
//! this one takes all cores.

mod cli;

use cli::{Dir, copied, driven, nihilo};
use serde_json::Value;

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("no number: {v}"))
}

/// i16 in hundredths out of hexadecimal bytes, the lowest first.
fn byte_pair(hex: &str, at: usize) -> f64 {
    let byte = |i: usize| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
    f64::from(i16::from_le_bytes([byte(at), byte(at + 1)])) / 100.0
}

fn mentions(v: &Value, code: &str, words: &str) -> bool {
    v["diagnostics"].as_array().unwrap().iter().any(|d| d["code"] == code && d["message"].as_str().unwrap().contains(words))
}

/// Of each kind of joint those are played in full that were pressed hardest. They sit behind 30:1 and 15:1 and have no board in the source, so the
/// shaft of the joint behind 15:1 goes the same way with less torque.
#[test]
fn a_body_of_32_joints_is_judged_by_its_hardest_seconds() {
    let dir = Dir::new("quick-body");
    let body = copied(&dir, "skeleton");
    let main = body.join("hw/main.nhl");
    let source = std::fs::read_to_string(&main).unwrap();
    // Its knees went down by 40 degrees, and nobody can tell from here what bends by a tenth of a degree.
    let end = source.trim_end().strip_suffix('}').unwrap();
    let expects =
        "    expect angle left_knee 38deg.. by 3s\n    expect angle left_knee ..50deg\n    expect angle right_knee 41deg.. by 3s\n";
    std::fs::write(&main, format!("{end}{expects}}}\n")).unwrap();
    let v = nihilo(&body, &["sim", "squat"]);
    let run = &v["result"]["runs"][0];
    assert!(v["ok"] == true && run["passed"] == true && run["checks"].as_array().unwrap().len() == 5, "{v:#}");
    let open = run["not_judged"].to_string();
    assert!(open.contains("expect angle right_knee 41deg..") && open.contains("too near"), "{open}");
    let judged = run["quick"]["judged_in_full"].as_array().unwrap();
    assert!(judged.len() >= 2 && judged.iter().all(|j| j["passed"] == true && number(&j["radians"]) < 1f64.to_radians()), "{judged:#?}");

    let table = std::fs::read_to_string(body.join("build/sim/squat/motion.csv")).unwrap();
    let mut lines = table.lines();
    let names: Vec<&str> = lines.next().unwrap().split(',').collect();
    let most = |of: &str, quantity: &str| -> f64 {
        let at = names.iter().position(|n| *n == format!("{of}.{quantity}")).unwrap();
        lines.clone().map(|l| l.split(',').nth(at).unwrap().parse::<f64>().unwrap().abs()).fold(0.0, f64::max)
    };
    // The leg whose gear bore the most. It went down then, so that the gear held a part: its efficiency backwards is 2 - 1 / 0.75. Half the ratio is
    // left, and so half the torque.
    let leg = |j: &&Value, by: &str| j["pressed_by"] == by && ["knee", "ankle", "hip"].iter().any(|x| j["joint"].to_string().contains(x));
    let hardest = judged.iter().find(|j| leg(j, "gear")).unwrap();
    let legs = ["hip_pitch", "knee", "ankle_pitch"].iter().flat_map(|j| ["left", "right"].map(|side| format!("{side}_{j}")));
    let greatest = legs.map(|j| most(&j, "torque")).fold(0.0, f64::max);
    assert!((most(hardest["joint"].as_str().unwrap(), "torque") - greatest).abs() < 1e-3 * greatest, "{hardest} {greatest}");
    let told = |j: &Value| -> f64 {
        let log = std::fs::read_to_string(body.join(j["run"].as_str().unwrap()).join("bench/hub.txt")).unwrap();
        log.lines().filter_map(|l| l.strip_prefix("181##1")).map(|l| byte_pair(l, 8).abs()).fold(0.0, f64::max)
    };
    let down = 0.5 * greatest * (2.0 - 1.0 / 0.75);
    assert!((told(hardest) / down - 1.0).abs() < 0.1, "{} {down}", told(hardest));
    // Its motor works hardest on the way up.
    let up = judged.iter().find(|j| leg(j, "motor")).unwrap();
    assert!(told(up) > 1.5 * told(hardest) && number(&up["to"]) > 3.0, "{} {up}", told(up));

    // The page brings the same machine: it moves as the one that this computer has just run, step by step. Six digits stand in the table.
    assert_eq!(nihilo(&body, &["view", "--page"])["ok"], true);
    if let Some(told) = driven(&body, "squat", Some(&body.join("build/sim/squat/motion.csv"))) {
        let far = told["against"]["joints"].as_array().unwrap().iter().map(number).fold(0.0, f64::max);
        println!("the page is {far:e} rad and {} m from it", told["against"]["metres"]);
        assert!(
            far < 1e-5 && number(&told["against"]["metres"]) < 1e-5 && number(&told["against"]["seconds"]) > 9.9,
            "{}",
            told["against"]
        );
    }

    // Whoever asks for all of it hears why that is not possible.
    assert!(mentions(&nihilo(&body, &["sim", "squat", "--whole"]), "T002", "no board yet"));
}

/// Laid flat its shoulder carries the arm. With 5 kg at the end it cannot. Whoever writes 12 Nm into the few numbers and into the machine sees it hold
/// all the same, and the full joint, there on its own with its board and its firmware, says that it does not: it gives 8 Nm. Five seconds of four boards
/// are too much to be computed in full unasked.
#[test]
fn an_arm_that_is_too_weak_fails_by_its_full_joint() {
    let dir = Dir::new("quick-arm");
    let arm = copied(&dir, "arm6");
    let main = arm.join("hw/main.nhl");
    let source = std::fs::read_to_string(&main).unwrap();
    // Its hub is made ready as in `move`.
    let ready = source.split_once("scenario move for").unwrap().1.split_once("{\n").unwrap().1.split_once("    at 420ms send").unwrap().0;
    let flat = "    at 420ms go shoulder 88deg nod 60deg roll 100deg\n    expect angle shoulder 86deg..90deg from 3s\n    expect hub/pc \"there\" by 4s\n";
    let flat = &format!("\nscenario flat for 5200ms {{\n{ready}{flat}}}\n");
    std::fs::write(&main, source.clone() + flat).unwrap();
    let light = nihilo(&arm, &["sim", "flat"]);
    let run = &light["result"]["runs"][0];
    assert!(light["ok"] == true && run["checks"][0]["passed"] == true, "{light:#}");
    // The servos hang on the hub, and are played alone all the same.
    let servos = |run: &Value| -> Vec<Value> {
        let all = run["quick"]["judged_in_full"].as_array().unwrap().iter();
        all.filter(|j| ["nod", "aside", "roll"].iter().any(|n| j["joint"] == *n)).cloned().collect()
    };
    let wrist = servos(run);
    assert!(!wrist.is_empty() && wrist.iter().all(|j| j["passed"] == true && j["state"] == 1 && j["fault"] == 0), "{wrist:#?}");
    // It is led at 1.2 rad/s and gets there: 0.4 degrees are four steps of its encoder.
    assert!(wrist.iter().all(|j| number(&j["radians"]) < 0.4f64.to_radians()), "{wrist:#?}");
    // The hub was played from the first line to the last, with joints of a few numbers, and led the arm where `joints.toml` has it. So all is judged.
    assert!(run["not_judged"].as_array().unwrap().is_empty() && run["checks"].as_array().unwrap().len() == 2, "{run:#}");
    assert_eq!(run["checks"][1]["text"], "expect hub/pc \"there\" by 4s");
    let led = &run["quick"]["led"];
    assert!(led["passed"] == true && led["units"][0] == "hub", "{led:#}");
    for (joint, x) in led["apart"].as_object().unwrap() {
        assert!(number(&x["most"]) < 0.5f64.to_radians(), "{joint}: {led:#}");
    }

    let heavy = source.replace("body Fore; mass 213g", "body Fore; mass 5000g");
    let strong = heavy.replacen(
        "drive j2/m.SHAFT ratio -15 efficiency 78%; safe damp; speed 2.2rad/s; torque 8Nm",
        "drive j2/m.SHAFT ratio -15 efficiency 78%; safe damp; speed 2.2rad/s; torque 12Nm",
        1,
    );
    assert!(heavy != source && strong != heavy);
    std::fs::write(&main, strong + flat).unwrap();
    let numbers = arm.join("../joint24/watched.json");
    let told = std::fs::read_to_string(&numbers).unwrap();
    let lie = told.replace("\"most\": 8.0", "\"most\": 12.0").replace("\"able\": 8.19", "\"able\": 12.19");
    std::fs::write(&numbers, lie).unwrap();
    let stand_in = arm.join("../joint24/numbers/hw/main.nhl");
    let told = std::fs::read_to_string(&stand_in).unwrap();
    std::fs::write(&stand_in, told.replace("most: 8.0", "most: 12.0").replace("able: 8.19", "able: 12.19")).unwrap();
    // And servos that turn at 2.8 rad/s with a third of 12 V: with their own constant, 2.26 V s, they get to less than 1.75.
    let (numbers, joints) = (arm.join("hub/servo.json"), arm.join("joints.toml"));
    let told = std::fs::read_to_string(&numbers).unwrap();
    std::fs::write(&numbers, told.replace("\"kt\": 2.2617", "\"kt\": 1.0")).unwrap();
    let told = std::fs::read_to_string(&joints).unwrap();
    std::fs::write(&joints, told.replace("speed = 1.2\n", "speed = 2.8\n")).unwrap();
    let wrong = nihilo(&arm, &["sim", "flat"]);
    let run = &wrong["result"]["runs"][0];
    assert!(run["checks"][0]["passed"] == true, "the few numbers hold it: {run:#}");
    assert!(wrong["ok"] == false && run["passed"] == false && mentions(&wrong, "S048", "shoulder in full: it goes"), "{wrong:#}");
    assert!(servos(run).iter().any(|j| number(&j["radians"]) > 5f64.to_radians()), "{run:#}");
    let shoulder = run["quick"]["judged_in_full"].as_array().unwrap().iter().find(|j| j["joint"] == "shoulder").unwrap();
    let log = std::fs::read_to_string(arm.join(shoulder["run"].as_str().unwrap()).join("bench/hub.txt")).unwrap();
    let most = log.lines().filter_map(|l| l.strip_prefix("181##1")).map(|l| byte_pair(l, 8).abs()).fold(0.0, f64::max);
    assert!((most - 8.0).abs() < 0.1, "{most}");
    // Its hub knows nothing of 2.8 rad/s, and leads the wrist as slowly as ever.
    assert!(mentions(&wrong, "S048", "hub leads nod") || mentions(&wrong, "S048", "hub leads roll"), "{wrong:#}");
}

/// Two kilograms and a half at the end of an arm, held for five minutes. The motor gets so warm that it may give less, the arm sinks, and that is
/// the second to be judged. There 6.5 Nm pull at it. The gear holds a part of what goes down, as its efficiency backwards is 2 - 1 / 0.78, so that
/// the motor has to give 4.7 Nm. Cold it gives 8 and passes. With a winding of 47 K above the air firmware and motor agree on less, and the arm sinks.
#[test]
fn a_joint_that_has_warmed_up_is_judged_warm() {
    let dir = Dir::new("quick-warm");
    let joint = copied(&dir, "joint24");
    let holds = joint.parent().unwrap().join("holds");
    std::fs::create_dir_all(holds.join("hw")).unwrap();
    std::fs::write(holds.join("nihilo.toml"), "[machine]\nname = \"holds\"\nversion = \"0.1.0\"\n").unwrap();
    let kind = "numbers = \"../joint24/watched.json\"\nkp = 120\nkd = 3\nspeed = 1\nacceleration = 6\njerk = 80\nweight = true\n";
    let motor = "motor = { ratio = 15, rotor = 5.6e-5, efficiency = 0.78 }\n";
    std::fs::write(holds.join("joints.toml"), format!("every = 0.002\n\n[kinds.arm]\n{kind}{motor}\n[joints]\narm = \"arm\"\n")).unwrap();
    let source = "machine Holds {
    brief \"An arm that holds something for minutes\"
    link stand { box 100mm x 100mm x 400mm; mass 20kg }
    link rod { cylinder 40mm x 60mm at 0mm 0mm 300mm; mass 2.4kg }
    joint arm from stand to rod { hinge y; at 0mm 0mm 500mm; range -150deg..150deg; safe damp; speed 4rad/s; torque 10Nm }
}

scenario holds for 302s {
    at 1s go arm 90deg
    at 300s go arm 80deg
    expect angle arm 88deg..92deg from 4s to 200s
    expect angle arm 100deg.. from 299s
}
";
    std::fs::write(holds.join("hw/main.nhl"), source).unwrap();
    let hottest = |v: &Value| -> Value {
        let all = v["result"]["runs"][0]["quick"]["judged_in_full"].as_array().unwrap();
        all.iter().find(|j| j["pressed_by"] == "state").unwrap_or_else(|| panic!("{v:#}")).clone()
    };
    let gives = |its: &Value| -> f64 {
        let log = std::fs::read_to_string(holds.join(its["run"].as_str().unwrap()).join("bench/hub.txt")).unwrap();
        byte_pair(log.lines().rfind(|l| l.starts_with("181##1")).unwrap().strip_prefix("181##1").unwrap(), 8).abs()
    };
    let warm = nihilo(&holds, &["sim"]);
    let its = hottest(&warm);
    assert!(warm["result"]["runs"][0]["checks"].as_array().unwrap().iter().all(|c| c["passed"] == true), "{warm:#}");
    assert!(warm["ok"] == false && its["passed"] == false && number(&its["from"]) > 250.0, "{warm:#}");
    assert!(mentions(&warm, "S048", "arm in full: it goes"), "{warm:#}");
    // docs/JOINT.md: from 65 C on less, at 80 C nothing. 25 + 47 C leave 8 / 15 of 8.2 Nm.
    assert!((gives(&its) - 4.4).abs() < 0.4, "{} Nm", gives(&its));
    let numbers = joint.join("watched.json");
    let told = std::fs::read_to_string(&numbers).unwrap();
    let cold = told.replace("\"warm\": \"j/m.iron\",", "");
    assert_ne!(told, cold);
    std::fs::write(&numbers, cold).unwrap();
    let cold = nihilo(&holds, &["sim"]);
    let its = hottest(&cold);
    assert!(cold["ok"] == true && its["passed"] == true && number(&its["radians"]) < 1f64.to_radians(), "{cold:#}");
    assert!((gives(&its) - 8.0).abs() < 0.1, "{} Nm", gives(&its));
}

/// What is loose in the scene is moved by a machine of a few numbers as by one in full, and judged there.
#[test]
fn a_cup_is_pushed_by_a_joint_of_a_few_numbers() {
    let dir = Dir::new("quick-sweep");
    copied(&dir, "joint24");
    let at = dir.0.join("sweep");
    std::fs::create_dir_all(at.join("hw")).unwrap();
    std::fs::write(at.join("nihilo.toml"), "[machine]\nname = \"sweep\"\nversion = \"0.1.0\"\n").unwrap();
    let joints = "every = 0.002\n[kinds.light]\nnumbers = \"../joint24/watched.json\"\nkp = 80\nkd = 2\nspeed = 1.5\nacceleration = 8\njerk = 100\n\
                  motor = { ratio = 15, rotor = 5.6e-5, efficiency = 0.78 }\n[joints]\nswing = \"light\"\n";
    std::fs::write(at.join("joints.toml"), joints).unwrap();
    let source = "
machine Sweep {
    brief \"An arm that pushes a cup over a table\"
    link post { box 60mm x 60mm x 300mm; material aluminium }
    link arm { box 300mm x 20mm x 20mm at 150mm 0mm 0mm; mass 500g; pad 5mm at 290mm 12mm 0mm; pad 5mm at 210mm 12mm 0mm }
    joint swing from post to arm { hinge z; at 0mm 0mm 270mm; range -90deg..90deg; torque 8Nm; speed 2.2rad/s }
    scene {
        friction 0.3
        link table { box 400mm x 600mm x 20mm; at 300mm 0mm 200mm }
        link cup { cylinder 70mm x 95mm; mass 120g; loose at 250mm 120mm 220mm }
        link brick { box 50mm x 50mm x 50mm; mass 100g; loose at 150mm 200mm 220mm }
    }
}
scenario sweeps for 3s {
    place brick at 200mm -150mm 220mm
    at 500ms go swing 40deg
    at 1s push brick 0N -0.5N 0N at 0mm 0mm 0mm for 100ms
    expect arm touches cup by 1.5s
    expect arm never touches brick
    expect arm touches cup ..50N
    expect aside cup 180mm.. by 3s
    expect height cup 200mm..240mm
    expect aside brick -200mm..-120mm
}
";
    std::fs::write(at.join("hw/main.nhl"), source).unwrap();
    let v = nihilo(&at, &["sim"]);
    let run = &v["result"]["runs"][0];
    let checks = run["checks"].as_array().unwrap();
    let open = run["not_judged"].to_string();
    assert!(checks.len() == 5 && checks.iter().all(|c| c["passed"] == true), "{v:#}");
    // The blow was one of 47.8 N, and nobody tells from a few numbers whether that stays below 50.
    assert!(open.contains("..50N") && !open.contains("brick"), "{open}");
    assert!(!mentions(&v, "J026", ""), "{v:#}");

    let table = std::fs::read_to_string(at.join("build/sim/sweeps/motion.csv")).unwrap();
    let column = table.lines().next().unwrap().split(',').position(|n| n == "brick.y").unwrap();
    let last: f64 = table.lines().last().unwrap().split(',').nth(column).unwrap().parse().unwrap();
    // Pushed with (F - u m g) / m for 0.1 s, and then it slides on by v^2 / 2 u g.
    let (pushed, rubs) = (0.5 / 0.1, 0.3 * 9.81);
    let speed = (pushed - rubs) * 0.1;
    let slid = 0.5 * speed * 0.1 + speed * speed / (2.0 * rubs);
    assert!((last + 0.15 + slid).abs() < 3e-4, "{last} {slid}");
}
