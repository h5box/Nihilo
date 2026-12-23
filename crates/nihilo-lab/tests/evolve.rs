//! The search as a whole: against spaces that were simulated completely, against
//! pen and paper, and on odd questions.

use nihilo_ir::*;
use nihilo_lab::{EvolveOptions, Watch, evolve};
use nihilo_lang::{Project, compile};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

fn project(name: &str, hardware: &str) -> Project {
    let mut p = Project::detached();
    p.root = concat!(env!("CARGO_TARGET_TMPDIR"), "/evolve").into();
    p.manifest.device.name = name.into();
    p.overlay.insert("hw/main.nhl".into(), hardware.into());
    p
}

fn design(p: &Project) -> Design {
    let c = compile(p);
    match c.design {
        Some(d) if !c.diags.has_errors() => d,
        _ => panic!("{}", c.diags.render(&c.sources)),
    }
}

fn search(p: &Project, seed: u64, budget: usize) -> Result<EvolveReport, Diags> {
    let cancel = AtomicBool::new(false);
    let mut say = |text: &str| println!("  {text}");
    evolve(p, &design(p), &EvolveOptions { seed, budget }, &mut Watch { progress: &mut say, cancel: &cancel })
}

fn show(r: &EvolveReport) {
    println!("{:?} evaluated {} in {:.2} s", r.goals, r.evaluated, r.host_seconds);
    for c in [&r.baseline].into_iter().chain(&r.front) {
        let choices: Vec<String> = c.choices.iter().map(|(p, v)| format!("{p} {v}")).collect();
        println!("  {} {:?} {}", choices.join(", "), c.scores, c.feasible);
    }
}

#[test]
fn first() {
    for (name, text) in DEVICES {
        println!("{name}");
        match search(&project(name, text), 1, 1000) {
            Ok(r) => show(&r),
            Err(d) => println!("{}", d.render(&BTreeMap::new())),
        }
    }
}

const DEVICES: &[(&str, &str)] = &[
    ("led", include_str!("evolve/led.nhl")),
    ("divider", include_str!("evolve/divider.nhl")),
    ("filter", include_str!("evolve/filter.nhl")),
    ("pullup", include_str!("evolve/pullup.nhl")),
];
