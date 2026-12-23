//! Known patients: devices with one weakness each, and the same device without it.

#[path = "redteam/devices.rs"]
mod devices;

use devices::{Case, HEALTHY, LAMP, bad, tell};
use nihilo_ir::Verdict;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Patient {
    weakness: &'static str,
    category: &'static str,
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

const PATIENTS: &[Patient] = &[
    Patient {
        weakness: "the regulator has no headroom at the low end of the supply",
        category: "supply",
        case: hardware(&[("usb.vbus -- VBUS", "usb.vbus -- VBUS\n    usb.vbus -- extra: Res(150) -- GND")]),
        code: "R005",
        about: "V3V3",
    },
    Patient {
        weakness: "decides once at the start that the supply is too low",
        category: "supply",
        case: firmware(&["JUDGES_THE_SUPPLY_ONCE"]),
        code: "R004",
        about: "T=23.0",
    },
    Patient {
        weakness: "no clamp at the connector",
        category: "esd",
        case: hardware(&[("link.P3 -- trx: Smf5v0a -- GND", "")]),
        code: "R002",
        about: "mcu.PD6",
    },
    Patient {
        weakness: "an output straight on a contact",
        category: "miswire",
        case: hardware(&[("rtx: Res(2.2k)", "rtx: Res(10)")]),
        code: "R003",
        about: "driven current",
    },
    Patient {
        weakness: "too little resistance in front of an input",
        category: "miswire",
        case: hardware(&[("rrx: Res(2.2k)", "rrx: Res(470)")]),
        code: "R003",
        about: "current through the protection",
    },
    Patient {
        weakness: "a bare supply on a contact",
        category: "miswire",
        case: hardware(&[("link.P1 -- GND", "link.P1 -- GND\n    link.P4 -- V3V3")]),
        code: "R003",
        about: "env.VDD",
    },
    Patient {
        weakness: "waits without end for a bus that a target holds",
        category: "bus",
        case: firmware(&["WAITS_FOR_THE_BUS"]),
        code: "R004",
        about: "BUS_SDA stays low",
    },
    Patient {
        weakness: "gives up a sensor after three errors",
        category: "bus",
        case: firmware(&["GIVES_UP"]),
        code: "R004",
        about: "T=23.0",
    },
    Patient {
        weakness: "a long line destroys what lies behind its buffer",
        category: "serial",
        case: firmware(&["NO_BOUNDS"]),
        code: "R010",
        about: "mcu",
    },
    Patient {
        weakness: "waits for the end of a line and does nothing else",
        category: "serial",
        case: firmware(&["WAITS_FOR_THE_LINE"]),
        code: "R004",
        about: "T=23.0",
    },
    Patient {
        weakness: "stops when a target holds the bus at the start",
        category: "power-loss",
        case: firmware(&["NEEDS_A_FREE_BUS_AT_START"]),
        code: "R004",
        about: "T=23.0",
    },
    Patient {
        weakness: "a button whose bounces count as presses",
        category: "operator",
        case: firmware(&["SHORT_DEBOUNCE"]),
        code: "R005",
        about: "pulses",
    },
    Patient {
        weakness: "a button that puts 5 V on an input",
        category: "operator",
        case: hardware(&[("sw: Button -- GND", "sw: Button -- VBUS")]),
        code: "R003",
        about: "current through the protection",
    },
    Patient {
        weakness: "a watchdog that is fed just in time",
        category: "tolerance",
        case: firmware(&["TIGHT_WATCHDOG"]),
        code: "R005",
        about: "T=23.0",
    },
    Patient {
        weakness: "waits only as long as the sensor usually takes",
        category: "stimulus",
        case: firmware(&["TYPICAL_TIME"]),
        code: "R005",
        about: "ERR",
    },
    Patient {
        weakness: "nothing keeps a reversed supply away",
        category: "supply",
        case: Case { hardware: LAMP, changes: &[("plug.P2 -- din: Diode4148 -- VIN", "plug.P2 -- VIN")], defines: &[] },
        code: "R003",
        about: "ldo.VIN: voltage of -",
    },
];

/// Runs `f` for every job on a few threads; each attack uses all processors by
/// itself, but not while it gets ready.
fn side_by_side<J: Sync>(jobs: &[J], f: impl Fn(&J) -> Result<(), String> + Sync) {
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Err(text) = f(job) {
                        failures.lock().unwrap().push(text);
                    }
                }
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn every_weakness_is_found_by_its_category() {
    side_by_side(PATIENTS, |p| {
        let r = p.case.attacked(&[p.category]);
        let found = bad(&r).iter().flat_map(|a| &a.findings).any(|f| f.code == p.code && f.message.contains(p.about));
        if found { Ok(()) } else { Err(format!("not found: {}\n{}", p.weakness, tell(&r.attacks.iter().collect::<Vec<_>>()))) }
    });
}

#[test]
fn the_healthy_device_survives() {
    let r = Case::healthy().attacked(&[]);
    assert!(bad(&r).is_empty(), "{}", tell(&bad(&r)));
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
