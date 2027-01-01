//! `fw/mad.c` on every chip: each pin that is wired does what it is told from outside and nothing else, whatever
//! it is for after a reset.

mod cpu;

use cpu::directory;
use nihilo_ir::machine::MachineScenario;
use nihilo_ir::{Fidelity, PinKind};
use nihilo_lang::{Found, Project, compile, compile_machine};
use nihilo_native::{Does, RunOptions, Stand};
use std::collections::BTreeSet;

struct Chip {
    name: &'static str,
    package: &'static str,
    /// It and its supplies, between `V3V3` and `GND`
    wiring: &'static str,
    /// Where the pins hang, so that the chip starts its own program
    rest: &'static str,
    reset: &'static str,
    /// Pins that `hal.h` does not have: for a debugger, or they choose how the chip starts
    others: &'static [&'static str],
}

const CHIPS: &[Chip] = &[
    Chip {
        name: "ch32v003",
        package: "mcu/ch32v003",
        wiring: "mcu: Ch32v003\nmcu.VDD -- V3V3\nmcu.VSS -- GND",
        rest: "GND",
        reset: "PD7",
        others: &["PD1"],
    },
    Chip {
        name: "esp32c3",
        package: "mcu/esp32c3",
        wiring: "mcu: Esp32c3Mini1\nmcu.3V3 -- V3V3\nmcu.GND -- GND\nV3V3 -- ren: Res(10k) -- mcu.EN",
        rest: "V3V3",
        reset: "EN",
        others: &["IO9"],
    },
    Chip {
        name: "stm32g031",
        package: "mcu/stm32",
        wiring: "mcu: Stm32g031g8\nmcu.VDD -- V3V3\nmcu.VSS -- GND",
        rest: "GND",
        reset: "PF2",
        others: &["PA13", "PA14"],
    },
    Chip {
        name: "stm32g431",
        package: "mcu/stm32",
        wiring: "mcu: Stm32g431cb\nmcu.VDD_24 -- V3V3\nmcu.VDD_36 -- V3V3\nmcu.VDD_48 -- V3V3\nmcu.VDDA -- V3V3\nmcu.VREF -- V3V3
                 mcu.VBAT -- V3V3\nmcu.VSS_23 -- GND\nmcu.VSS_35 -- GND\nmcu.VSS_47 -- GND\nmcu.VSSA -- GND",
        rest: "GND",
        reset: "PG10",
        others: &["PA13", "PA14", "PB8"],
    },
    Chip {
        name: "stm32g474",
        package: "mcu/stm32",
        wiring: "mcu: Stm32g474rb\nmcu.VDD_16 -- V3V3\nmcu.VDD_32 -- V3V3\nmcu.VDD_48 -- V3V3\nmcu.VDD_64 -- V3V3\nmcu.VDDA -- V3V3
                 mcu.VREF -- V3V3\nmcu.VBAT -- V3V3\nmcu.VSS_15 -- GND\nmcu.VSS_31 -- GND\nmcu.VSS_47 -- GND\nmcu.VSS_63 -- GND
                 mcu.VSSA -- GND",
        rest: "GND",
        reset: "PG10",
        others: &["PA13", "PA14", "PB8"],
    },
    Chip {
        name: "stm32f405",
        package: "mcu/stm32f4",
        wiring: "mcu: Stm32f405rg\nmcu.VDD_19 -- V3V3\nmcu.VDD_32 -- V3V3\nmcu.VDD_48 -- V3V3\nmcu.VDD_64 -- V3V3\nmcu.VDDA -- V3V3
                 mcu.VBAT -- V3V3\nmcu.VSS_18 -- GND\nmcu.VSS_63 -- GND\nmcu.VSSA -- GND\nmcu.BOOT0 -- GND",
        rest: "GND",
        reset: "NRST",
        others: &["PA13", "PA14", "PB2"],
    },
];

#[test]
fn every_pin_does_what_it_is_told() {
    let root = directory("mad-chips");
    let write = |path: &str, text: &str| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    for chip in CHIPS {
        let device = |more: &str| {
            let text = format!(
                "use {}, passive, world/bench-supply\ndevice {} {{\nnet V3V3 3.3V\nnet GND ground\nharness {{ b: BenchSupply; b.P -- V3V3; b.N -- GND }}\n{}\n{more}}}\n",
                chip.package,
                chip.name.to_uppercase(),
                chip.wiring
            );
            write(&format!("{}/hw/main.nhl", chip.name), &text);
        };
        write(&format!("{}/nihilo.toml", chip.name), &format!("[device]\nname = \"{}\"\n", chip.name));
        device("");
        let c = compile(&Project::load(&root.join(chip.name)).unwrap());
        let d = c.design.unwrap_or_else(|| panic!("{}: {:#?}", chip.name, c.diags.0));
        let mcu = d.part_by_path("mcu").unwrap();
        let free = d.def(mcu).pins.iter().filter(|p| p.kind == PinKind::Bidir && p.name != chip.reset);
        let hung = free.map(|p| format!("mcu.{} -- r_{}: Res(10k) -- {}\n", p.name, p.name.to_lowercase(), chip.rest));
        device(&hung.collect::<String>());
    }
    let names: Vec<&str> = CHIPS.iter().map(|c| c.name).collect();
    write("nihilo.toml", "[machine]\nname = \"m\"\n");
    let units: String = names.iter().map(|n| format!("    u_{n}: {}\n", n.to_uppercase())).collect();
    let supplies: String = names.iter().map(|n| format!("    at 0s set u_{n}/b.volts 3.3V\n")).collect();
    write("hw/main.nhl", &format!("use {}\nmachine M {{\n{units}}}\nscenario on for 1s {{\n{supplies}}}\n", names.join(" ")));

    let Ok(Found::Machine(p)) = Found::load(&root) else { panic!("this is a machine") };
    let c = compile_machine(&p);
    let m = c.machine.as_ref().unwrap_or_else(|| panic!("{:#?}", c.diags.0));
    let projects: Vec<&Project> = c.devices.iter().map(|u| &u.project).collect();
    let stand = Stand::build(m, &root, &projects).unwrap_or_else(|e| panic!("{e:#?}"));
    let mad = stand.mad().unwrap_or_else(|e| panic!("{e:#?}"));
    let d = &stand.whole.design;
    let sc: &MachineScenario = &m.scenarios[0];
    let mut s = mad.start(Fidelity::Fast).unwrap();
    s.begin_moving(d, &stand.whole.scenario(sc).unwrap(), &RunOptions::default(), &stand.moves(sc).unwrap()).unwrap();
    s.run_until(0.05).unwrap();

    // Every pin of a chip has another word, and which one it is changes from turn to turn.
    let words = [Does::Low, Does::High, Does::Toggles, Does::Open, Does::Opposite, Does::Slow, Does::Low, Does::Pulled, Does::SlowOpposite];
    let mut wrong = Vec::new();
    for turn in 0..words.len() {
        let mut turns = Vec::new();
        for (c, chip) in mad.chips.iter().enumerate() {
            let does: Vec<Does> = (0..chip.pins.len()).map(|i| words[(i + turn) % words.len()]).collect();
            mad.tell(&mut s, c, &does).unwrap();
            turns.push(mad.turns(&mut s, c).unwrap());
        }
        s.run_until(s.now() + 1e-3).unwrap();
        s.reset_stats().unwrap();
        s.run_until(s.now() + 2e-3).unwrap();
        let nets = &s.counts().unwrap()[0].nets;
        for (c, chip) in mad.chips.iter().enumerate() {
            let up = CHIPS.iter().find(|k| d.parts[chip.part].path == format!("u_{}/mcu", k.name)).unwrap().rest == "V3V3";
            let gone = mad.turns(&mut s, c).unwrap().wrapping_sub(turns[c]);
            // 150 half periods in 3 ms, give or take what changing the pins costs a small core.
            assert!((130..=165).contains(&gone), "{} makes {gone} turns", d.parts[chip.part].path);
            for (i, pin) in chip.pins.iter().enumerate() {
                let n = &nets[d.parts[chip.part].pins[*pin].unwrap()];
                let (low, high) = (n.max_volts < 0.1, n.min_volts > 3.2);
                let does = words[(i + turn) % words.len()];
                let right = match does {
                    Does::Low => low,
                    Does::High => high,
                    Does::Open => {
                        if up {
                            high
                        } else {
                            low
                        }
                    }
                    // 10k against what is inside, or both upwards.
                    Does::Pulled => {
                        let there = 3.3 * 10e3 / (10e3 + d.def(chip.part).pins[*pin].pull_ohms.unwrap());
                        if up { high } else { (n.min_volts - there).abs() < 0.05 && (n.max_volts - there).abs() < 0.05 }
                    }
                    // 25 kHz for 2 ms have 100 edges.
                    Does::Toggles | Does::Opposite => (85..=115).contains(&n.edges),
                    // 1 kHz has 4.
                    Does::Slow | Does::SlowOpposite => (3..=5).contains(&n.edges),
                };
                if !right {
                    let name = &d.def(chip.part).pins[*pin].name;
                    wrong.push(format!(
                        "{}.{name} {does:?}: {:.2}..{:.2} V, {} edges",
                        d.parts[chip.part].path, n.min_volts, n.max_volts, n.edges
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    for (chip, of) in mad.chips.iter().zip(CHIPS) {
        let names = chip.others.iter().map(|pin| d.def(chip.part).pins[*pin].name.as_str());
        // A reset pin may have got the capacitor that its datasheet wants.
        let names: BTreeSet<&str> = names.filter(|n| *n != of.reset).collect();
        assert_eq!(names, of.others.iter().copied().collect(), "{}", of.name);
    }
}

/// What a debugger can and cannot do.
#[test]
fn there_is_no_memory_beside_the_ram() {
    let root = directory("mad-memory");
    for (path, text) in [
        ("nihilo.toml", "[machine]\nname = \"m\"\n"),
        ("hw/main.nhl", "use b\nmachine M {\n    u: B\n}\n"),
        ("b/nihilo.toml", "[device]\nname = \"b\"\n"),
        (
            "b/hw/main.nhl",
            "use mcu/ch32v003, passive, world/bench-supply\ndevice B {\nnet VDD 5V\nnet GND ground\nharness { b: BenchSupply; b.P -- VDD; b.N -- GND }
             mcu: Ch32v003\nmcu.VDD -- VDD\nmcu.VSS -- GND\nmcu.PC0 -- r: Res(1k) -- GND\n}\n",
        ),
    ] {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        std::fs::write(root.join(path), text).unwrap();
    }
    let Ok(Found::Machine(p)) = Found::load(&root) else { panic!("this is a machine") };
    let c = compile_machine(&p);
    let projects: Vec<&Project> = c.devices.iter().map(|u| &u.project).collect();
    let stand = Stand::build(c.machine.as_ref().unwrap(), &root, &projects).unwrap_or_else(|e| panic!("{e:#?}"));
    let mad = stand.mad().unwrap();
    let (chip, r) = (mad.chips[0].part, stand.whole.design.part_by_path("u/r").unwrap());
    let mut s = mad.start(Fidelity::Fast).unwrap();
    // The last bytes of 2 KiB.
    s.poke(None, chip, 0x2000_07fc, &[1, 2, 3, 4]).unwrap();
    assert_eq!(s.peek(0, chip, 0x2000_07fd, 3).unwrap(), [2, 3, 4]);
    let kept = s.snapshot().unwrap();
    s.poke(Some(0), chip, 0x2000_07fd, &[9]).unwrap();
    assert_eq!(s.peek(0, chip, 0x2000_07fc, 4).unwrap(), [1, 9, 3, 4]);
    s.restore(&kept).unwrap();
    assert_eq!(s.peek(0, chip, 0x2000_07fc, 4).unwrap(), [1, 2, 3, 4]);
    for (part, address, bytes) in
        [(chip, 0x2000_07fd, 4), (chip, 0x2000_0801, 0), (chip, 0x1fff_ffff, 1), (chip, 0, 4), (r, 0x2000_0000, 1)]
    {
        let e = s.peek(0, part, address, bytes).expect_err("there is nothing");
        assert!(e.message.contains(if part == r { "has no program" } else { "has no RAM at" }), "{e:?}");
        s.poke(None, part, address, &vec![0; bytes + 1]).expect_err("there is nothing");
    }
    assert!(s.peek(1, chip, 0x2000_0000, 1).unwrap_err().message.contains("there is no node 1"));
    s.run_until(1e-3).unwrap();
}
