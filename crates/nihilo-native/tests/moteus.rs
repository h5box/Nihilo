//! A finished product of somebody else as a witness: the firmware of the moteus motor controller, as its maker
//! publishes it (Apache-2.0), on our models of the STM32G474, the gate driver, the transistors, the encoder and the
//! motor. Nothing in them knows of it. `tools/moteus-firmware.sh` fetches it; nothing of it is in this repository.

#[path = "moteus/bench.rs"]
mod bench;
mod cpu;

use cpu::directory;
use nihilo_ir::Fidelity;
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, run_scenario};

/// Position, velocity in turns per second and torque in Nm of an answer to `1F 01`, if it is one without a fault.
fn told(line: &str) -> Option<[f32; 3]> {
    let hex = line.trim().strip_prefix("100##12F01")?;
    let bytes: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
    // 2D 0F: one more float, the code of the fault
    assert_eq!(bytes[12..18], [0x2d, 0x0f, 0, 0, 0, 0], "{line}");
    Some([0, 4, 8].map(|at| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())))
}

/// The scenario of main.nhl: told what its motor is, the controller turns it at a speed, then pushes with a torque.
#[test]
fn a_controller_of_others_turns_as_it_is_told() {
    if !bench::fetched() {
        return;
    }
    let dir = directory("moteus");
    bench::prepare(&dir);

    let p = Project::load(&dir).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let compiled = compile(&p);
    let d = compiled.design.unwrap_or_else(|| panic!("{:#?}", compiled.diags.0));
    let firmware = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let image = build_with(&p, &d, firmware.as_ref()).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let sc = &d.scenarios[0];
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain }).unwrap();
    let report = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap_or_else(|e| panic!("{e:#?}"));
    assert!(report.checks.iter().all(|c| c.passed), "{:#?}", report.checks);

    // One answer to each command, from 80 ms on every 40 ms. Its own encoder tells it 5 turns in a second ...
    let said = &report.nodes[0].consoles["hub"];
    let told: Vec<_> = said.lines().filter_map(told).collect();
    assert_eq!(told.len(), 14, "{said}");
    let near = |what: f32, is: f32, by: f32| assert!((what - is).abs() < by, "{what} is not {is}: {told:#?}");
    told[4..8].iter().for_each(|t| near(t[1], 5.0, 0.4));
    near((told[7][0] - told[4][0]) / 0.12, 5.0, 0.3);
    // ... and it believes in the torque that it was told to make.
    told[9..11].iter().for_each(|t| near(t[2], 0.3, 0.01));
    told[12..].iter().for_each(|t| near(t[2], -0.3, 0.01));

    // What goes past the limits of RM0440, DS12288 and the sheets of driver and encoder; each was looked up there and
    // in the source of the firmware, release 1.2.1. Only code that runs without the caches of the flash is what our model lacks: it
    // counts four wait states then, not eight.
    let faults: Vec<_> = report.nodes[0].log.iter().filter(|l| l.fault).map(|l| l.text.as_str()).collect();
    let known = [
        "PWR is used while its clock is off",
        "SYSCLK is 170 MHz, but range 1 normal mode",
        // fw/aux_adc.h, UpdateConfig(), writes JSQR of three converters when the settings come; bldc_servo.cc gives them
        // a clock in line 560, 4 ms later.
        "ADC1 is used while its clock is off",
        "ADC2 is used while its clock is off",
        "ADC3 is used while its clock is off",
        "SPI word of 0 bits",
        "the ADC runs at 85.00 MHz, but 0.14 to 60 MHz are allowed here (DS table 66)",
        "TIM5 is switched to centre-aligned mode while it runs",
        "code without the caches of the flash",
        // The same function starts one converter after the other, with those that work in pairs: lines 590 to 594.
        "ADC1 starts a conversion with ADC2 before ADRDY",
        // The limit when more than one is on.
        "the ADC runs at 85.00 MHz, but 0.14 to 52 MHz are allowed here (DS table 66)",
        "ADC2 is started, but its master ADC1 starts both",
        "ADC3 starts a conversion with ADC4 before ADRDY",
        "ADC4 is started, but its master ADC3 starts both",
        // SQR1 in lines 596 to 642 and SMPRx in lines 644 to 654 come after that. ADC2 and ADC4 have not started by
        // themselves.
        "a register of ADC1 is written while ADSTART is set",
        "a register of ADC3 is written while ADSTART is set",
        "a register of ADC5 is written while ADSTART is set",
        "ADC_SMPRx of ADC1 is written while ADSTART is set",
        // The three currents, on PB1, PB2 and PB0.
        "channel 12 of ADC1 is a slow one and needs 6.5 clocks of sampling, not 29.4 ns (DS table 67)",
        "channel 12 of ADC2 is a slow one and needs 6.5 clocks of sampling, not 29.4 ns (DS table 67)",
        "channel 12 of ADC3 is a slow one and needs 6.5 clocks of sampling, not 29.4 ns (DS table 67)",
        "the clock runs at 10625 kHz",
        // fw/stm32_spi.h clears CS in line 111 and starts the frame in lines 122 and 123, with no wait between. SCK
        // rises half a period of 94 ns later (RM 42.5.8, 42.9.1), both times before tL of the encoder is over: in the
        // first of all frames, which code in the flash sends, and in those of the interrupt, which needs 14 cycles.
        "ns after CSn has fallen, at least 350 ns are needed",
        "ns after CSn has fallen, at least 350 ns are needed",
        // Of one kind the chip tells four: these are SMPR1 and SMPR2 of ADC3 and of ADC5.
        "4 more like these",
    ];
    assert_eq!(faults.len(), known.len(), "{faults:#?}");
    faults.iter().zip(known).for_each(|(f, k)| assert!(f.contains(k), "{f} instead of {k}"));
}
