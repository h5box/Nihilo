//! Devices that lack something, or have more of it than usual.

use crate::devices::{Case, HEALTHY, LAMP, alarms, attack, bad, tell};
use nihilo_ir::{RedteamReport, Verdict};

const fn lamp(changes: &'static [(&'static str, &'static str)]) -> Case {
    Case { hardware: LAMP, changes, defines: &[] }
}

fn kinds(r: &RedteamReport) -> Vec<&str> {
    let mut all: Vec<&str> = r.attacks.iter().map(|a| a.category.as_str()).collect();
    all.dedup();
    all
}

fn verdict(r: &RedteamReport, name: &str) -> Verdict {
    r.attacks.iter().find(|a| a.name == name).unwrap_or_else(|| panic!("{name}")).verdict
}

/// Nobody can touch it, and nobody can plug in anything else.
#[test]
fn without_connector() {
    let soldered = lamp(&[
        ("    plug: Header4\n    plug.P1 -- GND\n", ""),
        ("    plug.P2 -- rin: Res(22) -- din: Diode4148 -- VIN\n", ""),
        ("power.P -- plug.P2", "power.P -- VIN"),
    ]);
    let r = soldered.attacked(&[]);
    assert!(bad(&r).is_empty(), "{}", tell(&bad(&r)));
    assert_eq!(kinds(&r), ["supply", "power-loss", "temperature", "tolerance"]);
    assert!(r.attacks.iter().all(|a| !a.name.contains("reversed") && !a.name.contains("at 9V")));
}

/// Nobody knows what it is for, so nothing counts as survived. Damage is still seen.
#[test]
fn without_scenario() {
    let scenario = &LAMP[LAMP.find("scenario").unwrap()..];
    let changes = Box::leak(Box::new([(scenario, "")]));
    let r = lamp(changes).attacked(&["supply", "esd"]);
    assert!(r.attacks.len() > 20);
    for a in &r.attacks {
        assert!(a.verdict >= Verdict::Unknown, "{}", tell(&[a]));
        assert!(a.findings.iter().any(|f| f.code == "R008"), "{}", tell(&[a]));
    }
    assert_eq!(verdict(&r, "supply power at 12V"), Verdict::Damaged);
}

/// A scenario that the device fulfils as well while its firmware is held says nothing
/// about the firmware.
#[test]
fn a_scenario_that_does_not_look_at_the_firmware() {
    let from = HEALTHY.find("    expect term \"pong\"").unwrap();
    let to = HEALTHY.rfind('}').unwrap();
    let changes = Box::leak(Box::new([(&HEALTHY[from..to], "")]));
    let r = Case { hardware: HEALTHY, changes, defines: &[] }.attacked(&["bus BUS_SDA low for 1ms"]);
    assert_eq!(r.attacks[0].verdict, Verdict::Unknown);
    assert!(r.attacks[0].findings.iter().any(|f| f.code == "R008"), "{}", tell(&bad(&r)));
}

/// It fails its own scenario, so attacks prove nothing about this promise.
#[test]
fn a_promise_that_is_broken_without_any_attack() {
    let r = Case { hardware: HEALTHY, changes: &[], defines: &["NO_DEBOUNCE"] }.attacked(&["operator sw bounces for 20ms"]);
    let codes: Vec<&str> = r.attacks[0].findings.iter().map(|f| f.code.as_str()).collect();
    assert_eq!((codes.as_slice(), r.attacks[0].verdict), (["R012"].as_slice(), Verdict::Unharmed), "{}", tell(&[&r.attacks[0]]));
    assert!(r.attacks[0].findings[0].message.contains("pulses"));
}

/// Nobody says what feeds it, so its supply cannot be attacked. That is told, and does
/// not count as survived.
#[test]
fn what_cannot_be_simulated() {
    let from = LAMP.find("        power: BenchSupply").unwrap();
    let to = LAMP.find("    }\n\n    board").unwrap();
    let changes = Box::leak(Box::new([(&LAMP[from..to], "")]));
    let r = lamp(changes).attacked(&["supply"]);
    assert_eq!((r.attacks.len(), r.attacks[0].verdict), (1, Verdict::Unknown));
    let f = &r.attacks[0].findings[0];
    assert!(f.code == "R007" && f.message.contains("no part of the harness feeds the device"), "{}", tell(&[&r.attacks[0]]));
}

/// Two supplies, each through a diode: what happens to one of them does not matter.
#[test]
fn with_two_supplies() {
    let two = lamp(&[
        ("din: Diode4148 -- VIN", "din: Diode4148 -- VIN\n    plug.P3 -- rspare: Res(22) -- spare: Diode4148 -- VIN"),
        ("power.N -- GND", "power.N -- GND\n        battery: BenchSupply\n        battery.P -- plug.P3\n        battery.N -- GND"),
    ]);
    let r = two.attacked(&["power-loss", "supply power reversed", "supply battery reversed", "supply battery sags to 500mV"]);
    assert!(bad(&r).is_empty(), "{}", tell(&bad(&r)));
    for feed in ["power", "battery"] {
        assert!(r.attacks.iter().any(|a| a.name.starts_with(&format!("power-loss {feed} "))), "{feed}");
        assert_eq!(verdict(&r, &format!("power-loss {feed} at rest for 1s")), Verdict::Unharmed);
        assert_eq!(verdict(&r, &format!("supply {feed} reversed")), Verdict::Unharmed);
    }
}

/// The same attack at the same time on three devices in a chain, which are judged by
/// what comes out at its end.
#[test]
fn with_several_devices_in_a_row() {
    const CHAIN: Case = Case {
        hardware: HEALTHY,
        changes: &[
            ("scenario work for 700ms {", "scenario work for 700ms {\n    nodes 3 chain term"),
            ("    expect term \"pong\" by 500ms\n", ""),
        ],
        defines: &[],
    };
    let only = ["bus BUS_SCL low for 1ms", "power-loss host at rest for 1s"];
    let r = CHAIN.attacked(&only);
    assert_eq!(r.attacks.len(), only.len());
    assert!(bad(&r).is_empty(), "{}", tell(&bad(&r)));
    let stubborn = Case { defines: &["WAITS_FOR_THE_BUS"], ..CHAIN };
    assert_eq!(verdict(&stubborn.attacked(&only[..1]), only[0]), Verdict::Stuck);
}

/// A filter in front of the input is too slow for this speed: the level ends up in
/// between, and what the input sees there differs from chip to chip.
#[test]
fn a_level_that_nobody_guarantees() {
    let changes = &[
        ("rx -- rrx: Res(2.2k) -- link.P3", "rx -- FILTERED -- rrx: Res(4.7k) -- link.P3\n    FILTERED -- cfilter: Cap(1nF) -- GND"),
        ("    net GND ground", "    net GND ground\n    net FILTERED"),
    ];
    let r = Case { hardware: HEALTHY, changes, defines: &[] }.attacked(&["serial term at 460800 baud"]);
    let says = |f: &nihilo_ir::Diag| f.code == "R006" && f.message.contains("mcu.PD6");
    assert!(r.attacks[0].findings.iter().any(says), "{}", tell(&[&r.attacks[0]]));
}

/// When the supply goes the processor stops in the middle of what a sensor tells it, and
/// firmware that does not free the bus never gets on.
fn stops_while_it_reads(changes: &'static [(&'static str, &'static str)], cable: &str) {
    let cut = format!("power-loss {cable} stops mcu while it reads from 0x44");
    let device = |defines| Case { hardware: HEALTHY, changes, defines };
    assert_eq!(verdict(&device(&["NEEDS_A_FREE_BUS_AT_START"]).attacked(&[&cut]), &cut), Verdict::Stuck);
    let r = device(&[]).attacked(&[&cut]);
    assert!(bad(&r).is_empty(), "{}", tell(&bad(&r)));
}

/// With so small a resistor the terminal feeds the device through its input. That is too
/// little for the processor, but it keeps the sensor alive for as long as one likes.
#[test]
fn a_neighbour_that_feeds_the_device() {
    stops_while_it_reads(&[("rrx: Res(2.2k)", "rrx: Res(470)")], "host");
}

/// Without USB the other supply takes over. Only without both the processor stops.
#[test]
fn a_supply_that_takes_over() {
    let spare = &[
        ("use world/terminal", "use world/terminal\nuse world/bench-supply"),
        ("    link.P1 -- GND", "    link.P1 -- GND\n    link.P4 -- spare: Diode4148 -- VBUS"),
        (
            "        term.GND -- GND",
            "        term.GND -- GND\n        battery: BenchSupply\n        battery.P -- link.P4\n        battery.N -- GND",
        ),
    ];
    stops_while_it_reads(spare, "all cables out");
}

/// The terminal feeds the processor through its input until USB comes, and then the
/// capacitor at the reset pin is still being charged. Nobody could mend anything there.
#[test]
fn a_reset_that_rises_slowly() {
    let only = ["tolerance resistors high capacitors high chips high supply low", "miswire usb.j.CC1 to GND for 1s"];
    let r = Case { hardware: HEALTHY, changes: &[("rrx: Res(2.2k)", "rrx: Res(1k)")], defines: &[] }.attacked(&only);
    assert!(alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
}

#[test]
fn unknown_names_are_refused() {
    let (p, d) = lamp(&[]).compile();
    let options = nihilo_lab::RedteamOptions { seed: 1, only: vec!["esdd".into(), "supply power reversed".into()] };
    let mut w = nihilo_lab::Watch { progress: &mut |_| {}, cancel: &false.into() };
    let refused = nihilo_lab::redteam(&p, &d, &options, &mut w).unwrap_err();
    assert_eq!(refused.0.len(), 1);
    assert_eq!((refused.0[0].code.as_str(), refused.0[0].help.as_deref()), ("E040", Some("did you mean `esd`?")));
    assert_eq!(attack(&p, &d, &["supply power reversed"]).attacks.len(), 1);
}
