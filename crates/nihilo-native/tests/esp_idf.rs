//! Programs of ESP-IDF on the ESP32-C3. They are not here: tools/esp-idf.sh builds them, or `NIHILO_ESP_IDF` names
//! the directory with the four files. Without them the examples are not tried.

mod esp_emulator;
mod fake;

use esp_emulator::{EMULATOR, comparable, emulated, flash_of};
use nihilo_native::{RunOptions, run_scenario};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::Command;

/// What a program of ESP-IDF says until it runs for a second, without what differs for good reasons: the moments, how long a chip
/// takes to say so, the revision and the flash, which the emulator does not tell from the settings of its controller.
fn greeting(said: &str) -> String {
    let begins = said.find("ESP-ROM:").unwrap_or(0);
    let lines = said[begins..].lines().filter(|l| !["revision", "Chip rev:", "SPI Mode"].iter().any(|w| l.contains(w)));
    let line = |l: &str| match l.split_once(") ") {
        Some((when, what)) if when[1..].starts_with(" (") => format!("{} {what}\n", &when[..1]),
        _ => format!("{l}\n"),
    };
    comparable(&lines.map(line).collect::<String>())
}

/// What the terminal gets in the scenario `name` from a chip with this image.
fn simulated(name: &str, image: &[u8]) -> String {
    let mut p = fake::project(include_str!("esp_idf/main.nhl"));
    p.root = fake::own_file(&format!("idf-{name}"));
    std::fs::create_dir_all(&p.root).unwrap();
    std::fs::write(p.root.join("theirs.bin"), image).unwrap();
    p.manifest.device.firmware = vec!["theirs.bin".into()];
    let d = fake::compile(&p);
    let built = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    let sc = fake::scenario(&d, name);
    let report = run_scenario(&mut fake::start(&built, &d, sc), &d, sc, &RunOptions::default()).unwrap();
    let said = &report.nodes[0].consoles["term"];
    assert!(report.passed, "{name}: {said} {:#?} {:#?}", report.checks, fake::log(&report.nodes[0]));
    said.clone()
}

/// The same from the emulator, which starts so many times and loses its supply after `last`. None if it is not there.
fn emulated_starts(name: &str, image: &[u8], starts: usize, last: &str) -> Option<Vec<String>> {
    if !Path::new(EMULATOR).exists() {
        eprintln!("skipped: {EMULATOR} is not installed");
        return None;
    }
    let flash = fake::own_file(&format!("idf-{name}.flash"));
    std::fs::write(&flash, flash_of(image)).unwrap();
    Some((0..starts).map(|_| emulated(&flash, |said| said.contains(last))).collect())
}

/// Each start of `said` up to `last`.
fn until(said: &str, last: &str) -> Vec<String> {
    let starts = said.split("ESP-ROM:").skip(1);
    starts.map(|s| greeting(&format!("ESP-ROM:{s}")).split_inclusive(last).next().unwrap().to_string()).collect()
}

/// An image of Espressif's format ("App Image Format" in the ESP-IDF Programming Guide) with one segment and, behind it, its SHA-256.
fn espressif(entry: u32, address: u32, bytes: &[u8]) -> Vec<u8> {
    let mut image = vec![0xe9, 1, 2, 0x20];
    image.extend(entry.to_le_bytes());
    image.extend([0xee, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    let mut bytes = bytes.to_vec();
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    image.extend(address.to_le_bytes());
    image.extend((bytes.len() as u32).to_le_bytes());
    image.extend(&bytes);
    image.resize(image.len() | 15, 0);
    image.push(bytes.iter().fold(0xef, |sum, b| sum ^ b));
    image.extend(Sha256::digest(&image));
    image
}

/// A loader, a table of partitions, one for data in which a number stands, and an application.
fn partitioned(name: &str, define: &str) -> Vec<u8> {
    // The same RAM for code and for data, TRM 3.3.2. Linked for the second: jumps are relative.
    const CODE: u32 = 0x403c_8000;
    const DATA: u32 = 0x3fcc_8000;
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/esp_idf/partitions.c");
    let (script, out) = (fake::own_file(&format!("{name}.ld")), fake::own_file(&format!("{name}.raw")));
    std::fs::write(&script, format!("SECTIONS {{ . = {DATA:#x}; .all : {{ *(.first) *(.text* .rodata* .srodata*) }} }}")).unwrap();
    let mut clang = Command::new(std::env::var("NIHILO_CLANG").unwrap_or("clang".into()));
    clang.args(
        "--target=riscv32-unknown-none-elf -march=rv32imc -mabi=ilp32 -mcmodel=medlow -mno-relax -Os -ffreestanding -nostdlib -fuse-ld=lld"
            .split(' '),
    );
    clang.args(["-Wl,--oformat=binary", "-Wl,-e,loader", "-T"]).arg(&script).arg(define).arg(source).arg("-o").arg(&out);
    assert!(clang.status().unwrap().success());
    let mut image = espressif(CODE, DATA, &std::fs::read(&out).unwrap());
    let mut put = |at: usize, bytes: &[u8]| {
        image.resize(image.len().max(at + bytes.len()), 0xff);
        image[at..at + bytes.len()].copy_from_slice(bytes);
    };
    for (n, (kind, at, size, label)) in [([1, 2], 0x9000u32, 0x1000u32, "nvs"), ([0, 0], 0x1_0000, 0x1_0000, "factory")].iter().enumerate()
    {
        let mut entry = vec![0xaa, 0x50, kind[0], kind[1]];
        entry.extend(at.to_le_bytes());
        entry.extend(size.to_le_bytes());
        entry.extend(label.as_bytes());
        entry.resize(32, 0);
        put(0x8000 + 32 * n, &entry);
    }
    put(0x9000, &7u32.to_le_bytes());
    put(0x9000 + 2048, &0x600du32.to_le_bytes());
    // An endless loop, `j .`
    put(0x1_0000, &espressif(0x4200_0020, 0x4200_0020, &0x6fu32.to_le_bytes()));
    image
}

/// What lies in a partition for data can be replaced though it is a part of the image, and stays when the supply goes.
#[test]
fn a_partition_for_data_in_the_image_is_the_programs_own() {
    let image = partitioned("partitions", "-DCAREFUL");
    let ours = until(&simulated("partitions", &image), "done");
    let numbers =
        ["started 7, beside 600d\nnow 8, beside ffffffff, wrong 0", "started 8, beside ffffffff\nnow 9, beside ffffffff, wrong 0"];
    assert!(ours.len() == 2 && ours.iter().zip(numbers).all(|(said, wanted)| said.contains(wanted)), "{ours:#?}");
    if let Some(theirs) = emulated_starts("partitions", &image, 2, "done") {
        assert_eq!(ours, theirs.iter().flat_map(|said| until(said, "done")).collect::<Vec<_>>());
    }
}

/// The application is not: it was translated, and a write would have no effect.
#[test]
fn an_application_that_is_replaced_is_a_fault() {
    let said = simulated("careless", &partitioned("careless", "-DCARELESS"));
    assert!(said.contains("the application begins with e9"), "{said}");
}

/// Examples of ESP-IDF, built without a change by tools/esp-idf.sh: behind the ROM come its loader, its start and FreeRTOS. What they
/// say is as in the emulator, which runs the true ROM but knows neither the unit that sends to the lamp (RMT) nor a peer at UART1.
#[test]
fn examples_of_esp_idf_run_as_they_are() {
    let Some(dir) = fake::fetched("NIHILO_ESP_IDF", "/opt/nihilo-esp-idf") else {
        eprintln!("not tried: the examples of ESP-IDF are not there, tools/esp-idf.sh builds them");
        return;
    };
    let examples = [
        ("hello_world", 1, "Restarting in 10 seconds..."),
        ("blink", 1, "addressable LED!"),
        ("uart_echo", 1, "Returned from"),
        ("nvs_rw_value", 2, "Returned from"),
    ];
    for (name, starts, last) in examples {
        let image = std::fs::read(dir.join(format!("{name}.bin"))).unwrap();
        let ours = until(&simulated(name, &image), last);
        if let Some(theirs) = emulated_starts(name, &image, starts, last) {
            let theirs: Vec<String> = theirs.iter().flat_map(|said| until(said, last)).collect();
            assert_eq!(ours[..starts], theirs[..], "{name}");
        }
    }
}
