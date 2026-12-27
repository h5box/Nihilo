//! The program of VESC for its hardware 4.10, an open speed controller (GPL-3.0), built from its sources as they are, on a board
//! of ours: it measures a motor of which we know what it is made of. `tools/vesc-firmware.sh` fetches the sources; nothing of
//! them is in this repository.

mod cpu;
mod fake;

use cpu::{directory, referee, run};
use nihilo_ir::{Action, Design, Step};
use nihilo_native::{Image, RunOptions, run_scenario};
use std::path::Path;
use std::sync::LazyLock;

const SOURCES: &str = "/opt/nihilo-vesc";

/// Builds it by its own makefile and gives the image. None if the compiler is not there.
fn image(dir: &Path) -> Option<Vec<u8>> {
    referee(&["arm-none-eabi-gcc"])?;
    let sources = dir.join("sources");
    run("cp", &["-r", SOURCES, sources.to_str().unwrap()]);
    // Its headers expect of a compiler what that of Debian says only together with a library for an operating system.
    let compiler = "CC=arm-none-eabi-gcc -D__int64_t_defined=1";
    // It would name the branch and the commit of whatever repository it is built in.
    let nameless = ["GIT_BRANCH_NAME=none", "GIT_COMMIT_HASH=none", "GIT_DIRTY_LABEL="];
    run("make", &[&["-C", sources.to_str().unwrap(), "-j2", compiler, "fw_410"][..], &nameless].concat());
    let (elf, bin) = (sources.join("build/410/410.elf"), dir.join("vesc.bin"));
    // Between its two parts it keeps its settings: erased flash, as in the images that its makers hand out.
    run("arm-none-eabi-objcopy", &["-O", "binary", "--gap-fill", "0xff", elf.to_str().unwrap(), bin.to_str().unwrap()]);
    Some(std::fs::read(bin).unwrap())
}

/// A line for its console as it comes over the wire: 2, the length, 20 for "console" and the text, CRC-16 as in XMODEM, and 3.
fn line(text: &str) -> Vec<u8> {
    let said: Vec<u8> = std::iter::once(20).chain(text.bytes()).collect();
    let turned = |crc: u16, _| if crc & 0x8000 != 0 { crc << 1 ^ 0x1021 } else { crc << 1 };
    let crc = said.iter().fold(0, |crc: u16, b| (0..8).fold(crc ^ u16::from(*b) << 8, turned));
    [&[2, said.len() as u8], &said[..], &crc.to_be_bytes(), &[3]].concat()
}

fn number(said: &str, before: &str) -> f64 {
    let (_, rest) = said.split_once(before).unwrap_or_else(|| panic!("no {before:?} in {said:?}"));
    let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
    rest[..end].parse().unwrap()
}

fn built() -> Option<(Design, Image)> {
    if !Path::new(SOURCES).exists() {
        eprintln!("skipped: the firmware VESC is not installed, see tools/vesc-firmware.sh");
        return None;
    }
    let dir = directory("vesc");
    let Some(image) = image(&dir) else {
        eprintln!("skipped: arm-none-eabi-gcc is not installed");
        return None;
    };
    let mut p = fake::project(include_str!("vesc/main.nhl"));
    p.root = dir;
    std::fs::write(p.root.join("vesc.bin"), image).unwrap();
    p.manifest.device.firmware = vec!["vesc.bin".into()];
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    Some((d, image))
}
static VESC: LazyLock<Option<(Design, Image)>> = LazyLock::new(built);

/// What it says of its motor, in ohms and microhenries, and what the simulation says of it.
fn measured(name: &str) -> Option<(f64, f64, Vec<String>)> {
    let (d, image) = VESC.as_ref()?;
    let mut sc = fake::scenario(d, name).clone();
    let part = d.part_by_path("term").unwrap();
    // It waits two seconds for a steady supply and then finds the zero of its amplifiers before it listens.
    sc.steps.push(Step { at: 4.5, node: None, action: Action::Send { part, bytes: line("measure_res_ind") } });
    let report = run_scenario(&mut fake::start(image, d, &sc), d, &sc, &RunOptions::default()).unwrap();
    let node = &report.nodes[0];
    let said = &node.consoles["term"];
    println!("{said:?}\n{:#?}", node.log);
    Some((number(said, "Resistance: "), number(said, "Inductance: "), fake::log(node)))
}

/// Two phases carry the current: 50 mohm of a winding, 1.4 of a transistor, and in one of them 1 of a shunt half of the time.
const KNOWN: f64 = 51.65e-3;

/// It finds out what the motor is made of, and the simulation names what the program does and the manual forbids.
#[test]
fn it_measures_its_motor() {
    let Some((ohms, micros, said)) = measured("measures") else { return };
    assert!((KNOWN..1.1 * KNOWN).contains(&ohms), "{ohms} ohm");
    // It tells nine tenths of what it has found, for its observer: the comment there says that it finds too much.
    assert!((20.0..23.0).contains(&(micros / 0.9)), "{micros} uH");
    let known = [
        // dmaInit() of its operating system and mcpwm_foc_init() write zeros before they switch the clocks on.
        "DMA1 is used while its clock is off",
        "DMA2 is used while its clock is off",
        "TIM1 is used while its clock is off",
        "TIM2 is used while its clock is off",
        // The outputs of a timer that has no such switch.
        "TIM2 has no such register at offset 0x44",
        // "but it works", says a comment.
        "the ADC runs at 42.00 MHz, but 0.6 to 36 MHz are allowed here (DS table 67)",
        // mcpwm_foc_measure_inductance_current() gives a null pointer for a result, which is then written there.
        "a write to the flash at 0x08000000 without PG in FLASH_CR",
        // Of one kind the chip tells four.
        "2 more like these",
    ];
    assert_eq!(said.len(), known.len(), "{said:#?}");
    said.iter().zip(known).for_each(|(s, k)| assert!(s.contains(k), "{s} instead of {k}"));
}

/// What it measures too much grows with the supply, for it is the dead time.
#[test]
#[ignore = "takes a quarter of an hour"]
fn what_it_measures_too_much_is_dead_time() {
    let Some((whole, _, _)) = measured("measures") else { return };
    let Some((half, _, _)) = measured("measures-at-half") else { return };
    let without = 2.0 * half - whole;
    assert!((without / KNOWN - 1.0).abs() < 0.02, "{without} ohm, from {whole} and {half}");
    // It begins with 2 A and takes half as much again until a volt is lost: 22.8 A. In each period of 80 us one phase loses
    // the dead time and the other one gains it, which makes 2 / sqrt(3) of it along the current; and the program takes off
    // 120 ns in each half of a period, of two thirds of the supply.
    let volts = (whole - half) * 2.0 * 1.5f64.powi(6);
    let dead = volts / 12.0 * 80e-6 / (2.0 / 3f64.sqrt()) + 2.0 * 120e-9 * 2.0 / 3.0;
    // 360 ns by its timer, and what the gates need.
    assert!((360e-9..460e-9).contains(&dead), "{dead} s");
}
