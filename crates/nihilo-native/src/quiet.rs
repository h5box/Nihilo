//! Chips that take nothing at all: which ones a promise about a small current may hang on, and what is watched to find out.

use crate::circuit::fed_at;
use nihilo_ir::{Design, Element, ElementKind, Expect, Expectation, NetId, Node, PartId, PinKind, Range, Scenario};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Less than what leaks through the pins of any chip, A.
pub const NOTHING_AMPS: f64 = 100e-12;
/// Below that no chip does anything.
pub const DEAD_VOLTS: f64 = 1.0;
/// What one may take that is switched off, A: breakers and drivers of motors have some 5 to 50 uA in their sheets.
pub const OFF_AMPS: f64 = 100e-6;
/// A source that gives less is not what a device lives on: so much leaks through one that is switched off, A.
pub const IDLE_AMPS: f64 = 1e-6;
/// Who allows more than this does not think of what chips take that are off, A.
const SMALL_AMPS: f64 = 10e-3;
/// So many voltages may be watched at one time besides those of the scenario: `NH_WINDOWS` without `WINDOWS`.
const WINDOWS: usize = 64;

/// A chip of the board whose current is known.
pub struct Chip {
    pub part: PartId,
    pub supply: NetId,
    /// It takes something, which nobody counts, unless this net is dead: the output of a regulator without a model.
    pub off: Option<NetId>,
}

/// Those whose current is counted at their supply, and regulators without a model beside which nothing draws.
pub fn chips(d: &Design) -> Vec<Chip> {
    use ElementKind::*;
    let chip = |part: PartId| {
        let (p, def) = (&d.parts[part], d.def(part));
        let supply = |pin: usize| p.pins[pin].filter(|_| def.on_board() && def.pins[pin].kind == PinKind::PowerIn);
        if let Some(pin) = fed_at(d, part) {
            return Some(Chip { part, supply: supply(pin)?, off: None });
        }
        let first = p.elements.first().filter(|e| e.kind == Ldo)?;
        let draws = |e: &Element| matches!(e.kind, Load | Supply | Resistor) && e.nodes.contains(&first.nodes[0]);
        let (Node::Pin(from), Node::Pin(to)) = (&first.nodes[0], &first.nodes[1]) else { return None };
        let off = p.pins[*to].filter(|_| first.params["iq"] > 0.0);
        (!p.elements.iter().any(draws)).then_some(Chip { part, supply: supply(*from)?, off })
    };
    (0..d.parts.len()).filter_map(chip).collect()
}

/// What may feed the device from outside.
pub fn sources(d: &Design) -> BTreeSet<PartId> {
    let gives = |e: &Element| matches!(e.kind, ElementKind::Supply | ElementKind::Battery);
    (0..d.parts.len()).filter(|&i| !d.def(i).on_board() && d.parts[i].elements.iter().any(gives)).collect()
}

/// What is watched of a chip or a source in the window of a promise, by the places in the scenario.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Probe {
    pub promise: usize,
    pub part: PartId,
    pub all: Vec<usize>,
}

/// Lets a scenario watch, besides what it promises, chips and sources during each window in which it promises a small
/// current. One was silent if everything in `all` came true.
pub fn listen(d: &Design, sc: &Scenario) -> (Scenario, Vec<Probe>) {
    let (mut out, mut probes, mut windows) = (sc.clone(), Vec::new(), 0);
    let (chips, sources) = (chips(d), sources(d));
    for (promise, e) in sc.expects.iter().enumerate() {
        let Expectation::Amps { range, from, to, .. } = e.check else { continue };
        if !(range.max > 0.0 && range.max <= SMALL_AMPS) {
            continue;
        }
        let first = out.expects.len();
        let mut watch = |check: Expectation| {
            let same = out.expects[first..].iter().position(|e| e.check == check);
            first
                + same.unwrap_or_else(|| {
                    out.expects.push(Expect { node: e.node, check, text: String::new(), origin: None });
                    out.expects.len() - 1 - first
                })
        };
        for c in &chips {
            let volts = |net, range| Expectation::Volts { net, range, from, to };
            let mut all = vec![watch(Expectation::Amps { part: c.part, range: Range::new(-NOTHING_AMPS, NOTHING_AMPS), from, to })];
            all.push(watch(volts(c.supply, Range::new(DEAD_VOLTS, f64::INFINITY))));
            all.extend(c.off.map(|net| watch(volts(net, Range::new(f64::NEG_INFINITY, DEAD_VOLTS)))));
            probes.push(Probe { promise, part: c.part, all });
        }
        // A charger that is not plugged in gives nothing, and the battery beside it is the only source.
        for &part in &sources {
            let all = vec![watch(Expectation::Amps { part, range: Range::new(-IDLE_AMPS, IDLE_AMPS), from, to })];
            probes.push(Probe { promise, part, all });
        }
        windows += out.expects[first..].iter().filter(|e| matches!(e.check, Expectation::Volts { .. })).count();
        if windows > WINDOWS {
            out.expects.truncate(first);
            probes.retain(|p| p.promise != promise);
            break;
        }
    }
    (out, probes)
}
