//! `nihilo dev`, as programs of others meet it: Python's `websockets`, a browser, and bare sockets.

mod cli;

use cli::Dir;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::channel;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const MACHINE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/lever");

/// One at a time, or they are slower than the clock on a small computer.
static ALONE: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    ALONE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let to = to.join(e.file_name());
        match e.file_type().unwrap().is_dir() {
            _ if e.file_name() == "build" => {}
            true => copy(&e.path(), &to),
            false => drop(std::fs::copy(e.path(), to).unwrap()),
        }
    }
}

struct Live(Child);

impl Drop for Live {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts it and waits until the device runs.
fn start(dir: &Path, args: &[&str]) -> (Live, String) {
    starts(Command::new(env!("CARGO_BIN_EXE_nihilo")), dir, args)
}

fn starts(mut c: Command, dir: &Path, args: &[&str]) -> (Live, String) {
    c.current_dir(dir).args(["--json", "dev"]).args(args).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut live = Live(c.spawn().unwrap());
    let (say, hear) = channel();
    let out = BufReader::new(live.0.stdout.take().unwrap());
    std::thread::spawn(move || out.lines().map_while(Result::ok).for_each(|line| drop(say.send(line))));
    let mut at = String::new();
    loop {
        let line = hear.recv_timeout(Duration::from_secs(300)).expect("it says what it does");
        let said: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"));
        match said["told"].as_str().unwrap() {
            "open" => at = said["wire"].as_str().unwrap().into(),
            "new" => break,
            "check" => assert_eq!(said["ok"], true, "{said}"),
            _ => {}
        }
    }
    assert_eq!(std::fs::read_to_string(dir.join("build/dev/wire")).unwrap(), at);
    (live, at)
}

/// Compiles what the device needs, however long that takes: whoever ends after some seconds would not come to run it on a slow machine.
fn built(dir: &Path) {
    drop(start(dir, &["--bare"]));
}

fn python() -> Option<String> {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    if Command::new(&python).args(["-c", "import websockets.sync.client"]).output().is_ok_and(|o| o.status.success()) {
        return Some(python);
    }
    println!("not tried: `{python}` has no websockets (NIHILO_PYTHON names another interpreter)");
    None
}

fn lever(name: &str) -> Dir {
    let dir = Dir::new(name);
    copy(Path::new(MACHINE), &dir.0);
    dir
}

fn runs(c: &mut Command) -> String {
    let out = c.env("PYTHONDONTWRITEBYTECODE", "1").output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{said}\n{}", String::from_utf8_lossy(&out.stderr));
    println!("{said}");
    said
}

fn script(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/dev").join(name)
}

/// A scenario is what it is in `nihilo sim`, and time can be halted.
#[test]
fn a_scenario_is_played() {
    let Some(python) = python() else { return };
    let _alone = alone();
    for how in [&["--bare", "--steps"][..], &["--bare"]] {
        let dir = lever("dev-story");
        let (_live, at) = start(&dir.0, how);
        runs(Command::new(&python).current_dir(&dir.0).arg(script("story.py")).args([&at, env!("CARGO_BIN_EXE_nihilo")]));
    }
}

/// The second one asks the first, and nothing that was saved before is missed.
#[test]
fn a_second_one_asks() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let dir = Dir::new("dev-ask");
    copy(&Path::new(MACHINE).join("tip"), &dir.0);
    let (_live, at) = start(&dir.0, &["--bare"]);
    runs(Command::new(python).current_dir(&dir.0).arg(script("ask.py")).args([&at, env!("CARGO_BIN_EXE_nihilo")]));
}

/// Whoever starts it in the background may have put what it says beside the source.
#[cfg(unix)]
#[test]
fn it_does_not_listen_to_itself() {
    let _alone = alone();
    let dir = Dir::new("dev-itself");
    copy(&Path::new(MACHINE).join("tip"), &dir.0);
    let out = std::fs::File::create(dir.0.join("said.txt")).unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_nihilo"));
    c.current_dir(&dir.0).args(["--json", "dev", "--bare"]).stderr(out.try_clone().unwrap()).stdout(out);
    let _live = Live(c.spawn().unwrap());
    // Whoever asks before this one is there would be the first.
    let begun = std::time::Instant::now();
    while !dir.0.join("build/dev/wire").exists() {
        assert!(begun.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(20));
    }
    let asks = || {
        let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(&dir.0).args(["--json", "dev"]).output().unwrap();
        serde_json::from_slice::<Value>(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
    };
    assert_eq!(asks()["ok"], true);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(asks()["round"], 1);
    assert!(std::fs::metadata(dir.0.join("said.txt")).unwrap().len() > 100);
}

/// An editor and a terminal begin at the same moment: one of them runs, whichever it is, and the other asks it.
#[test]
fn two_at_once() {
    let _alone = alone();
    let dir = Dir::new("dev-two");
    copy(&Path::new(MACHINE).join("tip"), &dir.0);
    for _ in 0..5 {
        let mut both = [0, 1].map(|_| {
            let mut c = Command::new(env!("CARGO_BIN_EXE_nihilo"));
            c.current_dir(&dir.0).args(["--json", "dev", "--bare"]).stderr(Stdio::null()).stdout(Stdio::null());
            Live(c.spawn().unwrap())
        });
        let begun = std::time::Instant::now();
        let ended = loop {
            let ended = both.each_mut().map(|b| b.0.try_wait().unwrap());
            if ended.iter().any(|e| e.is_some()) {
                break ended;
            }
            assert!(begun.elapsed() < Duration::from_secs(60), "both run");
            std::thread::sleep(Duration::from_millis(20));
        };
        let left: Vec<_> = ended.iter().flatten().collect();
        assert!(left.len() == 1 && left[0].success(), "{ended:?}");
    }
}

/// One that was killed has left its address behind, and nobody waits for it.
#[test]
fn nobody_is_there_any_more() {
    let _alone = alone();
    let dir = Dir::new("dev-gone");
    copy(&Path::new(MACHINE).join("tip"), &dir.0);
    let (live, first) = start(&dir.0, &["--bare"]);
    drop(live);
    assert_eq!(std::fs::read_to_string(dir.0.join("build/dev/wire")).unwrap(), first);
    let begun = std::time::Instant::now();
    let (_live, second) = start(&dir.0, &["--bare"]);
    assert!(first != second && begun.elapsed() < Duration::from_secs(60), "{:?}", begun.elapsed());
}

/// The same requests get the same answers as from `nihilo step`, to the last digit, whoever else looks on.
#[test]
fn by_steps_it_is_nihilo_step() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let dir = lever("dev-steps");
    let (_live, at) = start(&dir.0, &["--bare", "--steps"]);
    runs(Command::new(python).current_dir(&dir.0).arg(script("steps.py")).args([&at, env!("CARGO_BIN_EXE_nihilo")]));
}

#[test]
fn by_the_clock() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let dir = lever("dev-clock");
    let (_live, at) = start(&dir.0, &["--bare"]);
    runs(Command::new(python).current_dir(&dir.0).arg(script("clock.py")).arg(&at));
}

/// Who may come in, and frames that are cut, late, too long or none at all.
#[test]
fn the_door() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let dir = lever("dev-door");
    let (_live, at) = start(&dir.0, &["--bare"]);
    runs(Command::new(python).current_dir(&dir.0).arg(script("door.py")).arg(&at));
}

fn browser() -> bool {
    let ask = "process.exit(require('fs').existsSync(require('playwright').chromium.executablePath()) ? 0 : 1)";
    let there = Command::new("node").args(["-e", ask]).output().is_ok_and(|o| o.status.success());
    if !there {
        println!("not tried: node, Playwright or its Chromium is not installed");
    }
    there
}

/// From the wire's own address, from a file, and from another site, which is refused.
#[test]
fn a_browser_comes() {
    if !browser() {
        return;
    }
    let _alone = alone();
    let dir = lever("dev-browser");
    let (_live, at) = start(&dir.0, &["--bare"]);
    runs(Command::new("node").arg(script("browser.js")).arg(&at).arg(dir.0.join("guest.html")));
}

/// Save, and the page is another one.
#[test]
fn the_page_follows() {
    if !browser() {
        return;
    }
    let _alone = alone();
    let dir = Dir::new("dev-follow");
    copy(&Path::new(MACHINE).join("tip"), &dir.0);
    let (_live, at) = start(&dir.0, &[]);
    runs(Command::new("node").current_dir(&dir.0).arg(script("follow.js")).arg(&at));
}

/// A phone that has slept, or a network that fails for a moment: nobody has to load the page again.
#[test]
fn a_page_finds_back() {
    if !browser() {
        return;
    }
    let _alone = alone();
    let dir = Dir::new("dev-again");
    copy(&Path::new(MACHINE).join("tip"), &dir.0);
    let (_live, at) = start(&dir.0, &[]);
    runs(Command::new("node").current_dir(&dir.0).arg(script("again.js")).arg(&at));
}

/// The page is arranged by hand, and `view.toml` says how.
#[test]
fn the_page_is_arranged() {
    if !browser() {
        return;
    }
    let _alone = alone();
    let dir = Dir::new("dev-arrange");
    copy(&Path::new(MACHINE).join("tip"), &dir.0);
    let (_live, at) = start(&dir.0, &[]);
    runs(Command::new("node").current_dir(&dir.0).arg(script("arrange.js")).arg(&at));
}

/// What is wrong with a part stands at the part.
#[test]
fn a_mistake_is_marked_where_it_is() {
    if !browser() {
        return;
    }
    let _alone = alone();
    let dir = Dir::new("dev-marks");
    copy(&Path::new(MACHINE).join("tip"), &dir.0);
    let (_live, at) = start(&dir.0, &[]);
    runs(Command::new("node").current_dir(&dir.0).arg(script("marks.js")).arg(&at));
}

/// A machine without a simulation in its page shows the one behind the wire.
#[test]
fn a_machine_on_the_page() {
    if !browser() {
        return;
    }
    let _alone = alone();
    let dir = lever("dev-machine");
    let (_live, at) = start(&dir.0, &[]);
    runs(Command::new("node").current_dir(&dir.0).arg(script("lever.js")).arg(&at));
}

/// A display, and lamps with a chip of their own.
#[test]
fn what_it_shows_is_on_the_page() {
    if !browser() {
        return;
    }
    let _alone = alone();
    for (device, what) in [("sentinel", "display"), ("blind/light-bar", "lamps")] {
        let dir = Dir::new(&format!("dev-shows-{what}"));
        copy(&Path::new(MACHINE).join("..").join(device), &dir.0);
        let (_live, at) = start(&dir.0, &[]);
        runs(Command::new("node").current_dir(&dir.0).arg(script("shows.js")).args([&at, what]));
    }
}

#[test]
fn it_serves_a_page() {
    let _alone = alone();
    let dir = lever("dev-page");
    let (_live, at) = start(&dir.0, &[]);
    let (host, path) = at.strip_prefix("ws://").and_then(|a| a.strip_suffix("wire")).and_then(|a| a.split_once('/')).unwrap();
    let mut s = std::net::TcpStream::connect(host).unwrap();
    write!(s, "GET /{path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
    let mut said = Vec::new();
    s.read_to_end(&mut said).unwrap();
    // Either the one that waits or the one it waits for
    let said = String::from_utf8(said).unwrap();
    assert!(said.starts_with("HTTP/1.1 200 OK\r\n") && said.contains("<!DOCTYPE html>") && said.trim_end().ends_with('>'), "{said}");
}

/// The program that `nihilo explain dev` shows, as it stands there.
#[test]
fn the_program_in_the_guide_runs() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let guide = include_str!("../../../docs/DEV.md");
    let program = guide.split("```python\n").nth(1).unwrap().split("```").next().unwrap();
    let dir = lever("dev-guide");
    let (_live, _) = start(&dir.0, &["--bare"]);
    let said = runs(Command::new(python).current_dir(&dir.0).args(["-c", program]));
    let first = said.lines().next().unwrap();
    assert!(first.contains(" wall ") && first.contains("hub/term"), "{said}");
    assert!(said.contains("['angle pivot', 'speed pivot']") && said.contains("tip 7 touched"), "{said}");
    assert!(said.lines().filter(|l| l.contains(" s ")).count() >= 7, "{said}");
}

/// What `python/nihilo_gym` has for it.
#[test]
fn a_brain_in_python() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let dir = lever("dev-brain");
    let (_live, at) = start(&dir.0, &["--steps", "--bare"]);
    let mut c = Command::new(python);
    c.env("PYTHONPATH", Path::new(env!("CARGO_MANIFEST_DIR")).join("../../python"));
    runs(c.current_dir(&dir.0).arg(script("live.py")).args([&at, env!("CARGO_BIN_EXE_nihilo")]));
}

/// A program does not wait for ever for a machine that cannot be built.
#[test]
fn a_brain_hears_that_nothing_runs() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let dir = lever("dev-wrong");
    let main = dir.0.join("hw/main.nhl");
    let source = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, source.replacen("machine ", "nonsense\nmachine ", 1)).unwrap();
    let mut dev = Command::new(env!("CARGO_BIN_EXE_nihilo"));
    dev.current_dir(&dir.0).args(["--json", "dev", "--steps", "--bare"]).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut live = Live(dev.spawn().unwrap());
    let mut first = String::new();
    BufReader::new(live.0.stdout.take().unwrap()).read_line(&mut first).unwrap();
    let first: Value = serde_json::from_str(&first).unwrap();
    assert_eq!(first["told"], "open", "{first}");
    let at = first["wire"].as_str().unwrap();
    let program = "import sys\nfrom nihilo_gym import Live, NihiloError\ntry:\n    Live(address=sys.argv[1])\nexcept NihiloError as e:\n    assert 'nonsense' in str(e), e\nelse:\n    sys.exit('it runs')\nprint('ok')";
    let mut c = Command::new(python);
    c.env("PYTHONPATH", Path::new(env!("CARGO_MANIFEST_DIR")).join("../../python"));
    runs(c.current_dir(&dir.0).args(["-c", program, at]));
}

#[test]
fn what_a_device_shows() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let dir = Dir::new("dev-senses");
    copy(&Path::new(MACHINE).join("../sentinel"), &dir.0);
    let (_live, at) = start(&dir.0, &["--steps", "--bare"]);
    runs(Command::new(python).current_dir(&dir.0).arg(script("senses.py")).arg(&at));
}

/// A camera beside a lever and one on it.
fn filmed(name: &str) -> Dir {
    let dir = lever(name);
    let write = |file: &str, bytes: &[u8]| std::fs::write(dir.0.join(file), bytes).unwrap();
    std::fs::create_dir_all(dir.0.join("eye/hw")).unwrap();
    write("eye/nihilo.toml", b"[device]\nname = \"eye\"\nversion = \"0.1.0\"\nhardware = \"hw/main.nhl\"\n");
    write("eye/hw/main.nhl", b"use sensor/camera-module-3\ndevice Eye {\n    net GND ground\n    eye: Camera3\n}\n");
    let main = std::fs::read_to_string(dir.0.join("hw/main.nhl")).unwrap();
    let units = "    link post { box 40mm x 40mm x 800mm; material aluminium }
    joint foot from stand to post { fixed; at 300mm 500mm 0mm }
    aside: Eye { on stand at 0mm -500mm 160mm turn x -90deg; mass 4g }
    aboard: Eye { on arm at 0mm 6mm 100mm turn x -90deg; mass 4g }
    scene { friction 0.6; link shelf { box 200mm x 30mm x 20mm; at -300mm 500mm 300mm } }
";
    let main = main.replace("use tip\n", "use tip\nuse eye\n").replace("    cable lead", &format!("{units}    cable lead"));
    write("hw/main.nhl", main.replace("mass 1.2kg", "mass 20kg").as_bytes());
    dir
}

#[test]
fn what_cameras_see() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let dir = filmed("dev-cameras");
    let (_live, at) = start(&dir.0, &["--steps"]);
    runs(Command::new(python).current_dir(&dir.0).arg(script("cameras.py")).arg(&at));
}

#[test]
fn pictures_that_come_late() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let dir = filmed("dev-late");
    let (main, aside) = (dir.0.join("hw/main.nhl"), "aside: Eye { on stand at 0mm -500mm 160mm turn x -90deg; mass 4g }");
    let source = std::fs::read_to_string(&main).unwrap();
    let both = format!("{}\n    {}", aside.replace("mass 4g", "mass 4g; late 35ms"), aside.replace("aside", "twin"));
    assert!(source.contains(aside));
    std::fs::write(&main, source.replace(aside, &both)).unwrap();
    let (_live, at) = start(&dir.0, &["--steps"]);
    runs(Command::new(python).current_dir(&dir.0).arg(script("late.py")).arg(&at));
}

/// The light of the scene and that of a request, against the numbers of the package worked out in Python.
#[test]
fn pictures_in_little_light() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let dir = filmed("dev-light");
    let main = dir.0.join("hw/main.nhl");
    let source = std::fs::read_to_string(&main).unwrap();
    let lit = source.replacen("scene {", "scene { light 400lx;", 1);
    assert!(lit != source);
    std::fs::write(&main, lit).unwrap();
    let (_live, at) = start(&dir.0, &["--steps"]);
    runs(Command::new(python).current_dir(&dir.0).arg(script("light.py")).arg(&at));
}

#[test]
fn what_cameras_see_by_the_clock() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let dir = filmed("dev-glance");
    let (_live, at) = start(&dir.0, &[]);
    runs(Command::new(python).current_dir(&dir.0).arg(script("glance.py")).arg(&at));
}

/// The camera of examples/brain/look turns to the cup, and the guide shows its program as it is.
#[test]
fn a_brain_that_looks() {
    let example = Path::new(MACHINE).join("../brain/look");
    let program = std::fs::read_to_string(example.join("look.py")).unwrap();
    assert!(
        include_str!("../../../docs/DEV.md").contains(&format!("```python\n{program}```\n")),
        "docs/DEV.md has another program than look.py"
    );
    let Some(python) = python() else { return };
    let _alone = alone();
    let dir = Dir::new("dev-look");
    copy(&example, &dir.0.join("brain/look"));
    copy(&Path::new(MACHINE).join("../arm6/hub/alone/bench"), &dir.0.join("arm6/hub/alone/bench"));
    let look = dir.0.join("brain/look");
    let (_live, at) = start(&look, &["--steps"]);
    runs(Command::new(python).current_dir(&look).arg(script("follow_cup.py")).arg(&at));
}

/// A person sees what that camera sees.
#[test]
fn a_camera_on_the_page() {
    if !browser() {
        return;
    }
    let _alone = alone();
    let dir = Dir::new("dev-camera");
    copy(&Path::new(MACHINE).join("../brain/look"), &dir.0.join("brain/look"));
    copy(&Path::new(MACHINE).join("../arm6/hub/alone/bench"), &dir.0.join("arm6/hub/alone/bench"));
    let (_live, at) = start(&dir.0.join("brain/look"), &["--steps"]);
    // For somebody who wants to see it.
    runs(Command::new("node").arg(script("camera.js")).arg(&at).args(std::env::var_os("NIHILO_PICTURE")));
}

/// What is loose goes its own way, and a hand on the page takes it.
#[test]
fn a_cup_on_the_page() {
    if !browser() {
        return;
    }
    let _alone = alone();
    let dir = Dir::new("dev-cup");
    copy(&Path::new(MACHINE).join("../brain/look"), &dir.0.join("brain/look"));
    copy(&Path::new(MACHINE).join("../arm6/hub/alone/bench"), &dir.0.join("arm6/hub/alone/bench"));
    let source = dir.0.join("brain/look/hw/main.nhl");
    let text = std::fs::read_to_string(&source).unwrap();
    let (still, seen) = ("link cup { cylinder 60mm x 90mm; at 400mm 186mm 60mm }", "    expect eye sees cup from 0s\n");
    assert!(text.contains(still) && text.contains(seen));
    let loose = "link cup { cylinder 60mm x 90mm; mass 120g; loose at 400mm 186mm 60mm }
        link ball { box 40mm x 40mm x 40mm; mass 60g; loose at 500mm -50mm 60mm }
        link shelf { box 100mm x 200mm x 15mm; at 100mm 500mm 90mm turn z 30deg }";
    std::fs::write(&source, text.replace(still, loose).replace(seen, "")).unwrap();
    let (_live, at) = start(&dir.0.join("brain/look"), &["--steps"]);
    // For somebody who wants to see it.
    runs(Command::new("node").arg(script("cup.js")).arg(&at).args(std::env::var_os("NIHILO_PICTURE")));
}

#[test]
fn a_temperature() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let dir = Dir::new("dev-warmth");
    copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../nihilo-lab/tests/faults/thermistor-above"), &dir.0);
    let (_live, at) = start(&dir.0, &["--steps", "--bare"]);
    runs(Command::new(python).current_dir(&dir.0).arg(script("warmth.py")).arg(&at));
}

/// Somebody works on a board while it runs.
fn works_on(name: &str, args: &[&str], page: bool) {
    let Some(python) = python() else { return };
    let _alone = alone();
    let dir = Dir::new(name);
    copy(&Path::new(MACHINE).join("tip"), &dir.0);
    let (_live, at) = start(&dir.0, args);
    let mut c = Command::new(python);
    c.current_dir(&dir.0).arg(script("rounds.py")).args([&at, env!("CARGO_BIN_EXE_nihilo")]).args(page.then_some("page"));
    runs(&mut c);
}

#[test]
fn what_is_saved_is_there() {
    works_on("dev-rounds", &["--steps", "--bare"], false);
}

#[test]
fn what_is_saved_is_there_by_the_clock_and_on_the_page() {
    works_on("dev-rounds-clock", &[], true);
}

/// With a mistake in it from the start: it waits until that is gone.
#[test]
fn it_begins_with_a_mistake() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let dir = lever("dev-mistake");
    let main = dir.0.join("hw/main.nhl");
    let good = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, good.replace("link arm", "lnk arm")).unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_nihilo"));
    let _live = Live(c.current_dir(&dir.0).args(["dev", "--bare"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap());
    std::fs::write(dir.0.join("good"), good).unwrap();
    runs(Command::new(python).current_dir(&dir.0).arg(script("mistake.py")));
}

const BOARD: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../registry/firmware/live/test");

/// A board that comes, is looked at, goes and comes again.
#[cfg(unix)]
#[test]
fn a_board_on_a_cable() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let (dir, there) = (Dir::new("dev-board"), Dir::new("dev-board-there"));
    copy(Path::new(BOARD), &dir.0);
    copy(Path::new(BOARD), &there.0);
    let port = there.0.join("build/live/term");
    let (_live, at) = start(&dir.0, &["--bare", "--device", port.to_str().unwrap()]);
    runs(Command::new(python).current_dir(&dir.0).arg(script("board.py")).args([&at, env!("CARGO_BIN_EXE_nihilo")]).arg(&there.0));
}

/// Only with a hand on the button, and whatever ends that stops the board.
#[cfg(unix)]
#[test]
fn a_hand_on_the_button() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let (dir, there) = (Dir::new("dev-hand"), Dir::new("dev-hand-there"));
    copy(Path::new(BOARD), &dir.0);
    copy(Path::new(BOARD), &there.0);
    let port = there.0.join("late");
    let (live, at) = start(&dir.0, &["--bare", "--device", port.to_str().unwrap()]);
    runs(Command::new(python).current_dir(&dir.0).arg(script("hand.py")).args([&at, env!("CARGO_BIN_EXE_nihilo")]).arg(&there.0));
    drop(live);
    what_it_has_written(&dir.0);
}

/// The record of all that: a simulated board that is told the same does the same, two starts and every order; one with another resistor does not.
#[cfg(unix)]
fn what_it_has_written(dir: &Path) {
    let compare = |more: &[&str]| cli::nihilo(dir, &[&["compare", "build/dev/real/1.jsonl", "alone"], more].concat());
    std::fs::write(dir.join("tolerances.txt"), "volts* 1%\n").unwrap();
    let v = compare(&[]);
    let r = &v["result"];
    let all: Vec<&str> = r["real"].as_array().unwrap_or_else(|| panic!("{v:#}")).iter().map(|x| x["name"].as_str().unwrap()).collect();
    assert_eq!(all, ["left", "lit", "right", "volts V3V3", "volts VSENSE"]);
    let runs = r["runs"].as_array().unwrap();
    assert!(
        v["ok"] == true && runs.len() == 2 && runs.iter().all(|r| r["from_start"] == true) && runs[0]["orders"].as_u64() > Some(8),
        "{v:#}"
    );
    assert!(v["text"].as_str().is_none_or(|t| t.contains("nobody has measured it")) && r["measured"] == false, "{v:#}");

    // As if one order had never got there.
    let path = dir.join("build/dev/real/1.jsonl");
    let text = std::fs::read_to_string(&path).unwrap();
    let frame = |l: &str| l.split_once("\"sent\":\"").filter(|(_, s)| s.contains("4f")).map(|(_, s)| s.to_string());
    let first = text.lines().find_map(frame).unwrap();
    // Also if it was said again.
    let rest: Vec<&str> = text.lines().filter(|l| frame(l).as_ref() != Some(&first)).collect();
    std::fs::write(dir.join("build/dev/real/2.jsonl"), rest.join("\n") + "\n").unwrap();
    let v = cli::nihilo(dir, &["compare", "build/dev/real/2.jsonl", "alone"]);
    let wrong = |v: &serde_json::Value| -> Vec<String> {
        let all = v["result"]["real"].as_array().unwrap_or_else(|| panic!("{v:#}"));
        all.iter().filter(|x| x["agrees"] == false).map(|x| x["name"].as_str().unwrap().into()).collect()
    };
    assert_eq!(wrong(&v), ["lit"], "{v:#}");

    let source = dir.join("main.nhl");
    let bent = std::fs::read_to_string(&source).unwrap().replace("rbot: Res(10k)", "rbot: Res(9.1k)");
    std::fs::write(&source, bent).unwrap();
    let v = compare(&[]);
    assert_eq!(wrong(&v), ["volts VSENSE"], "{v:#}");
    let worst = &v["result"]["real"][4]["worst"];
    // 9.1 k below 10 k of 3.3 V.
    assert!((worst["simulated"].as_f64().unwrap() - 3.3 * 9.1 / 19.1).abs() < 0.02, "{v:#}");
}

/// What the README of `examples/truth/stm32f103-live` has people do, from the wires to the last line: the program goes through the cable into the RAM, runs there, its light obeys the button, and
/// the simulated board agrees with the record. The boot loader is played by boots.py, and the board behind it is simulated.
#[cfg(target_os = "linux")]
#[test]
fn a_board_that_gets_its_program_first() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let (dir, there) = (Dir::new("dev-load"), Dir::new("dev-load-there"));
    let board = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/truth/stm32f103-live");
    copy(&board, &dir.0);
    copy(&board, &there.0);
    built(&dir.0);
    let remembers = there.0.join("parity.so");
    runs(
        Command::new("clang").args(["-shared", "-fPIC", "-D_GNU_SOURCE", "-Wall", "-Werror", "-o"]).args([&remembers, &script("parity.c")]),
    );
    let port = there.0.join("port");
    let mut boots = Command::new(&python);
    boots.env("PYTHONDONTWRITEBYTECODE", "1").arg(script("boots.py")).arg(env!("CARGO_BIN_EXE_nihilo")).args([&there.0, &port]);
    let mut chip = Live(boots.spawn().unwrap());
    let since = Instant::now();
    while !port.exists() {
        assert!(since.elapsed() < Duration::from_secs(300) && chip.0.try_wait().unwrap().is_none(), "nobody has opened a port");
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut dev = Command::new(env!("CARGO_BIN_EXE_nihilo"));
    dev.env("LD_PRELOAD", &remembers).env("PARITY", there.0.join("parity"));
    let (live, at) = starts(dev, &dir.0, &["--bare", "--device", port.to_str().unwrap(), "--load"]);
    // The commands of AN3155 that it needs, and none that erases, writes a protection or takes one away.
    assert_eq!(std::fs::read_to_string(there.0.join("booted")).unwrap(), "00 02 31 11 21");
    runs(Command::new(&python).arg(script("shines.py")).arg(&at));
    agrees(live, &dir.0);
}

/// The same for `examples/truth/stm32g431-live`, whose program a debugger puts into the RAM. The command that people are to copy is run by OpenOCD itself, against a chip that probe.py plays.
#[cfg(unix)]
#[test]
fn a_board_with_a_debugger() {
    let Some(python) = python() else { return };
    if !Command::new("openocd").arg("--version").output().is_ok_and(|o| o.status.success()) {
        println!("not tried: there is no openocd");
        return;
    }
    let _alone = alone();
    let (dir, there) = (Dir::new("dev-probe"), Dir::new("dev-probe-there"));
    let board = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/truth/stm32g431-live");
    copy(&board, &dir.0);
    copy(&board, &there.0);
    let v = cli::nihilo(&dir.0, &["firmware"]);
    let image = &v["result"]["images"][0];
    let said = |name: &str| image[name].as_str().unwrap_or_else(|| panic!("{v:#}"));
    runs(Command::new(&python).arg(script("probe.py")).args([said("command"), said("file")]));
    let mut sim = Command::new(env!("CARGO_BIN_EXE_nihilo"));
    sim.current_dir(&there.0).args(["sim", "alone", "--live=600"]).stdout(Stdio::null()).stderr(Stdio::null());
    let _board = Live(sim.spawn().unwrap());
    let (live, at) = start(&dir.0, &["--bare", "--device", there.0.join("build/live/pc").to_str().unwrap()]);
    runs(Command::new(&python).arg(script("shines.py")).arg(&at));
    agrees(live, &dir.0);
}

/// The last step of such a README: `nihilo dev` is ended as people do it, and what the board has said is held against the simulated one, with the tolerances of the example.
#[cfg(unix)]
fn agrees(mut live: Live, dir: &Path) {
    runs(Command::new("kill").args(["-INT", &live.0.id().to_string()]));
    live.0.wait().unwrap();
    let v = cli::nihilo(dir, &["compare", "build/dev/real/1.jsonl"]);
    let all = v["result"]["real"].as_array().unwrap_or_else(|| panic!("{v:#}"));
    let names: Vec<_> = all.iter().map(|x| x["name"].as_str().unwrap()).collect();
    assert!(v["ok"] == true && names.contains(&"lit") && names.iter().any(|n| n.starts_with("volts ")), "{v:#}");
    assert!(all.iter().all(|x| x["rows"].as_u64() > Some(20) && x["agrees"] != false), "{v:#}");
    let orders: u64 = v["result"]["runs"].as_array().unwrap().iter().map(|r| r["orders"].as_u64().unwrap()).sum();
    assert!(orders >= 4, "{v:#}");
}

#[cfg(unix)]
#[test]
fn a_board_on_the_page() {
    if !browser() {
        return;
    }
    let _alone = alone();
    let (dir, there) = (Dir::new("dev-cable"), Dir::new("dev-cable-there"));
    copy(Path::new(BOARD), &dir.0);
    copy(Path::new(BOARD), &there.0);
    let port = there.0.join("late");
    let (_live, at) = start(&dir.0, &["--device", port.to_str().unwrap()]);
    let mut looks = Command::new("node");
    looks.arg(script("cable.js")).args([&at, env!("CARGO_BIN_EXE_nihilo")]).arg(&there.0);
    // For somebody who wants to see it.
    runs(looks.args(std::env::var_os("NIHILO_PICTURE")));
}

/// The first thing that moves, `examples/truth/rp2040-servo`, with one mouse and one keyboard. A simulated board that is told the same makes the same pulses.
#[cfg(unix)]
#[test]
fn a_servo_on_the_page() {
    if !browser() {
        return;
    }
    let _alone = alone();
    let (dir, there) = (Dir::new("dev-servo"), Dir::new("dev-servo-there"));
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/truth/rp2040-servo");
    copy(&from, &dir.0);
    copy(&from, &there.0);
    let port = there.0.join("build/live/pc");
    let (live, at) = start(&dir.0, &["--device", port.to_str().unwrap()]);
    let mut moves = Command::new("node");
    moves.arg(script("servo.js")).args([&at, env!("CARGO_BIN_EXE_nihilo")]).arg(&there.0);
    runs(moves.args(std::env::var_os("NIHILO_PICTURE")));
    drop(live);
    let v = cli::nihilo(&dir.0, &["compare", "build/dev/real/1.jsonl", "alone"]);
    let all = v["result"]["real"].as_array().unwrap_or_else(|| panic!("{v:#}"));
    assert!(v["ok"] == true && all.len() == 5 && all.iter().all(|x| x["rows"].as_u64() > Some(20)), "{v:#}");
}

/// The same through the simulated network, and a port of TCP of this computer: on every system.
#[test]
fn a_board_behind_a_radio() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let (dir, there) = (Dir::new("dev-radio"), Dir::new("dev-radio-there"));
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/radio/esp-at/test/live");
    copy(&from, &dir.0);
    copy(&from, &there.0);
    let mut plays = Command::new(env!("CARGO_BIN_EXE_nihilo"));
    plays.current_dir(&there.0).args(["sim", "alone", "--live=600"]).stdout(Stdio::null()).stderr(Stdio::null());
    let board = Live(plays.spawn().unwrap());
    let file = there.0.join("build/live/pc");
    let since = Instant::now();
    let port = loop {
        match std::fs::read_to_string(&file) {
            Ok(text) if !text.is_empty() => break text,
            _ => assert!(since.elapsed() < Duration::from_secs(300), "nobody has opened a port"),
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(port.starts_with("socket://127.0.0.1:"), "{port}");
    let page = browser();
    let (live, at) = start(&dir.0, &[&["--device", &port][..], if page { &[] } else { &["--bare"] }].concat());
    runs(Command::new(&python).current_dir(&dir.0).arg(script("radio.py")).args([&at, env!("CARGO_BIN_EXE_nihilo"), &port]));
    if page {
        runs(Command::new("node").arg(script("radio.js")).arg(&at).args(std::env::var_os("NIHILO_PICTURE")));
    }
    drop((live, board));

    // What it has written down: a simulated board in the same network says the same.
    std::fs::write(dir.0.join("tolerances.txt"), "volts* 1%\n").unwrap();
    let v = cli::nihilo(&dir.0, &["compare", "build/dev/real/1.jsonl", "alone"]);
    let all = v["result"]["real"].as_array().unwrap_or_else(|| panic!("{v:#}"));
    assert!(v["ok"] == true && all.len() == 3 && all.iter().all(|x| x["rows"].as_u64() > Some(20) && x["not_said"] == 0), "{v:#}");
}

#[cfg(unix)]
#[test]
fn programs_that_know_of_ports_only() {
    let Some(python) = python() else { return };
    let _alone = alone();
    let dir = Dir::new("dev-ports");
    copy(Path::new(BOARD), &dir.0);
    let (_live, at) = start(&dir.0, &["--bare", "--ports"]);
    runs(Command::new(python).current_dir(&dir.0).arg(script("ports.py")).args([&at, env!("CARGO_BIN_EXE_nihilo")]));
}

/// On every system, with no board: it is said once what to do, and the device runs all the same.
#[test]
fn a_port_that_is_not_there() {
    let _alone = alone();
    let dir = Dir::new("dev-port");
    copy(Path::new(BOARD), &dir.0);
    built(&dir.0);
    let port = if cfg!(windows) { "COM250" } else { "/dev/ttyNOBODY" };
    let out = Command::new(env!("CARGO_BIN_EXE_nihilo"))
        .current_dir(&dir.0)
        .args(["dev", "--bare", "--ports", "--for=10", "--device", port])
        .output();
    let out = out.unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    let line = format!("the board on {port}: the port {port} cannot be used: ");
    assert!(out.status.success() && said.matches(&line).count() == 1 && said.contains("tried again each second"), "{said}");
    assert!(said.contains("\n1  it runs, after "), "{said}");
    // The port of the simulated one is there on every system, and its name goes with it.
    assert!(said.matches("\n`term` is ").count() == 1 && !dir.0.join("build/live/term").exists(), "{said}");
}

/// It ends by itself, says how it went in the words of people, and leaves no address at which nobody is.
#[test]
fn it_ends_after_its_seconds() {
    let _alone = alone();
    let dir = lever("dev-ends");
    built(&dir.0);
    let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(&dir.0).args(["dev", "--bare", "--for=10"]).output();
    let said = String::from_utf8(out.unwrap().stderr).unwrap();
    assert!(
        said.contains("open http://127.0.0.1:") && said.contains("\n1  checked in ") && said.contains("\n1  it runs, after "),
        "{said}"
    );
    assert!(!dir.0.join("build/dev/wire").exists());
    let nothing = Dir::new("dev-nothing");
    let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(&nothing.0).arg("dev").output().unwrap();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("E001"));
}
