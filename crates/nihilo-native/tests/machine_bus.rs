//! Boards on a pair of RS-485, each with a controller and firmware of its own.

mod machines;

use machines::{Made, cut, made, written};
use nihilo_ir::Fidelity;
use nihilo_ir::machine::MachineAction;
use nihilo_lang::{FirmwareSection, Project, compile};
use nihilo_native::{Played, RunOptions, Session, SessionOptions, build, run_scenario};

const TALK: [(&str, &str); 3] = [
    ("package.nhl", include_str!("registry/test/talk/package.nhl")),
    ("talk.c", include_str!("registry/test/talk/talk.c")),
    ("bits.c", include_str!("registry/test/talk/bits.c")),
];

/// A controller and its transceiver, with names in front of theirs. It hears only while it does not talk.
fn node(name: &str) -> String {
    let pins = [("V3V3", "VDD_24 VDD_36 VDD_48 VDDA VREF VBAT"), ("GND", "VSS_23 VSS_35 VSS_47 VSSA")];
    let supply = pins.map(|(net, pins)| pins.split(' ').map(|pin| format!("    {name}mcu.{pin} -- {net}\n")).collect::<String>());
    let supply = supply.concat();
    format!(
        "    {name}mcu: Stm32g431cb
{supply}    {name}bus: PairDriver
    {name}bus.VCC -- V3V3
    {name}bus.GND -- GND
    {name}bus.A -- A
    {name}bus.B -- B
    {name}bus.D -- {name}mcu.uart(link).tx
    {name}bus.R -- {name}mcu.uart(link).rx
    V3V3 -- {name}up: Res(10k) -- {name}bus.R
    {name}bus.DE -- {name}mcu.out(talk)
    {name}bus.NRE -- {name}bus.DE
    {name}bus.DE -- {name}down: Res(10k) -- GND
"
    )
}

const PLUG: &str = "    PLUG: Header4
    PLUG.P1 -- V3V3
    PLUG.P2 -- A
    PLUG.P3 -- B
    PLUG.P4 -- GND
";
const USES: &str = "use mcu/stm32, connector/header, passive, switch/ts1187a, transistor/ao3400a
use world/bench-supply, world/terminal, test/talk
";
const BENCH: &str = "        bench: BenchSupply\n        bench.P -- V3V3\n        bench.N -- GND\n";
const HEAD: &str = "    net V3V3 3.3V\n    net GND ground\n    net A\n    net B\n";

fn master() -> String {
    let (node, plug) = (node(""), PLUG.replace("PLUG", "out"));
    format!(
        "{USES}device Master {{\n{HEAD}{node}{plug}    A -- end: Res(100ohm) -- B
    A -- short: Button -- B
    harness {{\n{BENCH}        term: Terminal\n        term.GND -- GND\n        term.RX -- bus.R\n    }}
    limits {{ supply-current 3A }}\n}}\n"
    )
}

/// One of a chain, with a motor of its own that its controller switches.
fn hears() -> String {
    let (node, one, other) = (node(""), PLUG.replace("PLUG", "in"), PLUG.replace("PLUG", "out"));
    format!(
        "{USES}use test/brushed\ndevice Hears {{\n{HEAD}    net V6 6V\n    net LOW\n    net SHAFT\n{node}{one}{other}
    q: Ao3400a
    q.S -- GND
    q.D -- LOW
    q.G -- mcu.out(run)
    q.G -- off: Res(10k) -- GND
    harness {{\n{BENCH}        term: Terminal\n        term.GND -- GND\n        term.RX -- bus.R
        m: Brushed\n        m.P -- V6\n        m.N -- LOW\n        m.SHAFT -- SHAFT
        drive: BenchSupply\n        drive.P -- V6\n        drive.N -- GND\n    }}
    limits {{ supply-current 100mA }}\n}}\n"
    )
}

const PACKAGE: &str = r#"package "1.0.0"
brief "A motor with brushes"
part Brushed {
    class harness
    brief "Turns a shaft"
    param inertia number 2e-6
    pin 1 P passive
    pin 2 N passive
    pin 3 SHAFT analog
    port out shaft { shaft SHAFT }
    model { resistor r P A ohms 2ohm; supply e A N volts 0V ohms 0.05ohm }
    behavior "brushed.c" { symbol brushed }
}
"#;
/// The voltage that turning makes follows the speed 50 us later at the most.
const MODEL: &str = r#"#include "nh_model.h"
#define KT 0.02
static void wake(nh_part *p, void *state) {
    (void)state;
    nh_torque(p, PIN_SHAFT, KT * nh_amps(p, ELEMENT_R));
    nh_tune(p, ELEM_E_VOLTS, KT * nh_speed(p, PIN_SHAFT));
    nh_wake_at(p, nh_now(p) + 50 * NH_US);
}
static void power(nh_part *p, void *state, bool on) {
    if (on) {
        nh_inertia(p, PIN_SHAFT, nh_param(p, PARAM_INERTIA));
        wake(p, state);
    }
}
const nh_model brushed = {.name = "brushed", .power = power, .wake = wake};
"#;

/// What both kinds of firmware begin with: one end talks at a time.
const LINE: &str = r#"
#include "board.h"
#include "hal.h"
#ifndef BAUD
#define BAUD 115200
#endif
static void say(const char *text, size_t length) {
    hal_pin_write(BOARD_TALK, true);
    hal_uart_write(BOARD_LINK, text, length);
    hal_delay_us(300); /* the last character is still on its way */
    hal_pin_write(BOARD_TALK, false);
}
static void begin(void) {
    hal_pin_mode(BOARD_TALK, HAL_OUT);
    hal_uart_init(BOARD_LINK, BAUD);
}
"#;
/// Asks with one letter and the next every 5 ms.
const ASKS: &str = r#"
int main(void) {
    hal_init();
    begin();
    for (char letter = 'a';; letter = (char)(letter == 'z' ? 'a' : letter + 1)) {
        hal_sleep_ms(5);
        say(&letter, 1);
    }
}
"#;
/// Answers those letters that are its own with the capital, and lets its motor run from the tenth on.
const ANSWERS: &str = r#"
#ifndef MANY
#define MANY 1
#define ID 0
#endif
int main(void) {
    hal_init();
    begin();
#ifdef BOARD_RUN
    hal_pin_mode(BOARD_RUN, HAL_OUT);
#endif
#ifdef ALONE
    /* Nobody is there to ask: it does the work of both. */
    for (char letter = 'a';; letter = (char)(letter == 'z' ? 'a' : letter + 1)) {
        hal_sleep_ms(5);
        say(&letter, 1);
        hal_pin_write(BOARD_RUN, letter >= 'j' || hal_pin_read(BOARD_RUN));
    }
#endif
    for (;;) {
        int got = hal_uart_get(BOARD_LINK);
        if (got < 0) {
            hal_idle();
            continue;
        }
#ifdef BOARD_RUN
        if (got == 'j')
            hal_pin_write(BOARD_RUN, true);
#endif
        if (got >= 'a' && got <= 'z' && (got - 'a') % MANY == ID) {
            char back = (char)(got - 'a' + 'A');
            hal_delay_us(500);
            say(&back, 1);
        }
    }
}
"#;

/// A master and this many joints in a row, each fed through the cable from the one before.
fn chain(joints: usize) -> String {
    let mut links = String::from("    link base { box 80mm x 80mm x 60mm; mass 1kg }\n    master: Master\n");
    let (mut cables, mut story) = (String::new(), String::new());
    for i in 0..joints {
        let from = if i == 0 { "master/out".into() } else { format!("n{}/out", i - 1) };
        let on = if i == 0 { "base".into() } else { format!("arm{}", i - 1) };
        links += &format!(
            "    n{i}: Hears(ID: {i}, MANY: {joints}) {{ on {on}; without bench }}
    link arm{i} {{ box 20mm x 20mm x 60mm; mass 50g }}
    joint j{i} from {on} to arm{i} {{
        hinge z\n        at 0mm 0mm 60mm\n        range -4000deg..4000deg\n        drive n{i}/m.SHAFT ratio 20\n        safe coast\n    }}\n"
        );
        cables += &format!("    cable lead{i} from {from} to n{i}/in {{\n        length 300mm\n        gauge 24\n");
        cables += &(1..5).map(|p| format!("        wire P{p} to P{p}\n")).collect::<String>();
        cables += "    }\n";
        story += &format!("    at 0ms set n{i}/drive.volts 6V\n");
    }
    format!(
        "use master, hears\nmachine Chain {{\n{links}{cables}    limits {{ cable-drop 10% }}\n}}
scenario talk for 100ms {{\n    at 0ms set master/bench.volts 3.3V\n{story}}}\n"
    )
}

fn chained(name: &str, machine: &str) -> Made {
    let (asks, answers) = (format!("{LINE}{ASKS}"), format!("{LINE}{ANSWERS}"));
    let toml = "[device]\nname = \"node\"\nfirmware = [\"fw/main.c\"]\n";
    let (master, hears) = (master(), hears());
    let mut files = vec![("nihilo.toml".to_string(), "[machine]\nname = \"chain\"\n"), ("hw/main.nhl".into(), machine)];
    for (dir, hardware, firmware) in [("master", &master, &asks), ("hears", &hears, &answers)] {
        files.extend([
            (format!("{dir}/nihilo.toml"), toml),
            (format!("{dir}/hw/main.nhl"), hardware),
            (format!("{dir}/fw/main.c"), firmware),
        ]);
        files.extend(TALK.map(|(file, text)| (format!("{dir}/packages/test/talk/{file}"), text)));
        files.extend([("package.nhl", PACKAGE), ("brushed.c", MODEL)].map(|(f, text)| (format!("{dir}/packages/test/brushed/{f}"), text)));
    }
    made(&written(name, &files.iter().map(|(a, b)| (a.as_str(), *b)).collect::<Vec<_>>()))
}

/// What the terminals beside the two receivers show.
fn heard(p: &Played) -> (&str, &str) {
    let n = &p.report.nodes[0];
    (&n.consoles["master/term"], &n.consoles["n0/term"])
}

/// Both circuits on one board, with the two programs.
fn on_one_board() -> (Vec<(String, Vec<f64>)>, f64) {
    let mut p = Project::detached();
    p.root = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("bus-board");
    p.manifest.device.name = "both".into();
    p.manifest.device.firmware.clear();
    let mut package = p.registry.get("world/terminal").unwrap().clone();
    package.path = "test/talk".into();
    package.files = TALK.map(|(file, text)| (file.to_string(), text.as_bytes().to_vec().into())).into();
    p.registry.insert(package);
    std::fs::create_dir_all(p.root.join("fw")).unwrap();
    for (chip, text) in [("mmcu", ASKS), ("hmcu", ANSWERS)] {
        let file = format!("fw/{chip}.c");
        std::fs::write(p.root.join(&file), format!("{LINE}{text}")).unwrap();
        p.manifest.firmware.insert(chip.into(), FirmwareSection { sources: vec![file], ..Default::default() });
    }
    let (one, other) = (node("m"), node("h"));
    let source = format!(
        "{USES}device Both {{\n{HEAD}{one}{other}    A -- end: Res(100ohm) -- B
    harness {{\n{BENCH}        mterm: Terminal\n        mterm.GND -- GND\n        mterm.RX -- mbus.R
        hterm: Terminal\n        hterm.GND -- GND\n        hterm.RX -- hbus.R\n    }}
    limits {{ supply-current 1A }}\n}}\nscenario talk for 100ms {{\n    at 0ms set bench.volts 3.3V\n}}\n"
    );
    p.overlay.insert(p.manifest.device.hardware.clone(), source);
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&Default::default())));
    let image = build(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None }).unwrap();
    let r = run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap();
    let n = &r.nodes[0];
    println!("{:?}", n.log);
    (["mterm", "hterm"].map(|t| (n.consoles[t].clone(), n.lines[t].clone())).to_vec(), r.host_seconds)
}

#[test]
fn a_bus_between_boards_is_like_one_on_a_board() {
    let made = chained("bus-one", &chain(1));
    let p = made.play(&made.with("talk", &[]), Fidelity::Fast, &[]);
    let (board, seconds) = on_one_board();
    println!("{:?} in {} s, on one board {board:?} in {seconds} s", heard(&p), p.report.host_seconds);
    let (answers, asked) = heard(&p);
    assert!(asked.starts_with("abcdefgh") && answers.starts_with("ABCDEFGH"), "{:?}", heard(&p));
    assert_eq!((answers, asked), (board[0].0.as_str(), board[1].0.as_str()));

    // The motor runs from the letter on that says so, and no earlier.
    let said = p.report.nodes[0].lines["n0/term"].clone();
    let track = &p.motion.links[made.stand.moving.joints[0]];
    let starts = p.motion.at[track.speed.iter().position(|w| w.abs() > 1e-3).unwrap()];
    println!("the joint starts at {starts} s; {said:?}");
    assert!(starts > 0.05 && starts < 0.07 && *track.angle.last().unwrap() > 0.05, "{starts} {:?}", track.angle.last());
}

/// One joint with nobody beside it.
const ALONE: &str = "use hears
machine Alone {
    link base { box 80mm x 80mm x 60mm; mass 1kg }
    n0: Hears(ALONE: 1) { on base }
    link arm0 { box 20mm x 20mm x 60mm; mass 50g }
    joint j0 from base to arm0 {
        hinge z
        at 0mm 0mm 60mm
        range -4000deg..4000deg
        drive n0/m.SHAFT ratio 20
        safe coast
    }
}
scenario talk for 100ms {
    at 0ms set n0/bench.volts 3.3V
    at 0ms set n0/drive.volts 6V
}
";

/// Seconds of this computer for one second of the machine while all motors run and somebody talks.
fn pace(made: &Made) -> f64 {
    let mut sc = made.with("talk", &[]);
    let short = made.play(&sc, Fidelity::Fast, &[]).report.host_seconds;
    sc.duration = 0.3;
    let long = made.play(&sc, Fidelity::Fast, &[]);
    for j in &made.stand.moving.joints {
        assert!(long.motion.links[*j].angle.last().unwrap().abs() > 0.02);
    }
    (long.report.host_seconds - short) / 0.2
}

#[test]
fn six_units_on_one_bus() {
    let paces: Vec<f64> = [0, 1, 5]
        .map(|joints| {
            if joints == 0 {
                return pace(&chained("bus-alone", ALONE));
            }
            let made = chained(&format!("bus-{joints}"), &chain(joints));
            let p = made.play(&made.with("talk", &[]), Fidelity::Fast, &[]);
            // Beside the receiver of the first joint everything is heard but what that joint says itself.
            let asked = heard(&p).1.replace(|c: char| c.is_uppercase(), "");
            assert!(asked.to_uppercase().starts_with(heard(&p).0), "{:?}", heard(&p));
            assert_eq!(heard(&p).1.contains('B'), joints > 1);
            assert!(heard(&p).0.starts_with("ABCDEFGHIJK"), "{:?}", heard(&p));
            for j in &made.stand.moving.joints {
                assert!(*p.motion.links[*j].angle.last().unwrap() > 0.02);
            }
            pace(&made)
        })
        .to_vec();
    println!("host seconds per second: 1 unit {:.2}, 2 units {:.2}, 6 units {:.2}", paces[0], paces[1], paces[2]);
}

#[test]
fn a_bus_with_faults() {
    let good = chained("bus-good", &chain(1));
    // One wire says nothing about the difference that a receiver looks at.
    for wire in [1, 2] {
        let p = good.play(&good.with("talk", &[(0.051, cut(0, Some(wire), None))]), Fidelity::Fast, &[]);
        let (answers, _) = heard(&p);
        println!("wire {wire} cut: {:?}", heard(&p));
        assert!(answers.starts_with("ABCDEF") && answers.len() < 9, "{answers}");
    }
    let press = nihilo_ir::Action::Set {
        part: good.machine.design(0).part_by_path("short").unwrap(),
        stimulus: "pressed".into(),
        value: 1.0,
        over: 0.0,
    };
    let p = good.play(&good.with("talk", &[(0.051, MachineAction::Unit { unit: 0, action: press })]), Fidelity::Fast, &[]);
    println!("shorted: {:?}", heard(&p));
    assert!(heard(&p).0.starts_with("ABCDEF") && heard(&p).0.len() < 9, "{:?}", heard(&p));

    let crossed = chain(1).replace("wire P2 to P2", "wire P2 to P3").replace("wire P3 to P3", "wire P3 to P2");
    let slow = chain(1).replace("ID: 0", "BAUD: 57600, ID: 0");
    for (name, machine) in [("crossed", crossed), ("slow", slow)] {
        let bad = chained(&format!("bus-{name}"), &machine);
        let p = bad.play(&bad.with("talk", &[]), Fidelity::Fast, &[]);
        println!("{name}: {:?}", heard(&p));
        // The terminal beside the receiver reads at the rate of the master.
        assert_eq!((heard(&p).0, heard(&p).1.contains("abc")), ("", name == "slow"));
    }
}
