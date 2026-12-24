//! Heat sinks as a source states them.

mod support;

use nihilo_ir::{Design, Layout};
use nihilo_physics::{findings, heat};
use support::{design, lug, put};

/// A part of 5 W in the middle of a board of 50 x 40 mm, and one with leads beside it.
fn board(sink: &str, leads_at: (f64, f64)) -> (Design, Layout) {
    let d = design(&format!(
        "{}use connector/header
        device T {{ net V 3.3V; net GND ground; hot: Lug; j: Header4; hot.P -- V; j.P1 -- V; j.P2 -- GND; j.P3 -- GND; j.P4 -- GND
            board {{ {sink} }} }}",
        lug("Lug", 8.0, 8.0)
    ));
    let mut l = Layout::default();
    put(&d, &mut l, &[("hot", 25.0, 20.0, 0.0), ("j", leads_at.0, leads_at.1, 0.0)]);
    (d, l)
}

/// Most of the heat goes into a good heat sink. It gets as warm as its own resistance says, with
/// what a motor puts into it, and so nothing on the board is colder than it.
#[test]
fn takes_the_heat_away() {
    let hottest = |sink: &str| {
        let (d, l) = board(sink, (45.0, 35.0));
        let r = heat(&d, &l, &[5.0, 0.0], 25.0);
        assert!(r.imbalance < 1e-3 && r.sinks.iter().all(|s| s.in_the_way.is_empty()));
        (r.parts[0].board_c, r.sinks)
    };
    let (bare, none) = hottest("");
    let (cool, one) = hottest("heatsink bottom 20mm x 20mm at 25mm 20mm 4C/W through 0.5C/W");
    let (shared, two) = hottest("heatsink bottom 20mm x 20mm at 25mm 20mm 4C/W through 0.5C/W with 8W");
    println!("{bare:.1} C bare, {cool:.1} C with {one:?}, {shared:.1} C with {two:?}");
    assert!(none.is_empty() && cool < bare - 50.0);
    assert!((one[0].sink_c - 25.0 - 4.0 * one[0].watts).abs() < 0.05 && one[0].watts > 4.0 && one[0].watts < 5.0);
    assert!((two[0].sink_c - 25.0 - 4.0 * (two[0].watts + 8.0)).abs() < 0.05 && two[0].watts < one[0].watts);
    // 8 W warm it by 32 K; the board loses a part of that by giving less into it.
    assert!(shared - cool > 16.0 && shared - cool < 32.0);
}

#[test]
fn leads_hold_it_off() {
    let (d, l) = board("heatsink bottom 20mm x 20mm at 25mm 20mm 4C/W through 0.5C/W", (30.0, 27.0));
    let r = nihilo_ir::PhysicsReport { thermal: Some(heat(&d, &l, &[1.0, 0.0], 25.0)), ..Default::default() };
    let found = findings(&d, &r).0;
    assert!(found.iter().any(|x| x.code == "P010" && x.subject == ["j"]), "{found:?}");
}
