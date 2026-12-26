//! `nihilo sim --live`, as a program sees it that knows nothing of Nihilo: a serial port.

mod cli;

use cli::Dir;
use serde_json::Value;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const EXAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel");
const MACHINE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/lever");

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

fn start(dir: &Path, args: &[&str]) -> Child {
    let mut c = Command::new(env!("CARGO_BIN_EXE_nihilo"));
    c.current_dir(dir).args(["--json", "sim"]).args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
}

/// One at a time, or they are slower than the clock on a small computer.
static ALONE: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    ALONE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Lines of a port as they come, with their time.
fn lines(mut port: File) -> Receiver<(Instant, String)> {
    let (say, hear) = channel();
    std::thread::spawn(move || {
        let (mut line, mut byte) = (Vec::new(), [0]);
        // At the end of the simulation the port is gone.
        while let Ok(1) = port.read(&mut byte) {
            if byte[0] != b'\n' {
                line.push(byte[0]);
            } else if say.send((Instant::now(), String::from_utf8_lossy(&std::mem::take(&mut line)).into_owned())).is_err() {
                return;
            }
        }
    });
    hear
}

fn wait_for(lines: &Receiver<(Instant, String)>, start: &str) -> Instant {
    let end = Instant::now() + Duration::from_secs(60);
    while let Ok((at, line)) = lines.recv_timeout(end.saturating_duration_since(Instant::now())) {
        if line.starts_with(start) {
            return at;
        }
    }
    panic!("no line begins with `{start}`");
}

fn port(dir: &Path) -> PathBuf {
    port_of(dir, "term")
}
fn port_of(dir: &Path, name: &str) -> PathBuf {
    let at = dir.join("build/live").join(name);
    let end = Instant::now() + Duration::from_secs(120);
    while !at.exists() {
        assert!(Instant::now() < end, "no port has come");
        std::thread::sleep(Duration::from_millis(10));
    }
    at
}

#[test]
fn a_program_talks_to_the_device() {
    let _alone = alone();
    let dir = Dir::new("live");
    copy(EXAMPLE.as_ref(), &dir.0);
    let child = start(&dir.0, &["--live=15"]);
    let at = port(&dir.0);
    let mut typing = OpenOptions::new().read(true).write(true).open(&at).unwrap();
    let heard = lines(typing.try_clone().unwrap());
    let first = wait_for(&heard, "T=");
    // It measures once a second, and a second of its clock is one of ours.
    let next = [(); 3].map(|()| wait_for(&heard, "T="));
    let took = (next[2] - first).as_secs_f64();
    assert!(took > 2.8, "three seconds of the device took {took} s");
    // Asked something, it answers.
    typing.write_all(b"version\n").unwrap();
    wait_for(&heard, "sentinel 0.1.0");
    // Raw: nothing that is typed comes back by itself, and no byte is changed on the way.
    let how = Command::new("stty").arg("-F").arg(&at).arg("-a").output().unwrap();
    let how = String::from_utf8(how.stdout).unwrap();
    assert!(how.contains("speed 115200 baud") && how.contains("-echo ") && how.contains("-opost"), "{how}");
    assert!(Command::new("stty").arg("-F").arg(&at).arg("9600").status().unwrap().success());

    let out = child.wait_with_output().unwrap();
    let told = String::from_utf8(out.stderr).unwrap();
    assert!(told.contains("to 9600 baud, but `term` runs at 115200"), "{told}");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true, "{v:#}");
    let pace = v["result"]["pace"].as_f64().unwrap();
    assert!(pace > 0.0 && pace < 1.01, "{v:#}");
    assert!(v["result"]["ports"]["term"].as_str().unwrap().ends_with("build/live/term"));
}

/// Who only listens, and who does nothing: the steps of a scenario come at their times.
#[test]
fn a_scenario_plays_live() {
    let _alone = alone();
    let dir = Dir::new("live-steps");
    copy(EXAMPLE.as_ref(), &dir.0);
    let child = start(&dir.0, &["too-hot", "--live=4"]);
    let heard = lines(File::open(port(&dir.0)).unwrap());
    wait_for(&heard, "ALARM");
    assert!(child.wait_with_output().unwrap().status.success());
}

/// The far end of the terminal at which one does what a scenario does.
struct Control {
    says: File,
    hears: Receiver<(Instant, String)>,
}

impl Control {
    fn of(dir: &Path) -> Control {
        let says = OpenOptions::new().read(true).write(true).open(port_of(dir, "control")).unwrap();
        Control { hears: lines(says.try_clone().unwrap()), says }
    }
    /// Seconds of the device.
    fn time(&mut self) -> f64 {
        self.ask("time")[0].strip_suffix(" s").unwrap().parse().unwrap()
    }
    fn pass(&mut self, seconds: f64) {
        let end = self.time() + seconds;
        while self.time() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    /// The answer can be lost: the terminal goes with the simulation.
    fn quit(&mut self) {
        self.says.write_all(b"quit\n").unwrap();
    }
    /// The answer to a line, the verdict last.
    fn ask(&mut self, line: &str) -> Vec<String> {
        self.says.write_all(format!("{line}\n").as_bytes()).unwrap();
        let mut out = Vec::new();
        loop {
            let (_, line) = self.hears.recv_timeout(Duration::from_secs(60)).expect("an answer");
            let last = line == "ok" || line.starts_with("error: ");
            out.push(line);
            if last {
                return out;
            }
        }
    }
}

/// Says something without being asked, and is no terminal: nobody can type into it.
const METER: &str = r#"
package "1.0.0"
brief "Reports"
part Meter {
    class harness
    brief "Reports"
    pin 1 GND ground
    stimulus report 0 0..9 "a number that it writes down"
    behavior "meter.c" { symbol meter }
}
"#;
const METER_C: &str = r#"
#include "nh_model.h"
static void changed(nh_part *p, void *state, int index, double value) {
    (void)state;
    (void)index;
    nh_console(p, 'n');
    nh_console(p, (uint8_t)('0' + (int)value));
    nh_console(p, '\n');
}
const nh_model meter = {.name = "meter", .state_size = 1, .stimulus = changed};
"#;

/// What a scenario writes, somebody writes while the device runs.
#[test]
fn a_hand_at_the_running_device() {
    let _alone = alone();
    let dir = Dir::new("live-control");
    copy(EXAMPLE.as_ref(), &dir.0);
    let package = dir.0.join("packages/world/meter");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::write(package.join("package.nhl"), METER).unwrap();
    std::fs::write(package.join("meter.c"), METER_C).unwrap();
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    let text = text.replace("use world/terminal", "use world/terminal\nuse world/meter");
    std::fs::write(&main, text.replace("term: Terminal(", "meter: Meter\n        meter.GND -- GND\n        term: Terminal(")).unwrap();
    let child = start(&dir.0, &["--live=100"]);
    let mut control = Control::of(&dir.0);
    let heard = lines(File::open(port(&dir.0)).unwrap());
    wait_for(&heard, "T=");

    let all = control.ask("list");
    assert!(all.iter().any(|l| l.starts_with("env.temperature ") && l.contains("25C")), "{all:#?}");
    assert_eq!(control.ask("set env.temperature 47C"), ["ok"]);
    let one = control.ask("list env");
    assert!(one[0].starts_with("env.temperature ") && one[0].contains("47C") && one.last().unwrap() == "ok", "{one:#?}");
    wait_for(&heard, "ALARM");
    assert_eq!(control.ask("press sw for 80ms"), ["ok"]);
    wait_for(&heard, "MUTED");
    assert_eq!(control.ask("send term \"version\\n\""), ["ok"]);
    wait_for(&heard, "sentinel 0.1.0");

    let refused = |answer: Vec<String>, why: &str| assert!(answer.len() == 1 && answer[0].contains(why), "{answer:?}");
    refused(control.ask("set env.temperature 4000C"), "temperature goes from");
    refused(control.ask("set env.temprature 40C"), "no stimulus `temprature`; it has temperature");
    refused(control.ask("hang env"), "expected a microcontroller");
    refused(control.ask("watch metre"), "did you mean `meter`?");
    refused(control.ask("expect term \"x\""), "error: ");
    refused(control.ask("set env.temperature ("), "error: ");

    assert_eq!(control.ask("set meter.report 3"), ["ok"]);
    assert_eq!(control.ask("watch meter"), ["ok"]);
    assert_eq!(control.ask("set meter.report 4"), ["ok"]);
    assert_eq!(control.hears.recv_timeout(Duration::from_secs(10)).unwrap().1, "n4");

    control.quit();
    let out = child.wait_with_output().unwrap();
    let told = String::from_utf8(out.stderr).unwrap();
    assert!(told.contains("`meter` reports something; `watch meter`") && told.contains("control: press sw for 80ms: ok"), "{told}");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["ok"] == true && v["result"]["control"].as_str().unwrap().ends_with("build/live/control"), "{v:#}");
}

/// A machine: the unit stands in front, and a cable can be pulled.
#[test]
fn a_hand_at_the_running_machine() {
    let _alone = alone();
    let dir = Dir::new("live-control-machine");
    copy(MACHINE.as_ref(), &dir.0);
    let child = start(&dir.0, &["--live=100"]);
    let mut control = Control::of(&dir.0);
    let heard = lines(File::open(port_of(&dir.0, "hub/term")).unwrap());
    let all = control.ask("list");
    assert!(all.iter().any(|l| l.starts_with("tip/touch.pressed ")) && !all.iter().any(|l| l.starts_with("lead")), "{all:#?}");
    // A button that is held while the chip starts is no press.
    control.pass(0.3);
    assert_eq!(control.ask("press tip/touch for 100ms"), ["ok"]);
    wait_for(&heard, "tip 7 touched");
    // Without its cable the lever is not heard, and after that it is.
    assert_eq!(control.ask("cut lead for 1s"), ["ok"]);
    assert_eq!(control.ask("press tip/touch for 100ms"), ["ok"]);
    control.pass(0.7);
    assert!(!heard.try_iter().any(|(_, line)| line.contains("touched")));
    control.pass(0.6);
    assert_eq!(control.ask("press tip/touch for 100ms"), ["ok"]);
    wait_for(&heard, "tip 7 touched");
    assert_eq!(control.ask("hang tip/mcu"), ["ok"]);
    assert_eq!(control.ask("press tip/touch for 100ms"), ["ok"]);
    control.pass(0.3);
    assert!(!heard.try_iter().any(|(_, line)| line.contains("touched")));
    let answer = control.ask("load pivot 1Nm");
    assert!(answer[0].contains("come from its scenario alone"), "{answer:?}");
    control.quit();
    assert!(child.wait_with_output().unwrap().status.success());
}

/// When a cable is whole again is a sum of seconds. At about one moment in eight this one lies above every time that the clock of
/// the simulation can show, by the last bit of the number, and there the device stood still for good while the terminal went on
/// answering.
#[test]
fn time_goes_on_after_every_cut() {
    let _alone = alone();
    let dir = Dir::new("live-control-cuts");
    copy(MACHINE.as_ref(), &dir.0);
    let mut child = start(&dir.0, &["--live=600"]);
    // It repeats there what it is asked, and would wait once nobody reads that.
    let mut told = child.stderr.take().unwrap();
    std::thread::spawn(move || std::io::copy(&mut told, &mut std::io::sink()));
    let mut control = Control::of(&dir.0);
    for n in 1..=40 {
        assert_eq!(control.ask("cut lead for 100ms"), ["ok"]);
        let (cut, begun) = (control.time(), Instant::now());
        while control.time() < cut + 0.11 {
            assert!(begun.elapsed() < Duration::from_secs(60), "after {n} cuts the device stands still, {} s", control.time());
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    control.quit();
    assert!(child.wait_with_output().unwrap().status.success());
}

/// Two boards, the cable between them and what falls on the switch of one, with the terminal of the other.
#[test]
fn a_machine_runs_live() {
    let _alone = alone();
    let dir = Dir::new("live-machine");
    copy(MACHINE.as_ref(), &dir.0);
    let child = start(&dir.0, &["touched", "--live=5"]);
    let heard = lines(File::open(port_of(&dir.0, "hub/term")).unwrap());
    wait_for(&heard, "tip 7 touched");
    let out = child.wait_with_output().unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true, "{v:#}");
    let (pace, seconds) = (v["result"]["pace"].as_f64().unwrap(), v["result"]["seconds"].as_f64().unwrap());
    assert!(pace < 1.01 && seconds > 0.4, "{v:#}");
    assert!(v["result"]["ports"]["hub/term"].as_str().unwrap().ends_with("build/live/hub/term"));
}

#[test]
fn what_cannot_run_live() {
    let dir = Dir::new("live-refused");
    copy(EXAMPLE.as_ref(), &dir.0);
    for args in [&["sim", "relay", "--live=1"][..], &["sim", "boot", "too-hot", "--live=1"]] {
        let v = cli::nihilo(&dir.0, args);
        assert_eq!((v["ok"].as_bool(), cli::codes(&v).contains(&"T002")), (Some(false), true), "{v:#}");
    }
}

/// Seconds that no clock can show are refused before anything is built.
#[test]
fn seconds_that_are_none() {
    let dir = Dir::new("live-seconds");
    for seconds in ["NaN", "inf", "0", "-1", "4000001", "soon"] {
        let v = cli::nihilo(&dir.0, &["sim", &format!("--live={seconds}")]);
        assert_eq!((cli::codes(&v), v["ok"].as_bool()), (vec!["E004"], Some(false)), "{seconds}: {v:#}");
    }
}
