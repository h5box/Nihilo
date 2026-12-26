//! What happens once in a while, and parts of which only the air around them has a limit.

mod support;

use nihilo_ir::{Design, Layout, Often, PartStress, PhysicsReport, Severity, SimReport};
use nihilo_physics::{Heats, findings, heat, lasting_watts, seldom, watts};
use support::{design, part, put, quiet_run};

/// A relay, whose maker names the air that it bears, 105 C, and 5 mm beside it a resistor of 1210.
fn board() -> (Design, Layout) {
    let d = design(
        "use passive\nuse relay/grk\nuse connector/header
        device T { net V 12V; net GND ground; k: Grk112; r: PowerRes(100ohm, bears: 0.5W); j: Header4
            k.COIL1 -- V; k.COIL2 -- GND; r.A -- V; r.B -- GND; j.P1 -- V; j.P2 -- GND
            board { size 50mm x 40mm } }",
    );
    let mut l = Layout::default();
    put(&d, &mut l, &[("k", 20.0, 20.0, 0.0), ("r", 40.0, 20.0, 0.0), ("j", 45.0, 35.0, 0.0)]);
    (d, l)
}

fn heats(d: &Design, relay: f64, resistor: f64) -> Vec<f64> {
    let mut out = vec![0.0; d.parts.len()];
    (out[part(d, "k")], out[part(d, "r")]) = (relay, resistor);
    out
}

fn said(d: &Design, l: &Layout, w: &[f64], room: f64) -> Vec<(String, Severity, String, String)> {
    let thermal = heat(d, l, w, room);
    for p in &thermal.parts {
        println!(
            "{:4} {:.2} W, {:.1} C inside, {:?} by the others, {:?}",
            d.parts[p.part].path, p.watts, p.junction_c, p.without_own_c, p.limit_c
        );
    }
    let found = findings(d, &PhysicsReport { thermal: Some(thermal), ..PhysicsReport::default() }).0;
    found.into_iter().map(|x| (x.code, x.severity, x.subject.join(" "), x.message)).collect()
}

/// The coil of a relay at its full voltage is warmer than the air that its maker allows, and he has counted that: by the
/// data sheet of the GRK, in air of 85 C and with 12 V at the coil it takes 10.6 V to pull in, where a cold one takes 7.2 V.
/// Copper has 1.47 times its resistance of 20 C at 140 C, and the 0.43 W that 225 ohm then take make 55 K.
#[test]
fn the_air_around_a_part_is_not_its_inside() {
    let (d, l) = board();
    let k = part(&d, "k");
    let about = |all: &[(String, Severity, String, String)], code: &str| -> Vec<Severity> {
        all.iter().filter(|x| x.0 == code && x.2.contains('k')).map(|x| x.1).collect()
    };
    let own = said(&d, &l, &heats(&d, 3.0, 0.0), 40.0);
    assert_eq!((about(&own, "P001"), about(&own, "P015")), (vec![], vec![Severity::Warning]), "{own:?}");
    // What a resistor beside it makes is the heat of others.
    let others = said(&d, &l, &heats(&d, 0.2, 1.5), 98.0);
    assert_eq!(about(&others, "P001"), [Severity::Error], "{others:?}");
    // Room that is too warm already needs no heat at all.
    assert_eq!(about(&said(&d, &l, &heats(&d, 0.5, 0.0), 110.0), "P001"), [Severity::Error]);
    let counted = said(&d, &l, &heats(&d, 0.43, 0.0), 85.0);
    assert_eq!((about(&counted, "P001"), about(&counted, "P015")), (vec![], vec![Severity::Warning]), "{counted:?}");
    let inside = heat(&d, &l, &heats(&d, 0.43, 0.0), 85.0).parts.iter().find(|p| p.part == k).unwrap().junction_c;
    assert!((0.75 * 55.0..1.25 * 55.0).contains(&(inside - 85.0)), "{inside}");
    // Without its own heat it is as warm as a relay that is off.
    let of = |w: &[f64]| *heat(&d, &l, w, 60.0).parts.iter().find(|p| p.part == k).unwrap();
    let (on, off) = (of(&heats(&d, 2.5, 1.0)), of(&heats(&d, 0.0, 1.0)));
    assert!((on.without_own_c.unwrap() - off.junction_c).abs() < 0.05 && on.junction_c > off.junction_c + 50.0, "{on:?} {off:?}");
}

/// The range of a resistor ends where it may turn no power into heat: its own heat counts.
#[test]
fn a_resistor_is_judged_with_its_own_heat() {
    let (d, l) = board();
    let found = said(&d, &l, &heats(&d, 0.0, 4.0), 40.0);
    assert!(found.iter().any(|x| x.0 == "P001" && x.1 == Severity::Error && x.2 == "r"), "{found:?}");
    assert!(found.iter().all(|x| x.0 != "P015"), "{found:?}");
}

/// A run of `seconds` in which both make so much heat all the time.
fn run(d: &Design, name: &str, seconds: f64, relay: f64, resistor: f64) -> SimReport {
    let mut r = quiet_run(d, seconds);
    r.scenario = name.into();
    for (p, w) in [("k", relay), ("r", resistor)] {
        r.nodes[0].parts[part(d, p)] = PartStress { avg_watts: w, second_watts: w, ..PartStress::default() };
    }
    r
}

fn with(mut d: Design, all: &[(&str, f64, Option<f64>)]) -> Design {
    let first = d.scenarios.first().cloned();
    let one = first.unwrap_or_else(|| design("device T { net A 3V; net GND ground }\nscenario s for 1s {}").scenarios.remove(0));
    d.scenarios = (all.iter())
        .map(|(name, duration, every)| {
            let seldom = every.map(|every| Often { every, reason: "a test".into() });
            nihilo_ir::Scenario { name: name.to_string(), duration: *duration, seldom, ..one.clone() }
        })
        .collect();
    d
}

/// 3 W for half a second make 1.5 J. Every ten seconds that is 0.15 W beyond the 0.2 W of what goes on, less what these
/// make in the same half a second.
#[test]
fn heat_is_spread_over_the_time_between() {
    let (d, _) = board();
    let runs = [run(&d, "rest", 2.0, 0.2, 0.1), run(&d, "falls", 0.5, 3.0, 0.0), run(&d, "brakes", 0.5, 1.2, 0.0)];
    let of = |falls, brakes| {
        let d = with(board().0, &[("rest", 2.0, None), ("falls", 0.5, falls), ("brakes", 0.5, brakes)]);
        let (w, late) = (watts(&d, &runs), lasting_watts(&d, &runs));
        ([w[part(&d, "k")], w[part(&d, "r")]], late.map(|w| w[part(&d, "k")]))
    };
    let near = |a: [f64; 2], b: [f64; 2]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-12);
    // Nobody has said how often: once a second, for its end looks no better.
    let (w, late) = of(None, None);
    assert!(w[0] > 1.4 && late.is_none_or(|l| l >= w[0]), "{w:?} {late:?}");
    let (w, late) = of(Some(10.0), Some(10.0));
    assert!(near(w, [0.2 + 0.05 * 2.8 + 0.05 * 1.0, 0.1]), "both may happen in the same ten seconds: {w:?}");
    assert_eq!(late, None, "the designer has said that it does not go on");
    let (w, _) = of(Some(600.0), Some(10.0));
    assert!(near(w, [0.2 + 0.5 / 600.0 * 2.8 + 0.05 * 1.0, 0.1]), "{w:?}");
}

/// However seldom something happens, it must not get too hot meanwhile: ten minutes of 0.55 W in a resistor once a day.
#[test]
fn ten_minutes_are_long_enough_to_get_too_hot() {
    let (d, l) = board();
    let look = |seconds: f64| {
        let d = with(d.clone(), &[("rest", 2.0, None), ("test", seconds, Some(86400.0))]);
        let runs = [run(&d, "rest", 2.0, 0.0, 0.01), run(&d, "test", seconds, 0.0, 0.55)];
        let (w, once) = (watts(&d, &runs), seldom(&d, &runs));
        let before = Heats { watts: &w, ..Heats::default() };
        let all = once.iter().map(|x| {
            let then = Heats { watts: &x.watts, ..Heats::default() };
            let thermal = nihilo_physics::heat_after(&d, &l, &before, &then, 60.0, x.seconds);
            nihilo_ir::Seldom { scenario: x.scenario.into(), seconds: x.seconds, every: x.every, thermal }
        });
        let r = PhysicsReport { thermal: Some(heat(&d, &l, &w, 60.0)), seldom: all.collect(), ..PhysicsReport::default() };
        let hot = r.seldom[0].thermal.parts.iter().find(|p| p.part == part(&d, "r")).unwrap().junction_c;
        println!("{seconds} s: {hot:.1} C, {:.1} C at rest", heat(&d, &l, &once[0].watts, 60.0).parts[1].junction_c);
        findings(&d, &r).0.into_iter().filter(|x| x.code == "P001" && x.severity == Severity::Error).collect::<Vec<_>>()
    };
    assert!(look(2.0).is_empty(), "{:?}", look(2.0));
    let found = look(600.0);
    assert!(found.iter().any(|x| x.subject == ["r"] && x.message.starts_with("within the 600s of `test`")), "{found:?}");
}

/// Four parts on a board that is too hot anyway are told of together, and not once more for each scenario that comes seldom.
#[test]
fn what_is_too_hot_anyway_is_told_once() {
    let mut d = design(
        "use passive
        device T { net V 12V; net GND ground; r: PowerRes(100ohm, bears: 0.5W)
            a: Cap(1uF, volts: 50V); b: Cap(1uF, volts: 50V); c: Cap(1uF, volts: 50V); e: Cap(1uF, volts: 50V)
            r.A -- V; r.B -- GND; a.A -- V; a.B -- GND; b.A -- V; b.B -- GND; c.A -- V; c.B -- GND; e.A -- V; e.B -- GND
            board { size 20mm x 20mm } }",
    );
    d.limits.board_c = Some(1000.0);
    let mut l = Layout::default();
    put(&d, &mut l, &[("r", 10.0, 10.0, 0.0), ("a", 4.0, 4.0, 0.0), ("b", 16.0, 4.0, 0.0), ("c", 4.0, 16.0, 0.0), ("e", 16.0, 16.0, 0.0)]);
    let hot = |w: f64| {
        let mut watts = vec![0.0; d.parts.len()];
        watts[part(&d, "r")] = w;
        heat(&d, &l, &watts, 60.0)
    };
    let look = |usual: f64| {
        let once = |name: &str| nihilo_ir::Seldom { scenario: name.into(), seconds: 30.0, every: 3600.0, thermal: hot(3.0) };
        let r = PhysicsReport { thermal: Some(hot(usual)), seldom: vec![once("one"), once("two")], ..PhysicsReport::default() };
        let all = findings(&d, &r).0.into_iter().filter(|x| x.code == "P001" && x.severity == Severity::Error && x.subject.len() == 4);
        all.map(|x| x.message.split(": ").next().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(look(2.8), ["4 parts get too hot by heat that is not their own"]);
    let within = |name: &str| format!("within the 30s of `{name}`, however seldom it happens");
    assert_eq!(look(0.0), [within("one"), within("two")]);
}
