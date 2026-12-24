//! The ESP32-C3 against Espressif's own emulator, which runs the true ROM: the same image says the
//! same on both. What the emulator lacks - the watchdog of the RTC, levels at pins, the time that a
//! byte takes, USB - is held against the manual by the scenarios of the two devices beside the package.

mod fake;

use nihilo_native::{RunOptions, run_scenario};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// `tools/setup.sh` puts it there.
const EMULATOR: &str = "/opt/nihilo-qemu-esp/bin/qemu-system-riscv32";
const TYPED: &str = "The quick brown fox\n";

/// What the serial port says until `done`, to somebody who answers `type` with TYPED.
fn emulated(image: &[u8]) -> String {
    let flash = fake::own_file("flash.bin");
    let mut bytes = image.to_vec();
    bytes.resize(4 << 20, 0xff);
    std::fs::write(&flash, bytes).unwrap();
    let mut command = Command::new(EMULATOR);
    // 8 ns for an instruction. While the core sleeps time leaps, so nothing depends on the host.
    command.args(["-M", "esp32c3", "-icount", "shift=3,sleep=off", "-display", "none", "-monitor", "none", "-serial", "stdio", "-drive"]);
    command.arg(format!("file={},if=mtd,format=raw", flash.display()));
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let (mut input, mut output) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
    let (send, bytes) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut some = [0; 256];
        while let Ok(n @ 1..) = output.read(&mut some) {
            let _ = send.send(some[..n].to_vec());
        }
    });
    let (mut said, mut typed, start) = (Vec::new(), false, Instant::now());
    let text = loop {
        if let Ok(more) = bytes.recv_timeout(Duration::from_millis(100)) {
            said.extend(more);
        }
        let text = String::from_utf8_lossy(&said).into_owned();
        if !typed && text.contains("type\r\n") {
            input.write_all(TYPED.as_bytes()).unwrap();
            typed = true;
        }
        if text.contains("done\r\n") || start.elapsed() > Duration::from_secs(60) {
            break text;
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    reader.join().unwrap();
    text
}

/// The board of the package's own test with another program and one scenario.
fn simulated(program: &str) -> (String, Vec<u8>) {
    let board = include_str!("../../../registry/mcu/esp32c3/test/main.nhl");
    let device = &board[..board.find("\nscenario ").unwrap()];
    let scenario = format!("\nscenario talks for 2s {{\n    at 1s send term {TYPED:?}\n    expect term \"done\" by 2s\n}}\n");
    let mut p = fake::project(&format!("{device}{scenario}"));
    p.root = fake::own_file("esp32c3");
    std::fs::create_dir_all(&p.root).unwrap();
    std::fs::write(p.root.join("start.c"), program).unwrap();
    p.manifest.device.firmware = vec!["start.c".into()];
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    let sc = fake::scenario(&d, "talks");
    let report = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
    let said = report.nodes[0].consoles["term"].clone();
    assert!(report.passed, "{said}\n{:#?} {:#?}", report.checks, fake::log(&report.nodes[0]));
    (said, nihilo_native::build_firmware(&p, &d).unwrap().pop().unwrap().image)
}

/// The mode of the start is another: nothing in the emulator pulls IO8 up.
fn comparable(said: &str) -> String {
    said.replace("boot:0xc ", "boot:0x8 ")
}

#[test]
fn starts_as_in_the_emulator() {
    let (ours, image) = simulated(include_str!("esp32c3/start.c"));
    for what in ["memory", "delay", "sleep", "idle", "clocks"] {
        assert!(ours.contains(&format!("{what} right\r\n")), "{ours}");
    }
    if !Path::new(EMULATOR).exists() {
        eprintln!("skipped: {EMULATOR} is not installed");
        return;
    }
    assert_eq!(comparable(&ours), emulated(&image));
}

/// Every scenario of a device in registry/mcu/esp32c3.
fn keeps_its_promises(device: &str) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/mcu/esp32c3").join(device);
    let mut p = fake::project(&std::fs::read_to_string(from.join("main.nhl")).unwrap());
    p.root = fake::own_file(device);
    std::fs::create_dir_all(&p.root).unwrap();
    std::fs::copy(from.join("main.c"), p.root.join("main.c")).unwrap();
    p.manifest.device.firmware = vec!["main.c".into()];
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    assert!(d.scenarios.len() > 5);
    for sc in &d.scenarios {
        let report = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        assert!(report.passed, "{device}, {}: {:#?} {:#?}", sc.name, report.checks, fake::log(&report.nodes[0]));
    }
}

#[test]
fn the_test_device_keeps_its_promises() {
    keeps_its_promises("test");
}

#[test]
fn the_serial_port_over_usb_keeps_its_promises() {
    keeps_its_promises("test-usb");
}
