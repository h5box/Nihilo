//! The package `mcu/stm32` as the compiler sees it: chips whose signals choose their pins one by one.

use nihilo_ir::Design;
use nihilo_lang::{Compiled, Project, Registry, compile};
use std::path::Path;
use std::time::{Duration, Instant};

fn run(chip: &str, body: &str) -> Compiled {
    let mut project = Project::detached();
    project.registry = Registry::default();
    project.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry"));
    let source = format!("use passive, mcu/stm32\ndevice T {{\nnet V3 3.3V\nnet GND ground\nmcu: {chip}\n{body}\n}}\n");
    project.overlay.insert("hw/main.nhl".into(), source);
    compile(&project)
}

/// So many functions of each kind, every one of them on a resistor.
fn ask(kinds: &[(&str, usize)]) -> String {
    let mut n = 0;
    let mut out = String::new();
    for (kind, count) in kinds {
        for _ in 0..*count {
            out += &format!("mcu.{kind} -- r{n}: Res(1k) -- GND\n").replace("LABEL", &format!("f{n}"));
            n += 1;
        }
    }
    out
}

/// Every pin serves one role, every channel one function.
fn sound(d: &Design) {
    let mut pins: Vec<usize> = d.functions.iter().flat_map(|f| f.pins.iter().map(|(_, p)| *p)).collect();
    let mut channels: Vec<_> = d.functions.iter().filter(|f| !f.peripheral.is_empty()).map(|f| (&f.peripheral, f.channel)).collect();
    let all = (pins.len(), channels.len());
    pins.sort();
    channels.sort();
    pins.dedup();
    channels.dedup();
    assert_eq!(all, (pins.len(), channels.len()), "{:?}", d.functions);
}

/// The search takes no longer than anybody waits, neither where there is just room enough nor
/// where there is none.
#[test]
fn full_chips_are_routed_at_once() {
    for (chip, pwm, out, fits) in [
        ("Stm32g431cb", 6, 15, true),
        ("Stm32g431cb", 12, 9, true),
        ("Stm32g431cb", 12, 12, false),
        ("Stm32g431cb", 16, 5, true),
        ("Stm32g431cb", 18, 1, true),
        ("Stm32g431cb", 20, 1, false),
        ("Stm32g474rb", 12, 20, true),
        ("Stm32g474rb", 16, 19, true),
        ("Stm32g474rb", 24, 11, true),
        ("Stm32g474rb", 16, 24, false),
        ("Stm32g031g8", 6, 6, true),
        ("Stm32g031g8", 8, 9, true),
        ("Stm32g031g8", 8, 11, false),
    ] {
        let start = Instant::now();
        let buses = if chip == "Stm32g031g8" { 1 } else { 2 };
        let c = run(chip, &ask(&[("pwm(LABEL)", pwm), ("out(LABEL)", out), ("uart(LABEL).tx", buses), ("i2c(LABEL).sda", buses)]));
        let codes: Vec<&str> = c.diags.0.iter().filter(|d| d.is_error()).map(|d| d.code.as_str()).collect();
        let took = start.elapsed();
        println!("{chip} {pwm} {out}: {codes:?} {took:?}");
        assert_eq!(codes.contains(&"E060"), !fits, "{chip} {pwm} {out}: {:#?}", c.diags.0);
        assert!(took < Duration::from_secs(10), "{chip} {pwm} {out}: {took:?}");
        c.design.iter().for_each(sound);
    }
}

/// Pins that the source insists on, for one signal or for two, leave the others their choice.
#[test]
fn one_signal_may_be_fixed() {
    let c = run("Stm32g431cb", "mcu.uart(link, rx: PB7).tx -- r: Res(1k) -- GND\nmcu.i2c(bus, scl: PA15).sda -- s: Res(1k) -- GND");
    let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
    let of = |label: &str| {
        let f = d.functions.iter().find(|f| f.label == label).unwrap();
        (f.peripheral.as_str(), f.pins.iter().map(|(_, p)| d.def(f.part).pins[*p].name.as_str()).collect::<Vec<_>>())
    };
    let ((unit, uart), (bus_unit, bus)) = (of("link"), of("bus"));
    // DS12589 Rev 6, table 13: receiver of USART1 and clock of I2C1.
    assert_eq!((unit, uart[1], bus_unit, bus[1]), ("USART1", "PB7", "I2C1", "PA15"));
    assert!(["PA9", "PB6"].contains(&uart[0]) && bus[0] == "PB9", "{uart:?} {bus:?}");
}

/// The pins of a crystal are for nobody else, whether it is wired yet or not.
#[test]
fn a_crystal_keeps_its_pins() {
    let pins = |c: &Compiled| -> Vec<String> {
        let d = c.design.as_ref().unwrap_or_else(|| panic!("{:#?}", c.diags.0));
        d.functions.iter().flat_map(|f| f.pins.iter().map(|(_, p)| d.def(f.part).pins[*p].name.clone())).collect()
    };
    let all = ask(&[("out(LABEL)", 31)]);
    let free = pins(&run("Stm32g431cb", &all));
    assert!(free.contains(&"PF0".to_string()) && free.contains(&"PF1".to_string()), "{free:?}");
    let fewer = pins(&run("Stm32g431cb(hse: 8MHz)", &ask(&[("out(LABEL)", 29)])));
    assert!(!fewer.iter().any(|p| p == "PF0" || p == "PF1"), "{fewer:?}");
    // Whoever insists on one of them hears why not.
    let c = run("Stm32g431cb(hse: 8MHz)", "mcu.out(led, pin: PF1) -- r: Res(1k) -- GND");
    let told = c.diags.0.iter().find(|d| d.code == "E060").unwrap_or_else(|| panic!("{:#?}", c.diags.0));
    assert!(told.message.contains("PF1 is for the crystal of `hse`"), "{}", told.message);
    // The slow crystal keeps two others, beside the first one if there is one.
    let both = pins(&run("Stm32g431cb(hse: 8MHz, lse: 32.768kHz)", &ask(&[("out(LABEL)", 27)])));
    assert!(!both.iter().any(|p| ["PF0", "PF1", "PC14", "PC15"].contains(&p.as_str())), "{both:?}");
    for chip in ["Stm32g431cb", "Stm32g474rb", "Stm32g031g8"] {
        let c = run(&format!("{chip}(lse: 32.768kHz)"), "mcu.in(key, pin: PC15) -- r: Res(1k) -- GND");
        let told = c.diags.0.iter().find(|d| d.code == "E060").unwrap_or_else(|| panic!("{chip} {:#?}", c.diags.0));
        assert!(told.message.contains("PC15 is for the crystal of `lse`"), "{}", told.message);
    }
}

/// Its drivers read the crystal under one name, whatever the source calls the chip.
#[test]
fn drivers_know_the_crystal() {
    for (chip, hertz) in [("Stm32g431cb", "0"), ("Stm32g431cb(hse: 8MHz)", "8000000")] {
        let d = run(chip, "").design.unwrap();
        let told = d.defines(d.mcus().next().unwrap());
        for name in ["MCU_HSE_HERTZ", "CHIP_HSE_HERTZ"] {
            assert!(told.iter().any(|x| x.name == name && x.value == hertz), "{name} {told:#?}");
        }
        let id = d.mcus().next().unwrap();
        // The second pair is the crystal that breaks in a scenario, the third the slow one of the calendar. A number without a
        // unit, as those by which a computer knows the device or that of the amplifiers in the circuit, has its thousandths too.
        let names = ["HSE_HERTZ", "HSE_LASTS_MICROSECONDS", "LSE_HERTZ"].map(|n| [format!("MCU_{n}"), format!("CHIP_{n}")]);
        let numbers = ["USB_VENDOR", "USB_PRODUCT", "AMPLIFIERS"];
        let numbers = numbers.map(|n| [format!("MCU_{n}"), format!("MCU_{n}_MILLI"), format!("CHIP_{n}"), format!("CHIP_{n}_MILLI")]);
        assert_eq!(d.value_macros(id), [names.as_flattened(), numbers.as_flattened()].concat());
        // It is not what one orders it by.
        assert_eq!(d.parts[id].value, None);
    }
}
