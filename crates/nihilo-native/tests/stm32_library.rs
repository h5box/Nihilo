//! ST's own library as a witness for the models of the STM32G4: its people read the same manual and have
//! never seen our models. `tools/st-library.sh` fetches it; nothing of it is in this repository.

mod cpu;

use cpu::{clang, directory, referee, run};
use nihilo_ir::Fidelity;
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, run_scenario};
use std::path::{Path, PathBuf};

const LIBRARY: &str = "/opt/nihilo-st";
const MODULES: &str = "- cortex rcc rcc_ex gpio pwr pwr_ex flash flash_ex uart uart_ex tim tim_ex adc adc_ex dac dac_ex comp cordic crc crc_ex fmac exti dma dma_ex";

const G431: &str = "mcu: Stm32g431cb
    mcu.VDD_24 -- V3V3\nmcu.VDD_36 -- V3V3\nmcu.VDD_48 -- V3V3\nmcu.VDDA -- V3V3\nmcu.VREF -- V3V3\nmcu.VBAT -- V3V3
    mcu.VSS_23 -- GND\nmcu.VSS_35 -- GND\nmcu.VSS_47 -- GND\nmcu.VSSA -- GND";

/// Translates the library and `program`, whose headers are in `headers`, for the chip `name`, such as `g431`,
/// with the start-up code of ST.
fn image(name: &str, program: &[String], headers: &[String], dir: &Path) -> Option<()> {
    if !Path::new(LIBRARY).exists() {
        eprintln!("skipped: ST's library is not installed, see tools/st-library.sh");
        return None;
    }
    let linker = referee(&["ld.lld", "ld.lld-18"])?;
    let objcopy = referee(&["llvm-objcopy", "llvm-objcopy-18", "llvm-objcopy-19", "llvm-objcopy-20"])?;
    let own = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/stm32_library");

    let core = ["--target=thumbv7em-none-eabihf", "-mcpu=cortex-m4", "-mfpu=fpv4-sp-d16"];
    let mut flags: Vec<String> = core.iter().map(|f| f.to_string()).collect();
    // Warnings in the code of others are not ours to mend.
    flags.extend(
        ["-Os", "-ffunction-sections", "-fdata-sections", "-ffreestanding", "-w", "-DUSE_HAL_DRIVER", "-DUSE_NUCLEO_64"].map(String::from),
    );
    flags.push(format!("-DSTM32{}xx", name.to_uppercase()));
    flags.extend(headers.iter().map(|d| format!("-I{d}")));
    flags.extend(["hal/Inc", "device/Include", "core"].map(|d| format!("-I{LIBRARY}/{d}")));

    let hal =
        MODULES.split(' ').map(|m| format!("{LIBRARY}/hal/Src/stm32g4xx_hal{}.c", if m == "-" { String::new() } else { format!("_{m}") }));
    let mut sources: Vec<String> = hal.collect();
    sources.push(format!("{LIBRARY}/device/Source/Templates/system_stm32g4xx.c"));
    sources.push(format!("{LIBRARY}/device/Source/Templates/gcc/startup_stm32{name}xx.s"));
    sources.extend(program.iter().cloned());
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

/// What the program has said, as names and numbers in order.
fn said(name: &str, chip: &str) -> Option<Vec<(String, i64)>> {
    let dir: PathBuf = directory(&format!("stm32-library-{name}"));
    if Path::new(LIBRARY).exists() {
        let template = std::fs::read_to_string(format!("{LIBRARY}/hal/Inc/stm32g4xx_hal_conf_template.h")).unwrap();
        std::fs::write(dir.join("stm32g4xx_hal_conf.h"), template).unwrap();
    }
    let program = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/stm32_library/library.c");
    image(name, &[program.into()], &[dir.display().to_string()], &dir)?;
    let mut p = Project::detached();
    p.root = dir;
    p.manifest.device.name = "library".into();
    p.manifest.device.firmware = vec!["library.bin".into()];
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
    p.overlay.insert(p.manifest.device.hardware.clone(), source);
    let text = &played(name, &p);
    let pairs = text.lines().filter_map(|l| l.split_once('=')).map(|(n, v)| (n.to_string(), v.parse().unwrap()));
    Some(pairs.collect())
}

fn check(name: &str, chip: &str) {
    let Some(said) = said(name, chip) else { return };
    let volts = |v: f64| (v / 3.3 * 4096.0) as i64;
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
    ];
    let names = |list: &[&str]| list.join(" ");
    assert_eq!(names(&said.iter().map(|s| s.0.as_str()).collect::<Vec<_>>()), names(&expected.iter().map(|e| e.0).collect::<Vec<_>>()));
    for ((n, is), (_, wanted, off)) in said.iter().zip(expected) {
        assert!((is - wanted).abs() <= *off, "{name}: {n} is {is}, not {wanted}");
    }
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
    program.push(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/stm32_library/example.c").into());
    if image("g431", &program, &[format!("{home}/Inc"), format!("{LIBRARY}/board")], &dir).is_none() {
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
