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
