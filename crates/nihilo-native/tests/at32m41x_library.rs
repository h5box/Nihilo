//! Artery's own library as a witness for the model of the AT32M412: its people read the same manual and have never seen
//! our models. `tools/at32-library.sh` fetches it; nothing of it is in this repository.

mod bench;
mod cpu;

use bench::Lab;
use cpu::{clang, directory, referee, run};
use nihilo_ir::Fidelity;
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, run_scenario};
use std::path::{Path, PathBuf};

const LIBRARY: &str = "/opt/nihilo-at32";

fn is_there() -> bool {
    let there = Path::new(LIBRARY).exists();
    if !there {
        eprintln!("skipped: Artery's library for the AT32M412 is not installed, see tools/at32-library.sh");
    }
    there
}

/// Translates the library and our program for it, with the start-up code and the linker script of Artery.
fn image(dir: &Path) -> Option<()> {
    let linker = referee(&["ld.lld", "ld.lld-18"])?;
    let objcopy = referee(&["llvm-objcopy", "llvm-objcopy-18", "llvm-objcopy-19", "llvm-objcopy-20"])?;
    let device = format!("{LIBRARY}/libraries/cmsis/cm4/device_support");
    let template = format!("{LIBRARY}/project/at_start_m412/templates");
    let core = ["--target=thumbv7em-none-eabihf", "-mcpu=cortex-m4", "-mfpu=fpv4-sp-d16"];
    let mut flags: Vec<String> = core.iter().map(|f| f.to_string()).collect();
    // Warnings in the code of others are not ours to mend.
    flags.extend(["-Os", "-ffunction-sections", "-fdata-sections", "-ffreestanding", "-w", "-DAT32M412CBT7"].map(String::from));
    let headers = [
        &format!("{template}/inc"),
        &format!("{LIBRARY}/libraries/drivers/inc"),
        &device,
        &format!("{LIBRARY}/libraries/cmsis/cm4/core_support"),
        &format!("{LIBRARY}/middlewares/i2c_application_library"),
    ];
    flags.extend(headers.iter().map(|d| format!("-I{d}")));
    let modules = "adc can crm dma ertc exint flash gpio i2c misc pwc scfg spi tmr usart wdt wwdt";
    let mut sources: Vec<String> = modules.split(' ').map(|m| format!("{LIBRARY}/libraries/drivers/src/at32m412_416_{m}.c")).collect();
    sources.push(format!("{device}/system_at32m412_416.c"));
    sources.push(format!("{device}/startup/gcc/startup_at32m412_416.s"));
    sources.push(format!("{template}/src/at32m412_416_clock.c"));
    sources.push(format!("{LIBRARY}/middlewares/i2c_application_library/i2c_application.c"));
    sources.push(format!("{}/tests/at32m41x_library/library.c", env!("CARGO_MANIFEST_DIR")));
    // What clang calls by itself: 64 bits, memcpy
    sources.extend(["arm.c", "builtins.c"].map(|f| format!("{}/fw/{f}", env!("CARGO_MANIFEST_DIR"))));
    let mut objects = Vec::new();
    for (n, source) in sources.iter().enumerate() {
        let object = dir.join(format!("{n}.o")).display().to_string();
        let mut args: Vec<&str> = if source.ends_with(".s") { core.to_vec() } else { flags.iter().map(String::as_str).collect() };
        args.extend(["-c", source, "-o", &object]);
        run(&clang(), &args);
        objects.push(object);
    }
    let elf = dir.join("library.elf").display().to_string();
    // lld wants to know the memories before the stack that ends with one of them, and that the room kept for the
    // stack holds no bytes; the binutils do not.
    let script = std::fs::read_to_string(format!("{device}/startup/gcc/linker/AT32M412xB_FLASH.ld")).unwrap();
    let (stack, rest): (Vec<&str>, Vec<&str>) = script.lines().partition(|l| l.starts_with("_estack"));
    let script = dir.join("library.ld").display().to_string();
    std::fs::write(&script, [rest, stack].concat().join("\n").replace("._user_heap_stack :", "._user_heap_stack (NOLOAD) :")).unwrap();
    let mut args = vec!["--gc-sections", "-T", &script, "-o", &elf];
    args.extend(objects.iter().map(String::as_str));
    run(&linker, &args);
    run(&objcopy, &["-O", "binary", &elf, dir.join("library.bin").to_str().unwrap()]);
    Some(())
}

const DEVICE: &str = "use mcu/at32m41x
use passive, world/bench-supply, world/terminal, suite/registers, test/talk
device Library {
    net V3V3 3.3V
    net GND ground
    mcu: At32m412cb(hse: 8MHz)
    mcu.VDD -- V3V3\nmcu.VSS -- GND
    mcu.PF0 -- crystal: Res(100k) -- mcu.PF1
    mcu.PA9 -- tx: TestPoint
    mcu.PA0 -- level: TestPoint
    mcu.PA8 -- mcu.PA6
    net HIGH
    net LOW
    own: CanDriver
    far: CanDriver
    own.VCC -- V3V3
    own.GND -- GND
    own.S -- GND
    far.VCC -- V3V3
    far.GND -- GND
    far.S -- GND
    mcu.PA12 -- own.D
    mcu.PA11 -- own.R
    own.bus -- far.bus
    own.H -- HIGH
    own.L -- LOW
    HIGH -- end1: Res(100ohm) -- LOW
    HIGH -- end2: Res(100ohm) -- LOW
    V3V3 -- up_sda: Res(2.2k) -- mcu.PB7
    V3V3 -- up_scl: Res(2.2k) -- mcu.PB6
    harness {
        supply: BenchSupply
        supply.P -- V3V3
        supply.N -- GND
        hand: BenchSupply
        hand.P -- level.P
        hand.N -- GND
        term: Terminal(115200baud)
        term.GND -- GND
        term.RX -- tx.P
        memory: Registers
        memory.GND -- GND
        memory.SDA -- mcu.PB7
        memory.SCL -- mcu.PB6
        friend: CanNode(0x123, length: 2)
        friend.GND -- GND
        friend.can -- far.can
        echo: SpiPart
        echo.GND -- GND
        echo.SCK -- mcu.PB3
        echo.MISO -- mcu.PB4
        echo.MOSI -- mcu.PB5
        echo.CS -- mcu.PB0
    }
}
scenario it for 3100ms {
    at 0s set supply.volts 3.3V
    at 0s set hand.volts 1V
    at 430ms send friend \"ab\"
    expect term \"no more\" by 2900ms
    expect term \"done\" by 3000ms
}
";

/// Names, numbers, and how far off they may be
const EXPECTED: &[(&str, i64, i64)] = &[
    ("spi", 1, 0),
    ("spi-dma", 1, 0),
    ("i2c-reads", 5, 0),
    ("i2c-interrupts", 5, 0),
    ("i2c-dma", 1, 0),
    ("i2c-nobody", 1, 0),
    ("scan", 1241, 2), // 1 V of 3.3 V
    ("scan", 1489, 3), // 1.2 V, DS table 46; the supply gives some millivolts less than 3.3 V under load
    ("scan", 1241, 2),
    ("scan", 1489, 3),
    ("period", 9000, 1), // 180 MHz / 20 kHz
    ("high", 3400, 1),
    ("can-sends", 1, 0),
    ("can-hears", 11, 0),
    ("can-errors", 0, 0),
    ("flash", 1, 0),
    ("again", 1, 0), // RM 5.2.3: what has been programmed takes nothing but zeros
    ("woken", 1, 0),
    ("year", 27, 0),
    ("day", 101, 0),
    ("second", 1, 0), // two seconds after 23:59:59
    ("kept", 1, 0),
    ("window", 11, 1), // 4096 * 8 * 63 / 180 MHz = 11.5 ms
    ("kept", 1, 0),
];

#[test]
fn artery_runs_an_at32m412() {
    let dir: PathBuf = directory("at32-library");
    if !is_there() || image(&dir).is_none() {
        return;
    }
    let mut p = Project::detached();
    p.root = dir;
    p.manifest.device.name = "library".into();
    p.manifest.device.firmware = vec!["library.bin".into()];
    // The parts of the suite of driver tests, a memory on I2C among them
    p.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/drivers/registry"));
    p.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/registry"));
    p.overlay.insert(p.manifest.device.hardware.clone(), DEVICE.into());
    let compiled = compile(&p);
    let d = compiled.design.unwrap_or_else(|| panic!("{:#?}", compiled.diags.0));
    let firmware = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let image = build_with(&p, &d, firmware.as_ref()).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let sc = &d.scenarios[0];
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain }).unwrap();
    let report = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap();
    let text = report.nodes[0].consoles.get("term").cloned().unwrap_or_default();
    let faults: Vec<_> = report.nodes[0].log.iter().filter(|l| l.fault).map(|l| format!("{} {}: {}", l.at, l.part, l.text)).collect();
    assert!(report.passed && faults.is_empty(), "{text}\n{faults:#?}\n{:#?}", report.checks);
    let heard = report.nodes[0].log.iter().filter(|l| l.part == "friend").filter_map(|l| l.text.split_once(" at "));
    assert_eq!(heard.map(|l| l.0).collect::<Vec<_>>(), ["heard 41 from 400", "heard 74 from 12345678", "sent 61", "sent 62"]);
    let said: Vec<(&str, i64)> = text.lines().filter_map(|l| l.split_once('=')).map(|(n, v)| (n, v.parse().unwrap())).collect();
    let names = |list: Vec<&str>| list.join(" ");
    assert_eq!(names(said.iter().map(|s| s.0).collect()), names(EXPECTED.iter().map(|e| e.0).collect()));
    for ((n, is), (_, wanted, off)) in said.iter().zip(EXPECTED) {
        assert!((is - wanted).abs() <= *off, "{n} is {is}, not {wanted}\n{text}");
    }
}

/// The text between two tags, from `from` on, and where it ends
fn between<'t>(text: &'t str, tag: &str, from: usize) -> Option<(&'t str, usize)> {
    let start = text[from..].find(&format!("<{tag}>"))? + from + tag.len() + 2;
    let end = text[start..].find(&format!("</{tag}>"))? + start;
    Some((text[start..end].trim(), end))
}

fn number(text: &str) -> u32 {
    let hex = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"));
    hex.map_or_else(|| text.parse(), |h| u32::from_str_radix(h, 16)).unwrap_or_else(|_| panic!("{text}"))
}

/// Every register that Artery describes to debuggers has the address and the first value there that it has in the model.
/// tests/at32m41x/registers.c has the ones that differ, with the reason.
#[test]
fn every_register_is_where_artery_has_it() {
    let path = format!("{LIBRARY}/project/at_start_m412/templates/at32_ide/SVD/AT32M412xx_v2.svd");
    if !is_there() {
        return;
    }
    let text = std::fs::read_to_string(path).unwrap();
    let mut table = String::new();
    let mut seen: Vec<(&str, &str)> = Vec::new();
    for piece in text.split("<peripheral").skip(1).filter(|p| !p.starts_with('s')) {
        let (name, base) = (between(piece, "name", 0).unwrap().0, number(between(piece, "baseAddress", 0).unwrap().0));
        let like = piece.split_once('>').unwrap().0.split_once("derivedFrom=\"").map(|l| l.1.trim_end_matches('"'));
        let registers = like.map_or(piece, |l| seen.iter().find(|s| s.0 == l).unwrap().1);
        seen.push((name, registers));
        for register in registers.split("<register>").skip(1) {
            let get = |tag| between(register, tag, 0).map(|b| b.0);
            let (offset, reset) = (number(get("addressOffset").unwrap()), get("resetValue").map_or(0, number));
            table += &format!("REGISTER({name}, {}, 0x{:08x}u, 0x{reset:08x}u)\n", get("name").unwrap(), base + offset);
        }
    }
    assert!(table.lines().count() > 400, "{table}");
    let file = directory("at32-registers").join("svd.h");
    std::fs::write(&file, table).unwrap();
    let lab = Lab::new("at32m41x", "m412", "at32m412", &[], &[file.display().to_string()], &["mcu/stm32f4", "mcu/stm32"]);
    lab.run("registers");
}
