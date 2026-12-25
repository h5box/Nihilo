//! Distances between nets with many volts between them.

mod support;

use nihilo_ir::*;
use nihilo_physics::spacing::{Cover, least_mm};
use nihilo_physics::{findings, spacings};
use support::{design, lug, net, put, quiet_run, rectangle};

/// Two tracks side by side, `gap` apart, and two lands of 2 mm with the same between them.
fn board(gap: f64, layer: Copper) -> (Design, Layout) {
    let mut d = design(&format!(
        "{}device T {{ net HV 5V; net LV 3.3V; net GND ground; a: Lug; b: Lug; a.P -- HV; b.P -- LV; board {{ size 60mm x 40mm }} }}",
        lug("Lug", 2.0, 2.0)
    ));
    d.board.layers = 4;
    let mut l = Layout::default();
    // The lands are far apart unless the test is about them.
    put(&d, &mut l, &[("a", 10.0, 30.0, 0.0), ("b", 50.0, 30.0, 0.0)]);
    for (name, y) in [("HV", 10.0), ("LV", 10.2 + gap)] {
        l.tracks.push(Track { net: net(&d, name), layer, width_mm: 0.2, from: (10.0, y), to: (30.0, y) });
    }
    (d, l)
}

/// `low` and `high` of each of the two nets.
fn found(d: &Design, l: &Layout, hv: (f64, f64), lv: (f64, f64)) -> (Vec<Spacing>, Vec<Severity>) {
    let mut run = quiet_run(d, 1.0);
    for (name, (low, high)) in [("HV", hv), ("LV", lv)] {
        let n = &mut run.nodes[0].nets[net(d, name)];
        (n.min_volts, n.max_volts) = (low, high);
    }
    let all = spacings(d, l, &[run]);
    let said = findings(d, &PhysicsReport { spacings: all.clone(), ..PhysicsReport::default() }).0;
    said.iter().for_each(|x| println!("{}", x.message));
    (all, said.iter().filter(|x| x.code == "P011").map(|x| x.severity).collect())
}

/// IPC-2221B, table 6-1: 0.13 mm under the mask and 0.1 mm inside for 31 to 100 V.
#[test]
fn tracks_side_by_side() {
    use Severity::{Error, Warning};
    let (inner, outer) = (Copper(1), Copper(0));
    let cases = [
        (outer, 0.12, 48.0, vec![Error]),
        (outer, 0.2, 48.0, vec![Warning]),
        (outer, 0.31, 48.0, vec![]),
        (outer, 0.12, 30.0, vec![]),
        (outer, 0.35, 120.0, vec![Error]),
        (outer, 0.45, 120.0, vec![]),
        (inner, 0.09, 48.0, vec![Error]),
        (inner, 0.11, 48.0, vec![]),
    ];
    for (layer, gap, volts, wanted) in cases {
        let (d, l) = board(gap, layer);
        let (all, said) = found(&d, &l, (0.0, volts), (0.0, 0.0));
        assert_eq!(said, wanted, "{gap} mm, {volts} V");
        for x in all {
            assert!((x.gap_mm - gap).abs() < 1e-9 && !x.bare && x.at.0 >= 9.9 && x.at.0 <= 30.1 && (x.at.1 - 10.1).abs() < 0.31, "{x:?}");
        }
    }
}

/// A gate driver has twenty pairs of nets with 34 V between them, and one `clearance` made all of them.
#[test]
fn many_pairs_are_one_warning() {
    let (d, l) = board(0.2, Copper(0));
    let near = found(&d, &l, (0.0, 48.0), (0.0, 0.0)).0[0];
    let gnd = net(&d, "GND");
    let closer = Spacing { nets: (near.nets.0, gnd), gap_mm: 0.15, ..near };
    let broken = Spacing { nets: (near.nets.1, gnd), gap_mm: 0.1, ..near };
    let said = findings(&d, &PhysicsReport { spacings: vec![near, closer, broken], ..PhysicsReport::default() }).0;
    assert_eq!(said.iter().map(|x| x.severity).collect::<Vec<_>>(), [Severity::Error, Severity::Warning]);
    assert_eq!(said[1].subject, ["HV", "GND"]);
    assert!(said[1].message.contains("0.15 mm") && said[1].message.ends_with("; the same goes for HV and LV"), "{}", said[1].message);
    assert_eq!(said[1].data["others"][0]["numbers"]["gap_mm"], near.gap_mm);
}

/// Both swing from 0 to 48 V: they may do so together or in turns, and nobody knows.
#[test]
fn what_is_possible_is_no_error() {
    let (d, l) = board(0.12, Copper(0));
    let (all, said) = found(&d, &l, (0.0, 48.0), (0.0, 48.0));
    assert_eq!((said, all[0].least_volts, all[0].most_volts), (vec![Severity::Warning], 0.0, 48.0));
    // A boot supply rides 10 V above its switch: 58 V apart by the extremes, 10 for sure.
    let (all, said) = found(&d, &l, (10.0, 58.0), (0.0, 48.0));
    assert_eq!((said, all[0].least_volts, all[0].most_volts), (vec![Severity::Warning], 10.0, 58.0));
}

/// Lands are bare: 0.4 mm up to 50 V, 0.5 up to 100. Areas are covered.
#[test]
fn lands_and_areas() {
    let (d, mut l) = board(5.0, Copper(0));
    l.placements[1].x_mm = 12.45;
    let (all, said) = found(&d, &l, (0.0, 80.0), (0.0, 0.0));
    assert!(said == [Severity::Error] && all[0].bare && (all[0].gap_mm - 0.45).abs() < 1e-9, "{all:?}");
    assert_eq!(found(&d, &l, (0.0, 48.0), (0.0, 0.0)).1, [Severity::Warning]);

    let (d, mut l) = board(5.0, Copper(0));
    l.pours.push(Pour { net: net(&d, "LV"), layer: Copper(0), polygons: vec![rectangle(40.0, 5.0, 10.0, 10.0)] });
    l.pours.push(Pour { net: net(&d, "HV"), layer: Copper(0), polygons: vec![rectangle(50.1, 8.0, 5.0, 2.0)] });
    let (all, said) = found(&d, &l, (0.0, 80.0), (0.0, 0.0));
    assert!(said == [Severity::Error] && !all[0].bare && (all[0].gap_mm - 0.1).abs() < 1e-9, "{all:?}");
    assert!((all[0].at.0 - 50.05).abs() < 0.06 && all[0].at.1 >= 8.0 && all[0].at.1 <= 10.0, "{all:?}");
}

/// The example of the standard: 600 V inside a board, 0.25 mm + 100 x 0.0025 mm.
#[test]
fn above_the_table() {
    assert!((least_mm(Cover::Laminate, 600.0) - 0.5).abs() < 1e-12);
}
