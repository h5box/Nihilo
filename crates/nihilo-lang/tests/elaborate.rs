//! Front end from project directory to design, against a small made-up registry.

use nihilo_ir::*;
use nihilo_lang::{Compiled, Lock, Project, Registry, compile};
use std::path::Path;

fn run_locked(source: &str, lock: Lock) -> Compiled {
    let mut project = Project::detached();
    project.registry = Registry::default();
    project.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/registry"));
    project.overlay.insert("hw/main.nhl".into(), source.into());
    project.lock = lock;
    compile(&project)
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

/// The only error, which must have this code, with its advice.
fn error(source: &str, code: &str) -> String {
    let c = run(source);
    let all: Vec<&Diag> = c.diags.0.iter().filter(|d| d.is_error()).collect();
    assert!(all.len() == 1 && all[0].code == code, "{all:#?}");
    format!("{}; {}", all[0].message, all[0].help.as_deref().unwrap_or(""))
}

fn warnings(c: &Compiled) -> Vec<String> {
    c.diags.0.iter().filter(|d| d.severity == Severity::Warning).map(|d| format!("{} {}", d.code, d.message)).collect()
}

fn paths(d: &Design) -> Vec<&str> {
    d.parts.iter().map(|p| p.path.as_str()).collect()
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
    let d = design(&device(&format!("{MCU} env: Probe\nV3 -- env.VDD\nGND -- env.VSS\nmcu.i2c(bus) -- env.i2c")));
    assert_eq!(paths(&d), ["bus.r_scl", "bus.r_sda", "env", "env.c_vdd", "mcu", "mcu.c_vdd", "tp.gnd", "tp.p3", "tp.v3"]);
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
    let d = design(&device(&format!("{MCU} s: Strip\nV5 -- s.VDD\nGND -- s.VSS\nmcu.out(data) -- r: Res(1k) -- s.DIN")));
    let u = d.part_by_path("s.shift_din").expect("shifter");
    let s = d.part_by_path("s").unwrap();
    let r = d.part_by_path("r").unwrap();
    assert_eq!(d.net_of(u, "A"), d.parts[r].pins[1]);
    assert_eq!(d.net_of(u, "Y"), d.net_of(s, "DIN"));
    assert_ne!(d.net_of(u, "A"), d.net_of(u, "Y"));
    assert_eq!(d.net_of(u, "VCC"), d.net_by_name("V5"));
    // At 3.3 V the strip would not need one.
    let d = design(&device(&format!("{MCU} s: Strip\nV3 -- s.VDD\nGND -- s.VSS\nmcu.out(data) -- s.DIN")));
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
    assert_eq!(codes(&device("e: Endless\ne.gnd -- GND")), ["E041"]);
}

#[test]
fn one_mistake_gives_one_message() {
    // Whatever hangs on a part that could not be built stays silent.
    let broken = "a: Ress(1k)\nV3 -- a -- GND\na.A -- V5\nboard { place a near mcu.VDD }";
    assert!(error(&device(&format!("{MCU}{broken}")), "E030").starts_with("unknown part or module `Ress`; did you mean `Res`?"));
    let e = error(&device("V3 -- r: Res(1k) -- GND\nr.A -- V5\nr.A -- V5"), "E050");
    assert!(e.starts_with("V3 (3.3V) and V5 (5V) are wired together"), "{e}");
}

#[test]
fn supplies_of_the_device_stay_apart() {
    // Two rails are two rails, even with the same voltage..
    assert!(error(&device("net VA 3.3V\nV3 -- r: Res(1k) -- GND\nr.A -- VA"), "E050").contains("VA (3.3V)"));
    // ..but a module's port joins the net it is wired to.
    let d = design(&device("f: Filter\nV5 -- f.in\nGND -- f.gnd\nf.out -- r: Res(1k) -- GND"));
    assert_eq!(d.nets.iter().filter(|n| n.kind == NetKind::Ground).count(), 1);
    assert!(error(&device("net AGND ground\nAGND -- r: Res(1k) -- V3\nGND -- r2: Res(1k) -- V3"), "E022").contains("write `GND -- AGND`"));
}

#[test]
fn types_belong_to_their_packages() {
    let lost = "use chip/tiny\ndevice T {\nnet GND ground\ns: Strip\n}";
    assert!(error(lost, "E030").ends_with("it is in the package chip/probe: add `use chip/probe`"));
    // Inside a package only its own `use` lines count, so a device may give a
    // part of its own a name that some package uses, too.
    let own = "part Strip { class connector; pin 1 P passive; footprint \"p\" { pad 1 rect 1mm x 1mm at 0mm 0mm } }\n";
    assert!(error(&format!("{own}{}", device("s: Strip\ns.P -- GND")), "E041").contains("Strip is defined in this file and in chip/probe"));
    let c = run(&format!("{own}device T {{\nnet GND ground\ns: Strip\ns.P -- GND\n}}"));
    assert_eq!(c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0)).parts.len(), 2);
}

#[test]
fn module_parameters_reach_everywhere() {
    let d = design(&device("f: Lamp(\"glow\", reach: 7mm)\nGND -- f.gnd\nf.chip.VDD -- V3"));
    let (chip, r) = (d.part_by_path("f.chip").unwrap(), d.part_by_path("f.r").unwrap());
    assert_eq!(d.functions[0].label, "glow");
    assert!(d.parts[r].hints.contains(&PlacementHint::Near { part: chip, pin: None, within_mm: 7.0 }));
    let same = "module M {\nparam r resistance 1k\nport a\nport b\na -- r: Res(r) -- b\n}\n";
    assert!(error(&format!("{same}{}", device("m: M\nm.a -- V3\nm.b -- GND")), "E041").starts_with("`r` is a parameter of M"));
}

#[test]
fn places_and_texts_may_name_what_inference_adds() {
    let d = design(&device(&format!(
        "{MCU} board {{ place mcu.c_vdd near mcu.VDD within 1mm; place tp.v3 at 3mm 4mm
         text \"3V3\" near tp.v3; text \"rev A\" at 10mm 2mm rot 90deg; test-points auto }}"
    )));
    let (mcu, tp) = (d.part_by_path("mcu").unwrap(), d.part_by_path("tp.v3").unwrap());
    let c = &d.parts[d.part_by_path("mcu.c_vdd").unwrap()];
    assert!(c.hints.contains(&PlacementHint::Near { part: mcu, pin: Some(0), within_mm: 1.0 }), "{:?}", c.hints);
    assert!(d.parts[tp].hints.contains(&PlacementHint::At { x_mm: 3.0, y_mm: 4.0, rot_deg: 0.0 }));
    let texts: Vec<(&str, &TextPlace)> = d.board.texts.iter().map(|t| (t.text.as_str(), &t.place)).collect();
    assert_eq!(
        texts,
        [("3V3", &TextPlace::Near { part: tp, pin: None }), ("rev A", &TextPlace::At { x_mm: 10.0, y_mm: 2.0, rot_deg: 90.0 })]
    );
    let e = error(&device(&format!("{MCU} board {{ place mcu.c_vd bottom }}")), "E040");
    assert!(e.contains("did you mean `mcu.c_vdd`?"), "{e}");
    let twice = "board { place r at 1mm 2mm; place r edge left }";
    assert!(error(&device(&format!("V3 -- r: Res(1k) -- GND\n{twice}")), "E041").starts_with("r already has its place"));
}

#[test]
fn an_unplaced_capacitor_is_offered() {
    let c = run(&device(&format!("{MCU} V3 -- bulk: Cap(100nF) -- GND")));
    let note = c.diags.0.iter().find(|d| d.code == "I001").unwrap();
    assert!(note.help.as_deref().unwrap().ends_with("to use bulk for this, write `place bulk near mcu.VDD` in `board`"));
    // Placed without a distance it gets the one the pin demands.
    let d = design(&device(&format!("{MCU} V3 -- c: Cap(100nF) {{ near mcu.VDD }} -- GND")));
    let c = &d.parts[d.part_by_path("c").unwrap()];
    assert!(matches!(c.hints[..], [PlacementHint::Near { within_mm: 2.0, .. }]), "{:?}", c.hints);
    assert!(d.part_by_path("mcu.c_vdd").is_none());
}

#[test]
fn moved_and_shared_pins_are_mentioned() {
    let source = |wires: &str| device(&format!("{MCU} {wires}"));
    let first = run(&source("mcu.out(led) -- r: Res(1k) -- GND"));
    // P0 is taken by hand now, so the lamp has to go elsewhere.
    let second = run_locked(&source("mcu.out(led) -- r: Res(1k) -- GND\nmcu.P0 -- r2: Res(1k) -- GND"), first.lock.clone());
    assert_eq!(warnings(&second), ["E062 out(led) moves from P0 to P1"]);
    // Two sounds get two timers while there are two.
    let two = "mcu.pwm(a) -- r1: Res(1k) -- GND\nmcu.pwm(b) -- r2: Res(1k) -- GND\n";
    assert_eq!(warnings(&run(&source(two))), [""; 0]);
    let three = run(&source(&format!("{two}mcu.pwm(c) -- r3: Res(1k) -- GND")));
    assert_eq!(warnings(&three), [""; 0]);
    let shared: Vec<&Diag> = three.diags.0.iter().filter(|d| d.code == "E063").collect();
    assert_eq!(shared.len(), 1, "{:?}", three.diags.0);
    assert!(shared[0].message.contains("share TIM1, so they have the same frequency"));
    let e = error(&source(&format!("{two}mcu.i2c(bus).sda -- V3\nmcu.out(x) -- r4: Res(1k) -- GND")), "E060");
    assert!(e.starts_with("Tiny is too small: 5 pins needed, 4 are free"), "{e}");
}

#[test]
fn a_bus_is_pulled_to_a_level_everyone_bears() {
    let members = "e: Probe\ne.VDD -- V3\ne.VSS -- GND\nm: Memory\nm.VDD -- V5\nm.VSS -- GND\nmcu.i2c(bus) -- e.i2c\nmcu.i2c(bus) -- m.i2c";
    let e = error(&device(&format!("{MCU} {members}")), "C009");
    assert!(e.contains("m.SDA needs 3.5V for a high level") && e.contains("survives 3.6V"), "{e}");
}

#[test]
fn a_divider_counts_as_a_weaker_driver() {
    let source = |top: &str, bottom: &str| {
        device(&format!(
            "mcu: Tiny\nV5 -- mcu.VDD\nGND -- mcu.VSS\nother: Tiny\nV3 -- other.VDD\nGND -- other.VSS
             mcu.out(tell) -- a: Res({top}) -- HALF -- b: Res({bottom}) -- GND\nnet HALF\nother.in(hear) -- HALF"
        ))
    };
    // 5 V * 4.7 / 6.9 = 3.41 V suits an input that reads 2.31 V and bears 3.6 V.
    assert!(design(&source("2.2k", "4.7k")).parts.iter().all(|p| p.inferred.as_deref() != Some("I004")));
    // 5 V * 4.7 / 5.7 = 4.12 V does not.
    let d = design(&source("1k", "4.7k"));
    assert!(d.part_by_path("other.shift_p0").is_some(), "{:?}", paths(&d));
}

#[test]
fn scenarios_stay_within_their_limits() {
    let source = |line: &str| {
        let wires = format!(
            "{MCU} e: Probe\ne.VDD -- V3\ne.VSS -- GND\nmcu.i2c(bus) -- e.i2c\nmcu.out(led) -- r: Res(1k) -- GND\nharness {{ term: Terminal; plug: Socket }}"
        );
        format!("{}scenario s for 2s {{\n{line}\n}}\n", device(&wires))
    };
    assert!(design(&source("at 1s set e.temperature 80C")).scenarios[0].steps.len() == 1);
    for (line, code) in [
        ("at 3s set e.temperature 80C", "E070"),
        ("expect volts V3 3V..4V from 2s to 1s", "E070"),
        ("at 1s set e.temperature 200C", "E021"),
        ("at 1s set e.warmth 20C", "E040"),
        ("at 1s node 1 set e.temperature 20C", "E070"),
        ("expect frequency V3 1Hz..", "E070"),
        // A socket has the wires of a terminal, but nobody sits behind them.
        ("at 1s send plug \"x\"", "E021"),
        ("expect plug \"x\"", "E021"),
        ("nodes 2 chain plug", "E021"),
    ] {
        error(&source(line), code);
    }
}

#[test]
fn numbers_of_pulses_and_pixels() {
    let source = |line: &str| {
        let wires = format!("{MCU} oled: Panel\nV3 -- oled.VDD\nGND -- oled.VSS\nmcu.out(led) -- r: Res(1k) -- GND");
        format!("{}scenario s for 2s {{\n{line}\n}}\n", device(&wires))
    };
    let many = f64::INFINITY;
    for (line, low, high, when) in [
        ("pulses led 3", 3.0, 3.0, (Some(0.0), Some(2.0))),
        ("pulses led 3..5 from 1s", 3.0, 5.0, (Some(1.0), Some(2.0))),
        ("lit oled 200..", 200.0, many, (None, None)),
        ("lit oled 0 by 1s", 0.0, 0.0, (None, Some(1.0))),
        ("lit oled 0 from 0s to 900ms", 0.0, 0.0, (Some(0.0), Some(0.9))),
        ("lit oled 1..9 from 1s", 1.0, 9.0, (Some(1.0), Some(2.0))),
        ("lit oled 1..9 to 1s", 1.0, 9.0, (Some(0.0), Some(1.0))),
    ] {
        let d = design(&source(&format!("expect {line}")));
        let (range, times) = match d.scenarios[0].expects[0].check {
            Expectation::Pulses { range, from, to, .. } | Expectation::LitThroughout { range, from, to, .. } => {
                (range, (Some(from), Some(to)))
            }
            Expectation::Lit { range, by, .. } => (range, (None, by)),
            ref other => panic!("{line}: {other:?}"),
        };
        assert_eq!((range, times), (Range::new(low, high), when), "{line}");
    }
    for (line, code) in [
        ("lit oled 5 from 1s to 1s", "E070"),
        ("lit oled 5 from 1s by 2s", "E021"),
        ("lit oled 5V", "E021"),
        ("lit oled", "E021"),
        ("lit mcu 5", "E021"),
    ] {
        error(&source(&format!("expect {line}")), code);
    }
}

#[test]
fn suggestions_point_at_the_fix() {
    let c = run("use chip/tinny\ndevice T { net GND ground }");
    assert_eq!(c.diags.0[0].help.as_deref(), Some("did you mean `chip/tiny`?"));
    let c = run(&device("mcu: Tiny\nV3 -- mcu.VDDD"));
    assert_eq!(c.diags.0[0].help.as_deref(), Some("did you mean `VDD`?"));
}
