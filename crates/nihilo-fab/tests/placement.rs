//! What makes a board work and no rule of a factory asks for: which parts have to stand
//! together, and which apart.

use nihilo_fab::{LayoutOptions, drc, layout};
use nihilo_geom::{Point, place};
use nihilo_ir::*;

#[allow(dead_code)]
#[path = "layout/devices.rs"]
mod devices;

fn laid_out(d: &Design, seed: u64) -> Layout {
    let l = layout(d, &LayoutOptions { effort: 2, seed }).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    let found = drc(d, &l);
    assert!(l.unrouted.is_empty() && !found.has_errors(), "{}", found.render(&Default::default()));
    l
}

/// Millimetres that a current runs outside of the parts on its way through all of them and
/// around, from the pad on one net to that of the next part. `stops` are parts, each with the
/// net that leads to the next one.
fn around(d: &Design, l: &[Placement], stops: &[(&str, &str)]) -> f64 {
    let pads = |path: &str, net: &str| -> Vec<Point> {
        let (part, net) = (d.part_by_path(path).unwrap(), d.net_by_name(net).unwrap());
        let p = l.iter().find(|p| p.part == part).unwrap();
        p.pads(d.footprint(part)).filter(|(x, ..)| d.pad_net(part, x) == Some(net)).map(|x| x.1).collect()
    };
    let next = stops.iter().cycle().skip(1);
    let way = |((a, net), (b, _)): (&(&str, &str), &(&str, &str))| {
        let (from, to) = (pads(a, net), pads(b, net));
        from.iter().flat_map(|a| to.iter().map(move |b| (a.0 - b.0).hypot(a.1 - b.1))).fold(f64::INFINITY, f64::min)
    };
    stops.iter().zip(next).map(way).sum()
}

/// The current of a half bridge jumps between its transistors in nanoseconds, so capacitor,
/// transistors and shunt stand around a small loop. Where only the length of all tracks counted
/// it was 19 to 50 mm long.
#[test]
fn the_loop_of_a_half_bridge_is_small() {
    let d = devices::power_stage(3, "size 56mm x 44mm");
    let node = |path: &str| {
        let q = d.part_by_path(path).unwrap();
        let pin = d.def(q).pins.iter().position(|p| p.name == "S").unwrap();
        d.nets[d.parts[q].pins[pin].unwrap()].name.clone()
    };
    let mut all = Vec::new();
    for seed in 1..=3 {
        let l = laid_out(&d, seed);
        // Any capacitor will do, but each leg needs its own.
        let mut caps: Vec<usize> = (0..3).collect();
        for i in 0..3 {
            let [high, low, shunt] = ["qh", "ql", "rs"].map(|p| format!("{p}{i}"));
            let (phase, foot) = (node(&high), node(&low));
            let through = |c: &usize| {
                let cap = format!("c{c}");
                around(&d, &l.placements, &[(&cap, "VM"), (&high, &phase), (&low, &foot), (&shunt, "GND")])
            };
            let (at, mm) = caps.iter().map(through).enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            caps.remove(at);
            all.push((mm * 10.0).round() / 10.0);
        }
    }
    assert!(all.iter().all(|mm| *mm < 12.0), "{all:?}");
}

/// Millimetres between the courtyards of two parts.
fn apart(d: &Design, l: &Layout, a: &str, b: &str) -> f64 {
    let yard = |path: &str| {
        let part = d.part_by_path(path).unwrap();
        place::rect(l.placement(part).unwrap(), &d.footprint(part).courtyard)
    };
    yard(a).distance(&yard(b))
}

/// Where there is room, a filter stands away from transistors that it is not connected to, and
/// a thermometer from what gets warm.
#[test]
fn what_disturbs_others_stands_apart() {
    let d = devices::power_stage(3, "size 70mm x 56mm");
    let (mut noise, mut heat) = (Vec::new(), Vec::new());
    let tenth = |v: f64| (v * 10.0).round() / 10.0;
    for seed in 1..=3 {
        let l = laid_out(&d, seed);
        let transistors: Vec<String> = (0..3).flat_map(|i| [format!("qh{i}"), format!("ql{i}")]).collect();
        let nearest = |path: &str, others: &[String]| others.iter().map(|q| apart(&d, &l, path, q)).fold(f64::INFINITY, f64::min);
        noise.extend((0..3).map(|i| tenth(nearest(&format!("cf{i}"), &transistors))));
        heat.push(tenth(nearest("air", &[&transistors[..], &["reg".into()]].concat())));
    }
    assert!(noise.iter().all(|mm| *mm > 4.0) && heat.iter().all(|mm| *mm > 9.0), "noise {noise:?}, heat {heat:?}");
}

/// A crystal moves a few microamperes, and what its wires pick up or let pass to ground shifts
/// or stops the clock: it stands at its pins, its capacitors beside it, the transistors far away.
#[test]
fn a_crystal_stands_at_its_pins() {
    let d = devices::power_stage(3, "size 70mm x 56mm");
    let (mut longest, mut noise): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
    let tenth = |v: f64| (v * 10.0).round() / 10.0;
    for seed in 1..=3 {
        let l = laid_out(&d, seed);
        let clock = d.part_by_path("clock").unwrap();
        for net in ["A", "B"].map(|n| d.parts[clock].pins[d.def(clock).pins.iter().position(|p| p.name == n).unwrap()].unwrap()) {
            let track: f64 = l.tracks.iter().filter(|t| t.net == net).map(|t| (t.from.0 - t.to.0).hypot(t.from.1 - t.to.1)).sum();
            longest.push(tenth(track));
        }
        let near = ["qh0", "qh1", "qh2", "ql0", "ql1", "ql2"].map(|q| apart(&d, &l, "clock", q));
        noise.push(tenth(near.into_iter().fold(f64::INFINITY, f64::min)));
    }
    assert!(longest.iter().all(|mm| *mm < 10.0) && noise.iter().all(|mm| *mm > 4.0), "tracks {longest:?}, noise {noise:?}");
}

/// Capacitors of the size 1206 at a socket. `board` is a line of its block.
fn bulky(board: &str, half: &str) -> Design {
    devices::design_of(&format!(
        "use passive, connector/header
        part Bulk {{
            class capacitor
            brief \"Ceramic, 1206\"
            pin 1 A passive
            pin 2 B passive
            through A B
            model {{ capacitor c A B farads 10uF v_half {half} }}
            footprint \"1206\" {{
                pad 1 rect 1.1mm x 1.8mm at -1.5mm 0mm
                pad 2 rect 1.1mm x 1.8mm at 1.5mm 0mm
            }}
            body 3.2mm x 1.6mm x 1.6mm color \"#b59a74\"
        }}
        device Bulky {{
            net V 12V
            net GND ground
            feed: Header4
            feed.P1 -- V
            feed.P4 -- GND
            V -- a: Bulk -- GND
            V -- b: Bulk -- GND
            V -- c: Bulk -- GND
            V -- small: Cap(100nF) -- GND
            board {{ size 36mm x 30mm; corner 2mm; screws \"M2.5\" inset 3.5mm; {board} }}
        }}"
    ))
}

/// A board bends where it is broken out of its panel and where it is screwed down. Large
/// ceramic capacitors crack there, so they stay away; who puts them there is told.
#[test]
fn large_ceramics_stay_away_from_the_edge() {
    let bends = |d: &Design, l: &Layout| drc(d, l).0.into_iter().find(|x| x.code == "F024");
    let d = bulky("place feed edge left", "8V");
    let mut mm = Vec::new();
    for seed in 1..=3 {
        let l = laid_out(&d, seed);
        assert_eq!(bends(&d, &l), None);
        let bodies = ["a", "b", "c"].map(|p| *l.placement(d.part_by_path(p).unwrap()).unwrap());
        mm.extend(bodies.iter().flat_map(|p| {
            let (x, y) = if p.rot_deg.rem_euclid(180.0) == 0.0 { (1.6, 0.8) } else { (0.8, 1.6) };
            [p.x_mm - x, 36.0 - p.x_mm - x, p.y_mm - y, 30.0 - p.y_mm - y]
        }));
    }
    assert!(mm.iter().all(|mm| *mm > 4.99), "{mm:?}");
    // 1.2 mm between body and edge.
    let there = "place feed edge left; place a at 18mm 2mm";
    let d = bulky(there, "8V");
    let found = bends(&d, &laid_out(&d, 1)).expect("a warning");
    assert!(!found.is_error());
    assert_eq!(found.message, "a is 1.2 mm from the edge of the board or a screw: ceramic of this size cracks when the board bends");
    // Without a loss under voltage it may be of another kind.
    let d = bulky(there, "0V");
    assert_eq!(bends(&d, &laid_out(&d, 1)), None);
}

/// A chip without leads, 32 pins 0.5 mm apart around a pad for the heat, a resistor at each
/// signal, on four layers.
fn leadless() -> Design {
    let (mut pads, mut pins, mut wires) = (String::new(), String::new(), String::new());
    for i in 0..32 {
        let along = 0.5 * ((i % 8) as f64 - 3.5);
        let (x, y) = [(-2.45, -along), (along, -2.45), (2.45, along), (-along, 2.45)][i / 8];
        let (w, h) = if i / 8 % 2 == 0 { (0.8, 0.3) } else { (0.3, 0.8) };
        pads += &format!("pad {} rect {w}mm x {h}mm at {x}mm {y}mm\n", i + 1);
        if i % 8 == 7 {
            pins += &format!("pin {} V{i} power-in operating 1.8V..3.6V\n", i + 1);
            wires += &format!("u.V{i} -- V3\nV3 -- c{i}: Cap(100nF) {{ near u.V{i} within 4mm }} -- GND\n");
        } else {
            pins += &format!("pin {} P{i} passive\n", i + 1);
            let to = if i % 2 == 0 { "GND".into() } else { format!("h{}.P{}", i / 8, i % 8 / 2 + 1) };
            wires += &format!("u.P{i} -- r{i}: Res(1k) -- {to}\n");
        }
    }
    let headers: String = (0..4).map(|i| format!("h{i}: Header4\nh{i}.P4 -- V3\n")).collect();
    let mut d = devices::design_of(&format!(
        "use passive, connector/header
        part Chip {{
            class other
            brief \"a chip\"
            {pins} pin 33 EP ground
            footprint \"QFN-32\" {{ {pads} pad 33 rect 3.45mm x 3.45mm at 0mm 0mm }}
            body 5mm x 5mm x 0.9mm color \"#202020\"
        }}
        device Dense {{
            net V3 3.3V
            net GND ground
            u: Chip
            u.EP -- GND
            pw: Header4
            pw.P1 -- V3
            pw.P2 -- GND
            {headers}{wires}
            board {{
                size 34mm x 34mm; test-points none
                rules {{ track 0.15mm; clearance 0.15mm; power-track 0.3mm; via 0.45mm drill 0.2mm }}
            }}
        }}"
    ));
    d.board.layers = 4;
    d
}

/// A track leaves such a pin outwards and needs a via there, 0.45 mm with 0.15 mm on both sides.
/// Only the capacitors of its supplies may stand closer.
#[test]
fn pins_without_leads_have_room_for_vias() {
    let d = leadless();
    let u = d.part_by_path("u").unwrap();
    let mut mm = Vec::new();
    for seed in 1..=3 {
        // Whether every track finds its way is for the tests of the router.
        let l = layout(&d, &LayoutOptions { effort: 2, seed }).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
        let pads = |p: &Placement| {
            p.pads(d.footprint(p.part))
                .map(|x| x.0)
                .map(|x| place::rect(p, &RectMm { x0: x.x - x.w / 2.0, y0: x.y - x.h / 2.0, x1: x.x + x.w / 2.0, y1: x.y + x.h / 2.0 }))
                .collect::<Vec<_>>()
        };
        let chip = pads(l.placement(u).unwrap());
        for p in l.placements.iter().filter(|p| p.part != u && !d.parts[p.part].path.starts_with('c')) {
            let gap = pads(p).iter().flat_map(|a| chip.iter().map(move |b| a.distance(b))).fold(f64::INFINITY, f64::min);
            mm.push((gap * 100.0).round() / 100.0);
        }
    }
    mm.sort_by(f64::total_cmp);
    assert!(mm[0] >= 0.75, "{:?}", &mm[..12]);
}
