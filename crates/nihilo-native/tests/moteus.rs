//! A finished product of somebody else as a witness: the firmware of the moteus motor controller, as its maker
//! publishes it (Apache-2.0), on our models of the STM32G474, the gate driver, the transistors, the encoder and the
//! motor. Nothing in them knows of it. `tools/moteus-firmware.sh` fetches it; nothing of it is in this repository.

mod cpu;

use cpu::directory;
use nihilo_ir::Fidelity;
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, run_scenario};
use std::path::Path;

const IMAGE: &str = "/opt/nihilo-moteus/moteus-fw.bin";
const HERE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/moteus");
const BRAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/krc/packages/krc-bench/brake.c");
const CHIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../registry/mcu/stm32");

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let there = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &there);
        } else {
            std::fs::copy(entry.path(), there).unwrap();
        }
    }
}

/// The controller has the STM32G474 with 512 KiB of flash, whose two banks follow each other. The package knows the
/// one with 128 KiB: what differs is these numbers.
fn with_more_flash(package: &Path) {
    let swap = |file: &str, pairs: [(&str, &str); 2]| {
        let mut text = std::fs::read_to_string(package.join(file)).unwrap();
        for (old, new) in pairs {
            assert_eq!(text.matches(old).count(), 1, "{old} in {file}");
            text = text.replace(old, new);
        }
        std::fs::write(package.join(file), text).unwrap();
    };
    swap("g474.c", [("FLASH_BYTES = 0x10000", "FLASH_BYTES = 0x80000"), ("FLASH_KIB = 128", "FLASH_KIB = 512")]);
    // The lines above and below are those of the G474 alone.
    let bank = "the model reaches it.\n        flash ";
    let alias = "of 0x20018000\n        window ";
    let of = |line: &str, kib: u32| format!("{line}{kib}KiB");
    swap("package.nhl", [(&of(bank, 64), &of(bank, 512)), (&of(alias, 64), &of(alias, 512))]);
}

/// Position, velocity in turns per second and torque in Nm of an answer to `1F 01`, if it is one without a fault.
fn told(line: &str) -> Option<[f32; 3]> {
    let hex = line.trim().strip_prefix("100##12F01")?;
    let bytes: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
    // 2D 0F: one more float, the code of the fault
    assert_eq!(bytes[12..18], [0x2d, 0x0f, 0, 0, 0, 0], "{line}");
    Some([0, 4, 8].map(|at| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())))
}

/// The scenario of main.nhl: told what its motor is, the controller turns it at a speed, then pushes with a torque.
#[test]
fn a_controller_of_others_turns_as_it_is_told() {
    if !Path::new(IMAGE).exists() {
        eprintln!("skipped: the firmware of the moteus controller is not installed, see tools/moteus-firmware.sh");
        return;
    }
    let dir = directory("moteus");
    copy(Path::new(HERE), &dir);
    std::fs::copy(BRAKE, dir.join("packages/moteus-bench/brake.c")).unwrap();
    let chip = dir.join("packages/mcu/stm32e");
    copy(Path::new(CHIP), &chip);
    with_more_flash(&chip);
    std::fs::copy(IMAGE, dir.join("moteus.bin")).unwrap();
    let manifest = "[device]\nname = \"moteus\"\nhardware = \"main.nhl\"\nfirmware = [\"moteus.bin\"]\n";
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

    // One answer to each command, from 80 ms on every 40 ms. Its own encoder tells it 5 turns in a second ...
    let said = &report.nodes[0].consoles["hub"];
    let told: Vec<_> = said.lines().filter_map(told).collect();
    assert_eq!(told.len(), 14, "{said}");
    let near = |what: f32, is: f32, by: f32| assert!((what - is).abs() < by, "{what} is not {is}: {told:#?}");
    told[4..8].iter().for_each(|t| near(t[1], 5.0, 0.4));
    near((told[7][0] - told[4][0]) / 0.12, 5.0, 0.3);
    // ... and it believes in the torque that it was told to make.
    told[9..11].iter().for_each(|t| near(t[2], 0.3, 0.01));
    told[12..].iter().for_each(|t| near(t[2], -0.3, 0.01));

    // What goes past the limits of RM0440, DS12288 and the sheets of driver and encoder; each was looked up there and
    // in the source of the firmware. Only the pause after a frame, TXP in FDCAN_CCCR, is what our model lacks.
    let faults: Vec<_> = report.nodes[0].log.iter().filter(|l| l.fault).map(|l| l.text.as_str()).collect();
    let known = [
        "PWR is used while its clock is off",
        "SYSCLK is 170 MHz, but range 1 normal mode",
        "restricted operation, clock stop, transmit pause",
        "SPI word of 0 bits",
        "the ADC runs at 85.00 MHz, but 0.14 to 60 MHz are allowed here (DS table 66)",
        "TIM5 is switched to centre-aligned mode while it runs",
        "ADC1 starts a conversion with ADC2 before ADRDY",
        "ADC2 is started, but its master ADC1 starts both",
        "a register of ADC1 is written while ADSTART is set",
        "channel 12 of ADC1 is a slow one and needs 6.5 clocks of sampling, not 29.4 ns (DS table 67)",
        "the clock runs at 10625 kHz",
    ];
    assert_eq!(faults.len(), known.len(), "{faults:#?}");
    faults.iter().zip(known).for_each(|(f, k)| assert!(f.contains(k), "{f} instead of {k}"));
}
