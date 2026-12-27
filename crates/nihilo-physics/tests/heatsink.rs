//! Heat sinks as a source states them.

mod support;

use nihilo_ir::{Copper, Design, Face, Layout, Pour};
use nihilo_physics::{findings, heat};
use support::{design, lug, put, rectangle};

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

/// Copper all over, 3 mm above a plate: still air that is warm above, and radiation between two faces of 0.9. With four spacers around its screws the
/// heat has five ways side by side. What the board gives to the room does not count, and so only the drop to the plate is looked at.
#[test]
fn a_plate_behind_air() {
    let of = |on: &str| {
        let sink = format!("size 40mm x 40mm; screws \"M3\" inset 5mm; heatsink bottom 40mm x 40mm at 20mm 20mm 2C/W gap 3mm {on}");
        let (mut d, mut l) = board(&sink, (33.0, 20.0));
        // So thick that all of it is as warm: in thin copper the heat crowds around the spacers, and nobody works that out by hand.
        d.board.copper_um = 5000.0;
        l.pours = [0, 1].map(|side| Pour { net: 0, layer: Copper(side), polygons: vec![rectangle(0.0, 0.0, 40.0, 40.0)] }).to_vec();
        // Lower than the gap, and on the side of the plate: that side is the warmer one, which the picture shows.
        l.placements[0].face = Face::Bottom;
        let r = heat(&d, &l, &[3.0, 0.0], 25.0);
        assert!(r.imbalance < 1e-3 && r.sinks[0].in_the_way.is_empty());
        let mean = r.board_c.iter().map(|c| f64::from(*c)).sum::<f64>() / r.board_c.len() as f64;
        (mean, r.sinks[0].clone(), d)
    };
    let holes = |d: &Design| 4.0 * std::f64::consts::PI / 4.0 * d.board.holes[0].drill_mm.powi(2);
    let mut last = 1e3;
    for (on, metal) in [("", None), ("on steel spacers 6mm", Some(15.0)), ("on aluminium spacers 6mm", Some(167.0))] {
        let (board, sink, d) = of(on);
        assert!((sink.sink_c - 25.0 - 2.0 * sink.watts).abs() < 0.02, "{sink:?}");
        // 0.0263 W/mK at 300 K, growing with the power 0.8 of the temperature; 5.67e-8 W/m2K4.
        let (a, b) = (board + 273.15, sink.sink_c + 273.15);
        let air = 0.0263 * ((a + b) / 600.0).powf(0.8) / 3e-3;
        let glow = 5.67e-8 * (a * a + b * b) * (a + b) / (2.0 / 0.9 - 1.0);
        let through = metal.map_or(0.0, |k| (4.0 * std::f64::consts::PI * 9.0 - holes(&d)) * 1e-6 / (3e-3 / k + 2e-4));
        let right = ((air + glow) * (1600.0 - holes(&d)) * 1e-6 + through) * (board - sink.sink_c);
        println!("{on}: board {board:.2} C, plate {:.2} C, {:.3} W, by hand {right:.3} W", sink.sink_c, sink.watts);
        assert!((sink.watts / right - 1.0).abs() < 0.04, "{} {right}", sink.watts);
        assert!(board < last - 1.0);
        last = board;
    }
}

/// What is higher than the gap touches the plate; what is lower does not.
#[test]
fn what_is_higher_than_the_gap() {
    let blocked = |gap: &str| {
        let (d, mut l) = board(&format!("heatsink bottom 20mm x 20mm at 25mm 20mm 4C/W gap {gap}"), (45.0, 35.0));
        l.placements[0].face = Face::Bottom;
        heat(&d, &l, &[1.0, 0.0], 25.0).sinks[0].in_the_way.len()
    };
    assert_eq!((blocked("0.5mm"), blocked("5mm")), (1, 0));
}
