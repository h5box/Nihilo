//! The pages of `nihilo demo`: every story of a device, played by the program in its page, against the small form as a program
//! of this machine. Texts, faults and pictures have to be the same, and what lamps and sounders do has to be what the voltages
//! at them say.

mod cli;

use cli::{Dir, nihilo};
use nihilo::demo::{Deed, SIMULATOR, Setup, Story};
use nihilo::small::Tried;
use nihilo_ir::{Action, Design, Fidelity, Scenario, SimReport, Wave};
use nihilo_lang::Project;
use nihilo_native::small::Range;
use nihilo_native::{RunOptions, Session, SessionOptions, build::Image, build_firmware, page, small};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::Command;

/// Seconds between two looks of the page.
const STRIDE: f64 = 0.004;

fn own_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("demo-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// What the page tells of each story, and where it says that the time goes. None without Node.
fn told(name: &str, p: &Project, d: &Design, setup: &Setup) -> Option<(Vec<Value>, Value)> {
    if Command::new("node").arg("--version").output().is_err() {
        println!("no Node here: the page of {name} is not played");
        return None;
    }
    let dir = own_dir(name);
    let module = page::build(p, d, &build_firmware(p, d).unwrap()).unwrap_or_else(|e| panic!("{e:#?}"));
    std::fs::write(dir.join("simulator.js"), SIMULATOR).unwrap();
    std::fs::write(dir.join("setup.json"), serde_json::to_string(setup).unwrap()).unwrap();
    let play = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/demo/play.mjs");
    let out = Command::new("node").arg(play).args([dir.join("simulator.js"), dir.join("setup.json"), module]).output().unwrap();
    assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
    let mut told: Value = serde_json::from_slice(&out.stdout).unwrap();
    let Value::Array(stories) = told["stories"].take() else { panic!("{told}") };
    Some((stories, told["reasons"].take()))
}

/// How often it goes up through the middle of its range in these seconds, per second.
fn hertz(w: &Wave, from: f64, to: f64) -> f64 {
    let all = || w.points.iter().map(|p| p.1);
    let half = (all().fold(f64::MIN, f64::max) + all().fold(f64::MAX, f64::min)) / 2.0;
    let ups: Vec<f64> = w.points.windows(2).filter(|p| p[0].1 < half && p[1].1 >= half).map(|p| p[1].0).collect();
    let within: Vec<f64> = ups.into_iter().filter(|t| (from..to).contains(t)).collect();
    match within.as_slice() {
        [first, .., last] => (within.len() - 1) as f64 / (last - first),
        _ => 0.0,
    }
}

fn of<'a>(story: &'a Value, is: &'a str) -> impl Iterator<Item = &'a Value> {
    story["told"].as_array().unwrap().iter().filter(move |m| m["is"] == is)
}
fn whole(v: &Value) -> usize {
    v.as_u64().unwrap() as usize
}

fn same(d: &Design, setup: &Setup, story: &Value, native: &SimReport, pins: &[(usize, usize)]) {
    let (name, n) = (&native.scenario, &native.nodes[0]);
    // Texts.
    let mut texts: BTreeMap<usize, String> = BTreeMap::new();
    for m in of(story, "line") {
        *texts.entry(whole(&m["part"])).or_default() += &format!("{}\n", m["line"].as_str().unwrap());
    }
    for t in &setup.terminals {
        let last = story["last"][t.part.to_string()].as_str().unwrap_or_default();
        let page = texts.remove(&t.part).unwrap_or_default() + last;
        let there = n.consoles.get(&d.parts[t.part].path).cloned().unwrap_or_default().replace("\r\n", "\n");
        assert_eq!(page, there, "{name}: {}", d.parts[t.part].path);
    }
    let faults: BTreeSet<_> =
        of(story, "fault").map(|m| (d.parts[whole(&m["part"])].path.clone(), m["text"].as_str().unwrap().to_string())).collect();
    let there: BTreeSet<_> = n.log.iter().filter(|l| l.fault).map(|l| (l.part.clone(), l.text.clone())).collect();
    assert_eq!(faults, there, "{name}");
    // Every picture, and when.
    let shown: BTreeSet<usize> =
        setup.screens.iter().map(|s| s.part).chain(setup.lamps.iter().filter(|l| l.param.is_none()).map(|l| l.part)).collect();
    for part in shown {
        let page: Vec<&str> = of(story, "picture").filter(|m| whole(&m["part"]) == part).map(|m| m["pixels"].as_str().unwrap()).collect();
        let mut there: Vec<&str> = n.frames.iter().filter(|f| f.part == part).map(|f| f.pixels.as_str()).collect();
        there.dedup();
        assert!(page == there, "{name}: {} pictures of {}, not {}", page.len(), d.parts[part].path, there.len());
    }
    // A lamp shines while its diode has a voltage at which it conducts.
    let volts = |net: usize, at: f64| {
        n.waves.iter().find(|w| w.net == net).map_or(0.0, |w| w.points[w.points.partition_point(|p| p.0 <= at).max(1) - 1].1)
    };
    for m in of(story, "lamp") {
        let l = &setup.lamps[whole(&m["lamp"])];
        let (amps, at) = (m["amps"].as_f64().unwrap(), m["at"].as_f64().unwrap());
        let ends: Vec<f64> = d.parts[l.part].pins.iter().map(|net| net.map_or(0.0, |net| volts(net, at))).collect();
        let across = (ends[0] - ends[1]).abs();
        assert!(amps < 1e-4 || across > 1.4, "{name}: {amps} A at {across} V at {at} s");
        assert!(amps > 1e-6 || across < 2.2, "{name}: dark at {across} V at {at} s");
    }
    // A tone is as high as its pin is fast.
    let tones: Vec<(usize, f64, f64)> =
        of(story, "tone").map(|m| (whole(&m["sounder"]), m["at"].as_f64().unwrap(), m["hertz"].as_f64().unwrap())).collect();
    for (sounder, at, tone) in tones.iter().copied().filter(|t| t.2 > 0.0) {
        // The last periods: a horn may go up and down.
        let (from, to) = (at - 2.6 / tone, at + 1e-9);
        let fits = setup.sounders[sounder].pins.iter().any(|pin| {
            let net = pins.iter().find(|p| p.0 == *pin).unwrap().1;
            n.waves.iter().find(|w| w.net == net).is_some_and(|w| (hertz(w, from, to) / tone - 1.0).abs() < 0.02)
        });
        assert!(fits, "{name}: {tone} Hz at {at} s");
    }
    println!(
        "{name}: {:.0} times the clock, {} lines, {} pictures, {} lamps, {} tones",
        story["pace"].as_f64().unwrap(),
        of(story, "line").count(),
        of(story, "picture").count(),
        of(story, "lamp").count(),
        tones.len()
    );
}

/// What the page does with a story: nothing of it is known before, each step comes when it is due.
fn by_hand(image: &Image, d: &Design, sc: &Scenario, o: &RunOptions) -> SimReport {
    let mut s = Session::start(image, d, &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None }).unwrap();
    s.begin(d, &Scenario { steps: Vec::new(), expects: Vec::new(), ..sc.clone() }, o).unwrap();
    let mut steps = sc.steps.iter().peekable();
    for look in 1.. {
        let at = f64::min(f64::from(look) * STRIDE, sc.duration);
        while let Some(step) = steps.next_if(|s| s.at <= at) {
            // What happens at the very beginning happens before the device does anything.
            if step.at > s.now() {
                s.run_until(step.at).unwrap();
            }
            s.act(None, &step.action).unwrap();
        }
        s.run_until(at).unwrap();
        if at >= sc.duration {
            break;
        }
    }
    s.finish().unwrap()
}

fn plays(name: &str) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(name);
    let p = Project::load(&dir).unwrap();
    let d = nihilo_lang::compile(&p).design.unwrap();
    let plain = Setup::of(&d, &Tried::default()).unwrap();
    let image = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    // The nets at the pins that make tones, and at lamps.
    let pins: Vec<(usize, usize)> = d.parts.iter().flat_map(|p| &p.pins).enumerate().filter_map(|(i, net)| Some((i, (*net)?))).collect();
    let ears = plain.sounders.iter().flat_map(|s| &s.pins).filter_map(|pin| pins.iter().find(|p| p.0 == *pin)).map(|p| p.1);
    let ends = plain.lamps.iter().filter(|l| l.param.is_some()).flat_map(|l| d.parts[l.part].pins.iter().flatten().copied());
    let waves: Vec<usize> = ears.chain(ends).filter(|n| *n != d.ground).collect::<BTreeSet<_>>().into_iter().collect();
    let o = RunOptions { waves, frames_every: Some(STRIDE), ..RunOptions::default() };
    let runs: Vec<SimReport> = d.scenarios.iter().filter(|s| s.nodes == 1).map(|sc| by_hand(&image, &d, sc, &o)).collect();

    // What these runs do is taken for tried. One more story puts 12 V on the cable, which none of them does.
    let mut setup = Setup::of(&d, &Tried { range: Range::of(&d, &runs), differs: Vec::new() }).unwrap();
    let volts = setup.knobs.iter().position(|k| k.name == "volts" && d.def(k.part).name == "UsbHost");
    if let Some(i) = volts {
        let k = &setup.knobs[i];
        let set = Action::Set { part: k.part, stimulus: k.name.clone(), value: 12.0, over: 0.0 };
        let act = nihilo_ir::base64::encode(&page::act(&d, &set).unwrap());
        let deed = Deed { at: 0.5, act, knob: None, press: false, says: None, air: None };
        setup.stories.push(Story { name: "too much".into(), seconds: 1.0, ambient: 25.0, steps: vec![deed], differs: false });
    }
    let Some((stories, reasons)) = told(&name.replace('/', "-"), &p, &d, &setup) else { return };
    assert_eq!(stories.len(), runs.len() + usize::from(volts.is_some()));
    for (run, story) in runs.iter().zip(&stories) {
        same(&d, &setup, story, run, &pins);
        assert_eq!(of(story, "left").count(), 0, "{name}, {}: it has left what it was tried with", run.scenario);
    }
    if let Some(story) = stories.get(runs.len()) {
        let left: Vec<&Value> = of(story, "left").collect();
        assert_eq!(left.len(), 1, "{name}: {left:?}");
        let net = setup.tried.as_ref().unwrap().iter().find(|n| n.net == whole(&left[0]["net"])).unwrap();
        let (at, number) = (left[0]["at"].as_f64().unwrap(), left[0]["number"].as_f64().unwrap());
        assert!((0.5..0.52).contains(&at) && left[0]["taken"] == false && number > net.high, "{name}: {left:?}, {net:?}");
    }

    // The circuit is one of those that take the most, and what drives it is a chip.
    let most = reasons["most"].as_array().unwrap();
    let all: f64 = most.iter().map(|m| m["share"].as_f64().unwrap()).sum();
    assert!(most.iter().any(|m| m["part"] == -1) && (0.5..=1.0 + 1e-9).contains(&all), "{reasons}");
    println!("{name}: {all:.2} of the time in {} places, most switched by {}", most.len(), d.parts[whole(&reasons["driver"])].path);
}

#[test]
fn sentinel() {
    plays("sentinel");
}
#[test]
fn freezer_door() {
    plays("blind/freezer-door");
}
#[test]
fn honey_scale() {
    plays("blind/honey-scale");
}
#[test]
fn hand_warmer() {
    plays("blind/hand-warmer");
}
#[test]
fn light_bar() {
    plays("blind/light-bar");
}

/// Browsers on Windows draw on Direct3D 11, and there lines of the program that paints the bodies came out as large black triangles.
#[test]
fn nothing_is_drawn_as_a_line() {
    let stage = include_str!("../demo/stage.js");
    assert!(stage.contains("gl.TRIANGLES") && !stage.contains("gl.LINES") && !stage.contains("gl.LINE_"));
}

/// The page in a browser, on two makes of graphics that need no card: no large black pieces from any side, and a lid that comes down and a
/// lamp that goes on leave none either.
#[test]
fn no_black_pieces() {
    let ask = "process.exit(require('fs').existsSync(require('playwright').chromium.executablePath()) ? 0 : 1)";
    if !Command::new("node").args(["-e", ask]).output().is_ok_and(|o| o.status.success()) {
        println!("node, Playwright or its Chromium is not installed: nobody has looked at the page");
        return;
    }
    let dir = Dir::new("look");
    let from = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sentinel");
    for part in ["hw", "fw"] {
        std::fs::create_dir(dir.0.join(part)).unwrap();
        for file in std::fs::read_dir(from.join(part)).unwrap().map(|f| f.unwrap().path()) {
            std::fs::copy(&file, dir.0.join(part).join(file.file_name().unwrap())).unwrap();
        }
    }
    std::fs::copy(from.join("nihilo.toml"), dir.0.join("nihilo.toml")).unwrap();
    let made = nihilo(&dir.0, &["demo"]);
    assert_eq!(made["ok"], true, "{made:#}");
    let look = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/demo/look.mjs");
    let out = Command::new("node").arg(look).arg(dir.0.join("build/demo/index.html")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let told: Value = serde_json::from_slice(&out.stdout).unwrap();
    println!("{}", told["numbers"]);
    assert!(told["problems"].as_array().unwrap().is_empty(), "{:#}", told["problems"]);
}
