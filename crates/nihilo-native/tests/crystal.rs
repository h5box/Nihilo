//! What an STM32G4 and an STM32F405 with a motor does when its crystal breaks, and when an NMI comes that nobody expects:
//! it switches the bridge off and starts anew.

mod cpu;

use cpu::directory;
use nihilo_ir::Fidelity;
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, run_scenario};

const HERE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");

/// Runs the only scenario; what did not hold, and what the terminal got with the log behind it.
fn run(name: &str, hardware: &str, program: &str) -> (Vec<String>, String) {
    let dir = directory(name);
    std::fs::write(dir.join("main.nhl"), hardware).unwrap();
    std::fs::write(dir.join("main.c"), program).unwrap();
    std::fs::copy(format!("{HERE}/drivers/say.h"), dir.join("say.h")).unwrap();
    let manifest = format!("[device]\nname = \"{name}\"\nhardware = \"main.nhl\"\nfirmware = [\"main.c\"]\n");
    std::fs::write(dir.join("nihilo.toml"), manifest).unwrap();

    let p = Project::load(&dir).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let compiled = compile(&p);
    let d = compiled.design.unwrap_or_else(|| panic!("{:#?}", compiled.diags.0));
    let firmware = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let image = build_with(&p, &d, firmware.as_ref()).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let sc = &d.scenarios[0];
    let options = SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain };
    let mut s = Session::start(&image, &d, &options).unwrap();
    let report = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap_or_else(|e| panic!("{e:#?}"));
    let wrong = report.checks.iter().filter(|c| !c.passed).map(|c| format!("{}: {}", c.text, c.measured)).collect();
    let node = &report.nodes[0];
    let log: Vec<String> = node.log.iter().map(|l| format!("{:.6} {}", l.at, l.text)).collect();
    (wrong, format!("{}{}", node.consoles["term"], log.join("\n")))
}

fn read(file: &str) -> String {
    std::fs::read_to_string(format!("{HERE}/crystal/{file}")).unwrap()
}

#[test]
fn a_bridge_goes_off_when_the_crystal_breaks() {
    goes_off("crystal", &read("main.nhl"));
}

/// Its bridge has no trip input, so the timer keeps driving until the program starts anew.
#[test]
fn a_bridge_of_an_stm32f405_goes_off_when_the_crystal_breaks() {
    goes_off("crystal-f405", &read("f405.nhl"));
}

fn goes_off(name: &str, hardware: &str) {
    let (wrong, said) = run(name, hardware, &read("main.c"));
    assert!(wrong.is_empty(), "{wrong:#?}\n{said}");
    assert!(said.contains("the clock security system has told the timers and the core"), "{said}");
    assert!(!said.contains("nothing watches it"), "{said}");
}

#[test]
fn an_nmi_that_nobody_expects_starts_the_program_anew() {
    for (name, hardware) in [("nmi", "main.nhl"), ("nmi-f405", "f405.nhl")] {
        starts_anew(name, &read(hardware));
    }
}

fn starts_anew(name: &str, hardware: &str) {
    let whole = hardware.replace(", hse-lasts: 40ms", "");
    let device = whole.split("scenario").next().unwrap();
    let scenario = "scenario anew for 60ms {\n    at 0s set supply.volts 3.3V\n    \
                    expect term \"start 0 drives 0\\nstart 3 drives 0\\n\"\n    \
                    expect volts V 1.3V..2V from 50ms\n}\n";
    let (wrong, said) = run(name, &format!("{device}{scenario}"), &format!("#define BY_HAND\n{}", read("main.c")));
    assert!(wrong.is_empty(), "{wrong:#?}\n{said}");
}

/// 08-10: Stm32g431cb, Stm32g031g8, and Stm32f405rg accept `lse: 32.768kHz` with `crystal/fc-135`
/// on PC14/PC15 and set RCC_BDCR.LSERDY; without it LSERDY stays low and the log names `crystal/fc-135`.
#[test]
fn lse_crystal_sets_lserdy_on_stm32_and_stm32f4() {
    let cases = [
        (
            "lse-g431",
            r#"
use mcu/stm32, crystal/fc-135, passive, world/bench-supply, world/terminal
device LseG4 {
    net V3V3 3.3V
    net GND ground
    mcu: Stm32g431cb(lse: 32.768kHz)
    mcu.VDD_24 -- V3V3
    mcu.VDD_36 -- V3V3
    mcu.VDD_48 -- V3V3
    mcu.VDDA -- V3V3
    mcu.VREF -- V3V3
    mcu.VBAT -- V3V3
    mcu.VSS_23 -- GND
    mcu.VSS_35 -- GND
    mcu.VSS_47 -- GND
    mcu.VSSA -- GND
    xtal: Fc135
    mcu.PC14 -- xtal.X1 -- cl1: Cap(18pF) -- GND
    mcu.PC15 -- xtal.X2 -- cl2: Cap(18pF) -- GND
    harness {
        supply: BenchSupply
        supply.P -- V3V3
        supply.N -- GND
        term: Terminal(115200baud)
        term.GND -- GND
        term.uart -- mcu.uart(serial)
    }
}
scenario lse for 2.2s {
    at 0s set supply.volts 3.3V
    expect term "lse ok\n" by 2.15s
}
"#,
            r#"
#include "board.h"
#include "hal.h"
#define RCC_APB1ENR1 (*(volatile uint32_t *)0x40021058u)
#define RCC_BDCR     (*(volatile uint32_t *)0x40021090u)
#define PWR_CR1      (*(volatile uint32_t *)0x40007000u)
int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    RCC_APB1ENR1 |= (1u << 28);
    PWR_CR1 |= (1u << 8);
    RCC_BDCR |= 1u;
    while (!(RCC_BDCR & 2u)) hal_idle();
    hal_uart_puts(BOARD_SERIAL, "lse ok\n");
    for (;;) hal_idle();
}
"#,
        ),
        (
            "lse-g031",
            r#"
use mcu/stm32, crystal/fc-135, passive, world/bench-supply, world/terminal
device LseG0 {
    net V3V3 3.3V
    net GND ground
    mcu: Stm32g031g8(lse: 32.768kHz)
    mcu.VDD -- V3V3
    mcu.VSS -- GND
    xtal: Fc135
    mcu.PC14 -- xtal.X1 -- cl1: Cap(18pF) -- GND
    mcu.PC15 -- xtal.X2 -- cl2: Cap(18pF) -- GND
    harness {
        supply: BenchSupply
        supply.P -- V3V3
        supply.N -- GND
        term: Terminal(115200baud)
        term.GND -- GND
        term.uart -- mcu.uart(serial)
    }
}
scenario lse for 2.2s {
    at 0s set supply.volts 3.3V
    expect term "lse ok\n" by 2.15s
}
"#,
            r#"
#include "board.h"
#include "hal.h"
#define RCC_APBENR1 (*(volatile uint32_t *)0x4002103cu)
#define RCC_BDCR    (*(volatile uint32_t *)0x4002105cu)
#define PWR_CR1     (*(volatile uint32_t *)0x40007000u)
int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    RCC_APBENR1 |= (1u << 28);
    PWR_CR1 |= (1u << 8);
    RCC_BDCR |= 1u;
    while (!(RCC_BDCR & 2u)) hal_idle();
    hal_uart_puts(BOARD_SERIAL, "lse ok\n");
    for (;;) hal_idle();
}
"#,
        ),
        (
            "lse-f405",
            r#"
use mcu/stm32f4, crystal/fc-135, passive, world/bench-supply, world/terminal
device LseF4 {
    net V3V3 3.3V
    net GND ground
    mcu: Stm32f405rg(lse: 32.768kHz)
    mcu.VDD_19 -- V3V3
    mcu.VDD_32 -- V3V3
    mcu.VDD_48 -- V3V3
    mcu.VDD_64 -- V3V3
    mcu.VDDA -- V3V3
    mcu.VBAT -- V3V3
    mcu.VSS_18 -- GND
    mcu.VSS_63 -- GND
    mcu.VSSA -- GND
    mcu.VCAP_1 -- c1: Cap(2.2uF) -- GND
    mcu.VCAP_2 -- c2: Cap(2.2uF) -- GND
    xtal: Fc135
    mcu.PC14 -- xtal.X1 -- cl1: Cap(18pF) -- GND
    mcu.PC15 -- xtal.X2 -- cl2: Cap(18pF) -- GND
    harness {
        supply: BenchSupply
        supply.P -- V3V3
        supply.N -- GND
        term: Terminal(115200baud)
        term.GND -- GND
        term.uart -- mcu.uart(serial)
    }
}
scenario lse for 2.2s {
    at 0s set supply.volts 3.3V
    expect term "lse ok\n" by 2.15s
}
"#,
            r#"
#include "board.h"
#include "hal.h"
#define RCC_APB1ENR (*(volatile uint32_t *)0x40023840u)
#define RCC_BDCR    (*(volatile uint32_t *)0x40023870u)
#define PWR_CR      (*(volatile uint32_t *)0x40007000u)
int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    RCC_APB1ENR |= (1u << 28);
    PWR_CR |= (1u << 8);
    RCC_BDCR |= 1u;
    while (!(RCC_BDCR & 2u)) hal_idle();
    hal_uart_puts(BOARD_SERIAL, "lse ok\n");
    for (;;) hal_idle();
}
"#,
        ),
    ];
    for (name, hardware, program) in cases {
        let (wrong, said) = run(name, hardware, program);
        assert!(wrong.is_empty(), "{name}: {wrong:#?}\n{said}");
    }
}
