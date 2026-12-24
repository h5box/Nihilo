//! Boards on which some nets carry much more than a track can.

#[path = "route/audit.rs"]
#[allow(dead_code)]
mod audit;
#[path = "route/boards.rs"]
#[allow(dead_code)]
mod boards;
#[path = "route/paper.rs"]
#[allow(dead_code)]
mod paper;

use nihilo_fab::{LayoutOptions, drc, layout};
use nihilo_geom::{Shape, classes, copper, distance, grow, place, union};
use nihilo_ir::*;
use std::path::Path;

/// A bridge after a common package of 5 x 6 mm with its shunts, wires, capacitors, and a chip
/// that drives and measures it.
fn bridge(layers: u8, phases: usize, amps: f64) -> Design {
    let mut s = String::from("net V3 3.3V\nnet GND ground\n");
    s += &format!(
        "net VBUS 24V amps {amps}A\nin: Wire\nin.P -- VBUS\nback: Wire\nback.P -- GND\nbulk: Tank\nbulk.P -- VBUS\nbulk.N -- GND\n"
    );
    s += "u: Chip\npw: Header4\npw.P1 -- V3\npw.P2 -- GND\npw.P3 -- V3\npw.P4 -- GND\n";
    for v in [12, 24, 36, 48] {
        s += &format!("u.P{v} -- V3\nV3 -- cs{v}: Cap(100nF) {{ near u.P{v} within 4mm }} -- GND\nu.P{} -- GND\n", v - 1);
    }
    for i in 0..phases {
        let p = |k: usize| 1 + 12 * i + k;
        s += &format!("net PH{i} amps {amps}A\nnet LOW{i} amps {amps}A\n");
        s += &format!("h{i}: Fet\nl{i}: Fet\nh{i}.D -- VBUS\nh{i}.S -- PH{i}\nl{i}.D -- PH{i}\nl{i}.S -- LOW{i}\n");
        s += &format!("LOW{i} -- r{i}: Shunt -- GND\nw{i}: Wire\nw{i}.P -- PH{i}\n");
        s += &format!("u.P{} -- rh{i}: Res(22) -- h{i}.G\nu.P{} -- rl{i}: Res(22) -- l{i}.G\n", p(0), p(1));
        s += &format!("u.P{} -- PH{i}\nu.P{} -- rf{i}: Res(100) -- LOW{i}\nu.P{} -- cf{i}: Cap(1nF) -- GND\n", p(2), p(3), p(3));
        s += &format!("u.P{} -- rd{i}: Res(1k) -- dl{i}: Led(green) -- GND\n", p(4));
        s += &format!("VBUS -- ca{i}: Cap(100nF) {{ near h{i}.D within 8mm }} -- GND\n");
    }
    let pins: String = (1..=48).map(|i| format!("pin {i} P{i} passive\n")).collect();
    let pads: String = (0..48)
        .map(|i| {
            let along = 0.5 * (f64::from(i % 12) - 5.5);
            let (x, y, w, h) =
                [(-4.25, -along, 1.5, 0.3), (along, -4.25, 0.3, 1.5), (4.25, along, 1.5, 0.3), (-along, 4.25, 0.3, 1.5)][(i / 12) as usize];
            format!("pad {} roundrect {w}mm x {h}mm at {x}mm {y}mm\n", i + 1)
        })
        .collect();
    let part = |name: &str, body: &str| format!("part {name} {{\nclass other\nbrief \"{name}\"\n{body}\n}}\n");
    let parts = [
        part("Chip", &format!("{pins}footprint \"LQFP-48\" {{\n{pads}}}\nbody 7mm x 7mm x 1.4mm leads 1mm color \"#202020\"")),
        part(
            "Fet",
            "pin 1,2,3 S passive\npin 4 G passive\npin 5 D passive\nfootprint \"TDSON-8\" {\npad 1 rect 0.7mm x 0.9mm at -1.905mm -2.7mm\npad 2 rect 0.7mm x 0.9mm at -0.635mm -2.7mm\npad 3 rect 0.7mm x 0.9mm at 0.635mm -2.7mm\npad 4 rect 0.7mm x 0.9mm at 1.905mm -2.7mm\npad 5 rect 4.5mm x 4.4mm at 0mm 0.95mm\n}\nbody 5.15mm x 6.15mm x 1mm color \"#202020\"",
        ),
        part("Shunt", "pin 1 A passive\npin 2 B passive\nthrough A B\nfootprint \"R2512\" {\npad 1 rect 1.6mm x 3.4mm at -2.9mm 0mm\npad 2 rect 1.6mm x 3.4mm at 2.9mm 0mm\n}\nbody 6.3mm x 3.2mm x 0.6mm color \"#202020\""),
        part("Wire", "pin 1 P passive\nfootprint \"WIRE\" {\npad 1 tht circle 5mm x 5mm at 0mm 0mm drill 2.5mm\n}\nbody 4mm x 4mm x 2mm leads 3mm color \"#a0a0a0\""),
        part("Tank", "pin 1 P passive\npin 2 N passive\nfootprint \"CAP-D10\" {\npad 1 tht circle 2mm x 2mm at -2.5mm 0mm drill 1mm\npad 2 tht circle 2mm x 2mm at 2.5mm 0mm drill 1mm\n}\nbody 10mm x 10mm x 12mm leads 3mm color \"#202020\""),
    ]
    .concat();
    let size = 34.0 + 11.0 * phases as f64;
    let board = format!(
        "board {{ size {size}mm x {size}mm; corner 1mm; test-points none; layers {layers}\nrules {{ track 0.2mm; clearance 0.2mm; power-track 0.5mm; via 0.6mm drill 0.3mm }}\nplace pw edge left }}"
    );
    boards::device(&format!("use passive, connector/header, led/indicator\n{parts}\ndevice T {{\n{s}\n{board}\n}}"))
}

/// For every two pads the widest track, in steps of a tenth, that would find its way over the
/// copper of a net in one layer from one to the other.
fn widths_between(copper: &[Polygon], pads: &[Shape]) -> Vec<Vec<f64>> {
    let mut out = vec![vec![0.0; pads.len()]; pads.len()];
    let mut width = 0.2;
    let mut slim = grow(copper, -width / 2.0);
    while !slim.is_empty() {
        for piece in &slim {
            let near = |s: &Shape| distance(std::slice::from_ref(piece), s) <= width / 2.0;
            let held: Vec<usize> = (0..pads.len()).filter(|i| near(&pads[*i])).collect();
            held.iter().for_each(|a| held.iter().for_each(|b| out[*a][*b] = width));
        }
        width *= 1.1;
        slim = grow(copper, -width / 2.0);
    }
    out
}

/// The least width, all layers together, on the way of a net from each contact to the one that
/// it reaches best. A way that changes the layer in between is not seen.
fn narrowest(d: &Design, l: &Layout, net: NetId) -> f64 {
    let pads = |p: &Placement| {
        let fp = d.footprint(p.part);
        let big = fp.pads.iter().filter(|x| d.pad_net(p.part, x) == Some(net) && x.w * x.h > 1.7).map(|x| place::pad(p, x));
        // The three sources of a transistor lie side by side: any of them.
        let small = fp.pads.iter().filter(|x| d.pad_net(p.part, x) == Some(net) && fp.name == "TDSON-8" && x.num != "5");
        big.chain(small.map(|x| place::pad(p, x)).take(1)).next()
    };
    let contacts: Vec<Shape> = l.placements.iter().filter_map(pads).collect();
    let layers = d.board.coppers().map(|c| {
        let areas: Vec<Polygon> = l.pours.iter().filter(|p| p.net == net && p.layer == c).flat_map(|p| p.polygons.clone()).collect();
        widths_between(&union(&copper::of_net(d, l, c, net), &areas), &contacts)
    });
    let layers: Vec<Vec<Vec<f64>>> = layers.collect();
    let all = |a: usize, b: usize| layers.iter().map(|w| w[a][b]).sum::<f64>();
    let of = |a: usize| (0..contacts.len()).filter(|b| *b != a).map(|b| all(a, b)).fold(0.0, f64::max);
    (0..contacts.len()).map(of).fold(f64::INFINITY, f64::min)
}

/// Every net that carries much is as wide everywhere as IPC-2221 asks for 10 K, counted over
/// all layers, and nothing is wrong with the board.
#[test]
fn currents_get_areas() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("route-power");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::thread::scope(|s| {
        for (layers, phases, amps) in [(4, 3, 4.0), (4, 3, 10.0), (2, 1, 3.0), (2, 1, 8.0)] {
            let dir = &dir;
            s.spawn(move || {
                let name = format!("{phases} bridges of {amps} A on {layers} layers");
                let d = bridge(layers, phases, amps);
                let l = layout(&d, &LayoutOptions { seed: 0, effort: 1 }).unwrap_or_else(|e| panic!("{name}: {}", e.0[0].message));
                let file = name.replace(' ', "-") + ".json";
                std::fs::write(dir.join(file), paper::numbers(&d, &l).to_string()).unwrap();
                assert!(l.unrouted.is_empty(), "{name}: {:?}", l.unrouted);
                let found = audit::audit(&d, &l);
                assert!(found.is_empty(), "{name}: {found:#?}");
                let wrong: Vec<_> = drc(&d, &l).0.into_iter().filter(|x| x.severity == Severity::Error).map(|x| x.message).collect();
                assert!(wrong.is_empty(), "{name}: {wrong:#?}");
                let must = classes::width_for_mm(&d.board, Copper::TOP, amps);
                for (net, n) in d.nets.iter().enumerate().filter(|(_, n)| n.class.amps.is_some()) {
                    let is = narrowest(&d, &l, net);
                    let vias = l.vias.iter().filter(|v| v.net == net).count();
                    println!("{name}: {} is {is:.2} mm wide of {must:.2} mm, {vias} vias", n.name);
                    assert!(is >= must / 1.1, "{name}: {} is only {is:.2} mm wide, and {must:.2} mm are needed", n.name);
                }
            });
        }
    });
    for (name, found) in paper::kicad(&dir).into_iter().flatten() {
        assert!(found.is_empty(), "KiCad on {name}: {found:#?}");
    }
}
