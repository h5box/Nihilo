//! Front end from project directory to design, against a small made-up registry.

use nihilo_ir::*;
use nihilo_lang::{Compiled, DeviceSection, Lock, Manifest, Project, Registry, compile};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

fn run_locked(source: &str, lock: Lock) -> Compiled {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir().join(format!(
        "nihilo-lang-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("main.nhl"), source).unwrap();
    let mut registry = Registry::default();
    registry.add_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/registry"));
    let project = Project {
        root: root.clone(),
        manifest: Manifest {
            device: DeviceSection {
                name: "t".into(),
                version: "0.1.0".into(),
                hardware: "main.nhl".into(),
                firmware: vec![],
                defines: Default::default(),
            },
        },
        lock,
        registry,
    };
    let c = compile(&project);
    std::fs::remove_dir_all(&root).unwrap();
    c
}

fn run(source: &str) -> Compiled {
    run_locked(source, Lock::default())
}

fn design(source: &str) -> Design {
    let c = run(source);
    c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0))
}

fn codes(source: &str) -> Vec<String> {
    let c = run(source);
    assert!(c.design.is_none(), "expected errors");
    c.diags.0.iter().filter(|d| d.is_error()).map(|d| d.code.clone()).collect()
}

const HEAD: &str = "use chip/tiny\nuse chip/probe\nuse world/bench\n";

fn device(body: &str) -> String {
    format!("{HEAD}device T {{\nnet V3 3.3V\nnet V5 5V\nnet GND ground\n{body}\n}}\n")
}

const MCU: &str = "mcu: Tiny\nV3 -- mcu.VDD\nGND -- mcu.VSS\n";

#[test]
fn chain_wires_through_a_resistor() {
    let d = design(&device(&format!("{MCU} mcu.out(led) -- r: Res(1k) -- GND")));
    let r = d.part_by_path("r").unwrap();
    let led = d.net_by_name("LED").unwrap();
    assert_eq!(d.parts[r].pins, [Some(led), Some(d.ground)]);
    assert_eq!(d.parts[r].source.mpn, "R-1K");
    assert_eq!(d.nets[d.ground].kind, NetKind::Ground);
}

#[test]
fn every_datasheet_need_is_met_once() {
    let d = design(&device(&format!(
        "{MCU} env: Probe\nV3 -- env.VDD\nGND -- env.VSS\nmcu.i2c(bus) -- env.i2c"
    )));
    let paths: Vec<&str> = d.parts.iter().map(|p| p.path.as_str()).collect();
    assert_eq!(
        paths,
        ["bus.r_scl", "bus.r_sda", "env", "env.c_vdd", "mcu", "mcu.c_vdd", "tp.gnd", "tp.p3", "tp.v3"]
    );
    // Capacitors on a 3.3 V rail get at least 6.6 V parts.
    assert_eq!(d.parts[d.part_by_path("env.c_vdd").unwrap()].source.mpn, "C-100N-16");
    // Two pins of 5 pF and four pads of 2 pF at 400 kHz allow up to 19.7 k;
    // 70 % of that is 13.8 k.
    let pull = &d.parts[d.part_by_path("bus.r_sda").unwrap()];
    assert_eq!(pull.value.unwrap().value, 10_000.0);
    assert_eq!(pull.inferred.as_deref(), Some("I002"));
    assert_eq!(d.buses.len(), 1);
    assert_eq!(d.buses[0].members.len(), 1);
    // The IR survives a round trip through JSON.
    let text = serde_json::to_string(&d).unwrap();
    assert_eq!(serde_json::from_str::<Design>(&text).unwrap(), d);
}

#[test]
fn explicit_parts_suppress_inference() {
    let d = design(&device(&format!(
        "{MCU} V3 -- c: Cap(100nF) {{ near mcu.VDD within 2mm }} -- GND
         env: Probe\nV3 -- env.VDD -- ce: Cap(100nF) {{ near env.VDD }} -- GND -- env.VSS
         mcu.i2c(bus) -- env.i2c
         V3 -- r1: Res(2.2k) -- mcu.i2c(bus).sda\nV3 -- r2: Res(2.2k) -- mcu.i2c(bus).scl
         board {{ test-points none }}"
    )));
    assert!(d.parts.iter().all(|p| p.inferred.is_none()), "{:?}", d.notes);
}

#[test]
fn level_shifter_appears_between_domains() {
    let d = design(&device(&format!(
        "{MCU} s: Strip\nV5 -- s.VDD\nGND -- s.VSS\nmcu.out(data) -- r: Res(1k) -- s.DIN"
    )));
    let u = d.part_by_path("s.shift_din").expect("shifter");
    let s = d.part_by_path("s").unwrap();
    let r = d.part_by_path("r").unwrap();
    assert_eq!(d.net_of(u, "A"), d.parts[r].pins[1]);
    assert_eq!(d.net_of(u, "Y"), d.net_of(s, "DIN"));
    assert_ne!(d.net_of(u, "A"), d.net_of(u, "Y"));
    assert_eq!(d.net_of(u, "VCC"), d.net_by_name("V5"));
    // At 3.3 V the strip would not need one.
    let d = design(&device(&format!(
        "{MCU} s: Strip\nV3 -- s.VDD\nGND -- s.VSS\nmcu.out(data) -- s.DIN"
    )));
    assert!(d.part_by_path("s.shift_din").is_none());
}

#[test]
fn modules_nest_and_take_parameters() {
    let d = design(&device("f: Filter(10uF)\nV5 -- f.in\nGND -- f.gnd\nnet OUT\nOUT -- f.out"));
    let c = d.part_by_path("f.c1").unwrap();
    assert_eq!(d.parts[c].value.unwrap().value, 10e-6);
    assert_eq!(d.net_of(c, "A"), d.net_by_name("OUT"));
    let r = d.part_by_path("f.r1").unwrap();
    assert_eq!(d.parts[c].hints, [PlacementHint::Near { part: r, pin: None, within_mm: 2.0 }]);
}

#[test]
fn pins_follow_the_lock_file() {
    let src = device(&format!("{MCU} mcu.out(led) -- r: Res(1k) -- GND"));
    let first = run(&src);
    assert_eq!(first.lock.pins["mcu.led"], ["P0"]);
    let mut lock = first.lock.clone();
    lock.pins.insert("mcu.led".into(), vec!["P2".into()]);
    let second = run_locked(&src, lock.clone());
    assert_eq!(second.lock.pins["mcu.led"], ["P2"]);
    assert_eq!(second.lock, lock);
}

#[test]
fn scenario_and_search_resolve_against_the_netlist() {
    let c = run(&format!(
        "{}scenario warm for 2s {{\n ambient 60C\n at 1s set env.temperature 80C over 500ms\n nodes 3 chain term\n
          at 1500ms node 2 send term \"hi\\n\"\n expect node 1 term \"T=80\" by 2s\n expect volts V3 3.2V..3.4V from 10ms\n
          expect frequency led 1Hz..2Hz\n}}\n",
        device(&format!(
            "{MCU} env: Probe\nV3 -- env.VDD\nGND -- env.VSS\nmcu.i2c(bus) -- env.i2c
             mcu.out(led) -- r: Res(1k) -- GND
             harness {{ b: Bench\nV5 -- b.P\nGND -- b.N\nterm: Terminal }}
             evolve {{ vary r in 1k..5k; minimize supply-current; require current r 0.5mA..3mA }}
             limits {{ quantity 100; cost 4USD; ambient -20C..60C }}"
        ))
    ));
    let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
    let s = &d.scenarios[0];
    assert_eq!((s.nodes, s.steps.len(), s.expects.len()), (3, 2, 3));
    assert_eq!(s.steps[1].node, Some(2));
    assert_eq!(s.expects[0].text, "expect node 1 term \"T=80\" by 2s");
    assert_eq!(d.search.vars[0].choices.iter().map(|c| c.value.value).collect::<Vec<_>>(), [1e3, 2.2e3, 4.7e3]);
    assert_eq!(d.limits.quantity, 100);
    // Harness parts are simulated, never built.
    assert!(d.real_parts().all(|(_, p)| p.path != "b" && p.path != "term"));
}

#[test]
fn mistakes_are_named() {
    assert_eq!(codes(&device("V3 -- V5")), ["E050"]);
    assert_eq!(codes(&device("V3 -- GND")), ["E050"]);
    assert_eq!(codes(&device("a: Ress(1k)")), ["E030"]);
    assert_eq!(codes(&device("a: Res(3k)\nV3 -- a -- GND")), ["E032"]);
    assert_eq!(codes(&device("V3 -- nothere")), ["E040"]);
    assert_eq!(codes(&device("a: Res(1k)\na: Res(1k)")), ["E041"]);
    assert_eq!(codes(&device(&format!("{MCU} mcu.i2c(bus) -- V3"))), ["E042"]);
    assert_eq!(codes(&device("mcu: Tiny\nV3 -- mcu -- GND")), ["E043"]);
    assert_eq!(codes(&device("b: Bench\nV5 -- b.P\nGND -- b.N")), ["E044"]);
    assert_eq!(codes(&device(&format!("{MCU} mcu.i2c(bus).sda -- V3\nmcu.uart(u).tx -- V3\nmcu.out(x) -- V3"))), ["E060"]);
    assert_eq!(codes("use chip/tinny\ndevice T { net GND ground }"), ["E010"]);
    assert_eq!(codes("device T { net A 3V }"), ["E022"]);
}

#[test]
fn suggestions_point_at_the_fix() {
    let c = run("use chip/tinny\ndevice T { net GND ground }");
    assert_eq!(c.diags.0[0].help.as_deref(), Some("did you mean `chip/tiny`?"));
    let c = run(&device("mcu: Tiny\nV3 -- mcu.VDDD"));
    assert_eq!(c.diags.0[0].help.as_deref(), Some("did you mean `VDD`?"));
}
