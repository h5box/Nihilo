//! A timer that a knob sets. The knob turns without an end and has no mark, so the device counts from where it stood when the
//! device started, and `turned` of the scenario counts from where it stood at first.

use crate::devices::{Case, HEALTHY, alarms, bad, tell};
use nihilo_ir::{AttackResult, Verdict};

macro_rules! with_knob {
    ($($story:literal),+) => {
        &[
            ("use switch/ts1187a\n", "use switch/ts1187a\nuse switch/ec11e\n"),
            (
                "    mcu.out(status) --",
                "    knob: Knob
    mcu.in(turn_a) -- knob.A
    mcu.in(turn_b) -- knob.B
    knob.C -- GND
    knob.FRAME -- GND
    V3V3 -- ra: Res(3.3k) -- knob.A
    V3V3 -- rb: Res(3.3k) -- knob.B
    mcu.out(status) --",
            ),
            $(("scenario work for 700ms {\n", $story)),+
        ]
    };
}

/// Two up, and then to the lowest: not where it began.
const KNOB: &[(&str, &str)] = with_knob!(
    "scenario work for 700ms {
    at 200ms set knob.turned 2
    expect term \"S=050\" by 400ms
    at 420ms set knob.turned -3
    expect term \"S=000\" by 700ms\n"
);

/// The same over so many detents and seconds that nobody waits for every place of the knob.
const FAR: &[(&str, &str)] = with_knob!(
    "scenario work for 4s {
    at 500ms set knob.turned 10
    expect term \"S=130\" by 1s
    at 1200ms set knob.turned -3
    expect term \"S=000\" by 2s\n"
);

const fn timer(defines: &'static [&'static str]) -> Case {
    Case { hardware: HEALTHY, changes: KNOB, defines }
}

fn single(case: &Case, attack: &str) -> AttackResult {
    let mut r = case.attacked(&[attack]);
    assert_eq!(r.attacks.len(), 1, "{attack}");
    r.attacks.swap_remove(0)
}

/// It starts again with thirty seconds while the knob stands somewhere else. Whoever turns it two up from there has fifty as ever.
#[test]
fn a_device_that_starts_again_counts_from_where_the_knob_stands() {
    let r = timer(&["SETS_A_TIME"]).attacked(&[
        "miswire usb.j.CC1 to GND for 1s",
        "power-loss host at rest for 1s",
        // Somebody turns it while it starts.
        "power-loss host 155.1ms after power-up for 500ms",
        "power-loss host while the bus is busy for 1s",
        "operator sw bounces for 20ms",
        "bus BUS_SDA low for 1s",
    ]);
    assert_eq!(r.attacks.len(), 6);
    assert!(bad(&r).is_empty() && alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
}

#[test]
#[ignore = "takes half a minute of computing"]
fn a_timer_with_a_knob_survives_everything() {
    let r = timer(&["SETS_A_TIME"]).attacked(&[]);
    assert!(r.attacks.len() > 100 && alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
}

/// From no place of the knob does this one do what it promises, and it is told as it was of a device without a knob.
#[test]
fn a_knob_that_nobody_reads_any_more_is_still_a_fault() {
    let a = single(&timer(&["SETS_A_TIME", "KNOB_NEEDS_A_GOOD_START"]), "supply host falls and rises slowly");
    let of = a.findings.iter().find(|f| f.code == "R004").unwrap_or_else(|| panic!("{}", tell(&[&a])));
    assert_eq!(a.verdict, Verdict::Stuck);
    assert!(of.message.contains("S=050") && of.message.contains("works again once the supply was gone"), "{}", of.message);
    assert!(!of.message.contains("T=23.0") && of.help.as_ref().unwrap().contains("assume nothing"), "{of:?}");
}

/// It did not start again, and nobody turned anything meanwhile: what it was set to is lost, and that is its own fault.
#[test]
fn a_setting_that_gets_lost_is_still_a_fault() {
    let a = single(&timer(&["SETS_A_TIME", "FORGETS_THE_TIME"]), "bus BUS_SDA low for 1ms");
    assert!(a.verdict == Verdict::Stuck && a.findings.iter().any(|f| f.code == "R004"), "{}", tell(&[&a]));
}

/// Where not every place was tried nobody knows whether it is stuck, so the advice is about the scenario. A place where the knob has been
/// is tried all the same.
#[test]
fn a_knob_that_is_turned_far() {
    const DEFINES: &[&str] = &["SETS_A_TIME", "KNOB_NEEDS_A_GOOD_START"];
    let far = |defines| Case { hardware: HEALTHY, changes: FAR, defines };
    let a = single(&far(DEFINES), "supply host falls and rises slowly");
    let of = a.findings.iter().find(|f| f.code == "R004").unwrap_or_else(|| panic!("{}", tell(&[&a])));
    let help = of.help.as_ref().unwrap();
    assert!(help.contains("`knob.turned`") && help.contains("first turn it") && !help.contains("watchdog"), "{help}");
    let r = far(&DEFINES[..1]).attacked(&["power-loss host at rest for 1s", "supply host falls and rises slowly"]);
    assert!(r.attacks.len() == 2 && alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
}
