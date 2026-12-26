//! STM32 that answer over SPI, asked by the drivers of other chips: two programs on two chips and four wires between
//! them, on which a part of another kind sits as well.

mod fake;

use nihilo_ir::{Fidelity, SimReport};
use nihilo_lang::FirmwareSection;
use nihilo_native::{RunOptions, Session, SessionOptions, build, run_scenario};

const G474: &str = "ask: Stm32g474rb
ask.VDD_16 -- V3V3\nask.VDD_32 -- V3V3\nask.VDD_48 -- V3V3\nask.VDD_64 -- V3V3
ask.VDDA -- V3V3\nask.VREF -- V3V3\nask.VBAT -- V3V3
ask.VSS_15 -- GND\nask.VSS_31 -- GND\nask.VSS_47 -- GND\nask.VSS_63 -- GND\nask.VSSA -- GND\n";
const C3: &str = "ask: Esp32c3Mini1\nask.3V3 -- V3V3\nask.GND -- GND
V3V3 -- ren: Res(10k) -- ask.EN\nV3V3 -- r8: Res(10k) -- ask.IO8\n";
const G431: &str = "say: Stm32g431cb
say.VDD_24 -- V3V3\nsay.VDD_36 -- V3V3\nsay.VDD_48 -- V3V3\nsay.VDDA -- V3V3\nsay.VREF -- V3V3\nsay.VBAT -- V3V3
say.VSS_23 -- GND\nsay.VSS_35 -- GND\nsay.VSS_47 -- GND\nsay.VSSA -- GND\n";
const G031: &str = "say: Stm32g031g8\nsay.VDD -- V3V3\nsay.VSS -- GND\n";
const F405: &str = "say: Stm32f405rg(hse: 8MHz)
say.VDD_19 -- V3V3\nsay.VDD_32 -- V3V3\nsay.VDD_48 -- V3V3\nsay.VDD_64 -- V3V3\nsay.VDDA -- V3V3\nsay.VBAT -- V3V3
say.VSS_18 -- GND\nsay.VSS_63 -- GND\nsay.VSSA -- GND\nsay.PH0 -- crystal: Res(100k) -- say.PH1\n";

/// Asks in modes 0 and 3, the other part in between, and tells what came back.
const ASKS: &str = r#"
#include "board.h"
#include "hal.h"
#include "hal_spi.h"
static void high(hal_pin pin) {
    hal_pin_mode(pin, HAL_OUT);
    hal_pin_write(pin, true);
}
static void tell(const uint8_t *data, int n) {
    char text[9] = {0};
    for (int i = 0; i < n; i++) {
        text[2 * i] = "0123456789abcdef"[data[i] >> 4];
        text[2 * i + 1] = "0123456789abcdef"[data[i] & 15];
    }
    hal_uart_puts(BOARD_TERM, text);
    hal_uart_puts(BOARD_TERM, "\n");
}
int main(void) {
    hal_init();
    hal_uart_init(BOARD_TERM, 115200);
    high(BOARD_BUS_CS);
    high(BOARD_OTHER);
    hal_spi_init(BOARD_BUS, HERTZ, MODE);
    hal_spi_gap(BOARD_BUS, 2000);
    hal_sleep_ms(10);
    for (int round = 0; round < 3; round++) {
        uint8_t data[4] = {0x12, 0x34, 0x56, (uint8_t)(0x78 + round)};
        hal_spi_exchange(BOARD_BUS, BOARD_BUS_CS, data, data, sizeof data);
        tell(data, sizeof data);
#if MODE == 0
        uint8_t others[2] = {0xa1, 0xa2};
        hal_spi_exchange(BOARD_BUS, BOARD_OTHER, others, others, sizeof others);
        tell(others, sizeof others);
#endif
        hal_sleep_ms(2);
    }
    for (;;)
        hal_idle();
}
"#;

/// Answers each byte with its complement in the next one: SPI1 as a target at PA4 to PA7, by its registers.
const SAYS: &str = r#"
#include "hal.h"
#include "stm32.h"
#define SPI1 0x40013000u
#ifndef ALTERNATE
#define ALTERNATE 5u
#endif
int main(void) {
    hal_init();
    clocks_on(ENABLE);
    io_put(0x40013004u, WIDTH);
    io_put(0x40013000u, MODE);
    io_set(PORT + ALTERNATES, ALTERNATE * 0x11110000u);
    io_put(PORT, (io_get(PORT) & ~0xff00u) | 0xaa00u);
    io_put8(SPI1 + 12, 0xc5);
    io_set(SPI1, 1u << 6);
    for (;;)
        if (io_get(SPI1 + 8) & 1)
            io_put8(SPI1 + 12, (uint8_t)~io_get8(SPI1 + 12));
}
"#;

struct Says {
    wiring: &'static str,
    defines: &'static str,
}
const SAY_G431: Says = Says {
    wiring: G431,
    defines: "#define ENABLE RCC_APB2ENR, BIT(12)\n#define WIDTH 0x1700\n#define PORT 0x48000000u\n#define ALTERNATES 0x20\n",
};
const SAY_G031: Says = Says {
    wiring: G031,
    defines: "#define ENABLE RCC_APB2ENR, BIT(12)\n#define WIDTH 0x1700\n#define PORT 0x50000000u\n#define ALTERNATES 0x20\n#define ALTERNATE 0u\n",
};
const SAY_F405: Says = Says {
    wiring: F405,
    defines: "#define ENABLE RCC_APB2ENR, BIT(12)\n#define WIDTH 0\n#define PORT 0x40020000u\n#define ALTERNATES 0x20\n",
};

fn played(name: &str, ask: &str, say: &Says, mode: u32, hertz: u32, fidelity: Fidelity) -> SimReport {
    let mut p = fake::project("");
    p.root = fake::own_file(name);
    p.manifest.device.name = "pair".into();
    p.manifest.device.firmware.clear();
    std::fs::create_dir_all(p.root.join("fw")).unwrap();
    let texts = [
        ("ask", format!("#define MODE {mode}\n#define HERTZ {hertz}\n{ASKS}")),
        ("say", format!("#define MODE {mode}u\n{}{SAYS}", say.defines)),
    ];
    for (chip, text) in texts {
        let file = format!("fw/{chip}.c");
        std::fs::write(p.root.join(&file), text).unwrap();
        p.manifest.firmware.insert(chip.into(), FirmwareSection { sources: vec![file], ..Default::default() });
    }
    let source = format!(
        "use mcu/stm32, mcu/stm32f4, mcu/esp32c3, passive, world/bench-supply, world/terminal, test/talk
device Pair {{
net V3V3 3.3V
net GND ground
{ask}{}
ask.spi(bus).sck -- say.PA5
ask.spi(bus).miso -- say.PA6
ask.spi(bus).mosi -- say.PA7
ask.spi(bus).cs -- say.PA4
say.PA4 -- up: Res(10k) -- V3V3
harness {{
bench: BenchSupply
bench.P -- V3V3
bench.N -- GND
term: Terminal
term.GND -- GND
term.uart -- ask.uart(term)
other: SpiPart
other.GND -- GND
other.SCK -- say.PA5
other.MISO -- say.PA6
other.MOSI -- say.PA7
other.CS -- ask.out(other)
}}
limits {{ supply-current 1A }}
}}
scenario talk for 60ms {{
at 0ms set bench.volts 3.3V
}}
",
        say.wiring
    );
    p.overlay.insert(p.manifest.device.hardware.clone(), source);
    let d = fake::compile(&p);
    let image = build(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
    run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap()
}

/// What the target said while it was asked: its first word, and after that the complement of the byte before. The other
/// part begins with 0xa5 and says each byte again.
fn answers(r: &SimReport, mode: u32) {
    let n = &r.nodes[0];
    let said = &n.consoles["term"];
    println!("{said}\n{:#?}\n{} s", n.log, r.host_seconds);
    let others = if mode == 0 { ["a5a1\n"; 3] } else { [""; 3] };
    let own = ["c5edcba9\n", "87edcba9\n", "86edcba9\n"];
    let want: String = own.iter().zip(others).map(|(a, b)| format!("{a}{b}")).collect();
    assert!(said.ends_with(&want), "{said:?} instead of {want:?}");
    assert_eq!(fake::faults(n), [""; 0]);
}

#[test]
fn a_g431_answers_a_g474() {
    for (mode, fidelity, name) in [(0, Fidelity::Fast, "0"), (3, Fidelity::Fast, "3"), (0, Fidelity::Exact, "exact")] {
        answers(&played(&format!("spi-g474-g431-{name}"), G474, &SAY_G431, mode, 2_000_000, fidelity), mode);
    }
}

#[test]
fn a_g031_answers_an_esp32c3() {
    answers(&played("spi-c3-g031", C3, &SAY_G031, 0, 500_000, Fidelity::Fast), 0);
}

#[test]
fn an_f405_answers_a_g474() {
    answers(&played("spi-g474-f405", G474, &SAY_F405, 3, 2_000_000, Fidelity::Fast), 3);
}
