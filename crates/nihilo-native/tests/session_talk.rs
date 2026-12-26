//! CH32V003 that talk over transceivers. Their characters pass as messages in `fast` and as edges in
//! `exact`, and what is heard is the same.

mod fake;

use nihilo_ir::{Fidelity, SimReport};
use nihilo_lang::{FirmwareSection, Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build, findings, run_scenario};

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

/// With what the first one runs.
fn played(name: &str, fidelity: Fidelity, first: &str) -> (nihilo_ir::Design, SimReport) {
    wired(name, fidelity, &[first, &[LINE, ANSWERS].concat()], "", "")
}

/// With their programs and what else is on the pair, `three` if there is a third program; what comes out of the pin
/// `ear` is written as well.
fn wired(name: &str, fidelity: Fidelity, programs: &[&str], more: &str, ear: &str) -> (nihilo_ir::Design, SimReport) {
    let mut p = Project::detached();
    p.root = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    p.manifest.device.name = "pair".into();
    p.manifest.device.firmware.clear();
    std::fs::create_dir_all(p.root.join("fw")).unwrap();
    for (chip, text) in ["one", "two", "three"].into_iter().zip(programs) {
        let file = format!("fw/{chip}.c");
        std::fs::write(p.root.join(&file), format!("#define BAUD 115200\n{text}")).unwrap();
        p.manifest.firmware.insert(chip.into(), FirmwareSection { sources: vec![file], ..Default::default() });
    }
    let nodes = ["one", "two"].map(node);
    let listens = match ear {
        "" => String::new(),
        ear => format!("        earterm: Terminal\n        earterm.GND -- GND\n        earterm.RX -- {ear}\n"),
    };
    let source = format!(
        "use mcu/ch32v003, comms/rs485, passive, world/bench-supply, world/terminal
device Pair {{
    net V3V3 3.3V
    net GND ground
    net A
    net B
{}{}{more}    A -- end: Res(120ohm) -- B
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
{listens}    }}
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
    let r = run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap();
    (d, r)
}

/// A transceiver that only listens.
const EAR: &str = "    ear: Sp3485
    ear.VCC -- V3V3
    ear.GND -- GND
    ear.A -- A
    ear.B -- B
    ear.DE -- GND
    ear.RE -- GND
    ear.DI -- GND
";

/// Two that talk at once, and a third that listens. Where both say the same a real receiver hears it, for both
/// drivers pull the same way; where they differ the wires are near 0 V, and what it hears is no character of either.
#[test]
fn two_talk_at_once() {
    let says = |text: &str| {
        format!("{LINE}int main(void) {{\nbegin();\nhal_sleep_ms(4);\nsay(\"{text}\", {});\nfor (;;)\nhal_idle();\n}}\n", text.len())
    };
    let heard = |name: &str, first: &str, second: &str| {
        let r = wired(name, Fidelity::Fast, &[first, second], EAR, "ear.RO").1;
        println!("{:?} {:?}", r.nodes[0].consoles, r.nodes[0].log);
        let bad = r.nodes[0].log.iter().filter(|l| l.part == "earterm" && l.text.starts_with("framing error")).count();
        (r.nodes[0].consoles["earterm"].clone(), bad)
    };
    assert_eq!(heard("talk-same", &says("ab1c"), &says("ab1c")), ("ab1c".to_string(), 0));
    assert_eq!(heard("talk-other", &says("ab1c"), &says("ab2c")), ("abc".to_string(), 1));
    // Who only holds the pair leaves the wires near 0 V at every space of the other: that is no character at all.
    let holds = format!("{LINE}int main(void) {{\nbegin();\nhal_pin_write(BOARD_TALK, true);\nfor (;;)\nhal_idle();\n}}\n");
    assert_eq!(heard("talk-held", &says("ab1c"), &holds), (String::new(), 0));
}

/// The same for one that reads the edges of its input, as the CH32V003 does. Between the levels a receiver stays as it
/// was: of `1`, on the wire 0 1000 1100 1, and `2`, 0 0100 1100 1, it makes 0 0000 1100 1, which is `0`; of `a` and `R`,
/// 0 1000 0110 1 and 0 0100 1010 1, it makes 0 0000 0010 1, which is `@`.
#[test]
fn a_reader_of_edges_hears_two_that_talk_at_once() {
    let says = |text: &str, late: u32| {
        format!(
            "{LINE}int main(void) {{\nbegin();\nhal_sleep_ms(4);\nhal_delay_us({late});\nsay(\"{text}\", {});\nfor (;;)\nhal_idle();\n}}\n",
            text.len()
        )
    };
    let more = format!(
        "{EAR}    three: Ch32v003
    three.VDD -- V3V3
    three.VSS -- GND
    three.uart(link).rx -- ear.RO
    net TOLD
    three.uart(link).tx -- TOLD
"
    );
    // It tells what it has heard when all is said, for its own transmitter must not be what the others wait for.
    let tells = r#"
#include "board.h"
#include "hal.h"
int main(void) {
    hal_init();
    hal_uart_init(BOARD_LINK, BAUD);
    char text[16];
    int count = 0;
    while (hal_millis() < 20) {
        int got = hal_uart_get(BOARD_LINK);
        if (got >= 0 && count < 16)
            text[count++] = (char)got;
    }
    hal_uart_write(BOARD_LINK, text, (size_t)count);
    for (;;)
        hal_idle();
}
"#;
    let heard = |name: &str, fidelity: Fidelity, first: &str, second: &str| {
        let r = wired(name, fidelity, &[first, second, tells], &more, "TOLD").1;
        println!("{:?} {:?}", r.nodes[0].consoles, r.nodes[0].log);
        r.nodes[0].consoles["earterm"].clone()
    };
    let holds = format!("{LINE}int main(void) {{\nbegin();\nhal_pin_write(BOARD_TALK, true);\nfor (;;)\nhal_idle();\n}}\n");
    for (name, fidelity) in [("fast", Fidelity::Fast), ("exact", Fidelity::Exact)] {
        let heard = |what: &str, first: &str, second: &str| heard(&format!("edges-{what}-{name}"), fidelity, first, second);
        assert_eq!(heard("same", &says("ab1c", 0), &says("ab1c", 0)), "ab1c", "{name}");
        assert_eq!(heard("other", &says("ab1c", 0), &says("Rb2c", 0)), "@b0c", "{name}");
        assert_eq!(heard("held", &says("ab1c", 0), &holds), "", "{name}");
        // One after the other.
        assert_eq!(heard("after", &says("ab", 0), &says("c", 1000)), "abc", "{name}");
    }
}

/// Whoever has talked and does not let go of the pair again keeps everybody else from it, and hears no answer.
#[test]
fn a_pair_that_is_never_let_go() {
    let once = "int main(void) {\nbegin();\nsay(\"a012\\n\", 5);\nfor (;;)\nhal_idle();\n}\n";
    let told = |name: &str, line: &str| {
        let (d, r) = played(name, Fidelity::Fast, &[line, once].concat());
        findings(&d, &[r]).0.into_iter().filter(|x| x.code == "S038").map(|x| x.message).collect::<Vec<_>>()
    };
    assert_eq!(told("talk-lets-go", LINE), [""; 0]);
    let found = told("talk-holds", &LINE.replace("hal_pin_write(BOARD_TALK, false);", ""));
    assert!(found.len() == 1 && found[0].starts_with("`onebus` drives its pair to the end of `talk`"), "{found:?}");
}

#[test]
fn two_ch32v003_on_a_pair() {
    let first = [LINE, ASKS].concat();
    let [fast, exact] = [("talk-fast", Fidelity::Fast), ("talk-exact", Fidelity::Exact)].map(|(name, f)| played(name, f, &first).1);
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

/// It listens with BAUD and answers what it hears, and says once what its converter reads.
const DEAF: &str = r#"
#include "board.h"
#include "hal.h"
int main(void) {
    hal_init();
    hal_uart_init(BOARD_LINK, BAUD);
    if (hal_adc_read(BOARD_LEVEL) > 60000)
        hal_uart_puts(BOARD_LINK, "full\n");
    for (;;) {
        int got = hal_uart_get(BOARD_LINK);
        if (got == '?')
            hal_uart_puts(BOARD_LINK, "here\n");
    }
}
"#;

/// What `mcu` says when DEAF runs on it, and the help beside the broken promise. `name` only has to be its own.
fn deaf(name: &str, chip: &str, wires: &str, baud: u32, volts: &str) -> (Vec<String>, Option<String>) {
    let mut p = Project::detached();
    p.root = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    p.manifest.device.name = "deaf".into();
    p.manifest.device.firmware = vec!["fw/main.c".into()];
    std::fs::create_dir_all(p.root.join("fw")).unwrap();
    std::fs::write(p.root.join("fw/main.c"), format!("#define BAUD {baud}\n{DEAF}")).unwrap();
    let source = "use mcu/@M, passive, world/bench-supply, world/terminal
device Deaf {
    net V3V3 3.3V
    net GND ground
    net SENSE
    mcu: @C
@W
    mcu.adc(level) -- SENSE
    harness {
        bench: BenchSupply
        bench.P -- V3V3
        bench.N -- GND
        cell: BenchSupply
        cell.P -- SENSE
        cell.N -- GND
        pc: Terminal
        pc.GND -- GND
        pc.uart -- mcu.uart(link)
    }
}
scenario asked for @Ems {
    at 0ms { set bench.volts 3.3V; set cell.volts @V }
    at @Tms send pc \"status? \"
    expect pc \"here\"
}
";
    // The program in the ROM of the ESP32-C3 takes its time.
    let asked = if chip.starts_with("Esp") { 430 } else { 30 };
    let source = source.replace("@T", &asked.to_string()).replace("@E", &(asked + 30).to_string());
    let package = ["ch32v003", "stm32f4", "stm32", "esp32c3"].into_iter().find(|m| chip.to_lowercase().starts_with(m)).unwrap();
    let source = source.replace("@M", package).replace("@C", chip).replace("@W", wires).replace("@V", volts);
    p.overlay.insert(p.manifest.device.hardware.clone(), source);
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&Default::default())));
    let image = build(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let options = SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None };
    let mut s = Session::start(&image, &d, &options).unwrap();
    let r = run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap();
    let log: Vec<String> = r.nodes[0].log.iter().filter(|l| l.part == "mcu").map(|l| l.text.clone()).collect();
    let found = findings(&d, &[r]).0;
    assert_eq!(found.iter().any(|f| f.code == "S034"), log.iter().any(|l| l.contains(" listens with ")), "{found:#?}");
    let help = found.into_iter().find(|f| f.code == "S001").and_then(|f| f.help);
    println!("{name}: {log:#?} {help:?}");
    (log, help)
}

/// Whether the line names these two rates, to 1 %.
fn tells_rates(line: &str, own: f64, comes: f64) -> bool {
    let near = |text: &str, baud: f64| (text.parse::<f64>().unwrap() / baud - 1.0).abs() < 0.01;
    let (a, b) = line.split_once(" listens with ").and_then(|(_, l)| l.split_once(" baud, but what comes has ")).unwrap();
    near(a, own) && near(b.strip_suffix(" baud").unwrap(), comes)
}

/// Whoever reads that an answer has not come reads beside it what only the simulation sees.
#[test]
fn why_nobody_answers() {
    let told = |name: &str, baud, volts: &str| {
        deaf(name, "Ch32v003", "mcu.VDD -- V3V3\nmcu.VSS -- GND\nV3V3 -- c: Cap(100nF) -- GND", baud, volts)
    };
    assert_eq!(told("deaf-not", 115200, "3.2V"), (Vec::new(), None));
    // 1.5 % is what a serial port forgives.
    assert_eq!(told("deaf-near", 117000, "3.33V"), (Vec::new(), None));
    let (log, help) = told("deaf-both", 57600, "3.5V");
    assert_eq!(log.len(), 2, "each once: {log:#?}");
    assert!(log[0].ends_with("has 3.50 V, but its converter reads 3.30 V at most"), "{log:#?}");
    assert!(tells_rates(&log[1], 57600.0, 115200.0), "{log:#?}");
    let help = help.unwrap();
    assert!(log.iter().all(|l| help.contains(l)), "{help}");
    // Slower than it listens
    let (log, _) = told("deaf-fast", 230400, "3.2V");
    assert!(log.len() == 1 && tells_rates(&log[0], 230400.0, 115200.0), "{log:#?}");
    // A whole character is shorter than half a bit, or ends before the first edge comes.
    for baud in [9600, 1_500_000] {
        let (log, _) = told(&format!("deaf-far-{baud}"), baud, "3.2V");
        assert!(log.len() == 1 && tells_rates(&log[0], f64::from(baud), 115200.0), "{log:#?}");
    }
}

/// A terminal whose bits are twelve times as long as those that come never sees a start bit. It has an excuse, its owner has none.
#[test]
fn a_terminal_that_hears_nothing_at_all() {
    let g431 = "mcu.VBAT -- V3V3\nmcu.VDD_24 -- V3V3\nmcu.VDD_36 -- V3V3\nmcu.VDD_48 -- V3V3\nmcu.VDDA -- V3V3
mcu.VREF -- V3V3\nmcu.VSS_23 -- GND\nmcu.VSS_35 -- GND\nmcu.VSS_47 -- GND\nmcu.VSSA -- GND";
    // One hears levels, the other one sends messages.
    for (chip, wires) in [("mcu/ch32v003, Ch32v003", "mcu.VDD -- V3V3\nmcu.VSS -- GND"), ("mcu/stm32, Stm32g431cb", g431)] {
        let (package, chip) = chip.split_once(", ").unwrap();
        let said = hears_nothing(&TALKS.replace("@M", package).replace("@C", chip).replace("@W", wires));
        assert!(said.len() == 1, "{chip}: {said:#?}");
        assert!(["115200 baud", "9600"].iter().all(|rate| said[0].contains(rate)), "{chip}: {said:#?}");
    }
}

const TALKS: &str = "use @M, passive, world/bench-supply, world/terminal
device Talks {
    net V3V3 3.3V
    net GND ground
    mcu: @C
    @W
    V3V3 -- c: Cap(100nF) -- GND
    harness {
        bench: BenchSupply
        bench.P -- V3V3
        bench.N -- GND
        pc: Terminal(9600baud)
        pc.GND -- GND
        pc.uart -- mcu.uart(link)
    }
}
scenario talks for 50ms { at 0ms set bench.volts 3.3V }
";

fn hears_nothing(source: &str) -> Vec<String> {
    let mut p = fake::project(source);
    p.manifest.device.firmware = vec!["main.c".into()];
    let main = "#include \"board.h\"\n#include \"hal.h\"\nint main(void) {\nhal_init();\nhal_uart_init(BOARD_LINK, 115200);\n\
                hal_uart_puts(BOARD_LINK, \"ready\\n\");\nfor (;;)\nhal_idle();\n}\n";
    p.overlay.insert("main.c".into(), main.into());
    let d = fake::compile(&p);
    let image = build(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let r = run_scenario(&mut fake::start(&image, &d, &d.scenarios[0]), &d, &d.scenarios[0], &RunOptions::default()).unwrap();
    r.nodes[0].log.iter().filter(|l| l.part == "pc").map(|l| l.text.clone()).collect()
}

#[test]
fn why_nobody_answers_on_other_chips() {
    let f405 = "mcu.VBAT -- V3V3\nmcu.VDD_19 -- V3V3\nmcu.VDD_32 -- V3V3\nmcu.VDD_48 -- V3V3\nmcu.VDD_64 -- V3V3
mcu.VDDA -- V3V3\nmcu.VSS_18 -- GND\nmcu.VSS_63 -- GND\nmcu.VSSA -- GND";
    let g431 = "mcu.VBAT -- V3V3\nmcu.VDD_24 -- V3V3\nmcu.VDD_36 -- V3V3\nmcu.VDD_48 -- V3V3\nmcu.VDDA -- V3V3
mcu.VREF -- V3V3\nmcu.VSS_23 -- GND\nmcu.VSS_35 -- GND\nmcu.VSS_47 -- GND\nmcu.VSSA -- GND";
    let c3 = "mcu.3V3 -- V3V3\nmcu.GND -- GND\nV3V3 -- ren: Res(10k) -- mcu.EN\nV3V3 -- r8: Res(10k) -- mcu.IO8";
    // The C3 converts up to about 3 V; what its datasheet promises ends at 2.5 V.
    let chips = [
        ("Stm32f405rg", f405, "3.2V", "but its converter reads 3.30 V at most"),
        ("Stm32g431cb", g431, "3.2V", "but its converter reads 3.30 V at most"),
        ("Esp32c3Mini1", c3, "2.4V", "which is more than its converter can tell"),
    ];
    for (chip, wires, fits, above) in chips {
        let (log, help) = deaf(&format!("{chip}-hears"), chip, wires, 115200, fits);
        assert!(log.iter().all(|l| !l.contains(" listens with ") && !l.contains("converter")), "{chip}: {log:#?}");
        assert_eq!(help, None, "{chip}");
        let (log, help) = deaf(&format!("{chip}-deaf"), chip, wires, 57600, "3.5V");
        let help = help.unwrap();
        for text in [" has 3.50 V, ", above, " listens with "] {
            assert_eq!(log.iter().filter(|l| l.contains(text)).count(), 1, "{chip}, `{text}`: {log:#?}");
            assert!(help.contains(text), "{chip}: {help}");
        }
        assert!(tells_rates(log.iter().find(|l| l.contains(" listens with ")).unwrap(), 57600.0, 115200.0), "{chip}: {log:#?}");
        for baud in [9600, 1_500_000] {
            let (log, _) = deaf(&format!("{chip}-far-{baud}"), chip, wires, baud, fits);
            let said: Vec<_> = log.iter().filter(|l| l.contains(" listens with ")).collect();
            assert!(said.len() == 1 && tells_rates(said[0], f64::from(baud), 115200.0), "{chip}, {baud}: {log:#?}");
        }
    }
}
