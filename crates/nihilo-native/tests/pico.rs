//! Programs that the SDK of the RP2350's maker builds, as it is, on our model of the chip: its start, its drivers and
//! its library for doubles are not our work. The SDK is not here. `NIHILO_PICO_SDK` names a checkout of
//! <https://github.com/raspberrypi/pico-sdk> (BSD 3-clause); 2.3.1 is known to work. It needs CMake, make and
//! arm-none-eabi-gcc with its libraries for C and C++ (`libstdc++-arm-none-eabi-newlib` on Debian).
//! `NIHILO_TINYUSB` names a checkout of <https://github.com/hathach/tinyusb> (MIT), by which the SDK does USB; commit
//! 2d09fd9b is known to work.

mod fake;

use nihilo_ir::SimReport;
use nihilo_native::{RunOptions, run_scenario};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

const HERE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/pico");
/// Rounds of numbers.h
const NUMBERS: u32 = 100_000;

const USB: &str = r##"
scenario echoes for 1.2s {
    expect pc "hello from " by 700ms
    at 700ms send pc "the quick brown fox jumps over the lazy dog, and then it does the same once more\n"
    expect pc "the quick brown fox jumps over the lazy dog, and then it does the same once more" by 800ms
    at 900ms send pc "#"
    expect pc "000 001 002 003" by 920ms
    expect pc "996 997 998 999 end" by 1.1s
}
scenario replugged for 2.6s {
    at 1s set pc.connected 0
    at 1.4s set pc.connected 1
    at 2.2s send pc "again and again\n"
    expect pc "again and again" by 2.5s
}
"##;

const PIO: &str = r##"
scenario runs for 30ms {
    at 0s set supply.volts 3.3V
    at 0s set hand.volts 0V
    at 0s set source.volts 0V
    expect term "converter 5aa4\r\nheard 43 \"Two machines talk to each other at 3 Mbaud.\", broken 1\r\ndone" by 29ms
    expect color lamp "#c80a03" from 12ms to 14ms
    expect color lamp "#010203" from 25ms to 29ms
    expect frequency TONE 999kHz..1001kHz from 13ms to 29ms
}
"##;

fn done(command: &mut Command) -> String {
    let out = command.output().unwrap_or_else(|e| panic!("{command:?}: {e}"));
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{command:?}\n{said}\n{}", String::from_utf8_lossy(&out.stderr));
    said
}

/// Where the programs lie. None if something is not installed.
static BUILT: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
    let Some(sdk) = std::env::var_os("NIHILO_PICO_SDK") else {
        eprintln!("NIHILO_PICO_SDK names no checkout of the SDK: its programs are not tried");
        return None;
    };
    for tool in ["cmake", "make", "arm-none-eabi-g++"] {
        if Command::new(tool).arg("--version").output().is_err() {
            eprintln!("{tool} is not installed: the SDK is not tried");
            return None;
        }
    }
    let to = Path::new(env!("CARGO_TARGET_TMPDIR")).join("pico");
    let _ = std::fs::remove_dir_all(&to);
    // Its picotool would be fetched, and only makes files for the boot over USB.
    let mut plan = Command::new("cmake");
    plan.args(["-G", "Unix Makefiles", "-DPICO_NO_PICOTOOL=1", &format!("-DNUMBERS={NUMBERS}"), "-S", HERE, "-B"]);
    plan.arg(&to).env("PICO_SDK_PATH", sdk);
    match std::env::var_os("NIHILO_TINYUSB") {
        Some(usb) => plan.env("PICO_TINYUSB_PATH", usb),
        None => plan.env_remove("PICO_TINYUSB_PATH"),
    };
    done(&mut plan);
    done(Command::new("cmake").args(["--build", to.to_str().unwrap(), "-j", "4"]));
    Some(to)
});

/// A scenario in which the program says `text`
fn says(text: &str, time: &str) -> String {
    format!(
        "\nscenario runs for {time} {{\n    at 0s set supply.volts 3.3V\n    at 0s set hand.volts 0V\n    \
         at 0s set source.volts 0V\n    expect term {text:?}\n}}\n"
    )
}

/// Runs `program` through `scenario`, or that of main.nhl.
fn run(program: &str, scenario: Option<&str>) -> Option<SimReport> {
    let built = BUILT.as_ref()?;
    let mut source = std::fs::read_to_string(Path::new(HERE).join("main.nhl")).unwrap();
    if let Some(scenario) = scenario {
        source.truncate(source.find("\nscenario ").unwrap());
        source += scenario;
    }
    let mut p = fake::project(&source);
    p.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/mcu/rp2350/test/packages"));
    p.root = built.clone();
    p.manifest.device.firmware = vec![format!("{program}.bin")];
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    let sc = fake::scenario(&d, "runs");
    let report = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
    for c in &report.checks {
        let node = &report.nodes[0];
        assert!(c.passed, "{program}: {} but {}\n{:#?}\n{:#?}", c.text, c.measured, node.consoles, fake::log(node));
    }
    Some(report)
}

fn passes(program: &str, scenario: Option<&str>) {
    if let Some(report) = run(program, scenario) {
        assert!(report.passed, "{program}: {:#?}", fake::log(&report.nodes[0]));
    }
}

/// Clocks, timers, the frequency counter, GPIO interrupts, PWM, the converter and the watchdog, by its drivers
#[test]
fn drivers() {
    passes("sdk", None);
}

/// The state machines of PIO, with programs of its assembler: a converter and a lamp hear what they do.
#[test]
fn pio() {
    passes("pio", Some(PIO));
}

/// The coprocessor for redundancy: what is true passes; what is not raises the NMI and stops the core.
#[test]
fn redundancy() {
    let says = says("status a500a500, canaries 11\r\ndelays right\r\nNMIs 1, went on 0\r\nstatus a500a500, canaries 11\r\n", "50ms");
    let Some(report) = run("redundancy", Some(&says)) else { return };
    let faults = fake::faults(&report.nodes[0]);
    assert!(faults.len() == 1 && faults[0].contains("rcp_iequal: the two differ"), "{faults:?}");
}

/// A serial port over USB by the driver of TinyUSB, on the board and at the computer of our own driver's test
#[test]
fn usb() {
    let Some(built) = BUILT.as_ref() else { return };
    if !built.join("usb.bin").exists() {
        eprintln!("NIHILO_TINYUSB names no checkout of TinyUSB: USB of the SDK is not tried");
        return;
    }
    let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/mcu/rp2350/test");
    let board = std::fs::read_to_string(package.join("usb/main.nhl")).unwrap();
    let mut p = fake::project(&(board[..board.find("\nscenario ").unwrap()].to_string() + USB));
    p.registry.add_dir(&package.join("packages"));
    p.root = built.clone();
    p.manifest.device.firmware = vec!["usb.bin".into()];
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    for sc in &d.scenarios {
        let report = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        assert!(report.passed, "{}: {:#?} {:#?}", sc.name, report.checks, fake::log(&report.nodes[0]));
    }
}

/// The unit for doubles, in the sequences of the SDK, comes to the numbers of this computer, bit for bit.
#[test]
fn doubles() {
    if BUILT.is_none() {
        return;
    }
    let own = Path::new(env!("CARGO_TARGET_TMPDIR")).join("pico_numbers");
    done(
        Command::new(std::env::var_os("NIHILO_CLANG").unwrap_or("clang".into()))
            .args(["-O2", "-ffp-contract=off", &format!("-DNUMBERS={NUMBERS}"), "-o"])
            .arg(&own)
            .args([&format!("{HERE}/here.c"), "-lm"]),
    );
    let wanted = done(&mut Command::new(own));
    passes("numbers", Some(&says(wanted.trim(), "1s")));
}

/// What the SDK itself asks of the unit. Each ends in `_exit`, which is a BKPT, so the core stops for good.
#[test]
fn its_own_tests() {
    for (name, time) in [("custom_double_funcs_test", "100ms"), ("pico_double_test", "3s")] {
        let Some(report) = run(name, Some(&says("PASSED", time))) else {
            return;
        };
        for fault in fake::faults(&report.nodes[0]) {
            assert!(fault.contains("BKPT") || fault.contains("locks up"), "{name}: {fault}");
        }
    }
}
