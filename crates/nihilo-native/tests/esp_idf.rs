//! Programs of ESP-IDF on the ESP32-C3. They are not here: tools/esp-idf.sh builds them, or `NIHILO_ESP_IDF` names
//! the directory with the three files. Without them nothing is tried.

mod esp_emulator;
mod fake;

use esp_emulator::{EMULATOR, comparable, emulated, flash_of};
use nihilo_native::{RunOptions, run_scenario};
use std::path::Path;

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

/// Examples of ESP-IDF, built without a change by tools/esp-idf.sh: behind the ROM come its loader, its start and FreeRTOS. What they
/// say is as in the emulator, which runs the true ROM but knows neither the unit that sends to the lamp (RMT) nor a peer at UART1.
#[test]
fn examples_of_esp_idf_run_as_they_are() {
    let Some(dir) = fake::fetched("NIHILO_ESP_IDF", "/opt/nihilo-esp-idf") else {
        eprintln!("not tried: the examples of ESP-IDF are not there, tools/esp-idf.sh builds them");
        return;
    };
    for (name, last) in [("hello_world", "Restarting in 10 seconds..."), ("blink", "addressable LED!"), ("uart_echo", "Returned from")] {
        let image = std::fs::read(dir.join(format!("{name}.bin"))).unwrap();
        let mut p = fake::project(include_str!("esp_idf/main.nhl"));
        p.root = fake::own_file(&format!("idf-{name}"));
        std::fs::create_dir_all(&p.root).unwrap();
        std::fs::write(p.root.join("theirs.bin"), &image).unwrap();
        p.manifest.device.firmware = vec!["theirs.bin".into()];
        let d = fake::compile(&p);
        let built = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
        let sc = fake::scenario(&d, name);
        let report = run_scenario(&mut fake::start(&built, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        let ours = &report.nodes[0].consoles["term"];
        assert!(report.passed, "{name}: {ours} {:#?} {:#?}", report.checks, fake::log(&report.nodes[0]));
        if Path::new(EMULATOR).exists() {
            let flash = fake::own_file(&format!("idf-{name}.flash"));
            std::fs::write(&flash, flash_of(&image)).unwrap();
            let theirs = emulated(&flash, |said| said.contains(last));
            let until = |said: &str| greeting(said).split_inclusive(last).next().unwrap().to_string();
            assert_eq!(until(ours), until(&theirs), "{name}");
        } else {
            eprintln!("skipped: {EMULATOR} is not installed");
        }
    }
}
