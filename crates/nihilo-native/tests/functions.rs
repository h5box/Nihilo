//! A fault of firmware names the function it happened in, and the line.

mod cpu;

use cpu::directory;
use nihilo_ir::Fidelity;
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, name_places, run_scenario};

const DEVICE: &str = "device Asks {
    net V3V3 3.3V
    net GND ground
    POWER
    V3V3 -- top: Res(1k) -- mcu.adc(level)
    mcu.adc(level) -- bottom: Res(1k) -- GND
    harness {
        supply: BenchSupply
        supply.P -- V3V3
        supply.N -- GND
    }
}
scenario asks for 20ms { at 0s set supply.volts 3.3V }
";

/// What the chip has done wrong.
fn faults(name: &str, chip: &str, program: &str) -> Vec<String> {
    let dir = directory(name);
    let head = "use mcu/stm32, mcu/ch32v003, passive, world/bench-supply\n";
    std::fs::write(dir.join("main.nhl"), format!("{head}{}", DEVICE.replace("POWER", chip))).unwrap();
    std::fs::write(dir.join("main.c"), program).unwrap();
    let manifest = format!("[device]\nname = \"{name}\"\nhardware = \"main.nhl\"\nfirmware = [\"main.c\"]\n");
    std::fs::write(dir.join("nihilo.toml"), manifest).unwrap();
    let p = Project::load(&dir).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let compiled = compile(&p);
    let d = compiled.design.unwrap_or_else(|| panic!("{:#?}", compiled.diags.0));
    let firmware = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let image = build_with(&p, &d, &firmware).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let options = SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None };
    let mut s = Session::start(&image, &d, &options).unwrap();
    let mut report = run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap_or_else(|e| panic!("{e:#?}"));
    name_places(&p, &d, "", std::slice::from_mut(&mut report));
    report.nodes[0].log.iter().filter(|l| l.fault).map(|l| l.text.clone()).collect()
}

const V003: &str = "mcu: Ch32v003\n    mcu.VDD -- V3V3\n    mcu.VSS -- GND";
const G031: &str = "mcu: Stm32g031g8\n    mcu.VDD -- V3V3\n    mcu.VSS -- GND";
const G431: &str = "mcu: Stm32g431cb
    mcu.VDD_24 -- V3V3\n    mcu.VDD_36 -- V3V3\n    mcu.VDD_48 -- V3V3\n    mcu.VDDA -- V3V3\n    mcu.VREF -- V3V3
    mcu.VBAT -- V3V3\n    mcu.VSS_23 -- GND\n    mcu.VSS_35 -- GND\n    mcu.VSS_47 -- GND\n    mcu.VSSA -- GND";

/// The address of the only complaint that begins like this lies in this function.
fn lies_in(faults: &[String], begins: &str, function: &str) {
    let found = faults.iter().find(|f| f.starts_with(begins)).unwrap_or_else(|| panic!("{faults:#?}"));
    assert!(found.contains(&format!(" (in `{function}`, ")), "{faults:#?}");
}

#[test]
fn a_trap_in_a_function_of_the_program() {
    let program = "#include \"board.h\"
#include \"hal.h\"
__attribute__((noinline)) static void gives_up(uint16_t level) {
    if (level > 1000)
        __builtin_trap();
}
int main(void) {
    gives_up(hal_adc_read(BOARD_LEVEL));
    for (;;)
        hal_idle();
}
";
    let chips = [("functions-v003", V003, "0x"), ("functions-g031", G031, "0xdefe"), ("functions-g431", G431, "0xdefe")];
    for (name, chip, instruction) in chips {
        let said = faults(name, chip, program);
        println!("{said:#?}");
        lies_in(&said, &format!("illegal instruction {instruction}"), "gives_up");
        assert!(said[0].contains("main.c:5)"), "{said:#?}");
    }
}

/// Somebody who had only the program and its documents met this one.
#[test]
fn a_converter_that_main_and_a_beat_both_read() {
    let program = "#include \"board.h\"
#include \"hal.h\"
#include \"hal_timer.h\"
static volatile uint16_t last;
static void tick(void *context) {
    (void)context;
    last = hal_adc_read(BOARD_LEVEL);
}
int main(void) {
    hal_every(5000, tick, 0);
    for (;;)
        last = hal_adc_read(BOARD_LEVEL);
}
";
    let said = faults("functions-converter", G431, program);
    assert!(!said.is_empty());
    println!("{said:#?}");
    lies_in(&said, "illegal instruction 0xdefe", "hal_adc_read");
}
