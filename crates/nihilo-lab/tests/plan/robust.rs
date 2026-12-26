//! Boards that offer less than the jig would like, and the same work on fewer
//! processors.

use crate::common::*;
use crate::watched;
use nihilo_ir::*;
use nihilo_lab::{coverage, sheet, test_plan};
use nihilo_lang::compile;
use nihilo_native::build_firmware;
use std::process::Command;

/// Plan and coverage of the sensor node without the contacts on these nets. The plug,
/// which touches all supplies, goes with any of them; ground has a test point as well.
fn without(nets: &[&str]) -> (Design, TestPlan, Coverage) {
    let (mut p, _) = device("node");
    let file = p.manifest.device.hardware.clone();
    let text = std::fs::read_to_string(p.root.join(&file)).unwrap();
    let plug = "    plug: Header4\n";
    assert!(text.contains(plug));
    p.overlay.insert(file, text.replace(plug, &format!("{plug}    tg: TestPoint\n    tg.P -- GND\n")));
    let d = compile(&p).design.unwrap();
    let f = build_firmware(&p, &d).unwrap();
    let mut l = rows(&d);
    let contact = |p: &Placement| {
        let named = d.parts[p.part].pins.iter().flatten().any(|n| nets.contains(&d.nets[*n].name.as_str()));
        named && matches!(d.def(p.part).class, PartClass::TestPoint | PartClass::Connector)
    };
    l.placements.retain(|p| !contact(p));
    let plan = watched(|w| test_plan(&p, &d, &l, &f, w)).unwrap();
    let coverage = watched(|w| coverage(&p, &d, &l, &plan, &f, w)).unwrap();
    (d, plan, coverage)
}

fn does(plan: &TestPlan) -> Vec<&'static str> {
    let mut all: Vec<_> = plan.steps.iter().map(|s| kind(&s.action)).collect();
    all.dedup();
    all
}

fn kind(a: &TestAction) -> &'static str {
    match a {
        TestAction::MeasureOhms { .. } => "ohms",
        TestAction::MeasureFarads { .. } => "farads",
        TestAction::MeasurePlugs { .. } => "plugs",
        TestAction::MeasureDrop { .. } => "drop",
        TestAction::Power { .. } => "power",
        TestAction::MeasureVolts { .. } => "volts",
        TestAction::MeasureSupplyAmps { .. } => "amps",
        TestAction::Flash { .. } => "flash",
        TestAction::Expect { .. } => "expect",
        TestAction::Send { .. } => "send",
        TestAction::Operator { .. } => "operator",
    }
}

fn codes(plan: &TestPlan) -> Vec<&str> {
    plan.notes.iter().map(|n| n.code.as_str()).collect()
}

#[test]
fn nothing_reaches_ground() {
    let (_, plan, c) = without(&["GND", "V3V3"]);
    assert!(plan.steps.is_empty() && plan.probes.is_empty(), "{plan:?}");
    assert!(codes(&plan).contains(&"Q001"), "{:?}", plan.notes);
    assert!(c.share() == 0.0 && c.reasons.iter().all(|r| !r.is_empty()), "{:?}", c.reasons);
}

#[test]
fn a_supply_without_a_contact() {
    let (_, plan, c) = without(&["V3V3"]);
    assert!(codes(&plan).contains(&"Q002") && !codes(&plan).contains(&"Q001"), "{:?}", plan.notes);
    let does = does(&plan);
    assert!(does.contains(&"ohms") && does.iter().all(|k| ["ohms", "farads", "drop", "plugs", "operator"].contains(k)), "{does:?}");
    assert!(c.share() > 0.0 && c.share() < 0.7, "{}", c.share());
}

#[test]
fn a_chip_that_cannot_be_written() {
    let (d, plan, _) = without(&["mcu.PD1"]);
    assert!(codes(&plan).contains(&"Q004"), "{:?} {:?}", plan.notes, d.nets.iter().map(|n| &n.name).collect::<Vec<_>>());
    let does = does(&plan);
    assert!(does.contains(&"power") && !does.iter().any(|k| ["flash", "expect", "send"].contains(k)), "{does:?}");
}

/// The light without a chip, changed.
fn light(changes: &[(&str, &str)]) -> (Design, TestPlan, Coverage) {
    let (mut p, _) = device("lamp");
    let file = p.manifest.device.hardware.clone();
    let mut text = std::fs::read_to_string(p.root.join(&file)).unwrap();
    for (from, to) in changes {
        assert_eq!(text.matches(from).count(), 1, "`{from}`");
        text = text.replace(from, to);
    }
    p.overlay.insert(file, text);
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let l = rows(&d);
    let plan = watched(|w| test_plan(&p, &d, &l, &[], w)).unwrap_or_else(|e| panic!("{e:?}"));
    let coverage = watched(|w| coverage(&p, &d, &l, &plan, &[], w)).unwrap();
    (d, plan, coverage)
}

/// The nets that the jig feeds, and what it says about them.
fn fed<'a>(d: &'a Design, plan: &'a TestPlan) -> (Vec<&'a str>, Vec<(Severity, &'a str)>) {
    let net = |s: &TestStep| if let TestAction::Power { net, .. } = s.action { Some(d.nets[net].name.as_str()) } else { None };
    let notes = plan.notes.iter().filter(|n| n.code == "Q002").map(|n| (n.severity, n.message.as_str()));
    (plan.steps.iter().filter_map(net).collect(), notes.collect())
}

/// Somebody gives the voltage behind a diode a name. The board makes it, so a board
/// without the diode is dark in the jig as it is at home.
#[test]
fn a_supply_that_the_board_makes_from_another() {
    let behind = [
        ("use passive\n", "use passive\nuse diode/1n4148w\n"),
        ("    net GATE\n", "    net GATE\n    net VLAMP 4.3V\n    VIN -- dp: Diode4148 -- VLAMP\n    VLAMP -- cl: Cap(1uF) -- GND\n"),
        ("    VIN -- rled:", "    VLAMP -- rled:"),
    ];
    let without_source = [&behind[..], &[("        bench.P -- VIN\n", "")]].concat();
    // Whatever stands first in the source.
    for changes in [&behind[..], &without_source] {
        let (d, plan, c) = light(changes);
        assert_eq!(fed(&d, &plan), (vec!["VIN"], vec![]));
        let diode = d.part_by_path("dp").unwrap();
        for wanted in [Fault::Missing { part: diode }, Fault::Reversed { part: diode }] {
            let found = c.faults.iter().find(|f| f.0 == wanted).unwrap();
            assert!(found.1.is_some(), "a board with {wanted:?} passes");
        }
    }
}

/// Behind a switch that is off nothing would be tested. The jig feeds that, and says so.
#[test]
fn a_supply_behind_a_switch() {
    let (d, plan, _) = light(&[
        ("    net GATE\n", "    net GATE\n    net VBAT 5V\n    VBAT -- main: Button -- VIN\n"),
        ("    plug.P4 -- GND\n", "    plug.P4 -- VBAT\n"),
        ("bench.P -- VIN", "bench.P -- VBAT"),
        ("    at 300ms press sw for 200ms", "    at 100ms press main for 600ms\n    at 300ms press sw for 200ms"),
    ]);
    let (feeds, notes) = fed(&d, &plan);
    assert_eq!(feeds, ["VBAT", "VIN"]);
    assert!(matches!(notes[..], [(Severity::Note, text)] if text.contains("VIN has no voltage while VBAT is on")), "{notes:?}");
}

/// The source feeds a net without a name for its voltage, and the board is fed behind the
/// fuse.
#[test]
fn a_supply_behind_a_fuse() {
    let (d, plan, _) = light(&[
        ("    net GATE\n", "    net GATE\n    net RAW\n    RAW -- fuse: Res(22ohm) -- VIN\n"),
        ("    plug.P4 -- GND\n", "    plug.P4 -- RAW\n"),
        ("bench.P -- VIN", "bench.P -- RAW"),
    ]);
    let (feeds, notes) = fed(&d, &plan);
    assert_eq!(feeds, ["VIN"]);
    assert!(matches!(notes[..], [(Severity::Note, text)] if text.contains("RAW") && text.contains("VIN")), "{notes:?}");
}

/// A device that answers `one` only after `arm`. Who asks too early gets no answer, and
/// none to the next question either for a third of a second.
const ASKED_TOO_EARLY: &str = r#"
#include "board.h"
#include "hal.h"

static uint32_t deaf_until;

static bool is(const char *line, const char *word) {
    while (*word && *line == *word)
        line++, word++;
    return !*line && !*word;
}

int main(void) {
    char line[8];
    unsigned n = 0;
    bool armed = false;
    hal_pin_mode(BOARD_DRIVE, HAL_OUT);
    hal_pin_write(BOARD_DRIVE, true);
    hal_pin_mode(BOARD_ONE, HAL_IN_PULLDOWN);
    hal_pin_mode(BOARD_TWO, HAL_IN_PULLDOWN);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_puts(BOARD_SERIAL, "hello\n");
    for (;;) {
        int c = hal_uart_get(BOARD_SERIAL);
        if (c < 0 || (int32_t)(deaf_until - hal_millis()) > 0)
            continue;
        if (c != '\n') {
            if (n < sizeof line - 1)
                line[n++] = (char)c;
            continue;
        }
        line[n] = 0;
        n = 0;
        if (is(line, "arm")) {
            armed = true;
            hal_sleep_ms(500);
            hal_uart_puts(BOARD_SERIAL, "armed\n");
        } else if (is(line, "one") && armed) {
            hal_uart_puts(BOARD_SERIAL, hal_pin_read(BOARD_ONE) ? "one is there\n" : "one is not\n");
        } else if (is(line, "two")) {
            hal_uart_puts(BOARD_SERIAL, hal_pin_read(BOARD_TWO) ? "two is there\n" : "two is not\n");
        } else {
            deaf_until = hal_millis() + 300;
        }
    }
}
"#;

/// The sensor node without its sensor: `hardware` in its place, what stands after the device
/// is `scenarios`, and `firmware` runs on it.
fn chip(hardware: &str, scenarios: &str, firmware: &str) -> (Design, TestPlan, Coverage) {
    let (mut p, _) = device("node");
    let file = p.manifest.device.hardware.clone();
    let mut text = std::fs::read_to_string(p.root.join(&file)).unwrap();
    text.truncate(text.find("scenario ").unwrap());
    let sensor = "    env: Sht40\n    env.VDD -- V3V3\n    env.VSS -- GND\n    mcu.i2c(bus) -- env.i2c\n";
    let uses = "use switch/ts1187a\nuse test/eye\n";
    for (from, to) in [(sensor, hardware), ("        place env bottom\n", ""), ("use sensor/sht40\n", uses)] {
        assert!(text.contains(from), "`{from}`");
        text = text.replace(from, to);
    }
    p.registry.insert(nihilo_lang::Package { path: "test/eye".into(), files: [("package.nhl".into(), EYE.as_bytes().into())].into() });
    p.overlay.insert(file, text + scenarios);
    p.overlay.insert("fw/main.c".into(), firmware.into());
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let f = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{e:?}"));
    let l = rows(&d);
    let plan = watched(|w| test_plan(&p, &d, &l, &f, w)).unwrap_or_else(|e| panic!("{e:?}"));
    let coverage = watched(|w| coverage(&p, &d, &l, &plan, &f, w)).unwrap_or_else(|e| panic!("{e:?}"));
    (d, plan, coverage)
}

/// Lets through more in the light, and nobody says how light it is where boards are tested.
const EYE: &str = r#"
package "1.0.0"
brief "Resistor that light changes"
part Eye {
    class sensor
    pin 1 A passive
    pin 2 B passive
    through A B
    stimulus ohms 1000 100..1000000 "darkness"
    model { resistor r A B ohms ohms }
    footprint "0603" {
        pad 1 rect 0.65mm x 0.8mm at -0.75mm 0mm
        pad 2 rect 0.65mm x 0.8mm at 0.75mm 0mm
    }
    body 1.6mm x 0.8mm x 0.55mm
}
part Shaded {
    class sensor
    pin 1 A passive
    pin 2 B passive
    through A B
    stimulus ohms 100 100..1000000 "darkness" hand "Cover the sensor until it has {}." "遮住传感器，直到 {}。"
    model { resistor r A B ohms ohms }
    footprint "0603" {
        pad 1 rect 0.65mm x 0.8mm at -0.75mm 0mm
        pad 2 rect 0.65mm x 0.8mm at 0.75mm 0mm
    }
    body 1.6mm x 0.8mm x 0.55mm
}
"#;

/// Notes of one kind.
fn notes<'a>(plan: &'a TestPlan, code: &str) -> Vec<&'a Diag> {
    plan.notes.iter().filter(|n| n.code == code).collect()
}

/// One of the chosen steps needs another that was not chosen, and disturbs the next. It
/// goes, what is left is tried again, and a good board passes that.
#[test]
fn a_step_that_a_good_board_fails_in_the_finished_plan() {
    let resistors = "    net DRIVE\n    mcu.out(drive) -- DRIVE -- r1: Res(1k) -- mcu.in(one)\n    DRIVE -- r2: Res(1k) -- mcu.in(two)\n";
    let mut scenarios = String::from(
        "scenario slow for 2s {\n    expect term \"hello\" by 200ms\n    at 300ms send term \"arm\\n\"\n    expect term \"armed\" by 1s\n}\n",
    );
    for word in ["one", "two"] {
        scenarios +=
            &format!("scenario {word} for 2s {{\n    at 300ms send term \"{word}\\n\"\n    expect term \"{word} is there\" by 400ms\n}}\n");
    }
    let (d, plan, coverage) = chip(resistors, &scenarios, ASKED_TOO_EARLY);
    let names: Vec<&str> = plan.steps.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"says `two is there`") && !names.iter().any(|n| n.contains("one")), "{names:?}");
    let why = notes(&plan, "Q005");
    assert!(matches!(why[..], [n] if n.message.contains("`says `one is there``") && n.message.contains("without a pause")), "{why:?}");
    assert!(why[0].help.as_ref().unwrap().contains("waits for its answer"), "{why:?}");
    let missing = |path: &str| {
        let wanted = Fault::Missing { part: d.part_by_path(path).unwrap() };
        coverage.faults.iter().find(|f| f.0 == wanted).unwrap().1.is_some()
    };
    assert!(missing("r2") && !missing("r1"));
}

/// Says which press it was. A contact counts as open once it was so for 20 ms.
const COUNTS: &str = r#"
#include "board.h"
#include "hal.h"

int main(void) {
    static const char *const words[] = {"first\n", "second\n"};
    unsigned count = 0, open = 0;
    hal_pin_mode(BOARD_KEY, HAL_IN_PULLUP);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_puts(BOARD_SERIAL, "hello\n");
    for (;;) {
        if (hal_pin_read(BOARD_KEY)) {
            open++;
        } else {
            if (open >= 20)
                hal_uart_puts(BOARD_SERIAL, count < 2 ? words[count++] : "more\n");
            open = 0;
        }
        hal_sleep_ms(1);
    }
}
"#;

/// Nobody presses a button again before he has let go of it.
#[test]
fn a_button_that_is_pressed_twice() {
    let scenario = "scenario twice for 2s {\n    expect term \"hello\" by 200ms\n    at 500ms press sw for 80ms\n    \
                    expect term \"first\" by 700ms\n    at 1s press sw for 80ms\n    expect term \"second\" by 1.2s\n}\n";
    let (_, plan, _) = chip("    mcu.in(key) -- sw: Button -- GND\n", scenario, COUNTS);
    assert_eq!(notes(&plan, "Q005"), Vec::<&Diag>::new());
    assert!(plan.steps.iter().any(|s| matches!(s.action, TestAction::Operator { ref acts, .. } if !acts.is_empty())), "{:?}", plan.steps);
}

/// Two that lie side by side: whoever presses one has seen that the net is well soldered, and nothing of the other.
/// Without a contact at the net nobody can tell what a finger does, and that is said.
#[test]
fn every_button_gets_a_finger() {
    let scenario = "scenario up for 1s {\n    expect term \"hello\" by 200ms\n}\n";
    let pressed = |more: &str| {
        let hardware = format!("    net PRESS\n    mcu.in(key) -- PRESS -- sw: Button -- GND\n    PRESS -- other: Button -- GND\n{more}");
        let (d, plan, _) = chip(&hardware, scenario, COUNTS);
        let steps = |path: &str| {
            let id = d.part_by_path(path).unwrap();
            plan.steps.iter().filter(|s| matches!(s.action, TestAction::MeasureOhms { held: Some(b), .. } if b == id)).count()
        };
        let told: Vec<String> = notes(&plan, "Q015").iter().flat_map(|n| n.subject.clone()).collect();
        (steps("sw"), steps("other"), told)
    };
    assert_eq!(pressed("    tp: TestPoint\n    tp.P -- PRESS\n"), (1, 1, vec![]));
    assert_eq!(pressed(""), (0, 0, vec!["other".into(), "sw".into()]));
}

/// Runs and pauses in turns, and says so when the button is let go.
const TURNS: &str = r#"
#include "board.h"
#include "hal.h"

int main(void) {
    bool running = false, was_down = false;
    hal_pin_mode(BOARD_KEY, HAL_IN_PULLUP);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_puts(BOARD_SERIAL, "hello\r\nwork ready\r\n");
    for (;;) {
        bool down = !hal_pin_read(BOARD_KEY);
        if (was_down && !down) {
            running = !running;
            hal_uart_puts(BOARD_SERIAL, running ? "work running\r\n" : "work paused\r\n");
        }
        was_down = down;
        hal_sleep_ms(25);
    }
}
"#;

/// The jig hears one line after the other. What it has heard before does not come again.
#[test]
fn a_text_of_several_lines() {
    let scenario = "scenario turns for 3s {\n    expect term \"hello\\r\\nwork ready\" by 300ms\n    at 1s press sw for 80ms\n    \
                    at 2s press sw for 80ms\n    expect term \"work ready\\r\\nwork running\\r\\nwork paused\" by 2.5s\n}\n";
    let (_, plan, _) = chip("    mcu.in(key) -- sw: Button -- GND\n", scenario, TURNS);
    assert_eq!(notes(&plan, "Q005"), Vec::<&Diag>::new());
    let names: Vec<&str> = plan.steps.iter().map(|s| s.name.as_str()).collect();
    let paused = names.iter().position(|n| *n == "says `work paused`").unwrap_or_else(|| panic!("{names:?}"));
    assert!(names[paused - 1].starts_with("Press button SW1"), "{names:?}");
    assert!(!names[paused..].iter().any(|n| n.contains("work running")), "{names:?}");
}

/// Answers every line with itself.
const ECHO: &str = r#"
#include "board.h"
#include "hal.h"

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_puts(BOARD_SERIAL, "hello\n");
    for (;;) {
        int c = hal_uart_get(BOARD_SERIAL);
        if (c >= 0)
            hal_uart_write(BOARD_SERIAL, &(char){(char)c}, 1);
    }
}
"#;

/// Nobody at a jig can make it as dark as a scenario wants it. What comes after that is lost,
/// and the source could have it otherwise.
#[test]
fn scenarios_that_no_jig_can_play() {
    let eye = "    net SENSE\n    V3V3 -- eye: Eye -- SENSE -- rs: Res(1k) -- GND\n";
    let (_, plan, _) = chip(
        eye,
        "scenario works for 1s {\n    expect term \"hello\" by 200ms\n    at 300ms send term \"a\\n\"\n    expect term \"a\" by 400ms\n}\n\
         scenario commands for 2s {\n    at 0s set eye.ohms 200\n    at 1s send term \"go\\n\"\n    expect term \"go\" by 1.1s\n}\n\
         scenario night for 2s {\n    at 1s set eye.ohms 900000\n    expect volts SENSE ..0.1V from 1.5s\n}\n",
        ECHO,
    );
    let told: Vec<(&str, &str)> = notes(&plan, "Q011").iter().map(|n| (n.message.as_str(), n.help.as_deref().unwrap_or(""))).collect();
    let [commands, night] = told[..] else { panic!("{told:?}") };
    assert!(commands.0.contains("`commands`") && commands.0.contains("`set eye.ohms 200`"), "{commands:?}");
    assert!(commands.1.contains("scenario of its own"), "{commands:?}");
    assert!(night.0.contains("`night`") && night.0.contains("further than 1s") && !night.1.contains("scenario of its own"), "{night:?}");
}

/// Where the package says what a hand does, the operator is told so and the scenario goes on.
#[test]
fn what_a_hand_can_do() {
    const TELLS: &str = r#"
#include "board.h"
#include "hal.h"

int main(void) {
    bool was = true;
    hal_pin_mode(BOARD_KEY, HAL_IN);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_puts(BOARD_SERIAL, "hello\n");
    for (;;) {
        bool now = hal_pin_read(BOARD_KEY);
        if (was != now)
            hal_uart_puts(BOARD_SERIAL, now ? "light\n" : "dark\n");
        was = now;
        hal_sleep_ms(5);
    }
}
"#;
    let eye = |part: &str| format!("    V3V3 -- eye: {part} -- mcu.in(key)\n    mcu.in(key) -- rs: Res(1k) -- GND\n");
    let scenario = "scenario night for 2s {\n    expect term \"hello\" by 200ms\n    at 1s set eye.ohms 900000\n    \
                    expect term \"dark\" by 1.1s\n}\n";
    let (_, plan, _) = chip(&eye("Shaded"), scenario, TELLS);
    assert_eq!(notes(&plan, "Q011"), Vec::<&Diag>::new());
    let told = |s: &TestStep| match &s.action {
        TestAction::Operator { prompt, prompt_zh, .. } => Some((prompt.clone(), prompt_zh.clone())),
        _ => None,
    };
    let at = plan.steps.iter().position(|s| told(s).is_some_and(|t| t.0.contains("Cover the sensor until it has 900k")));
    let at = at.unwrap_or_else(|| panic!("{:#?}", plan.steps));
    assert!(told(&plan.steps[at]).unwrap().1.contains("遮住传感器"), "{:?}", plan.steps[at]);
    assert!(plan.steps[at + 1..].iter().any(|s| s.name.contains("dark")), "{:#?}", plan.steps);
}

/// A year on batteries hangs on a current that the supply of the jig does not show.
#[test]
fn what_it_takes_asleep() {
    let scenario = |most: &str| {
        format!("scenario night for 1s {{\n    expect term \"hello\" by 200ms\n    expect current bench ..{most} from 500ms to 900ms\n}}\n")
    };
    let (_, plan, _) = chip("", &scenario("30uA"), ECHO);
    let told = notes(&plan, "Q012");
    let [one] = told[..] else { panic!("{told:?}") };
    assert!(one.message.contains("at most 30uA from `bench` in scenario `night`"), "{one:?}");
    let (_, plan, _) = chip("", &scenario("50mA"), ECHO);
    assert_eq!(notes(&plan, "Q012"), Vec::<&Diag>::new());
}

/// Good boards read anything between nothing and all of it, so the step says nothing.
#[test]
fn a_voltage_that_may_be_anything() {
    let eye = "    net VOUT 3V\n    V3V3 -- eye: Eye -- VOUT -- rs: Res(10k) -- GND\n";
    let (d, plan, _) = chip(eye, "scenario start for 1s {\n    expect term \"hello\" by 200ms\n}\n", ECHO);
    let out = d.net_by_name("VOUT").unwrap();
    assert!(!plan.steps.iter().any(|s| matches!(s.action, TestAction::MeasureVolts { net, .. } if net == out)), "{:?}", plan.steps);
    let why = notes(&plan, "Q005");
    assert!(why.len() == 2 && why.iter().all(|n| n.message.contains("`VOUT") && n.message.contains("`eye.ohms`")), "{why:#?}");
}

/// What two runs have to agree on to the last digit.
fn as_text(name: &str) -> String {
    let (p, d) = device(name);
    let l = rows(&d);
    let f = build_firmware(&p, &d).unwrap();
    let plan = watched(|w| test_plan(&p, &d, &l, &f, w)).unwrap();
    let c = watched(|w| coverage(&p, &d, &l, &plan, &f, w)).unwrap();
    serde_json::to_string_pretty(&(sheet(&d, &l, &plan, &c), c)).unwrap()
}

/// Not a test by itself: writes its result where the other process looks for it.
#[test]
#[ignore = "the one below starts it"]
fn write_down() {
    let (Ok(device), Ok(to)) = (std::env::var("PLAN_OF"), std::env::var("PLAN_TO")) else { return };
    std::fs::write(to, as_text(&device)).unwrap();
}

#[test]
fn the_same_on_one_processor() {
    let name = std::env::var("PLAN_OF").unwrap_or("lamp".into());
    let dir = scratch("one-processor");
    let to = dir.join("plan.json");
    let own = std::env::current_exe().unwrap();
    let run = Command::new("taskset")
        .args(["-c", "0"])
        .arg(own)
        .args(["--ignored", "--exact", "robust::write_down"])
        .envs([("PLAN_OF", name.as_str()), ("PLAN_TO", to.to_str().unwrap())])
        .output();
    let Ok(run) = run else {
        println!("taskset is not installed: nobody compares one processor with several");
        return;
    };
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stdout));
    let theirs = std::fs::read_to_string(&to).unwrap();
    assert!(theirs == as_text(&name), "plan and coverage of {name} depend on the number of processors");
    std::fs::remove_dir_all(dir).unwrap();
}
