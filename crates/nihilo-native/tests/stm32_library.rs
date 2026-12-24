//! ST's own library as a witness for the models of the STM32G4 and the STM32F405: its people read the same manual and have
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
    /// The directory with our program for it
    own: &'static str,
    flags: &'static [&'static str],
}

const G4: Family = Family {
    name: "g4",
    hal: "hal",
    device: "device",
    modules: "- cortex rcc rcc_ex gpio pwr pwr_ex flash flash_ex uart uart_ex tim tim_ex adc adc_ex dac dac_ex comp cordic dma dma_ex",
    own: "stm32_library",
    flags: &[],
};
const F4: Family = Family {
    name: "f4",
    hal: "hal-f4",
    device: "device-f4",
    modules: "- cortex rcc rcc_ex gpio pwr pwr_ex flash flash_ex uart spi i2c can adc adc_ex dac dac_ex tim tim_ex dma dma_ex iwdg wwdg",
    own: "stm32f4_library",
    flags: &["-DHSE_VALUE=8000000"],
};

/// Translates the library and our program for the chip `name`, such as `g431`, with the start-up code of ST.
fn image(family: &Family, name: &str, dir: &Path) -> Option<()> {
    let (f4, hal, device) = (family.name, format!("{LIBRARY}/{}", family.hal), format!("{LIBRARY}/{}", family.device));
    if !Path::new(&hal).exists() {
        eprintln!("skipped: ST's library for the STM32{} is not installed, see tools/st-library.sh", f4.to_uppercase());
        return None;
    }
    let linker = referee(&["ld.lld", "ld.lld-18"])?;
    let objcopy = referee(&["llvm-objcopy", "llvm-objcopy-18", "llvm-objcopy-19", "llvm-objcopy-20"])?;
    let own = format!("{}/tests/{}", env!("CARGO_MANIFEST_DIR"), family.own);
    let template = std::fs::read_to_string(format!("{hal}/Inc/stm32{f4}xx_hal_conf_template.h")).unwrap();
    std::fs::write(dir.join(format!("stm32{f4}xx_hal_conf.h")), template).unwrap();

    let core = ["--target=thumbv7em-none-eabihf", "-mcpu=cortex-m4", "-mfpu=fpv4-sp-d16"];
    let mut flags: Vec<String> = core.iter().map(|f| f.to_string()).collect();
    // Warnings in the code of others are not ours to mend.
    flags.extend(["-Os", "-ffunction-sections", "-fdata-sections", "-ffreestanding", "-w", "-DUSE_HAL_DRIVER"].map(String::from));
    flags.push(format!("-DSTM32{}xx", name.to_uppercase()));
    flags.extend(family.flags.iter().map(|f| f.to_string()));
    flags.push(format!("-I{}", dir.display()));
    flags.extend([format!("-I{hal}/Inc"), format!("-I{device}/Include"), format!("-I{LIBRARY}/core")]);

    let modules = family.modules.split(' ').map(|m| if m == "-" { String::new() } else { format!("_{m}") });
    let mut sources: Vec<String> = modules.map(|m| format!("{hal}/Src/stm32{f4}xx_hal{m}.c")).collect();
    sources.push(format!("{device}/Source/Templates/system_stm32{f4}xx.c"));
    sources.push(format!("{device}/Source/Templates/gcc/startup_stm32{name}xx.s"));
    sources.push(format!("{own}/library.c"));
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
    let script = format!("{own}/library.ld");
    let mut args = vec!["--gc-sections", "-T", &script, "-o", &elf];
    args.extend(objects.iter().map(String::as_str));
    run(&linker, &args);
    run(&objcopy, &["-O", "binary", &elf, dir.join("library.bin").to_str().unwrap()]);
    Some(())
}

/// What the program has said, as names and numbers in order.
fn said(family: &Family, name: &str, source: &str) -> Option<Vec<(String, i64)>> {
    let dir: PathBuf = directory(&format!("stm32-library-{name}"));
    image(family, name, &dir)?;
    let mut p = Project::detached();
    p.root = dir;
    p.manifest.device.name = "library".into();
    p.manifest.device.firmware = vec!["library.bin".into()];
    // The parts of the suite of driver tests, a memory on I2C among them
    p.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/drivers/registry"));
    p.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/registry"));
    p.overlay.insert(p.manifest.device.hardware.clone(), source.into());
    let compiled = compile(&p);
    let d = compiled.design.unwrap_or_else(|| panic!("{:#?}", compiled.diags.0));
    let firmware = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let image = build_with(&p, &d, firmware.as_ref()).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let sc = &d.scenarios[0];
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain }).unwrap();
    let report = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap();
    let text = &report.nodes[0].consoles["term"];
    let faults: Vec<_> = report.nodes[0].log.iter().filter(|l| l.fault).map(|l| format!("{} {}: {}", l.at, l.part, l.text)).collect();
    assert!(report.passed && faults.is_empty(), "{name}: {text}\n{faults:#?}");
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
    ];
    agree(name, &said, expected);
}

#[test]
fn st_runs_an_stm32g431() {
    check(
        "g431",
        "mcu: Stm32g431cb
    mcu.VDD_24 -- V3V3\nmcu.VDD_36 -- V3V3\nmcu.VDD_48 -- V3V3\nmcu.VDDA -- V3V3\nmcu.VREF -- V3V3\nmcu.VBAT -- V3V3
    mcu.VSS_23 -- GND\nmcu.VSS_35 -- GND\nmcu.VSS_47 -- GND\nmcu.VSSA -- GND",
    );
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
