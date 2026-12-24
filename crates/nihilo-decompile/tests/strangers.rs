//! Parts that the registry does not know, on a board whose files name nothing: only
//! the list says where they are, and their pads have to be told from those of others.

mod common;

use common::compare::{compiled, pads, rendered};
use nihilo_decompile::{Recovered, decompile};
use nihilo_lang::Registry;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// Middle, size and drill of a pad, seen from the place of the part.
type Pad = ((f64, f64), (f64, f64), Option<f64>);

struct Stranger {
    designator: &'static str,
    footprint: &'static str,
    at: (f64, f64),
    pads: Vec<Pad>,
}

fn pin(x: f64, y: f64) -> Pad {
    ((x, y), (1.6, 1.6), Some(0.8))
}

/// Two resistors, sockets or rows side by side look much like one larger part.
fn strangers() -> Vec<Stranger> {
    let row = |n: usize, y: f64| (0..n).map(move |k| (2.54 * (k as f64 - (n as f64 - 1.0) / 2.0), y));
    let one = |designator, footprint, at, pads| Stranger { designator, footprint, at, pads };
    let mut all = vec![
        one("U1", "DIP-16", (15.0, 25.0), row(8, -3.81).chain(row(8, 3.81)).map(|(x, y)| pin(x, y)).collect()),
        // Below the socket.
        one("C1", "SMALL", (15.0, 25.0), [-1.0, 1.0].map(|x| ((x, 0.0), (1.0, 1.4), None)).to_vec()),
        // The ninth pin has a mark.
        one(
            "X1",
            "KK-10A",
            (20.0, 5.0),
            row(10, 0.0).enumerate().map(|(k, p)| (p, if k == 8 { (1.6, 2.2) } else { (1.6, 1.6) }, Some(0.8))).collect(),
        ),
        // The list has the first pin instead of the middle.
        one("X2", "KK-5A", (6.0, 12.0), (0..5).map(|k| pin(2.54 * k as f64, 0.0)).collect()),
    ];
    for (k, name) in ["R1", "R2", "R3", "R4"].into_iter().enumerate() {
        all.push(one(name, "AXIAL", (45.0, 20.0 + 2.54 * k as f64), vec![pin(-5.08, 0.0), pin(5.08, 0.0)]));
    }
    for (k, name) in ["J1", "J2", "J3"].into_iter().enumerate() {
        all.push(one(name, "SCREW", (30.0 + 5.08 * k as f64, 12.0), vec![pin(0.0, -1.27), pin(0.0, 1.27)]));
    }
    // KiCad has the first pin on the list. Two sockets in line look like a longer one.
    let dip =
        |n: usize| (0..n).map(|k| if k < n / 2 { pin(0.0, -2.54 * k as f64) } else { pin(7.62, -2.54 * (n - 1 - k) as f64) }).collect();
    all.push(one("P2", "DIP-28_W7.62mm_Socket", (70.0, 75.0), dip(28)));
    all.push(one("U5", "DIP-18_W7.62mm_Socket", (70.254, 36.0), dip(18)));
    all.push(one("U4", "DIP-8_W7.62mm", (85.0, 60.0), dip(8)));
    // What holds the connector is on both ends.
    let held = [6.96, -18.04].map(|x| ((x, -1.42), (4.0, 4.0), Some(0.8)));
    let pins = (0..9).map(|k| pin(-1.385 * k as f64, if k % 2 == 0 { 0.0 } else { -2.84 }));
    all.push(one("P9", "DSUB-9_Female_Horizontal_P2.77x2.84mm", (40.0, 60.0), pins.chain(held).collect()));
    all.push(one("C2", "CP_Axial_L18.0mm_D6.5mm_P25.00mm_Horizontal", (10.0, 48.0), vec![pin(0.0, 0.0), pin(25.0, 0.0)]));
    all.push(one("SW1", "SW_PUSH_6mm", (10.0, 70.0), [(0.0, 0.0), (6.5, 0.0), (0.0, -4.5), (6.5, -4.5)].map(|(x, y)| pin(x, y)).to_vec()));
    for (k, name) in ["DS1", "DS2", "DS3"].into_iter().enumerate() {
        let small = [-0.95, 0.95].map(|x| ((x, -1.0), (0.9, 0.9), None));
        let large = ((0.0, 1.0), (0.9, 1.3), None);
        all.push(one(name, "SOT-23", (38.0 + 4.0 * k as f64, 5.0), small.into_iter().chain([large]).collect()));
    }
    all
}

/// Copper, mask, holes and list of a board. Three pins are on one wire, the ground.
fn files(all: &[Stranger]) -> Vec<(String, Vec<u8>)> {
    let begin = |file: &str| format!("G04 made by a test*\n%TF.FileFunction,{file}*%\n%FSLAX46Y46*%\n%MOMM*%\nG01*\n");
    let at = |x: f64, y: f64| format!("X{}Y{}", (x * 1e6).round(), (y * 1e6).round());
    let mut layers = ["Copper,L1,Top", "Copper,L2,Bot", "Soldermask,Top", "Soldermask,Bot", "Profile,NP"].map(begin);
    let mut drill = String::from("M48\nMETRIC\nT1C0.800\n%\nG90\nT1\n");
    let mut tools: BTreeMap<String, usize> = BTreeMap::new();
    for ((x, y), (w, h), hole) in all.iter().flat_map(|s| s.pads.iter().map(|(p, size, hole)| ((s.at.0 + p.0, s.at.1 + p.1), *size, hole)))
    {
        let next = 10 + tools.len();
        let size = format!("R,{w}X{h}");
        let new = !tools.contains_key(&size);
        let tool = *tools.entry(size.clone()).or_insert(next);
        for layer in &mut layers[..4] {
            if new {
                let _ = writeln!(layer, "%ADD{tool}{size}*%");
            }
        }
        for (i, layer) in layers[..4].iter_mut().enumerate() {
            if hole.is_some() || i % 2 == 0 {
                let _ = writeln!(layer, "D{tool}*\n{}D03*", at(x, y));
            }
        }
        if hole.is_some() {
            let _ = writeln!(drill, "X{x:.3}Y{y:.3}");
        }
    }
    layers[1] += "%ADD90C,0.3*%\nD90*\n";
    let _ = writeln!(layers[1], "{}D02*\n{}D01*", at(30.0, 16.0), at(40.16, 16.0));
    for k in 0..3 {
        let x = 30.0 + 5.08 * k as f64;
        let _ = writeln!(layers[1], "{}D02*\n{}D01*", at(x, 13.27), at(x, 16.0));
    }
    layers[4] += "%ADD10C,0.05*%\nD10*\n";
    let corners = [(0.0, 0.0), (100.0, 0.0), (100.0, 80.0), (0.0, 80.0), (0.0, 0.0)];
    let _ = writeln!(layers[4], "{}D02*", at(0.0, 0.0));
    corners.iter().skip(1).for_each(|(x, y)| layers[4] += &format!("{}D01*\n", at(*x, *y)));
    let mut list = String::from("Designator,Footprint,Mid X,Mid Y,Rotation,Layer\n");
    all.iter().for_each(|s| list += &format!("{},{},{:.3}mm,{:.3}mm,0,Top\n", s.designator, s.footprint, s.at.0, s.at.1));
    let names = ["top.gbr", "bottom.gbr", "top-mask.gbr", "bottom-mask.gbr", "edge.gbr"];
    let mut out: Vec<(String, Vec<u8>)> =
        names.into_iter().zip(layers).map(|(n, l)| (n.to_string(), (l + "M02*\n").into_bytes())).collect();
    out.push(("holes.drl".into(), (drill + "M30\n").into_bytes()));
    out.push(("places.csv".into(), list.into_bytes()));
    out
}

fn smd(x: f64, y: f64, w: f64, h: f64) -> Pad {
    ((x, y), (w, h), None)
}

/// Pads on four sides around one that takes the heat.
fn square(each: usize, pitch: f64, out: f64, (long, wide): (f64, f64), heat: f64) -> Vec<Pad> {
    let along = (0..each).map(|k| pitch * (k as f64 - (each as f64 - 1.0) / 2.0));
    let sides = along.flat_map(|a| [smd(a, -out, wide, long), smd(a, out, wide, long), smd(-out, a, long, wide), smd(out, a, long, wide)]);
    sides.chain([smd(0.0, 0.0, heat, heat)]).collect()
}

/// What a board has that drives a motor: chips without leads, and connectors that two more pads hold.
#[test]
fn chips_without_leads_and_connectors_that_are_held() {
    let one = |designator, footprint, at, pads| Stranger { designator, footprint, at, pads };
    let row = |n: usize, pitch: f64, w: f64, h: f64| (0..n).map(move |k| smd(pitch * (k as f64 - (n as f64 - 1.0) / 2.0), 0.0, w, h));
    let all = [
        // The numbers are those of ST for its package of 7 mm.
        one("U1", "ODD_7X7X0P55MM", (20.0, 20.0), square(12, 0.5, 3.45, (0.8, 0.3), 5.6)),
        one("U2", "UFQFPN-48_7X7X0P55MM", (40.0, 20.0), square(12, 0.5, 3.45, (0.8, 0.3), 5.6)),
        one("U3", "QFN-16_3x3mm", (55.0, 20.0), square(4, 0.6, 1.55, (0.7, 0.35), 1.9)),
        // The registry knows these pads, and the list says whose they are.
        one("U4", "RTA0040B", (70.0, 20.0), square(10, 0.5, 2.9, (0.6, 0.25), 4.15)),
        one("J1", "SM4B-PH", (20.0, 45.0), row(3, 2.0, 1.0, 3.5).chain([smd(-4.35, 5.75, 1.5, 3.4), smd(4.35, 5.75, 1.5, 3.4)]).collect()),
        one("J2", "SM4A-ZR", (45.0, 45.0), row(6, 1.5, 0.7, 2.5).chain([smd(-5.7, -3.6, 1.1, 1.9), smd(5.7, -3.6, 1.1, 1.9)]).collect()),
    ];
    go_back(&all);
}

#[test]
fn pads_find_their_part() {
    let found = go_back(&strangers());
    assert!(found.notes.0.iter().any(|d| d.code == "D016" && d.message.contains("which pads belong together")));
}

fn go_back(all: &[Stranger]) -> Recovered {
    let found = decompile(&files(all), &Registry::standard()).unwrap_or_else(|e| panic!("{}", rendered(&e)));
    let new = compiled(&found);
    let design = new.design.unwrap_or_else(|| panic!("{}", new.diags.render(&new.sources)));
    let micron = |p: (f64, f64)| ((p.0 * 1000.0).round() as i64, (p.1 * 1000.0).round() as i64);
    let mut ours: BTreeMap<String, BTreeSet<(i64, i64)>> = BTreeMap::new();
    for p in pads(&design) {
        ours.entry(design.parts[p.part].path.to_uppercase()).or_default().insert(micron(p.at));
    }
    let theirs: BTreeMap<String, BTreeSet<(i64, i64)>> = all
        .iter()
        .map(|s| (s.designator.to_string(), s.pads.iter().map(|(p, ..)| micron((s.at.0 + p.0, s.at.1 + p.1))).collect()))
        .collect();
    assert_eq!(ours, theirs, "{}", rendered(&found.notes));
    found
}
