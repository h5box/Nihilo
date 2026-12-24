//! `nihilo sim --live`, as a program sees it that knows nothing of Nihilo: a serial port.

mod cli;

use cli::Dir;
use serde_json::Value;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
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
    let dir = Dir::new("live-steps");
    copy(EXAMPLE.as_ref(), &dir.0);
    let child = start(&dir.0, &["too-hot", "--live=4"]);
    let heard = lines(File::open(port(&dir.0)).unwrap());
    wait_for(&heard, "ALARM");
    assert!(child.wait_with_output().unwrap().status.success());
}

/// Two boards, the cable between them and what falls on the switch of one, with the terminal of the other.
#[test]
fn a_machine_runs_live() {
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
