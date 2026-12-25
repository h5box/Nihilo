//! Every pin of a supply gets what it needs, and in every scenario.

mod support;

use nihilo_ir::*;
use nihilo_physics::*;
use support::*;

/// A supply that enters on the left, is used on the right and halfway, along a track
/// of the given width.
fn line(volts: &str, half_way: &str, width_mm: f64, extra: &str) -> (Design, Layout) {
    let load = |name: &str, operating: &str| {
        format!(
            "part {name} {{ class sensor; pin 1 V power-in operating {operating}; pin 2 G ground; footprint \"{name}\" {{
                pad 1 rect 1mm x 1mm at 0mm 0mm; pad 2 rect 1mm x 1mm at 0mm 4mm }}; body 1mm x 1mm x 1mm }}\n"
        )
    };
    let far = if volts.starts_with('-') { "-6V..-3V" } else { "3V..6V" };
    let d = design(&format!(
        "{}{}{}device T {{ net V {volts}; net GND ground; a: Lug; far: Far; half: Half; {extra}
            a.P -- V; far.V -- V; half.V -- V; far.G -- GND; half.G -- GND; board {{ size 100mm x 40mm }} }}",
        lug("Lug", 1.0, 1.0),
        load("Far", far),
        load("Half", half_way),
    ));
    let mut l = Layout::default();
    put(&d, &mut l, &[("a", 10.0, 20.0, 0.0), ("half", 50.0, 20.0, 0.0), ("far", 90.0, 20.0, 0.0)]);
    l.tracks.push(Track { net: net(&d, "V"), layer: Copper(0), width_mm, from: (10.0, 20.0), to: (90.0, 20.0) });
    (d, l)
}

fn found(d: &Design, rails: Vec<RailDrop>) -> Vec<(String, Severity, Vec<String>)> {
    let r = PhysicsReport { rails, ..PhysicsReport::default() };
    findings(d, &r).0.into_iter().map(|f| (f.code, f.severity, f.subject)).collect()
}

/// The pin at the end loses most and can stand it. The one halfway loses less and cannot.
#[test]
fn a_pin_that_loses_less_may_need_more() {
    for (volts, half_way, sign) in [("5V", "4.95V..5.5V", 1.0), ("5V", "4.85V..5.5V", 1.0), ("-5V", "-5.5V..-4.95V", -1.0)] {
        let (d, l) = line(volts, half_way, 1.0, "");
        let amps = [(pin(&d, "a.P"), -2.5 * sign), (pin(&d, "far.V"), 2.5 * sign)];
        // The pin halfway hardly takes anything.
        let amps = [amps[0], amps[1], (pin(&d, "half.V"), 1e-6)];
        let rails = rail_drop(&d, &l, &amps);
        let lost = rails[0].worst_volts;
        assert!((0.08..0.13).contains(&lost), "{lost}");
        let wanted = half_way.contains("4.95").then(|| ("P002".into(), Severity::Error, vec!["V".into(), "half.V".into()]));
        let found: Vec<_> = found(&d, rails).into_iter().filter(|f| f.0 == "P002").collect();
        assert_eq!(found, wanted.into_iter().collect::<Vec<_>>(), "{volts} {half_way}");
    }
}

/// One scenario draws a current through a long wide track, the other the same through a
/// short thin one: that loses less and is what gets hot.
#[test]
fn the_densest_copper_counts_in_every_scenario() {
    let d = design(
        "use passive\nuse power/ap2112k\nuse connector/header
        device T {
            net VIN 5V; net V 3.3V; net GND ground; u: Ap2112k33; j: Header4
            u.VIN -- VIN; u.EN -- VIN; u.VOUT -- V; u.GND -- GND; j.P1 -- VIN; j.P2 -- GND
            far: Res(22ohm); near: Res(22ohm)
            far.A -- V; far.B -- GND; near.A -- V; near.B -- GND
            board { size 100mm x 40mm }
        }",
    );
    let mut l = Layout::default();
    put(&d, &mut l, &[("u", 10.0, 20.0, 0.0), ("far", 90.0, 20.0, 0.0), ("near", 20.0, 30.0, 0.0), ("j", 5.0, 5.0, 0.0)]);
    let pad = |path: &str| {
        let r = pin(&d, path);
        let pad = d.footprint(r.part).pads.iter().find(|p| d.pad_pin(r.part, p) == Some(r)).unwrap();
        l.placement(r.part).unwrap().apply((pad.x, pad.y))
    };
    let (from, far, near) = (pad("u.VOUT"), pad("far.A"), pad("near.A"));
    let track = |width_mm: f64, to: (f64, f64)| Track { net: net(&d, "V"), layer: Copper(0), width_mm, from, to };
    l.tracks = vec![track(0.8, far), track(0.15, near)];
    let run = |path: &str, amps: f64| {
        let mut run = quiet_run(&d, 1.0);
        // The regulator passes on what the part takes.
        for path in [path, "u"] {
            run.nodes[0].parts[part(&d, path)].avg_amps = amps;
        }
        run
    };
    let of = |runs: &[SimReport]| rails(&d, &l, runs).into_iter().find(|r| r.net == net(&d, "V")).unwrap();
    let hot = |rail: RailDrop| found(&d, vec![rail]).iter().any(|f| f.0 == "P003" && f.1 == Severity::Error);
    let (long, thin) = (run("far", 1.5), run("near", 1.3));
    assert!(of(std::slice::from_ref(&long)).worst_volts > of(std::slice::from_ref(&thin)).worst_volts);
    assert!(hot(of(std::slice::from_ref(&thin))) && !hot(of(std::slice::from_ref(&long))));
    let both = of(&[long, thin]);
    assert_eq!(both.at, pin(&d, "far.A"));
    assert!(hot(both), "the hot track is forgotten");
    let (layer, x, y) = both.dense_at.unwrap();
    assert!(layer == CopperName::Top && nihilo_geom::point_segment((x, y), from, near) < 0.2, "({x}, {y}) is not on the hot track");
}

/// A regulator may make a little less than its nominal voltage. Together with the copper
/// that can be too little for a pin that would stand either of them alone.
#[test]
fn a_supply_at_its_lowest_loses_in_copper_too() {
    for (least, wanted) in [("3.1V", None), ("3.2V", Some(Severity::Warning)), ("3.24V", Some(Severity::Error))] {
        let (mut d, l) = line("3.3V", &format!("{least}..3.6V"), 1.0, "");
        // The lug feeds the net and promises 3.25 V.
        let a = d.parts[part(&d, "a")].def;
        d.defs[a].pins[0].kind = PinKind::PowerOut;
        d.defs[a].pins[0].operating = Some(Range { min: 3.25, max: 3.35 });
        let rails = rail_drop(&d, &l, &[(pin(&d, "a.P"), -3.5), (pin(&d, "far.V"), 3.5), (pin(&d, "half.V"), 1e-6)]);
        let half = rails[0].tightest.unwrap();
        assert!(half.0 == pin(&d, "half.V") && (0.06..0.09).contains(&half.1), "{half:?}");
        let said = found(&d, rails).into_iter().find(|f| f.0 == "P002" && f.2[1] == "half.V").map(|f| f.1);
        assert_eq!(said, wanted, "{least}");
    }
}

/// A lamp that works from `least` on and a heater, both at the end of one track.
fn beside_a_heater(width_mm: f64, least: f64) -> (Design, Layout) {
    let mut d = design(
        "use passive\nuse led/ws2812b\nuse power/ap2112k\nuse connector/header
        device T {
            net VIN 5V; net V 3.3V; net GND ground; u: Ap2112k33; j: Header4
            u.VIN -- VIN; u.EN -- VIN; u.VOUT -- V; u.GND -- GND; j.P1 -- VIN; j.P2 -- GND
            lamp: Ws2812b; lamp.VDD -- V; lamp.VSS -- GND; heater: Res(22ohm); heater.A -- V; heater.B -- GND
            board { size 100mm x 40mm }
        }",
    );
    let vdd = pin(&d, "lamp.VDD");
    let lamp = d.parts[vdd.part].def;
    d.defs[lamp].pins[vdd.pin].operating = Some(Range { min: least, max: 5.5 });
    let mut l = Layout::default();
    put(&d, &mut l, &[("u", 10.0, 20.0, 0.0), ("j", 5.0, 5.0, 0.0), ("lamp", 90.0, 20.0, 0.0), ("heater", 80.0, 30.0, 0.0)]);
    let pad = |path: &str| {
        let r = pin(&d, path);
        let pad = d.footprint(r.part).pads.iter().find(|p| d.pad_pin(r.part, p) == Some(r)).unwrap();
        l.placement(r.part).unwrap().apply((pad.x, pad.y))
    };
    let (out, vdd, a) = (pad("u.VOUT"), pad("lamp.VDD"), pad("heater.A"));
    for (from, to) in [(out, vdd), (vdd, a)] {
        l.tracks.push(Track { net: net(&d, "V"), layer: Copper(0), width_mm, from, to });
    }
    (d, l)
}

/// Five seconds. The lamp takes 10 mA all the time, the heater its current in each of the
/// given seconds.
fn on_for(d: &Design, amps: f64, seconds: usize) -> SimReport {
    let mut run = quiet_run(d, 5.0);
    let [lamp, heater, u] = ["lamp", "heater", "u"].map(|p| part(d, p));
    let n = &mut run.nodes[0];
    let watts = 0.125 * amps * amps;
    let (share, on) = (seconds as f64 / 5.0, if seconds > 0 { amps } else { 0.0 });
    n.parts[lamp] = PartStress { avg_amps: 0.01, second_amps: 0.01, ..PartStress::default() };
    n.parts[heater] = PartStress {
        avg_amps: share * on,
        avg_watts: share * watts,
        second_amps: on,
        second_watts: if seconds > 0 { watts } else { 0.0 },
        ..PartStress::default()
    };
    n.parts[u] = PartStress { avg_amps: 0.01 + share * on, second_amps: 0.01 + on, ..PartStress::default() };
    if (1..5).contains(&seconds) {
        let mut busy = vec![0.0; d.parts.len()];
        (busy[lamp], busy[heater], busy[u]) = (0.01, on, 0.01 + on);
        n.busy.push(busy);
    }
    run
}

fn judged(d: &Design, l: &Layout, runs: &[SimReport]) -> Vec<Diag> {
    let heat = |watts: &Vec<f64>| nihilo_physics::heat(d, l, watts, d.limits.ambient_c.max);
    let (usual, late) = (watts(d, runs), lasting_watts(d, runs));
    let (thermal, lasting) = (Some(heat(&usual)), late.as_ref().map(heat));
    let of = |watts| Heats { watts, ..Heats::default() };
    let endurance = late.as_ref().map(|late| endurance(d, l, &of(&usual), &of(late), lasting.as_ref().unwrap()));
    findings(d, &PhysicsReport { thermal, lasting, endurance, rails: rails(d, l, runs), ..PhysicsReport::default() }).0
}

/// Whether a pin or a net gets too little for sure.
fn starved(found: &[Diag]) -> bool {
    of(found, "P002").contains(&Severity::Error)
}

fn of(found: &[Diag], code: &str) -> Vec<Severity> {
    found.iter().filter(|f| f.code == code).map(|f| f.severity).collect()
}

/// Volts are lost at once: whoever gets too few of them in one second out of five does not
/// work then, whatever the average says.
#[test]
fn a_second_is_enough_to_lose_volts() {
    let (d, l) = beside_a_heater(1.0, 3.25);
    for (seconds, wanted) in [(0, false), (1, true), (5, true)] {
        let found = judged(&d, &l, &[on_for(&d, 1.5, seconds)]);
        assert_eq!(starved(&found), wanted, "{seconds}: {found:?}");
    }
    let rail = rails(&d, &l, &[on_for(&d, 1.5, 1)]).into_iter().find(|r| r.net == net(&d, "V")).unwrap();
    assert!((rail.amps - 1.51).abs() < 1e-9 && rail.tightest.unwrap().0 == pin(&d, "lamp.VDD"), "{rail:?}");
}

/// Parts that take turns do not lose volts together.
#[test]
fn seconds_are_not_added_up() {
    let (d, l) = beside_a_heater(1.0, 3.25);
    let mut run = on_for(&d, 0.7, 1);
    let [lamp, heater] = ["lamp", "heater"].map(|p| part(&d, p));
    let n = &mut run.nodes[0];
    (n.parts[lamp].avg_amps, n.parts[lamp].second_amps) = (0.14, 0.7);
    n.busy[0][lamp] = 0.0;
    assert!(!starved(&judged(&d, &l, &[run.clone()])));
    run.nodes[0].busy[0][lamp] = 0.7;
    assert!(starved(&judged(&d, &l, &[run.clone()])));
    run.nodes[0].busy[0][heater] = 0.0;
    assert!(!starved(&judged(&d, &l, &[run])));
}

/// Copper and parts take longer than a second to get as hot as they ever do. What is on for a
/// moment is no error, but somebody has to know what happens if it stays on.
#[test]
fn heat_that_may_last_is_a_warning() {
    let (d, l) = beside_a_heater(0.3, 3.0);
    for (seconds, copper, part) in
        [(0, None, None), (1, Some(Severity::Warning), Some(Severity::Warning)), (5, Some(Severity::Error), Some(Severity::Error))]
    {
        let found = judged(&d, &l, &[on_for(&d, 2.0, seconds)]);
        assert_eq!(of(&found, "P003"), Vec::from_iter(copper), "{seconds}: {found:?}");
        let board: Vec<&Diag> = found.iter().filter(|f| f.code == "P001" && f.subject == ["board"]).collect();
        assert_eq!(board.iter().map(|f| f.severity).collect::<Vec<_>>(), Vec::from_iter(part), "{seconds}: {found:?}");
        let said = found.iter().filter(|f| f.code != "P002" && f.message.contains("if ") && f.message.contains("lasted")).count();
        assert_eq!(said, found.iter().filter(|f| f.code != "P002" && seconds == 1).count(), "{found:?}");
        // The seconds that are said are those after which it is that hot.
        for f in found.iter().filter(|f| f.code == "P001" && seconds == 1) {
            let after = f.data["seconds"].as_f64().unwrap();
            let said = if after < 1.0 { ", too hot within a second".into() } else { format!(", too hot after {after:.0} s") };
            assert!(f.message.ends_with(&said), "{f:?}");
            let runs = [on_for(&d, 2.0, 1)];
            let (usual, late) = (watts(&d, &runs), lasting_watts(&d, &runs).unwrap());
            let of = |watts| Heats { watts, ..Heats::default() };
            let r = heat_after(&d, &l, &of(&usual), &of(&late), d.limits.ambient_c.max, after);
            let hot = match f.subject[0].as_str() {
                "board" => f64::from(r.board_c.iter().copied().fold(f32::MIN, f32::max)),
                path => r.parts.iter().find(|p| p.part == d.part_by_path(path).unwrap()).unwrap().junction_c,
            };
            let limit = f.data["limit_c"].as_f64().unwrap();
            println!("{}: {hot:.1} C after {after:.1} s, limit {limit}", f.subject[0]);
            assert!((hot - limit).abs() < 0.02 * (limit - r.ambient_c), "{hot} {limit}");
        }
    }
    // A scenario in which it stays on says it for good, whatever the others say.
    let found = judged(&d, &l, &[on_for(&d, 2.0, 1), on_for(&d, 2.0, 5)]);
    assert_eq!(of(&found, "P003"), [Severity::Error]);
    assert!(of(&found, "P001").iter().all(|s| *s == Severity::Error), "{found:?}");
    // Nor does a harmless second say anything.
    assert_eq!(judged(&d, &l, &[on_for(&d, 0.05, 1)]).len(), 0);
}

/// A second is enough for thin copper that carries what a motor takes when it is blocked.
#[test]
fn a_second_is_enough_for_thin_copper() {
    let (d, l) = beside_a_heater(0.3, 3.0);
    for (amps, wanted) in [(2.0, Severity::Warning), (5.0, Severity::Error)] {
        let found = judged(&d, &l, &[on_for(&d, amps, 1)]);
        assert_eq!(of(&found, "P003"), [wanted], "{found:?}");
        let said = found.iter().any(|f| f.code == "P003" && f.message.contains("within it"));
        assert_eq!(said, wanted == Severity::Error, "{found:?}");
    }
}

/// A transistor that switches what hangs on a connector, 3 A of it.
fn switch(extra: &str, volts: &str) -> (Design, Layout) {
    let d = design(&format!(
        "use passive\nuse transistor/ao3400a\nuse connector/header\nuse diode/smf5v0a\n{}device T {{
            net VM 5V; net SW{volts}; net GND ground; net ON; a: Lug; a.P -- VM; b: Lug; b.P -- GND
            q: Ao3400a; q.D -- SW; q.S -- GND; q.G -- ON; pull: Res(100k); pull.A -- ON; pull.B -- GND
            j: Header4; j.P1 -- VM; j.P2 -- SW; {extra}
            board {{ size 100mm x 40mm }} }}",
        lug("Lug", 1.0, 1.0),
    ));
    let mut l = Layout::default();
    let mut at =
        vec![("a", 5.0, 5.0, 0.0), ("b", 5.0, 35.0, 0.0), ("q", 20.0, 20.0, 0.0), ("pull", 20.0, 32.0, 0.0), ("j", 80.0, 20.0, 0.0)];
    if extra.contains("fly") {
        at.push(("fly", 50.0, 30.0, 0.0));
    }
    if extra.contains("k:") {
        at.push(("k", 80.0, 34.0, 0.0));
    }
    put(&d, &mut l, &at);
    (d, l)
}

fn joined(d: &Design, l: &mut Layout, width_mm: f64, ends: &[&str]) {
    let pad = |path: &str| {
        let r = pin(d, path);
        let pad = d.footprint(r.part).pads.iter().find(|p| d.pad_pin(r.part, p) == Some(r)).unwrap();
        l.placement(r.part).unwrap().apply((pad.x, pad.y))
    };
    let points: Vec<_> = ends.iter().map(|p| pad(p)).collect();
    for to in &points[1..] {
        l.tracks.push(Track { net: net(d, "SW"), layer: Copper(0), width_mm, from: points[0], to: *to });
    }
}

fn carrying(d: &Design, loads: &[(&str, f64)]) -> SimReport {
    let mut run = quiet_run(d, 5.0);
    for (path, amps) in loads {
        run.nodes[0].parts[part(d, path)].avg_amps = *amps;
    }
    run
}

/// The router lays a net of which the source says no current as thin as a signal, whatever a
/// transistor sends through it.
#[test]
fn a_switched_load_gets_its_copper_hot() {
    for (volts, width, amps, wanted) in [
        ("", 0.2, 3.0, Some(Severity::Error)),
        (" 5V", 0.2, 3.0, Some(Severity::Error)),
        ("", 0.2, 0.9, Some(Severity::Warning)),
        ("", 3.0, 3.0, None),
        ("", 0.2, 0.02, None),
    ] {
        let (d, mut l) = switch("", volts);
        joined(&d, &mut l, width, &["q.D", "j.P2"]);
        let sw = net(&d, "SW");
        let rails: Vec<RailDrop> = rails(&d, &l, &[carrying(&d, &[("q", amps)])]).into_iter().filter(|r| r.net == sw).collect();
        assert!(rails.iter().all(|r| (r.amps - amps).abs() < 1e-9 && r.paths == Paths::Through), "{rails:?}");
        // Signals that carry next to nothing are not even reported.
        assert_eq!(rails.is_empty(), volts.is_empty() && amps < 0.1);
        let found = findings(&d, &PhysicsReport { rails, ..PhysicsReport::default() }).0;
        assert_eq!(of(&found, "P003"), Vec::from_iter(wanted), "{volts} {width} {amps}: {found:?}");
        // The current decides about the copper; a voltage would say something about the device.
        let advice = |words: &str| found.iter().any(|f| f.help.as_ref().unwrap().contains(words));
        assert_eq!(advice(&format!("`net SW amps {}`", format_si(amps, Unit::Ampere))), wanted.is_some());
        assert!(!advice("`net SW 5V"));
        assert_eq!(of(&found, "P002"), [], "{found:?}");
    }
}

/// Where a run leaves open which way the current goes, it is no more than a warning.
#[test]
fn a_guess_is_no_error() {
    let fly = "fly: Smf5v0a; fly.A -- SW; fly.K -- VM;";
    let two = "k: Header4; k.P1 -- VM; k.P2 -- SW;";
    for (extra, ends, loads, guessed) in [
        // The rest can only go to the connector.
        (fly, vec!["q.D", "j.P2", "fly.A"], vec![("q", 3.0), ("fly", 0.1)], false),
        // To which of the two connectors?
        (two, vec!["q.D", "j.P2", "k.P2"], vec![("q", 5.0)], true),
    ] {
        let (d, mut l) = switch(extra, "");
        joined(&d, &mut l, 0.2, &ends);
        let rails: Vec<RailDrop> = rails(&d, &l, &[carrying(&d, &loads)]).into_iter().filter(|r| r.net == net(&d, "SW")).collect();
        assert_eq!((rails.len(), rails[0].paths == Paths::Assumed), (1, guessed), "{rails:?}");
        let found = findings(&d, &PhysicsReport { rails, ..PhysicsReport::default() }).0;
        assert_eq!(of(&found, "P003"), [if guessed { Severity::Warning } else { Severity::Error }], "{found:?}");
        assert_eq!(found[0].help.as_ref().unwrap().contains("assumption"), guessed);
    }
}

/// 3 A in a track of 0.6 mm: on bare laminate it gets far too warm. Over ground on the other side it does
/// not, nor does a neck of 1 mm in a wide track, whatever the formula for a track by itself says of
/// both. What the solver has here is held against finite elements and measurements elsewhere.
#[test]
fn a_track_is_not_alone_on_its_board() {
    let (d, bare) = switch("", "");
    let run = [carrying(&d, &[("q", 3.0)])];
    let of_board = |l: &Layout| {
        let alone: Vec<RailDrop> = rails(&d, l, &run).into_iter().filter(|r| r.net == net(&d, "SW")).collect();
        let solved = warmed(&d, l, &run, alone.clone());
        let said = |rails| of(&findings(&d, &PhysicsReport { rails, ..PhysicsReport::default() }).0, "P003");
        println!("{:?} K, {:?} instead of {:?}", solved[0].solved_kelvin, said(solved.clone()), said(alone.clone()));
        (said(alone), said(solved))
    };
    let mut thin = bare.clone();
    joined(&d, &mut thin, 0.6, &["q.D", "j.P2"]);
    assert_eq!(of_board(&thin), (vec![Severity::Error], vec![Severity::Error]));

    let mut over = thin.clone();
    over.pours.push(Pour { net: net(&d, "GND"), layer: Copper(1), polygons: vec![rectangle(1.0, 1.0, 98.0, 38.0)] });
    assert_eq!(of_board(&over), (vec![Severity::Error], vec![Severity::Warning]));

    // Whoever knows the currents himself is told the same.
    let mut supply = d.clone();
    supply.nets[net(&d, "SW")].kind = NetKind::Power;
    let given = rail_drop(&supply, &over, &[(pin(&d, "j.P2"), -3.0), (pin(&d, "q.D"), 3.0)]);
    let given = given.iter().find(|r| r.net == net(&d, "SW")).unwrap().solved_kelvin.unwrap();
    assert!((22.0..29.0).contains(&given), "{given}");

    let mut neck = bare.clone();
    joined(&d, &mut neck, 4.0, &["q.D", "j.P2"]);
    let all = neck.tracks.pop().unwrap();
    let on = |share: f64| (all.from.0 + share * (all.to.0 - all.from.0), all.from.1 + share * (all.to.1 - all.from.1));
    let half = 0.5 / (all.to.0 - all.from.0).hypot(all.to.1 - all.from.1);
    let round = 4.0 * half;
    neck.tracks.push(Track { to: on(0.5 - half - round), ..all });
    neck.tracks.push(Track { from: on(0.5 + half + round), ..all });
    neck.tracks.push(Track { from: on(0.5 - half - round), to: on(0.5 + half + round), width_mm: 0.5, ..all });
    assert_eq!(of_board(&neck), (vec![Severity::Error], vec![]));
}

/// What the router is told before there is a layout is what the finding asks for afterwards.
#[test]
fn enough_copper_and_no_more() {
    let (d, bare) = switch("", "");
    let run = [carrying(&d, &[("q", 3.0)])];
    let all = demands(&d, &run);
    let [need] = &all[..] else { panic!("{all:?}") };
    assert!(need.net == net(&d, "SW") && (need.amps - 3.0).abs() < 1e-9, "{need:?}");
    assert_eq!(need.pins.iter().map(|p| p.0).collect::<Vec<_>>(), [pin(&d, "j.P2"), pin(&d, "q.D")]);
    for (share, wanted) in [(1.02, None), (0.85, Some(Severity::Warning))] {
        let mut l = bare.clone();
        joined(&d, &mut l, share * need.width_mm, &["q.D", "j.P2"]);
        let rails: Vec<RailDrop> = rails(&d, &l, &run).into_iter().filter(|r| r.net == need.net).collect();
        let found = findings(&d, &PhysicsReport { rails, ..PhysicsReport::default() }).0;
        assert_eq!(of(&found, "P003"), Vec::from_iter(wanted), "{share}: {found:?}");
        // The finding names the same width, rounded up.
        for f in found.iter().filter(|f| f.code == "P003") {
            let wide = f.data["wide_mm"].as_f64().unwrap();
            assert!(wide >= need.width_mm && wide < need.width_mm + 0.1 + 1e-9, "{wide} {need:?}");
            assert!(f.help.as_ref().unwrap().starts_with(&format!("3A takes copper {wide:.1} mm wide")), "{f:?}");
        }
    }
    assert_eq!(demands(&d, &[carrying(&d, &[("q", 0.3)])]), []);

    // For 10 A, 10 K and 35 um calculators after IPC-2221 say 283 mils, 7.2 mm. The chart of IPC-2152
    // has (117.555 x 10^-0.913 + 1.15) x 10^(0.84 x 10^-0.108 + 1.159) = 1011 square mils, 18.6 mm.
    // What others measured on wide tracks lies between the two, see `published.rs`.
    let ten = demands(&d, &[carrying(&d, &[("q", 10.0)])]);
    println!("{:.2} mm and {} vias for 10 A", ten[0].width_mm, ten[0].vias);
    assert!((7.2..18.6).contains(&ten[0].width_mm));
    // One via of 0.25 mm with 8.55 A was measured to be 4 K warmer than its track.
    assert_eq!(ten[0].vias, 2);
}

/// Whoever has laid a motor's current through a thin track does not move the parts around.
#[test]
fn hot_copper_is_not_blamed_on_the_parts() {
    let (d, l) = beside_a_heater(0.3, 3.0);
    for (copper_watts, wanted) in [(0.1, false), (50.0, true)] {
        let mut thermal = nihilo_physics::heat(&d, &l, &watts(&d, &[on_for(&d, 2.0, 5)]), d.limits.ambient_c.max);
        thermal.copper_watts = copper_watts;
        let found = findings(&d, &PhysicsReport { thermal: Some(thermal), ..PhysicsReport::default() }).0;
        let help: Vec<bool> =
            found.iter().filter(|f| f.code == "P001").map(|f| f.help.as_ref().unwrap().contains("widen what `P003`")).collect();
        assert!(!help.is_empty() && help.iter().all(|h| *h == wanted), "{copper_watts}: {found:?}");
    }
}

/// Header4 states 3 A for each contact.
#[test]
fn a_contact_carries_what_it_is_made_for() {
    let two = "k: Header4; k.P1 -- VM; k.P2 -- SW;";
    for (extra, usual, second, limit, wanted) in [
        ("", 1.0, 1.0, None, vec![]),
        ("", 2.9, 2.9, None, vec![]),
        ("", 3.5, 3.5, None, vec![("j.P2", Severity::Error)]),
        ("", 1.0, 3.5, None, vec![("j.P2", Severity::Warning)]),
        ("", 1.0, 3.5, Some(5.0), vec![("j.P2", Severity::Warning)]),
        ("", 1.0, 5.5, Some(5.0), vec![("j.P2", Severity::Error)]),
        // Nobody says to which of the two the load goes.
        (two, 5.0, 5.0, None, vec![]),
        (two, 7.0, 7.0, None, vec![("j.P2", Severity::Warning), ("k.P2", Severity::Warning)]),
    ] {
        let (mut d, _) = switch(extra, "");
        let j = part(&d, "j");
        let def = d.parts[j].def;
        d.defs[def].ratings.peak_amps = limit;
        let mut run = carrying(&d, &[("q", usual)]);
        let mut busy = vec![0.0; d.parts.len()];
        busy[part(&d, "q")] = second;
        run.nodes[0].busy.push(busy);
        let found = findings(&d, &PhysicsReport { contacts: contacts(&d, &[run]), ..PhysicsReport::default() }).0;
        let found: Vec<(&str, Severity)> = found.iter().map(|f| (f.subject[0].as_str(), f.severity)).collect();
        assert_eq!(found, wanted, "{usual} and {second} A, {limit:?}");
    }
}

/// 20 A in a track of a signal, 100 A in each millimetre of its width. If it gave no heat away,
/// it would reach the 300 C at which laminate goes after the time of Onderdonk's formula, from 25 C:
/// 33 (I / A)^2 t = log10((300 - 25) / (234 + 25) + 1), A in circular mils.
#[test]
fn how_long_copper_lasts() {
    let (mut d, mut l) = switch("", "");
    d.limits.ambient_c.max = 25.0;
    joined(&d, &mut l, 0.2, &["q.D", "j.P2"]);
    let of = |usual: f64, second: f64| {
        let mut run = carrying(&d, &[("q", usual)]);
        let mut busy = vec![0.0; d.parts.len()];
        busy[part(&d, "q")] = second;
        run.nodes[0].busy.push(busy);
        let found = findings(&d, &PhysicsReport { rails: rails(&d, &l, &[run]), ..PhysicsReport::default() }).0;
        let x = found.into_iter().find(|f| f.code == "P003").unwrap();
        (x.message.clone(), x.data["burns_seconds"].as_f64())
    };
    let (said, seconds) = of(20.0, 20.0);
    let circular_mils = 0.2 * 0.035 / 5.067e-4;
    let alone = f64::log10((300.0 - 25.0) / (234.0 + 25.0) + 1.0) / (33.0 * (20.0f64 / circular_mils).powi(2));
    println!("{said}; Onderdonk {alone:.4} s");
    let seconds = seconds.unwrap();
    assert!(said.contains("and burns off the board after") && seconds > 0.98 * alone && seconds < 1.5 * alone, "{seconds}");
    let (said, _) = of(0.1, 20.0);
    assert!(said.starts_with("in its worst second") && said.contains("and burns off the board after"), "{said}");
    let (said, none) = of(3.0, 3.0);
    assert!(said.contains("K warmer than the board") && none.is_none(), "{said}");
}

/// A net for 10 A of which nobody ever sees more than 4.9 A was judged by a quarter of its heat. The
/// busiest scenario counts, and in it the busiest second.
#[test]
fn the_current_it_is_made_for() {
    let (d, _) = switch("", " amps 10A");
    let run = |name: &str, usual: f64, second: f64| {
        let mut run = carrying(&d, &[("q", usual)]);
        run.scenario = name.into();
        let mut busy = vec![0.0; d.parts.len()];
        busy[part(&d, "q")] = second;
        run.nodes[0].busy.push(busy);
        run
    };
    let said = |d: &Design, runs: &[SimReport]| {
        let r = PhysicsReport { stated: stated(d, runs), ..PhysicsReport::default() };
        findings(d, &r).0.into_iter().map(|f| (f.code, f.severity, f.message)).collect::<Vec<_>>()
    };
    let light = said(&d, &[run("idle", 0.1, 0.1), run("turn", 2.0, 4.9), run("stop", 1.0, 1.0)]);
    let text =
        "SW is made for 10A, and 4.9A is the most that any scenario brings (`turn`): P001, P002 and P003 have judged no more than that";
    assert_eq!(light, [("P013".into(), Severity::Warning, text.into())]);
    assert_eq!(said(&d, &[run("turn", 2.0, 4.9), run("stall", 2.0, 5.1)]), []);
    // Whoever states nothing is told nothing.
    assert_eq!(said(&switch("", "").0, &[run("idle", 0.1, 0.1)]), []);
    let silent = said(&d, &[]);
    assert!(silent[0].2.contains("no scenario tells what flows in it"), "{silent:?}");
}
