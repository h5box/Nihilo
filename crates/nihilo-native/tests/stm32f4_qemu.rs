//! One finished image on the STM32F405 of this repository, within a circuit, and on the two boards with
//! that chip which QEMU plays. All say the same.

mod cpu;
mod fake;

use cpu::{directory, referee, run};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

const SAYS: &str = "The quick brown fox jumps over the lazy dog\r";

/// The image, as an ELF file for QEMU and as the bytes of the flash.
fn plain() -> (std::path::PathBuf, Vec<u8>) {
    let dir = directory("stm32f4-plain");
    let (elf, bin) = (dir.join("plain.elf"), dir.join("plain.bin"));
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/stm32f4");
    let (source, script) = (own.join("plain.c"), format!("-Wl,-T,{}", own.join("plain.ld").display()));
    let core = ["--target=thumbv7em-none-eabihf", "-mcpu=cortex-m4", "-mfpu=fpv4-sp-d16"];
    let flags = ["-O2", "-ffreestanding", "-nostdlib", "-fuse-ld=lld", "-Wall", "-Wextra", "-Werror", "-ffp-contract=off"];
    let files = [&script, source.to_str().unwrap(), "-o", elf.to_str().unwrap()];
    run(&cpu::clang(), &[&core[..], &flags, &files].concat());
    let flat = [&script, "-Wl,--oformat=binary", source.to_str().unwrap(), "-o", bin.to_str().unwrap()];
    run(&cpu::clang(), &[&core[..], &flags, &flat].concat());
    (elf, std::fs::read(bin).unwrap())
}

/// Talks to the serial port of QEMU: types once the program has said "go".
fn on_qemu(qemu: &str, machine: &str, elf: &Path) -> String {
    let mut command = Command::new(qemu);
    command.args(["-M", machine, "-display", "none", "-monitor", "none", "-serial", "stdio", "-kernel"]).arg(elf);
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let (mut keys, mut out) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
    let (tell, told) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut said = String::new();
        let mut byte = [0];
        while !said.ends_with("end\r\n") && !said.ends_with("fault\r\n") && out.read(&mut byte).is_ok_and(|n| n == 1) {
            said.push(byte[0] as char);
            if said.ends_with("go\r\n") {
                keys.write_all(SAYS.as_bytes()).unwrap();
                keys.flush().unwrap();
            }
        }
        tell.send(()).unwrap();
        said
    });
    let in_time = told.recv_timeout(std::time::Duration::from_secs(60)).is_ok();
    child.kill().unwrap();
    child.wait().unwrap();
    let said = reader.join().unwrap();
    assert!(in_time, "{machine} hangs after\n{said}");
    said
}

const DEVICE: &str = "
use mcu/stm32f4
use passive
use world/bench-supply
use world/terminal
device Plain {
    net V3V3 3.3V
    net GND ground
    mcu: Stm32f405rg
    mcu.VBAT -- V3V3
    mcu.VDD_19 -- V3V3
    mcu.VDD_32 -- V3V3
    mcu.VDD_48 -- V3V3
    mcu.VDD_64 -- V3V3
    mcu.VDDA -- V3V3
    mcu.VSS_18 -- GND
    mcu.VSS_63 -- GND
    mcu.VSSA -- GND
    harness {
        supply: BenchSupply
        supply.P -- V3V3
        supply.N -- GND
        term: Terminal(115200baud)
        term.GND -- GND
        term.uart -- mcu.uart(serial, tx: PA9, rx: PA10)
    }
}
scenario runs for 700ms {
    at 0s set supply.volts 3.3V
    at 500ms send term \"The quick brown fox jumps over the lazy dog\\r\"
    expect term \"go\" by 490ms
    expect term \"end\" by 600ms
}
";

fn on_our_own(image: Vec<u8>) -> String {
    let mut p = fake::project(DEVICE);
    p.root = directory("stm32f4-ours");
    std::fs::write(p.root.join("plain.bin"), image).unwrap();
    p.manifest.device.firmware = vec!["plain.bin".into()];
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    let sc = fake::scenario(&d, "runs");
    let report = nihilo_native::run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &Default::default()).unwrap();
    let faults: Vec<_> = report.nodes[0].log.iter().filter(|l| l.fault).collect();
    let said = report.nodes[0].consoles.values().next().unwrap().clone();
    assert!(faults.is_empty() && report.passed, "{faults:?}\n{:?}\n{said}", report.checks);
    said
}

#[test]
fn one_image_on_three_boards() {
    let (elf, image) = plain();
    let ours = on_our_own(image);
    assert!(ours.lines().count() == 20 && ours.ends_with("end\r\n"), "{ours}");
    let Some(qemu) = referee(&["qemu-system-arm"]) else { return };
    for machine in ["olimex-stm32-h405", "netduinoplus2"] {
        assert_eq!(ours, on_qemu(&qemu, machine, &elf), "{machine}");
    }
}
