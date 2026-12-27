//! AM32 as a witness: a firmware for speed controllers that model aircraft fly with (GPL-3.0), built from its sources as they are
//! and played on our model of the STM32G431. It listens to the winding that no current flows in and turns the motor by
//! that. `tools/am32-firmware.sh` fetches it; nothing of it is in this repository.

mod cpu;

use cpu::{directory, referee, run};
use nihilo_ir::Fidelity;
use nihilo_lang::{Project, compile};
use nihilo_native::elf::{Elf, Segment};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, run_scenario};
use std::path::Path;

const SOURCES: &str = "/opt/nihilo-am32";
const FLASH: u32 = 0x0800_0000;
const HERE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/am32");

/// What an owner tells it of the motor and the receiver, by the place in the list of settings, version 4: both transistors of
/// a half bridge in turn, a frequency that follows the speed, 15 degrees ahead, 24 kHz, 300 rpm/V, 14 poles; pulses from 1.1
/// to 1.9 ms, which the stick does not teach it; no limit of the temperature and of the current. The rest is 0.
#[rustfmt::skip]
const SETTINGS: [(usize, u8); 27] = [
    (0, 1), (1, 4), (3, 2), (4, 22), (5, 160), (6, 1), (7, 1), (8, 10), (9, 100), (11, 100), (20, 1), (21, 1), (23, 26), (24, 24),
    (25, 100), (26, 7), (27, 14), (30, 5), (32, 175), (33, 75), (34, 126), (35, 50), (37, 50), (40, 5), (41, 10), (43, 141), (44, 102),
];
/// A melody of the owner's own would stand behind them: there is none, which erased flash says.
const MELODY: std::ops::Range<usize> = 48..192;

/// Builds the program by its own makefile, for the board that its authors call a reference. False if the compiler that they name is not there.
fn image(dir: &Path) -> bool {
    if referee(&["arm-none-eabi-gcc"]).is_none() {
        return false;
    }
    let (sources, built) = (dir.join("sources"), dir.join("built"));
    std::fs::create_dir_all(&built).unwrap();
    run("cp", &["-r", SOURCES, sources.to_str().unwrap()]);
    // A newer version of the compiler than theirs warns of an address below 4096, and they let no warning pass.
    let compiler = "CC=arm-none-eabi-gcc --param=min-pagesize=0";
    let place = format!("BIN_DIR={}", built.display());
    run("make", &["-C", sources.to_str().unwrap(), "ARM_SDK_PREFIX=arm-none-eabi-", compiler, &place, "REF_G431"]);
    let made = |extension: &str| {
        let mut files = std::fs::read_dir(&built).unwrap().map(|f| f.unwrap().path());
        files.find(|f| f.extension().is_some_and(|e| e == extension)).unwrap_or_else(|| panic!("no {extension}"))
    };
    let program = std::fs::read(made("bin")).unwrap();
    let elf = Elf::parse(&std::fs::read(made("elf")).unwrap()).unwrap();
    // The program itself says where it begins and where it looks for its settings.
    let find = |name: &str| elf.symbols.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no {name}")).address;
    let word = |at: u32| {
        let holds = |s: &&Segment| at >= s.address && at + 4 <= s.address + s.bytes.len() as u32;
        let s = elf.segments.iter().find(holds).unwrap();
        u32::from_le_bytes(s.bytes[(at - s.address) as usize..][..4].try_into().unwrap())
    };
    let settings_at = (word(find("eeprom_address")) - FLASH) as usize;
    let begins = (elf.segments.iter().filter(|s| !s.bytes.is_empty()).map(|s| s.stored).min().unwrap() - FLASH) as usize;
    // In front of it belongs a boot loader, which is another program: here the chip finds the stack and the start of this one there.
    let mut flash = program[..8].to_vec();
    flash.resize(begins, 0xff);
    flash.extend(&program);
    assert!(flash.len() <= settings_at);
    flash.resize(settings_at, 0xff);
    let mut settings = vec![0; MELODY.end];
    settings[MELODY].fill(0xff);
    SETTINGS.iter().for_each(|(at, value)| settings[*at] = *value);
    flash.extend(settings);
    std::fs::write(dir.join("am32.bin"), flash).unwrap();
    true
}

#[test]
fn a_speed_controller_of_others_turns_its_motor() {
    if !Path::new(SOURCES).exists() {
        eprintln!("skipped: the firmware AM32 is not installed, see tools/am32-firmware.sh");
        return;
    }
    let dir = directory("am32");
    if !image(&dir) {
        eprintln!("skipped: arm-none-eabi-gcc is not installed");
        return;
    }
    let bench = "packages/esc-bench";
    std::fs::create_dir_all(dir.join(bench)).unwrap();
    for file in ["main.nhl", "packages/esc-bench/package.nhl", "packages/esc-bench/receiver.c", "packages/esc-bench/laps.c"] {
        std::fs::copy(format!("{HERE}/{file}"), dir.join(file)).unwrap();
    }
    std::fs::write(dir.join("nihilo.toml"), "[device]\nname = \"am32\"\nhardware = \"main.nhl\"\nfirmware = [\"am32.bin\"]\n").unwrap();
    let p = Project::load(&dir).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let compiled = compile(&p);
    let d = compiled.design.unwrap_or_else(|| panic!("{:#?}", compiled.diags.0));
    let firmware = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let image = build_with(&p, &d, firmware.as_ref()).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let sc = &d.scenarios[0];
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain }).unwrap();
    let report = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap_or_else(|e| panic!("{e:#?}"));
    let rpm: f64 = report.nodes[0].consoles["laps"].trim_end().strip_suffix(" rpm").unwrap().parse().unwrap();
    println!("{rpm} rpm");
    // 1.3 ms is a quarter of the way from 1.1 to 1.9, and so is the duty from 0.5 to 100 %: 3.05 V of 12 between two wires. The
    // motor gives 0.0315 V for each rad/s there at most, and 3 / pi of that on average over the sixth of a turn that two wires
    // carry the current: 967 rpm, less 17 for the 0.56 A that its drag of 0.0153 Nm takes through 97 mohm.
    assert!((rpm / 950.0 - 1.0).abs() < 0.03, "{rpm} rpm");
    // It runs at 160 MHz without the boost mode that the manual asks for above 150, and with four wait states, which are enough
    // only there. Its third input is PC0, which the chip with 48 pins does not have.
    let faults: Vec<&str> = report.nodes[0].log.iter().filter(|l| l.fault).map(|l| l.text.as_str()).collect();
    let [clock, flash, input] = faults[..] else { panic!("{faults:#?}") };
    assert!(clock.starts_with("SYSCLK is 160 MHz, but range 1 normal mode"), "{clock}");
    assert!(flash.starts_with("HCLK is 160 MHz, but the flash is set to 4 wait states"), "{flash}");
    assert!(input.starts_with("ADC1 converts channel 6, which leads nowhere"), "{input}");
}
