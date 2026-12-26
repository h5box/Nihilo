//! TinyUSB on a chip of the registry: a driver for USB that is not ours, against a model that is. Its sources are not
//! here: tools/tinyusb.sh fetches them, or `NIHILO_TINYUSB` names a checkout of <https://github.com/hathach/tinyusb>.

mod fake;

use nihilo_native::{RunOptions, run_scenario};
use std::path::{Path, PathBuf};
use std::process::Command;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

const SCENARIOS: &str = r#"
scenario echoes for 1.2s {
    at 700ms send pc "The Quick Brown Fox jumps over the lazy dog, and then it does the same once more\n"
    expect pc "The Quick Brown Fox jumps over the lazy dog, and then it does the same once more" by 1s
}
scenario replugged for 2.6s {
    at 1s set pc.connected 0
    at 1.4s set pc.connected 1
    at 2.2s send pc "Again and again\n"
    expect pc "Again and again" by 2.5s
}
"#;

fn c_files(dir: &Path, list: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() && !path.ends_with("portable") {
            c_files(&path, list);
        } else if path.extension().is_some_and(|e| e == "c") {
            list.push(path);
        }
    }
}

/// Its example `cdc_msc`, which sends back what comes, for the board in tinyusb/. None if something is not installed.
fn echo() -> Option<PathBuf> {
    let Some(usb) = fake::fetched("NIHILO_TINYUSB", "/opt/nihilo-tinyusb") else {
        eprintln!("not tried: the sources of TinyUSB are not there, tools/tinyusb.sh fetches them");
        return None;
    };
    let compiler = "arm-none-eabi-gcc";
    if Command::new(compiler).arg("--version").output().is_err() {
        eprintln!("{compiler} is not installed: TinyUSB is not tried");
        return None;
    }
    let (board, example) = (Path::new(ROOT).join("crates/nihilo-native/tests/tinyusb"), usb.join("examples/device/cdc_msc/src"));
    let mut sources = vec![board.join("board.c")];
    c_files(&example, &mut sources);
    c_files(&usb.join("src"), &mut sources);
    sources.extend(["dcd_dwc2.c", "dwc2_common.c"].map(|f| usb.join("src/portable/synopsys/dwc2").join(f)));
    let elf = fake::own_file("tinyusb.elf");
    let done = Command::new(compiler)
        .args(["-mcpu=cortex-m4", "-mthumb", "-mfpu=fpv4-sp-d16", "-mfloat-abi=hard", "-O2", "-ffunction-sections", "-fdata-sections"])
        .args(["--specs=nano.specs", "--specs=nosys.specs", "-nostartfiles", "-Wl,--gc-sections", "-DCFG_TUSB_MCU=OPT_MCU_STM32F4"])
        .args([&board, &example, &usb.join("src"), &usb.join("hw")].map(|d| format!("-I{}", d.display())))
        .args(&sources)
        .arg("-T")
        .arg(board.join("link.ld"))
        .arg("-o")
        .arg(&elf)
        .output()
        .unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let bin = elf.with_extension("bin");
    let done = Command::new("arm-none-eabi-objcopy").args(["-O", "binary"]).args([&elf, &bin]).output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    Some(bin)
}

#[test]
fn tinyusb_is_a_serial_port() {
    let Some(program) = echo() else { return };
    let board = std::fs::read_to_string(Path::new(ROOT).join("registry/mcu/stm32f4/test/usb/main.nhl")).unwrap();
    let mut p = fake::project(&(board[..board.find("\nscenario ").unwrap()].to_string() + SCENARIOS));
    p.root = program.parent().unwrap().into();
    p.manifest.device.firmware = vec![program.file_name().unwrap().to_str().unwrap().into()];
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    for sc in &d.scenarios {
        let report = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        assert!(report.passed, "{}: {:#?} {:#?}", sc.name, report.checks, fake::log(&report.nodes[0]));
    }
}
