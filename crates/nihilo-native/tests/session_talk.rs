//! CH32V003 that talk over transceivers. Their characters pass as messages in `fast` and as edges in
//! `exact`, and what is heard is the same.

use nihilo_ir::{Fidelity, SimReport};
use nihilo_lang::{FirmwareSection, Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build, run_scenario};

/// A controller behind a transceiver that hears only while it does not talk.
fn node(name: &str) -> String {
    format!(
        "    {name}: Ch32v003
    {name}.VDD -- V3V3
    {name}.VSS -- GND
    {name}bus: Sp3485
    {name}bus.VCC -- V3V3
    {name}bus.GND -- GND
    {name}bus.A -- A
    {name}bus.B -- B
    {name}bus.DI -- {name}.uart(link).tx
    {name}bus.RO -- {name}.uart(link).rx
    V3V3 -- {name}up: Res(10k) -- {name}bus.RO
    {name}bus.DE -- {name}.out(talk)
    {name}bus.RE -- {name}bus.DE
    {name}bus.DE -- {name}down: Res(10k) -- GND
"
    )
}

/// What both begin with. The last character is over when `write` returns or up to two later.
const LINE: &str = r#"
#include "board.h"
#include "hal.h"
static void say(const char *text, size_t length) {
    hal_pin_write(BOARD_TALK, true);
    hal_uart_write(BOARD_LINK, text, length);
    hal_delay_us(300);
    hal_pin_write(BOARD_TALK, false);
}
static void begin(void) {
    hal_init();
    hal_pin_mode(BOARD_TALK, HAL_OUT);
    hal_uart_init(BOARD_LINK, BAUD);
}
"#;
const ASKS: &str = r#"
int main(void) {
    begin();
    for (char letter = 'a';; letter = (char)(letter == 'z' ? 'a' : letter + 1)) {
        hal_sleep_ms(4);
        const char text[] = {letter, '0', '1', '2', '\n'};
        say(text, sizeof text);
    }
}
"#;
/// Answers a line with its letter as a capital and the sum of the others.
const ANSWERS: &str = r#"
int main(void) {
    begin();
    for (int letter = 0, sum = 0;;) {
        int got = hal_uart_get(BOARD_LINK);
        if (got < 0) {
            hal_idle();
        } else if (got != '\n') {
            letter = got >= 'a' ? got : letter;
            sum = got >= 'a' ? 0 : sum + got - '0';
        } else {
            const char text[] = {(char)(letter - 'a' + 'A'), (char)('0' + sum), '\n'};
            hal_delay_us(300);
            say(text, sizeof text);
        }
    }
}
"#;

fn played(name: &str, fidelity: Fidelity) -> SimReport {
    let mut p = Project::detached();
    p.root = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    p.manifest.device.name = "pair".into();
    p.manifest.device.firmware.clear();
    std::fs::create_dir_all(p.root.join("fw")).unwrap();
    for (chip, text) in [("one", ASKS), ("two", ANSWERS)] {
        let file = format!("fw/{chip}.c");
        std::fs::write(p.root.join(&file), format!("#define BAUD 115200\n{LINE}{text}")).unwrap();
        p.manifest.firmware.insert(chip.into(), FirmwareSection { sources: vec![file], ..Default::default() });
    }
    let nodes = ["one", "two"].map(node);
    let source = format!(
        "use mcu/ch32v003, comms/rs485, passive, world/bench-supply, world/terminal
device Pair {{
    net V3V3 3.3V
    net GND ground
    net A
    net B
{}{}    A -- end: Res(120ohm) -- B
    harness {{
        bench: BenchSupply
        bench.P -- V3V3
        bench.N -- GND
        oneterm: Terminal
        oneterm.GND -- GND
        oneterm.RX -- onebus.RO
        twoterm: Terminal
        twoterm.GND -- GND
        twoterm.RX -- twobus.RO
    }}
    limits {{ supply-current 1A }}
}}
scenario talk for 60ms {{
    at 0ms set bench.volts 3.3V
}}
",
        nodes[0], nodes[1]
    );
    p.overlay.insert(p.manifest.device.hardware.clone(), source);
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&Default::default())));
    let image = build(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
    run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap()
}

#[test]
fn two_ch32v003_on_a_pair() {
    let [fast, exact] = [("talk-fast", Fidelity::Fast), ("talk-exact", Fidelity::Exact)].map(|(name, f)| played(name, f));
    for r in [&fast, &exact] {
        let n = &r.nodes[0];
        println!("{:?} {:?} {:?}\n{:?} {} s", n.consoles, n.lines, n.log, n.nowhere, r.host_seconds);
        assert!(n.consoles["twoterm"].starts_with("a012\nb012\nc012\n"), "{:?}", n.consoles);
        assert!(n.consoles["oneterm"].starts_with("A3\nB3\nC3\n"), "{:?}", n.consoles);
        assert!(n.log.iter().all(|l| !l.text.contains("one by one")), "{:?}", n.log);
    }
    let (a, b) = (&fast.nodes[0], &exact.nodes[0]);
    assert_eq!(a.consoles, b.consoles);
    for term in ["oneterm", "twoterm"] {
        for (x, y) in a.lines[term].iter().zip(&b.lines[term]) {
            assert!((x - y).abs() < 1e-9, "{term}: {x} {y}");
        }
    }
}

/// A logic analyser on a line, listed first, has no supply. How long the line takes is asked of the chip
/// on it, for which the line does not count before its supply is up.
#[test]
fn the_supply_that_comes_up_is_no_edge() {
    const LINE: &str = "use world/bench-supply
part Chip { class logic; pin 1 VDD power-in; pin 2 IN input supply VDD vih 0.7 vil 0.3; pin 3 GND ground
    footprint \"C\" { pad 1 rect 1mm x 1mm at 0mm 0mm; pad 2 rect 1mm x 1mm at 2mm 0mm; pad 3 rect 1mm x 1mm at 4mm 0mm }
    body 1mm x 1mm x 1mm }
part Analyser { class harness; pin 1 IN bidir vih 2.3V vil 1V; pin 2 GND ground }
part Hand { class harness; pin 1 A passive; pin 2 B passive; stimulus closed 0 0..1 \"pulls the line down\"
    model { switch s A B ron 1ohm roff 100M closed closed } }
device Line {
    net V3V3 3.3V
    net GND ground
    net SCL
    harness { bench: BenchSupply; bench.P -- V3V3; bench.N -- GND
        far: Analyser; far.IN -- SCL; far.GND -- GND
        hand: Hand; hand.A -- SCL; hand.B -- GND }
    V3V3 -- up: Res(1k) -- SCL
    SCL -- c: Cap(100pF) -- GND
    u: Chip
    u.VDD -- V3V3; u.IN -- SCL; u.GND -- GND
}
scenario up for 5ms {
    set bench.volts 0V
    at 1ms set bench.volts 3.3V over 1ms
    at 3ms set hand.closed 1
    at 4ms set hand.closed 0
}
";
    let mut p = Project::detached();
    p.overlay.insert(p.manifest.device.hardware.clone(), LINE.into());
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let image = build(&p, &d).unwrap();
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        let o = SessionOptions { fidelity, nodes: 1, chain: None };
        let mut s = Session::start(&image, &d, &o).unwrap();
        let r = run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap();
        let line = r.nodes[0].nets[d.net_by_name("SCL").unwrap()];
        // A capacitor behind a resistor takes ln(7/3) of their product from 30 to 70 %.
        let exact = (7.0f64 / 3.0).ln() * 1e3 * 100e-12;
        assert!((1.0..1.2).contains(&(line.rise_seconds / exact)), "{fidelity:?}: {} s, {exact} s", line.rise_seconds);
    }
}
