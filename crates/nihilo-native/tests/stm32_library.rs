//! ST's own library as a witness for the models of the STM32G4, STM32G0 and STM32F405: its people read the same manual and have
//! never seen our models. `tools/st-library.sh` fetches it; nothing of it is in this repository.

mod cpu;

use cpu::{clang, directory, referee, run};
use nihilo_ir::Fidelity;
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, run_scenario};
use std::path::{Path, PathBuf};

const LIBRARY: &str = "/opt/nihilo-st";

/// What differs between the libraries
struct Family {
    /// In the names of ST's files
    name: &'static str,
    hal: &'static str,
    device: &'static str,
    modules: &'static str,
    /// Our program for it, and its linker script, in this directory
    program: &'static str,
    script: &'static str,
    core: &'static [&'static str],
    flags: &'static [&'static str],
}

const M4: &[&str] = &["--target=thumbv7em-none-eabihf", "-mcpu=cortex-m4", "-mfpu=fpv4-sp-d16"];
const G4: Family = Family {
    name: "g4",
    hal: "hal",
    device: "device",
    modules: "- cortex rcc rcc_ex gpio pwr pwr_ex flash flash_ex uart uart_ex tim tim_ex adc adc_ex dac dac_ex comp cordic crc crc_ex fmac exti dma dma_ex",
    program: "stm32_library/library.c",
    script: "stm32_library/library.ld",
    core: M4,
    flags: &[],
};
/// For the board of the examples
const G4_EXAMPLES: Family = Family { flags: &["-DUSE_NUCLEO_64"], ..G4 };
const G4_COMMS: Family = Family {
    modules: "- cortex rcc rcc_ex gpio pwr pwr_ex flash flash_ex uart uart_ex spi spi_ex i2c i2c_ex crc crc_ex rtc rtc_ex rng fdcan dma dma_ex iwdg wwdg",
    program: "stm32_library/comms.c",
    ..G4
};
const G0: Family = Family {
    name: "g0",
    hal: "hal-g0",
    device: "device-g0",
    modules: "- cortex rcc rcc_ex gpio pwr pwr_ex flash flash_ex uart uart_ex spi spi_ex i2c i2c_ex crc crc_ex rtc rtc_ex tim tim_ex adc adc_ex dma dma_ex exti iwdg wwdg",
    program: "stm32_library/comms.c",
    script: "stm32_library/g031.ld",
    core: &["--target=thumbv6m-none-eabi", "-mcpu=cortex-m0plus"],
    flags: &[],
};
const F4: Family = Family {
    name: "f4",
    hal: "hal-f4",
    device: "device-f4",
    modules: "- cortex rcc rcc_ex gpio pwr pwr_ex flash flash_ex uart spi i2c can adc adc_ex dac dac_ex tim tim_ex dma dma_ex iwdg wwdg",
    program: "stm32f4_library/library.c",
    script: "stm32f4_library/library.ld",
    core: M4,
    flags: &["-DHSE_VALUE=8000000"],
};

const G431: &str = "mcu: Stm32g431cb
    mcu.VDD_24 -- V3V3\nmcu.VDD_36 -- V3V3\nmcu.VDD_48 -- V3V3\nmcu.VDDA -- V3V3\nmcu.VREF -- V3V3\nmcu.VBAT -- V3V3
    mcu.VSS_23 -- GND\nmcu.VSS_35 -- GND\nmcu.VSS_47 -- GND\nmcu.VSSA -- GND";

/// A file of this directory
fn own(name: &str) -> String {
    format!("{}/tests/{name}", env!("CARGO_MANIFEST_DIR"))
}

/// Translates the library and `program`, whose headers are in `headers`, for the chip `name`, such as `g431`,
/// with the start-up code of ST.
fn image(family: &Family, name: &str, program: &[String], headers: &[String], dir: &Path) -> Option<()> {
    let (f4, hal, device) = (family.name, format!("{LIBRARY}/{}", family.hal), format!("{LIBRARY}/{}", family.device));
    if !Path::new(&hal).exists() {
        eprintln!("skipped: ST's library for the STM32{} is not installed, see tools/st-library.sh", f4.to_uppercase());
        return None;
    }
    let linker = referee(&["ld.lld", "ld.lld-18"])?;
    let objcopy = referee(&["llvm-objcopy", "llvm-objcopy-18", "llvm-objcopy-19", "llvm-objcopy-20"])?;

    let mut flags: Vec<String> = family.core.iter().map(|f| f.to_string()).collect();
    // Warnings in the code of others are not ours to mend.
    flags.extend(["-Os", "-ffunction-sections", "-fdata-sections", "-ffreestanding", "-w", "-DUSE_HAL_DRIVER"].map(String::from));
    flags.push(format!("-DSTM32{}xx", name.to_uppercase()));
    flags.extend(family.flags.iter().map(|f| f.to_string()));
    flags.extend(headers.iter().map(|d| format!("-I{d}")));
    flags.extend([format!("-I{hal}/Inc"), format!("-I{device}/Include"), format!("-I{LIBRARY}/core")]);

    let modules = family.modules.split(' ').map(|m| if m == "-" { String::new() } else { format!("_{m}") });
    let mut sources: Vec<String> = modules.map(|m| format!("{hal}/Src/stm32{f4}xx_hal{m}.c")).collect();
    sources.push(format!("{device}/Source/Templates/system_stm32{f4}xx.c"));
    sources.push(format!("{device}/Source/Templates/gcc/startup_stm32{name}xx.s"));
    sources.extend(program.iter().cloned());
    // What clang calls by itself: 64 bits, memcpy
    sources.extend(["arm.c", "builtins.c"].map(|f| format!("{}/fw/{f}", env!("CARGO_MANIFEST_DIR"))));
    let mut objects = Vec::new();
    for (n, source) in sources.iter().enumerate() {
        let object = dir.join(format!("{n}.o")).display().to_string();
        let mut args: Vec<&str> = if source.ends_with(".s") { family.core.to_vec() } else { flags.iter().map(String::as_str).collect() };
        args.extend(["-c", source, "-o", &object]);
        run(&clang(), &args);
        objects.push(object);
    }
    let elf = dir.join("library.elf").display().to_string();
    let script = own(family.script);
    let mut args = vec!["--gc-sections", "-T", &script, "-o", &elf];
    args.extend(objects.iter().map(String::as_str));
    run(&linker, &args);
    run(&objcopy, &["-O", "binary", &elf, dir.join("library.bin").to_str().unwrap()]);
    Some(())
}

/// Runs the only scenario, which has to pass without a complaint. What the terminal has got.
fn played(name: &str, p: &Project) -> String {
    let compiled = compile(p);
    let d = compiled.design.unwrap_or_else(|| panic!("{:#?}", compiled.diags.0));
    let firmware = build_firmware(p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let image = build_with(p, &d, firmware.as_ref()).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let sc = &d.scenarios[0];
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain }).unwrap();
    let report = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap();
    let text = report.nodes[0].consoles.get("term").cloned().unwrap_or_default();
    let faults: Vec<_> = report.nodes[0].log.iter().filter(|l| l.fault).map(|l| format!("{} {}: {}", l.at, l.part, l.text)).collect();
    assert!(report.passed && faults.is_empty(), "{name}: {text}\n{faults:#?}\n{:#?}", report.checks);
    text
}

/// What the program has said, as names and numbers in order. `name` begins with that of the chip.
fn said(family: &Family, name: &str, source: &str) -> Option<Vec<(String, i64)>> {
    let dir: PathBuf = directory(&format!("stm32-library-{name}"));
    let conf = format!("stm32{}xx_hal_conf", family.name);
    if let Ok(template) = std::fs::read_to_string(format!("{LIBRARY}/{}/Inc/{conf}_template.h", family.hal)) {
        std::fs::write(dir.join(format!("{conf}.h")), template).unwrap();
    }
    image(family, &name[..4], &[own(family.program)], &[dir.display().to_string()], &dir)?;
    let mut p = Project::detached();
    p.root = dir;
    p.manifest.device.name = "library".into();
    p.manifest.device.firmware = vec!["library.bin".into()];
    // The parts of the suite of driver tests, a memory on I2C among them
    p.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/drivers/registry"));
    p.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/registry"));
    p.overlay.insert(p.manifest.device.hardware.clone(), source.into());
    let text = &played(name, &p);
    let pairs = text
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(n, v)| (n.to_string(), v.parse().unwrap_or_else(|_| panic!("{name}: {text}"))));
    Some(pairs.collect())
}

/// Names, numbers, and how far off they may be
type Expected<'a> = &'a [(&'a str, i64, i64)];

fn agree(name: &str, said: &[(String, i64)], expected: Expected) {
    let names = |list: &[&str]| list.join(" ");
    assert_eq!(names(&said.iter().map(|s| s.0.as_str()).collect::<Vec<_>>()), names(&expected.iter().map(|e| e.0).collect::<Vec<_>>()));
    for ((n, is), (_, wanted, off)) in said.iter().zip(expected) {
        assert!((is - wanted).abs() <= *off, "{name}: {n} is {is}, not {wanted}");
    }
}

/// A voltage in steps of a converter with 12 bits
fn volts(v: f64) -> i64 {
    (v / 3.3 * 4096.0) as i64
}

fn check(name: &str, chip: &str) {
    let source = format!(
        "use mcu/stm32
use passive, world/bench-supply, world/terminal
device Library {{
    net V3V3 3.3V
    net GND ground
    {chip}
    mcu.PA2 -- tx: TestPoint
    mcu.PA4 -- dac: TestPoint
    mcu.PA1 -- amps: TestPoint
    mcu.PB0 -- mcu.PA6
    mcu.PB1 -- mcu.PA7
    mcu.PA8 -- mcu.PA0
    mcu.PB13 -- low: TestPoint
    harness {{
        supply: BenchSupply
        supply.P -- V3V3
        supply.N -- GND
        shunt: BenchSupply
        shunt.P -- amps.P
        shunt.N -- GND
        term: Terminal(115200baud)
        term.GND -- GND
        term.RX -- tx.P
    }}
}}
scenario it for 110ms {{
    at 0s set supply.volts 3.3V
    at 0s set shunt.volts 1V
    at 80ms set shunt.volts 2V
    expect term \"ready\" by 80ms
    expect term \"done\" by 90ms
}}
"
    );
    let Some(said) = said(&G4, name, &source) else { return };
    // DS12589 table 21: 0.24 mA and 0.139 mA/MHz, 7 % more in the boost mode, through the 50 mohm of the supply
    let reference = 3.3 - 0.05 * 1.07 * (0.24e-3 + 0.139e-3 * 170.0);
    // Millionths; pulses in cycles of 170 MHz; steps of the converters, whose noise is 0.6 of them
    let expected: &[(&str, i64, i64)] = &[
        ("cos", 866_025, 2),
        ("sin", 500_000, 2),
        ("flash", 1, 0),
        ("shaft", 7, 0),
        ("pa4", 1000, 8),      // the DAC behind the 50 ohm of its buffer
        ("injected", 190, 11), // 20 kHz for HAL_Delay(9), which is 9 to 10 ms
        ("pa1", volts(1.0), 4),
        ("broke", 0, 0),
        ("comp", 0, 0),
        ("period", 8500, 1),
        ("high", 3400 - 85, 1), // the dead time comes off the front
        ("left", 0, 0),
        ("scan", 1000, 8),
        ("scan", volts(1.0), 4),
        ("scan", 1000, 8),
        ("scan", volts(1.0), 4),
        ("broke", 1, 0),
        ("moe", 0, 0),
        ("comp", 1, 0),
        ("master", (16.0 * 4096.0 * 2.0 / reference) as i64, 12), // four times the noise of a sum of 16
        ("slave", 16 * 1000, 128),
        ("clock", 170, 1), // 1 MHz
    ];
    agree(name, &said, expected);
}

#[test]
fn st_runs_an_stm32g431() {
    check("g431", G431);
}

#[test]
fn st_runs_an_stm32g474() {
    check(
        "g474",
        "mcu: Stm32g474rb
    mcu.VDD_16 -- V3V3\nmcu.VDD_32 -- V3V3\nmcu.VDD_48 -- V3V3\nmcu.VDD_64 -- V3V3\nmcu.VDDA -- V3V3\nmcu.VREF -- V3V3
    mcu.VBAT -- V3V3\nmcu.VSS_15 -- GND\nmcu.VSS_31 -- GND\nmcu.VSS_47 -- GND\nmcu.VSS_63 -- GND\nmcu.VSSA -- GND",
    );
}

/// The parts that the program `comms.c` talks with; the pins are the signals in this order: transmit and receive of
/// the serial port, clock, out, in and select of either SPI, one wire, data and clock of I2C.
fn comms(chip: &str, more: &str, harness: &str, pins: [&str; 13], expects: &str) -> String {
    let [tx, rx, sck, mosi, miso, cs, sck2, mosi2, miso2, cs2, wire, sda, scl] = pins;
    format!(
        "use mcu/stm32
use passive, world/bench-supply, world/terminal, suite/registers, test/talk
device Comms {{
    net V3V3 3.3V
    net GND ground
    {chip}
    V3V3 -- up_sda: Res(2.2k) -- mcu.{sda}
    V3V3 -- up_scl: Res(2.2k) -- mcu.{scl}
    {more}
    harness {{
        supply: BenchSupply
        supply.P -- V3V3
        supply.N -- GND
        term: Terminal(115200baud)
        term.GND -- GND
        term.uart -- mcu.uart(serial, tx: {tx}, rx: {rx})
        upright: SpiPart
        upright.GND -- GND
        upright.SCK -- mcu.{sck}
        upright.MOSI -- mcu.{mosi}
        upright.MISO -- mcu.{miso}
        upright.CS -- mcu.{cs}
        turned: SpiPart(mode: 6, bits: 16)
        turned.GND -- GND
        turned.SCK -- mcu.{sck2}
        turned.MOSI -- mcu.{mosi2}
        turned.MISO -- mcu.{miso2}
        turned.CS -- mcu.{cs2}
        servo: OneWire(1000000baud, own: 1000000baud)
        servo.GND -- GND
        servo.DATA -- mcu.{wire}
        memory: Registers
        memory.GND -- GND
        memory.SDA -- mcu.{sda}
        memory.SCL -- mcu.{scl}
        {harness}
    }}
}}
scenario it for 700ms {{
    at 0s set supply.volts 3.3V
    at 30ms send servo \"reply\"
    expect servo \"ask\" by 30ms
    expect term \"no more\" by 300ms
    expect term \"ready\" by 600ms
    at 620ms send term \"01234567890123456789\"
    expect term \"done\" by 640ms
    {expects}
}}
"
    )
}
/// What it says on every chip before what is the chip's own
const TALKS: Expected = &[
    ("uart-dma", 1, 0),
    ("wire", 1, 0),
    ("spi", 1, 0),
    ("spi-dma", 1, 0),
    ("spi-interrupts", 1, 0),
    ("spi-wide", 1, 0),
    ("i2c-reads", 1, 0),
    ("i2c-dma", 1, 0),
    ("i2c-interrupts", 1, 0),
    ("i2c-there", 0, 0),  // HAL_OK
    ("i2c-nobody", 1, 0), // HAL_ERROR
    ("crc", 0x0376_e6e7, 0),
];

#[test]
fn st_talks_on_an_stm32g431() {
    let chip = "mcu: Stm32g431cb(hse: 8MHz)
    mcu.VDD_24 -- V3V3\nmcu.VDD_36 -- V3V3\nmcu.VDD_48 -- V3V3\nmcu.VDDA -- V3V3\nmcu.VREF -- V3V3\nmcu.VBAT -- V3V3
    mcu.VSS_23 -- GND\nmcu.VSS_35 -- GND\nmcu.VSS_47 -- GND\nmcu.VSSA -- GND
    mcu.PF0 -- crystal: Res(100k) -- mcu.PF1";
    let bus = "net HIGH
    net LOW
    own: CanDriver
    far: CanDriver
    own.VCC -- V3V3\nown.GND -- GND\nown.S -- on1: Res(1k) -- GND
    far.VCC -- V3V3\nfar.GND -- GND\nfar.S -- on2: Res(1k) -- GND
    mcu.can(net, tx: PA12, rx: PA11) -- own.can
    own.bus -- far.bus
    own.H -- HIGH\nown.L -- LOW
    HIGH -- end1: Res(100ohm) -- LOW
    HIGH -- end2: Res(100ohm) -- LOW
    mcu.PA2 -- itself: Res(100ohm) -- mcu.PA3";
    let friend = "friend: CanNode(0x123, length: 12, fast: 4MHz, mode: 4)
        friend.GND -- GND
        friend.can -- far.can";
    let pins = ["PA9", "PA10", "PB3", "PB5", "PB4", "PB0", "PB13", "PB15", "PB14", "PB12", "PB10", "PB7", "PA15"];
    let source = comms(chip, bus, friend, pins, "at 610ms send friend \"a\"");
    let Some(said) = said(&G4_COMMS, "g431-comms", &source) else { return };
    let own: Expected = &[("lpuart", 1, 0), ("can-queued", 2, 0), ("can-left", 0, 0)];
    let last: Expected = &[
        ("can-identifier", 0x123, 0),
        ("can-length", 9, 0), // the code of 12 bytes
        ("can-fast", 1, 0),
        ("can-first", 'a' as i64, 0),
        ("can-errors", 0, 0),
        ("can-calls", 1, 0),
        ("line", 20, 0),
    ];
    // 4096 * 128 * 8 / 160 MHz = 26.2 ms
    let woken: Expected = &[("uart-dma", 1, 0), ("found", 16, 0), ("woken", 26, 1), ("uart-dma", 1, 0), ("found", 16, 0)];
    agree("g431-comms", &said, &[TALKS, &[("random", 45, 0)], own, woken, own, last].concat());
}

#[test]
fn st_talks_on_an_stm32g031() {
    let chip = "mcu: Stm32g031g8\nmcu.VDD -- V3V3\nmcu.VSS -- GND";
    let more = "V3V3 -- up: Res(1k) -- mcu.PA5\nmcu.PA5 -- down: Res(1k) -- GND
    net WAVE
    mcu.PA6 -- WAVE
    WAVE -- load: Res(10k) -- GND";
    let pins = ["PB6", "PB7", "PB3", "PB5", "PB4", "PB0", "PB8", "PA4", "PA3", "PA8", "PA2", "PA12", "PA11"];
    let source = comms(chip, more, "", pins, "expect frequency WAVE 9.9kHz..10.1kHz from 640ms to 690ms");
    let Some(said) = said(&G0, "g031-comms", &source) else { return };
    let converts: Expected = &[("scan", 2048, 8), ("supply", 3300, 10)];
    let again: Expected = &[("again", 1, 0)]; // HAL_ERROR
    let kept: Expected = &[("kept", 1, 0)];
    // 4096 * 128 * 8 / 64 MHz = 65.5 ms
    let woken: Expected = &[("uart-dma", 1, 0), ("found", 5, 0), ("woken", 65, 1), ("uart-dma", 1, 0), ("found", 5, 0)];
    let line: Expected = &[("line", 20, 0)];
    agree("g031-comms", &said, &[TALKS, converts, again, kept, woken, converts, kept, line].concat());
}

#[test]
fn st_runs_an_stm32f405() {
    let source = "use mcu/stm32f4
use diode/1n4148w, passive, world/bench-supply, world/terminal, suite/registers, test/talk
device Library {
    net V3V3 3.3V
    net GND ground
    mcu: Stm32f405rg(hse: 8MHz)
    mcu.VDD_19 -- V3V3\nmcu.VDD_32 -- V3V3\nmcu.VDD_48 -- V3V3\nmcu.VDD_64 -- V3V3\nmcu.VDDA -- V3V3\nmcu.VBAT -- V3V3
    mcu.VSS_18 -- GND\nmcu.VSS_63 -- GND\nmcu.VSSA -- GND
    mcu.PH0 -- crystal: Res(100k) -- mcu.PH1
    mcu.PA2 -- tx: TestPoint
    mcu.PA1 -- level: TestPoint
    mcu.PA8 -- mcu.PA0
    net SDA
    net SCL
    V3V3 -- up_sda: Res(2.2k) -- SDA
    V3V3 -- up_scl: Res(2.2k) -- SCL
    mcu.PB7 -- SDA\nmcu.PB6 -- SCL\nmcu.PB11 -- SDA\nmcu.PB10 -- SCL
    // Each controller pulls the wire of the bus low through a diode.
    net CAN_WIRE
    V3V3 -- up_can: Res(1k) -- CAN_WIRE
    CAN_WIRE -- one: Diode4148 -- mcu.PA12
    CAN_WIRE -- two: Diode4148 -- mcu.PB13
    CAN_WIRE -- mcu.PA11\nCAN_WIRE -- mcu.PB12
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
        memory.SDA -- SDA
        memory.SCL -- SCL
        echo: SpiPart
        echo.GND -- GND
        echo.SCK -- mcu.PB3
        echo.MISO -- mcu.PB4
        echo.MOSI -- mcu.PB5
        echo.CS -- mcu.PB0
    }
}
scenario it for 1500ms {
    at 0s set supply.volts 3.3V
    at 0s set hand.volts 1V
    expect term \"no more\" by 1300ms
    expect term \"done\" by 1450ms
}
";
    let Some(said) = said(&F4, "f405", source) else { return };
    let expected: Expected = &[
        ("spi", 1, 0),
        ("spi-dma", 1, 0),
        ("i2c-reads", 5, 0),
        ("i2c-interrupts", 5, 0),
        ("i2c-dma", 1, 0),
        ("i2c-there", 0, 0),  // HAL_OK
        ("i2c-nobody", 1, 0), // HAL_ERROR
        ("target-hears", 1, 0),
        ("target-says", 1, 0),
        ("can-waiting", 1, 0),
        ("can-identifier", 0x123, 0),
        ("can", 1, 0),
        ("scan", volts(1.0), 2),
        ("scan", volts(1.21), 2), // DS8626 table 75; the supply gives 3 mV less than 3.3 V under load
        ("scan", volts(1.0), 2),
        ("scan", volts(1.21), 2),
        ("dac", 1000, 1),
        ("wave", 0x200, 1),
        ("wave", 0x600, 1),
        ("wave", 0xa00, 1),
        ("wave", 0xe00, 1),
        ("dac-error", 0, 0),
        ("period", 4200, 1), // 84 MHz / 20 kHz
        ("high", 1700, 1),
        ("flash", 1, 0),
        ("kept", 1, 0),
        ("woken", 49, 1), // 4096 * 8 * 63 / 42 MHz = 49.2 ms
        ("kept", 1, 0),
    ];
    agree("f405", &said, expected);
}

/// Examples of ST that compare what the chip has computed with values of ST. They light the LED of the board
/// at PA5 when all are right, and stop in the dark if not.
#[test]
fn examples_of_st_find_their_values() {
    let examples = format!("{LIBRARY}/cube/Projects/NUCLEO-G431RB/Examples");
    if !Path::new(&examples).exists() {
        eprintln!("skipped: ST's examples are not installed, see tools/st-library.sh");
        return;
    }
    // By interrupt and by DMA; the others of these directories have been tried by hand.
    let names =
        ["FMAC/FMAC_FIR_PollingToIT", "FMAC/FMAC_IIR_PollingToDMA", "CRC/CRC_Bytes_Stream_7bit_CRC", "CRC/CRC_Data_Reversing_16bit_CRC"];
    std::thread::scope(|all| {
        for name in names {
            let examples = &examples;
            all.spawn(move || lights_up(examples, name));
        }
    });
}

fn lights_up(examples: &str, name: &str) {
    let short = name.split('/').next_back().unwrap();
    let (home, dir) = (format!("{examples}/{name}"), directory(&format!("stm32-example-{short}")));
    let mut program: Vec<String> = ["main.c", "stm32g4xx_it.c", "stm32g4xx_hal_msp.c"].iter().map(|f| format!("{home}/Src/{f}")).collect();
    program.push(format!("{LIBRARY}/board/stm32g4xx_nucleo.c"));
    program.push(own("stm32_library/example.c"));
    if image(&G4_EXAMPLES, "g431", &program, &[format!("{home}/Inc"), format!("{LIBRARY}/board")], &dir).is_none() {
        return;
    }
    let mut p = Project::detached();
    p.root = dir;
    p.manifest.device.name = "example".into();
    p.manifest.device.firmware = vec!["library.bin".into()];
    let source = format!(
        "use mcu/stm32
use passive, world/bench-supply
device Example {{
    net V3V3 3.3V
    net GND ground
    net LED
    {G431}
    mcu.PA5 -- LED -- led: Res(1k) -- GND
    harness {{
        supply: BenchSupply
        supply.P -- V3V3
        supply.N -- GND
    }}
}}
scenario it for 40ms {{
    at 0s set supply.volts 3.3V
    expect volts LED 3.1V..3.4V from 30ms
}}
"
    );
    p.overlay.insert(p.manifest.device.hardware.clone(), source);
    played(short, &p);
}
