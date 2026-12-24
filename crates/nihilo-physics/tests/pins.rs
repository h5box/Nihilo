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
    l.tracks.push(Track { net: net(&d, "V"), layer: Layer::Top, width_mm, from: (10.0, 20.0), to: (90.0, 20.0) });
    (d, l)
}

fn found(d: &Design, rails: Vec<RailDrop>) -> Vec<(String, Severity, Vec<String>)> {
    let r = PhysicsReport { thermal: None, rails, edges: Vec::new(), emissions: Vec::new() };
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
    let track = |width_mm: f64, to: (f64, f64)| Track { net: net(&d, "V"), layer: Layer::Top, width_mm, from, to };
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
    let (long, thin) = (run("far", 1.5), run("near", 1.1));
    assert!(of(std::slice::from_ref(&long)).worst_volts > of(std::slice::from_ref(&thin)).worst_volts);
    assert!(hot(of(std::slice::from_ref(&thin))) && !hot(of(std::slice::from_ref(&long))));
    let both = of(&[long, thin]);
    assert_eq!(both.at, pin(&d, "far.A"));
    assert!(hot(both), "the hot track is forgotten");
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
