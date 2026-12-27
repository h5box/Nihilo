//! Against numbers that others have measured.

mod support;

use nihilo_ir::*;
use nihilo_physics::pulse::{CHARS_C, Strip};
use nihilo_physics::rest::Barrel;
use nihilo_physics::*;
use support::*;

fn within(what: &str, value: f64, low: f64, high: f64) {
    println!("{what}: {value:.1}, expected {low} to {high}");
    assert!((low..=high).contains(&value), "{what}: {value:.1} is not in {low}..{high}");
}

/// Kelvin above the room of a straight track of 100 mm that carries `amps`.
fn track_rise(width: f64, amps: f64, expected: f64) -> f64 {
    // A land as long as the track gives its heat to the copper evenly.
    let mut d = design(&format!("{}device T {{ net V 3.3V; net GND ground; a: Lug; a.P -- V }}", lug("Lug", 100.0, width)));
    (d.board.width_mm, d.board.height_mm) = (110.0, 60.0);
    let mut l = Layout::default();
    put(&d, &mut l, &[("a", 55.0, 30.0, 0.0)]);
    let mut watts = vec![0.0; d.parts.len()];
    let warm = 1.0 + 3.93e-3 * (expected + 5.0);
    watts[part(&d, "a")] = amps * amps * 1.724e-8 * warm / 35e-6 * 100.0 / width;
    heat(&d, &l, &watts, 25.0).parts[0].board_c - 25.0
}

/// The current itself warms the track: as much as its resistance says at the temperature that it
/// gets, and as if a land gave that heat to the copper evenly.
#[test]
fn a_track_warmed_by_its_current() {
    for (width, amps) in [(0.5, 2.0), (2.0, 5.0)] {
        let small = lug("Lug", 0.5, 0.5);
        let mut d = design(&format!("{small}device T {{ net V 3.3V; net GND ground; a: Lug; b: Lug; a.P -- V; b.P -- V }}"));
        (d.board.width_mm, d.board.height_mm) = (110.0, 60.0);
        let mut l = Layout::default();
        put(&d, &mut l, &[("a", 5.0, 30.0, 0.0), ("b", 105.0, 30.0, 0.0)]);
        l.pours.push(Pour { net: net(&d, "V"), layer: Copper::TOP, polygons: vec![rectangle(5.0, 30.0 - width / 2.0, 100.0, width)] });
        let copper = copper_heat_at(&d, &l, net(&d, "V"), &[(pin(&d, "a.P"), -amps), (pin(&d, "b.P"), amps)]);
        let r = heat_with(&d, &l, &Heats { watts: &vec![0.0; d.parts.len()], copper: &copper, ..Heats::default() }, 25.0);
        // The same heat by way of a land as long as the track.
        let mut land = design(&format!("{}device T {{ net V 3.3V; net GND ground; a: Lug; a.P -- V }}", lug("Lug", 100.0, width)));
        (land.board.width_mm, land.board.height_mm) = (110.0, 60.0);
        let mut under = Layout::default();
        put(&land, &mut under, &[("a", 55.0, 30.0, 0.0)]);
        let mut watts = vec![0.0; land.parts.len()];
        watts[part(&land, "a")] = r.copper_watts;
        let even = heat(&land, &under, &watts, 25.0);
        let middle = 30 * r.columns + 55;
        let [ours, theirs] = [&r, &even].map(|r| f64::from(r.board_c[middle]) - 25.0);
        let warm = 1.0 + 3.93e-3 * (even.parts[0].board_c - 20.0);
        let exact = amps * amps * 1.724e-8 * warm / 35e-6 * 100.0 / width;
        println!("{width} mm, {amps} A: {:.3} W of {exact:.3}, {ours:.2} K of {theirs:.2}, {:.1e}", r.copper_watts, r.imbalance);
        assert!((r.copper_watts / exact - 1.0).abs() < 0.02 && (ours / theirs - 1.0).abs() < 0.02 && r.imbalance < 1e-3);
    }
}

/// IPC-2221 for outer layers: amperes = 0.048 K^0.44 (square mils)^0.725. The chart
/// of IPC-2152 for tracks in general: square mils = (117.555 K^-0.913 + 1.15) x
/// amperes^(0.84 K^-0.108 + 1.159), after a fit published by smps.us.
#[test]
fn tracks_of_ipc() {
    let rise = 20.0f64;
    for width in [0.25, 0.5, 1.0, 2.0] {
        let mils: f64 = width * 35e-3 / 6.4516e-4;
        let old = 0.048 * rise.powf(0.44) * mils.powf(0.725);
        let new = (mils / (117.555 * rise.powf(-0.913) + 1.15)).powf(1.0 / (0.84 * rise.powf(-0.108) + 1.159));
        for (name, amps, low, high) in [("IPC-2221", old, 0.7, 1.5), ("IPC-2152", new, 0.75, 1.25)] {
            let what = format!("{width} mm at the {amps:.2} A of {name} for {rise} K");
            within(&what, track_rise(width, amps, rise), low * rise, high * rise);
        }
    }
}

/// The same two charts against the formula for a track by itself. It has to follow the newer one.
#[test]
fn tracks_by_themselves() {
    for rise in [10.0f64, 20.0, 30.0] {
        for width_mm in [0.25, 0.5, 1.0, 2.0, 5.0] {
            let mils: f64 = width_mm * 35e-3 / 6.4516e-4;
            let new = (mils / (117.555 * rise.powf(-0.913) + 1.15)).powf(1.0 / (0.84 * rise.powf(-0.108) + 1.159));
            let s = Strip { width_mm, copper_um: 35.0, board_mm: 1.6 };
            within(&format!("{width_mm} mm at {new:.2} A for {rise} K"), s.rise(new, 25.0), 0.8 * rise, 1.15 * rise);
            assert!((s.width_for(new, s.rise(new, 25.0), 25.0) / width_mm - 1.0).abs() < 1e-6);
        }
    }
}

/// Brooks and Adam, "Thermal modeling", PCD&F, February 2016: tracks of 15 cm that change the side
/// through one via of 10 mils, FR-4 of 1.5 mm, still air. The board was cut and its copper
/// measured: 2.1 mils above and 2.9 below. The room is not stated; 25 C are taken.
#[test]
fn tracks_and_vias_of_brooks_and_adam() {
    const COPPER_UM: f64 = 2.5 * 25.4;
    // Millimetres, amperes, and the measured temperatures of track and via.
    for (width_mm, amps, track, via) in
        [(0.69, 4.75, 66.0, 64.5), (0.69, 6.65, 114.0, 109.0), (5.1, 4.75, 30.5, 31.5), (5.1, 8.55, 40.5, 44.5)]
    {
        let s = Strip { width_mm, copper_um: COPPER_UM, board_mm: 1.5 };
        let ours = s.rise(amps, 25.0);
        within(&format!("track of {width_mm} mm with {amps} A"), ours, 0.75 * (track - 25.0), 1.4 * (track - 25.0));
        let more = Barrel { drill_mm: 0.254, long_mm: 1.5, copper_um: COPPER_UM, board_mm: 1.5 }.rise(amps, 25.0);
        within(&format!("its via against the track with {amps} A"), more, (via - track).max(0.0), (via - track).max(0.0) + 8.0);
    }
}

/// Texas Instruments, SBOA533A: tracks of 3 inches ordered with 35 um, cut and measured with 62, 62 and
/// 42 um. Read off its curves: 8 to 9.5 K, 10 to 20 K and 21 K.
#[test]
fn wide_tracks_of_texas_instruments() {
    for (width_mm, copper_um, amps, low, high) in
        [(2.5, 62.0, 5.0, 8.0, 9.5), (5.0, 62.0, 10.0, 10.0, 20.0), (44.0, 42.0, 50.0, 21.0, 21.0)]
    {
        let s = Strip { width_mm, copper_um, board_mm: 1.6 };
        within(&format!("{width_mm} mm with {amps} A"), s.rise(amps, 25.0), low, 1.35 * high);
    }
}

/// Brooks and Adam, "How do traces fuse/melt": 15 mils of half an ounce with 6 A are gone after
/// 2.75 s. The laminate under them goes first, and with it the way for the heat.
#[test]
fn a_track_that_burns_off() {
    let s = Strip { width_mm: 0.381, copper_um: 17.5, board_mm: 1.6 };
    let seconds = s.lasts(6.0, 22.0, CHARS_C, 100.0).unwrap();
    within("seconds until it burns off", seconds, 2.75 / 3.0, 2.75);
}

/// Vishay, document 28844: chip resistors on the test board of EN 140400, FR4 of
/// 100 x 65 x 1.4 mm with tracks of 2 mm. Between film and air 250 K/W for 0603 and
/// 157 K/W for 1206. In its picture a 0603 with 0.2 W at 23 C has 73 C in its film
/// and 62 to 64 C at its solder.
#[test]
fn resistors_on_their_makers_board() {
    for (name, (long, wide), (pad, at), film) in [("0603", (1.6, 0.8), (0.9, 0.85), 250.0), ("1206", (3.2, 1.6), (1.1, 1.6), 157.0)] {
        let mut d = design(&format!(
            "part R {{ class resistor; pin 1 A passive; pin 2 B passive
                footprint \"{name}\" {{
                    pad 1 rect {pad}mm x {wide}mm at -{at}mm 0mm
                    pad 2 rect {pad}mm x {wide}mm at {at}mm 0mm
                }}
                body {long}mm x {wide}mm x 0.5mm
            }}
            device T {{ net V 3.3V; net GND ground; r: R; r.A -- V; r.B -- GND }}"
        ));
        (d.board.width_mm, d.board.height_mm, d.board.thickness_mm) = (100.0, 65.0, 1.4);
        let mut l = Layout::default();
        put(&d, &mut l, &[("r", 50.0, 32.5, 0.0)]);
        for (net, side) in [(net(&d, "V"), -1.0), (net(&d, "GND"), 1.0)] {
            let track = |from: f64, to: f64| Track {
                net,
                layer: Copper(0),
                width_mm: 2.0,
                from: (50.0 + side * from, 32.5),
                to: (50.0 + side * to, 32.5),
            };
            // Round ends stay clear of the body.
            l.tracks.push(track(at + 0.8, 45.0));
        }
        let mut watts = vec![0.0; d.parts.len()];
        watts[part(&d, "r")] = 0.2;
        let r = heat(&d, &l, &watts, 23.0);
        within(&format!("{name}, film to air, K/W"), (r.parts[0].junction_c - 23.0) / 0.2, 0.75 * film, 1.25 * film);
        if name == "0603" {
            within("solder of 0603 at 0.2 W, K", r.parts[0].board_c - 23.0, 0.75 * 40.0, 1.25 * 40.0);
        }
    }
}

/// AO3400A, SOT-23: its datasheet states 100 K/W typically and 125 at most on a
/// square inch of copper, 2 ounces.
#[test]
fn transistor_on_its_makers_board() {
    let mut d = design(
        "use transistor/ao3400a, connector/header
        device T { net V 3.3V; net GND ground; q: Ao3400a; j: Header4; q.S -- GND; q.G -- j.P1; q.D -- V; j.P2 -- V; j.P3 -- GND }",
    );
    (d.board.width_mm, d.board.height_mm, d.board.corner_mm, d.board.copper_um) = (25.4, 25.4, 0.0, 70.0);
    let mut l = Layout::default();
    put(&d, &mut l, &[("q", 12.7, 12.7, 0.0)]);
    l.pours = vec![Pour { net: net(&d, "V"), layer: Copper(0), polygons: vec![rectangle(0.0, 0.0, 25.4, 25.4)] }];
    let mut watts = vec![0.0; d.parts.len()];
    watts[part(&d, "q")] = 1.0;
    let r = heat(&d, &l, &watts, 25.0);
    within("junction to air of AO3400A, K/W", r.parts[0].junction_c - 25.0, 0.75 * 100.0, 1.25 * 100.0);
}

/// A transistor with a die pad, 5 x 6 mm (Infineon BSC014N06NS): 0.8 K/W at most from junction to
/// the pad below, and 50 K/W at most to still air on 40 x 40 x 1.5 mm of FR4 with 6 cm2 of 70 um
/// copper on one side, a board that the datasheet of its sister BSC014N06NSSC describes. Six tenths of the latter would lie inside the package by the general rule.
#[test]
fn transistor_with_a_die_pad() {
    let mut d = design(
        "part Fet { class transistor; pin 1 S passive; pin 2 D passive; rating { theta-ja 50C/W; theta-jb 0.8C/W }
            footprint \"F\" { pad 1 rect 4mm x 1mm at 0mm -2.6mm; pad 2 rect 4.6mm x 4.2mm at 0mm 1mm }
            body 5mm x 6mm x 1mm }
        device T { net V 3.3V; net GND ground; q: Fet; q.D -- V; q.S -- GND }",
    );
    (d.board.width_mm, d.board.height_mm, d.board.thickness_mm, d.board.corner_mm, d.board.copper_um) = (40.0, 40.0, 1.5, 0.0, 70.0);
    let mut l = Layout::default();
    put(&d, &mut l, &[("q", 20.0, 9.0, 0.0)]);
    l.pours = vec![Pour { net: net(&d, "V"), layer: Copper(0), polygons: vec![rectangle(7.75, 8.0, 24.5, 24.5)] }];
    let r = heat(&d, &l, &[1.0], 25.0);
    let p = r.parts[0];
    within("junction to air with a die pad, K/W", p.junction_c - 25.0, 0.75 * 50.0, 1.1 * 50.0);
    assert!((p.junction_c - p.board_c - 0.8).abs() < 1e-6);
}

/// The board of ROHM's note 64AN140E, "TO252 Package Thermal Resistance Information": 76.2 x 114.3 mm, 70 um of finished copper. The land of the tab is 7 x 7 mm; three
/// tracks of 0.254 mm lead down to the edge, which cool a bare land by a tenth; copper on
/// top starts at the lower edge of the land, copper below lies around its middle or like that on top. 3 K/W inside,
/// for the note's own curve stands at 3.7 to 5 K/W after 10 to 100 ms. The note does not say what the part weighs; Diodes Inc. states
/// 0.33 g for this package ("TO252 (DPAK) Package Information").
struct Rohm {
    d: Design,
    l: Layout,
}

const TAB: (f64, f64) = (38.1, 78.9);

impl Rohm {
    fn new(top: (f64, f64), below: Option<Polygon>, vias: usize, pitch: f64) -> Rohm {
        let mut d = design(
            "part Fet { class transistor; pin 1 A passive; pin 2 T passive; pin 3 B passive; mass 0.33g; rating { theta-ja 132C/W; theta-jb 3C/W }
                footprint \"F\" { pad 1 rect 1.5mm x 2.5mm at -2.3mm -6.25mm; pad 2 rect 7mm x 7mm at 0mm 0mm; pad 3 rect 1.5mm x 2.5mm at 2.3mm -6.25mm }
                body 6.5mm x 9.5mm x 2.5mm }
            device T { net V 3.3V; net GND ground; q: Fet; q.T -- V; q.A -- GND; q.B -- GND }",
        );
        (d.board.width_mm, d.board.height_mm, d.board.corner_mm, d.board.copper_um) = (76.2, 114.3, 0.0, 70.0);
        d.board.thickness_mm = if below.is_some() { 1.6 } else { 1.57 };
        let mut l = Layout::default();
        put(&d, &mut l, &[("q", TAB.0, TAB.1, 0.0)]);
        let v = net(&d, "V");
        let mut pour = |layer, shape| l.pours.push(Pour { net: v, layer, polygons: vec![shape] });
        pour(Copper(0), flush(top));
        if let Some(r) = below {
            pour(Copper(1), r);
        }
        // As drawn, from the middle of the land.
        let mut lead = |net, points: &[(f64, f64)]| {
            for ends in points.windows(2) {
                let [from, to] = [ends[0], ends[1]].map(|(x, y)| (TAB.0 + x, TAB.1 + y));
                l.tracks.push(Track { net, layer: Copper(0), width_mm: 0.254, from, to });
            }
        };
        let edge = 1.0 - TAB.1;
        for side in [-1.0, 1.0] {
            lead(net(&d, "GND"), &[(2.3 * side, -6.25), (2.3 * side, -56.0), (6.0 * side, -60.0), (6.0 * side, edge)]);
        }
        lead(v, &[(3.4, -3.3), (7.0, -3.3), (10.0, -6.0), (10.0, edge)]);
        let (columns, rows) = if vias == 2 { (2, 1) } else { (vias.isqrt(), vias.isqrt()) };
        for i in 0..vias {
            let at = |i: usize, n: usize| (i as f64 - (n - 1) as f64 / 2.0) * pitch;
            let (x_mm, y_mm) = (TAB.0 + at(i % columns, columns), TAB.1 + at(i / columns, rows));
            l.vias.push(Via { net: v, x_mm, y_mm, drill_mm: 0.3, diameter_mm: 0.5 });
        }
        Rohm { d, l }
    }

    fn kelvin(&self) -> f64 {
        heat(&self.d, &self.l, &[1.0], 25.0).parts[0].junction_c - 25.0
    }
}

/// Width and height on top, as drawn: from the lower edge of the land upwards.
fn flush((wide, high): (f64, f64)) -> Polygon {
    rectangle(TAB.0 - wide / 2.0, TAB.1 - 3.5, wide, high)
}

fn around(side: f64) -> Polygon {
    rectangle(TAB.0 - side / 2.0, TAB.1 - side / 2.0, side, side)
}

const LAND: (f64, f64) = (7.0, 7.0);
/// Of 300, 600 and 1200 mm2.
const TOPS: [(f64, f64); 3] = [(20.0, 15.0), (30.0, 20.0), (40.0, 30.0)];

/// Still air, 1 W, K/W read out of the drawings of the note at the areas of which it shows a board.
#[test]
fn boards_of_rohm() {
    let mut all = Vec::new();
    let mut one = |what: String, measured: f64, board: Rohm| {
        let share = board.kelvin() / measured;
        println!("{what}: {:.1} instead of {measured}", share * measured);
        all.push(share);
    };
    for (top, measured) in [LAND, TOPS[0], TOPS[1], TOPS[2]].into_iter().zip([131.0, 62.0, 47.0, 35.0]) {
        one(format!("on top {top:?}"), measured, Rohm::new(top, None, 0, 0.0));
    }
    for (side, measured) in [(10.0, 91.0), (24.5, 53.0), (34.6, 43.0), (74.2, 30.0)] {
        one(format!("land, below {side}"), measured, Rohm::new(LAND, Some(around(side)), 36, 1.2));
    }
    for (top, measured) in [LAND, TOPS[0], TOPS[1], TOPS[2]].into_iter().zip([97.0, 51.0, 40.0, 31.0]) {
        one(format!("both {top:?}"), measured, Rohm::new(top, Some(flush(top)), 36, 1.2));
    }
    let by_vias = [(0, 71.0), (1, 68.0), (2, 62.0), (4, 57.0), (9, 50.0), (25, 44.0), (36, 43.0)];
    for (vias, measured) in by_vias {
        one(format!("{vias} vias"), measured, Rohm::new(LAND, Some(around(34.6)), vias, if vias == 36 { 1.2 } else { 1.6 }));
    }
    let mean = all.iter().sum::<f64>() / all.len() as f64;
    let ends = all.iter().fold((f64::MAX, 0.0f64), |(a, b), s| (a.min(*s), b.max(*s)));
    println!("mean {mean:.3}, {ends:?}");
    assert!((mean - 1.0).abs() < 0.1 && ends.0 > 0.75 && ends.1 < 1.25);
}

/// Single pulses of the same note: kelvin for one watt after so many seconds. On a land with little copper the part holds
/// much of the heat at first: taken for weightless it would be 61 K after ten seconds, and 33 were measured.
#[test]
fn pulses_of_rohm() {
    let boards = [
        (Rohm::new(TOPS[0], None, 0, 0.0), [17.0, 43.0]),
        (Rohm::new(TOPS[2], None, 0, 0.0), [14.0, 26.0]),
        (Rohm::new(LAND, Some(around(74.2)), 36, 1.2), [14.0, 23.0]),
        (Rohm::new(LAND, None, 0, 0.0), [33.0, 98.0]),
    ];
    for (n, (board, measured)) in boards.iter().enumerate() {
        let of = |watts| Heats { watts, ..Heats::default() };
        for (seconds, measured) in [10.0, 100.0].into_iter().zip(measured) {
            let r = heat_after(&board.d, &board.l, &of(&[0.0]), &of(&[1.0]), 25.0, seconds);
            let kelvin = r.parts[0].junction_c - 25.0;
            within(&format!("board {n} after {seconds} s, K"), kelvin, 0.85 * measured, 1.3 * measured);
        }
    }
}

/// AMS1117 on six boards of 1.6 mm with 35 um of copper, table 1 of its maker's datasheet, which states
/// 15 K/W from the junction to the tab and still air. Square millimetres on top, below, and of the board,
/// all taken as squares.
#[test]
fn boards_of_the_ams1117() {
    let mut all = Vec::new();
    for (top, below, board, measured) in [
        (2500.0f64, 2500.0f64, 2500.0f64, 55.0),
        (1000.0, 2500.0, 2500.0, 55.0),
        (225.0, 2500.0, 2500.0, 65.0),
        (100.0, 2500.0, 2500.0, 80.0),
        (1000.0, 1000.0, 1000.0, 60.0),
        (1000.0, 0.0, 1000.0, 65.0),
    ] {
        let mut d = design(
            "part Ldo { class regulator; pin 1 A passive; pin 2 T passive; pin 3 B passive; pin 4 T2 passive; rating { theta-ja 90C/W; theta-jb 15C/W }
                footprint \"F\" { pad 1 rect 1mm x 1.5mm at -2.3mm -3.1mm; pad 2 rect 1mm x 1.5mm at 0mm -3.1mm; pad 3 rect 1mm x 1.5mm at 2.3mm -3.1mm
                    pad 4 rect 3.3mm x 1.5mm at 0mm 3.1mm }
                body 6.5mm x 3.5mm x 1.6mm }
            device T { net V 3.3V; net GND ground; q: Ldo; q.T -- V; q.T2 -- V; q.A -- GND; q.B -- GND }",
        );
        let side = board.sqrt();
        (d.board.width_mm, d.board.height_mm, d.board.corner_mm, d.board.copper_um) = (side, side, 0.0, 35.0);
        let mut l = Layout::default();
        let middle = side / 2.0;
        put(&d, &mut l, &[("q", middle, middle, 0.0)]);
        for (layer, area) in [(Copper(0), top), (Copper(1), below)] {
            if area > 0.0 {
                let wide = area.sqrt();
                let low = middle - wide / 2.0;
                l.pours.push(Pour { net: net(&d, "V"), layer, polygons: vec![rectangle(low, low, wide, wide)] });
            }
        }
        let kelvin = heat(&d, &l, &[1.0], 25.0).parts[0].junction_c - 25.0;
        within(&format!("AMS1117, {top}/{below}/{board} mm2, K/W"), kelvin, 0.8 * measured, 1.25 * measured);
        all.push(kelvin / measured);
    }
    let mean = all.iter().sum::<f64>() / all.len() as f64;
    println!("mean {mean:.3}");
    assert!((0.95..1.2).contains(&mean));
}

/// AP2112K, SOT-25: 184 K/W from junction to air without a heatsink, by its
/// datasheet. The board of the sample is about as good as that.
#[test]
fn regulator_of_the_sample() {
    let (mut d, l) = sentinel();
    d.enclosure = None;
    let mut watts = vec![0.0; d.parts.len()];
    let ldo = part(&d, "usb.ldo");
    watts[ldo] = 0.3;
    let r = heat(&d, &l, &watts, 25.0);
    let hot = r.parts.iter().find(|p| p.part == ldo).unwrap();
    within("junction to air of the sample's regulator, K/W", (hot.junction_c - 25.0) / 0.3, 0.75 * 184.0, 1.25 * 184.0);
}

/// Makers of cabinets calculate with 3.5 W/m2K for plastics to 5.5 for painted steel
/// between the air inside and the room (Rittal, AutomationDirect).
#[test]
fn cabinets() {
    for (material, wall) in [("PC", 3.0), ("ALU", 1.5)] {
        let mut d = design(&format!("{}device T {{ net V 3.3V; net GND ground; a: Lug; a.P -- V }}", lug("Lug", 150.0, 100.0)));
        (d.board.width_mm, d.board.height_mm) = (280.0, 180.0);
        let e = EnclosureSpec { wall_mm: wall, gap_mm: 10.0, above_mm: 200.0, material: material.into(), ..EnclosureSpec::default() };
        d.enclosure = Some(e);
        let mut l = Layout::default();
        put(&d, &mut l, &[("a", 140.0, 90.0, 0.0)]);
        let mut watts = vec![0.0; d.parts.len()];
        watts[part(&d, "a")] = 25.0;
        let r = heat_at(&d, &l, &watts, 25.0, 4.0);
        let (x, y, z) = d.outer_mm().unwrap();
        let area = (x * y + 2.0 * (x + y) * z) * 1e-6;
        let found = 25.0 / (area * (r.inside_c - 25.0));
        within(&format!("{material} cabinet of {x:.0} x {y:.0} x {z:.0} mm, W/m2K"), found, 3.5, 5.5);
    }
}

/// Phoenix Contact, datasheet of housing 1019723: polycarbonate, 125 x 87 x 47 mm. A
/// board of 100 x 62 mm in it, heated evenly, gives off 3.83 W when it is 30 K
/// warmer than the room. Nothing passes the plane of the board, so a half of the
/// housing with half of the heat is one of ours, which stands on its floor.
#[test]
fn half_a_housing() {
    let mut d = design(&format!("{}device T {{ net V 3.3V; net GND ground; a: Lug; a.P -- V }}", lug("Lug", 100.0, 62.0)));
    (d.board.width_mm, d.board.height_mm, d.board.corner_mm) = (100.0, 62.0, 0.0);
    let e = EnclosureSpec { wall_mm: 2.0, gap_mm: 10.5, below_mm: 0.0, above_mm: 16.9, material: "PC".into(), ..EnclosureSpec::default() };
    d.enclosure = Some(e);
    let mut l = Layout::default();
    put(&d, &mut l, &[("a", 50.0, 31.0, 0.0)]);
    let mut watts = vec![0.0; d.parts.len()];
    watts[part(&d, "a")] = 3.83 / 2.0;
    let r = heat(&d, &l, &watts, 25.0);
    println!("{:?} mm, inside {:.1} C", d.outer_mm().unwrap(), r.inside_c);
    within("board in half a housing, K", r.parts[0].board_c - 25.0, 0.75 * 30.0, 1.25 * 30.0);
}
