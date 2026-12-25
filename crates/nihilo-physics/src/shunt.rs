//! Resistors through which a current is measured: a milliohm of copper between them and the
//! place where their voltage is taken counts like a milliohm of their own.

use crate::copper::between_pins;
use crate::load::{Flow, currents};
use nihilo_ir::*;
use std::collections::BTreeMap;

/// A resistor above this is no shunt: no copper on a board comes to a hundredth of it.
const MOST_OHMS: f64 = 0.1;

/// Every shunt whose current the runs know, once per amplifier that listens to it.
pub fn shunts(d: &Design, l: &Layout, runs: &[SimReport]) -> Vec<ShuntReport> {
    let found: Vec<(PartId, f64, [PinRef; 2])> = d.parts.iter().enumerate().flat_map(|(part, _)| taps(d, part)).collect();
    if found.is_empty() {
        return Vec::new();
    }
    let flows = currents(d, runs);
    let exact: Vec<PartId> = found.iter().map(|f| f.0).collect();
    found.into_iter().filter_map(|(shunt, ohms, taps)| look(d, l, &flows, &exact, shunt, ohms, taps)).collect()
}

fn look(
    d: &Design,
    l: &Layout,
    flows: &BTreeMap<NetId, Vec<Flow>>,
    exact: &[PartId],
    shunt: PartId,
    ohms: f64,
    taps: [PinRef; 2],
) -> Option<ShuntReport> {
    let mut amps = 0.0f64;
    let mut volts = [0.0f64; 2];
    let mut seen = false;
    for ((tap, pin), worst) in taps.into_iter().zip([0, 1]).zip(&mut volts) {
        let end = PinRef { part: shunt, pin };
        let net = d.parts[shunt].pins[pin]?;
        for flow in flows.get(&net).into_iter().flatten() {
            let pins: Vec<(PinRef, f64)> = flow.pins.iter().map(|(p, a)| (*p, *a)).collect();
            let own = flow.pins.get(&end).copied().unwrap_or(0.0);
            amps = amps.max(own.abs());
            // Copper that is not there is told by others.
            let Some(there) = between_pins(d, l, net, &pins, end, &[tap], exact).and_then(|v| v[0]) else { continue };
            seen = true;
            // Which way the current goes may be told the other way round for either side. Counted
            // from the resistor outwards, the voltage grows with the current on both.
            let more = there * if own < 0.0 { -1.0 } else { 1.0 };
            if more.abs() > worst.abs() {
                *worst = more;
            }
        }
    }
    (seen && amps > 0.0).then(|| ShuntReport { shunt, taps, ohms, amps, extra_volts: volts[0] + volts[1] })
}

/// Pairs of pins at which another part takes the voltage of a resistor: two inputs of the same
/// part, or one input and its ground.
fn taps(d: &Design, shunt: PartId) -> Vec<(PartId, f64, [PinRef; 2])> {
    let part = &d.parts[shunt];
    let [Element { kind: ElementKind::Resistor, params, .. }] = &part.elements[..] else { return Vec::new() };
    let (Some(&ohms), [Some(a), Some(b)]) = (params.get("ohms"), &part.pins[..]) else { return Vec::new() };
    if ohms > MOST_OHMS || a == b || !d.def(shunt).on_board() {
        return Vec::new();
    }
    let sides = [listeners(d, *a, shunt), listeners(d, *b, shunt)];
    let ground = |net: NetId, by: PartId| {
        let of_part = |r: &PinRef| r.part == by && d.def(by).pins[r.pin].kind == PinKind::Ground;
        d.pins_on(net).map(|(r, _)| r).find(of_part).filter(|_| d.nets[net].kind == NetKind::Ground)
    };
    let mut parts: Vec<PartId> = sides.iter().flatten().map(|x| x.0).collect();
    parts.sort_unstable();
    parts.dedup();
    let one = |by: PartId| {
        let of = |side: usize, net: NetId| -> Vec<PinRef> {
            let own: Vec<PinRef> = sides[side].iter().filter(|x| x.0 == by).map(|x| x.1).collect();
            if own.is_empty() { ground(net, by).into_iter().collect() } else { own }
        };
        let (left, right) = (of(0, *a), of(1, *b));
        let all = left.iter().flat_map(|x| right.iter().map(move |y| [*x, *y]));
        // A driver of three phases has three inputs on ground, and the source or their names say whose is whose.
        let belongs = |[x, y]: &[PinRef; 2]| {
            let said = |pin: &PinRef, end: usize| d.taps.iter().any(|t| t.pin == *pin && t.at == PinRef { part: shunt, pin: end });
            let name = |p: &PinRef| d.def(p.part).pins[p.pin].name.as_str();
            (usize::from(said(x, 0)) + usize::from(said(y, 1)), x.part == by && y.part == by && are_a_pair(name(x), name(y)))
        };
        let best = all.map(|pair| (belongs(&pair), pair)).reduce(|a, b| if b.0 > a.0 { b } else { a })?;
        Some((shunt, ohms, best.1))
    };
    parts.into_iter().filter_map(one).collect()
}

/// `SPA` and `SNA`, `IN+` and `IN-`: one sign differs.
fn are_a_pair(a: &str, b: &str) -> bool {
    let differ: Vec<(char, char)> = a.chars().zip(b.chars()).filter(|(x, y)| x != y).collect();
    a.chars().count() == b.chars().count() && matches!(differ[..], [('P' | 'N' | '+' | '-' | 'M', 'P' | 'N' | '+' | '-' | 'M')])
}

/// Parts with an analog input on the net, or behind a resistor that hangs on it, and the pin on
/// the net itself where they take its voltage.
fn listeners(d: &Design, net: NetId, shunt: PartId) -> Vec<(PartId, PinRef)> {
    let analog = |net: NetId| d.pins_on(net).filter(|(r, p)| p.kind == PinKind::Analog && !d.def(r.part).is_virtual()).map(|(r, _)| r);
    let mut out: Vec<(PartId, PinRef)> = analog(net).map(|r| (r.part, r)).collect();
    for (r, _) in d.pins_on(net).filter(|(r, _)| r.part != shunt) {
        let part = &d.parts[r.part];
        let ([Element { kind: ElementKind::Resistor, .. }], [Some(a), Some(b)]) = (&part.elements[..], &part.pins[..]) else { continue };
        let far = if *a == net { *b } else { *a };
        if d.nets[far].kind == NetKind::Signal {
            out.extend(analog(far).map(|x| (x.part, r)));
        }
    }
    out
}
