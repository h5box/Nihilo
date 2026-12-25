//! What firmware does for a minute on the bench and may not do for long: S032 and S033.

use nihilo_ir::{Diag, Fidelity, Severity};
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build, findings, run_scenario};
use std::path::PathBuf;

const CH32: &str = "mcu: Ch32v003\n    mcu.VDD -- V3V3\n    mcu.VSS -- GND";
const G431: &str = "mcu: Stm32g431cb\n    mcu.VDD_24 -- V3V3\n    mcu.VDD_36 -- V3V3\n    mcu.VDD_48 -- V3V3\n    mcu.VDDA -- V3V3
    mcu.VREF -- V3V3\n    mcu.VBAT -- V3V3\n    mcu.VSS_23 -- GND\n    mcu.VSS_35 -- GND\n    mcu.VSS_47 -- GND\n    mcu.VSSA -- GND";
const EEPROM: &str = "store: M24c02
    store.VCC -- V3V3
    store.VSS -- GND
    store.E0 -- GND
    store.E1 -- GND
    store.E2 -- GND
    store.WC -- GND
    mcu.i2c(bus) -- store.i2c
    KEY -- sw: SmallButton -- GND
    KEY -- rk: Res(10k) -- V3V3
    mcu.in(key) -- KEY";

/// All that the judge says of these two, after a run of the device with this firmware.
fn said(name: &str, parts: &str, main: &str, story: &str) -> Vec<Diag> {
    let mut p = Project::detached();
    p.root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("habits-{name}"));
    let hardware = format!(
        "use passive, mcu/ch32v003, mcu/stm32, memory/i2c-memory, switch/ts1088, world/bench-supply
device Habits {{
    net V3V3 3.3V
    net GND ground
    net LAMP
    net KEY
    {parts}
    harness {{
        b: BenchSupply
        b.P -- V3V3
        b.N -- GND
    }}
    board {{ size 40mm x 40mm }}
}}
scenario runs {story}
"
    );
    p.overlay.insert(p.manifest.device.hardware.clone(), hardware);
    p.manifest.device.firmware = vec!["fw/main.c".into()];
    let main = format!(
        "#include \"board.h\"\n#include \"hal.h\"\n#include \"i2c_memory_drv.h\"\n#ifdef HAL_HAS_STORE\n#include \"hal_store.h\"\n#endif\n#define REG(at) (*(volatile uint32_t *)(at))\nint main(void) {{\n    hal_init();\n{main}\n    for (;;)\n        hal_sleep_ms(100);\n}}\n"
    );
    p.overlay.insert("fw/main.c".into(), main);
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let image = build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None }).unwrap();
    let r = run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap();
    let faults: Vec<_> = r.nodes[0].log.iter().filter(|l| l.fault).collect();
    assert!(faults.is_empty(), "{name}: {faults:?}");
    findings(&d, &[r]).0.into_iter().filter(|x| x.code == "S032" || x.code == "S033").collect()
}

const LAMP: &str = "LAMP -- r: Res(1k) -- GND";
/// RCC_APB2PCENR, AFIO_PCFR1 and GPIOD_CFGLR of the CH32V003.
const PD1_OUT: &str = "    REG(0x40021018) |= 0x21; REG(0x40010004) = 4u << 24; REG(0x40011400) = (REG(0x40011400) & ~0xf0u) | 0x10;";
/// RCC_AHB2ENR and GPIOA_MODER of the STM32G4: PA13 becomes an output, or SWDIO again.
const PA13_OUT: &str = "    REG(0x4002104c) |= 1; REG(0x48000000) = (REG(0x48000000) & ~(3u << 26)) | 1u << 26;";
const PA13_BACK: &str = "    REG(0x48000000) = (REG(0x48000000) & ~(3u << 26)) | 2u << 26;";

#[test]
fn a_lamp_on_the_pin_of_the_debugger() {
    for (name, chip, pin, out) in [("ch32v003", CH32, "PD1", PD1_OUT), ("stm32g431", G431, "PA13", PA13_OUT)] {
        let parts = format!("{chip}\n    mcu.{pin} -- LAMP\n    {LAMP}");
        let story = |ms: u32| format!("for {ms}ms {{\n    at 0s set b.volts 3.3V\n}}");
        let told = said(&format!("{name}-at-once"), &parts, out, &story(20));
        assert!(told.len() == 1 && told[0].code == "S032" && told[0].severity == Severity::Warning, "{told:?}");
        assert!(told[0].message.contains(&format!("takes mcu.{pin} away")) && told[0].help.is_some(), "{told:?}");
        // Who waits for a second lets the probe in, and who does not touch the pin always.
        let later = said(&format!("{name}-later"), &parts, &format!("    hal_sleep_ms(1100);\n{out}"), &story(1300));
        assert!(later.is_empty(), "{later:?}");
        assert!(said(&format!("{name}-never"), &parts, "", &story(20)).is_empty());
    }
    let parts = format!("{G431}\n    mcu.PA13 -- LAMP\n    {LAMP}");
    let back = format!("{PA13_OUT}\n    hal_sleep_ms(2);\n{PA13_BACK}");
    let told = said("given-back", &parts, &back, "for 20ms {\n    at 0s set b.volts 3.3V\n}");
    assert!(told.is_empty(), "{told:?}");
}

const WRITE: &str = "i2c_memory_write(BOARD_BUS, BOARD_STORE_ADDRESS, I2C_MEMORY_M24C02";

#[test]
fn an_eeprom_that_is_written_again_and_again() {
    let parts = format!("{CH32}\n    {EEPROM}");
    let begin =
        "    uint8_t n = 0;\n    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);\n    hal_pin_mode(BOARD_KEY, HAL_IN);\n    hal_sleep_ms(2);\n";
    let quiet = "for 300ms {\n    at 0s set b.volts 3.3V\n}";
    let ever = format!(
        "{begin}    for (uint32_t due = hal_millis();; n++) {{\n        while (hal_millis() < due)\n            ;\n        due += 20;\n        {WRITE}, 0x21, &n, 1);\n    }}"
    );
    let told = said("eeprom-ever", &parts, &ever, quiet);
    assert!(told.len() == 1 && told[0].code == "S033" && told[0].severity == Severity::Warning, "{told:?}");
    assert!(told[0].message.contains("`store` at 0x20 to 0x23") && told[0].message.contains("1200000 times"), "{told:?}");
    // 1.2 million times 20 ms, by the clock of a chip that is off by 2 % at most (CH32V003, HSI).
    let seconds = told[0].data["seconds"].as_f64().unwrap();
    assert!((24e3 * 0.98..24e3 * 1.02).contains(&seconds), "{seconds}");

    // Twenty times when it starts, and then no more.
    let once = format!("{begin}    for (; n < 20; n++)\n        {WRITE}, 0x21, &n, 1);");
    assert!(said("eeprom-once", &parts, &once, quiet).is_empty());
    // Every press is kept, and somebody presses until the end.
    let press = format!(
        "{begin}    for (;;) {{\n        while (hal_pin_read(BOARD_KEY))\n            hal_sleep_ms(1);\n        n++, {WRITE}, 0x21, &n, 1);\n        while (!hal_pin_read(BOARD_KEY))\n            hal_sleep_ms(1);\n    }}"
    );
    let presses: String = (1..=6).map(|i| format!("    at {}ms press sw for 20ms\n", 40 * i)).collect();
    assert!(said("eeprom-pressed", &parts, &press, &format!("for 270ms {{\n    at 0s set b.volts 3.3V\n{presses}}}")).is_empty());
}

/// The store of the package goes round over two pages, so each of them gets every second write.
#[test]
fn settings_that_are_kept_all_the_time() {
    let main = "    uint32_t n = 0;\n    for (;; hal_sleep_ms(50))\n        n++, hal_store_write(&n, sizeof n);";
    let told = said("store", G431, main, "for 1500ms {\n    at 0s set b.volts 3.3V\n}");
    assert!(told.len() == 1 && told[0].code == "S033" && told[0].message.contains("10000 times"), "{told:?}");
}
