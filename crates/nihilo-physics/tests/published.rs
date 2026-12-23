//! Against numbers that others have measured.

mod support;

use nihilo_ir::*;
use nihilo_physics::*;
use support::*;

/// Rise of a straight track on a bare board by IPC-2221: amperes = 0.048 K^0.44
/// (square mils)^0.725 on an outer layer.
#[test]
fn track_after_ipc_2221() {
    for (width, board) in [(0.25, 80.0), (0.5, 80.0), (1.0, 80.0), (2.0, 80.0), (1.0, 40.0), (1.0, 20.0)] {
        for rise in [10.0f64, 20.0, 30.0] {
            let mils: f64 = width * 35e-3 / 6.4516e-4;
            let amps = 0.048 * rise.powf(0.44) * mils.powf(0.725);
            // A land as long as the track gives its heat to the copper evenly.
            let mut d = design(&format!("{}device T {{ net V 3.3V; net GND ground; a: Lug; a.P -- V }}", lug("Lug", 100.0, width)));
            (d.board.width_mm, d.board.height_mm) = (110.0, board);
            let mut l = Layout::default();
            put(&d, &mut l, &[("a", 55.0, board / 2.0, 0.0)]);
            let mut watts = vec![0.0; d.parts.len()];
            let warm = 1.0 + 3.93e-3 * (rise + 5.0);
            watts[part(&d, "a")] = amps * amps * 1.724e-8 * warm / 35e-6 * 100.0 / width;
            let r = heat(&d, &l, &watts, 25.0);
            println!(
                "{width} mm on {board}: {amps:.2} A, {:.3} W: {:.1} K instead of {rise}",
                watts[part(&d, "a")],
                r.parts[0].board_c - 25.0
            );
        }
    }
}

/// A SOT-23 transistor on a square inch of copper, 2 ounces: its datasheet states
/// 100 K/W typically and 125 at most.
#[test]
fn transistor_on_its_makers_board() {
    let mut d = design(
        "use transistor/ao3400a, connector/header
        device T { net V 3.3V; net GND ground; q: Ao3400a; j: Header4; q.S -- GND; q.G -- j.P1; q.D -- V; j.P2 -- V; j.P3 -- GND }",
    );
    (d.board.width_mm, d.board.height_mm, d.board.corner_mm, d.board.copper_um) = (25.4, 25.4, 0.0, 70.0);
    for (name, sides) in [("one side", vec![Layer::Top]), ("both sides", vec![Layer::Top, Layer::Bottom])] {
        let mut l = Layout::default();
        put(&d, &mut l, &[("q", 12.7, 12.7, 0.0)]);
        l.pours = sides.into_iter().map(|layer| Pour { net: 0, layer, polygons: vec![rectangle(0.0, 0.0, 25.4, 25.4)] }).collect();
        let mut watts = vec![0.0; d.parts.len()];
        watts[part(&d, "q")] = 1.0;
        let r = heat(&d, &l, &watts, 25.0);
        println!("{name}: {:?}", r.parts);
    }
}
