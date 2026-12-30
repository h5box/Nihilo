//! The amplifiers of an STM32G4 with their outputs at pins, in one circuit with what the board has there. What comes out
//! is compared with what two resistors make of an ideal one, by hand; `amplifiers/*.nhl` has the numbers.

mod cpu;

use cpu::directory;
use nihilo_ir::Fidelity;
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, run_scenario};

const HERE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/amplifiers");

/// What did not hold, and the log.
fn run(name: &str, place: &str, change: impl Fn(String) -> String) -> (Vec<String>, String) {
    let dir = directory(&format!("amplifiers-{place}"));
    let source = change(std::fs::read_to_string(format!("{HERE}/{name}.nhl")).unwrap());
    let program = std::fs::read_to_string(format!("{HERE}/main.c")).unwrap();
    std::fs::write(dir.join("main.nhl"), source).unwrap();
    std::fs::write(dir.join("main.c"), if name == "big" { format!("#define IS_BIG\n{program}") } else { program }).unwrap();
    std::fs::write(dir.join("nihilo.toml"), "[device]\nname = \"amplifiers\"\nhardware = \"main.nhl\"\nfirmware = [\"main.c\"]\n").unwrap();
    let p = Project::load(&dir).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let compiled = compile(&p);
    let d = compiled.design.unwrap_or_else(|| panic!("{:#?}", compiled.diags.0));
    let firmware = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let image = build_with(&p, &d, firmware.as_ref()).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let sc = &d.scenarios[0];
    let options = SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain };
    let mut s = Session::start(&image, &d, &options).unwrap();
    let report = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap_or_else(|e| panic!("{e:#?}"));
    let wrong = report.checks.iter().filter(|c| !c.passed).map(|c| format!("{}: {}", c.text, c.measured)).collect();
    (wrong, report.nodes[0].log.iter().map(|l| format!("{:.6} {}\n", l.at, l.text)).collect())
}

fn right(name: &str) {
    let (wrong, log) = run(name, name, |s| s);
    assert!(wrong.is_empty() && log.is_empty(), "{wrong:#?}\n{log}");
}

#[test]
fn of_an_stm32g431() {
    right("small");
}

#[test]
fn of_an_stm32g474() {
    right("big");
}

/// Without the parameter nothing drives the pins, and the log says what to do.
#[test]
fn who_does_not_ask_for_them_is_told() {
    let (wrong, log) = run("small", "none", |s| s.replace("(amplifiers: 1)", ""));
    assert!(!wrong.is_empty());
    assert_eq!(log.matches("write `amplifiers: 1` where the chip is placed").count(), 3, "{log}");
    assert_eq!(log.lines().count(), 3, "{log}");
}
