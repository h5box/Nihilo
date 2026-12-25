//! The released firmware of the ODrive v3.6, as it is, on a board of ours: a program that knows nothing of the simulator.
//! It is under the MIT licence and not here: tools/odrive-firmware.sh fetches it from the release `fw-v0.5.6` on
//! <https://github.com/odriverobotics/ODrive/releases>, or `NIHILO_ODRIVE` names its file `ODriveFirmware_v3.6-56V.elf`.

mod fake;

use nihilo_ir::{Design, SimReport};
use nihilo_native::{Image, RunOptions, run_scenario};
use sha2::{Digest, Sha256};
use std::process::Command;
use std::sync::LazyLock;

const SHA256: &str = "1a02ec5ef8472d17a52b207f64cda804392343a7b98b9f317eb713588444d5b9";

fn built() -> Option<(Design, Image)> {
    let Some(elf) = fake::fetched("NIHILO_ODRIVE", "/opt/nihilo-odrive/ODriveFirmware_v3.6-56V.elf") else {
        eprintln!("not tried: the firmware of the ODrive is not there, tools/odrive-firmware.sh fetches it");
        return None;
    };
    let objcopy = ["llvm-objcopy", "llvm-objcopy-18", "arm-none-eabi-objcopy"];
    let Some(objcopy) = objcopy.into_iter().find(|n| Command::new(n).arg("--version").output().is_ok()) else {
        eprintln!("llvm-objcopy is not installed: the ODrive is not tried");
        return None;
    };
    let bytes = std::fs::read(&elf).unwrap_or_else(|e| panic!("{}: {e}", elf.display()));
    let sum: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(sum, SHA256, "{} is another file", elf.display());
    let bin = fake::own_file("odrive.bin");
    let done = Command::new(objcopy).args(["-O", "binary"]).args([&elf, &bin]).output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let mut p = fake::project(include_str!("odrive/main.nhl"));
    p.root = bin.parent().unwrap().into();
    p.manifest.device.firmware = vec!["odrive.bin".into()];
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    Some((d, image))
}
static ODRIVE: LazyLock<Option<(Design, Image)>> = LazyLock::new(built);

fn runs(name: &str) -> Option<SimReport> {
    let (d, image) = ODRIVE.as_ref()?;
    let sc = fake::scenario(d, name);
    let report = run_scenario(&mut fake::start(image, d, sc), d, sc, &RunOptions::default()).unwrap();
    let node = &report.nodes[0];
    assert!(report.checks.iter().all(|c| c.passed), "{:#?} {:#?} {:#?}", report.checks, node.consoles, fake::log(node));
    assert!(report.passed, "{:#?}", fake::log(node));
    Some(report)
}

#[test]
fn it_answers_its_own_protocol() {
    runs("answers");
}

fn numbers(report: &SimReport) -> Vec<f64> {
    let said = report.nodes[0].consoles["pc"].lines().map(|l| l.parse().unwrap()).collect();
    println!("{said:?} {:?}", report.nodes[0].consoles["encoder"]);
    said
}

/// It finds out what the motor in the circuit is made of, at two voltages.
#[test]
#[ignore = "takes half an hour"]
fn it_measures_its_motor() {
    let mut ohms = Vec::new();
    for name in ["measures", "measures-at-half"] {
        let Some(report) = runs(name) else { return };
        let [amps, error, calibrated, r, henries] = numbers(&report)[..] else { panic!("other answers") };
        assert_eq!((error, calibrated), (0.0, 1.0));
        assert!((amps + 5.0).abs() < 0.1, "{amps} A");
        assert!((henries - 20e-6).abs() <= 1.5e-6, "{henries} H");
        ohms.push(r);
    }
    // 50 mohm of the winding, 1.4 of a transistor and 0.5 of a shunt.
    let known = 0.0519;
    assert!(ohms.iter().all(|r| (known..1.3 * known).contains(r)), "{ohms:?}");
    // What is too much depends on the supply: during the dead time of 20 / 168 MHz no transistor of a phase is on, at
    // 24 kHz. With the current out of one phase and half of it into each of two, 4/3 of what one loses is missing.
    let volts = (ohms[0] - ohms[1]) * 10.0;
    let dead = volts / 12.0 / (4.0 / 3.0 * 24e3);
    assert!((dead - 20.0 / 168e6).abs() < 30e-9, "{dead} s");
}

/// It learns how the encoder sits on the shaft, and keeps the speed that it is told.
#[test]
#[ignore = "takes a quarter of an hour"]
fn it_turns_its_motor() {
    let Some(report) = runs("turns") else { return };
    let [ready, state, error, speed] = numbers(&report)[..] else { panic!("other answers") };
    assert_eq!((ready, state, error), (1.0, 8.0, 0.0));
    let truth: Vec<f64> = report.nodes[0].consoles["encoder"].lines().map(|l| l.split(' ').nth(2).unwrap().parse().unwrap()).collect();
    assert_eq!(truth.len(), 2);
    assert!((speed - truth[0]).abs() < 0.03, "{speed} instead of {truth:?}");
    assert!(truth.iter().all(|v| (v - 1.5).abs() < 0.05), "{truth:?}");
}
