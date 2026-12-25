//! Who takes what from a net: the question of whoever wonders why a sleeping device empties its battery.

use crate::circuit::fed_at;
use nihilo_ir::{Design, ElementKind, NetId, Node, NodeReport, PartId, PinKind};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Way {
    Takes,
    Gives,
    /// Only the magnitude is known: a battery is charged and discharged.
    Either,
}

/// What one part has to do with the current of a net.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Share {
    pub part: PartId,
    /// Where the current goes on, if the part does nothing but let it through.
    pub to: Option<NetId>,
    pub way: Way,
    /// Mean over the scenario, and over [`nihilo_ir::End`] of it, A.
    pub amps: f64,
    pub at_end: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Who {
    /// Those that took most at the end come first.
    pub shares: Vec<Share>,
    /// Parts on the net whose current nobody counts by itself, such as the output of a regulator with a model.
    pub uncounted: Vec<PartId>,
    /// What those who give deliver more than the others take, over the scenario and at its end, A. Not known while
    /// something gives that is not counted.
    pub rest: Option<(f64, Option<f64>)>,
}

/// What rounding and the ripple of a current may take from a balance, of all that is given.
const SLACK: f64 = 0.02;

/// The current of a part is counted at its supply if it has a model, else in its first element. Pins of
/// signals, further elements of a part and capacitors are not told apart; they are in `rest`.
pub fn who(d: &Design, n: &NodeReport, net: NetId) -> Who {
    let volts = |net: NetId| (n.nets[net].avg_volts, n.end.as_ref().map(|e| e.volts[net]));
    let (mut shares, mut uncounted) = (Vec::new(), Vec::new());
    for (part, p) in d.parts.iter().enumerate() {
        if !p.pins.contains(&Some(net)) {
            continue;
        }
        let (amps, at_end) = (n.parts[part].avg_amps, n.end.as_ref().map(|e| e.amps[part]));
        if let Some(pin) = fed_at(d, part) {
            if p.pins[pin] == Some(net) {
                // Counted with its sign, positive into the part: a motor that brakes gives.
                if at_end.unwrap_or(amps) < 0.0 {
                    shares.push(Share { part, to: None, way: Way::Gives, amps: -amps, at_end: at_end.map(|a| -a) });
                } else {
                    shares.push(Share { part, to: None, way: Way::Takes, amps, at_end });
                }
            }
        } else if let Some(b) = n.batteries.iter().find(|b| b.part == part && net != d.ground) {
            // Between its cells and its contacts lie its plug and its leads.
            shares.push(Share { part, to: None, way: if b.charged { Way::Either } else { Way::Gives }, amps, at_end });
            continue;
        } else if let Some(e) = p.elements.first() {
            use ElementKind::*;
            let ends = match e.kind {
                Resistor | Inductor | Diode | Switch | Load | Supply | Battery | Dcmotor | Ldo => Some((0, 1)),
                Nmos | Pmos | Npn | Pnp => Some((0, 2)),
                _ => None,
            };
            let at = |i: usize| if let Node::Pin(pin) = e.nodes[i] { p.pins[pin] } else { None };
            let Some((from, to)) = ends.map(|(a, b)| (at(a), at(b))).filter(|(a, b)| a != b && [*a, *b].contains(&Some(net))) else {
                continue;
            };
            let first = from == Some(net);
            let other = if first { to } else { from };
            let way = match e.kind {
                Supply if first => Way::Gives,
                Supply => Way::Takes,
                Load | Diode | Ldo if first => Way::Takes,
                Load | Diode | Ldo => Way::Gives,
                Battery => Way::Either,
                _ => match other {
                    // Where it rests at the end is what counts for a device that sleeps.
                    Some(other) if volts(net).1.unwrap_or(volts(net).0) >= volts(other).1.unwrap_or(volts(other).0) => Way::Takes,
                    Some(_) => Way::Gives,
                    None => Way::Either,
                },
            };
            shares.push(Share { part, to: other, way, amps, at_end });
            continue;
        }
        let def = d.def(part);
        if def.pins.iter().zip(&p.pins).any(|(pin, on)| *on == Some(net) && pin.kind == PinKind::PowerOut) {
            uncounted.push(part);
        }
    }
    let size = |s: &Share| (s.at_end.unwrap_or(s.amps).abs(), s.amps.abs());
    shares.sort_by(|a, b| size(b).partial_cmp(&size(a)).unwrap_or(std::cmp::Ordering::Equal).then(a.part.cmp(&b.part)));
    let given = |of: fn(&Share) -> f64| shares.iter().filter(|s| s.way == Way::Gives).map(of).sum::<f64>();
    let known = uncounted.is_empty() && shares.iter().all(|s| s.way != Way::Either) && shares.iter().any(|s| s.way == Way::Gives);
    let sum = |of: fn(&Share) -> f64| shares.iter().map(|s| if s.way == Way::Gives { of(s) } else { -of(s) }).sum::<f64>();
    let rest = known.then(|| (sum(|s| s.amps), n.end.as_ref().map(|_| sum(|s| s.at_end.unwrap_or(0.0)))));
    // More is taken than given: somebody gives who is not counted, such as a host behind its cable.
    let rest = rest.filter(|r| r.0 >= -SLACK * given(|s| s.amps) && r.1.is_none_or(|r| r >= -SLACK * given(|s| s.at_end.unwrap_or(0.0))));
    Who { shares, uncounted, rest }
}
