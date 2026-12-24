//! Copper in more than two layers and the vias between them.

mod support;

use nihilo_geom::Shape;
use nihilo_ir::*;
use nihilo_physics::{findings, rail_drop_at};
use support::*;

/// Ohms per square of a foil of so many micrometres at 40 C.
fn square(um: f64) -> f64 {
    1.724e-8 * (1.0 + 3.93e-3 * 20.0) / (um * 1e-6)
}

fn four_layers() -> Design {
    let lug = lug("Lug", 1.0, 3.0);
    let mut d = design(&format!(
        "{lug}device T {{ net V 3.3V; net GND ground; a: Lug; b: Lug; a.P -- V; b.P -- V; board {{ size 80mm x 40mm }} }}"
    ));
    d.board.layers = 4;
    d
}

/// From the first land down through `vias` in a row across the current, `long` millimetres along
/// layer `below`, and up again.
fn detour(d: &Design, below: Copper, long: f64, vias: usize) -> Layout {
    let mut l = Layout::default();
    let (left, right) = (15.0, 15.0 + long);
    put(d, &mut l, &[("a", left - 8.0, 20.0, 0.0), ("b", right + 8.0, 20.0, 0.0)]);
    let v = net(d, "V");
    let mut strip = |layer, from: f64, to: f64| {
        let shape = Shape::rect(((from + to) / 2.0, 20.0), (to - from, 3.0), 0.0, 0.0).polygon(0.0);
        l.pours.push(Pour { net: v, layer, polygons: vec![shape.into()] });
    };
    strip(Copper::TOP, left - 8.0, left + 1.0);
    strip(below, left - 1.0, right + 1.0);
    strip(Copper::TOP, right - 1.0, right + 8.0);
    for x_mm in [left, right] {
        for i in 0..vias {
            let y_mm = 20.0 + ((i as f64 + 0.5) / vias as f64 - 0.5) * 3.0;
            l.vias.push(Via { net: v, x_mm, y_mm, drill_mm: 0.3, diameter_mm: 0.5 });
        }
    }
    l
}

const AMPS: f64 = 6.0;

fn drop(d: &Design, l: &Layout) -> RailDrop {
    rail_drop_at(d, l, &[(pin(d, "a.P"), -AMPS), (pin(d, "b.P"), AMPS)], 0.1)[0]
}

/// A longer way costs its squares: more of them in the thinner foil inside.
#[test]
fn every_layer_has_its_own_foil() {
    let d = four_layers();
    for (layer, um) in [(Copper(1), 15.2), (Copper(2), 15.2), (Copper(3), 35.0)] {
        let [short, long] = [10.0, 40.0].map(|long| drop(&d, &detour(&d, layer, long, 4)));
        let (ours, exact) = (long.worst_volts - short.worst_volts, AMPS * square(um) * 30.0 / 3.0);
        println!("{layer:?}: {ours:.5} V instead of {exact:.5}");
        assert!((ours / exact - 1.0).abs() < 0.005);
        // The densest copper is that of the thinner foil, and the report says where.
        assert!((long.amps_per_mm / (AMPS / 3.0) - 1.0).abs() < 0.01, "{long:?}");
        let name = long.dense_at.unwrap().0;
        assert!(if um < 35.0 { name == CopperName::Inner(layer.0) } else { name != CopperName::Inner(1) }, "{name:?}");
    }
}

/// The deeper the layer, the longer the barrels: 0.2104 mm to the first one inside, 1.065 more
/// to the second. Only their length differs between these two layouts.
#[test]
fn barrels_by_their_length() {
    let d = four_layers();
    let [near, deep] = [Copper(1), Copper(2)].map(|layer| drop(&d, &detour(&d, layer, 20.0, 1)).worst_volts);
    let wall = std::f64::consts::PI * (0.3 + 0.018) * 0.018;
    let exact = 2.0 * AMPS * 1.724e-8 * (1.0 + 3.93e-3 * 20.0) * 1.065 / wall * 1e3;
    println!("{:.5} V instead of {exact:.5}", deep - near);
    assert!(((deep - near) / exact - 1.0).abs() < 0.01);
}

/// In a row they share the current; what one has to carry decides. 6 A through one of them, which
/// was an error once, are nothing: 8.55 A were measured to warm a smaller one by 4 K.
#[test]
fn vias_one_by_one() {
    let d = four_layers();
    for (amps, vias, wanted) in [(24.0, 1, Some(Severity::Error)), (24.0, 2, Some(Severity::Warning)), (24.0, 6, None), (6.0, 1, None)] {
        let l = detour(&d, Copper(3), 20.0, vias);
        let r = rail_drop_at(&d, &l, &[(pin(&d, "a.P"), -amps), (pin(&d, "b.P"), amps)], 0.1)[0];
        let v = r.via.unwrap();
        println!("{vias}: {v:?}");
        // In a strip as wide as the row all are alike but for the rounding of the grid.
        assert!((v.amps / (amps / vias as f64) - 1.0).abs() < 0.03 && v.drill_mm == 0.3);
        let found = findings(&d, &PhysicsReport { rails: vec![r], ..PhysicsReport::default() }).0;
        let said: Vec<Severity> = found.iter().filter(|f| f.message.contains("one via of V")).map(|f| f.severity).collect();
        assert_eq!(said, Vec::from_iter(wanted), "{found:?}");
    }
}
