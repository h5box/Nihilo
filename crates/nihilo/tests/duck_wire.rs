//! `examples/duck` walked by a program of its own, over the wire of `nihilo dev`: the duck with its board, firmware, servos and bodies on one side, the
//! trained network on the other.

mod cli;

use cli::{Dir, copied};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// `nihilo dev` in a project; ends with the test.
struct Dev(Child);

impl Drop for Dev {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn python() -> Option<String> {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    if Command::new(&python).args(["-c", "import gymnasium, numpy, websockets.sync.client"]).output().is_ok_and(|o| o.status.success()) {
        return Some(python);
    }
    println!("not tried: `{python}` has no gymnasium, numpy or websockets (NIHILO_PYTHON names another interpreter)");
    None
}

/// What the program says of its walk of so many seconds, and the way.
fn walked(python: &str, duck: &Path, seconds: &str, args: &[&str]) -> (Value, String) {
    let walk = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/duck/computer/walk.py");
    let way = duck.join("way.csv");
    let mut c = Command::new(python);
    c.arg(walk).arg(duck).args(["--seconds", seconds, "--nihilo", env!("CARGO_BIN_EXE_nihilo"), "--way"]).arg(&way).args(args);
    let out = c.env("PYTHONDONTWRITEBYTECODE", "1").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let said = serde_json::from_slice(&out.stdout).unwrap();
    println!("{said}");
    (said, std::fs::read_to_string(way).unwrap())
}

fn over_the_wire(python: &str, duck: &Path, seconds: &str, args: &[&str]) -> (Value, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_nihilo"));
    let _dev = Dev(c.current_dir(duck).args(["dev", "--bare"]).args(args).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap());
    let wire = duck.join("build/dev/wire");
    for _ in 0..3000 {
        if std::fs::read_to_string(&wire).is_ok_and(|at| !at.is_empty()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    walked(python, duck, seconds, &["--wire"])
}

/// By steps it is the walk that `nihilo step` gives, to the last digit. By the clock nobody waits for the network, and it keeps on its feet all the same.
#[test]
fn a_network_walks_the_duck_over_the_wire() {
    let Some(python) = python() else { return };
    let dirs = ["brain-pipe", "brain-steps", "brain-clock"].map(Dir::new);
    let ducks: Vec<PathBuf> = dirs.iter().map(|d| copied(d, "duck")).collect();
    let [pipe, steps, clock] = std::thread::scope(|s| {
        let python = &python;
        let all = [
            s.spawn(|| walked(python, &ducks[0], "2", &[])),
            s.spawn(|| over_the_wire(python, &ducks[1], "2", &["--steps"])),
            s.spawn(|| over_the_wire(python, &ducks[2], "4", &[])),
        ];
        all.map(|t| t.join().unwrap())
    });
    assert_eq!(pipe, steps);
    let number = |v: &Value, name: &str| v[name].as_f64().unwrap_or_else(|| panic!("{name}: {v}"));
    // It is asked for 0.1 m/s and begins from rest. By the clock what it is told comes as late as the machine is busy, so there is a longer walk to see that
    // it gets on: in two seconds it came 0.044 m far on a busy one, and 0.116 m by steps.
    for ((said, _), most) in [(&pipe, 0.2), (&clock, 0.4)] {
        assert!(said["fell_after_s"].is_null() && said["answers_missing"] == 0, "{said}");
        assert!((0.05..most).contains(&number(said, "metres_ahead")) && number(said, "most_tilt_deg") < 15.0, "{said}");
    }
    assert!(pipe.0["pace"].is_null() && (0.0..=1.05).contains(&number(&clock.0, "pace")), "{}", clock.0);
}

/// A computer that is busy hears of the clock again after 0.4 s: the button was to be held for 0.1 s from 50 ms on, and is.
#[test]
fn a_button_is_held_however_late_it_is() {
    let Some(python) = python() else { return };
    let duck = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/duck/computer");
    let program = "
import walk

class Busy:
    at, told = 0.0, []
    def step(self, seconds, set=None, send=None):
        self.told.append((self.at, set.get('board/button.pressed')))
        self.at += 0.4
        joints = {name: {'angle': 0.0} for name in walk.NAMES}
        return {'seconds': self.at, 'base': {'at': [0, 0, 0], 'turn': [1, 0, 0, 0]}, 'joints': joints, 'heard': {}, 'log': []}
    def touch(self, block):
        pass

duck = walk.Duck(Busy(), 'board/zero', dict(walk.ON), list(walk.PRESSES), True, False)
while duck.ms < 3000:
    duck.go(5)
held = [(at, value) for at, value in Busy.told if value is not None]
assert [value for _, value in held] == [1, 0] and held[1][0] - held[0][0] >= 0.1, held
";
    let out = Command::new(&python).current_dir(duck).env("PYTHONDONTWRITEBYTECODE", "1").args(["-c", program]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}
