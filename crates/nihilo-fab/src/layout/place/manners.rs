//! What netlist and models say about who disturbs whom: which parts had better keep away
//! from each other, and which nets have to be short. Taste, not rules: the wishes of the
//! source come first, and where there is no room these give way.

use super::rings::{is_supply, rings, single};
use nihilo_ir::*;

/// Between what switches and what listens to small voltages, millimetres. An estimate: the
/// field of a loop above a plane fades with the square of the distance, and its own size is
/// about this.
const QUIET_MM: f64 = 5.0;
/// Between what gets hot and what feels heat, millimetres. An estimate, see docs/PHYSICS.md:
/// copper spreads the heat of a small part over about as much.
const COOL_MM: f64 = 10.0;
/// Between the courtyards around a chip whose pins leave it only outwards, for tracks, vias and
/// the ways between them. Of nine boards with a QFN-32 or QFN-56 three were left with open
/// connections without it, none with it, and two of four with 0.6 mm.
const ESCAPE_MM: f64 = 1.4;
/// What a millimetre counts of a net that hears everything around it, and of one that
/// carries the voltage of a shunt, which is a few millivolts.
const FAINT: f64 = 1.5;
const TINY: f64 = 3.0;
/// The same of a net of a crystal. Its place is at the pins, before that of anything else.
const CLOCK: f64 = 12.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Manners {
    /// It switches amperes within nanoseconds.
    is_loud: bool,
    /// It has to do with small voltages.
    listens: bool,
    is_hot: bool,
    feels_heat: bool,
    /// Its pins are close to each other, and a pad for the heat fills the room below it.
    is_dense: bool,
}

/// For every part of a design.
pub struct Society<'d> {
    d: &'d Design,
    all: Vec<Manners>,
}

impl<'d> Society<'d> {
    pub fn new(d: &'d Design, parts: &[PartId]) -> Society<'d> {
        let mut all = vec![Manners::default(); d.parts.len()];
        for ring in rings(d, parts) {
            // Between capacitor and shunt.
            for s in &ring[1..3] {
                all[s.part] = Manners { is_loud: true, is_hot: true, ..all[s.part] };
            }
        }
        for &p in parts {
            let def = d.def(p);
            all[p].is_hot |= def.class == PartClass::Regulator || d.parts[p].elements.iter().any(|e| e.kind == ElementKind::Ldo);
            all[p].feels_heat = def.stimuli.iter().any(|s| s.name.contains("temperature"));
            all[p].is_dense = is_dense(d.footprint(p));
            all[p].listens = !all[p].is_loud && d.parts[p].pins.iter().flatten().any(|n| weight(d, *n) > 1.0);
        }
        Society { d, all }
    }

    /// Room for tracks and vias of a chip without leads.
    pub fn escape(&self, a: PartId, b: PartId) -> f64 {
        if self.all[a].is_dense || self.all[b].is_dense { ESCAPE_MM } else { 0.0 }
    }

    /// How far apart two parts had better stand because one disturbs the other.
    pub fn distance(&self, a: PartId, b: PartId) -> f64 {
        let (p, q) = (self.all[a], self.all[b]);
        let heat = (p.is_hot && q.feels_heat) || (q.is_hot && p.feels_heat);
        let noise = (p.is_loud && q.listens) || (q.is_loud && p.listens);
        // What is connected has to come close.
        let together = || {
            let signal = |n: NetId| is_signal(self.d, n);
            self.d.parts[a].pins.iter().flatten().any(|n| signal(*n) && self.d.parts[b].pins.contains(&Some(*n)))
        };
        let heat = if heat { COOL_MM } else { 0.0 };
        if noise && !together() { heat.max(QUIET_MM) } else { heat }
    }
}

pub fn is_dense(f: &Footprint) -> bool {
    /// Between the middles of neighbours. Two tracks leave room for a via between them from
    /// here on.
    const PITCH_MM: f64 = 0.5;
    /// Smaller pads leave room for vias beside them.
    const FILLS_MM: f64 = 1.5;
    let apart = |a: &Pad, b: &Pad| nihilo_geom::length((a.x - b.x, a.y - b.y));
    let close = |a: &&Pad| f.pads.iter().any(|b| a.num != b.num && apart(a, b) < PITCH_MM + 0.01);
    f.pads.iter().any(|p| p.w.min(p.h) > FILLS_MM) && f.pads.iter().filter(close).count() >= 12
}

fn is_signal(d: &Design, net: NetId) -> bool {
    d.nets[net].kind != NetKind::Ground && !is_supply(d, net)
}

/// What a millimetre of a net counts, against one that nothing disturbs.
pub fn weight(d: &Design, net: NetId) -> f64 {
    /// Ohms: more is no shunt.
    const SHUNT: f64 = 0.1;
    if !is_signal(d, net) {
        return 1.0;
    }
    let on = |r: &PinRef| d.def(r.part).on_board();
    if d.pins_on(net).any(|(r, _)| on(&r) && d.def(r.part).class == PartClass::Crystal) {
        return CLOCK;
    }
    let measured = d.functions.iter().filter(|f| f.interface == Interface::Adc);
    let measured = measured.flat_map(|f| f.pins.iter().map(|(_, pin)| d.parts[f.part].pins[*pin])).any(|n| n == Some(net));
    let analog = measured || d.pins_on(net).any(|(r, pin)| on(&r) && pin.kind == PinKind::Analog);
    let shunt =
        d.pins_on(net).any(|(r, _)| on(&r) && single(d, r.part, ElementKind::Resistor, "ohms").is_some_and(|(_, ohms)| ohms <= SHUNT));
    // The ends of a transistor are analog pins of nothing: a net that switches is not faint.
    let switches = d.pins_on(net).any(|(r, _)| on(&r) && d.def(r.part).class == PartClass::Inductor);
    match (analog, shunt) {
        _ if switches => 1.0,
        (true, true) => TINY,
        (true, false) => FAINT,
        _ => 1.0,
    }
}
