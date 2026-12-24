//! Two boards on CAN, each with a controller and firmware of its own. What their counters of errors
//! say is compared with the rules of ISO 11898-1 for fault confinement.

mod machines;

use machines::{Made, cut, made, written};
use nihilo_ir::Fidelity;
use nihilo_ir::machine::MachineAction;

const TALK: [(&str, &str); 3] = [
    ("package.nhl", include_str!("registry/test/talk/package.nhl")),
    ("talk.c", include_str!("registry/test/talk/talk.c")),
    ("bits.c", include_str!("registry/test/talk/bits.c")),
];

/// A controller with a crystal, its transceiver, half of what ends the line, and a plug.
fn node(name: &str) -> String {
    let pins = [("V3V3", "VDD_24 VDD_36 VDD_48 VDDA VREF VBAT"), ("GND", "VSS_23 VSS_35 VSS_47 VSSA")];
    let supply = pins.map(|(net, pins)| pins.split(' ').map(|pin| format!("    mcu.{pin} -- {net}\n")).collect::<String>());
    format!(
        "use mcu/stm32, connector/header, passive, switch/ts1187a, world/bench-supply, world/terminal, test/talk
device {name} {{
    net V3V3 3.3V
    net GND ground
    net H
    net L
    mcu: Stm32g431cb(hse: 8MHz)
{}    bus: CanDriver
    bus.VCC -- V3V3
    bus.GND -- GND
    bus.S -- GND
    bus.H -- H
    bus.L -- L
    bus.can -- mcu.can(net)
    H -- end: Res(100ohm) -- L
    H -- short: Button -- L
    mcu.out(select) -- none: Res(10k) -- V3V3
    mcu.spi(words).sck -- clock: Res(10k) -- GND
    mcu.spi(words).mosi -- mcu.spi(words).miso
    plug: Header4
    plug.P1 -- V3V3
    plug.P2 -- H
    plug.P3 -- L
    plug.P4 -- GND
    harness {{
        bench: BenchSupply
        bench.P -- V3V3
        bench.N -- GND
        term: Terminal
        term.GND -- GND
        term.RX -- mcu.uart(says).tx
    }}
    limits {{ supply-current 1A }}
}}
",
        supply.concat()
    )
}

/// Both say on their terminal how they are: a letter for the state, and the two counters.
const COMMON: &str = r#"
#include "board.h"
#include "hal.h"
#include "hal_can.h"
#ifndef RATE
#define RATE 500000
#endif
static void number(uint32_t n) {
    char text[8];
    int at = sizeof text - 1;
    text[at] = 0;
    do
        text[--at] = (char)('0' + n % 10);
    while ((n /= 10) && at);
    hal_uart_puts(BOARD_SAYS, &text[at]);
}
static void begin(void) {
    hal_init();
    hal_uart_init(BOARD_SAYS, 1000000);
    if (hal_can_init(BOARD_NET, RATE, 0) || hal_can_accept(BOARD_NET, 0, 0, false))
        hal_uart_puts(BOARD_SAYS, "no CAN\n");
}
static void health(void) {
    hal_can_health h = hal_can_status(BOARD_NET);
    hal_uart_puts(BOARD_SAYS, h.state == HAL_CAN_OFF ? "off " : h.state == HAL_CAN_PASSIVE ? "passive " : "active ");
    number(h.send_errors);
    hal_uart_puts(BOARD_SAYS, " ");
    number(h.receive_errors);
    hal_uart_puts(BOARD_SAYS, "\n");
}
"#;
const ASKS: &str = r#"
int main(void) {
    begin();
    for (uint8_t n = 0;; n++) {
        hal_sleep_ms(4);
        hal_can_send(BOARD_NET, &(hal_can_frame){.id = 0x100, .length = 1, .data = {n}});
        hal_sleep_ms(1);
        for (hal_can_frame f; hal_can_get(BOARD_NET, &f);) {
            hal_uart_puts(BOARD_SAYS, "got ");
            number(f.data[0]);
            hal_uart_puts(BOARD_SAYS, "\n");
        }
        health();
    }
}
"#;
const ANSWERS: &str = r#"
int main(void) {
    begin();
    for (uint32_t next = 5;; hal_idle()) {
        for (hal_can_frame f; hal_can_get(BOARD_NET, &f);)
            hal_can_send(BOARD_NET, &(hal_can_frame){.id = 0x80, .length = 1, .data = {(uint8_t)(f.data[0] + 100)}});
        if (hal_millis() >= next) {
            next += 5;
            health();
        }
    }
}
"#;

const PAIR: &str = "use asks, answers
machine Pair {
    asks: Asks
    answers: Answers { without bench }
    cable lead from asks/plug to answers/plug {
        length 1000mm
        gauge 24
        wire P1 to P1
        wire P2 to P2
        wire P3 to P3
        wire P4 to P4
    }
    limits { cable-drop 10% }
}
scenario talk for 100ms {
    at 0ms set asks/bench.volts 3.3V
}
";

/// Says a word over its own wires every so many cycles, and waits by its counter of cycles while the part is selected.
const SENDS: &str = r#"
#include "hal_spi.h"
#define CYCLES (*(volatile uint32_t *)0xE0001004u)
int main(void) {
    begin();
    if (hal_spi_init(BOARD_WORDS, 20000000, 0))
        hal_uart_puts(BOARD_SAYS, "no SPI\n");
    hal_spi_gap(BOARD_WORDS, 350);
    *(volatile uint32_t *)0xE000EDFCu |= 1u << 24;
    *(volatile uint32_t *)0xE0001000u |= 1u;
    uint32_t start = CYCLES;
    for (uint32_t n = 1;; n++) {
        while (CYCLES - start < ROUND) {
        }
        start += ROUND;
        hal_spi_exchange16(BOARD_WORDS, BOARD_SELECT, (uint16_t)n);
        if (!(n % 1000))
            hal_uart_puts(BOARD_SAYS, "sent\n");
    }
}
"#;

fn pair(name: &str, machine: &str) -> Made {
    boards(name, machine, &[("asks", "Asks", ASKS), ("answers", "Answers", ANSWERS)])
}

/// `of`: where each kind of board stands, what it is called and what it does.
fn boards(name: &str, machine: &str, of: &[(&str, &str, &str)]) -> Made {
    let toml = "[device]\nname = \"node\"\nfirmware = [\"fw/main.c\"]\n";
    let mut files =
        vec![("nihilo.toml".to_string(), "[machine]\nname = \"pair\"\n".to_string()), ("hw/main.nhl".into(), machine.to_string())];
    for (dir, device, firmware) in of {
        let hardware = node(device).replace("term: Terminal", "term: Terminal(1000000baud)");
        files.extend([
            (format!("{dir}/nihilo.toml"), toml.to_string()),
            (format!("{dir}/hw/main.nhl"), hardware),
            (format!("{dir}/fw/main.c"), format!("{COMMON}{firmware}")),
        ]);
        files.extend(TALK.map(|(file, text)| (format!("{dir}/packages/test/talk/{file}"), text.to_string())));
    }
    made(&written(name, &files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>()))
}

/// What both terminals show, line by line.
fn said(made: &Made, more: &[(f64, MachineAction)]) -> [Vec<String>; 2] {
    let p = made.play(&made.with("talk", more), Fidelity::Fast, &[]);
    let n = &p.report.nodes[0];
    println!("{} s; {:?}", p.report.host_seconds, n.log);
    ["asks/term", "answers/term"].map(|t| n.consoles[t].lines().map(str::to_string).collect())
}

fn press(made: &Made, value: f64) -> MachineAction {
    let part = made.machine.design(0).part_by_path("short").unwrap();
    let action = nihilo_ir::Action::Set { part, stimulus: "pressed".into(), value, over: 0.0 };
    MachineAction::Unit { unit: 0, action }
}

#[test]
fn boards_talk_and_count() {
    let made = pair("can-good", PAIR);
    let [asks, answers] = said(&made, &[]);
    println!("{asks:?}\n{answers:?}");
    let got: Vec<&String> = asks.iter().filter(|l| l.starts_with("got")).collect();
    assert!(got.len() >= 12, "{asks:?}");
    assert!(got.iter().enumerate().all(|(i, l)| **l == format!("got {}", 100 + i)), "{asks:?}");
    assert!(answers.iter().all(|l| l == "active 0 0"), "{answers:?}");

    // Alone, one that sends counts 8 for each frame that nobody acknowledges, until it is passive at
    // 128, and no further: it never leaves the bus for that.
    let [asks, answers] = said(&made, &[(0.051, cut(0, Some(1), None)), (0.051, cut(0, Some(2), None))]);
    println!("cut: {asks:?}\n{answers:?}");
    assert_eq!(asks.last().unwrap(), "passive 128 0");
    assert_eq!(answers.last().unwrap(), "active 0 0");
    assert!(!asks.iter().any(|l| l.starts_with("off")), "{asks:?}");

    // Between shorted wires it does not hear its own bits: 8 for each, and off the bus above 255.
    let short = [(0.051, press(&made, 1.0)), (0.071, press(&made, 0.0))];
    let [asks, answers] = said(&made, &short);
    println!("short: {asks:?}\n{answers:?}");
    let off = asks.iter().position(|l| l.starts_with("off")).expect("it leaves the bus");
    assert!(asks[off..].iter().any(|l| l.starts_with("got")), "it comes back: {asks:?}");
    // Each frame that arrives takes one away.
    let left = |l: &String| l.split(' ').nth(1).unwrap().parse::<u32>().unwrap();
    let after: Vec<u32> = asks[off..].iter().filter(|l| l.starts_with("passive")).map(left).collect();
    assert!(after.len() > 2 && after.windows(2).all(|w| w[1] + 1 == w[0]), "{asks:?}");
}

#[test]
fn boards_that_cannot_talk() {
    let crossed = PAIR.replace("wire P2 to P2", "wire P2 to P3").replace("wire P3 to P3", "wire P3 to P2");
    let [asks, answers] = said(&pair("can-crossed", &crossed), &[]);
    println!("crossed: {asks:?}\n{answers:?}");
    assert_eq!(asks.last().unwrap(), "passive 128 0");
    let slow = PAIR.replace("answers: Answers", "answers: Answers(RATE: 250000)");
    let [asks, answers] = said(&pair("can-slow", &slow), &[]);
    println!("slow: {asks:?}\n{answers:?}");
    assert!(!asks.iter().chain(&answers).any(|l| l.starts_with("got")));
    assert!(asks.last().unwrap() != "active 0 0");
}

/// Three of the same program, each a cycle slower than the one before, so that every moment of one meets every moment of another.
/// If one sends when another one has its turn, the message comes first, and the core has done nothing when it lets it by.
/// That is no firmware that stands still.
#[test]
fn a_message_at_the_moment_of_a_turn() {
    let machine = "use one, two, three\nmachine Three { a: One; b: Two; c: Three }\nscenario talk for 50ms {\n\
        at 0ms set a/bench.volts 3.3V\nat 0ms set b/bench.volts 3.3V\nat 0ms set c/bench.volts 3.3V\n}\n";
    let [one, two, three] = ["1000", "1001", "1002"].map(|n| SENDS.replace("ROUND", n));
    let made = boards("can-turn", machine, &[("one", "One", &one), ("two", "Two", &two), ("three", "Three", &three)]);
    let p = made.play(&made.with("talk", &[]), Fidelity::Fast, &[]);
    for of in ["a/term", "b/term", "c/term"] {
        let said = &p.report.nodes[0].consoles[of];
        assert!(said.lines().count() > 2 && said.lines().all(|l| l == "sent"), "{of}: {said:?}");
    }
}
