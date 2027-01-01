//! `nihilo firmware`, and the programs that people run on a real chip.

mod cli;

use cli::{Dir, codes, nihilo};
use std::path::{Path, PathBuf};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// All but what has been made from it.
fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(Result::unwrap).filter(|e| e.file_name() != "build") {
        let to = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() { copy(&e.path(), &to) } else { _ = std::fs::copy(e.path(), to).unwrap() }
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
        let image = std::fs::read(file).unwrap();
        let (arm, loaded, by_cable) = (name == "stm32g4", name.starts_with("rp2040"), name == "stm32f103-live");
        let by_probe = name == "stm32g431-live";
        if loaded {
            // Blocks of UF2 (its specification), all for the RAM of the RP2040, which its ROM takes as a program to
            // start there: datasheet 2.8.4.2. One for the flash would write over what the board had.
            let word = |at: usize| u32::from_le_bytes(image[at..at + 4].try_into().unwrap());
            assert!(!image.is_empty() && image.len().is_multiple_of(512));
            let blocks = image.len() as u32 / 512;
            for n in 0..blocks {
                let at = |i: usize| word(n as usize * 512 + 4 * i);
                assert_eq!([at(0), at(1), at(127)], [0x0a32_4655, 0x9e5d_5157, 0x0ab1_6f30]);
                assert_eq!([at(3), at(4), at(5), at(6), at(7)], [0x2000_0000 + 256 * n, 256, n, blocks, 0xe48b_ff56]);
                assert!(at(2) & 0x2000 != 0 && at(3) < 0x2004_2000);
            }
        } else if by_cable {
            // What the boot loader of the chip puts behind its own 512 bytes of the RAM and starts there: AN2606 table 46 and AN3155 chapter 3.5.
            let word = |at: usize| u32::from_le_bytes(image[at..at + 4].try_into().unwrap());
            assert_eq!((made[0]["address"].as_u64(), word(0)), (Some(0x2000_0200), 0x2000_5000));
            assert!((0x2000_0200..0x2000_0200 + image.len() as u32).contains(&word(4)) && word(4) % 2 == 1, "{:#x}", word(4));
            assert!(made[0]["command"].is_null(), "nothing that would write the flash: {v:#}");
        } else if by_probe {
            // It goes to the beginning of the RAM, and the core gets the stack and the first address from there, not from the flash.
            let word = |at: usize| u32::from_le_bytes(image[at..at + 4].try_into().unwrap());
            assert_eq!((made[0]["address"].as_u64(), word(0)), (Some(0x2000_0000), 0x2000_8000));
            assert!((0x2000_0000..0x2000_0000 + image.len() as u32).contains(&word(4)) && word(4) % 2 == 1, "{:#x}", word(4));
            let command = made[0]["command"].as_str().unwrap();
            // The path has blanks in it: the shell takes all between the quotes for one word, and Tcl all between the braces.
            let (tools, tcl) = command.rsplit_once(" -c \"").unwrap();
            let tcl = tcl.strip_suffix('"').filter(|t| !t.contains('"')).unwrap_or_else(|| panic!("{command}"));
            assert_eq!(tools, "openocd -f interface/stlink.cfg -c \"set WORKAREASIZE 0\" -f target/stm32g4x.cfg");
            assert!(tcl.contains(&format!("load_image {{{}}} 0x20000000 bin; verify_image", file.display())), "{command}");
            assert!(["program", "flash", "erase", "write"].iter().all(|w| !tcl.split([' ', ';']).any(|t| t == *w)), "{command}");
        } else if arm {
            // The top of the stack in its 32 KiB of RAM, and where to start, in Thumb code: Armv7-M manual, B1.5.3.
            let word = |at: usize| u32::from_le_bytes(image[at..at + 4].try_into().unwrap());
            assert!(word(0) > 0x2000_0000 && word(0) <= 0x2000_8000 && word(0) % 8 == 0, "{:#x}", word(0));
            assert!((0x0800_0000..0x0802_0000).contains(&word(4)) && word(4) % 2 == 1, "{:#x}", word(4));
        } else {
            // The loader in the chip takes nothing that does not begin so: ESP32-C3 technical reference manual, "direct boot".
            assert_eq!(image[..8], [0x1d, 0x04, 0xdb, 0xae, 0x1d, 0x04, 0xdb, 0xae], "{name}");
        }
        let bytes = made[0]["bytes"].as_u64().unwrap();
        // Of UF2 it is the program that counts, 256 bytes of it in each block.
        assert_eq!(if loaded { 512 * bytes.div_ceil(256) } else { bytes }, image.len() as u64, "{name}");
        assert!(!old.exists());
        if loaded || by_cable || by_probe {
            let sim = nihilo(&dir.0, &["sim"]);
            assert_eq!(sim["ok"], true, "{name}: {sim:#}");
            assert!(name != "rp2040" || sim["result"].to_string().contains("RESULT.TXT"), "{sim:#}");
            continue;
        }
        // The path has blanks in it.
        let command = made[0]["command"].as_str().unwrap();
        let path = format!(" \"{}\"", file.display());
        assert!(
            if arm {
                command == format!("st-flash --reset write{path} 0x08000000")
            } else {
                command.starts_with("esptool --chip esp32c3 ") && command.ends_with(&path)
            },
            "{command}"
        );
        if name == "fourth" || arm {
            // What is simulated is what was written.
            let sim = if arm { nihilo(&dir.0, &["sim"]) } else { nihilo(&dir.0, &["sim", "jumps"]) };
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
