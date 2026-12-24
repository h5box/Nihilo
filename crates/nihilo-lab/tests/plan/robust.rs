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
    let plan = watched(|w| test_plan(&p, &d, &l, f.as_ref(), w)).unwrap();
    let coverage = watched(|w| coverage(&p, &d, &l, &plan, f.as_ref(), w)).unwrap();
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
    assert!(does.contains(&"ohms") && does.iter().all(|k| ["ohms", "farads", "operator"].contains(k)), "{does:?}");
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
    let plan = watched(|w| test_plan(&p, &d, &l, None, w)).unwrap_or_else(|e| panic!("{e:?}"));
    let coverage = watched(|w| coverage(&p, &d, &l, &plan, None, w)).unwrap();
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

/// One of the chosen steps needs another that was not chosen, and disturbs the next. It
/// goes, what is left is tried again, and a good board passes that.
#[test]
fn a_step_that_a_good_board_fails_in_the_finished_plan() {
    let (mut p, _) = device("node");
    let file = p.manifest.device.hardware.clone();
    let mut text = std::fs::read_to_string(p.root.join(&file)).unwrap();
    text.truncate(text.find("scenario ").unwrap());
    let sensor = "    env: Sht40\n    env.VDD -- V3V3\n    env.VSS -- GND\n    mcu.i2c(bus) -- env.i2c\n";
    let resistors = "    net DRIVE\n    mcu.out(drive) -- DRIVE -- r1: Res(1k) -- mcu.in(one)\n    DRIVE -- r2: Res(1k) -- mcu.in(two)\n";
    for (from, to) in [(sensor, resistors), ("        place env bottom\n", ""), ("use sensor/sht40\n", "")] {
        assert!(text.contains(from), "`{from}`");
        text = text.replace(from, to);
    }
    text += "scenario slow for 2s {\n    at 0s set bench.volts 3.3V\n    expect term \"hello\" by 200ms\n    at 300ms send term \"arm\\n\"\n    expect term \"armed\" by 1s\n}\n";
    for word in ["one", "two"] {
        text += &format!(
            "scenario {word} for 2s {{\n    at 0s set bench.volts 3.3V\n    at 300ms send term \"{word}\\n\"\n    expect term \"{word} is there\" by 400ms\n}}\n"
        );
    }
    p.overlay.insert(file, text);
    p.overlay.insert("fw/main.c".into(), ASKED_TOO_EARLY.into());
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let f = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{e:?}"));
    let l = rows(&d);
    let plan = watched(|w| test_plan(&p, &d, &l, f.as_ref(), w)).unwrap_or_else(|e| panic!("{e:?}"));
    let names: Vec<&str> = plan.steps.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"says `two is there`") && !names.iter().any(|n| n.contains("one")), "{names:?}");
    assert!(plan.notes.iter().any(|n| n.code == "Q005" && n.message.contains("`says `one is there``")), "{:?}", plan.notes);
    let coverage = watched(|w| coverage(&p, &d, &l, &plan, f.as_ref(), w)).unwrap_or_else(|e| panic!("{e:?}"));
    let missing = |path: &str| {
        let wanted = Fault::Missing { part: d.part_by_path(path).unwrap() };
        coverage.faults.iter().find(|f| f.0 == wanted).unwrap().1.is_some()
    };
    for (f, r) in coverage.faults.iter().zip(&coverage.reasons) {
        println!("{f:?} {r}");
    }
    assert!(missing("r2") && !missing("r1"));
}

/// What two runs have to agree on to the last digit.
fn as_text(name: &str) -> String {
    let (p, d) = device(name);
    let l = rows(&d);
    let f = build_firmware(&p, &d).unwrap();
    let plan = watched(|w| test_plan(&p, &d, &l, f.as_ref(), w)).unwrap();
    let c = watched(|w| coverage(&p, &d, &l, &plan, f.as_ref(), w)).unwrap();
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
