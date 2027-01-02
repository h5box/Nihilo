//! The process behind a session: what it dies of, what it is asked in vain, and
//! that nothing of this ever panics or hangs.

mod fake;

use fake::Random;
use nihilo_ir::{Action, Design, Diag, ElementKind, Expect, Expectation, Fidelity, PinKind, Range, Scenario, Step};
use nihilo_native::session::Tweaks;
use nihilo_native::{Image, Injection, RunOptions, Session, SessionOptions, Snapshot, run_scenario};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The longest run, in seconds.
const LONGEST: f64 = 4e6;

const DEVICE: &str = r#"
use test/chip, test/rogue, test/terminal, test/button, test/display, test/witness, passive, world/bench-supply
device Den {
    net VDD 5V
    net GND ground
    chip: Chip
    chip.VDD -- VDD
    chip.VSS -- GND
    chip.P1 -- key: Button -- GND
    w: Witness(1ms)
    w.VDD -- VDD
    w.VSS -- GND
    sign: Sign
    sign.VDD -- VDD
    sign.VSS -- GND
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
        term: Terminal
        term.GND -- GND
        term.RX -- chip.P2
        term.TX -- chip.P3
        rogue: Rogue
        rogue.GND -- GND
        rogue.X -- VDD
    }
}
scenario quiet for 20ms {
    at 1ms press key for 2ms
    expect volts VDD 5V..5V from 1ms
}
"#;

fn den() -> (Design, Image) {
    fake::bench(DEVICE, Some(fake::program("poll", &[])))
}

/// Sessions move from thread to thread, and what they start from is shared.
const _: () = {
    const fn moves<T: Send>() {}
    const fn is_shared<T: Send + Sync + Clone>() {}
    moves::<Session>();
    is_shared::<Snapshot>();
    is_shared::<Image>();
};

const ALONE: SessionOptions = SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None };

/// Seconds without a word after which a process counts as stuck, where that is
/// what is tested. Anywhere else a crowded machine must not matter.
const SHORT: f64 = 2.0;

fn open(d: &Design, image: &Image) -> Session {
    Session::start(image, d, &ALONE).unwrap()
}

/// `T` without a word about it.
#[track_caller]
fn refused<T>(r: Result<T, Diag>) -> Diag {
    r.err().expect("this should not have worked")
}

/// Runs with a rogue in this mood; what the session says about it.
fn moody(mood: f64) -> (Session, Result<(), Diag>) {
    let (d, image) = den();
    let silence = if mood == SILENT { SHORT } else { Tweaks::default().silence };
    let mut s = Session::start_with(&image, &d, &ALONE, &Tweaks { patience: 0.5, silence, ..Tweaks::default() }).unwrap();
    s.run_until(1e-3).unwrap();
    s.stimulus(None, d.part_by_path("rogue").unwrap(), "mood", mood, 0.0).unwrap();
    let r = s.run_until(5e-3);
    (s, r)
}

/// It stops itself.
const SILENT: f64 = 11.0;

/// How a session ends when a model goes wrong; it stays like that.
fn fatal(mood: f64) -> Diag {
    let (mut s, r) = moody(mood);
    let e = refused(r);
    assert_eq!(e.code, "S021", "{e:?}");
    assert_eq!(refused(s.run_until(6e-3)), e);
    assert_eq!(refused(s.snapshot().map(|_| ())), e);
    assert_eq!(refused(s.report()), e);
    assert!(!Path::new(&format!("/proc/{}/exe", s.process().unwrap())).exists());
    e
}

#[test]
fn models_that_break_something() {
    let says = |mood, text: &str| {
        let e = fatal(mood);
        assert!(e.message == text, "{:?}, not {text:?}", e.message);
        e
    };
    says(1.0, "the simulation died: wake() of `rogue`: does not come to an end");
    says(3.0, "the simulation died: wake() of `rogue`: access to memory that is not there");
    let e = says(4.0, "the simulation died (exit code 7)");
    assert_eq!((e.data["exit"].as_str(), e.help), (Some("exit code 7"), None));
    says(6.0, "the simulation died: `rogue`: nh_drive() for number 99 of 2");
    says(7.0, "the simulation died: `rogue`: nh_load() with a value that is not a number");
    let e = says(9.0, "the simulation died: last word");
    assert_eq!((e.data["exit"].as_str(), e.data["stderr"].as_str()), (Some("signal 9"), Some("first word\nlast word\n")));
    // Junk, a forged answer from another time, and one that is too long.
    for mood in [10.0, 13.0, 15.0] {
        let e = fatal(mood);
        assert!(e.message.starts_with("the simulation answered nonsense"), "{mood}: {}", e.message);
    }
    says(SILENT, "the simulation has said nothing for 2 s");
    says(12.0, "the simulation hung up");
}

/// A machine with so much to do that a fifth of a processor is left for the simulation, which needs 2 s for one word and may
/// be silent for 6. It is not given up for that; one that has computed for as long as it may be silent is.
#[test]
fn a_crowded_machine_is_no_verdict() {
    let (d, image) = den();
    let rogue = d.part_by_path("rogue").unwrap();
    let begun = |silence: f64, mood: f64| {
        let tweaks = Tweaks { patience: 100.0, silence, ..Tweaks::default() };
        let mut s = Session::start_with(&image, &d, &ALONE, &tweaks).unwrap();
        s.run_until(1e-3).unwrap();
        s.stimulus(None, rogue, "mood", mood, 0.0).unwrap();
        s
    };
    let mut s = begun(6.0, 26.0);
    let process = s.process().unwrap().to_string();
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|threads| {
        threads.spawn(|| {
            let send = |signal: &str| assert!(Command::new("kill").args([signal, &process]).status().unwrap().success());
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                for (signal, millis) in [("-STOP", 80), ("-CONT", 20)] {
                    send(signal);
                    std::thread::sleep(Duration::from_millis(millis));
                }
            }
        });
        let started = Instant::now();
        let r = s.run_until(5e-3);
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        r.unwrap();
        assert!(started.elapsed().as_secs_f64() > 6.0, "this was no crowd: {:?}", started.elapsed());
    });
    let e = refused(begun(SHORT, 1.0).run_until(5e-3));
    assert_eq!((e.code.as_str(), e.message.as_str()), ("S021", "the simulation has computed for 2 s without a word"));
}

/// Services that a model must not ask for, or not so: it is told by name.
#[test]
fn models_that_ask_for_the_wrong_thing() {
    let words = [
        (16.0, "nh_level() for pin 1, which has no input"),
        (17.0, "nh_core_clock() is for microcontrollers"),
        (18.0, "nh_stimulus() for number 1 of 1"),
        (19.0, "nh_param() for number 0 of 0"),
    ];
    for (mood, text) in words {
        assert_eq!(fatal(mood).message, format!("the simulation died: `rogue`: {text}"));
    }
    // These two show when somebody looks.
    for (mood, text) in
        [(20.0, "a picture of 1000 x 1000 pixels is too large"), (21.0, "frame() only looks; it must not call nh_console()")]
    {
        let (mut s, r) = moody(mood);
        r.unwrap();
        assert_eq!(refused(s.report()).message, format!("the simulation died: `rogue`: {text}"));
    }
    let (d, image) = fake::bench(&DEVICE.replace("rogue: Rogue", "rogue: Dreamer"), None);
    let e = refused(open(&d, &image).run_until(1e-3));
    assert_eq!(e.message, "the simulation died: `rogue`: asks to be woken, but has no wake()");
}

#[test]
fn models_that_only_make_noise() {
    for (mood, kept) in [(5.0, "a word on standard output\n".len()), (8.0, 4096)] {
        let (mut s, r) = moody(mood);
        r.unwrap();
        s.run_until(6e-3).unwrap();
        assert!(s.report().unwrap()[0].log.iter().all(|l| !l.fault));
        // Of megabytes only the end is kept.
        assert!(Command::new("kill").args(["-9", &s.process().unwrap().to_string()]).status().unwrap().success());
        let e = refused(s.run_until(7e-3));
        assert_eq!(e.data["stderr"].as_str().map(str::len), Some(kept));
    }
}

/// The same text counts once in a scenario, and again in the next one; of those with other numbers four are told and the rest is
/// counted, eight in all here.
#[test]
fn complaints_without_end() {
    let (d, image) = den();
    let mut sc = fake::scenario(&d, "quiet").clone();
    let action = Action::Set { part: d.part_by_path("rogue").unwrap(), stimulus: "mood".into(), value: 22.0, over: 0.0 };
    sc.steps = vec![Step { at: 1e-3, node: None, action }];
    // Four rounds of complaints, a millisecond apart.
    sc.duration = 4.5e-3;
    sc.expects.clear();
    let mut s = fake::start(&image, &d, &sc);
    for first in [0, 2 * 4] {
        let r = nihilo_native::run_scenario(&mut s, &d, &sc, &RunOptions::default()).unwrap();
        assert!(!r.passed);
        let mut want: Vec<String> = (first..first + 4).map(|n| format!("rogue: complaint {n}")).collect();
        want.insert(2, "rogue: something else".into());
        want.push("rogue: 4 more like these, with other numbers or names, are not shown".into());
        assert_eq!(fake::faults(&r.nodes[0]), want);
        assert_eq!(r.nodes[0].log.iter().filter(|l| l.text == "still here").count(), 4);
        s.stimulus(None, d.part_by_path("rogue").unwrap(), "mood", 0.0, 0.0).unwrap();
    }
}

/// A forged answer that is right cannot be told from a true one, but then the true
/// one comes in the place of the next.
#[test]
fn an_answer_too_many() {
    let (mut s, r) = moody(14.0);
    r.unwrap();
    let e = refused(s.run_until(6e-3));
    assert!(e.code == "S021" && e.message.starts_with("the simulation answered nonsense"), "{e:?}");
}

/// The same in the place of the answer to a question.
#[test]
fn an_answer_from_another_time() {
    let (mut s, r) = moody(24.0);
    r.unwrap();
    let e = refused(s.volts(0, 0));
    assert!(e.code == "S021" && e.message.starts_with("the simulation answered nonsense"), "{e:?}");
}

/// The simulation cannot go on, but an earlier state can.
#[test]
fn back_from_a_dead_end() {
    let (d, image) = den();
    let mut s = open(&d, &image);
    s.run_until(1e-3).unwrap();
    let kept = s.snapshot().unwrap();
    // It is woken again at the same moment, or a picosecond later.
    let rogue = d.part_by_path("rogue").unwrap();
    for (mood, last) in [(2.0, "0.001000001"), (23.0, "0.001001000997")] {
        s.stimulus(None, rogue, "mood", mood, 0.0).unwrap();
        let e = refused(s.run_until(5e-3));
        let words = format!("a million events within 10 us, the last at {last} s, and `rogue` wants to be woken again");
        assert_eq!((e.code.as_str(), &e.message), ("S023", &words));
        assert_eq!(refused(s.run_until(6e-3)), e);
        s.restore(&kept).unwrap();
    }
    s.run_until(5e-3).unwrap();
    let mut pair = Session::start(&image, &d, &SessionOptions { nodes: 2, ..ALONE }).unwrap();
    pair.run_until(1e-3).unwrap();
    pair.stimulus(Some(1), rogue, "mood", 2.0, 0.0).unwrap();
    assert!(refused(pair.run_until(5e-3)).message.starts_with("node 1: a million events"));

    // A circuit without a solution: the one of tests/fake gives up above 1000 V.
    let mut spare = d.clone();
    let power = d.part_by_path("power").unwrap();
    spare.parts[power].elements[0].params.insert("volts".into(), 2000.0);
    let stimuli = &mut spare.defs[d.parts[power].def].stimuli;
    stimuli[0].default.value = 2000.0;
    let mut s = open(&spare, &image);
    let e = refused(s.run_until(1e-3));
    assert_eq!((e.code.as_str(), e.message.as_str()), ("S020", "no solution for `VDD`"));
    // The answer to every question from now on, whatever is tried.
    assert_eq!(refused(s.stimulus(None, d.part_by_path("key").unwrap(), "pressed", 1.0, 0.0)), e);
    assert_eq!(refused(s.run_until(2e-3)), e);
    assert_eq!(refused(s.report()), e);
    assert_eq!(refused(s.run_until(3e-3)), e);
    s.restore(&kept).unwrap();
    // The next dead end has a reason of its own.
    s.stimulus(None, d.part_by_path("rogue").unwrap(), "mood", 2.0, 0.0).unwrap();
    assert_eq!(refused(s.run_until(5e-3)).code, "S023");
    s.restore(&kept).unwrap();
    let sc = fake::scenario(&d, "quiet");
    assert!(run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap().passed);
}

/// As much work as somebody has patience for.
#[test]
fn a_device_that_takes_too_long() {
    let (d, image) = den();
    let rogue = d.part_by_path("rogue").unwrap();
    let mut s = open(&d, &image);
    s.run_until(1e-3).unwrap();
    let kept = s.snapshot().unwrap();
    // It has an event of its own every microsecond, each worth four units.
    let busy = |s: &mut Session, until: f64| {
        s.restore(&kept).unwrap();
        s.stimulus(None, rogue, "mood", 25.0, 0.0).unwrap();
        s.run_until(until)
    };
    busy(&mut s, 21e-3).unwrap();
    let pace = s.pace().unwrap();
    assert!((4e6..4.4e6).contains(&pace), "{pace}");

    s.allow(2e4, 0.0).unwrap();
    let e = refused(busy(&mut s, 21e-3));
    assert!(e.code == "S023" && e.message.starts_with("this takes too long: 0.005"), "{e:?}");
    assert!(e.message.ends_with("and `rogue` wants to be woken again"), "{e:?}");
    // It stays like that, and the way back is open. How a run is cut into pieces changes nothing.
    assert_eq!(refused(s.run_until(30e-3)), e);
    s.restore(&kept).unwrap();
    s.stimulus(None, rogue, "mood", 25.0, 0.0).unwrap();
    s.run_until(4e-3).unwrap();
    assert_eq!(refused(s.run_until(21e-3)), e);

    assert_eq!(refused(s.allow(1e9, 0.0)), e);

    // More is allowed as time goes on.
    s.restore(&kept).unwrap();
    s.allow(100.0, 4.4e6).unwrap();
    busy(&mut s, 21e-3).unwrap();
    s.allow(100.0, 4e6).unwrap();
    assert_eq!(refused(busy(&mut s, 21e-3)).code, "S023");
    // Others are not held up.
    s.restore(&kept).unwrap();
    s.run_until(21e-3).unwrap();
    assert_eq!(refused(s.allow(f64::NAN, 0.0)).code, "S022");
}

#[test]
fn killed_from_outside() {
    let (d, image) = den();
    let mut s = open(&d, &image);
    s.run_until(1e-3).unwrap();
    assert!(Command::new("kill").args(["-9", &s.process().unwrap().to_string()]).status().unwrap().success());
    let e = refused(s.run_until(2e-3));
    assert_eq!((e.code.as_str(), e.message.as_str()), ("S021", "the simulation died (signal 9)"));
    assert!(e.help.as_ref().unwrap().contains("memory ran out"));
    assert_eq!(refused(s.volts(0, 0)), e);

    // In the middle of a long run.
    let mut s = open(&d, &image);
    let process = s.process().unwrap().to_string();
    let killer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        Command::new("kill").args(["-9", &process]).status().unwrap()
    });
    let e = refused(s.run_until(1e6));
    assert_eq!(e.message, "the simulation died (signal 9)");
    killer.join().unwrap();
}

#[test]
fn a_session_leaves_nobody_behind() {
    let (d, image) = den();
    let s = open(&d, &image);
    let entry = PathBuf::from(format!("/proc/{}", s.process().unwrap()));
    assert!(entry.exists());
    drop(s);
    assert!(!entry.exists());
    // Nor does a program that was killed itself: the end of the socket is enough.
    let (mut raw, _) = Raw::open(&image);
    raw.wire = UnixStream::pair().unwrap().0;
    let start = Instant::now();
    while raw.child.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(60), "it lives on");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A program that is not an image.
fn impostor(name: &str, script: &str) -> Image {
    let exe = fake::own_file(name);
    std::fs::write(&exe, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&exe, PermissionsExt::from_mode(0o755)).unwrap();
    Image { exe, hash: name.into(), answers: None, programs: Vec::new() }
}

#[test]
fn programs_that_are_no_image() {
    let (d, _) = den();
    let brief = Tweaks { silence: SHORT, ..Tweaks::default() };
    let start = |image: &Image| refused(Session::start_with(image, &d, &ALONE, &brief));
    let is = |e: Diag, code: &str, text: &str| assert!(e.code == code && e.message.contains(text), "{e:?}");
    is(
        start(&Image { exe: "/no/such/file".into(), hash: String::new(), answers: None, programs: Vec::new() }),
        "S021",
        "cannot start `/no/such/file`",
    );
    is(
        start(&Image { exe: "/etc/passwd".into(), hash: String::new(), answers: None, programs: Vec::new() }),
        "S021",
        "cannot start `/etc/passwd`",
    );
    is(start(&impostor("gone", "exit 3")), "S021", "the simulation died (exit code 3)");
    is(start(&impostor("sorry", "echo 'no library here' >&2; exit 1")), "S021", "the simulation died: no library here");
    is(start(&impostor("silent", "exec sleep 100")), "S021", "the simulation has said nothing for 2 s");
    is(start(&impostor("chatter", "exec yes >&0")), "S021", "the simulation answered nonsense");
    is(start(&impostor("deaf", "exec 0<&-; exec sleep 100")), "S021", "the simulation hung up");
    // Greetings: length, kind, time, name, protocol, and then everything is 0.
    let greeting = |protocol: u32, length: u32| {
        let zeros = vec![0; length as usize - 9 - 10];
        let bytes = [&length.to_ne_bytes()[..], &[0; 9], b"nihilo", &protocol.to_ne_bytes(), &zeros].concat();
        let octal: String = bytes.iter().map(|b| format!("\\{b:03o}")).collect();
        format!("printf '{octal}' >&0; exec sleep 100")
    };
    is(start(&impostor("short", &greeting(1, 40))), "S021", "nonsense");
    is(start(&impostor("later", &greeting(24, 47))), "S022", "the image speaks protocol 24, not 23: build it again");
    is(start(&impostor("empty", &greeting(23, 47))), "S022", "the image was built from another design");
}

#[test]
fn another_design() {
    let (d, image) = den();
    let mut parts = d.clone();
    parts.parts.pop();
    let e = refused(Session::start(&image, &parts, &ALONE));
    assert_eq!((e.code.as_str(), e.message.as_str()), ("S022", "the image was built from another design"));

    // Whatever the tables of the image say.
    let part = |name: &str| d.part_by_path(name).unwrap();
    let (chip, key, term) = (part("chip"), part("key"), part("term"));
    let (of_chip, of_key) = (d.parts[chip].def, d.parts[key].def);
    type Change<'a> = (&'a str, &'a dyn Fn(&mut Design));
    let changes: [Change; 12] = [
        ("a name", &|d| d.parts[key].path.push('2')),
        ("a wire", &|d| d.parts[chip].pins.swap(0, 1)),
        ("a net more", &|d| d.nets.push(d.nets[0].clone())),
        ("the name of an element", &|d| d.parts[key].elements[0].name.push('2')),
        ("the kind of an element", &|d| d.parts[key].elements[0].kind = ElementKind::Capacitor),
        ("the ends of an element", &|d| d.parts[key].elements[0].nodes.reverse()),
        ("what follows a stimulus", &|d| d.parts[key].elements[0].bind.clear()),
        ("the name of a stimulus", &|d| d.defs[of_key].stimuli[0].name.push('2')),
        ("a parameter", &|d| d.parts[term].params.clear()),
        ("the kind of a pin", &|d| d.defs[of_chip].pins[0].kind = PinKind::OpenDrain),
        ("the behaviour", &|d| d.defs[of_chip].behavior = None),
        ("a port", &|d| d.defs[d.parts[term].def].ports.clear()),
    ];
    for (what, change) in changes {
        let mut other = d.clone();
        change(&mut other);
        assert_ne!(d, other, "{what}");
        let e = refused(Session::start(&image, &other, &ALONE));
        assert_eq!(e.message, "the image was built from another design", "{what}");
    }

    // The scenario of another one, or for other devices than there are.
    let mut s = open(&d, &image);
    let sc = fake::scenario(&d, "quiet");
    let (mut named, mut wired) = (d.clone(), d.clone());
    named.parts[key].path.push('2');
    wired.nets.pop();
    for other in [&parts, &named, &wired] {
        let e = refused(s.begin(other, sc, &RunOptions::default()));
        assert_eq!((e.code.as_str(), e.message.as_str()), ("S022", "the scenario belongs to another design than the session"));
    }
    let (mut two, mut chained) = (sc.clone(), sc.clone());
    two.nodes = 2;
    (chained.nodes, chained.chain) = (2, Some(term));
    let mut pair = Session::start(&image, &d, &SessionOptions { nodes: 2, ..ALONE }).unwrap();
    for (s, scenarios) in [(&mut s, [&two, &chained]), (&mut pair, [sc, &chained])] {
        for sc in scenarios {
            assert_eq!(refused(s.begin(&d, sc, &RunOptions::default())).code, "S022");
        }
    }
    pair.begin(&d, &two, &RunOptions::default()).unwrap();
}

#[test]
fn wrong_requests() {
    let (d, image) = den();
    let part = |name: &str| d.part_by_path(name).unwrap();
    let (parts, nets) = (d.parts.len(), d.nets.len());
    let vdd = d.nets.iter().position(|n| n.name == "VDD").unwrap();
    let source = Injection::Source { volts: 1.0, ohms: 1.0 };
    let mut s = open(&d, &image);
    s.run_until(1e-3).unwrap();
    let before = s.snapshot().unwrap();
    let wrong = |r: Result<(), Diag>, text: &str| {
        let e = r.err().unwrap_or_else(|| panic!("this should have been refused: {text}"));
        assert!(e.code == "S022" && e.message.contains(text), "{e:?}, not {text}");
    };

    wrong(s.finish().map(|_| ()), "no scenario has begun");
    for t in [0.5e-3, -1.0, f64::NAN, f64::INFINITY, 1e30, LONGEST + 4e3] {
        wrong(s.run_until(t), if t == 0.5e-3 { "is over; it is 0.001 s" } else { "is not a time" });
    }
    wrong(s.stimulus(Some(1), part("key"), "pressed", 1.0, 0.0), "there is no node 1");
    wrong(s.stimulus(None, parts, "pressed", 1.0, 0.0), "there is no part");
    wrong(s.stimulus(None, part("key"), "pressing", 1.0, 0.0), "`key` has no stimulus `pressing`");
    wrong(s.stimulus(None, part("chip"), "pressed", 1.0, 0.0), "`chip` has no stimulus");
    wrong(s.stimulus(None, part("key"), "pressed", 2.0, 0.0), "`key.pressed` goes from 0..1, not to 2");
    wrong(s.stimulus(None, part("key"), "pressed", f64::NAN, 0.0), "NaN");
    wrong(s.stimulus(None, part("key"), "pressed", 1.0, -1.0), "-1 s is no length of time");
    wrong(s.pulse(None, part("key"), "pressed", 1.0, f64::INFINITY), "inf s is no length of time");
    wrong(s.ambient(None, -300.0, 0.0), "an ambient of -300");
    wrong(s.ambient(None, f64::NAN, 0.0), "an ambient of NaN");
    wrong(s.ambient(None, 20.0, f64::NAN), "no length of time");
    wrong(s.send(None, part("chip"), b"x"), "`chip` is no terminal");
    wrong(s.send(None, usize::MAX, b"x"), "there is no part");
    wrong(s.send(Some(usize::MAX), part("term"), b"x"), "there is no node");
    wrong(s.param(None, part("key"), "contact", "colour", 1.0), "there is no `key.contact.colour`");
    wrong(s.param(None, part("key"), "nose", "ron", 1.0), "there is no `key.nose.ron`");
    wrong(s.param(None, part("key"), "contact", "ron", f64::INFINITY), "`key.contact.ron` of inf");
    wrong(s.param(None, part("key"), "contact", "ron", -5.0), "`key.contact.ron` cannot be -5");
    wrong(s.inject(None, nets, source), "there is no net");
    wrong(s.inject(None, d.ground, source), "the ground net cannot be touched");
    wrong(s.inject(None, vdd, Injection::Source { volts: f64::NAN, ohms: 1.0 }), "NaN");
    wrong(s.inject(None, vdd, Injection::Source { volts: 1.0, ohms: -1.0 }), "makes no sense");
    wrong(s.inject(None, vdd, Injection::Sine { offset: 0.0, amplitude: 1.0, hertz: 0.0, ohms: 1.0 }), "makes no sense");
    wrong(s.inject(None, vdd, Injection::Sine { offset: 0.0, amplitude: 1.0, hertz: 1e300, ohms: 1.0 }), "makes no sense");
    wrong(s.inject(None, vdd, Injection::Discharge { volts: 1.0, farads: 0.0, ohms: 1.0 }), "makes no sense");
    wrong(s.volts(1, vdd).map(|_| ()), "there is no node 1");
    wrong(s.volts(0, nets).map(|_| ()), "there is no net");
    wrong(s.hold_core(Some(9), true), "there is no node 9");

    let sc = fake::scenario(&d, "quiet");
    let mut begin = |change: &dyn Fn(&mut nihilo_ir::Scenario), o: RunOptions, text: &str| {
        let mut sc = sc.clone();
        change(&mut sc);
        wrong(s.begin(&d, &sc, &o), text);
    };
    let plain = RunOptions::default;
    begin(&|_| (), RunOptions { waves: vec![nets], frames_every: None, ..RunOptions::default() }, "there is no net");
    begin(&|_| (), RunOptions { waves: vec![], frames_every: Some(0.0), ..RunOptions::default() }, "a picture every 0 s");
    begin(&|sc| sc.duration = -1.0, plain(), "a scenario of -1 s");
    begin(&|sc| sc.duration = LONGEST + 4e3, plain(), "a scenario of 4004000 s");
    let slowly = Action::Ambient { celsius: 30.0, over: LONGEST + 4e3 };
    begin(&|sc| sc.steps[0].action = slowly.clone(), plain(), "4004000 s is no length of time");
    begin(&|sc| sc.steps[0].at = LONGEST + 4e3, plain(), "a step at 4004000 s");
    begin(&|sc| sc.ambient_c = f64::NAN, plain(), "an ambient of NaN");
    begin(&|sc| sc.steps[0].node = Some(3), plain(), "there is no node 3");
    begin(&|sc| sc.steps[0].at = f64::NAN, plain(), "a step at NaN s");
    let step = Step { at: 0.0, node: None, action: Action::Send { part: 0, bytes: vec![1] } };
    begin(&|sc| sc.steps.push(step.clone()), plain(), "is no terminal");
    let expect = |check: Expectation| {
        let e = Expect { node: None, check, text: "this".into(), origin: None };
        move |sc: &mut nihilo_ir::Scenario| sc.expects.push(e.clone())
    };
    let any = Range::new(0.0, 1.0);
    begin(&expect(Expectation::Volts { net: nets, range: any, from: 0.0, to: 1e-3 }), plain(), "there is no net");
    begin(&expect(Expectation::Volts { net: 0, range: any, from: 1e-3, to: 1e-3 }), plain(), "the window of `this` is empty");
    begin(&expect(Expectation::Pulses { net: 0, range: any, from: 0.0, to: 1.0 }), plain(), "1 s is not within the scenario");
    begin(&expect(Expectation::Amps { part: parts, range: any, from: 0.0, to: 1e-3 }), plain(), "there is no part");
    begin(&expect(Expectation::Lit { part: part("chip"), range: any, from: 0.0, by: None }), plain(), "`chip` is no display");
    let shows = |width, height, pixels: &[u8]| {
        let pixels = nihilo_ir::base64::encode(pixels);
        let picture = Box::new(nihilo_ir::Picture { file: "x.png".into(), width, height, pixels });
        expect(Expectation::Shows { part: part("sign"), picture, differ: any, from: 0.0, by: None })
    };
    begin(&shows(2, 2, &[0; 11]), plain(), "a picture of the wrong length");
    begin(&shows(0, 2, &[]), plain(), "no display has 0 x 2 points");
    begin(&shows(8192, 1, &[0; 3 * 8192]), plain(), "no display has 8192 x 1 points");
    begin(&expect(Expectation::Received { part: part("sign"), text: "x".into(), from: 0.0, by: 0.0 }), plain(), "`sign` is no terminal");
    begin(&expect(Expectation::NotReceived { part: part("term"), text: String::new(), from: 0.0, to: 0.0 }), plain(), "an empty text");
    let mut absent = sc.clone();
    expect(Expectation::Volts { net: nets, range: any, from: 0.0, to: 1e-3 })(&mut absent);
    let origin = sc.expects[0].origin.clone();
    absent.expects[1].origin = origin.clone();
    assert!(origin.is_some());
    let window = expect(Expectation::Volts { net: 0, range: any, from: 0.0, to: 1e-3 });
    begin(&|sc| (0..65).for_each(|_| window(sc)), plain(), "65 voltages are watched at a time; 64 are possible");

    assert_eq!(refused(s.begin(&d, &absent, &plain())).span, origin);

    // None of this has touched the device.
    assert_eq!(s.snapshot().unwrap().bytes().unwrap(), before.bytes().unwrap());
    assert!(run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap().passed);

    // The end of a scenario is like any other moment when it is over.
    let end = s.now();
    s.run_until(end).unwrap();
    s.run_until(end + 1e-3).unwrap();
    let e = refused(s.run_until(end));
    assert!(e.code == "S022" && e.message.contains("is over"), "{e:?}");

    for o in [SessionOptions { nodes: 0, ..ALONE }, SessionOptions { nodes: 65, ..ALONE }] {
        assert_eq!(refused(Session::start(&image, &d, &o)).code, "S022");
    }
    for (part, text) in [(part("chip"), "`chip` is no terminal"), (parts, "there is no part")] {
        let o = SessionOptions { nodes: 2, chain: Some(part), ..ALONE };
        wrong(Session::start(&image, &d, &o).map(|_| ()), text);
    }
}

/// Nothing happens in it, so that days take no time.
const STILL: &str = r#"
use test/button, test/display, world/bench-supply
device Still {
    net VDD 5V
    net GND ground
    sign: Sign
    sign.VDD -- VDD
    sign.VSS -- GND
    VDD -- key: Button -- GND
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
    }
}
scenario quiet for 1s { }
"#;

/// Who waits for a moment by comparing it with `now()` waits for ever for about one in eight of these.
#[test]
fn every_moment_comes() {
    let (d, image) = fake::bench(STILL, None);
    let mut s = open(&d, &image);
    let mut r = Random(5);
    let mut beyond = 0;
    for _ in 0..200 {
        s.run_until(s.now() + r.below(1 << 40) as f64 / 1e12).unwrap();
        let due = s.now() + 0.1;
        assert!(s.has_come(0.0) && s.has_come(s.now()) && !s.has_come(due) && !s.has_come(f64::INFINITY));
        s.run_until(due).unwrap();
        assert!(s.has_come(due), "{due} s never comes, it is {} s", s.now());
        beyond += usize::from(s.now() < due);
    }
    assert!(beyond > 0);
}

/// What Rust lets through is not too long for the clock of the runtime, whose sums of
/// two such times are times, too.
#[test]
fn the_longest_run() {
    let (d, image) = fake::bench(STILL, None);
    let mut s = open(&d, &image);
    let mut sc = fake::scenario(&d, "quiet").clone();
    // Sums of seconds miss a picosecond now and then, but neither the end of a scenario
    // nor the present.
    let mut r = Random(4);
    let mut missed = 0;
    // `run_scenario` would ask after every second, five million times in all.
    let through = |s: &mut Session, sc: &Scenario, o: &RunOptions| {
        s.begin(&d, sc, o).unwrap();
        s.run_until(s.now() + sc.duration).unwrap();
        s.finish().unwrap()
    };
    for _ in 0..200 {
        sc.duration = r.below(1 << 40) as f64 / 1e8;
        let check = Expectation::Volts { net: 0, range: Range::new(0.0, 5.0), from: 0.0, to: sc.duration };
        sc.expects = vec![Expect { node: None, check, text: "to the end".into(), origin: None }];
        let end = s.now() + sc.duration;
        let at = through(&mut s, &sc, &RunOptions::default()).checks[0].at;
        assert!((at.expect("the window closes with the scenario") - sc.duration).abs() < 5e-12);
        missed += (s.now() != end) as usize;
        s.begin(&d, &sc, &RunOptions::default()).unwrap();
        s.run_until(s.now()).unwrap();
    }
    assert!(missed > 0);

    let mut s = open(&d, &image);
    sc.expects.clear();
    let action = Action::Ambient { celsius: 30.0, over: LONGEST };
    (sc.duration, sc.steps) = (LONGEST, vec![Step { at: LONGEST, node: None, action }]);
    let options = RunOptions { waves: vec![], frames_every: Some(LONGEST), ..RunOptions::default() };
    assert_eq!(through(&mut s, &sc, &options).seconds, LONGEST);
    assert_eq!(refused(s.hold_core(None, true)).message, "there is no microcontroller");
    // Another one can begin, but not end.
    s.begin(&d, &sc, &options).unwrap();
    s.run_until(LONGEST).unwrap();
    assert_eq!(refused(run_scenario(&mut s, &d, &sc, &options)).code, "S022");
    assert_eq!(s.finish().unwrap().seconds, 0.0);
}

/// Whoever reads it meanwhile finds the one before or the one after.
#[test]
fn a_snapshot_file_is_never_half_there() {
    let (d, image) = den();
    let mut s = open(&d, &image);
    let file = fake::own_file("shared/a.snapshot");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let kept = s.snapshot().unwrap();
    kept.write(&file).unwrap();
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| (0..500).for_each(|_| kept.write(&file).unwrap()));
        }
        for _ in 0..1000 {
            assert_eq!(Snapshot::read(&file).unwrap().bytes().unwrap(), kept.bytes().unwrap());
        }
    });
    // A place where nothing can be put, and nothing is left behind anywhere.
    let e = refused(kept.write(file.parent().unwrap()));
    assert!(e.code == "T001" && e.message.starts_with("cannot write "), "{e:?}");
    let left: Vec<_> = std::fs::read_dir(file.parent().unwrap()).unwrap().map(|f| f.unwrap().file_name()).collect();
    assert_eq!(left, ["a.snapshot"]);
}

#[test]
fn snapshots_that_do_not_fit() {
    let (d, image) = den();
    let mut s = open(&d, &image);
    s.run_until(2e-3).unwrap();
    let kept = s.snapshot().unwrap();
    let mut two = Session::start(&image, &d, &SessionOptions { nodes: 2, ..ALONE }).unwrap();
    assert_eq!(refused(two.restore(&kept)).code, "S022");
    let (_, other) = fake::bench(DEVICE, Some(fake::program("idle", &[])));
    assert_eq!(refused(open(&d, &other).restore(&kept)).code, "S022");

    let file = fake::own_file("damaged.snapshot");
    assert_eq!(refused(kept.write(Path::new("/no/such/place"))).code, "T001");
    assert_eq!(refused(Snapshot::read(Path::new("/no/such/place"))).code, "T001");
    // Nothing is left of a file that cannot take its place.
    let taken = fake::own_file("a place").join("taken");
    std::fs::create_dir_all(&taken).unwrap();
    assert_eq!(refused(kept.write(&taken)).code, "T001");
    assert_eq!(std::fs::read_dir(taken.parent().unwrap()).unwrap().count(), 1);
    kept.write(&file).unwrap();
    let whole = std::fs::read(&file).unwrap();
    let mut r = Random(99);
    for i in 0..200 {
        let mut damaged = whole.clone();
        match i % 3 {
            0 => damaged.truncate(r.below(whole.len() as u64) as usize),
            1 => damaged[r.below(whole.len() as u64) as usize] ^= 1 << r.below(8),
            _ => damaged.push(0),
        }
        std::fs::write(&file, &damaged).unwrap();
        assert_eq!(refused(Snapshot::read(&file)).code, "S022");
    }
    // Whole, but of another version of the format.
    let mut other = whole[..whole.len() - 32].to_vec();
    other[7] += 1;
    other.extend(Sha256::digest(&other));
    std::fs::write(&file, &other).unwrap();
    assert_eq!(refused(Snapshot::read(&file)).code, "S022");
    std::fs::write(&file, &whole).unwrap();
    s.restore(&Snapshot::read(&file).unwrap()).unwrap();
}

/// What a session was started with goes with the snapshot.
#[test]
fn a_snapshot_brings_its_options() {
    let (d, image) = den();
    let chain = d.part_by_path("term");
    let mut sc = fake::scenario(&d, "quiet").clone();
    (sc.nodes, sc.chain) = (2, chain);
    let plain = RunOptions::default;
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Exact, nodes: 2, chain }).unwrap();
    s.begin(&d, &sc, &plain()).unwrap();
    s.run_until(5e-3).unwrap();
    let kept = s.snapshot().unwrap();
    s.run_until(sc.duration).unwrap();
    let whole = s.finish().unwrap();
    let file = fake::own_file("options.snapshot");
    kept.write(&file).unwrap();
    for snapshot in [kept, Snapshot::read(&file).unwrap()] {
        let mut s = Session::start(&image, &d, &SessionOptions { nodes: 2, ..ALONE }).unwrap();
        s.restore(&snapshot).unwrap();
        s.run_until(sc.duration).unwrap();
        let r = s.finish().unwrap();
        assert_eq!((r.fidelity, &r.scenario, &r.checks, &r.nodes), (Fidelity::Exact, &whole.scenario, &whole.checks, &whole.nodes));
        // Only a session with this chain takes the scenario.
        s.begin(&d, &sc, &plain()).unwrap();
    }
}

/// The server without the client that keeps to the rules.
struct Raw {
    child: std::process::Child,
    wire: UnixStream,
}

impl Raw {
    /// With a request to start that fits what the greeting says: all values are 0.
    fn open(image: &Image) -> (Raw, Vec<u8>) {
        let (wire, its) = UnixStream::pair().unwrap();
        wire.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        let mut command = Command::new(&image.exe);
        let child = command.stdin(OwnedFd::from(its)).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
        let mut raw = Raw { child, wire };
        let (answer, _, greeting) = raw.answer().unwrap();
        assert_eq!((answer, &greeting[..6]), (0, &b"nihilo"[..]));
        let number = |at: usize| u32::from_ne_bytes(greeting[at..at + 4].try_into().unwrap());
        let sizes = 14 + number(10) as usize;
        let values = number(sizes) + number(sizes + 4) + number(sizes + 8);
        let mut start = vec![0u8];
        start.extend(1u32.to_ne_bytes());
        start.extend((-1i32).to_ne_bytes());
        start.extend([0, 0]);
        start.extend(1u32.to_ne_bytes());
        start.extend(8u32.to_ne_bytes());
        start.resize(start.len() + 8 * (1 + values as usize), 0);
        (raw, start)
    }

    /// Kind, present time and content; None: it has gone.
    fn answer(&mut self) -> Option<(u8, u64, Vec<u8>)> {
        loop {
            let mut head = [0; 13];
            self.wire.read_exact(&mut head).ok()?;
            let mut body = vec![0; u32::from_ne_bytes(head[..4].try_into().unwrap()) as usize - 9];
            self.wire.read_exact(&mut body).ok()?;
            if head[4] != 1 {
                return Some((head[4], u64::from_ne_bytes(head[5..].try_into().unwrap()), body));
            }
        }
    }

    fn ask(&mut self, kind: u8, payload: &[u8]) -> Option<(u8, u64, Vec<u8>)> {
        let mut message = (payload.len() as u32 + 1).to_ne_bytes().to_vec();
        message.push(kind);
        message.extend(payload);
        self.wire.write_all(&message).ok()?;
        self.answer()
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A story that goes back in time would stop the runtime in the middle of a run.
#[test]
fn stories_out_of_order() {
    let (_, image) = den();
    let (mut raw, blank) = Raw::open(&image);
    let mut cramped = blank.clone();
    cramped[11..15].fill(0);
    assert_eq!(raw.ask(0, &cramped).unwrap(), (2, 0, b"no room for recordings".to_vec()));
    assert_eq!(raw.ask(0, &blank).unwrap().0, 0);
    let begin = |steps: &[u64], windows: &[(u64, u64)]| {
        let mut w = [1_000_000u64.to_ne_bytes(), 25f64.to_ne_bytes(), [0; 8]].concat();
        // Readings of converters are not kept and are as they are, nothing says what a net may do, none is recorded, and nobody
        // looks at one.
        w.extend([0, 1]);
        w.extend([0; 4 + 4 + 4]);
        w.extend((steps.len() as u32).to_ne_bytes());
        for at in steps {
            // For all devices: an ambient of 0, at once.
            w.extend((-1i32).to_ne_bytes());
            w.extend(at.to_ne_bytes());
            w.push(2);
            w.extend([0; 4 + 8 + 8 + 4]);
        }
        w.extend((windows.len() as u32).to_ne_bytes());
        for (from, to) in windows {
            // Volts of net 0.
            w.extend((-1i32).to_ne_bytes());
            w.extend([0; 4]);
            w.push(2);
            w.extend([0; 4]);
            w.extend([from.to_ne_bytes(), to.to_ne_bytes()].concat());
            w.extend([0; 8 + 8 + 4]);
        }
        // No bodies and no loose things are put anywhere, and nothing is done to them.
        w.extend([0; 4 + 4 + 4]);
        w
    };
    let mut says = |request: Vec<u8>| {
        let (answer, _, body) = raw.ask(2, &request).unwrap();
        (answer, String::from_utf8(body).unwrap())
    };
    assert_eq!(says(begin(&[0, 5, 5], &[(5, 5), (0, 9)])), (0, String::new()));
    assert_eq!(says(begin(&[6, 5], &[])), (2, "steps that are not in the order of time".into()));
    assert_eq!(says(begin(&[], &[(6, 5)])), (2, "a window that ends before it begins".into()));
    // Beyond all clocks: a step, a window, the scenario, a run.
    let far = u64::MAX / 4 + 1;
    let beyond = || (2, "a time that no clock will show".to_string());
    assert_eq!(says(begin(&[far], &[])), beyond());
    assert_eq!(says(begin(&[], &[(0, far)])), beyond());
    // Readings may be asked for one step off, and no farther.
    for (byte, answer) in [(0, 0), (2, 0), (3, 2), (255, 2)] {
        let mut off = begin(&[], &[]);
        off[25] = byte;
        let words = if answer == 0 { "" } else { "readings more than one step off" };
        assert_eq!(says(off), (answer, words.into()), "{byte}");
    }
    let mut long = begin(&[], &[]);
    long[..8].copy_from_slice(&far.to_ne_bytes());
    assert_eq!(says(long), beyond());
    assert_eq!(raw.ask(1, &u64::MAX.to_ne_bytes()).unwrap(), (2, 0, beyond().1.into_bytes()));
    assert_eq!(raw.ask(1, &1_000_000u64.to_ne_bytes()).unwrap(), (0, 1_000_000, vec![]));
}

/// What requests of each kind are made of; numbers that make sense, with an index
/// off by a little now and then.
struct Forge<'r> {
    r: &'r mut Random,
    w: Vec<u8>,
    now: u64,
}

impl Forge<'_> {
    fn u8(&mut self, most: u64) {
        let v = self.r.below(most + 1) as u8;
        self.w.push(v);
    }
    fn index(&mut self) {
        let v = self.r.below(14) as i32 - 2;
        self.w.extend(v.to_ne_bytes());
    }
    fn node(&mut self) {
        let v = [-1, 0, 0, 0, 1, -7][self.r.below(6) as usize];
        self.w.extend(i32::to_ne_bytes(v));
    }
    fn time(&mut self, most: u64) {
        let v = self.r.below(most);
        self.w.extend(v.to_ne_bytes());
    }
    fn number(&mut self) {
        let v = *self.r.pick(&[0.0, 1.0, 5.0, 25.0, 1e3, 1e-9]);
        self.w.extend(f64::to_ne_bytes(v));
    }
    fn text(&mut self) {
        let length = self.r.below(6) as u32;
        self.w.extend(length.to_ne_bytes());
        (0..length).for_each(|_| self.u8(255));
    }
    fn step(&mut self) {
        self.u8(5);
        self.index();
        self.number();
        self.time(2_000_000_000);
        self.text();
    }
    fn count(&mut self) -> u32 {
        let v = self.r.below(4) as u32;
        self.w.extend(v.to_ne_bytes());
        v
    }
    fn request(&mut self, kind: u8, kept: &[u8], blank: &[u8]) {
        match kind {
            0 => self.w.extend(blank),
            1 => {
                let until = self.now + self.r.below(300_000_000);
                self.w.extend((until - self.now.min(self.r.below(2))).to_ne_bytes());
            }
            2 => {
                self.time(5_000_000_000);
                self.number();
                self.time(3_000_000_000);
                self.u8(2);
                self.u8(2);
                // No whole circuit bears ranges: one time in eight somebody asks for one all the same.
                let ranges = (self.r.below(8) == 0) as u32;
                self.w.extend(ranges.to_ne_bytes());
                (0..ranges).for_each(|_| {
                    self.index();
                    (0..3).for_each(|_| self.number());
                });
                (0..self.count()).for_each(|_| self.index());
                // One time in four a net that somebody looks at: often enough the request has to be a good one.
                let looked_at = (self.r.below(4) == 0) as u32;
                self.w.extend(looked_at.to_ne_bytes());
                (0..looked_at).for_each(|_| self.index());
                (0..self.count()).for_each(|_| {
                    self.node();
                    self.time(3_000_000_000);
                    self.step();
                });
                (0..self.count()).for_each(|_| {
                    self.node();
                    self.index();
                    self.u8(6);
                    self.index();
                    self.time(1_000_000_000);
                    self.time(3_000_000_000);
                    self.number();
                    self.number();
                    self.text();
                });
                // There are no bodies: one time in eight something is said about them all the same.
                for size in [4 + 8, 4 + 7 * 8, 8 + 8 + 1 + 4 + 8 + 48] {
                    let count = (self.r.below(8) == 0) as u32;
                    self.w.extend(count.to_ne_bytes());
                    (0..count * size).for_each(|_| self.u8(1));
                }
            }
            4 => {
                self.node();
                self.step();
            }
            5 => {
                self.node();
                self.index();
                self.u8(4);
                (0..5).for_each(|_| self.number());
            }
            6 => {
                self.node();
                self.u8(2);
            }
            7 => {
                self.node();
                self.index();
                self.u8(4);
            }
            8 => {
                self.node();
                self.index();
            }
            10 => self.w.extend(kept),
            _ => {}
        }
    }
}

/// Requests that no Session would send, wrong in length, order and numbers of
/// things. The process refuses them, says why, and lives on; with sanitizers, too.
#[test]
fn a_client_without_manners() {
    let p = fake::project(fake::EVERYTHING);
    let d = fake::compile(&p);
    let code = || Some(fake::program("chaos", &[]));
    pester(&fake::build(&p, &d, code()));
    fake::build_sanitized(&p, &d, code()).as_ref().map_or_else(|| println!("no gcc with sanitizers"), pester);
}

fn pester(image: &Image) {
    let mut r = Random(0xbad);
    let mut answers = [[0usize; 5]; 14];
    let mut troubles = std::collections::BTreeMap::new();
    for _ in 0..fake::rounds(20) {
        let (mut raw, blank) = Raw::open(image);
        let mut kept = Vec::new();
        let mut now = 0;
        for _ in 0..300 {
            let kind = r.below(14) as u8;
            let mut f = Forge { r: &mut r, w: Vec::new(), now };
            f.request(kind, &kept, &blank);
            let mut payload = f.w;
            match r.below(8) {
                0 => payload.truncate(r.below(payload.len() as u64 + 1) as usize),
                1 => payload.extend([0; 5].iter().take(1 + r.below(5) as usize)),
                _ => {}
            }
            let Some((answer, time, body)) = raw.ask(kind, &payload) else {
                let mut said = String::new();
                raw.child.stderr.take().unwrap().read_to_string(&mut said).unwrap();
                panic!("it is gone after request {kind} {payload:?}: {said}");
            };
            now = time;
            assert!(answer <= 4, "{answer}");
            assert!(answer < 2 || !body.is_empty(), "refused without a word");
            answers[kind as usize][answer as usize] += 1;
            if answer >= 3 {
                let text = String::from_utf8(body.clone()).unwrap();
                assert_eq!(*troubles.entry(text).or_insert(answer), answer, "the same trouble under another number");
            }
            if kind == 9 && answer == 0 {
                kept = body;
            }
        }
    }
    println!("done, busy, refused, unsolved, stuck: {answers:?}\n{troubles:#?}");
    assert!(answers[..13].iter().all(|a| a[0] >= 20 && a[2] >= 20), "{answers:?}");
}
