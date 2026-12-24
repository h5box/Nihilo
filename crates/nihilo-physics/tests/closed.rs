//! Fields with a closed solution.

mod support;

use nihilo_geom::{Shape, intersect, point_segment, subtract};
use nihilo_ir::*;
use nihilo_physics::rail_drop_at;
use std::f64::consts::PI;
use support::*;

/// Ohms per square of 35 um copper at 40 C, the default for the warmest room.
const SQUARE: f64 = 1.724e-8 * (1.0 + 3.93e-3 * 20.0) / 35e-6;

/// Two lands of a supply net.
fn two_lugs(width: f64, height: f64) -> Design {
    design(&format!(
        "{}device T {{ net V 3.3V; net GND ground; a: Lug; b: Lug; a.P -- V; b.P -- V; board {{ size 60mm x 40mm }} }}",
        lug("Lug", width, height)
    ))
}

/// 2 A from the first land to the second.
fn through(d: &Design, l: &Layout, cell: f64) -> RailDrop {
    let r = rail_drop_at(d, l, &[(pin(d, "a.P"), -2.0), (pin(d, "b.P"), 2.0)], cell);
    assert_eq!(r.len(), 1);
    assert_eq!((r[0].net, r[0].amps, r[0].at), (net(d, "V"), 2.0, pin(d, "b.P")));
    r[0]
}

fn close(value: f64, exact: f64, share: f64) {
    assert!((value / exact - 1.0).abs() < share, "{value} instead of {exact}: {:.2} %", 100.0 * (value / exact - 1.0));
}

/// A strip between two lands as wide as itself, straight and at an angle, as a
/// track and as a pour.
#[test]
fn strip() {
    for (degrees, width) in [(0.0, 3.0), (27.0, 3.0), (0.0, 0.3), (45.0, 0.3), (81.0, 0.3)] {
        let d = two_lugs(1.0, width);
        let mut l = Layout::default();
        let (s, c) = f64::sin_cos(f64::to_radians(degrees));
        let ends = [(30.0 - 13.0 * c, 20.0 - 13.0 * s), (30.0 + 13.0 * c, 20.0 + 13.0 * s)];
        put(&d, &mut l, &[("a", ends[0].0, ends[0].1, degrees), ("b", ends[1].0, ends[1].1, degrees)]);
        if width < 1.0 {
            l.tracks.push(Track { net: net(&d, "V"), layer: Layer::Top, width_mm: width, from: ends[0], to: ends[1] });
        } else {
            let strip = Shape::rect((30.0, 20.0), (26.0, width), degrees, 0.0).polygon(0.0).into();
            l.pours.push(Pour { net: net(&d, "V"), layer: Layer::Top, polygons: vec![strip] });
        }
        for cell in [0.2, 0.1] {
            let r = through(&d, &l, cell);
            close(r.worst_volts, 2.0 * SQUARE * 25.0 / width, 0.005);
            close(r.amps_per_mm, 2.0 / width, 0.005);
            let (layer, x, y) = r.dense_at.unwrap();
            assert!(layer == Layer::Top && point_segment((x, y), ends[0], ends[1]) < width / 2.0 + cell, "({x}, {y})");
        }
    }
}

/// Half a ring between two lands at its straight ends: the current runs in
/// circles, denser on the inside.
#[test]
fn ring() {
    let d = two_lugs(6.0, 1.0);
    let mut l = Layout::default();
    // Lands from radius 4 to 10, their upper sides on the diameter.
    put(&d, &mut l, &[("a", 23.0, 9.5, 0.0), ("b", 37.0, 9.5, 0.0)]);
    let disc = |r: f64| vec![Shape::disc((30.0, 10.0), 2.0 * r).polygon(0.001).into()];
    let half = intersect(&subtract(&disc(10.0), &disc(4.0)), &[rectangle(0.0, 10.0, 60.0, 30.0)]);
    l.pours.push(Pour { net: net(&d, "V"), layer: Layer::Top, polygons: half });
    let exact = SQUARE * PI / (10.0f64 / 4.0).ln();
    let errors = [0.4, 0.2, 0.1].map(|cell| through(&d, &l, cell).worst_volts / 2.0 / exact - 1.0);
    println!("ring: {errors:.4?}");
    assert!(errors[1].abs() < 0.005 && errors[2].abs() < 0.003, "{errors:?}");
    // Between the mean over the innermost half millimetre and that on the rim.
    let around = 2.0 / (10.0f64 / 4.0).ln();
    for cell in [0.25, 0.1] {
        let densest = through(&d, &l, cell).amps_per_mm;
        assert!(((4.5f64 / 4.0).ln() / 0.5..1.01 / 4.0).contains(&(densest / around)), "{}", densest / around);
    }
}

/// Ohms, in squares over pi, that the four rims of a sheet add between two points:
/// the potential of all their mirror images.
fn rims((width, height): (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let far = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).hypot(p.1 - q.1);
    let mut sum = 0.0;
    for (m, n) in (-30..=30).flat_map(|m| (-30..=30).map(move |n| (m, n))) {
        for (sx, sy) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
            if (m, n, sx, sy) != (0, 0, 1.0, 1.0) {
                let image = |p: (f64, f64)| (sx * p.0 + 2.0 * m as f64 * width, sy * p.1 + 2.0 * n as f64 * height);
                sum += far(b, image(a)).ln() - far(a, image(a)).ln() - far(b, image(b)).ln() + far(a, image(b)).ln();
            }
        }
    }
    sum / 2.0
}

/// Two round lands in a wide sheet: the potential around both is that of two line
/// charges, wherever they lie on the grid.
#[test]
fn two_points_in_a_sheet() {
    for (dx, dy) in [(0.0, 0.0), (0.05, 0.1), (0.1, 0.1), (0.03, 0.17)] {
        for diameter in [0.336, 0.6, 1.0] {
            let mut d = two_lugs(diameter, diameter);
            let pads = d.defs.iter_mut().flat_map(|d| &mut d.footprints).flat_map(|f| &mut f.pads);
            pads.for_each(|p| p.shape = PadShape::Circle);
            let mut l = Layout::default();
            let (a, b) = ((27.0 + dx, 20.0 + dy), (33.0 + dx, 20.0 + dy));
            put(&d, &mut l, &[("a", a.0, a.1, 0.0), ("b", b.0, b.1, 0.0)]);
            l.pours.push(Pour { net: net(&d, "V"), layer: Layer::Top, polygons: vec![rectangle(0.0, 0.0, 60.0, 40.0)] });
            let exact = SQUARE / PI * ((6.0f64 / diameter).acosh() + rims((60.0, 40.0), a, b));
            // Never more than a fiftieth of a square per point.
            let error = through(&d, &l, 0.2).worst_volts / 2.0 - exact;
            println!("{diameter} mm at {dx} {dy}: {:.2} % or {:.4} squares", 100.0 * error / exact, error / SQUARE);
            assert!(error.abs() < 0.04 * SQUARE);
        }
    }
}

/// A strip that changes sides through a row of vias. Each of them stands in a strip
/// of its own, as wide as their `pitch`, whose sides mirror it: the potential is
/// rho I (ln |2 sinh(pi z / pitch)| / 2 pi - x / 2 pitch) and a dipole that keeps
/// its rim, of radius r, at one voltage. From there to a place x before the row that
/// makes rho (x / pitch - ln(2 pi r / pitch) / 2 pi - pi / 2 (r / pitch)^2).
#[test]
fn vias_in_parallel() {
    const WIDTH: f64 = 6.0;
    const REACH: f64 = 8.0;
    let d = two_lugs(1.0, WIDTH);
    let v = net(&d, "V");
    for drill_mm in [0.3, 0.6] {
        let rim = drill_mm / 2.0 + 0.018;
        let barrel = SQUARE * 35e-6 * 1.6e-3 / (PI * (drill_mm * 1e-3 + 18e-6) * 18e-6);
        for count in [1, 2, 4] {
            let mut l = Layout::default();
            put(&d, &mut l, &[("a", 20.0 - REACH - 0.5, 20.0, 0.0), ("b", 20.0 + REACH + 0.5, 20.0, 0.0)]);
            l.placements.iter_mut().find(|p| p.part == part(&d, "b")).unwrap().layer = Layer::Bottom;
            let strip = |x: f64| vec![rectangle(x, 20.0 - WIDTH / 2.0, REACH + 6.0, WIDTH)];
            l.pours.push(Pour { net: v, layer: Layer::Top, polygons: strip(20.0 - REACH) });
            l.pours.push(Pour { net: v, layer: Layer::Bottom, polygons: strip(14.0) });
            let pitch = WIDTH / f64::from(count);
            l.vias.extend((0..count).map(|i| {
                let y_mm = 20.0 - WIDTH / 2.0 + pitch * (f64::from(i) + 0.5);
                Via { net: v, x_mm: 20.0, y_mm, drill_mm, diameter_mm: drill_mm + 0.3 }
            }));
            let around = -(2.0 * PI * rim / pitch).ln() / (2.0 * PI) - PI / 2.0 * (rim / pitch).powi(2);
            let exact = 2.0 * SQUARE * (REACH / WIDTH + around / f64::from(count)) + barrel / f64::from(count);
            let found = [0.2, 0.1].map(|cell| through(&d, &l, cell).worst_volts / 2.0);
            println!("{count} vias of {drill_mm} mm: {:.4?} mohm, exact {:.4}", found.map(|r| r * 1e3), exact * 1e3);
            found.iter().for_each(|r| close(*r, exact, 0.005));
        }
    }
}
