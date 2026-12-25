//! Known patients: devices with one weakness each, and the same device without it.

use crate::devices::{Case, HEALTHY, LAMP, alarms, bad, tell};
use nihilo_ir::{Diag, Severity, Verdict};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Patient {
    weakness: &'static str,
    /// The attack that shows it. Within its whole category it has the same verdict:
    /// `alone_or_among_others` sees to that.
    attack: &'static str,
    case: Case,
    /// Code of the finding, and what its message has to name.
    code: &'static str,
    about: &'static str,
}

const fn hardware(changes: &'static [(&'static str, &'static str)]) -> Case {
    Case { hardware: HEALTHY, changes, defines: &[] }
}

const fn firmware(defines: &'static [&'static str]) -> Case {
    Case { hardware: HEALTHY, changes: &[], defines }
}

/// The healthy device with a scenario that lasts longer than any other.
const LONG: &[(&str, &str)] =
    &[("scenario work for 700ms {", "scenario long for 8s {\n    expect volts V3V3 3.2V..3.4V from 1s\n}\n\nscenario work for 700ms {")];

const PATIENTS: &[Patient] = &[
    Patient {
        weakness: "the regulator has no headroom at the low end of the supply",
        attack: "supply power at 3.8V",
        case: Case {
            hardware: LAMP,
            changes: &[("scenario shine for 200ms {", "scenario shine for 200ms {\n    at 0s set power.volts 4V")],
            defines: &[],
        },
        code: "R005",
        about: "V3V3",
    },
    Patient {
        weakness: "decides once at the start that the supply is too low",
        attack: "supply host falls and rises slowly",
        case: firmware(&["JUDGES_THE_SUPPLY_ONCE"]),
        code: "R004",
        about: "T=23.0",
    },
    Patient {
        weakness: "hangs when it gets hot after somebody has pressed its button, and neither alone does it",
        attack: "second-blow sw pressed, then 50C for a while",
        case: firmware(&["TELLS_OF_ONE_TROUBLE"]),
        code: "R004",
        about: "T=23.0",
    },
    Patient {
        weakness: "looks for a lost sensor in the first six seconds only",
        attack: "bus BUS_SDA low for 1s, 8s later",
        case: Case { hardware: HEALTHY, changes: LONG, defines: &["TRIES_AFTER_THE_START_ONLY"] },
        code: "R004",
        about: "T=23.0",
    },
    Patient {
        weakness: "no clamp at the connector",
        attack: "esd +8kV on link.P3 at rest",
        case: hardware(&[("link.P3 -- trx: Smf5v0a -- GND", "")]),
        code: "R002",
        about: "mcu.PD6",
    },
    Patient {
        weakness: "an output straight on a contact",
        attack: "miswire link.P2 to GND for 1s",
        case: hardware(&[("rtx: Res(2.2k)", "rtx: Res(22)")]),
        code: "R003",
        about: "driven current",
    },
    Patient {
        weakness: "too little resistance in front of an input",
        attack: "miswire link.P3 to VBUS (5V) without supply",
        case: hardware(&[("rrx: Res(4.7k)", "rrx: Res(470)"), ("rbleed: Res(3.3k)", "rbleed: Res(330)")]),
        code: "R003",
        about: "current through the protection",
    },
    Patient {
        weakness: "a bare supply on a contact",
        attack: "miswire link.P4 to VBUS (5V) for 1s",
        case: hardware(&[("link.P1 -- GND", "link.P1 -- GND\n    link.P4 -- V3V3")]),
        code: "R003",
        about: "env.VDD",
    },
    Patient {
        weakness: "waits without end for a bus that a target holds",
        attack: "bus BUS_SCL low for 1ms",
        case: firmware(&["WAITS_FOR_THE_BUS"]),
        code: "R004",
        about: "BUS_SDA stays low",
    },
    Patient {
        weakness: "gives up a sensor after three errors",
        attack: "bus BUS_SDA low for 1s",
        case: firmware(&["GIVES_UP"]),
        code: "R004",
        about: "T=23.0",
    },
    Patient {
        weakness: "a long line destroys what lies behind its buffer",
        attack: "serial term line without end",
        case: firmware(&["NO_BOUNDS"]),
        code: "R010",
        about: "mcu",
    },
    Patient {
        weakness: "waits for the end of a line and does nothing else",
        attack: "serial term line without end",
        case: Case {
            // Who sends a line in the scenario helps the device out of it.
            changes: &[("    at 400ms send term \"ping\\n\"\n", ""), ("    expect term \"pong\" by 500ms\n", "")],
            ..firmware(&["WAITS_FOR_THE_LINE"])
        },
        code: "R004",
        about: "T=23.0",
    },
    Patient {
        weakness: "stops when a target holds the bus at the start",
        attack: "power-loss host stops mcu while it reads from 0x44",
        case: firmware(&["NEEDS_A_FREE_BUS_AT_START"]),
        code: "R004",
        about: "T=23.0",
    },
    Patient {
        weakness: "a button whose bounces count as presses",
        attack: "operator sw bounces for 20ms",
        case: firmware(&["SHORT_DEBOUNCE"]),
        code: "R005",
        about: "pulses",
    },
    Patient {
        weakness: "a button that puts 5 V on an input",
        attack: "operator sw pressed for good",
        case: hardware(&[("sw: Button -- GND", "sw: Button -- VBUS")]),
        code: "R003",
        about: "current through the protection",
    },
    Patient {
        weakness: "takes every temperature below zero for an error",
        attack: "stimulus env.temperature at -40C",
        case: firmware(&["ERRORS_ARE_NEGATIVE"]),
        code: "R005",
        about: "ERR",
    },
    Patient {
        weakness: "a regulator without a margin on the hottest day",
        attack: "temperature start and work at 80C",
        case: Case {
            hardware: LAMP,
            changes: &[
                ("plug.P2 -- rin: Res(22) -- din: Diode4148 -- VIN", "plug.P2 -- VIN"),
                // 2.7 V and 150 mA are 405 mW, and 75 C above the air.
                ("    V3V3 -- rled", TEN_LOADS),
                ("ambient 0C..40C", "ambient 0C..70C"),
                ("scenario shine for 200ms {", "scenario shine for 200ms {\n    at 0s set power.volts 6V"),
            ],
            defines: &[],
        },
        code: "R003",
        about: "chip temperature",
    },
    Patient {
        weakness: "a watchdog that is fed just in time",
        attack: "tolerance resistors high capacitors high chips high supply high",
        case: firmware(&["TIGHT_WATCHDOG"]),
        code: "R005",
        about: "ERR",
    },
    Patient {
        weakness: "waits only as long as the sensor usually takes",
        attack: "stimulus env.slowness at 1",
        case: firmware(&["TYPICAL_TIME"]),
        code: "R005",
        about: "ERR",
    },
    Patient {
        weakness: "compares two moments instead of the time between them",
        attack: "clock wrap",
        case: firmware(&["COMPARES_MOMENTS"]),
        code: "R005",
        about: "ERR",
    },
    Patient {
        weakness: "nothing keeps a reversed supply away",
        attack: "supply power reversed",
        case: Case { hardware: LAMP, changes: &[("plug.P2 -- rin: Res(22) -- din: Diode4148 -- VIN", "plug.P2 -- VIN")], defines: &[] },
        code: "R003",
        about: "ldo.VIN: voltage of -",
    },
];

/// 15 mA each.
const TEN_LOADS: &str = "    V3V3 -- r0: Res(220) -- GND
    V3V3 -- r1: Res(220) -- GND
    V3V3 -- r2: Res(220) -- GND
    V3V3 -- r3: Res(220) -- GND
    V3V3 -- r4: Res(220) -- GND
    V3V3 -- r5: Res(220) -- GND
    V3V3 -- r6: Res(220) -- GND
    V3V3 -- r7: Res(220) -- GND
    V3V3 -- r8: Res(220) -- GND
    V3V3 -- r9: Res(220) -- GND
    V3V3 -- rled";

/// Runs `f` for every job on a few threads; each attack uses all processors by
/// itself, but not while it gets ready.
fn side_by_side<J: Sync>(jobs: &[J], f: impl Fn(&J) -> Result<(), String> + Sync) {
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    // A panic would hide what the others have found.
                    let result = catch_unwind(AssertUnwindSafe(|| f(job)));
                    if let Err(text) = result.unwrap_or_else(|_| Err("panicked, see above".into())) {
                        failures.lock().unwrap().push(text);
                    }
                }
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

impl Patient {
    fn is_found(&self) -> Result<(), String> {
        let r = self.case.attacked(&[self.attack]);
        let says = |f: &Diag| f.severity >= Severity::Warning && f.code == self.code && f.message.contains(self.about);
        if r.attacks[0].findings.iter().any(says) {
            Ok(())
        } else {
            Err(format!("not found: {}\n{}", self.weakness, tell(&[&r.attacks[0]])))
        }
    }
}

#[test]
fn every_weakness_is_found() {
    side_by_side(PATIENTS, Patient::is_found);
}

/// The same attacks do nothing to the devices without the weakness.
#[test]
fn the_healthy_devices_stand_the_same() {
    for hardware in [HEALTHY, LAMP] {
        // The healthy device has nothing on this contact.
        let of = PATIENTS.iter().filter(|p| p.case.hardware == hardware && !p.attack.contains("link.P4") && !p.attack.ends_with(" later"));
        let names: Vec<&str> =
            of.map(|p| p.attack).filter(|a| !["supply power at 3.8V", "temperature start and work at 80C"].contains(a)).collect();
        let r = Case { hardware, changes: &[], defines: &[] }.attacked(&names);
        assert!(alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
    }
}

#[test]
fn the_healthy_device_stands_it_late() {
    let r = Case { hardware: HEALTHY, changes: LONG, defines: &[] }.attacked(&["bus"]);
    let late: Vec<_> = r.attacks.iter().filter(|a| a.name.ends_with(", 8s later")).collect();
    assert!(!late.is_empty() && late.iter().all(|a| (8.0..11.0).contains(&a.at)), "{}", tell(&late));
    assert!(alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
}

#[test]
#[ignore = "takes half a minute of computing"]
fn the_healthy_device_survives_everything() {
    let r = Case::healthy().attacked(&[]);
    assert!(alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
    assert!(r.attacks.len() > 100, "{}", r.attacks.len());
}

/// A plug that fits every supply lets 9 V in, whatever the lamp does about reversed
/// ones.
#[test]
fn the_lamp_survives_everything_but_a_stronger_supply() {
    let r = Case { hardware: LAMP, changes: &[], defines: &[] }.attacked(&[]);
    let names: Vec<_> = bad(&r).iter().map(|a| (a.name.as_str(), a.verdict)).collect();
    assert_eq!(names, [("supply power at 9V", Verdict::Damaged), ("supply power at 12V", Verdict::Damaged)], "{}", tell(&bad(&r)));
}
