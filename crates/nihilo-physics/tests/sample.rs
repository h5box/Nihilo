//! The sample with a finished layout.

mod support;

use nihilo_physics::*;
use support::*;

#[test]
fn numbers() {
    let (d, l) = sentinel();
    let mut watts = vec![0.0; d.parts.len()];
    for (path, w) in [("usb.ldo", 0.10), ("mcu", 0.03), ("oled", 0.085), ("rled", 0.002), ("dled", 0.003), ("env", 0.001)] {
        watts[part(&d, path)] = w;
    }
    let clock = std::time::Instant::now();
    let r = heat(&d, &l, &watts, 23.0);
    println!("{:?}, inside {:.2}, {}x{}, imbalance {:e}", clock.elapsed(), r.inside_c, r.columns, r.rows, r.imbalance);
    for p in &r.parts {
        println!("{:16} {:.3} W  board {:.2}  junction {:.2}  limit {:?}", d.parts[p.part].path, p.watts, p.board_c, p.junction_c, p.limit_c);
    }
    if let Ok(path) = std::env::var("NIHILO_DUMP") {
        std::fs::write(path, serde_json::to_string(&r).unwrap()).unwrap();
    }
}
