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
    assert!(!does.is_empty() && does.iter().all(|k| ["ohms", "farads", "operator"].contains(k)), "{does:?}");
    assert!(c.share() > 0.0 && c.share() < 0.7, "{}", c.share());
}

#[test]
fn a_chip_that_cannot_be_written() {
    let (d, plan, _) = without(&["mcu.PD1"]);
    assert!(codes(&plan).contains(&"Q004"), "{:?} {:?}", plan.notes, d.nets.iter().map(|n| &n.name).collect::<Vec<_>>());
    let does = does(&plan);
    assert!(does.contains(&"power") && does.iter().all(|k| ["ohms", "farads", "power", "volts", "amps"].contains(k)), "{does:?}");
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
