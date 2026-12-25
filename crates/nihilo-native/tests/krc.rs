//! A finished product of somebody else as a witness: the firmware of the KRC actuator, as its author publishes it
//! (MIT), on our models of the STM32G431, the gate driver, the transistors, the encoder and the motor. Nothing
//! in them knows of it. `tools/krc-firmware.sh` fetches it; nothing of it is in this repository.

mod cpu;

use cpu::directory;
use nihilo_ir::Fidelity;
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, run_scenario};
use std::path::Path;

const IMAGE: &str = "/opt/nihilo-krc/KRC_Actuator.bin";
const HERE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/krc");
const DRIVER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../registry/gate-driver/drv8323/drv8323.c");

/// The scenario of main.nhl: the actuator finds its zero, then pushes with the torque that it is told.
#[test]
fn an_actuator_of_others_pushes_as_it_is_told() {
    if !Path::new(IMAGE).exists() {
        eprintln!("skipped: the firmware of the KRC actuator is not installed, see tools/krc-firmware.sh");
        return;
    }
    let dir = directory("krc");
    let bench = dir.join("packages/krc-bench");
    std::fs::create_dir_all(&bench).unwrap();
    for file in ["main.nhl", "packages/krc-bench/package.nhl", "packages/krc-bench/brake.c"] {
        std::fs::copy(format!("{HERE}/{file}"), dir.join(file)).unwrap();
    }
    std::fs::copy(DRIVER, bench.join("drv8323.c")).unwrap();
    std::fs::copy(IMAGE, dir.join("actuator.bin")).unwrap();
    let manifest = "[device]\nname = \"krc\"\nhardware = \"main.nhl\"\nfirmware = [\"actuator.bin\"]\n";
    std::fs::write(dir.join("nihilo.toml"), manifest).unwrap();

    let p = Project::load(&dir).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let compiled = compile(&p);
    let d = compiled.design.unwrap_or_else(|| panic!("{:#?}", compiled.diags.0));
    let firmware = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let image = build_with(&p, &d, firmware.as_ref()).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let sc = &d.scenarios[0];
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain }).unwrap();
    let report = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap_or_else(|e| panic!("{e:#?}"));
    assert!(report.checks.iter().all(|c| c.passed), "{:#?}", report.checks);
    // It answers each of the nine 101# frames, and says in 314# how many cycles its current loop has taken at most: were it
    // slower here than on the real chip, there would be no time left for the bus between one period of 6800 cycles and
    // the next.
    let said = &report.nodes[0].consoles["hub"];
    assert_eq!(said.lines().filter(|l| l.starts_with("201#")).count(), 9, "{said}");
    let last = said.lines().rfind(|l| l.starts_with("314#")).unwrap();
    let most = u32::from_str_radix(&last[12..16], 16).unwrap();
    assert!((3000..6800).contains(&most) && &last[16..18] == "00", "{last}");
    // The board holds INLA, INLB and INLC high for good, and the firmware chooses three inputs all the same: the
    // datasheet of the DRV8323 (8.3.1.1) forbids it, the real one bears it.
    let faults: Vec<_> = report.nodes[0].log.iter().filter(|l| l.fault).map(|l| l.text.as_str()).collect();
    assert_eq!(faults.len(), 1, "{faults:#?}");
    assert!(faults[0].starts_with("PWM_MODE changed while inputs are high"), "{faults:#?}");
}
