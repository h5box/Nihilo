//! One suite of driver tests for every chip. `drivers/NAME.nhl` is a device with a gap where the chip
//! belongs and scenarios that say what has to happen, `drivers/NAME.c` its program, which knows
//! nothing but hal.h. A chip that lacks something is left out by the `HAL_HAS_..` of its hal_mcu.h,
//! and the summary says so.
//!
//! A new chip needs a line in `CHIPS`, and a new function of the drivers a pair of files.
//! `NIHILO_DRIVERS=uart,stm32g431` takes only what is named.

use nihilo_ir::{Diag, Fidelity};
use nihilo_lang::{Project, compile};
use nihilo_native::firmware::clock_from;
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, findings, run_scenario};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Chip {
    name: &'static str,
    package: &'static str,
    /// The macro by which the drivers of a package for several chips tell them apart
    define: &'static str,
    /// It and its supplies, between `V3V3` and `GND`; what stands for a crystal keeps its pins.
    wiring: &'static str,
    /// For a pin that can stop the bridge of a motor by itself
    trip: &'static str,
    /// The program in its flash: where it begins, and where hal_store.h keeps one block after the other. None: it keeps none.
    keeps: Option<(u32, &'static [u32])>,
    /// Time before main() that the chip spends on itself, ms. Everything the scenarios say happens so much later.
    boots: u32,
}

const CHIPS: &[Chip] = &[
    Chip {
        name: "ch32v003",
        package: "mcu/ch32v003",
        define: "",
        wiring: "mcu: Ch32v003\nmcu.VDD -- V3V3\nmcu.VSS -- GND\n",
        trip: "",
        keeps: None,
        boots: 0,
    },
    Chip {
        name: "esp32c3",
        package: "mcu/esp32c3",
        define: "",
        wiring: "mcu: Esp32c3Mini1\nmcu.3V3 -- V3V3\nmcu.GND -- GND
                 V3V3 -- ren: Res(10k) -- mcu.EN\nV3V3 -- r8: Res(10k) -- mcu.IO8\n",
        trip: "",
        keeps: Some((0x4200_0000, &[0x423f_f000, 0x423f_e000])),
        // Its ROM tells about itself at 115200 baud, and hal_uart_init() waits for the end of that.
        boots: 21,
    },
    Chip {
        name: "stm32g431",
        package: "mcu/stm32",
        define: "STM32G431",
        wiring: "mcu: Stm32g431cb(hse: 8MHz)
                 mcu.VDD_24 -- V3V3\nmcu.VDD_36 -- V3V3\nmcu.VDD_48 -- V3V3\nmcu.VDDA -- V3V3\nmcu.VREF -- V3V3\nmcu.VBAT -- V3V3
                 mcu.VSS_23 -- GND\nmcu.VSS_35 -- GND\nmcu.VSS_47 -- GND\nmcu.VSSA -- GND
                 mcu.PF0 -- crystal: Res(100k) -- mcu.PF1\n",
        trip: "mcu.in(trip, pin: PB12)",
        keeps: Some((0x0800_0000, &[0x0801_f800, 0x0801_f000])),
        boots: 0,
    },
    Chip {
        name: "stm32g474",
        package: "mcu/stm32",
        define: "STM32G474",
        wiring: "mcu: Stm32g474rb(hse: 8MHz)
                 mcu.VDD_16 -- V3V3\nmcu.VDD_32 -- V3V3\nmcu.VDD_48 -- V3V3\nmcu.VDD_64 -- V3V3
                 mcu.VDDA -- V3V3\nmcu.VREF -- V3V3\nmcu.VBAT -- V3V3
                 mcu.VSS_15 -- GND\nmcu.VSS_31 -- GND\nmcu.VSS_47 -- GND\nmcu.VSS_63 -- GND\nmcu.VSSA -- GND
                 mcu.PF0 -- crystal: Res(100k) -- mcu.PF1\n",
        trip: "mcu.in(trip, pin: PB12)",
        keeps: Some((0x0800_0000, &[0x0800_f800, 0x0800_f000])),
        boots: 0,
    },
    Chip {
        name: "stm32g031",
        package: "mcu/stm32",
        define: "STM32G031",
        wiring: "mcu: Stm32g031g8\nmcu.VDD -- V3V3\nmcu.VSS -- GND\n",
        trip: "",
        keeps: Some((0x0800_0000, &[0x0800_f800, 0x0800_f000])),
        boots: 0,
    },
    Chip {
        name: "stm32f405",
        package: "mcu/stm32f4",
        define: "",
        wiring: "mcu: Stm32f405rg(hse: 8MHz)
                 mcu.VDD_19 -- V3V3\nmcu.VDD_32 -- V3V3\nmcu.VDD_48 -- V3V3\nmcu.VDD_64 -- V3V3
                 mcu.VDDA -- V3V3\nmcu.VBAT -- V3V3
                 mcu.VSS_18 -- GND\nmcu.VSS_63 -- GND\nmcu.VSSA -- GND
                 mcu.PH0 -- crystal: Res(100k) -- mcu.PH1\n",
        trip: "mcu.in(trip, pin: PB12)",
        keeps: Some((
            0x0800_0000,
            &[0x080c_0000, 0x080c_0800, 0x080c_1000, 0x080c_1800, 0x080e_0000, 0x080e_0800, 0x080e_1000, 0x080e_1800],
        )),
        boots: 0,
    },
    Chip {
        name: "stm32f103",
        package: "mcu/stm32f103",
        define: "",
        wiring: "mcu: Stm32f103c8(hse: 8MHz)
                 mcu.VDD_24 -- V3V3\nmcu.VDD_36 -- V3V3\nmcu.VDD_48 -- V3V3\nmcu.VDDA -- V3V3\nmcu.VBAT -- V3V3
                 mcu.VSS_23 -- GND\nmcu.VSS_35 -- GND\nmcu.VSS_47 -- GND\nmcu.VSSA -- GND
                 mcu.PD0 -- crystal: Res(100k) -- mcu.PD1\n",
        trip: "",
        keeps: None,
        boots: 0,
    },
    Chip {
        name: "at32m412",
        package: "mcu/at32m41x",
        define: "",
        wiring: "mcu: At32m412cb(hse: 8MHz)\nmcu.VDD -- V3V3\nmcu.VSS -- GND
                 mcu.PF0 -- crystal: Res(100k) -- mcu.PF1\n",
        trip: "mcu.in(trip, pin: PB12)",
        keeps: Some((0x0800_0000, &[0x0801_f000, 0x0801_f800])),
        boots: 1,
    },
    Chip {
        name: "at32m416",
        package: "mcu/at32m41x",
        define: "",
        wiring: "mcu: At32m416kb(hse: 8MHz)\nmcu.VDD -- V3V3\nmcu.VSS -- GND
                 mcu.PF0 -- crystal: Res(100k) -- mcu.PF1\n",
        trip: "mcu.in(trip, pin: PA6)",
        keeps: Some((0x0800_0000, &[0x0801_f000, 0x0801_f800])),
        boots: 1,
    },
    Chip {
        name: "rp2354a",
        package: "mcu/rp2350",
        define: "",
        wiring: "net V1V1 1.1V\nnet QUIET 3.3V\nmcu: Rp2354a(crystal: 12MHz)
                 mcu.IOVDD_1 -- V3V3\nmcu.IOVDD_11 -- V3V3\nmcu.IOVDD_20 -- V3V3\nmcu.IOVDD_30 -- V3V3\nmcu.IOVDD_38 -- V3V3
                 mcu.IOVDD_45 -- V3V3\nmcu.QSPI_IOVDD -- V3V3\nmcu.USB_OTP_VDD -- V3V3\nmcu.ADC_AVDD -- V3V3
                 mcu.VREG_VIN -- V3V3\nmcu.VREG_AVDD -- QUIET -- filter: Res(47ohm) -- V3V3
                 mcu.VREG_LX -- coil: Coil3u3 -- V1V1\nmcu.VREG_FB -- V1V1
                 mcu.DVDD_6 -- V1V1\nmcu.DVDD_23 -- V1V1\nmcu.DVDD_39 -- V1V1\nmcu.VREG_PGND -- GND\nmcu.GND -- GND
                 mcu.XIN -- cx1: Cap(33pF) -- GND\nmcu.XOUT -- cx2: Cap(33pF) -- GND
                 y: Crystal3225(12MHz)\ny.X1 -- mcu.XIN\ny.X2 -- mcu.XOUT\ny.GND -- GND\n",
        trip: "",
        keeps: Some((0x1000_0000, &[0x101f_f000, 0x101f_e000])),
        // Of that the ROM takes 3 ms, clearing the RAM and the crystal the rest.
        boots: 8,
    },
    Chip {
        name: "rp2040",
        package: "mcu/rp2040",
        define: "",
        // The model of the chip has the flash: nothing hangs at its pins here.
        wiring: "net V1V1 1.1V\nmcu: Rp2040(crystal: 12MHz)
                 mcu.IOVDD_1 -- V3V3\nmcu.IOVDD_10 -- V3V3\nmcu.IOVDD_22 -- V3V3\nmcu.IOVDD_33 -- V3V3\nmcu.IOVDD_42 -- V3V3
                 mcu.IOVDD_49 -- V3V3\nmcu.USB_VDD -- V3V3\nmcu.ADC_AVDD -- V3V3\nmcu.VREG_VIN -- V3V3\nmcu.TESTEN -- GND
                 mcu.VREG_VOUT -- V1V1\nmcu.DVDD_23 -- V1V1\nmcu.DVDD_50 -- V1V1\nmcu.GND -- GND
                 mcu.XIN -- cx1: Cap(33pF) -- GND\nmcu.XOUT -- cx2: Cap(33pF) -- GND
                 y: Crystal3225(12MHz)\ny.X1 -- mcu.XIN\ny.X2 -- mcu.XOUT\ny.GND -- GND\n",
        trip: "",
        keeps: Some((0x1000_0100, &[0x101f_f000, 0x101f_e000])),
        boots: 8,
    },
];

const SUPPLY: &str = "
    harness {
        supply: BenchSupply
        supply.P -- V3V3
        supply.N -- GND
    }
";
/// The terminal that every program talks to, but for one that comes with `@bare` in place of `@chip`.
const TERMINAL: &str = "
    harness {
        term: Terminal(115200baud)
        term.GND -- GND
        term.uart -- mcu.uart(serial)
    }
";

fn here(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(path)
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// What stands in the lines `//! WORD ..` at the head of a device.
fn told<'t>(text: &'t str, word: &str) -> Vec<&'t str> {
    let heads = text.lines().take_while(|l| l.starts_with("//!"));
    heads.filter_map(|l| l.strip_prefix("//! ")?.strip_prefix(word)?.strip_prefix(' ')).map(str::trim).collect()
}

fn shown(d: &Diag) -> String {
    format!("{} {} ({})", d.code, d.message, d.help.as_deref().unwrap_or("no hint"))
}

/// The device of a case with a chip in it.
fn project(chip: &Chip, case: &str, text: &str) -> Project {
    let mut p = Project::detached();
    p.root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("drivers").join(chip.name).join(case);
    p.registry.add_dir(&here("registry"));
    p.registry.add_dir(&here("drivers/registry"));
    p.manifest.device.name = case.into();
    p.manifest.device.firmware = vec!["fw/main.c".into()];
    let text = later(text, chip.boots);
    let wired = text
        .replacen("    @chip\n", &format!("    @bare\n{TERMINAL}"), 1)
        .replacen("    @bare\n", &format!("net V3V3 3.3V\nnet GND ground\n{}{SUPPLY}", chip.wiring), 1)
        .replace("@trip", chip.trip)
        .replace("    @on\n", "    at 0s set supply.volts 3.3V\n");
    let used = format!("use {}\nuse crystal/yxc-3225, passive, suite/coil, world/bench-supply, world/terminal\n", chip.package);
    p.overlay.insert(p.manifest.device.hardware.clone(), used + &wired);
    p.overlay.insert("fw/main.c".into(), read(&here(&format!("drivers/{case}.c"))));
    p.overlay.insert("fw/say.h".into(), read(&here("drivers/say.h")));
    p
}

/// The scenarios of a device with every time so many ms later, but for the supply that comes at 0.
fn later(text: &str, by: u32) -> String {
    let mut out = String::new();
    let mut inside = false;
    for line in text.lines() {
        inside = (inside || line.starts_with("scenario")) && line != "}";
        let mut before = "";
        for word in line.split_inclusive(' ') {
            let time = word.trim_end().strip_suffix("ms").and_then(|n| n.parse::<u32>().ok());
            match time.filter(|_| inside && ["at", "by", "from", "to", "for"].contains(&before)) {
                Some(ms) => out += &word.replacen(&ms.to_string(), &(ms + by).to_string(), 1),
                None => out += word,
            }
            before = word.trim();
        }
        out.push('\n');
    }
    out
}

#[test]
fn a_chip_that_starts_later_gets_a_later_scenario() {
    let text = "device A {\n    r: Res(10k) // for 5ms\n}\nscenario it for 60ms {\n    @on\n    at 5ms set x.y 7ms\n    expect term \"by 3ms\" from 10ms to 20ms // by 1ms\n}\n";
    let wanted = "device A {\n    r: Res(10k) // for 5ms\n}\nscenario it for 87ms {\n    @on\n    at 32ms set x.y 7ms\n    expect term \"by 3ms\" from 37ms to 47ms // by 28ms\n}\n";
    assert_eq!(later(text, 27), wanted);
    assert_eq!(later(text, 0), text);
}

/// With `wraps_ms` the clock of the firmware begins anew so long after its start.
fn attempt(chip: &Chip, case: &str, text: &str, wraps_ms: u32) -> Result<(), String> {
    let p = project(chip, case, text);
    let all = |d: &[Diag]| d.iter().filter(|d| d.is_error()).map(shown).collect::<Vec<_>>().join("\n");
    let compiled = compile(&p);
    let d = compiled.design.ok_or_else(|| all(&compiled.diags.0))?;
    let d = if wraps_ms > 0 { clock_from(&d, wraps_ms.wrapping_neg()) } else { d };
    let firmware = build_firmware(&p, &d).map_err(|e| all(&e.0))?;
    let image = build_with(&p, &d, firmware.as_ref()).map_err(|e| all(&e.0))?;
    let hears = told(text, "hears");
    let mut wrong = Vec::new();
    for sc in &d.scenarios {
        let start = SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain };
        let run = Session::start(&image, &d, &start).and_then(|mut s| run_scenario(&mut s, &d, sc, &RunOptions::default()));
        let report = run.map_err(|e| shown(&e))?;
        let before = wrong.len();
        wrong.extend(report.checks.iter().filter(|e| !e.passed).map(|e| format!("{}: {}: {}", sc.name, e.text, e.measured)));
        let node = &report.nodes[0];
        wrong.extend(node.log.iter().filter(|l| l.fault).map(|l| format!("{}: {} at {:.6} s: {}", sc.name, l.part, l.at, l.text)));
        // What the parts around it have noted, one after the other.
        let mut log = node.log.iter();
        for h in &hears {
            if !log.any(|l| format!("{}: {}", l.part, l.text).starts_with(h)) {
                wrong.push(format!("{}: nobody has noted `{h}` at its place", sc.name));
            }
        }
        // Two outputs that work against each other, for one. S001 is what the checks above have said.
        wrong.extend(
            findings(&d, std::slice::from_ref(&report)).0.iter().filter(|d| d.is_error()).map(|d| format!("{}: {}", sc.name, shown(d))),
        );
        let node = &report.nodes[0];
        if wrong.len() > before {
            wrong.push(format!("the terminal has got {:?}", node.consoles.get("term")));
            wrong.extend(node.log.iter().take(20).map(|l| format!("    {}: {}", l.part, l.text)));
        }
    }
    if wrong.is_empty() { Ok(()) } else { Err(wrong.join("\n")) }
}

fn cases() -> Vec<(String, String)> {
    let files = std::fs::read_dir(here("drivers")).unwrap().map(|f| f.unwrap().path());
    let mut out: Vec<(String, String)> = files
        .filter(|f| f.extension().is_some_and(|e| e == "nhl"))
        .map(|f| (f.file_stem().unwrap().to_str().unwrap().to_string(), read(&f)))
        .collect();
    out.sort();
    out
}

/// What the hal_mcu.h of a chip says it has: its lines `#define HAL_HAS_..`, without those that a condition
/// leaves out. Conditions ask only which chip it is.
fn has(chip: &Chip) -> BTreeSet<String> {
    let text = read(&here("../../../registry").join(chip.package).join("fw/hal_mcu.h"));
    let is = |name: &str| !chip.define.is_empty() && name.trim() == chip.define;
    let any = |names: &str| names.split("||").any(|n| is(n.trim().strip_prefix("defined").unwrap_or(n)));
    let (mut found, mut open) = (BTreeSet::new(), Vec::new());
    for line in text.lines() {
        // Whether this part counts, and whether one of its alternatives has counted.
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "#if" => open.push((any(rest), any(rest))),
            "#ifdef" => open.push((is(rest), is(rest))),
            "#ifndef" => open.push((!is(rest), !is(rest))),
            "#elif" => {
                let (_, before) = open.pop().unwrap();
                open.push((!before && any(rest), before || any(rest)));
            }
            "#else" => {
                let (_, before) = open.pop().unwrap();
                open.push((!before, true));
            }
            "#endif" => drop(open.pop().unwrap()),
            "#define" if rest.starts_with("HAL_HAS_") && open.iter().all(|o| o.0) => drop(found.insert(rest.trim().to_string())),
            _ => {}
        }
    }
    found
}

#[test]
fn every_chip_does_what_hal_h_promises() {
    every_chip(|_| true, 0);
}

/// A device that gets a new program keeps what its user has set: hal_store.h says where a block stands in each chip, this what it looks like there. No program reaches so far.
/// If this fails do not change the numbers here: devices that are sold have them.
#[test]
fn settings_stay_where_an_older_program_has_left_them() {
    // CRC-32 over the second word and the five bytes of the block, filled up with zeros: binascii.crc32 of Python.
    const SUMS: [u32; 8] = [0x527f_405f, 0x7a15_0b43, 0xd4e3_cf88, 0x2ac1_9d7b, 0x8437_59b0, 0xac5d_12ac, 0x02ab_d667, 0x8b68_b10b];
    let promised = read(&here("../fw/hal_store.h"));
    let text = "device Keeps {\n    @chip\n}\nscenario it for 9000ms {\n    @on\n    expect term \"KEPT\" by 8900ms\n}\n";
    for chip in CHIPS {
        assert_eq!(chip.keeps.is_some(), has(chip).contains("HAL_HAS_STORE"), "{}", chip.name);
        let Some((begins, places)) = chip.keeps else { continue };
        let least = *places.iter().min().unwrap();
        // The line of the chip has each piece of flash.
        let line = promised.lines().find(|l| l.to_lowercase().contains(chip.name)).unwrap_or_else(|| panic!("{}", chip.name));
        for (i, at) in places.iter().enumerate().filter(|(_, at)| *at % 0x20000 == 0 || places.len() == 2) {
            assert!(line.contains(&format!("{at:#010x}")), "{} {i}: {line}", chip.name);
        }

        let kept: String = (1..=places.len()).map(|n| format!(" {:08x} {n:05x}005 04030201 00000005\\n", SUMS[n - 1])).collect();
        let mut p = project(chip, "store", &text.replace("KEPT", &kept));
        p.root = p.root.with_file_name("places");
        let list = places.iter().map(|at| format!("{at:#x}")).collect::<Vec<_>>().join(", ");
        let program = format!(
            "#include \"say.h\"\n#include \"hal_store.h\"\nstatic const uint32_t AT[] = {{{list}}};\n\
             int main(void) {{\n    say_begin();\n    for (unsigned i = 0; i < sizeof AT / sizeof *AT; i++) {{\n\
             hal_store_write((const uint8_t[]){{1, 2, 3, 4, 5}}, 5);\n\
             for (unsigned k = 0; k < 4; k++)\n say_hex(((const volatile uint32_t *)AT[i])[k], 8);\n\
             say(\"\\n\");\n    }}\n    rest();\n}}\n"
        );
        p.overlay.insert("fw/main.c".into(), program);
        let d = compile(&p).design.unwrap();
        let firmware = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{}: {e:?}", chip.name));
        let image = build_with(&p, &d, firmware.as_ref()).unwrap();
        let sc = &d.scenarios[0];
        let start = SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain };
        let report = run_scenario(&mut Session::start(&image, &d, &start).unwrap(), &d, sc, &RunOptions::default()).unwrap();
        assert!(report.passed, "{}: {:?}", chip.name, report.checks);

        // What does not fit is refused, and up to the first of them everything fits.
        let all = least - begins;
        p.overlay.insert(
            "fw/main.c".into(),
            format!("const unsigned char big[{all}] = {{1}};\nint main(void) {{\n    volatile int i = 5;\n    return big[i];\n}}\n"),
        );
        let refused = build_firmware(&p, &compile(&p).design.unwrap()).unwrap_err();
        assert!(refused.0.iter().any(|d| d.code == "S012" && d.data["available"] == all), "{}: {refused:?}", chip.name);
    }
}

/// 49.7 days after the start. The programs of the other cases take the clock for the time since then.
#[test]
fn a_clock_that_begins_anew_disturbs_no_driver() {
    every_chip(|case| ["half", "i2c", "sleep", "time", "uart"].contains(&case), 60);
}

fn every_chip(takes: fn(&str) -> bool, wraps_ms: u32) {
    let wanted = std::env::var("NIHILO_DRIVERS").unwrap_or_default();
    let wanted: Vec<&str> = wanted.split(',').map(str::trim).filter(|w| !w.is_empty()).collect();
    let chosen = |names: &[&str], one: &str| !wanted.iter().any(|w| names.contains(w)) || wanted.contains(&one);
    let cases = cases();
    let (case_names, chip_names): (Vec<&str>, Vec<&str>) =
        (cases.iter().map(|c| c.0.as_str()).collect(), CHIPS.iter().map(|c| c.name).collect());
    assert!(wanted.iter().all(|w| case_names.contains(w) || chip_names.contains(w)), "NIHILO_DRIVERS: {case_names:?} and {chip_names:?}");

    let (mut trials, mut summary) = (Vec::new(), Vec::new());
    for chip in CHIPS.iter().filter(|c| chosen(&chip_names, c.name)) {
        let has = has(chip);
        for (name, text) in cases.iter().filter(|c| takes(&c.0) && chosen(&case_names, &c.0)) {
            match told(text, "needs").into_iter().find(|n| !has.contains(*n)) {
                Some(lacks) => summary.push(format!("{} {name}: left out, the chip has no {lacks}", chip.name)),
                None => trials.push((chip, name, text)),
            }
        }
    }
    let (next, results) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, usize::from).min(trials.len()) {
            s.spawn(|| {
                while let Some((chip, name, text)) = trials.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let result = attempt(chip, name, text, wraps_ms);
                    results.lock().unwrap().push((format!("{} {name}", chip.name), result));
                }
            });
        }
    });
    let mut failures = Vec::new();
    for (name, result) in results.into_inner().unwrap() {
        summary.push(format!("{name}: {}", if result.is_ok() { "ok" } else { "FAILED" }));
        failures.extend(result.err().map(|e| format!("{name}\n    {}", e.replace('\n', "\n    "))));
    }
    summary.sort();
    failures.sort();
    println!("{}", summary.join("\n"));
    assert!(failures.is_empty(), "{} of {} failed:\n{}", failures.len(), trials.len(), failures.join("\n"));
}

/// The program hangs at once, each time anew; what it says before is all that the scenario waits for.
#[test]
fn a_watchdog_that_bites_again_and_again_is_told() {
    let hangs = "#include \"say.h\"\nint main(void) {\n    say_begin();\n    say(\"here\\n\");\n    hal_watchdog_start(50);\n    for (;;) {\n    }\n}\n";
    let text = "device Hangs {\n    @chip\n}\nscenario it for 500ms {\n    @on\n    expect term \"here\" by 40ms\n}\n";
    let bites = |chip: &Chip, p: &Project| {
        let d = compile(p).design.unwrap();
        let firmware = build_firmware(p, &d).unwrap_or_else(|e| panic!("{}: {e:?}", chip.name));
        let image = build_with(p, &d, firmware.as_ref()).unwrap();
        let sc = &d.scenarios[0];
        let start = SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain };
        let report = run_scenario(&mut Session::start(&image, &d, &start).unwrap(), &d, sc, &RunOptions::default()).unwrap();
        assert!(report.passed, "{}: {:?}", chip.name, report.checks);
        let told =
            findings(&d, std::slice::from_ref(&report)).0.into_iter().filter(|d| d.code == "S024").map(|d| d.message).collect::<Vec<_>>();
        (report.nodes[0].firmware[0], told)
    };
    for chip in CHIPS {
        let mut p = project(chip, "start", text);
        p.root = p.root.with_file_name("hangs");
        p.overlay.insert("fw/main.c".into(), hangs.into());
        let (f, told) = bites(chip, &p);
        assert!((3..=9).contains(&f.bites), "{}: {f:?}", chip.name);
        assert!(told.len() == 1 && told[0].starts_with("mcu was reset by its watchdog in `it` at "), "{}: {told:?}", chip.name);
        // Between two of them lie the time to start and what the watchdog waits, whose clock is a rough one.
        let apart = f.bitten[1] - f.bitten[0];
        assert!((0.03..0.15).contains(&apart), "{}: {f:?}", chip.name);
        // This one waits for what the program says afterwards.
        let (f, told) = bites(chip, &project(chip, "start", &read(&here("drivers/start.nhl"))));
        assert_eq!((f.bites, told), (1, vec![]), "{}", chip.name);
    }
}

/// Whoever sells a device needs numbers of their own, and the source says them. The ESP32-C3 has its own in hardware.
#[test]
fn a_computer_knows_a_device_by_the_numbers_of_its_source() {
    let text = |told: &str| {
        format!(
            "//! hears pc: a serial port: {told}\nuse test/talk\nuse world/computer\ndevice Usb {{\n    @chip\n    harness {{\n        pc: Computer(packets: 0)
        pc.GND -- GND\n        pc.usb -- mcu.usbfs(host)\n    }}\n}}\nscenario found for 400ms {{\n    @on\n    expect pc \"hello\" by 260ms\n}}\n"
        )
    };
    let chips: Vec<&Chip> = CHIPS.iter().filter(|c| has(c).contains("HAL_HAS_USB") && c.name != "esp32c3").collect();
    assert!(chips.len() >= 5);
    for chip in chips {
        // For trials: https://pid.codes/1209/0001/
        attempt(chip, "usb", &text("1209:0001"), 0).unwrap_or_else(|e| panic!("{}: {e}", chip.name));
        let wiring = chip.wiring.replacen("MHz)", "MHz, usb-vendor: 4660, usb-product: 22136)", 1);
        let own = Chip { wiring: wiring.leak(), ..*chip };
        attempt(&own, "usb", &text("1234:5678"), 0).unwrap_or_else(|e| panic!("{}: {e}", chip.name));
    }
}

/// Every function of the headers is named by a case.
#[test]
fn every_function_has_a_case() {
    let named: BTreeSet<String> =
        cases().iter().flat_map(|(_, text)| text.lines().filter(|l| l.starts_with("//!"))).flat_map(words).collect();
    let headers = std::fs::read_dir(here("../fw")).unwrap().map(|f| f.unwrap().path());
    let mut missing = Vec::new();
    for file in headers.filter(|f| f.file_name().unwrap().to_str().unwrap().starts_with("hal") && f.extension().unwrap() == "h") {
        for line in read(&file).lines().filter(|l| l.contains('(') && !l.starts_with([' ', '#', '/', '*'])) {
            let name = words(line.split('(').next().unwrap()).last();
            missing.extend(name.filter(|n| n.starts_with("hal_") && !named.contains(n)));
        }
    }
    assert!(missing.is_empty(), "{missing:?}");
}

fn words(line: &str) -> impl DoubleEndedIterator<Item = String> + '_ {
    line.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty()).map(String::from)
}
