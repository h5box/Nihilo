//! Boards around a chip with pins of a fine pitch: what a controller of a machine looks
//! like to the router.

use super::boards::{Random, crowding, device};
use nihilo_ir::Design;
use std::fmt::Write;

/// A square package after IPC-7351, by the numbers in the drawings of common chips.
#[derive(Clone, Copy, Debug)]
pub struct Quad {
    pub name: &'static str,
    pub pins: usize,
    pub pitch: f64,
    /// Between the middles of two opposite rows of pads.
    pub span: f64,
    /// Along the pin and across it.
    pub pad: (f64, f64),
    /// Side of the pad below the chip.
    pub thermal: Option<f64>,
}

pub const QFN32: Quad = Quad { name: "QFN-32", pins: 32, pitch: 0.5, span: 4.9, pad: (0.8, 0.3), thermal: Some(3.45) };
pub const QFN56: Quad = Quad { name: "QFN-56", pins: 56, pitch: 0.4, span: 6.9, pad: (0.8, 0.2), thermal: Some(3.2) };
pub const LQFP48: Quad = Quad { name: "LQFP-48", pins: 48, pitch: 0.5, span: 8.5, pad: (1.5, 0.3), thermal: None };
pub const LQFP64: Quad = Quad { name: "LQFP-64", pins: 64, pitch: 0.5, span: 11.5, pad: (1.5, 0.3), thermal: None };
pub const LQFP100: Quad = Quad { name: "LQFP-100", pins: 100, pitch: 0.5, span: 15.5, pad: (1.5, 0.3), thermal: None };

impl Quad {
    /// Counter-clockwise from the upper left corner.
    fn footprint(&self) -> String {
        let (each, mut s) = (self.pins / 4, String::new());
        for i in 0..self.pins {
            let along = self.pitch * ((i % each) as f64 - (each - 1) as f64 / 2.0);
            let (x, y) =
                [(-self.span / 2.0, -along), (along, -self.span / 2.0), (self.span / 2.0, along), (-along, self.span / 2.0)][i / each];
            let (w, h) = if i / each % 2 == 0 { self.pad } else { (self.pad.1, self.pad.0) };
            let _ = writeln!(s, "pad {} roundrect {w}mm x {h}mm at {x:.4}mm {y:.4}mm", i + 1);
        }
        if let Some(side) = self.thermal {
            let _ = writeln!(s, "pad {} rect {side}mm x {side}mm at 0mm 0mm", self.pins + 1);
            // Holes that lead the heat to the areas inside belong to the footprint.
            for k in 0..9 {
                let at = |k: usize| 1.1 * (k as f64 - 1.0);
                let _ = writeln!(s, "pad {} tht circle 0.5mm x 0.5mm at {}mm {}mm drill 0.2mm", self.pins + 1, at(k % 3), at(k / 3));
            }
        }
        s
    }

    /// Whether a pin is ground or supply: a pair on each side, as such chips have them.
    fn supply(&self, pin: usize) -> Option<bool> {
        let each = self.pins / 4;
        match pin % each {
            k if k == each - 1 => Some(true),
            k if k == each - 2 && self.thermal.is_none() => Some(false),
            _ => None,
        }
    }

    fn part(&self) -> String {
        let mut s = String::from("part Chip {\nclass other\nbrief \"a chip\"\n");
        for i in 0..self.pins {
            let _ = match self.supply(i) {
                Some(true) => writeln!(s, "pin {} V{i} power-in operating 1.8V..3.6V", i + 1),
                Some(false) => writeln!(s, "pin {} G{i} ground", i + 1),
                None => writeln!(s, "pin {} P{i} passive", i + 1),
            };
        }
        if self.thermal.is_some() {
            let _ = writeln!(s, "pin {} EP ground", self.pins + 1);
        }
        let body = self.span - self.pad.0 + 0.4;
        let _ = writeln!(
            s,
            "footprint \"{}\" {{\n{}}}\nbody {body}mm x {body}mm x 0.9mm leads 1mm color \"#202020\"\n}}",
            self.name,
            self.footprint()
        );
        s
    }
}

/// The chip with a capacitor at each of its supplies and something at each of its pins:
/// headers behind resistors, lamps, buttons, transistors, wires to the pin opposite.
pub fn controller(chip: &Quad, seed: u64, fill: f64, rules: &str) -> Design {
    let mut rng = Random(seed);
    let r = &mut rng;
    let mut s = String::from("net V3 3.3V\nnet GND ground\nu: Chip\n");
    let _ = writeln!(s, "pw: Header4\npw.P1 -- V3\npw.P2 -- GND\npw.P3 -- V3\npw.P4 -- GND");
    if chip.thermal.is_some() {
        let _ = writeln!(s, "u.EP -- GND");
    }
    let mut signals = Vec::new();
    for i in 0..chip.pins {
        match chip.supply(i) {
            Some(true) => {
                let _ = writeln!(s, "u.V{i} -- V3\nV3 -- c{i}: Cap(100nF) {{ near u.V{i} within 4mm }} -- GND");
            }
            Some(false) => {
                let _ = writeln!(s, "u.G{i} -- GND");
            }
            None => signals.push(i),
        }
    }
    let (mut k, mut headers) = (0, 0);
    while k < signals.len() {
        let left = signals.len() - k;
        let pin = |j: usize| format!("u.P{}", signals[k + j]);
        k += match r.below(10) {
            // Neighbours that go together to a header.
            0..=3 if left >= 2 => {
                let h = headers;
                headers += 1;
                let _ = writeln!(s, "h{h}: Header4\nh{h}.P1 -- GND\nh{h}.P4 -- V3");
                let _ = writeln!(s, "{} -- rh{h}a: Res(100) -- h{h}.P2\n{} -- h{h}.P3", pin(0), pin(1));
                2
            }
            4 | 5 => {
                let _ = writeln!(s, "{} -- rl{k}: Res(1k) -- dl{k}: Led(green) -- GND", pin(0));
                1
            }
            6 => {
                let _ = writeln!(s, "{} -- ru{k}: Res(10k) -- V3\n{} -- cu{k}: Cap(100nF) -- GND", pin(0), pin(0));
                1
            }
            7 => {
                let _ =
                    writeln!(s, "{} -- rg{k}: Res(220) -- q{k}.G\nq{k}: Ao3400a\nq{k}.S -- GND\nV3 -- rd{k}: Res(1k) -- q{k}.D", pin(0));
                1
            }
            8 if left > 6 => {
                let _ = writeln!(s, "{} -- u.P{}", pin(0), signals[signals.len() - 1]);
                signals.pop();
                1
            }
            _ => {
                let _ = writeln!(s, "{} -- rp{k}: Res(10k) -- GND", pin(0));
                1
            }
        };
    }
    let text = |side: f64| {
        let uses = "use passive, connector/header, led/indicator, transistor/ao3400a";
        let board = format!("board {{ size {side:.1}mm x {side:.1}mm; corner 1mm; test-points none; {rules}\nplace pw edge left }}");
        format!("{uses}\n{}\ndevice T {{\n{s}\n{board}\n}}", chip.part())
    };
    let trial = device(&text(100.0));
    device(&text((crowding(&trial) * 1e4 / fill).sqrt()))
}
