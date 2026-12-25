//! A driver that sleeps, is disabled or has latched a fault says why the motor stands still. The boards
//! are those of the packages' own tests, with a day on which somebody forgot something.

use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

mod cli;
use cli::Dir;

const REGISTRY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../registry");

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap).filter(|e| e.file_name() != "build") {
        let goal = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &goal);
        } else {
            std::fs::copy(entry.path(), goal).unwrap();
        }
    }
}

/// Every remark of this kind in a run of the package's test board.
fn remarks(package: &str, change: (&str, &str), scenario: &str) -> Vec<String> {
    // Tests run side by side, and more than one takes the board of a package.
    static RUNS: AtomicUsize = AtomicUsize::new(0);
    let dir = Dir::new(&format!("ignored-{}", RUNS.fetch_add(1, Ordering::Relaxed)));
    copy(&Path::new(REGISTRY).join(package).join("test"), &dir.0);
    let source = std::fs::read_to_string(dir.0.join("main.nhl")).unwrap();
    assert_eq!(source.matches(change.0).count().min(1), 1, "{}", change.0);
    let source = format!("{}\nscenario forgotten {scenario}\n", source.replacen(change.0, change.1, 1));
    std::fs::write(dir.0.join("main.nhl"), source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_nihilo"))
        .current_dir(&dir.0)
        .env("NIHILO_REGISTRY", REGISTRY)
        .args(["sim", "forgotten"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "{package}: {text}{}", String::from_utf8_lossy(&out.stderr));
    let ours = |l: &&str| l.contains("steps came within") || l.contains("have asked for current");
    text.lines().filter(ours).map(|l| l.trim().to_string()).collect()
}

/// Exactly these parts speak, once each, and with this reason.
fn say(package: &str, change: (&str, &str), scenario: &str, expected: &[(&str, &str)]) {
    let told = remarks(package, change, scenario);
    assert_eq!(told.len(), expected.len(), "{package}: {told:#?}");
    for (part, reason) in expected {
        let one = |l: &&String| l.contains(&format!("  {part}: ")) && l.contains(reason);
        assert_eq!(told.iter().filter(one).count(), 1, "{package}, {part}, {reason}: {told:#?}");
    }
}

const SAME: (&str, &str) = ("device", "device");

#[test]
fn steps_that_a_sleeping_driver_did_not_take_are_counted() {
    say(
        "motor-driver/stepper",
        ("drv8825.nSLEEP -- V33", "drv8825.nSLEEP -- GND"),
        "for 160ms {
            set supply24.volts 24V
            set supply33.volts 3.3V
            set steps.hertz 1kHz
            at 10ms set steps.to 40
        }",
        &[("drv8825", "40 steps came within 100 ms while it slept")],
    );
}

/// One step alone may be a pin that is put in its place.
#[test]
fn a_single_step_says_nothing() {
    say(
        "motor-driver/stepper",
        ("drv8825.nSLEEP -- V33", "drv8825.nSLEEP -- GND"),
        "for 160ms { set supply24.volts 24V\n set supply33.volts 3.3V\n at 10ms set steps.to 1 }",
        &[],
    );
}

#[test]
fn bridges_that_sleep_say_so() {
    say(
        "motor-driver/h-bridge",
        SAME,
        "for 150ms {
            set supply24.volts 24V
            set supply5.volts 5V
            set supply33.volts 3.3V
            set rilim.ohms 33k
            set h33a.one 40%
            at 90ms set h33b.one 100%
            set h37.two 100%
            set h70.one 100%
        }",
        &[("drv8833", "it sleeps"), ("drv8837", "it sleeps")],
    );
    say(
        "motor-driver/l298",
        SAME,
        "for 150ms {
            set motor.volts 24V
            set logic.volts 5V
            set shunt.ohms 0.5ohm
            set load.ohms 20ohm
            set coil.ohms 21ohm
            set hands.one 100%
        }",
        &[("ic", "Enable_A is low")],
    );
}

#[test]
fn silent_stepper_drivers_name_the_pin_or_the_register() {
    say(
        "motor-driver/trinamic",
        SAME,
        "for 160ms { set supply24.volts 24V\n set supply33.volts 3.3V\n set rest.volts 3.3V\n at 10ms set steps.to 9 }",
        &[("quiet", "9 steps came within 100 ms while its enable pin was high"), ("tmc2208", "its enable pin was high")],
    );
    // By the wire it can be told to run before anybody has set TOFF.
    say(
        "motor-driver/tmc5160",
        SAME,
        "for 130ms {
            set shunt-a.ohms 0.1
            set shunt-b.ohms 0.1
            set off.volts 0V
            set outside.volts 0V
            set bus.volts 3.3V
            set logic.volts 3.3V
            set motor.volts 24V over 200us
            at 3.5ms set spi.message 618475298591
            at 3.7ms set spi.message 712964636671
            at 3.85ms set spi.message 717259738432
            at 3.9ms set spi.message 687194767361
        }",
        &[("ic", "TOFF in CHOPCONF was 0")],
    );
}

#[test]
fn gate_drivers_name_the_pin_and_the_fault() {
    say(
        "gate-driver/drv8301",
        SAME,
        "for 130ms {
            set logic.volts 3.3V
            set stage.bench.volts 24V
            set stage.cmd.enable 0
            set stage.cmd.duty-a 50%
            set stage.cmd.duty-b 50%
            set stage.cmd.duty-c 50%
            set stage.cmd.run 1
            set pins.bench.volts 24V
            set pins.cmd.enable 1
            at 6ms set pins.cmd.run 1
            at 7ms set pins.source.closed 1
            at 7.5ms set pins.source.closed 0
        }",
        &[("stage.u", "EN_GATE is low"), ("pins.u", "an overcurrent is latched")],
    );
    say(
        "gate-driver/drv8701",
        SAME,
        "for 130ms {
            set stage.bench.volts 18V
            set stage.logic.volts 3.3V
            set stage.reference.volts 2.05V
            set stage.cmd.awake 0
            set stage.cmd.duty 30%
        }",
        &[("stage.u", "nSLEEP is low")],
    );
}
