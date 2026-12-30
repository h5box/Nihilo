//! The `safety` block of a device, and `fails` and `tells` of a part.

use nihilo_ir::*;
use nihilo_lang::{Compiled, Package, Project, Registry, compile};
use std::path::Path;

const HEATER: &str = r#"
package "1.0.0"
part Mat {
    class harness
    pin 1 A passive
    pin 2 B passive
    stimulus stuck 0 0..1 "the contacts of the thermal fuse weld"
    model { resistor heat A B ohms 10ohm }
    behavior "mat.c" { symbol mat }
    LINES
}
"#;

fn run(lines: &str, model: &str, source: &str) -> Compiled {
    let mut project = Project::detached();
    project.registry = Registry::default();
    project.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/registry"));
    let files = [("package.nhl", HEATER.replace("LINES", lines)), ("mat.c", model.to_string())];
    let files = files.map(|(name, text)| (name.to_string(), text.into_bytes().into())).into();
    project.registry.insert(Package { path: "rig/mat".into(), files });
    project.overlay.insert("hw/main.nhl".into(), source.into());
    compile(&project)
}

const WARM: &str = "void f(nh_part *p) { nh_tell(p, NH_TEMPERATURE, 40); } const nh_model mat = {.name = \"mat\"};";

fn device(safety: &str) -> String {
    format!(
        "use chip/tiny\nuse world/bench\nuse rig/mat\n
device Heater {{
    net VBUS 5V
    net GND ground
    mcu: Tiny
    mcu.VDD -- VBUS
    mcu.VSS -- GND
    mcu.in(estop) -- rstop: Res(10k) -- GND
    {safety}
    harness {{
        supply: Bench
        supply.P -- VBUS
        supply.N -- GND
        pad: Mat
        pad.A -- VBUS
        pad.B -- GND
        term: Terminal
        term.uart -- mcu.uart(log)
    }}
}}
scenario warms for 2s {{ set supply.volts 5V }}
scenario shorted for 1s {{ set supply.volts 0V }}
"
    )
}

fn compiled(safety: &str) -> Compiled {
    run("tells temperature", WARM, &device(safety))
}

fn said(safety: &str) -> Safety {
    let c = compiled(safety);
    c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0)).safety.unwrap()
}

/// The only error: its code, what it says and what it advises.
fn error(c: &Compiled, code: &str) -> String {
    let all: Vec<&Diag> = c.diags.0.iter().filter(|d| d.is_error()).collect();
    assert!(all.len() == 1 && all[0].code == code, "{all:#?}");
    assert!(all[0].span.is_some(), "it has a place");
    format!("{}; {}", all[0].message, all[0].help.as_deref().unwrap_or(""))
}

#[test]
fn a_whole_block() {
    let text = r#"safety {
        volts VBUS -1V..16V
        volts VBUS 4.8V.. mean of 20ms within 50ms
        current pad ..2A
        temperature any ..150C
        temperature pad ..55C
        when set supply.volts 0V { volts VBUS ..1V within 100ms; current pad ..50mA }
        told by term
        accidents shorted
        exclude rstop half, mcu.VDD to mcu.VSS, pad stuck at 1, rstop "nobody touches it"
        second-fault after start
    }"#;
    let s = said(text);
    let texts: Vec<&str> = s.always.iter().map(|p| p.text.as_str()).collect();
    let lines = [
        "volts VBUS -1V..16V",
        "volts VBUS 4.8V.. mean of 20ms within 50ms",
        "current pad ..2A",
        "temperature any ..150C",
        "temperature pad ..55C",
    ];
    assert_eq!(texts, lines);
    assert_eq!((s.always[1].within, s.always[1].range.min, s.always[3].what), (0.05, 4.8, Promised::AnyTemperature));
    assert_eq!((s.always[0].mean_of, s.always[1].mean_of), (None, Some(0.02)));
    let [demand] = &s.demands[..] else { panic!("one demand") };
    assert_eq!(demand.text, "set supply.volts 0V");
    assert!(matches!(&demand.act, Action::Set { stimulus, value: 0.0, .. } if stimulus == "volts"));
    assert_eq!(demand.promises.iter().map(|p| (p.within, p.range.max)).collect::<Vec<_>>(), [(0.1, 1.0), (0.0, 0.05)]);
    assert_eq!((s.told_by.len(), &s.accidents[..], s.second_fault_after_start), (1, &[1][..], true));
    let faults: Vec<&str> = s.exclude.iter().map(|x| x.fault.as_str()).collect();
    assert_eq!(faults, ["rstop half", "mcu.VDD to mcu.VSS", "pad stuck at 1", "rstop"]);
    assert!(s.exclude.iter().all(|x| x.reason == "nobody touches it"));
}

#[test]
fn what_makes_no_sense() {
    let cases = [
        ("safety { }", "H001", "what has to hold when a part breaks"),
        ("safety { told by term }", "H001", "temperature any ..150C"),
        ("safety { when set supply.volts 0V { } }", "H001", "after this act"),
        ("safety { temperature rstop ..55C }", "H007", "nobody knows the temperature of `rstop`; give its package"),
        ("safety { volts VBUS 4V.. }", "E021", "within 50ms"),
        ("safety { volts VBUS ..4V mean 20ms }", "E022", "`mean of 20ms`"),
        ("safety { volts VBUS ..4V mean of 2s }", "E021", "a time from 1 ms to 1 s"),
        ("safety { current rstop ..1A mean of 20ms }", "E021", ""),
        ("safety { volts VBUZ ..4V }", "E040", "did you mean `VBUS`?"),
        ("safety { volts VBUS ..4V from 1s }", "E021", ""),
        ("safety { volts VBUS ..6V; told by rstop }", "E021", "`rstop` tells nobody anything"),
        ("safety { volts VBUS ..6V; accidents shorts }", "E040", "did you mean `shorted`?"),
        ("safety { volts VBUS ..6V; exclude rstop half }", "E022", "needs its reason"),
        ("safety { volts VBUS ..6V; exclude \"because\" }", "E021", "--list"),
        ("safety { volts VBUS ..6V; when wait 3s { volts VBUS ..6V } }", "E021", "`press`"),
        ("safety { volts VBUS ..6V }\nsafety { volts VBUS ..7V }", "E041", ""),
        ("safety { volts VBUS ..6V; second-fault before start }", "E021", ""),
        ("safety { volts VBUS ..6V; lights rstop }", "E020", ""),
    ];
    for (text, code, words) in cases {
        let all = error(&compiled(text), code);
        assert!(all.contains(words), "{text}: {all}");
    }
}

#[test]
fn how_a_part_breaks() {
    let lines = "tells temperature\nfails heat open 59%, half 18%, double 18%, short 5% \"a handbook\"\nfails stuck at 1 \"they weld\"";
    let d = run(lines, WARM, &device("")).design.unwrap();
    let def = d.def(d.part_by_path("pad").unwrap());
    assert!(def.tells_temperature);
    let modes: Vec<_> = def.fails.iter().map(|f| (f.of.as_str(), f.mode, f.share)).collect();
    use FailureMode::*;
    let all = [
        ("heat", Open, Some(0.59)),
        ("heat", Half, Some(0.18)),
        ("heat", Double, Some(0.18)),
        ("heat", Short, Some(0.05)),
        ("stuck", StuckAt(1.0), None),
    ];
    assert_eq!(modes, all);
    assert_eq!((def.fails[3].source.as_str(), def.fails[4].source.as_str()), ("a handbook", "they weld"));
    let cases = [
        ("fails heat burns \"x\"", "E021", "one of open, short, half, double"),
        ("fails heat open 80%, short 30% \"x\"", "E021", "more than 100%"),
        ("fails heat open", "E021", "document"),
        ("fails heet open \"x\"", "E040", "did you mean `heat`?"),
        ("fails stuck at 2 \"x\"", "E021", "the stimulus may have"),
        ("fails heat open \"x\"\nfails heat open \"y\"", "E041", "given twice"),
    ];
    for (lines, code, words) in cases {
        let all = error(&run(lines, WARM, &device("")), code);
        assert!(all.contains(words), "{lines}: {all}");
    }
    let silent = run("tells temperature", "const nh_model mat = {.name = \"mat\"};", &device(""));
    assert!(error(&silent, "E022").contains("nh_tell(p, NH_TEMPERATURE, celsius)"));
}

/// Without the word in the package `safety` would refuse a limit, and nobody would know why.
#[test]
fn a_model_that_nobody_hears() {
    let unheard = |c: &Compiled| c.diags.0.iter().filter(|x| x.code == "E022" && x.subject == ["Mat"]).count();
    assert_eq!((unheard(&run("", WARM, &device(""))), unheard(&compiled(""))), (1, 0));
    let quiet = "const nh_model mat = {.name = \"mat\"};";
    assert_eq!(unheard(&run("", quiet, &device(""))), 0);
}

/// A scenario asks for a temperature with the words of `safety`.
#[test]
fn a_scenario_asks_as_well() {
    let asks = |line: &str| run("tells temperature", WARM, &format!("{}scenario asks for 1s {{ expect {line} }}\n", device("")));
    let expects = |line: &str| {
        let c = asks(line);
        let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
        let pad = d.part_by_path("pad").unwrap();
        let asks = d.scenarios.iter().find(|s| s.name == "asks").unwrap();
        (pad, asks.expects.iter().map(|e| (e.text.clone(), e.check.clone())).collect::<Vec<_>>())
    };
    let warm = |part, from, to| Expectation::Temperature { part, range: Range::new(f64::NEG_INFINITY, 50.0), from, to };
    let (pad, one) = expects("temperature pad ..50C from 100ms to 1s");
    assert_eq!(one, [("expect temperature pad ..50C from 100ms to 1s".to_string(), warm(pad, 0.1, 1.0))]);
    let (pad, any) = expects("temperature any ..50C");
    assert_eq!(any, [("expect temperature any ..50C (pad)".to_string(), warm(pad, 0.0, 1.0))]);

    let all = error(&asks("temperature rstop ..55C"), "H007");
    assert!(all.contains("nobody knows the temperature of `rstop`; give its package"), "{all}");
    error(&asks("temperature pad ..55C from 1s to 1s"), "E070");
    error(&asks("temperature pad ..55V"), "E021");
    let nobody = run("", WARM, &format!("{}scenario asks for 1s {{ expect temperature any ..50C }}\n", device("")));
    assert!(nobody.diags.0.iter().any(|d| d.code == "H007" && d.message.contains("any part")), "{:#?}", nobody.diags.0);
}
