#[path = "plan/common.rs"]
mod common;
use common::*;
use nihilo_ir::*;
use nihilo_lab::{Watch, coverage, test_plan};
use nihilo_native::build_firmware;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

#[test]
fn a_plan() {
    let name = std::env::var("DEVICE").unwrap_or("sentinel".into());
    let (p, d) = device(&name);
    let l = rows(&d);
    let f = build_firmware(&p, &d).unwrap();
    let cancel = AtomicBool::new(false);
    let t = Instant::now();
    let mut progress = |s: &str| eprintln!("{:7.1} {s}", t.elapsed().as_secs_f64());
    let mut w = Watch { progress: &mut progress, cancel: &cancel };
    let plan = test_plan(&p, &d, &l, f.as_ref(), &mut w).unwrap_or_else(|e| panic!("{e:?}"));
    println!("plan after {:?}, {} s for the operator", t.elapsed(), plan.seconds);
    for (i, s) in plan.steps.iter().enumerate() {
        println!("{i:3} {} : {}", s.name, serde_json::to_string(&s.action).unwrap());
    }
    for n in &plan.notes {
        println!("{} {}", n.code, n.message);
    }
    println!("{:?}", plan.probes);
    let c = coverage(&p, &d, &l, &plan, f.as_ref(), &mut w).unwrap_or_else(|e| panic!("{e:?}"));
    println!("coverage after {:?}: {:.3} of {}", t.elapsed(), c.share(), c.faults.len());
    for (i, ((fault, step), why)) in c.faults.iter().zip(&c.reasons).enumerate() {
        let name = match fault {
            Fault::Missing { part } => format!("{} missing", d.parts[*part].path),
            Fault::Reversed { part } => format!("{} reversed", d.parts[*part].path),
            Fault::Open { pin } => format!("{} open", d.pin_path(*pin)),
            Fault::Bridge { a, b } => format!("{} - {}", d.pin_path(*a), d.pin_path(*b)),
        };
        let harmless = if c.harmless.contains(&i) { " (harmless)" } else { "" };
        println!("{name:40} {} {why}{harmless}", step.map_or("-".into(), |s| s.to_string()));
    }
}
