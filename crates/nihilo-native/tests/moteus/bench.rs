//! The project of the moteus controller, put together from main.nhl, the package of the chip and the image.

use std::path::Path;

pub const IMAGE: &str = "/opt/nihilo-moteus/moteus-fw.bin";
const CRATES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

/// False, with a word about it, if tools/moteus-firmware.sh has not run.
pub fn fetched() -> bool {
    let there = Path::new(IMAGE).exists();
    if !there {
        println!("skipped: the firmware of the moteus controller is not installed, see tools/moteus-firmware.sh");
    }
    there
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let there = to.join(entry.file_name());
        match entry.path().is_dir() {
            _ if entry.file_name() == "build" => {}
            true => copy(&entry.path(), &there),
            false => drop(std::fs::copy(entry.path(), there).unwrap()),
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

pub fn prepare(dir: &Path) {
    let native = Path::new(CRATES).join("nihilo-native/tests");
    copy(&native.join("moteus"), dir);
    std::fs::copy(native.join("krc/packages/krc-bench/brake.c"), dir.join("packages/moteus-bench/brake.c")).unwrap();
    let chip = dir.join("packages/mcu/stm32e");
    copy(&Path::new(CRATES).join("../registry/mcu/stm32"), &chip);
    with_more_flash(&chip);
    std::fs::copy(IMAGE, dir.join("moteus.bin")).unwrap();
    let manifest = "[device]\nname = \"moteus\"\nhardware = \"main.nhl\"\nfirmware = [\"moteus.bin\"]\n";
    std::fs::write(dir.join("nihilo.toml"), manifest).unwrap();
}
