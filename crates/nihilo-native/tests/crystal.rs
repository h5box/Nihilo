//! What an STM32G4 and an STM32F405 with a motor does when its crystal breaks, and when an NMI comes that nobody expects:
//! it switches the bridge off and starts anew. And whether a program hears of everything that the model of its chip lacks.

mod cpu;

use cpu::directory;
use nihilo_ir::Fidelity;
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, run_scenario};

const HERE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");

/// Runs the only scenario; what did not hold, and what the terminal got with the log behind it.
fn run(name: &str, hardware: &str, program: &str) -> (Vec<String>, String) {
    let dir = directory(name);
    std::fs::write(dir.join("main.nhl"), hardware).unwrap();
    std::fs::write(dir.join("main.c"), program).unwrap();
    std::fs::copy(format!("{HERE}/drivers/say.h"), dir.join("say.h")).unwrap();
    let manifest = format!("[device]\nname = \"{name}\"\nhardware = \"main.nhl\"\nfirmware = [\"main.c\"]\n");
    std::fs::write(dir.join("nihilo.toml"), manifest).unwrap();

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
    let node = &report.nodes[0];
    let log: Vec<String> = node.log.iter().map(|l| format!("{:.6} {}", l.at, l.text)).collect();
    (wrong, format!("{}{}", node.consoles["term"], log.join("\n")))
}

fn read(file: &str) -> String {
    std::fs::read_to_string(format!("{HERE}/crystal/{file}")).unwrap()
}

#[test]
fn a_bridge_goes_off_when_the_crystal_breaks() {
    goes_off("crystal", &read("main.nhl"));
}

/// Its bridge has no trip input, so the timer keeps driving until the program starts anew.
#[test]
fn a_bridge_of_an_stm32f405_goes_off_when_the_crystal_breaks() {
    goes_off("crystal-f405", &read("f405.nhl"));
}

fn goes_off(name: &str, hardware: &str) {
    let (wrong, said) = run(name, hardware, &read("main.c"));
    assert!(wrong.is_empty(), "{wrong:#?}\n{said}");
    assert!(said.contains("the clock security system has told the timers and the core"), "{said}");
    assert!(!said.contains("nothing watches it"), "{said}");
}

#[test]
fn an_nmi_that_nobody_expects_starts_the_program_anew() {
    for (name, hardware) in [("nmi", "main.nhl"), ("nmi-f405", "f405.nhl")] {
        starts_anew(name, &read(hardware));
    }
}

fn starts_anew(name: &str, hardware: &str) {
    let whole = hardware.replace(", hse-lasts: 40ms", "");
    let device = whole.split("scenario").next().unwrap();
    let scenario = "scenario anew for 60ms {\n    at 0s set supply.volts 3.3V\n    \
                    expect term \"start 0 drives 0\\nstart 3 drives 0\\n\"\n    \
                    expect volts V 1.3V..2V from 50ms\n}\n";
    let (wrong, said) = run(name, &format!("{device}{scenario}"), &format!("#define BY_HAND\n{}", read("main.c")));
    assert!(wrong.is_empty(), "{wrong:#?}\n{said}");
}

/// Not of the first thing alone.
#[test]
fn a_program_hears_of_all_that_is_not_modelled() {
    let hardware = read("main.nhl");
    let device = hardware.split("scenario").next().unwrap();
    // FDCAN1 in restricted operation, and USART3 for smart cards
    let program = "#include \"say.h\"\n
        static volatile uint32_t *at(uint32_t address) {
            return (volatile uint32_t *)address;
        }
        int main(void) {
            say_begin();
            *at(0x40021058u) |= 1u << 25 | 1u << 18;
            (void)*at(0x40021058u);
            *at(0x40006418u) = 3;
            *at(0x40006418u) = 7;
            *at(0x40006418u) = 7;
            *at(0x40004810u) = 1;
            say(\"done\\n\");
            rest();
        }\n";
    let (wrong, said) = run("refusals", &format!("{device}scenario two for 20ms {{\n    at 0s set supply.volts 3.3V\n}}\n"), program);
    let told: Vec<_> = said.lines().filter(|l| l.ends_with("is not modelled")).collect();
    assert_eq!(told.len(), 2, "{wrong:#?}\n{said}");
    assert!(told[0].contains("restricted operation") && told[1].contains("USART_GTPR"), "{said}");
}
