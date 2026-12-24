//! What can go wrong, by hand: where solder may flow, from the footprints, and the parts and
//! joints, from the source.

use crate::common::*;
use nihilo_ir::*;
use nihilo_lab::plan::faults::{faults, matters, neighbours};
use std::collections::BTreeSet;

/// Parts of the sentinel. Leads that lie beside each other, but never across a body:
/// there 1.6 mm of board and more keep the pads apart. The sensor is so small that its
/// pads look at each other from all four sides.
const DRAWN: [(&str, &str); 9] = [
    // TSSOP-20, two rows of ten.
    ("mcu", "PD4-PD5 PD5-PD6 PD6-PD7 PD7-PA1 PA1-PA2 PA2-VSS VSS-PD0 PD0-VDD VDD-PC0"),
    // SOT-23-5, three leads and two.
    ("usb.ldo", "VIN-GND GND-EN NC-VOUT"),
    // DFN-4.
    ("env", "SDA-SCL VDD-VSS SDA-VSS SCL-VDD"),
    // USB-C, twelve contacts in one row, and the first leg of the shell on both ends.
    ("usb.j", "SHELL-GND GND-VBUS VBUS-SBU2 SBU2-CC1 CC1-DN2 DN2-DP1 DP1-DN1 DN1-DP2 DP2-SBU1 SBU1-CC2 CC2-VBUS"),
    // SOT-23: 1.1 mm between the two on one side, 1.6 mm to the third.
    ("buzzer.q", "G-S"),
    ("link", "P1-P2 P2-P3 P3-P4"),
    ("oled", "GND-VCC VCC-SCL SCL-SDA"),
    ("rled", "A-B"),
    // Push button: 3 mm and more.
    ("sw", ""),
];
/// The other row of the TSSOP-20.
const SECOND_ROW: &str = "PC1-PC2 PC2-PC3 PC3-PC4 PC4-PC5 PC5-PC6 PC6-PC7 PC7-PD1 PD1-PD2 PD2-PD3";

fn found(d: &Design, placements: Vec<Placement>) -> BTreeSet<(String, String)> {
    let l = Layout { placements, ..Layout::default() };
    neighbours(d, &l).into_iter().map(|(a, b)| sorted(d.pin_path(a), d.pin_path(b))).collect()
}

fn sorted(a: String, b: String) -> (String, String) {
    if a < b { (a, b) } else { (b, a) }
}

fn drawn(part: &str, pairs: &str) -> BTreeSet<(String, String)> {
    let pair = |p: &str| p.split_once('-').map(|(a, b)| sorted(format!("{part}.{a}"), format!("{part}.{b}"))).unwrap();
    pairs.split_whitespace().map(pair).collect()
}

#[test]
fn leads_beside_each_other() {
    let (_, d) = device("sentinel");
    for (part, pairs) in DRAWN {
        let id = d.part_by_path(part).unwrap_or_else(|| panic!("no {part}"));
        let mut wanted = drawn(part, pairs);
        if part == "mcu" {
            wanted.extend(drawn(part, SECOND_ROW));
        }
        for (rot_deg, layer) in [(0.0, Layer::Top), (30.0, Layer::Top), (90.0, Layer::Bottom)] {
            let own = found(&d, vec![Placement { part: id, x_mm: 20.0, y_mm: 20.0, rot_deg, layer }]);
            assert_eq!(own, wanted, "{part} at {rot_deg} degrees");
        }
    }
}

/// Two resistors, one 1.3 mm above the other: the pads that face each other, not the
/// ones across the corner.
#[test]
fn parts_beside_each_other() {
    let (_, d) = device("sentinel");
    let [a, b] = ["usb.rcc1", "usb.rcc2"].map(|p| d.part_by_path(p).unwrap());
    let at = |part, y_mm, layer| Placement { part, x_mm: 10.0, y_mm, rot_deg: 0.0, layer };
    let own: BTreeSet<_> = drawn("usb.rcc1", "A-B").union(&drawn("usb.rcc2", "A-B")).cloned().collect();
    let mut close = own.clone();
    close.extend(["A", "B"].map(|p| (format!("usb.rcc1.{p}"), format!("usb.rcc2.{p}"))));
    assert_eq!(found(&d, vec![at(a, 10.0, Layer::Top), at(b, 11.3, Layer::Top)]), close);
    assert_eq!(found(&d, vec![at(a, 10.0, Layer::Top), at(b, 13.0, Layer::Top)]), own, "2.2 mm of bare board");
    assert_eq!(found(&d, vec![at(a, 10.0, Layer::Top), at(b, 11.3, Layer::Bottom)]), own, "the board is between them");
}

/// Of all that can go wrong on the sentinel only this leaves a device that is as good as
/// any: solder between two free pins of the chip, or at a pin that ends inside its package.
/// No contact of a socket is free, for a cable may use it, and the next device may live on
/// the ground and the 3.3 V that it finds there.
#[test]
fn only_these_do_no_harm() {
    let (_, d) = device("sentinel");
    let pair = |f: Fault| match f {
        Fault::Bridge { a, b } => sorted(d.pin_path(a), d.pin_path(b)),
        Fault::Open { pin } => (d.pin_path(pin), "open".into()),
        Fault::Missing { part } | Fault::Reversed { part } => (d.parts[part].path.clone(), "missing or reversed".into()),
    };
    let harmless: BTreeSet<_> = faults(&d, &rows(&d)).into_iter().filter(|f| !matters(&d, *f)).map(pair).collect();
    // Which pads lie beside those that end inside is up to the placer.
    let ends_inside = |(a, b): &(String, String)| [a, b].iter().any(|p| p.rsplit('.').next().unwrap().starts_with("NC"));
    let (inside, free): (BTreeSet<_>, BTreeSet<_>) = harmless.into_iter().partition(ends_inside);
    assert_eq!(free, drawn("mcu", "PC4-PC5 PC5-PC6 PC6-PC7"));
    let bridges = faults(&d, &rows(&d)).into_iter().filter(|f| matches!(f, Fault::Bridge { .. }));
    assert_eq!(inside, bridges.map(pair).filter(ends_inside).collect());
    assert!(inside.contains(&sorted("usb.ldo.NC".into(), "usb.ldo.VOUT".into())), "{inside:?}");
}

/// Every share of faults that a report names is a share of this list.
#[test]
fn every_part_and_every_joint() {
    let (_, d) = device("sentinel");
    let (mut missing, mut open, mut turned) = (0, 0, Vec::new());
    for f in faults(&d, &rows(&d)) {
        match f {
            Fault::Missing { .. } => missing += 1,
            Fault::Open { .. } => open += 1,
            Fault::Reversed { part } => turned.push(d.parts[part].path.clone()),
            Fault::Bridge { .. } => {}
        }
    }
    // Resistors, ceramic capacitors and the button work either way round, plugs do not fit.
    assert_eq!(turned, ["buzzer.bz", "buzzer.dfly", "buzzer.q", "dled", "drx", "dtx", "env", "mcu", "oled", "usb.ldo", "usb.tvs"]);
    // Supply 7, chip 3, sensor 2, display 1, button 1, light 2, buzzer 6, divider 3, link 5 and the
    // resistor that empties the supply.
    // A test point is bare copper.
    assert_eq!(missing, 31);
    // Wired pins in the same order; the chip uses 12 of its 20.
    assert_eq!(open, 19 + (12 + 4) + (4 + 2) + 4 + 2 + 4 + 13 + 6 + (4 + 4 + 4) + 2);
}
