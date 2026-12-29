//! Devices that lack something, or have more of it than usual.

use crate::devices::{Case, HEALTHY, LAMP, alarms, attack, bad, tell};
use nihilo_ir::{AttackResult, Diag, PassedOver, RedteamReport, Verdict};
use nihilo_lab::{RedteamOptions, Watch};
use nihilo_lang::{Project, compile};
use std::path::Path;
use std::sync::atomic::AtomicBool;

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
    assert_eq!(kinds(&r), ["supply", "power-loss", "temperature", "second-blow", "tolerance"]);
    assert!(r.attacks.iter().all(|a| !a.name.contains("reversed") && !a.name.contains("at 9V")));
}

/// The same lamp on a laboratory supply, on a power brick with a cable, and on a cell with leads: what is put in place of
/// the last two does to it what the first one does when somebody turns it. A battery has no tolerance and no ripple.
#[test]
fn a_supply_that_nobody_can_turn() {
    let seen = |changes, attacks: &[&str]| {
        let r = lamp(changes).attacked(attacks);
        assert!(r.attacks.iter().flat_map(|a| &a.findings).all(|f| f.code != "R007" && f.code != "R005"), "{}", tell(&bad(&r)));
        let losses = r.attacks.iter().filter(|a| a.category == "power-loss").count();
        let supply = r.attacks.into_iter().filter(|a| a.category == "supply").map(|a| (a.name, a.verdict)).collect::<Vec<_>>();
        (losses, supply)
    };
    let (losses, bench) = seen(&[], &["supply", "power-loss"]);
    assert!(losses > 5 && bench.len() > 20);
    let brick = &[("use world/bench-supply", "use world/adapter"), ("power: BenchSupply", "power: Adapter(5V, 1A)")];
    let (losses, brick) = seen(brick, &["supply", "power-loss", "stimulus"]);
    assert!(losses > 5);
    assert_eq!(brick, bench);
    let cell = &[("use world/bench-supply", "use world/battery-pack"), ("power: BenchSupply", "power: LithiumPack(cells: 1)")];
    let (losses, cell) = seen(cell, &["supply", "power-loss"]);
    assert!(losses > 5);
    // A cell of 4.2 V, as full as it is when the device meets it.
    assert_eq!(cell.iter().filter(|(name, _)| name == "supply power sags to 2.1V").count(), 1, "{cell:?}");
    assert!(cell.iter().all(|(name, _)| !name.contains("ripple") && !name.ends_with("at 4.41V")), "{cell:?}");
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
    assert_eq!((r.judged_by, r.passed_over), (None, vec![]));
}

/// A second terminal only writes down what the device says. What it sends reaches a free
/// contact of the plug, so nobody attacks the device through it.
#[test]
fn a_terminal_that_only_listens() {
    let changes = &[
        ("    link: Header4\n", "    net STUB\n    link: Header4\n    link.P4 -- STUB\n"),
        (
            "        term.TX -- link.P3\n",
            "        term.TX -- link.P3\n        tap: Terminal(115200baud)\n        tap.GND -- GND\n        tap.RX -- link.P2\n        tap.TX -- STUB\n",
        ),
    ];
    let r = Case { hardware: HEALTHY, changes, defines: &[] }.attacked(&["serial"]);
    let names: Vec<&str> = r.attacks.iter().map(|a| a.name.as_str()).collect();
    assert!(names.len() > 5 && names.iter().all(|n| n.starts_with("serial term ")), "{names:?}");
}

/// Whoever changes a promise so that a dead device keeps it hears that another scenario
/// judges now, and why.
#[test]
fn a_scenario_that_no_longer_judges() {
    const SHINE: &str = "    expect current dled 0.3mA..2mA from 50ms\n}";
    macro_rules! and_long {
        ($current:literal) => {
            &[(
                SHINE,
                concat!(
                    "    expect current dled 0.3mA..2mA from 50ms\n}\n\nscenario long for 300ms {\n    expect volts V3V3 3.2V..3.4V from 50ms\n",
                    "    expect volts VIN 3.5V..5V from 50ms\n    expect current dled ",
                    $current,
                    " from 50ms\n}"
                ),
            )]
        };
    }
    let judged = |changes| {
        let r = lamp(changes).attacked(&["supply power at 12V"]);
        (r.judged_by.unwrap(), r.passed_over)
    };
    assert_eq!(judged(&[]), ("shine".into(), vec![]));
    assert_eq!(judged(and_long!("0.3mA..2mA")), ("long".into(), vec![]));
    let over = PassedOver { scenario: "long".into(), kept_by_the_dead: vec!["expect current dled ..2mA from 50ms".into()] };
    assert_eq!(judged(and_long!("..2mA")), ("shine".into(), vec![over]));
}

/// It fails its own scenario, so attacks prove nothing about this promise.
#[test]
fn a_promise_that_is_broken_without_any_attack() {
    let r = Case { hardware: HEALTHY, changes: &[], defines: &["NO_DEBOUNCE"] }.attacked(&["operator sw bounces for 20ms"]);
    let codes: Vec<&str> = r.attacks[0].findings.iter().map(|f| f.code.as_str()).collect();
    assert_eq!((codes.as_slice(), r.attacks[0].verdict), (["R012"].as_slice(), Verdict::Unharmed), "{}", tell(&[&r.attacks[0]]));
    assert!(r.attacks[0].findings[0].message.contains("pulses"));
}

/// Who promises of a supply what the datasheet of its regulator says keeps that with every piece:
/// input and load are in those numbers already.
#[test]
fn a_promise_from_the_datasheet() {
    let r = lamp(&[("3.2V..3.4V from 50ms", "3.25V..3.35V from 50ms")]).attacked(&["tolerance"]);
    let of_chips = r.attacks.iter().filter(|a| a.name.contains("chips")).count();
    assert!(of_chips >= 8 && alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
}

/// It never says the same again, and it has gone on counting when the attack is over.
#[test]
fn a_device_that_counts() {
    let changes = &[("    expect term \"pong\"", "    expect term \"press 01\" by 650ms\n    expect term \"pong\"")];
    let r = Case { hardware: HEALTHY, changes, defines: &["COUNTS_PRESSES"] }.attacked(&["operator", "bus BUS_SDA low for 1s"]);
    assert!(r.attacks.len() > 5 && alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
}

/// The scenario that judges most attacks wants the light off, and another one shows how it
/// is switched on, and off again.
macro_rules! with_a_light {
    ($scenario:literal) => {
        &[
            ("    // Both edges between two measurements, when the firmware looks at the button.\n    at 465ms press sw for 75ms\n", ""),
            (
                "    expect pulses status 1..1\n}",
                concat!("    expect current dled ..1uA from 100ms\n}\n\nscenario light for 800ms {\n", $scenario, "}"),
            ),
        ]
    };
}

const ORDERED: &[(&str, &str)] = with_a_light!(
    "    at 100ms send term \"siren\\n\"
    at 500ms press sw for 75ms
    expect current dled 500uA.. from 200ms to 450ms
    expect current dled ..1uA from 600ms
"
);

const TIMES: &str = "serial term `siren` 40 times";
const RUN_ON: &str = "serial term `siren` 10 times without a line end";

/// A button, a word that the device understands and the weather put it into another mode,
/// which it leaves only when somebody presses the button. Its scenarios say so, thus nothing
/// is wrong.
#[test]
fn a_device_with_modes() {
    let quiet = |changes, defines, attacks: &[&str]| {
        let r = Case { hardware: HEALTHY, changes, defines }.attacked(attacks);
        assert_eq!(r.attacks.len(), attacks.len());
        assert!(alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
        r
    };
    let r = quiet(ORDERED, &["TAKES_ORDERS"], &[TIMES, RUN_ON, "serial term `siren` cut after 3"]);
    assert_eq!(verdict(&r, TIMES), Verdict::Recovered);
    let pressed = with_a_light!(
        "    at 100ms press sw for 75ms
    at 500ms press sw for 75ms
    expect current dled 500uA.. from 200ms to 450ms
    expect current dled ..1uA from 600ms
"
    );
    quiet(pressed, &["TOGGLES"], &["operator sw pressed for good", "operator sw hammered"]);
    let warmed = with_a_light!(
        "    at 100ms set env.temperature 50C
    at 400ms set env.temperature 23C
    at 500ms press sw for 75ms
    expect current dled 500uA.. from 200ms to 450ms
    expect current dled ..1uA from 600ms
"
    );
    quiet(warmed, &["HOLDS_THE_ALARM"], &["stimulus env.temperature at 125C", "stimulus env.temperature from end to end"]);
}

/// While one button is held down its second press by the scenario goes unnoticed, and the light is a step brighter than
/// before from then on. Two presses of that button alone bring it back, never one of each by turns.
#[test]
fn a_step_that_was_missed() {
    const LEVELS: &[(&str, &str); 2] = with_a_light!(
        "    judge
    at 300ms press sw for 75ms
    at 550ms press less for 75ms
    expect current dled ..1uA to 290ms
    expect current dled 500uA.. from 400ms to 540ms
    expect current dled ..1uA from 650ms
"
    );
    const BUTTON: &str = "mcu.in(button) -- sw: Button -- GND";
    const CHANGES: &[(&str, &str)] =
        &[LEVELS[0], LEVELS[1], (BUTTON, "mcu.in(button) -- sw: Button -- GND\n    mcu.in(darker) -- less: Button -- GND")];
    let attack = "operator less pressed for good";
    let r = Case { hardware: HEALTHY, changes: CHANGES, defines: &["BRIGHTER_AND_DARKER"] }.attacked(&[attack]);
    assert_eq!(verdict(&r, attack), Verdict::Recovered, "{}", tell(&[&r.attacks[0]]));
    assert!(alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
}

/// Nobody can end this mode, or only by pulling the plug. A device that nobody attacks does
/// the same once it was told so.
#[test]
fn a_mode_that_lasts() {
    let siren = with_a_light!("    at 100ms send term \"siren\\n\"\n    expect current dled 500uA.. from 200ms\n");
    let off = with_a_light!("    at 100ms send term \"off\\n\"\n    expect current dled ..1uA\n");
    let cases = [(siren, &["TAKES_ORDERS", "LIGHTS_FOR_A_MINUTE"][..], TIMES), (off, &["TAKES_ORDERS"], "serial term `off` 40 times")];
    for (changes, defines, attack) in cases {
        let r = Case { hardware: HEALTHY, changes, defines }.attacked(&[attack]);
        assert!(alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
        assert_eq!(verdict(&r, attack), Verdict::Recovered);
    }
}

/// The same words choke this one, which is no mode; and what no scenario tells anything of
/// may be one or not.
#[test]
fn no_mode_is_an_excuse() {
    let r = Case { hardware: HEALTHY, changes: ORDERED, defines: &["TAKES_ORDERS", "CHOKES_ON_ORDERS"] }.attacked(&[TIMES]);
    assert_eq!(r.attacks[0].verdict, Verdict::Stuck, "{}", tell(&[&r.attacks[0]]));
    let silent = with_a_light!("    at 500ms press sw for 75ms\n    expect current dled ..1uA from 600ms\n");
    let r = Case { hardware: HEALTHY, changes: silent, defines: &["TAKES_ORDERS"] }.attacked(&[TIMES]);
    let f = &r.attacks[0].findings[0];
    let told = f.help.as_ref().is_some_and(|h| h.contains("write a scenario"));
    assert!(r.attacks[0].verdict == Verdict::Stuck && f.code == "R004" && told, "{}", tell(&[&r.attacks[0]]));
}

/// One scenario begins with a held button and leaves it so, one lets it go, and one
/// presses it: each has to find what it needs.
#[test]
fn scenarios_that_know_nothing_of_each_other() {
    let changes = &[
        ("at 465ms press sw for 75ms", "at 465ms set sw.pressed 1\n    at 540ms set sw.pressed 0"),
        (
            "    expect pulses status 1..1\n}",
            "    expect current dled 5uA.. from 450ms to 600ms
}

scenario held for 700ms {
    at 0s set sw.pressed 1
    expect current env 1uA.. from 100ms to 600ms
    expect pulses status 0..1
}

scenario flash for 700ms {
    at 465ms press sw for 75ms
    expect pulses status 1..1
}",
        ),
    ];
    let r = Case { hardware: HEALTHY, changes, defines: &[] }.attacked(&["bus BUS_SDA low for 1s"]);
    assert!(alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
}

/// The scenario that judges most attacks does not look at the light. The one that does
/// begins while the button is still held by the one before.
#[test]
fn who_misses_something_is_named() {
    let changes = &[(
        "    expect pulses status 1..1\n}",
        "}

scenario held for 700ms {
    at 0s set sw.pressed 1
    expect current env 1uA.. from 100ms to 600ms
}

scenario flash for 700ms {
    at 465ms press sw for 75ms
    expect pulses status 1..1
}",
    )];
    let r = Case { hardware: HEALTHY, changes, defines: &["FORGETS_THE_LIGHT"] }.attacked(&["bus BUS_SDA low for 1s"]);
    let named = |f: &nihilo_ir::Diag| f.code == "R004" && f.message.contains("`flash` misses");
    assert_eq!(r.attacks[0].verdict, Verdict::Stuck, "{}", tell(&[&r.attacks[0]]));
    assert!(r.attacks[0].findings.iter().any(named), "{}", tell(&[&r.attacks[0]]));
}

/// What the device says of the weather is another thing at the ends of the range. Only
/// its designer knows whether that is right, so it is told and does no harm.
#[test]
fn a_device_that_judges_what_it_measures() {
    let at = |temperature: &str| format!("stimulus env.temperature {temperature}");
    let device = |changes| Case { hardware: HEALTHY, changes, defines: &["JUDGES_THE_WEATHER"] };
    let r =
        device(&[("    expect term \"pong\"", "    expect term \"fine\" by 600ms\n    expect term \"pong\"")]).attacked(&[&at("at 125C")]);
    let codes: Vec<&str> = r.attacks[0].findings.iter().map(|f| f.code.as_str()).collect();
    assert_eq!((codes.as_slice(), r.attacks[0].verdict), (["R014", "R023"].as_slice(), Verdict::Unharmed), "{}", tell(&[&r.attacks[0]]));
    assert!(r.attacks[0].findings[0].message.contains("says `hot`"), "{}", tell(&[&r.attacks[0]]));
    // And whoever reads the list of attacks reads it there, too: it is all that is new.
    let words: Vec<_> = r.attacks[0].words.iter().map(|w| (w.by.as_str(), w.new.join(","), w.last.is_empty())).collect();
    assert_eq!(words, [("term", "hot".to_string(), false)]);
    // Here the scenario itself makes it hot, which the attack undoes.
    let warmed = &[
        ("    expect term \"pong\"", "    at 200ms set env.temperature 50C\n    expect term \"hot\" by 500ms\n    expect term \"pong\""),
        ("    expect term \"T=23.0\" by 600ms\n", ""),
    ];
    let r = device(warmed).attacked(&[&at("at -40C"), &at("at 125C")]);
    assert!(
        r.attacks.iter().all(|a| a.verdict == Verdict::Unharmed && a.findings.iter().all(|f| f.code == "R023")),
        "{}",
        tell(&[&r.attacks[0], &r.attacks[1]])
    );
}

/// The usual scenario never hears it cry in the heat. Another one makes it hot and expects
/// something else of it, which is enough to see that it cries on purpose. An error at the
/// end of the range stays one.
#[test]
fn a_scenario_shows_what_the_weather_does() {
    const HOT: &[(&str, &str)] = &[(
        "    expect term never \"ERR\"\n    expect pulses status 1..1\n}",
        "    expect term never \"ERR\"\n    expect term never \"hot\"\n    expect pulses status 1..1\n}

scenario heat for 700ms {
    at 0s set env.temperature 50C
    expect term \"T=50.0\" by 600ms
}",
    )];
    let at_the_end = |changes, defines| Case { hardware: HEALTHY, changes, defines }.attacked(&["stimulus env.temperature at 125C"]);
    let r = at_the_end(HOT, &["JUDGES_THE_WEATHER"]);
    assert!(alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
    let r = at_the_end(HOT, &["HAS_NO_WORD_FOR_HOT"]);
    let f = &r.attacks[0].findings[0];
    let told = f.help.as_ref().is_some_and(|h| h.contains("write a scenario that sets `env.temperature` so far"));
    assert!(f.code == "R005" && f.message.contains("ERR") && told, "{}", tell(&[&r.attacks[0]]));
}

/// What pulls at a shaft is not how one motor differs from the next: only the story says how much hangs there.
#[test]
fn what_hangs_on_a_motor() {
    let r = lamp(&[
        ("use power/ap2112k\n", "use power/ap2112k\nuse lab/contact\n"),
        ("    net GND ground\n", "    net GND ground\n    V3V3 -- winch: Winch -- GND\n"),
        ("    expect volts V3V3", "    expect current winch -100uA..100uA from 100ms\n    expect volts V3V3"),
    ])
    .attacked(&["stimulus winch.weight at 1", "tolerance resistors high capacitors high chips high supply high"]);
    assert_eq!(r.attacks.len(), 2);
    assert!(r.attacks.iter().all(|a| a.verdict == Verdict::Unharmed), "{}", tell(&r.attacks.iter().collect::<Vec<_>>()));
}

/// Every piece of the device differs from the usual one, and one of them is enough.
#[test]
fn the_piece_to_blame_is_named() {
    let corner = "tolerance resistors high capacitors high chips high supply high";
    let r = Case { hardware: HEALTHY, changes: &[], defines: &["TIGHT_WATCHDOG"] }.attacked(&[corner]);
    let f = r.attacks[0].findings.iter().find(|f| f.code == "R005").unwrap();
    let help = f.help.as_deref().unwrap_or_default();
    assert!(help.starts_with("`mcu.slow-clock` at 150kHz is enough for this (low-speed oscillator"), "{help}");
    assert_eq!(f.data["enough"], serde_json::json!(["`mcu.slow-clock` at 150kHz"]));
}

/// The sweep takes longer than the scenario, which must not put the air back meanwhile.
#[test]
fn a_sweep_reaches_the_end() {
    let sweep = "stimulus env.temperature from end to end";
    let r = Case { hardware: HEALTHY, changes: &[], defines: &["HAS_NO_WORD_FOR_HOT"] }.attacked(&[sweep]);
    assert!(r.attacks[0].findings.iter().any(|f| f.code == "R005" && f.message.contains("ERR")), "{}", tell(&[&r.attacks[0]]));
}

/// A scenario that pulls the plug would free a device that is stuck. In the field nobody
/// does that.
#[test]
fn a_scenario_that_pulls_the_plug() {
    const PULL: (&str, &str) = ("    ambient 23C", "    ambient 23C\n    at 10ms set host.connected 0\n    at 60ms set host.connected 1");
    const START: (&str, &str) = ("    expect term \"pong\"", "    expect volts VBUS ..1V from 160ms to 180ms\n    expect term \"pong\"");
    let r = Case { hardware: HEALTHY, changes: &[PULL], defines: &["GIVES_UP"] }.attacked(&["bus BUS_SDA low for 1s"]);
    assert_eq!(r.attacks[0].verdict, Verdict::Stuck, "{}", tell(&[&r.attacks[0]]));
    // What it promises of a start does not come without it. That is told, and nobody's fault.
    let r = Case { hardware: HEALTHY, changes: &[PULL, START], defines: &[] }.attacked(&["bus BUS_SDA low for 1ms"]);
    let f = &r.attacks[0].findings;
    assert_eq!((f.len(), f[0].code.as_str(), f[0].severity), (1, "R012", nihilo_ir::Severity::Note), "{}", tell(&[&r.attacks[0]]));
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

/// What a device hangs on outside of a laboratory: a brick with a cable, and cells. The brick is given other
/// voltages and begins at the one it was bought for. The voltage of cells is that of their charge, which is a
/// stimulus; they are plugged in and put in the wrong way round like any other source.
#[test]
fn supplies_from_a_shop() {
    let fed = |part: &str| {
        let used = format!("use world/{part}");
        let of = match part {
            "adapter" => "power: Adapter(5V)",
            "battery-pack" => "power: LithiumPack(cells: 1)",
            _ => "power: AaaCells(cells: 3)",
        };
        let changes = [
            ("use world/bench-supply", used.leak() as &str),
            ("power: BenchSupply", of),
            ("net VIN 5V", "net VIN 5V\n    net PLUG 4.5V"),
            ("plug.P2 -- rin", "plug.P2 -- PLUG -- rin"),
        ];
        lamp(Box::leak(Box::new(changes))).attacked(&["supply"])
    };
    for part in ["adapter", "battery-pack", "aaa-cells"] {
        let r = fed(part);
        let names: Vec<&str> = r.attacks.iter().map(|a| a.name.as_str()).collect();
        let has = |what: &str| names.iter().any(|n| n.contains(what));
        assert!(r.attacks.iter().flat_map(|a| &a.findings).all(|f| f.code != "R007"), "{part}: {}", tell(&bad(&r)));
        assert!(has("plugged in under voltage") && has("reversed") && has("of cable"), "{part}: {names:?}");
        assert_eq!(has("sags to 2.5V") && has("at 9V") && has("falls and rises slowly"), part == "adapter", "{part}: {names:?}");
    }
}

/// A cell that is ordered with the device is no piece of it that comes out empty or the wrong way round: people empty
/// it, take it out and turn it round, and afterwards the device has to work again.
#[test]
fn a_cell_that_comes_with_the_device() {
    const HARDWARE: &str = "use passive\nuse battery/cells\n
device Lantern {
    net BAT 3.6V
    net GND ground
    cell: Lp503035
    cell.PLUS -- BAT
    cell.MINUS -- GND
    BAT -- r: Res(10k) -- GND
}

scenario rest for 100ms {
    expect volts BAT 4.1V..4.21V from 20ms
}
";
    for part in ["Lp503035", "Inr18650P30b"] {
        let changes = Box::leak(Box::new([("Lp503035", part)]));
        let r = Case { hardware: HARDWARE, changes, defines: &[] }.attacked(&["tolerance", "stimulus"]);
        let names: Vec<&str> = r.attacks.iter().map(|a| a.name.as_str()).collect();
        assert!(names.contains(&"stimulus cell.charge at 0") && names.contains(&"stimulus cell.connected at 0"), "{names:?}");
        assert!(bad(&r).is_empty(), "{part}: {}", tell(&bad(&r)));
    }
}

/// One that is soldered to the board is emptied by people as well, and whoever solders it may exchange its wires. No good
/// piece is made like that.
#[test]
fn a_cell_that_is_soldered_to_the_board() {
    let board = "use passive\nuse my/cell\n
device Lantern {
    net BAT 3.7V
    net GND ground
    cell: Lp803448
    cell.PLUS -- BAT
    cell.MINUS -- GND
    BAT -- r: Res(10k) -- GND
}

scenario rest for 100ms {
    expect volts BAT 3.2V..4.21V from 20ms
}
";
    let mut p = Project::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/blind/hand-warmer")).unwrap();
    p.root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("soldered");
    p.manifest.device.firmware = Vec::new();
    p.overlay.insert(p.manifest.device.hardware.clone(), board.into());
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let r = attack(&p, &d, &["tolerance", "stimulus", "supply cell reversed"]);
    let names: Vec<&str> = r.attacks.iter().map(|a| a.name.as_str()).collect();
    assert!(names.contains(&"stimulus cell.charge at 20m") && names.contains(&"supply cell reversed"), "{names:?}");
    assert!(bad(&r).is_empty(), "{}", tell(&bad(&r)));
}

/// 27 mJ go through a small resistor once, when a large capacitor behind it gets full. While its clock began anew a device was watched for no
/// more than its first 50 ms, and what flowed then was taken for what flows all day: 0.5 W in a resistor for 0.1 W.
/// Damage is looked at closely where a quick look finds something near its limit, as the volts of that capacitor.
#[test]
fn a_clock_that_begins_anew_is_watched_for_the_whole_scenario() {
    const LARGE: &[(&str, &str)] = &[
        ("    // Sparks end", "    link.P4 -- rslow: Res(10) -- SLOW -- big: Tank -- GND\n    // Sparks end"),
        ("    net GND ground\n", "    net GND ground\n    net SLOW\n"),
        ("use passive\n", "use passive\nuse lab/contact\nuse world/bench-supply\n"),
        (
            "        host: UsbHost\n",
            "        host: UsbHost\n        power: BenchSupply\n        power.P -- link.P4\n        power.N -- GND\n",
        ),
    ];
    let r = Case { changes: LARGE, ..Case::healthy() }.attacked(&["clock wrap"]);
    assert_eq!(r.attacks.len(), 1);
    assert!(r.attacks[0].findings.iter().all(|f| f.code != "R003"), "{}", tell(&bad(&r)));
}

/// A cell says itself what becomes of it when it is put in the wrong way round: two of them in a row turn their voltage
/// round, and a coin in its holder touches both contacts with its case and gives nothing.
#[test]
fn a_cell_that_knows_what_it_is_when_turned() {
    let r = |used: &str, cell: &str| {
        let hardware = format!(
            "use passive\nuse logic/gate\n{used}\n
device Small {{
    net BAT 3V
    net OUT
    net GND ground
    g: Inverter
    g.VCC -- BAT
    g.GND -- GND
    g.A -- GND
    g.Y -- OUT -- r: Res(10k) -- GND
    {cell}
}}

scenario works for 100ms {{
    expect volts OUT 2.8V..3.1V from 20ms
}}
"
        );
        Case { hardware: hardware.leak(), changes: &[], defines: &[] }.attacked(&["supply cell reversed", "stimulus"])
    };
    let coin = r(
        "use battery/cells\nuse battery/coin-holder",
        "h: CoinHolder\nh.PLUS -- BAT\nh.MINUS -- GND\ncell: Cr2032\ncell.PLUS -- BAT\ncell.MINUS -- GND",
    );
    assert!(coin.attacks.iter().any(|a| a.name == "supply cell reversed"));
    assert!(coin.attacks.iter().all(|a| !a.name.contains("cell.turned")), "once is enough");
    assert!(bad(&coin).is_empty(), "{}", tell(&bad(&coin)));
    let row = r(
        "use world/aaa-cells\nuse battery/aaa-holder",
        "h: AaaHolder2\nh.PLUS -- BAT\nh.MINUS -- GND\nharness {\ncell: AaaCells(2)\ncell.P -- BAT\ncell.N -- GND\n}",
    );
    let hurt = bad(&row);
    assert!(hurt.iter().any(|a| a.name == "supply cell reversed" && tell(&[a]).contains("R003")), "{}", tell(&hurt));
}

/// The scenario begins without cells and shows how they are put in. After an attack they are in, and nobody has taken
/// them out for good.
#[test]
fn a_scenario_that_puts_the_cells_in() {
    const HARDWARE: &str = "use passive\nuse world/aaa-cells\n
device Lantern {
    net BAT 4.5V
    net GND ground
    BAT -- r: Res(10k) -- GND
    harness {
        cells: AaaCells(3)
        cells.P -- BAT
        cells.N -- GND
    }
}

scenario handled for 100ms {
    set cells.connected 0
    at 20ms set cells.connected 1
    expect volts BAT 4.4V..4.6V from 40ms
}
";
    let r = Case { hardware: HARDWARE, changes: &[], defines: &[] }.attacked(&["stimulus"]);
    let names: Vec<&str> = r.attacks.iter().map(|a| a.name.as_str()).collect();
    for name in ["stimulus cells.connected at 0", "stimulus cells.turned at 1", "stimulus cells.charge at 0"] {
        assert!(names.contains(&name), "{names:?}");
    }
    assert!(bad(&r).is_empty(), "{}", tell(&bad(&r)));
}

/// A charger from which a device asks for 12 V. It is given at the edges of what the standard allows, sags and goes, and
/// nobody puts a source of 5 V with a ripple in its place.
#[test]
fn a_charger_that_was_talked_into_twelve_volts() {
    const HARDWARE: &str = "use passive\nuse power/ch224a\nuse world/pd-charger\n
device Trigger {
    net VBUS 12V
    net CC1
    net CC2
    net CFG1
    net GND ground
    u: Ch224a
    u.GND -- GND
    u.VHV -- VBUS
    u.VBUS -- VBUS
    u.CC1 -- CC1
    u.CC2 -- CC2
    u.CFG1 -- CFG1
    CFG1 -- set: Res(24k) -- GND
    VBUS -- c1: Cap(1uF, volts: 50V) -- GND
    VBUS -- load: Res(10k) -- GND
    harness {
        host: PdCharger(65W)
        host.VBUS -- VBUS
        host.GND -- GND
        host.CC1 -- CC1
        host.CC2 -- CC2
    }
}

scenario twelve for 900ms {
    expect volts VBUS 11.3V..12.7V from 700ms
}
";
    let r = Case { hardware: HARDWARE, changes: &[], defines: &[] }.attacked(&["supply", "stimulus"]);
    let names: Vec<&str> = r.attacks.iter().map(|a| a.name.as_str()).collect();
    let has = |what: &str| names.iter().any(|n| n.contains(what));
    assert!(has("at 4.75V") && has("at 5.5V") && has("sags to 2.5V") && has("falls and rises slowly"), "{names:?}");
    assert!(!has("ripple") && has("host.speaks at 0") && has("host.flipped at 1"), "{names:?}");
    assert!(bad(&r).is_empty(), "{}", tell(&bad(&r)));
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

/// A load that takes its current from the net of the supply hangs at another connector. When
/// the supply is pulled it stays there, and nothing comes back through it and the diode that
/// protects its switch. The regulator takes nothing once its enable has fallen with the supply, so a resistor empties it.
#[test]
fn a_load_beside_the_supply() {
    let loaded = lamp(&[
        ("use world/bench-supply", "use world/bench-supply\nuse world/bench-load\nuse connector/header"),
        (
            "plug.P2 -- rin: Res(22) -- din: Diode4148 -- VIN",
            "plug.P2 -- VIN\n    VIN -- drain: Res(10k) -- GND\n    out: Header4\n    out.P1 -- VIN\n    out.P2 -- dfly: Diode4148 -- VIN",
        ),
        ("power.N -- GND", "power.N -- GND\n        load: BenchLoad\n        out.P1 -- load -- out.P2"),
        ("scenario shine for 200ms {", "scenario shine for 200ms {\n    at 0s set load.amps 20mA"),
    ]);
    let (_, d) = loaded.compile();
    let cut = "power-loss power at rest for 1s";
    let r = loaded.attacked(&[cut]);
    let vin = d.net_by_name("VIN").unwrap();
    let wave = r.attacks[0].waves.iter().find(|w| w.net == vin).unwrap();
    let least = wave.points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    assert!(least < 0.5, "{least} V without a supply");
    assert_eq!(verdict(&r, cut), Verdict::Recovered);
}

/// Fed by a cell. Its voltage is what the attack changes, so what the device says of that
/// is worth a note and no more, and half of it is half of what it gets. The temperature is
/// another matter.
#[test]
fn a_device_that_says_its_supply() {
    const CELL: [(&str, &str); 4] = [
        ("use world/usb-host", "use world/bench-supply"),
        (
            "        host: UsbHost\n        host.cable -- usb.cable",
            "        cell: BenchSupply\n        cell.P -- link.P4\n        cell.N -- GND",
        ),
        ("    link.P1 -- GND", "    link.P1 -- GND\n    link.P4 -- V3V3"),
        ("    ambient 23C", "    ambient 23C\n    at 0s set cell.volts 3.4V"),
    ];
    const SAYS: &[(&str, &str)] = &[
        CELL[0],
        CELL[1],
        CELL[2],
        CELL[3],
        ("    net GND ground\n", "    net GND ground\n    net HALF\n    V3V3 -- ra: Res(10k) -- HALF -- rb: Res(10k) -- GND\n"),
        ("volts V3V3 3.2V..3.4V from 300ms", "volts V3V3 3.35V..3.45V from 300ms\n    expect volts HALF 1.67V..1.73V from 300ms"),
        ("    expect term \"pong\"", "    expect term \"U=3.4\" by 600ms\n    expect term \"pong\""),
    ];
    const HEARS: &[(&str, &str)] = &[CELL[0], CELL[1], CELL[2], CELL[3], ("volts V3V3 3.2V..3.4V", "volts V3V3 3.2V..3.6V")];
    let high = "supply cell at 3.57V";
    let r = Case { hardware: HEALTHY, changes: SAYS, defines: &["SAYS_ITS_SUPPLY"] }.attacked(&["supply cell at 3.23V", high, "tolerance"]);
    assert!(r.attacks.len() > 30 && alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
    let noted = |f: &nihilo_ir::Diag| f.code == "R014" && f.message.contains("the device says `U=3.");
    assert!(r.attacks.iter().flat_map(|a| &a.findings).any(noted), "nobody hears that it says something else");
    let r = Case { hardware: HEALTHY, changes: HEARS, defines: &["MEASURES_WITH_ITS_SUPPLY"] }.attacked(&[high]);
    let f = r.attacks[0].findings.iter().find(|f| f.code == "R005").unwrap_or_else(|| panic!("{}", tell(&[&r.attacks[0]])));
    assert!(f.message.contains("T=23.0"), "{}", tell(&[&r.attacks[0]]));
}

/// A level switch that says "empty" all the time, and a start button that is never let go.
/// The one device pumps, the other does not start a second time, and both are right.
#[test]
fn what_the_world_outside_says() {
    const LEVEL: &[(&str, &str)] = &[
        ("use world/terminal", "use world/terminal\nuse lab/contact"),
        ("sw: Button -- GND", "link.P4"),
        ("        term.GND -- GND", "        term.GND -- GND\n        link.P4 -- full: Contact -- GND"),
        ("    // Both edges between two measurements, when the firmware looks at the button.\n    at 465ms press sw for 75ms\n", ""),
        ("    expect pulses status 1..1\n", "    expect current dled 500uA.. from 300ms\n"),
    ];
    let r = Case { hardware: HEALTHY, changes: LEVEL, defines: &["FILLS_A_TANK"] }.attacked(&["stimulus full.closed at 1"]);
    assert!(alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
    const START: &[(&str, &str)] = &[
        LEVEL[0],
        LEVEL[1],
        ("        term.GND -- GND", "        term.GND -- GND\n        link.P4 -- start: Contact -- GND"),
        ("    at 465ms press sw for 75ms\n", PRESSES),
        (
            "    expect pulses status 1..1\n",
            "    expect current dled ..1uA from 200ms to 250ms\n    expect current dled 500uA.. from 350ms to 450ms\n",
        ),
    ];
    const PRESSES: &str = "    at 260ms set start.closed 1\n    at 335ms set start.closed 0\n    at 465ms set start.closed 1\n    at 540ms set start.closed 0\n";
    let r = Case { hardware: HEALTHY, changes: START, defines: &["TOGGLES"] }.attacked(&["stimulus start.closed at 1"]);
    assert!(alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
}

/// Who holds the shaft of a motor does something to the device; it is no piece of the motor that differs from the
/// others. The current may be another one meanwhile, and what the device promises holds again afterwards.
#[test]
fn a_shaft_that_somebody_holds() {
    const HELD: &[(&str, &str)] = &[
        ("use world/bench-supply", "use world/bench-supply\nuse lab/fan"),
        ("    net GND ground", "    net GND ground\n    net TURNS"),
        ("    harness {", "    V3V3 -- rfan: Res(22) -- TURNS -- fan: Fan -- GND\n\n    harness {"),
        ("    expect current dled 0.3mA..2mA from 50ms\n", "    expect volts TURNS 3.1V..3.3V from 50ms\n"),
    ];
    let r = Case { hardware: LAMP, changes: HELD, defines: &[] }.attacked(&["stimulus fan.held at 1"]);
    assert_eq!(r.attacks.len(), 1);
    assert!(alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
}

/// A wire of 24 V may end up on any contact for wires, but in a USB socket nothing carries more
/// than the plug of a USB cable does.
#[test]
fn no_wire_fits_a_usb_socket() {
    let changes = &[
        ("use world/terminal", "use world/terminal\nuse world/bench-supply"),
        (
            "    net GND ground\n",
            "    net GND ground\n    net LOAD 24V\n    far: Header4\n    far.P1 -- LOAD\n    LOAD -- rfar: Res(10k) -- GND\n",
        ),
        (
            "        term.GND -- GND",
            "        term.GND -- GND\n        bench: BenchSupply\n        bench.P -- far.P1\n        bench.N -- GND",
        ),
        ("    ambient 23C\n", "    ambient 23C\n    set bench.volts 24V\n"),
    ];
    let r = Case { hardware: HEALTHY, changes, defines: &[] }.attacked(&["miswire"]);
    let tried = |name: &str| r.attacks.iter().any(|a| a.name.starts_with(name));
    assert!(tried("miswire link.P2 to LOAD (24V)") && tried("miswire usb.j.CC1 to VBUS (5V)"));
    assert!(!tried("miswire usb.j.CC1 to LOAD"), "{}", tell(&r.attacks.iter().collect::<Vec<_>>()));
}

/// Two presses in the scenario, and one of them falls into the time without supply. Then the
/// light is one press behind until somebody presses once more.
#[test]
fn a_press_that_nobody_saw() {
    let changes = &[
        ("scenario work for 700ms {", "scenario work for 1500ms {"),
        ("    at 465ms press sw for 75ms\n", "    at 465ms press sw for 75ms\n    at 1200ms press sw for 75ms\n"),
        (
            "    expect pulses status 1..1\n",
            "    expect current dled 500uA.. from 600ms to 1100ms\n    expect current dled ..1uA from 1300ms\n",
        ),
    ];
    let cut = "power-loss host at rest for 1s";
    let r = Case { hardware: HEALTHY, changes, defines: &["TOGGLES"] }.attacked(&[cut]);
    assert_eq!(verdict(&r, cut), Verdict::Recovered, "{}", tell(&[&r.attacks[0]]));
    assert!(alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
}

/// One press switches on, the next one off: played twice, its only scenario fails. It can be
/// judged all the same, and a firmware that takes a bouncing contact for two presses is found.
#[test]
fn a_button_that_toggles() {
    let changes = &[
        ("    at 400ms send term \"ping\\n\"\n", ""),
        ("    expect term \"pong\" by 500ms\n    expect term \"T=23.0\" by 600ms\n    expect term never \"ERR\"\n", ""),
        ("    expect pulses status 1..1\n", "    expect current dled ..1uA to 460ms\n    expect current dled 500uA.. from 600ms\n"),
    ];
    let r = Case { hardware: HEALTHY, changes, defines: &["TOGGLES"] }.attacked(&[]);
    assert_eq!(r.judged_by.as_deref(), Some("work"));
    assert!(alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
    let r = Case { hardware: HEALTHY, changes, defines: &["TOGGLES", "NO_DEBOUNCE"] }.attacked(&["operator sw bounces for 20ms"]);
    assert!(!bad(&r).is_empty(), "{}", tell(&r.attacks.iter().collect::<Vec<_>>()));
}

/// A filter in front of the input is too slow for this speed: the level ends up in
/// between, and what the input sees there differs from chip to chip.
#[test]
fn a_level_that_nobody_guarantees() {
    let changes = &[
        ("rx -- rrx: Res(4.7k) -- link.P3", "rx -- FILTERED -- rrx: Res(4.7k) -- link.P3\n    FILTERED -- cfilter: Cap(1nF) -- GND"),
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
/// little for the processor, and for a USB source to stay off, but it keeps the sensor
/// alive for as long as one likes.
#[test]
fn a_neighbour_that_feeds_the_device() {
    stops_while_it_reads(&[("rrx: Res(4.7k)", "rrx: Res(470)"), ("rbleed: Res(3.3k)", "rbleed: Res(330)")], "host");
}

/// Without the first supply the other takes over. Only without both the processor stops.
/// None of them is a USB source: that would stay off while the other holds VBUS.
#[test]
fn a_supply_that_takes_over() {
    let spare = &[
        ("use world/usb-host", "use world/bench-supply"),
        (
            "        host: UsbHost\n        host.cable -- usb.cable",
            "        host: BenchSupply\n        host.P -- VBUS\n        host.N -- GND",
        ),
        ("    link.P1 -- GND", "    link.P1 -- GND\n    link.P4 -- spare: Diode4148 -- VBUS"),
        (
            "        term.GND -- GND",
            "        term.GND -- GND\n        battery: BenchSupply\n        battery.P -- link.P4\n        battery.N -- GND",
        ),
    ];
    stops_while_it_reads(spare, "all cables out");
}

/// The terminal feeds the device through its input until USB comes, and then the capacitor
/// at the reset pin is still being charged. Nobody could mend anything there.
#[test]
fn a_reset_that_rises_slowly() {
    let only = ["tolerance resistors high capacitors high chips high supply low", "miswire usb.j.CC1 to GND for 1s"];
    let r =
        Case { hardware: HEALTHY, changes: &[("rrx: Res(4.7k)", "rrx: Res(1k)"), ("rbleed: Res(3.3k)", "rbleed: Res(470)")], defines: &[] }
            .attacked(&only);
    assert!(alarms(&r).is_empty(), "{}", tell(&alarms(&r)));
}

/// Its scenario is over sooner than most attacks. With the least that the supply may give
/// it breaks a promise, however short the look at it is.
#[test]
fn a_scenario_of_a_few_milliseconds() {
    const CURRENT: &str = "expect current dled 0.3mA..2mA from 50ms";
    let at_the_least = |changes| {
        let r = lamp(changes).attacked(&["supply"]);
        let owed = |a: &&nihilo_ir::AttackResult| a.tolerated == Verdict::Unharmed && a.name.starts_with("supply power at 4");
        let a = r.attacks.iter().find(owed).expect("the least that the supply may give");
        (a.verdict, a.findings.iter().map(|f| f.code.clone()).collect::<Vec<_>>())
    };
    let long = at_the_least(&[(CURRENT, "expect volts VIN 4.2V..5V from 50ms")]);
    assert_eq!(long, (Verdict::Recovered, vec!["R005".to_string()]));
    let short =
        &[(CURRENT, "expect volts VIN 4.2V..5V from 5ms"), ("for 200ms", "for 12ms"), ("3.2V..3.4V from 50ms", "3.2V..3.4V from 5ms")];
    assert_eq!(at_the_least(short), long);
}

/// It gives up on its sensor and switches something on that asks too much of the pin, long
/// after the attack is over.
#[test]
fn damage_that_comes_later() {
    let changes = &[("    link: Header4", "    mcu.out(heater) -- rheat: Res(22) -- GND\n\n    link: Header4")];
    let only = "bus BUS_SDA low for 1s";
    let damage = |defines| {
        let r = Case { hardware: HEALTHY, changes, defines }.attacked(&[only]);
        (r.attacks[0].verdict, tell(&[&r.attacks[0]]))
    };
    let (verdict, why) = damage(&[]);
    assert_eq!(verdict, Verdict::Recovered, "{why}");
    let (verdict, why) = damage(&["HEATS_AFTER_ERRORS"]);
    assert!(verdict == Verdict::Damaged && why.contains("mcu"), "{why}");
}

/// A number that is a yes or a no has no last digit to be off by.
#[test]
fn a_flag_is_no_measurement() {
    let changes = &[("    expect term \"pong\"", "    expect term \"sensor=1\" by 600ms\n    expect term \"pong\"")];
    let r = Case { hardware: HEALTHY, changes, defines: &["SAYS_WHETHER_IT_MEASURES", "FORGETS_THE_SENSOR"] }
        .attacked(&["bus BUS_SDA low for 1s"]);
    assert_eq!(r.attacks[0].verdict, Verdict::Stuck, "{}", tell(&[&r.attacks[0]]));
}

/// Another seed makes other random attacks, so the command that repeats one names it.
#[test]
fn the_command_names_the_seed() {
    let (p, d) = lamp(&[]).compile();
    let command = |seed| {
        let options = nihilo_lab::RedteamOptions { seed, only: vec!["supply power reversed".into()] };
        let mut w = nihilo_lab::Watch { progress: &mut |_| {}, cancel: &false.into() };
        nihilo_lab::redteam(&p, &d, &options, &mut w).unwrap().attacks[0].reproduce.clone()
    };
    assert_eq!(command(1), "nihilo redteam 'supply power reversed'");
    assert_eq!(command(7), "nihilo redteam 'supply power reversed' --seed 7");
}

#[test]
fn unknown_names_are_refused() {
    let (p, d) = lamp(&[]).compile();
    let options = nihilo_lab::RedteamOptions { seed: 1, only: vec!["esdd".into(), "supply power reversed".into()] };
    let mut w = nihilo_lab::Watch { progress: &mut |_| {}, cancel: &false.into() };
    let refused = nihilo_lab::redteam(&p, &d, &options, &mut w).unwrap_err();
    assert_eq!(refused.0.len(), 1);
    let help = "did you mean `esd`? kinds of attacks: first, supply, esd, miswire, bus, serial, power-loss, temperature, operator, \
                second-blow, tolerance, stimulus, clock, mad; `nihilo redteam --list` names every single one";
    assert_eq!((refused.0[0].code.as_str(), refused.0[0].help.as_deref()), ("E040", Some(help)));
    assert_eq!(attack(&p, &d, &["supply power reversed"]).attacks.len(), 1);
}

/// One spark for each contact, and one wire that slips from each to the next one: with no more
/// than that a board of twenty contacts is asked in a minute.
#[test]
fn the_cheap_ones_that_kill() {
    let changes = &[
        ("use passive\n", "use passive\nuse diode/smf5v0a\n"),
        ("    ldo: Ap2112k33", "    plug.P3 -- tap: Smf5v0a -- GND\n    plug.P3 -- rtap: Res(10k) -- V3V3\n    ldo: Ap2112k33"),
    ];
    let r = lamp(changes).attacked(&["first"]);
    let names: Vec<&str> = r.attacks.iter().map(|a| a.name.as_str()).collect();
    // P4 leads nowhere, P1 is ground. P3 lies beside the 5 V of P2, and not beside ground.
    let all = ["supply power reversed", "esd +8kV on plug.P2 at rest", "esd +8kV on plug.P3 at rest", "miswire plug.P3 to VIN (5V) for 1s"];
    assert_eq!(names, all);
}

/// No contact that anybody touches, and none that a plug slips off: the two wires are soldered to the board. That nothing did harm
/// is no wonder then, and whoever asked by name has to hear it. What there is besides is made.
#[test]
fn a_kind_of_which_there_is_nothing() {
    let changes = &[
        ("    plug: Header4\n    plug.P1 -- GND\n", ""),
        ("plug.P2 -- rin", "net IN 5V\n    IN -- rin"),
        ("power.P -- plug.P2", "power.P -- IN"),
    ];
    let r = lamp(changes).attacked(&["esd", "miswire", "supply", "serial", "mad"]);
    assert_eq!(r.nothing_of, ["esd", "miswire", "serial", "mad"]);
    assert!(!r.attacks.is_empty() && r.attacks.iter().all(|a| a.category == "supply"), "{:?}", kinds(&r));
    assert!(lamp(&[]).attacked(&["first"]).nothing_of.is_empty());
}

/// The transistor that keeps a reversed supply away may lie in the way back as well.
#[test]
fn a_guard_in_the_way_back() {
    let guard = "    net NEG\n    plug.P1 -- NEG\n    q: Ao3400a; q.D -- NEG; q.S -- GND; q.G -- VIN\n";
    let changes = [
        ("use passive\n", "use passive\nuse transistor/ao3400a\n"),
        ("    plug.P1 -- GND\n", guard),
        ("power.N -- GND", "power.N -- plug.P1"),
        ("plug.P2 -- rin: Res(22) -- din: Diode4148 -- VIN", "plug.P2 -- VIN"),
    ];
    let r = lamp(Box::leak(Box::new(changes))).attacked(&["supply power reversed"]);
    // It has no supply meanwhile.
    assert_eq!(verdict(&r, "supply power reversed"), Verdict::Recovered, "{}", tell(&bad(&r)));
}

/// Many a document has an upper limit for a supply and no lower one. That the device works again proves nothing then.
#[test]
fn turned_round_without_a_word() {
    const DIODE: &str = "plug.P2 -- rin: Res(22) -- din: Diode4148 -- VIN";
    // Beside the regulator of the lamp, whose package has a lower limit.
    const BESIDE: (&str, &str) = (
        "    ldo: Ap2112k33",
        "    net V1V8 1.8V\n    more: UmwAms1117_18\n    more.VIN -- VIN\n    more.GROUND -- GND\n    more.VOUT -- V1V8\n    \
         V1V8 -- c18: Cap(22uF) -- GND\n    ldo: Ap2112k33",
    );
    let other = [("use passive\n", "use passive\nuse power/ams1117-umw\n"), BESIDE];
    let turned =
        |changes: &[(&'static str, &'static str)]| lamp(Box::leak(changes.into())).attacked(&["supply power reversed"]).attacks.remove(0);
    let untold = |a: &AttackResult| a.findings.iter().filter(|f| f.code == "R028" && f.subject == ["more.VIN"]).count();
    let bare = turned(&[&other[..], &[(DIODE, "plug.P2 -- VIN")]].concat());
    assert_eq!(untold(&bare), 1, "{}", tell(&[&bare]));
    // Where the package has a limit it is harm, and not told twice.
    let twice = bare.findings.iter().any(|f| f.code == "R028" && f.subject == ["ldo.VIN"]);
    assert_eq!((bare.verdict, twice), (Verdict::Damaged, false), "{}", tell(&[&bare]));
    let kept_away = turned(&other);
    assert_eq!(untold(&kept_away), 0, "{}", tell(&[&kept_away]));
}

/// Why there are second blows at all: each of the two alone leaves this device unharmed.
#[test]
fn one_blow_does_not_show_it() {
    let r = Case { hardware: HEALTHY, changes: &[], defines: &["TELLS_OF_ONE_TROUBLE"] }.attacked(&["temperature", "operator"]);
    assert!(r.attacks.len() > 5 && bad(&r).is_empty(), "{}", tell(&bad(&r)));
}

const PADS: &str =
    "    footprint \"X\" { pad 1 rect 1mm x 1mm at 0mm 0mm; pad 2 rect 1mm x 1mm at 2mm 0mm }\n    body 1mm x 1mm x 1mm\n}\n\n";

/// Cells that a person puts into a holder go in the wrong way round one day.
#[test]
fn cells_the_wrong_way_round() {
    // The harness puts the cells in, or the part brings its own.
    let holder = "part Holder {\n    class battery\n    pin 1 PLUS passive\n    pin 2 MINUS passive\n";
    let cells = "part Cells {\n    class battery\n    pin 1 PLUS passive\n    pin 2 MINUS passive\n    \
                 model { supply s PLUS MINUS volts 5V ohms 0.3ohm }\n";
    let own = |part: &str| -> &'static str { Box::leak(format!("{part}{PADS}device Lamp {{").into_boxed_str()) };
    const PLUG: (&str, &str) = ("    plug: Header4\n    plug.P1 -- GND\n", "    cells: Holder\n    cells.MINUS -- GND\n");
    const LEAD: &str = "    plug.P2 -- rin: Res(22) -- din: Diode4148 -- VIN\n";
    const BENCH: &str = "        power: BenchSupply\n        power.P -- plug.P2\n        power.N -- GND\n";
    let plugged = ("power.P -- plug.P2", "power.P -- cells.PLUS");
    let fed = (LEAD, "    cells.PLUS -- VIN\n");
    let alone = ("    plug: Header4\n    plug.P1 -- GND\n", "    cells: Cells\n    cells.MINUS -- GND\n");
    let changes: [Vec<(&'static str, &'static str)>; 3] = [
        vec![("device Lamp {", own(holder)), PLUG, fed, plugged],
        vec![("device Lamp {", own(cells)), alone, fed, ("    harness {\n", ""), (BENCH, ""), ("    }\n\n    board", "\n    board")],
        // A diode keeps them away.
        vec![("device Lamp {", own(holder)), PLUG, (LEAD, "    cells.PLUS -- din: Diode4148 -- VIN\n"), plugged],
    ];
    let [there, own, guarded] = changes.map(|c| lamp(Box::leak(c.into_boxed_slice())).attacked(&["supply"]));
    assert_eq!(verdict(&there, "supply power reversed"), Verdict::Damaged);
    assert_eq!(verdict(&own, "supply cells reversed"), Verdict::Damaged);
    assert!(verdict(&guarded, "supply power reversed") < Verdict::Damaged, "{}", tell(&bad(&guarded)));
    // Another number of volts does not fit into a holder.
    assert!(there.attacks.iter().all(|a| !a.name.contains("at 9V")));
}

/// Pads that wires of the harness end on are contacts, whatever their class says: whoever calls them
/// something else is told that they were spared.
#[test]
fn pads_that_nobody_strikes() {
    let own = |class: &str| -> &'static str {
        let part = format!("part Pads {{\n    class {class}\n    pin 1 P1 passive\n    pin 2 P2 passive\n{PADS}device Lamp {{");
        Box::leak(part.into_boxed_str())
    };
    let made = |class: &str, only: &[&str]| {
        let changes: Vec<(&'static str, &'static str)> =
            vec![("device Lamp {", own(class)), ("    plug: Header4\n", "    plug: Pads\n"), ("-- din: Diode4148 -- VIN", "-- VIN")];
        lamp(Box::leak(changes.into_boxed_slice())).attacked(only)
    };
    let said = |r: &RedteamReport| {
        let all = r.attacks.iter().flat_map(|a| &a.findings).filter(|f| f.code == "R009");
        all.map(|f| f.message.clone()).collect::<Vec<_>>().join("\n")
    };
    let (struck, spared) = (made("connector", &["first"]), made("other", &[]));
    assert!(kinds(&struck).contains(&"esd") && !kinds(&spared).contains(&"esd"));
    assert!(!said(&struck).contains("other"), "{}", said(&struck));
    let text = said(&spared);
    assert!(text.contains("plug.P2") && text.contains("class `other`"), "{text}");
}

/// A supply whose stimulus ends at 3 V cannot be taken away: the advice is about that range, and not
/// about the circuit.
#[test]
fn a_range_that_ends_too_early() {
    let narrow = "part Narrow {\n    class harness\n    pin 1 P power-out\n    pin 2 N ground\n    \
                  stimulus volts 5V 3V..5.5V \"voltage of the cells\"\n    model { supply s P N volts volts ohms 0.05ohm }\n}\n\ndevice Lamp {";
    let changes = Box::leak(Box::new([("device Lamp {", narrow), ("power: BenchSupply", "power: Narrow")]));
    let r = lamp(changes).attacked(&["supply power sags to 500mV"]);
    let f = r.attacks[0].findings.iter().find(|f| f.code == "R007").unwrap_or_else(|| panic!("{}", tell(&[&r.attacks[0]])));
    let help = f.help.as_deref().unwrap();
    assert!(help.contains("`volts` of `Narrow`") && help.contains("500mV..5.5V") && !help.contains("simplify"), "{help}");
}

/// A battery and a motor that belong to the device and hang on its plug.
const FAN: &str = r#"
use connector/header
use transistor/ao3400a
use diode/1n4148w

part Motor {
    class motor
    off-board
    brief "motor with brushes, 6 V"
    mass 17.5g
    source { maker "Works"; mpn "M-130"; supplier "Motor shop"; price 1.20USD; price 0.90USD from 50; datasheet "https://example.com/m130.pdf"; as-of "2026-12-24" }
    pin 1 A passive max 800mA
    pin 2 B passive max 800mA
    rating { amps 800mA }
    model { resistor r A n ohms 10ohm; inductor l n B henries 1mH }
    body 20mm x 25mm x 15mm
}

part Pack {
    class battery
    off-board
    brief "four cells, 4.8 V"
    mass 110g
    source { maker "Works"; mpn "P-4"; supplier "Cell shop"; price 6USD; datasheet "https://example.com/p4.pdf"; as-of "2026-12-24" }
    pin 1 P power-out operating 4V..5.6V max 2A
    pin 2 N ground
    model { supply e P N volts 4.8V ohms 100mohm }
    body 60mm x 30mm x 16mm
}

device Fan {
    net VBAT 5V
    net GND ground
    pack: Pack
    motor: Motor
    plug: Header4
    q: Ao3400a
    pack.P -- VBAT
    pack.N -- GND
    plug.P1 -- VBAT
    plug.P2 -- GND
    plug.P3 -- VBAT
    motor.A -- VBAT
    net LOW
    motor.B -- LOW
    plug.P4 -- LOW
    q.D -- LOW
    q.S -- GND
    VBAT -- r: Res(1k) -- q.G
    LOW -- d: Diode4148 -- VBAT
    board { size 30mm x 25mm }
    limits { quantity 10 }
}

scenario runs for 5ms {
    expect volts LOW 0V..0.2V from 2ms
    expect current motor 400mA..500mA from 3ms
}
"#;

/// Nothing of the harness is there, and yet the plug can be mixed up and the battery reversed.
#[test]
fn with_its_own_battery() {
    let r = Case { hardware: FAN, changes: &[], defines: &[] }.attacked(&[]);
    assert!(r.attacks.iter().all(|a| a.verdict != Verdict::Unknown), "{}", tell(&bad(&r)));
    let has = |part: &str| r.attacks.iter().any(|a| a.name.contains(part));
    assert!(has("supply pack") && has("miswire plug.P3 and plug.P4 exchanged"), "{:?}", kinds(&r));
    // 4.8 V over 10 ohms, without the transistor in the way.
    assert_eq!(verdict(&r, "miswire plug.P4 to VBAT (5V) for 1s"), Verdict::Damaged);
}

/// A slit differs from piece to piece, and a scenario is written for one. Only who says `differs` is asked for the others.
#[test]
fn what_every_piece_has_for_good() {
    const REST: [(&str, &str); 3] = [
        ("        term.GND -- GND", "        term.GND -- GND\n        link.P4 -- slit: Slit -- GND"),
        ("    harness {", "    net HALF\n    V3V3 -- ra: Res(10k) -- HALF -- link.P4\n    harness {"),
        ("volts V3V3 3.2V..3.4V from 300ms", "volts V3V3 3.2V..3.4V from 300ms\n    expect volts HALF 1.5V..1.8V from 300ms"),
    ];
    const WORLD: &[(&str, &str)] = &[
        (
            "device Healthy {",
            "part Slit {\n    class harness\n    pin 1 A passive\n    pin 2 B passive\n    through A B\n    stimulus ohms 10kohm 5kohm..20kohm \"open\"\n    \
             model { resistor r A B ohms ohms }\n}\n\ndevice Healthy {",
        ),
        REST[0],
        REST[1],
        REST[2],
    ];
    const PIECE: &[(&str, &str)] = &[
        (
            "device Healthy {",
            "part Slit {\n    class harness\n    pin 1 A passive\n    pin 2 B passive\n    through A B\n    stimulus ohms 10kohm 5kohm..20kohm differs \"open\"\n    \
             model { resistor r A B ohms ohms }\n}\n\ndevice Healthy {",
        ),
        REST[0],
        REST[1],
        REST[2],
    ];
    let bad = [WORLD, PIECE].map(|changes| {
        let r = Case { hardware: HEALTHY, changes, defines: &[] }.attacked(&["stimulus slit.ohms at 5kΩ", "stimulus slit.ohms at 20kΩ"]);
        assert_eq!(r.attacks.len(), 2, "{:?}", kinds(&r));
        alarms(&r).len()
    });
    assert_eq!(bad, [0, 2]);
}

/// An electronic load can be a short circuit. That the source takes one along does not say that its
/// device has to bear that, only what its scenarios make of the load does.
#[test]
fn what_an_instrument_is_never_told() {
    const LOADED: &[(&str, &str)] = &[
        ("use world/terminal", "use world/terminal\nuse world/bench-load"),
        (
            "        term: Terminal(115200baud)",
            "        load: BenchLoad\n        load.P -- V3V3\n        load.N -- GND\n        term: Terminal(115200baud)",
        ),
        ("    ambient 23C\n", "    ambient 23C\n    at 50ms set load.amps 5mA\n    at 100ms set load.amps 2mA\n"),
    ];
    let case = Case { hardware: HEALTHY, changes: LOADED, defines: &[] };
    let (p, d) = case.compile();
    let mut w = Watch { progress: &mut |_| {}, cancel: &AtomicBool::new(false) };
    let all = nihilo_lab::attacks(&p, &d, 1, &mut w).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    let of_load: Vec<&str> = all.iter().map(|a| a.name.as_str()).filter(|n| n.contains(" load.")).collect();
    assert_eq!(of_load, ["stimulus load.amps at 5mA"]);
    // The world itself is turned as before, and what is listed can be asked for.
    assert!(all.iter().any(|a| a.name == "stimulus host.flipped at 1") && all.iter().any(|a| a.first));
    let r = attack(&p, &d, &["stimulus load.amps at 5mA"]);
    assert_eq!(r.attacks.len(), 1);
    let r = attack(&p, &d, &["stimulus"]);
    let notes: Vec<&Diag> = r.attacks.iter().flat_map(|a| &a.findings).filter(|f| f.code == "R018").collect();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].data["stimuli"], serde_json::json!(["load.shorted"]));
    let options = RedteamOptions { seed: 1, only: vec!["short".into()] };
    let wrong = nihilo_lab::redteam(&p, &d, &options, &mut w).unwrap_err();
    let help = wrong.0[0].help.as_deref().unwrap_or_default();
    assert!(help.contains("supply, esd, miswire") && help.contains("nihilo redteam --list"), "{help}");
}

/// A short that a scenario makes with an instrument takes the supply away. No device works meanwhile, but this one
/// does afterwards.
#[test]
fn an_instrument_that_shorts_the_supply() {
    const SHORTED: &[(&str, &str)] = &[
        ("use world/terminal", "use world/terminal\nuse world/bench-load"),
        (
            "        term: Terminal(115200baud)",
            "        load: BenchLoad\n        load.P -- V3V3\n        load.N -- GND\n        term: Terminal(115200baud)",
        ),
        ("    ambient 23C\n", "    ambient 23C\n    at 50ms set load.shorted 1\n    at 51ms set load.shorted 0\n"),
    ];
    let r = Case { hardware: HEALTHY, changes: SHORTED, defines: &[] }.attacked(&["stimulus load.shorted at 1"]);
    let codes: Vec<_> = r.attacks[0].findings.iter().filter(|f| f.code == "R005" || f.code == "R004").collect();
    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(r.attacks[0].verdict, Verdict::Recovered);
}

/// Once the plug was out, a converter that began once its supply stood holds the supply down for good. The
/// regulator gets hot, but what is wrong is said to be the net.
#[test]
fn a_supply_that_stays_down() {
    const HELD: &[(&str, &str)] = &[
        (
            "device Healthy {",
            "part Converter {
    class harness
    pin 1 P passive
    pin 2 N passive
    model {
        diode d P a is 1e-9 n 1
        resistor r a g ohms 10k
        capacitor c g N farads 10u
        load l P m amps 300mA volts_min 1V
        nmos on m g N vto 1.5 kp 30
    }
}

device Healthy {",
        ),
        (
            "        term: Terminal(115200baud)",
            "        load: Converter\n        load.P -- V3V3\n        load.N -- GND\n        term: Terminal(115200baud)",
        ),
    ];
    let r = Case { hardware: HEALTHY, changes: HELD, defines: &[] }.attacked(&["stimulus host.connected at 0"]);
    let hot: Vec<&Diag> = r.attacks[0].findings.iter().filter(|f| f.code == "R003").collect();
    assert!(!hot.is_empty(), "{:?}", r.attacks[0].findings);
    for f in hot {
        assert!(f.message.contains("; V3V3 has hung at ") && f.message.ends_with(" instead of 3.3V since then"), "{}", f.message);
        assert!(f.help.as_ref().is_some_and(|h| h.contains("V3V3") && !h.contains("larger part")), "{:?}", f.help);
        assert_eq!(f.data["hung"]["net"], "V3V3");
    }
}

/// A capacitor behind a diode keeps the highest voltage it has seen. The lamp shines on, and nobody has to
/// come and get it back.
#[test]
fn a_promise_that_is_too_tight() {
    const KEEPS: &[(&str, &str)] = &[
        (
            "    harness {",
            "    net PEAK\n    VIN -- rpeak: Res(1k) -- dpeak: Diode4148 -- PEAK\n    PEAK -- cpeak: Cap(22uF) -- GND\n\n    harness {",
        ),
        ("    expect current dled", "    expect volts PEAK 3V..4.3V from 50ms\n    expect current dled"),
    ];
    let r = lamp(KEEPS).attacked(&["supply power at 5.25V", "supply power at 9V"]);
    let found = |name: &str| {
        let a = r.attacks.iter().find(|a| a.name == name).unwrap();
        let f = a.findings.iter().find(|f| ["R004", "R019"].contains(&f.code.as_str())).unwrap_or_else(|| panic!("{}", tell(&[a])));
        (a.verdict, f.code.clone(), f.message.clone())
    };
    let (verdict, code, text) = found("supply power at 5.25V");
    assert_eq!((verdict, code.as_str()), (Verdict::Shifted, "R019"), "{text}");
    assert!(verdict > Verdict::Recovered && text.contains("seen: 4.36") && text.contains("before 4."), "{text}");
    // Almost twice as much is no trifle. VIN lies behind a diode as well, and never had 5 V.
    let (_, code, text) = found("supply power at 9V");
    assert!(code == "R004" && text.contains("PEAK") && !text.contains("VIN is at"), "{text}");
}

/// A magnet that only the longer scenario switches on. When the supply goes meanwhile, its current goes
/// on through whatever hangs on the same rail, and before nobody had looked at that.
#[test]
fn a_load_that_the_judge_never_sees() {
    const MAGNET: &[(&str, &str)] = &[
        ("    harness {", "    pull: Header4\n    pull.P1 -- VIN\n    pull.P2 -- GND\n    harness {"),
        ("plug.P2 -- rin: Res(22) -- din", "plug.P2 -- rin: Res(2.2) -- din"),
        ("use world/bench-supply", "use world/bench-supply\nuse lab/contact"),
        (
            "power.N -- GND",
            "power.N -- GND\n        c: Contact\n        m: Coil\n        pull.P1 -- c.A\n        c.B -- m.A\n        m.B -- pull.P2",
        ),
        (
            "scenario shine",
            "scenario pulls for 400ms {\n    at 100ms set c.closed 1\n    expect volts V3V3 3.2V..3.4V from 50ms\n}\n\nscenario shine",
        ),
    ];
    let (p, d) = lamp(MAGNET).compile();
    let all = nihilo_lab::attacks(&p, &d, 1, &mut Watch { progress: &mut |_| {}, cancel: &AtomicBool::new(false) }).unwrap();
    let mut kinds: Vec<&str> = all.iter().map(|a| a.kind.as_str()).collect();
    kinds.dedup();
    assert_eq!(kinds, ["supply", "esd", "miswire", "power-loss", "temperature", "second-blow", "tolerance", "stimulus"]);
    let r = lamp(MAGNET).attacked(&["power-loss"]);
    assert_eq!(r.judged_by.as_deref(), Some("shine"));
    let [load] = &r.at_work[..] else { panic!("{:?}", r.at_work) };
    assert_eq!((load.scenario.as_str(), load.part.as_str()), ("pulls", "m"));
    // 5 V less 0.9 V of the diode over 2.2 + 1 + 22 ohms and some of the cable: 0.16 A, and that in 22 ohms.
    assert!((0.5..0.6).contains(&load.watts) && (0.1..0.4).contains(&load.at), "{load:?}");
    let (met, not): (Vec<&AttackResult>, Vec<_>) = bad(&r).into_iter().partition(|a| a.name.contains(" while m takes "));
    assert!(!met.is_empty() && not.is_empty(), "{}", tell(&bad(&r)));
    let below =
        |a: &&AttackResult| a.findings.iter().any(|f| f.subject == ["ldo.VIN"] && f.data["value"].as_f64().is_some_and(|v| v < -0.5));
    assert!(met.iter().any(below), "{}", tell(&met));
}

/// Whoever knows which scenario matters says so, even if another one promises more.
#[test]
fn the_judge_is_named() {
    const CHOSEN: &[(&str, &str)] =
        &[("scenario shine", "scenario glow for 100ms {\n    judge\n    expect volts V3V3 3.2V..3.4V from 50ms\n}\n\nscenario shine")];
    let r = lamp(CHOSEN).attacked(&["temperature"]);
    assert_eq!(r.judged_by.as_deref(), Some("glow"));
}

/// A fork that looks through a disc: only where its lamp is on does the width of the slots show.
const FORK: [(&str, &str); 4] = [
    ("use world/bench-supply", "use world/bench-supply\nuse lab/contact"),
    (
        "device Lamp {",
        "part Fork {
    class harness
    brief \"What a slotted disc lets through\"
    pin 1 A passive
    pin 2 B passive
    stimulus gap 1000 500..2000 \"how wide the slots are\"
    stimulus dust 0 0..1 \"on the disc\"
    model { resistor r A B ohms gap }
}

device Lamp {
    net OUT",
    ),
    ("    harness {", "    rout: Res(1k)\n    OUT -- rout -- GND\n    harness {"),
    (
        "power.N -- GND",
        "power.N -- GND\n        c: Contact\n        fork: Fork\n        V3V3 -- c.A\n        c.B -- fork.A\n        fork.B -- OUT",
    ),
];

/// The judge of most attacks never looks at the disc, and calls every disc harmless. The one that does look has to judge
/// that, and where none does nobody says that the device has stood anything.
#[test]
fn a_sensor_that_the_judge_does_not_look_at() {
    const COUNTS: (&str, &str) = (
        "scenario shine",
        "scenario counts for 250ms {\n    at 20ms set c.closed 1\n    expect volts OUT 1.5V..1.8V from 50ms\n}\n\nscenario shine",
    );
    let [a, b, c, d] = FORK;
    let changes: &'static [(&str, &str)] = Box::leak(Box::new([a, b, c, d, COUNTS]));
    let r = lamp(changes).attacked(&["stimulus"]);
    assert_eq!(r.judged_by.as_deref(), Some("shine"));
    let of = |name: &str| {
        r.attacks.iter().find(|a| a.name == name).unwrap_or_else(|| panic!("{name}: {}", tell(&r.attacks.iter().collect::<Vec<_>>())))
    };
    let wide = of("stimulus fork.gap at 2k");
    assert_eq!(wide.judged_by.as_deref(), Some("counts"));
    // 3.3 V over 1 kohm of 3.
    let note = wide.findings.iter().find(|f| f.code == "R014").unwrap_or_else(|| panic!("{}", tell(&[wide])));
    assert!(note.message.contains("`counts` misses") && note.message.contains("1.1"), "{}", note.message);
    let blind: Vec<&Diag> = r.attacks.iter().flat_map(|a| &a.findings).filter(|f| f.code == "R022").collect();
    assert_eq!(blind.len(), 1, "{}", tell(&r.attacks.iter().collect::<Vec<_>>()));
    assert_eq!(blind[0].data["stimuli"], serde_json::json!(["fork.dust"]));
    // No scenario asks what it does with other slots than those of 1 kohm.
    let beyond = |r: &RedteamReport| {
        let found = r.attacks.iter().flat_map(|a| &a.findings).find(|f| f.code == "R023").cloned();
        found.map(|f| (f.message, f.data["beyond"].clone()))
    };
    let (text, data) = beyond(&r).unwrap();
    assert!(text.ends_with(": fork.gap below 1k and above 1k"), "{text}");
    assert_eq!(data, serde_json::json!([{ "stimulus": "fork.gap", "below": 1000.0, "above": 1000.0 }]));
    let wider = ("expect volts OUT 1.5V..1.8V from 50ms", "expect volts OUT 1.5V..1.8V from 50ms to 150ms\n    at 200ms set fork.gap 2000");
    let counts = COUNTS.1.replace(wider.0, wider.1).leak();
    let r = lamp(Box::leak(Box::new([a, b, c, d, (COUNTS.0, counts)]))).attacked(&["stimulus"]);
    assert_eq!(beyond(&r).unwrap().1, serde_json::json!([{ "stimulus": "fork.gap", "below": 1000.0, "above": null }]));
}

/// Two degrees above zero a device shows what it should do two below: 655.4 for -2.0 is wrong, and so is 2.0, and a light that
/// is on in the heat and at -2 °C, but not at 2. Nobody says anything where the device never gets so cold, or where a scenario has
/// been there.
#[test]
fn below_zero_the_sign_counts() {
    const COLD: (&str, &str) = ("ambient 0C..40C", "ambient -20C..40C");
    const SILENT: (&str, &str) = ("    expect term \"T=23.0\" by 600ms\n", "");
    const BEEN: (&str, &str) = (
        "    expect volts V3V3 3.2V..3.4V from 300ms",
        "    at 650ms set env.temperature -5C\n    expect volts V3V3 3.2V..3.4V from 300ms",
    );
    let found = |changes: &'static [(&str, &str)], defines: &'static [&str]| {
        let r = Case { changes, defines, ..Case::healthy() }.attacked(&["stimulus env.temperature at 125C"]);
        let of = |f: &&Diag| f.code == "R029";
        r.attacks.iter().flat_map(|a| &a.findings).filter(of).map(|f| (f.message.clone(), f.data.clone())).collect::<Vec<_>>()
    };
    let wrong = found(&[COLD], &["READS_WITHOUT_A_SIGN"]);
    assert!(wrong.len() == 1 && wrong[0].0.contains("at -2C `term` reads `T=653."), "{wrong:?}");
    let wrong = found(&[COLD], &["FORGETS_THE_SIGN"]);
    assert!(wrong.len() == 1 && wrong[0].0.contains("reads `T=2.0`"), "{wrong:?}");
    let wrong = found(&[COLD, SILENT], &["READS_WITHOUT_A_SIGN", "COOLS_AND_IS_SILENT"]);
    assert!(wrong.len() == 1 && wrong[0].1["subject"] == "STATUS", "{wrong:?}");
    assert_eq!(found(&[COLD], &[]), []);
    assert_eq!(found(&[COLD, SILENT], &["COOLS_AND_IS_SILENT"]), []);
    assert_eq!(found(&[], &["READS_WITHOUT_A_SIGN"]), []);
    assert_eq!(found(&[COLD, BEEN], &["READS_WITHOUT_A_SIGN"]), []);
}

/// A scenario of a few seconds, among those of some tenths, is not played twice for every knob; that it was left out is said.
/// Whoever asks for one knob does not wait for the others.
#[test]
fn a_story_that_is_too_long_for_every_knob() {
    const LONG: (&str, &str) = (
        "scenario shine",
        "scenario forgotten for 5s {\n    at 20ms set c.closed 1\n    expect volts OUT 1.5V..1.8V from 50ms\n}\n\nscenario shine",
    );
    let [a, b, c, d] = FORK;
    let changes: &'static [(&str, &str)] = Box::leak(Box::new([a, b, c, d, LONG]));
    let unseen = |only: &[&str]| {
        let r = lamp(changes).attacked(only);
        r.attacks.iter().flat_map(|a| &a.findings).find(|f| f.code == "R022").cloned()
    };
    let f = unseen(&["stimulus"]).unwrap();
    assert_eq!(f.data["stimuli"], serde_json::json!(["c.closed", "fork.gap", "fork.dust"]));
    assert_eq!(f.data["too_long"], serde_json::json!(["forgotten"]));
    assert!(f.message.contains("not every one was tried with `forgotten` (5s)"), "{}", f.message);

    let (p, design) = lamp(changes).compile();
    let mut said = Vec::new();
    let mut w = Watch { progress: &mut |s| said.push(s.to_string()), cancel: &AtomicBool::new(false) };
    let only = vec!["stimulus fork.gap at 2k".to_string()];
    nihilo_lab::redteam(&p, &design, &RedteamOptions { seed: 1, only }, &mut w).unwrap();
    // One knob is one job, and says nothing when it is done.
    assert!(!said.iter().any(|s| s.starts_with("what the world does: 1 of")), "{said:?}");
}

/// Sparks and slipped wires are heard of before a long scenario is played, and whoever asks for them alone does not pay for it.
#[test]
fn what_kills_most_comes_first() {
    const LONG: (&str, &str) = (
        "scenario shine",
        "scenario forgotten for 5s {\n    at 20ms set c.closed 1\n    expect volts V3V3 3V..3.6V from 50ms\n}\n\nscenario shine",
    );
    let [a, b, c, d] = FORK;
    let (p, design) = lamp(Box::leak(Box::new([a, b, c, d, LONG]))).compile();
    let told = |only: &[&str]| {
        let mut said = Vec::new();
        let mut w = Watch { progress: &mut |s| said.push(s.to_string()), cancel: &AtomicBool::new(false) };
        let options = RedteamOptions { seed: 1, only: only.iter().map(|s| s.to_string()).collect() };
        let r = nihilo_lab::redteam(&p, &design, &options, &mut w).unwrap();
        (r, said)
    };
    let at = |said: &[String], what: &str| said.iter().position(|s| s.contains(what));
    let (all, said) = told(&[]);
    let spark = at(&said, "attacks that are cheap and often deadly").unwrap_or_else(|| panic!("{said:#?}"));
    let long = at(&said, "loads that are not at work in every scenario").unwrap();
    assert!(spark < long, "{said:#?}");
    let (first, said) = told(&["first"]);
    assert_eq!(at(&said, "loads that are not at work"), None, "{said:#?}");
    // In the same place, with the same verdict.
    let firsts: Vec<_> = all.attacks.iter().filter(|a| first.attacks.iter().any(|f| f.name == a.name)).collect();
    assert!(!firsts.is_empty() && firsts.len() == first.attacks.len());
    assert!(firsts.iter().zip(&first.attacks).all(|(a, b)| a.name == b.name && a.verdict == b.verdict));
    let mut kinds = kinds(&all);
    kinds.sort();
    let known = kinds.len();
    kinds.dedup();
    assert_eq!(kinds.len(), known, "the report keeps its order");
}

/// A toy that stands still at its charger.
const AT_ITS_CHARGER: [(&str, &str); 5] = [
    ("use world/bench-supply", "use world/bench-supply\nuse world/adapter"),
    (
        "device Lamp {",
        "part Lock {
    class harness
    brief \"Lets the motor go when no charger is there\"
    pin 1 S passive
    pin 2 G passive
    pin 3 D passive
    model { pmos m D G S vto 1.5 kp 1; resistor r G D ohms 1M }
}

device Lamp {
    net VCHG 5V
    net MOTOR",
    ),
    ("    harness {", "    MOTOR -- rmotor: Res(470) -- GND\n    VCHG -- rchg: Res(10k) -- GND\n    plug.P3 -- VCHG\n    harness {"),
    (
        "power.N -- GND",
        "power.N -- GND\n        lock: Lock\n        lock.S -- VIN\n        lock.G -- VCHG\n        lock.D -- MOTOR\n        charger: Adapter\n        charger.P -- plug.P3\n        charger.N -- GND",
    ),
    (
        "scenario shine",
        "scenario drives for 200ms {\n    at 0s set charger.connected 0\n    expect volts V3V3 3.2V..3.4V from 50ms\n    expect volts MOTOR 3V..5V from 50ms\n    expect current rmotor 6mA..11mA from 50ms\n    expect current dled 0.3mA..2mA from 50ms\n}\n\nscenario shine",
    ),
];

/// In the scenario in which it drives nobody has plugged that in, and no attack may do so.
#[test]
fn a_device_that_leaves_its_charger() {
    let r = lamp(&AT_ITS_CHARGER).attacked(&["temperature", "power-loss charger at rest for 1s", "supply charger reversed"]);
    assert_eq!(r.judged_by.as_deref(), Some("drives"));
    assert!(bad(&r).is_empty(), "{}", tell(&bad(&r)));
    for name in ["power-loss charger at rest for 1s", "supply charger reversed"] {
        let a = r.attacks.iter().find(|a| a.name == name).unwrap_or_else(|| panic!("{:?}", kinds(&r)));
        assert_eq!(a.judged_by.as_deref(), Some("shine"), "{name}");
    }
}

/// A charger that gives a little more or less than the usual one is still not there while nobody has plugged it in: not in the scenario
/// that says so, and not after others in which it was. Nobody can turn the voltage of this one, and so another supply takes its place.
#[test]
fn a_charger_of_another_piece_is_plugged_in_as_seldom() {
    const BRICK: &str = "part Brick {
    class harness
    brief \"5 V out of 9 V\"
    pin 1 P power-out
    pin 2 N ground
    stimulus connected 1 0..1 \"plug in the device\"
    model {
        supply raw RAW N volts 9V ohms 100mohm
        ldo converter RAW OUT N RAW volts 5V dropout_ohms 100mohm limit 1A iq 0A en_volts 1V out_ohms 50mohm line 0 soft_start 1ms
        capacitor c OUT N farads 100uF esr 30mohm
        switch plug OUT P ron 10mohm closed connected
    }
}

part Lock {";
    let ends = ["low", "high"].map(|end| format!("tolerance resistors {end} capacitors {end} chips {end} supply {end}"));
    let ends = ends.each_ref().map(String::as_str);
    for by in ["drives", "shine"] {
        let mut changes = AT_ITS_CHARGER.to_vec();
        changes.push(("part Lock {", BRICK));
        changes.push(("charger: Adapter", "charger: Brick"));
        if by == "shine" {
            changes.push(("scenario shine for 200ms {", "scenario shine for 200ms {\n    judge"));
        }
        let r = lamp(Box::leak(changes.into_boxed_slice())).attacked(&ends);
        assert_eq!(r.judged_by.as_deref(), Some(by));
        assert!(r.attacks.iter().all(|a| a.verdict == Verdict::Unharmed), "{by}: {}", tell(&r.attacks.iter().collect::<Vec<_>>()));
    }
}

/// What one scenario has filled is not empty when the next begins, and takes longer to empty where resistor and capacitor are large. But a
/// device of other pieces is another device: nobody has played anything with it before.
#[test]
fn what_a_scenario_leaves_in_the_usual_pieces() {
    const HOLDS: &[(&str, &str)] = &[
        ("use world/bench-supply", "use world/bench-supply\nuse lab/contact"),
        ("device Lamp {", "device Lamp {\n    net FILL\n    net HOLD"),
        (
            "    harness {",
            "    V3V3 -- rfill: Res(100) -- FILL\n    HOLD -- chold: Cap(1uF) -- GND\n    HOLD -- rhold: Res(100k) -- GND\n    harness {",
        ),
        ("power.N -- GND", "power.N -- GND\n        fills: Contact\n        fills.A -- FILL\n        fills.B -- HOLD"),
        (
            "scenario shine",
            "scenario fills for 300ms {\n    at 0s set fills.closed 1\n    at 250ms set fills.closed 0\n    expect volts HOLD 3V..3.5V from 50ms to 240ms
    expect volts FILL 3V..3.5V from 50ms\n}\n\nscenario empties for 200ms {\n    expect current rhold ..5.5uA from 100ms\n    expect current rled 0.3mA..2mA from 50ms\n}\n\nscenario shine",
        ),
    ];
    let ends = ["low", "high"].map(|end| format!("tolerance resistors {end} capacitors {end} chips {end} supply {end}"));
    let r = lamp(HOLDS).attacked(&ends.each_ref().map(String::as_str));
    assert_eq!(r.judged_by.as_deref(), Some("shine"));
    assert!(r.attacks.iter().all(|a| a.verdict == Verdict::Unharmed), "{}", tell(&r.attacks.iter().collect::<Vec<_>>()));
}

/// Somebody presses the emergency stop, and the supply of the motor goes. That is a failure as long as nobody has
/// said that it is meant. That it goes when somebody pulls the plug says nothing.
#[test]
fn a_supply_that_a_stop_takes_away() {
    const MOTOR: [(&str, &str); 4] = [
        ("use world/bench-supply", "use world/bench-supply\nuse lab/contact"),
        ("device Lamp {", "device Lamp {\n    net VMOTOR 5V"),
        ("    harness {", "    VMOTOR -- rmotor: Res(1k) -- GND\n    harness {"),
        ("power.N -- GND", "power.N -- GND\n        stop: Contact\n        VIN -- stop.A\n        stop.B -- VMOTOR"),
    ];
    const RUNS: &str = "    at 0s set stop.closed 1\n    expect volts VMOTOR 3V..5V from 50ms\n    expect current dled";
    const STOPS: &str = "scenario stops for 300ms {
    at 0s set stop.closed 1\n    at 150ms set stop.closed 0\n    expect volts VMOTOR ..100mV from 200ms\n}\n\nscenario shine";
    const UNPLUGGED: &str = "scenario dark for 300ms {
    at 0s set stop.closed 1\n    at 150ms set power.volts 0V\n    expect volts VMOTOR ..100mV from 200ms\n}\n\nscenario shine";
    for (said, verdict) in [(None, Verdict::Recovered), (Some(UNPLUGGED), Verdict::Recovered), (Some(STOPS), Verdict::Unharmed)] {
        let mut changes = MOTOR.to_vec();
        changes.push(("    expect current dled", RUNS));
        changes.extend(said.map(|s| ("scenario shine", s)));
        let r = lamp(changes.leak()).attacked(&["stimulus stop.closed at 0"]);
        assert_eq!(r.judged_by.as_deref(), Some("shine"));
        assert_eq!(r.attacks[0].verdict, verdict, "{}", tell(&[&r.attacks[0]]));
    }
}

/// A divider that is turned from end to end, over many plays of a short scenario: one rail is too high at one end, the
/// other too low at the other. Both are told at once, with the play in which each broke.
#[test]
fn all_that_an_attack_breaks_is_told() {
    const DIVIDER: &[(&str, &str)] = &[
        (
            "device Lamp {",
            "part Slope {
    class sensor
    brief \"A resistor that somebody turns\"
    pin 1 A passive
    pin 2 B passive
    footprint \"slope\" {
        pad 1 rect 1mm x 1mm at -1mm 0mm
        pad 2 rect 1mm x 1mm at 1mm 0mm
    }
    stimulus gap 1000 500..2000 \"its value\"
    model { resistor r A B ohms gap }
}

device Lamp {
    net LOW 1.65V
    net HIGH 1.65V",
        ),
        (
            "    harness {",
            "    slope: Slope\n    V3V3 -- slope.A\n    slope.B -- LOW -- rlow: Res(1k) -- GND\n    LOW -- rhigh: Res(1k) -- HIGH\n    harness {",
        ),
        (
            "    expect current dled",
            "    expect volts LOW 1.4V.. from 50ms\n    expect volts HIGH ..1.9V from 50ms\n    expect current dled",
        ),
    ];
    let r = lamp(DIVIDER).attacked(&["stimulus slope.gap from end to end"]);
    let a = &r.attacks[0];
    let broken = a.findings.iter().find(|f| f.code == "R005").unwrap_or_else(|| panic!("{}", tell(&[a])));
    let of = |net: &str| broken.message.find(&format!("volts {net}")).unwrap_or_else(|| panic!("{}", broken.message));
    assert!(of("HIGH") < of("LOW"), "{}", broken.message);
    let (first, second) = broken.message.split_at(of("LOW"));
    // The supply came one scenario before, and the other end is reached 2.5 s after the first.
    assert!(!first.contains("when played from") && second.contains("when played from"), "{}", broken.message);
    assert!(broken.message.contains("(played from "), "{}", broken.message);
}

/// The designer of a fork says that no two discs are alike. Then the promise about what it lets through has to hold with
/// each of them; a scenario that plays a wide one takes nothing of that back.
#[test]
fn pieces_that_differ() {
    const COUNTS: (&str, &str) = (
        "scenario shine",
        "scenario wide for 250ms {\n    at 0s set c.closed 1\n    at 0s set fork.gap 2000\n    expect volts OUT 1V..1.2V from 50ms\n}\n\n\
         scenario counts for 250ms {\n    judge\n    at 0s set c.closed 1\n    expect volts OUT 1.5V..1.8V from 50ms\n}\n\nscenario shine",
    );
    let [a, b, c, d] = FORK;
    let differs: (&str, &str) = (b.0, b.1.replace("500..2000", "500..2000 differs").leak());
    let of = |b| {
        let changes: &'static [(&str, &str)] = Box::leak(Box::new([a, b, c, d, COUNTS]));
        lamp(changes).attacked(&["stimulus", "tolerance resistors low capacitors low chips high supply low"])
    };
    let codes = |r: &RedteamReport, name: &str| -> Vec<String> {
        let a = r.attacks.iter().find(|a| a.name.contains(name)).unwrap_or_else(|| panic!("{name}"));
        a.findings.iter().map(|f| f.code.clone()).collect()
    };
    let (world, pieces) = (of(b), of(differs));
    assert!(bad(&world).is_empty(), "{}", tell(&bad(&world)));
    for name in ["fork.gap at 500", "fork.gap at 2k", "chips high"] {
        assert!(codes(&pieces, name).iter().any(|c| c == "R005"), "{name}: {}", tell(&pieces.attacks.iter().collect::<Vec<_>>()));
    }
    // The low end and the way from there to the high one add up to 2000.2000000000003, which is no disc of theirs.
    let odd = of((b.0, b.1.replace("500..2000", "500.4..2000.2 differs").leak()));
    assert_eq!(codes(&odd, "chips high"), ["R005"], "{}", tell(&odd.attacks.iter().collect::<Vec<_>>()));
}

/// The usual scenario never looks at the disc, and the one that does is long. A disc whose slots are wider makes its number wrong.
/// Whoever says that pieces differ hears of it, from the slot alone and from whole devices; whoever does not hears that nobody has looked,
/// also if he asks for this one attack.
#[test]
fn a_piece_that_only_a_long_scenario_sees() {
    const COUNTS: (&str, &str) = (
        "scenario shine",
        "scenario counts for 5s {\n    at 0s set c.closed 1\n    expect volts OUT 1.5V..1.8V from 50ms\n}\n\nscenario shine",
    );
    let [a, b, c, d] = FORK;
    let of = |range: &str, only: &[&str]| {
        let gap: (&str, &str) = (b.0, b.1.replace("500..2000", range).leak());
        lamp(Box::leak(Box::new([a, gap, c, d, COUNTS]))).attacked(only)
    };
    let r = of("500..2000", &["stimulus fork.gap at 2k"]);
    assert_eq!((r.attacks[0].verdict, r.passed()), (Verdict::Unknown, true), "{}", tell(&[&r.attacks[0]]));
    let blind = r.attacks[0].findings.iter().find(|f| f.code == "R022").expect("a word that nobody looks at it");
    assert!(blind.message.contains("fork.gap") && blind.message.contains("`counts` (5s)"), "{}", blind.message);

    let corner = "tolerance resistors high capacitors high chips high supply high";
    for only in ["stimulus fork.gap at 2k", "stimulus fork.gap at 500", corner] {
        let r = of("500..2000 differs", &[only]);
        assert_eq!(r.judged_by.as_deref(), Some("shine"));
        let a = &r.attacks[0];
        let broken = a.findings.iter().find(|f| f.code == "R005").unwrap_or_else(|| panic!("{}", tell(&[a])));
        assert!(!r.passed() && broken.data["scenario"] == "counts" && broken.message.contains("OUT"), "{}", tell(&[a]));
    }
    // One whose pieces are all good enough stands, and has been looked at.
    let r = of("980..1020 differs", &["stimulus fork.gap at 1020", corner]);
    assert!(r.attacks.iter().all(|a| a.verdict == Verdict::Unharmed), "{}", tell(&r.attacks.iter().collect::<Vec<_>>()));
}

/// Whole devices of other pieces stand too, and one of the pieces is something that no promise looks at.
#[test]
fn a_piece_that_nobody_looks_at() {
    let [a, b, c, d] = FORK;
    let gap: (&str, &str) = (b.0, b.1.replace("500..2000", "500..2000 differs").leak());
    let r = lamp(Box::leak(Box::new([a, gap, c, d]))).attacked(&["tolerance device 1"]);
    let told = |f: &nihilo_ir::Diag| f.code == "R022" && f.message.contains("fork.gap");
    assert!(r.passed() && r.attacks[0].findings.iter().any(told), "{}", tell(&[&r.attacks[0]]));
}

/// A toy that is switched on by a button and runs from a cell, but not at the charger, where most attacks find it. Its two discs stand
/// one behind the other: when both are wide nobody notices.
const TOY: [(&str, &str); 4] = [
    ("use world/bench-supply", "use world/bench-supply\nuse lab/contact"),
    (
        "device Lamp {",
        "part Fork {
    class harness
    brief \"What a slotted disc lets through\"
    pin 1 A passive
    pin 2 B passive
    stimulus gap 1000 500..2000 differs \"how wide the slots are\"
    model { resistor r A B ohms gap }
}

part Pack {
    class harness
    brief \"A cell with leads\"
    pin 1 P power-out
    pin 2 N ground
    model { battery c P N v0 3.6V v20 3.7V v40 3.8V v60 3.9V v80 4V v100 4.2V ohms 0.1ohm coulombs 1800 }
}

part Charger {
    class harness
    brief \"Holds the wheels while there is a voltage\"
    pin 1 IN passive
    pin 2 HOLD passive
    pin 3 GND ground
    model {
        resistor rb IN B ohms 1k
        npn q HOLD B GND is 1e-14A bf 200 br 2 vaf 100V cbe 10pF cbc 5pF
    }
}

device Lamp {
    net OUT",
    ),
    (
        "power.N -- GND",
        "power.N -- GND\n        cell: Pack\n        go: Contact\n        first: Fork\n        second: Fork\n        hold: Charger
        cell.P -- go.A\n        cell.N -- GND\n        go.B -- first.A\n        first.B -- OUT\n        OUT -- second.A\n        second.B -- GND
        plug.P2 -- hold.IN\n        OUT -- hold.HOLD\n        hold.GND -- GND",
    ),
    (
        "scenario shine",
        "scenario drives for 600ms {\n    at 0s set power.volts 0V\n    at 100ms set go.closed 1\n    expect volts OUT 1.8V..2.2V from 200ms\n}\n\nscenario shine",
    ),
];

/// Another piece is another device and nothing that happens to one at work: every step of the scenario is played for it, from the
/// moment at which nothing has any charge.
#[test]
fn a_piece_that_fails_away_from_the_charger() {
    let one = ["first.gap at 500", "first.gap at 2k", "second.gap at 500", "second.gap at 2k"].map(|a| format!("stimulus {a}"));
    let both = ["low", "high"].map(|end| format!("tolerance every piece {end}"));
    let all: Vec<&str> = one.iter().chain(&both).map(String::as_str).collect();
    let r = lamp(&TOY).attacked(&all);
    assert_eq!(r.judged_by.as_deref(), Some("shine"));
    let (bad, good): (Vec<_>, Vec<_>) = r.attacks.iter().partition(|a| one.contains(&a.name));
    assert_eq!((bad.len(), good.len()), (4, 2));
    for a in bad {
        let broken = a.findings.iter().find(|f| f.code == "R005").unwrap_or_else(|| panic!("{}", tell(&[a])));
        assert!(broken.data["scenario"] == "drives" && broken.message.contains("OUT"), "{}", tell(&[a]));
        assert_eq!(a.judged_by.as_deref(), Some("drives"));
    }
    assert!(good.iter().all(|a| a.verdict == Verdict::Unharmed), "{}", tell(&good));
}

/// Nobody says that pieces differ, but resistors always do. 5 V over 1 kohm are 5 mA, and with one of 1 % too little 5.05 mA, more
/// than the scenario promises in which the load is on. The usual one knows nothing of it.
#[test]
fn a_resistor_that_only_the_work_shows() {
    let of = |high: &str| {
        let work = format!(
            "scenario works for 600ms {{\n    at 100ms set go.closed 1\n    expect current load ..{high} from 200ms\n}}\n\nscenario shine"
        );
        let changes = [
            ("use world/bench-supply", "use world/bench-supply\nuse lab/contact"),
            ("device Lamp {", "device Lamp {\n    net ON"),
            ("    harness {", "    ON -- load: Res(1k) -- GND\n    harness {"),
            ("power.N -- GND", "power.N -- GND\n        go: Contact\n        plug.P2 -- go.A\n        go.B -- ON"),
            ("scenario shine", work.leak()),
        ];
        let r = lamp(Box::leak(Box::new(changes))).attacked(&["tolerance"]);
        assert_eq!(r.judged_by.as_deref(), Some("shine"));
        r
    };
    let r = of("5.03mA");
    let bad = bad(&r);
    assert!(!bad.is_empty(), "{}", tell(&r.attacks.iter().collect::<Vec<_>>()));
    for a in bad {
        assert_eq!((a.judged_by.as_deref(), &a.also_in[..]), (Some("works"), &["works".to_string()][..]), "{}", tell(&[a]));
    }
    let r = of("5.3mA");
    assert!(
        r.passed() && r.attacks.iter().filter(|a| a.also_in == ["works"]).count() == 4,
        "{}",
        tell(&r.attacks.iter().collect::<Vec<_>>())
    );
}

/// If the disc is something that happens, the attack finds the toy at the charger. Then the scenario in which it runs has not been
/// played, and that is told instead of a word about its promises.
#[test]
fn a_story_that_a_device_at_work_cannot_play() {
    let [a, b, c, d] = TOY;
    let gap: (&str, &str) = (b.0, b.1.replace(" differs", "").leak());
    let r = lamp(Box::leak(Box::new([a, gap, c, d]))).attacked(&["stimulus first.gap at 2k"]);
    let told = r.attacks[0].findings.iter().find(|f| f.code == "R027").unwrap_or_else(|| panic!("{}", tell(&[&r.attacks[0]])));
    assert!(told.message.contains("`drives`") && !told.message.contains("`shine`"), "{}", told.message);
    assert_eq!(r.attacks[0].verdict, Verdict::Unknown);
}

/// A cell feeds the device, whatever its pin is called.
#[test]
fn a_cell_on_a_pin_that_says_nothing() {
    let (p, mut d) = lamp(&TOY).compile();
    let names = |d: &nihilo_ir::Design| -> Vec<String> {
        let mut w = Watch { progress: &mut |_| {}, cancel: &AtomicBool::new(false) };
        nihilo_lab::attacks(&p, d, 1, &mut w).unwrap().into_iter().map(|a| a.name).filter(|n| n.contains("cell")).collect()
    };
    let usual = names(&d);
    let pin = &mut d.defs.iter_mut().find(|def| def.name == "Pack").unwrap().pins[0];
    pin.kind = nihilo_ir::PinKind::Passive;
    assert!(!usual.is_empty());
    assert_eq!(names(&d), usual);
}

/// A name that no attack has is told before anything long is played.
#[test]
fn a_wrong_name_is_told_at_once() {
    let (p, d) = Case::healthy().compile();
    let mut said = Vec::new();
    let mut w = Watch { progress: &mut |s| said.push(s.to_string()), cancel: &AtomicBool::new(false) };
    let options = RedteamOptions { seed: 1, only: vec!["stimulus env.humidity at 0.6".into()] };
    let e = nihilo_lab::redteam(&p, &d, &options, &mut w).unwrap_err();
    assert_eq!(e.0[0].code, "E040");
    assert!(!said.iter().any(|s| s.starts_with("looking for loads") || s.starts_with("looking for the scenarios")), "{said:#?}");
}

/// A sensor that falls silent: the firmware that waits for it feeds the watchdog meanwhile, and what it has switched on stays
/// on. One that gives up keeps its other work.
#[test]
fn a_bus_that_nobody_can_speak_on() {
    const HEATER: &[(&str, &str)] = &[
        (
            "device Healthy {",
            "part Heater {\n    class harness\n    brief \"Warms something\"\n    pin 1 A passive\n    pin 2 B passive\n    \
             model { resistor r A B ohms 25 }\n}\n\ndevice Healthy {",
        ),
        ("        term.GND -- GND", "        term.GND -- GND\n        warm: Heater\n        VBUS -- warm.A\n        warm.B -- GND"),
    ];
    let look = |changes, defines| {
        let r = Case { hardware: HEALTHY, changes, defines }.attacked(&["bus BUS_SDA low for 1ms"]);
        let mut all = r.attacks[0].findings.iter().filter(|f| f.code == "R024").cloned();
        let one = all.next();
        assert!(all.next().is_none());
        one.map(|f| (f.severity, f.subject.join(" "), f.message))
    };
    assert_eq!(look(&[], &[]), None);
    let (severity, subject, text) = look(HEATER, &[]).unwrap();
    assert_eq!((severity, subject.as_str()), (nihilo_ir::Severity::Note, "warm"), "{text}");
    // 5 V over 25 ohm.
    assert!(text.ends_with("in `work`, warm went on with 980mW") || text.ends_with("warm went on with 1W"), "{text}");
    let (severity, subject, text) = look(HEATER, &["WAITS_FOR_THE_BUS"]).unwrap();
    assert_eq!((severity, subject.as_str()), (nihilo_ir::Severity::Warning, "mcu warm"), "{text}");
    assert!(text.contains("the firmware of mcu did nothing but wait, and warm went on with"), "{text}");
}

/// Playing whole devices through every scenario must not cost many times what all the rest does. What does not fit is named.
#[test]
fn stories_that_do_not_fit() {
    const LONG: &[(&str, &str)] = &[(
        "scenario shine",
        "scenario first for 1s {\n    expect volts V3V3 3.2V..3.4V from 50ms\n}\n\nscenario most for 50s {\n    expect volts V3V3 3.2V..3.4V from 50ms\n}\n\n\
         scenario last for 55s {\n    expect volts V3V3 3.2V..3.4V from 50ms\n}\n\nscenario shine",
    )];
    let r = lamp(LONG).attacked(&["tolerance device 1"]);
    let a = &r.attacks[0];
    assert_eq!((r.judged_by.as_deref(), &a.also_in[..]), (Some("shine"), &["first".to_string(), "most".to_string()][..]), "{}", tell(&[a]));
    let named = a.findings.iter().find(|f| f.code == "R026").unwrap_or_else(|| panic!("{}", tell(&[a])));
    assert_eq!(named.data["scenarios"], serde_json::json!(["last"]));
}

/// It says now and then that all is well, and a scenario that begins without charge promises that it does not in its first seconds. At work that hangs on
/// the moment at which the scenario begins, and no attack is to blame.
#[test]
fn a_silence_that_holds_by_chance() {
    const WAITS: (&str, &str) = ("scenario work for 700ms {", "scenario work for 11s {\n    expect term never \"well\" to 3s");
    let r = Case { changes: &[WAITS], defines: &["SAYS_THAT_ALL_IS_WELL"], ..Case::healthy() }.attacked(&["esd", "power-loss"]);
    assert!(r.attacks.len() > 50 && bad(&r).is_empty(), "{}", tell(&bad(&r)));
}

/// A cell whose minus goes through something before it is the ground of the device: turned round it is both wires that change
/// places, and what lies in the way back is asked, too.
#[test]
fn a_cell_behind_a_guard_in_its_minus() {
    let hardware = |way_back: &str| -> &'static str {
        format!(
            "use passive\nuse logic/gate\nuse battery/cells\nuse transistor/ao3400a\n
device Small {{
    net BAT 3.7V
    net NEG
    net OUT
    net GND ground
    g: Inverter
    g.VCC -- BAT
    g.GND -- GND
    g.A -- GND
    g.Y -- OUT -- r: Res(10k) -- GND
    cell: Lp503035
    cell.PLUS -- BAT
    cell.MINUS -- NEG
    {way_back}
}}

scenario works for 100ms {{
    expect volts OUT 3.3V..4.3V from 20ms
}}
"
        )
        .leak()
    };
    let attack = |way_back: &str| Case { hardware: hardware(way_back), changes: &[], defines: &[] }.attacked(&["supply cell reversed"]);
    let guarded = attack("q: Ao3400a; q.D -- NEG; q.S -- GND; q.G -- BAT");
    assert_eq!(verdict(&guarded, "supply cell reversed"), Verdict::Recovered, "{}", tell(&bad(&guarded)));
    // An ohm keeps nothing away.
    let open = attack("NEG -- rback: Res(1ohm) -- GND");
    assert_eq!(verdict(&open, "supply cell reversed"), Verdict::Damaged, "{:?}", open.attacks);
    assert!(tell(&bad(&open)).contains("g.VCC"), "{}", tell(&bad(&open)));
}
