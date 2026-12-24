//! `nihilo firmware`, and the programs that people run on a real chip.

mod cli;

use cli::{Dir, codes, nihilo};
use std::path::{Path, PathBuf};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(Result::unwrap).filter(|e| e.file_type().unwrap().is_file()) {
        std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
    }
}

/// Every program for a real chip passes `check` and becomes an image with the command that flashes it.
#[test]
fn the_programs_for_a_real_chip_become_images() {
    let all = Path::new(ROOT).join("examples/truth");
    let mut programs: Vec<PathBuf> =
        std::fs::read_dir(&all).unwrap().map(|e| e.unwrap().path()).filter(|p| p.join("nihilo.toml").exists()).collect();
    programs.sort();
    assert!(programs.len() >= 8, "{programs:?}");
    for program in programs {
        let name = program.file_name().unwrap().to_str().unwrap();
        let dir = Dir::new(&format!("truth of {name}"));
        copy(&program, &dir.0);
        let old = dir.0.join("build/firmware/old.bin");
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, "what was here before").unwrap();
        let v = nihilo(&dir.0, &["firmware"]);
        assert_eq!(v["ok"], true, "{name}: {v:#}");
        let made = v["result"]["images"].as_array().unwrap();
        assert_eq!(made.len(), 1, "{v:#}");
        let file = Path::new(made[0]["file"].as_str().unwrap());
        // The loader in the chip takes nothing that does not begin so: ESP32-C3 technical reference manual, "direct boot".
        let image = std::fs::read(file).unwrap();
        assert_eq!(image[..8], [0x1d, 0x04, 0xdb, 0xae, 0x1d, 0x04, 0xdb, 0xae], "{name}");
        assert_eq!(made[0]["bytes"].as_u64().unwrap(), image.len() as u64, "{name}");
        assert!(!old.exists());
        // The path has blanks in it.
        let command = made[0]["command"].as_str().unwrap();
        assert!(command.starts_with("esptool --chip esp32c3 ") && command.ends_with(&format!(" \"{}\"", file.display())), "{command}");
        if name == "fourth" {
            // What is simulated is what was written.
            let sim = nihilo(&dir.0, &["sim", "jumps"]);
            assert_eq!(sim["ok"], true, "{sim:#}");
        }
    }
}

#[test]
fn a_device_without_firmware_is_told_so() {
    let dir = Dir::new("no-firmware");
    std::fs::write(dir.0.join("nihilo.toml"), "[device]\nname = \"lamp\"\nversion = \"0.1.0\"\nhardware = \"main.nhl\"\n").unwrap();
    let device = "use power/usb-c-3v3\n\ndevice Lamp {\n    brief \"Nothing\"\n    net VBUS 5V\n    net V3V3 3.3V\n    net GND ground\n    \
                  usb: UsbPower\n    usb.vbus -- VBUS\n    usb.v3v3 -- V3V3\n    usb.gnd -- GND\n    V3V3 -- r: Res(10k) -- GND\n    \
                  board { size 34mm x 45mm }\n}\n";
    std::fs::write(dir.0.join("main.nhl"), device).unwrap();
    let v = nihilo(&dir.0, &["firmware"]);
    assert_eq!(v["ok"], false);
    assert!(codes(&v).contains(&"C050"), "{v:#}");
    assert!(!dir.0.join("build/firmware").exists());
}
