//! What may be different in a device than in its design.

use crate::redteam::attack::{CONNECTED, Move};
use crate::redteam::device::{Feed, Surface};
use nihilo_ir::*;

/// One number of the design that may be another one in the device.
#[derive(Clone, Debug)]
pub struct Suspect {
    /// `resistance of rtop`, `volts of main`
    pub name: String,
    /// The part, if it is one on the board.
    pub part: Option<PartId>,
    pub nominal: f64,
    pub unit: Unit,
    /// What is tried first, without the nominal value.
    pub tries: Vec<f64>,
    /// Which of the circuits of [`super::stray::strays`] has it; none if it is one of the design.
    pub stray: Option<usize>,
    turn: Turn,
}

#[derive(Clone, Debug)]
enum Turn {
    /// The same number of several elements: the windings of a motor are one thing.
    Param {
        part: PartId,
        elements: Vec<String>,
        param: String,
    },
    Knob {
        part: PartId,
        stimulus: String,
    },
    Volts(Box<Feed>),
    Cable(Box<Feed>),
    Ambient,
}

/// Parts wear, break, or were never the right ones: a joint that is nearly open, a capacitor
/// that has lost most of what it had, one in the wrong place of the reel.
const SHARES: [f64; 10] = [0.01, 0.1, 0.3, 0.5, 0.7, 1.5, 2.0, 4.0, 10.0, 100.0];
/// Of a supply under load.
const VOLTS: [f64; 8] = [0.6, 0.7, 0.8, 0.9, 0.95, 1.05, 1.1, 1.2];
/// Thin and long wires and contacts that have oxidised, ohms.
const CABLES: [f64; 6] = [0.1, 0.3, 1.0, 3.0, 10.0, 30.0];
const AIR: [f64; 6] = [-20.0, 0.0, 10.0, 40.0, 60.0, 85.0];
/// Shares of the range of a knob.
const KNOB: [f64; 7] = [0.0, 0.1, 0.25, 0.5, 0.75, 0.9, 1.0];

impl Suspect {
    /// The resistor `r` of a part that no design has.
    pub fn stray(name: String, circuit: usize, part: Option<PartId>, resistor: PartId, nominal: f64, tries: &[f64]) -> Suspect {
        let turn = Turn::Param { part: resistor, elements: vec!["r".into()], param: "ohms".into() };
        Suspect { name, part, nominal, unit: Unit::Ohm, tries: tries.to_vec(), stray: Some(circuit), turn }
    }

    pub fn moves(&self, value: f64) -> Vec<Move> {
        let set = match &self.turn {
            Turn::Param { part, elements, param } => {
                let one = |e: &String| Move::Param { part: *part, element: e.clone(), param: param.clone(), value };
                return elements.iter().map(one).collect();
            }
            Turn::Knob { part, stimulus } => Move::Set { part: *part, stimulus: stimulus.clone(), value, over: 0.0 },
            Turn::Volts(feed) => return feed.volts(value, 0.0).into_iter().collect(),
            Turn::Cable(feed) => feed.cable(value),
            Turn::Ambient => Move::Ambient { celsius: value, over: 0.0 },
        };
        vec![set]
    }

    /// Values between the one that fits best and its neighbours.
    pub fn between(&self, best: f64, tried: &[f64]) -> Vec<f64> {
        let mut all: Vec<f64> = tried.iter().copied().chain([self.nominal]).collect();
        all.sort_by(f64::total_cmp);
        all.dedup();
        let below = all.iter().rev().find(|v| **v < best);
        let above = all.iter().find(|v| **v > best);
        let middle = |a: f64| if a > 0.0 && best > 0.0 && a.max(best) > 1.3 * a.min(best) { (a * best).sqrt() } else { (a + best) / 2.0 };
        below.into_iter().chain(above).map(|v| middle(*v)).collect()
    }

    pub fn show(&self, value: f64) -> String {
        if self.stray.is_some() && value >= 1e8 {
            return "none".into();
        }
        if self.stray.is_some() && value <= 0.01 {
            return "a good one".into();
        }
        if self.unit == Unit::Celsius { format!("{value:.0} °C") } else { format_si(value, self.unit) }
    }
}

/// Everything that may be different, `played` excepted: what the record itself says about the
/// world. The number of a part and the name of its stimulus, or no part for the ambient, which is `air` in C
/// otherwise.
pub fn all(d: &Design, surface: &Surface, played: &[(Option<PartId>, String)], air: f64) -> Vec<Suspect> {
    let is_played = |part: PartId, name: &str| played.iter().any(|(p, n)| *p == Some(part) && n == name);
    let mut out = Vec::new();
    for f in &surface.feeds {
        let one = |name: String, nominal, unit, tries, turn| Suspect { name, part: None, nominal, unit, tries, stray: None, turn };
        if f.element.is_some() && f.knob.as_deref().is_none_or(|k| !is_played(f.part, k)) {
            let tries = VOLTS.iter().map(|s| s * f.volts).collect();
            out.push(one(format!("voltage of the supply `{}`", f.name), f.volts, Unit::Volt, tries, Turn::Volts(f.clone().into())));
        }
        out.push(one(format!("resistance of the cable from `{}`", f.name), 0.0, Unit::Ohm, CABLES.to_vec(), Turn::Cable(f.clone().into())));
    }
    for (part, p) in d.real_parts() {
        for e in &p.elements {
            for (param, what) in worn(d.def(part).class, e.kind) {
                let Some(&nominal) = e.params.get(*param).filter(|v| **v != 0.0 && v.is_finite()) else { continue };
                if e.bind.contains_key(*param) {
                    continue;
                }
                // Those that are alike count once, with the first of them.
                let alike = |x: &&Element| x.kind == e.kind && x.params.get(*param) == Some(&nominal) && !x.bind.contains_key(*param);
                let elements: Vec<String> = p.elements.iter().filter(alike).map(|x| x.name.clone()).collect();
                if elements.first() != Some(&e.name) {
                    continue;
                }
                let others = p.elements.iter().filter(|x| x.kind == e.kind).count() > elements.len();
                let more = if others { format!(" ({})", e.name) } else { String::new() };
                out.push(Suspect {
                    name: format!("{what} of `{}`{more}", p.path),
                    part: Some(part),
                    nominal,
                    unit: e.kind.param_unit(param),
                    tries: SHARES.iter().map(|s| s * nominal).collect(),
                    stray: None,
                    turn: Turn::Param { part, elements, param: param.to_string() },
                });
            }
        }
    }
    let is_feed = |part, name: &str| surface.feeds.iter().any(|f| f.part == part && f.knob.as_deref() == Some(name));
    // A finger is no property of a device.
    let is_finger = |part, name: &str| surface.buttons.iter().any(|b| b.part == part && b.press == name);
    for k in &surface.knobs {
        let fixed = k.range.min == k.range.max || k.stimulus == CONNECTED || k.stimulus == "temperature";
        if fixed || is_played(k.part, &k.stimulus) || is_feed(k.part, &k.stimulus) || is_finger(k.part, &k.stimulus) {
            continue;
        }
        let at = |share: &f64| k.range.min + (k.range.max - k.range.min) * share;
        let tries = KNOB.iter().map(at).filter(|v| *v != k.default).collect();
        let part = (!d.def(k.part).is_virtual()).then_some(k.part);
        let turn = Turn::Knob { part: k.part, stimulus: k.stimulus.clone() };
        out.push(Suspect { name: format!("`{}`", k.name), part, nominal: k.default, unit: k.unit, tries, stray: None, turn });
    }
    if !played.iter().any(|(p, _)| p.is_none()) {
        out.push(Suspect {
            name: "temperature of the air".into(),
            part: None,
            nominal: air,
            unit: Unit::Celsius,
            tries: AIR.iter().copied().filter(|c| *c != air).collect(),
            stray: None,
            turn: Turn::Ambient,
        });
    }
    out
}

/// What of a part changes with its age, or when it is the wrong one.
fn worn(class: PartClass, kind: ElementKind) -> &'static [(&'static str, &'static str)] {
    use ElementKind::*;
    match (class, kind) {
        (PartClass::Resistor | PartClass::Fuse, Resistor) => &[("ohms", "resistance")],
        (PartClass::Capacitor, Capacitor) => &[("farads", "capacitance")],
        (PartClass::Inductor, Inductor) => &[("henries", "inductance")],
        (PartClass::Regulator, Ldo) => &[("volts", "output voltage")],
        (PartClass::Motor, Pmsm | Dcmotor) => &[("ohms", "resistance of the winding"), ("kt", "torque constant")],
        // A winding with the voltage that turning induces in it.
        (PartClass::Motor, Supply) => &[("ohms", "resistance of the winding")],
        (PartClass::Motor, Inductor) => &[("henries", "inductance of the winding")],
        (PartClass::Battery, Battery) => &[("ohms", "resistance"), ("coulombs", "charge")],
        _ => &[],
    }
}
