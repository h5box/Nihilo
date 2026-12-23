//! Good boards that differ: every value of every part, the room and the supply
//! of the jig at one edge or the other.
//!
//! A column of a Hadamard matrix says for each board at which edge a value is.
//! The columns are orthogonal, so the runs together give the effect of every
//! single value, and with their signs the worst board without trying 2^n of them.

use super::bench::Room;
use super::station;
use nihilo_ir::*;
use std::collections::BTreeSet;

/// Class 2 ceramics, the usual kind: ±10 % or ±20 % as made, and less with heat.
const CAPACITOR: f64 = 0.2;
/// Resistors inside a part, of which the data sheet names no tolerance.
const INNER_RESISTOR: f64 = 0.3;
const INDUCTOR: f64 = 0.2;
/// The buzzer MLT-8530 has 16 ± 3 ohm.
const COIL_OHMS: f64 = 0.2;
/// Saturation current of junctions, times or divided by: ±30 mV.
const JUNCTION: f64 = 3.0;
/// Forward voltage of an indicator below and above the typical curve, V. Makers sort them,
/// and any bin may come: 1.8 to 2.4 V for KT-0603R, 2.5 to 3.1 V for KT-0603G.
const LIGHT_VOLTS: (f64, f64) = (0.3, 0.46);
/// kT/q at 25 °C.
const THERMAL_VOLTS: f64 = 0.0257;
const SERIES_OHMS: f64 = 0.3;
/// Threshold and gain of field-effect transistors.
const TRANSISTOR: f64 = 0.3;
const REGULATOR_VOLTS: f64 = 0.02;
/// What a regulator takes for itself: 55 uA as a rule and 80 uA at most for the AP2112K.
const REGULATOR_OWN: f64 = 0.5;
/// Its drop: 125 mV as a rule and 200 mV at most for the same.
const REGULATOR_DROP: f64 = 0.6;
const REGULATOR_LIMIT: f64 = 0.3;
const LOAD_AMPS: f64 = 0.3;

/// Something that is not the same on every board.
#[derive(Clone, Debug, PartialEq)]
enum Knob {
    Param { part: PartId, element: usize, param: String },
    Stimulus { part: PartId, stimulus: usize },
    Celsius,
    Supply,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Factor {
    knob: Knob,
    pub low: f64,
    pub high: f64,
    /// Its low edge while the board has no power, if that is another one.
    asleep: Option<f64>,
}

impl Factor {
    fn new(knob: Knob, low: f64, high: f64) -> Factor {
        Factor { knob, low, high, asleep: None }
    }
}

/// Everything that differs between good boards on a good jig.
pub fn factors(d: &Design) -> Vec<Factor> {
    let mut all = vec![
        Factor::new(Knob::Celsius, station::ROOM.0, station::ROOM.1),
        Factor::new(Knob::Supply, 1.0 - station::SUPPLY_ERROR, 1.0 + station::SUPPLY_ERROR),
    ];
    let acted = acted_on(d);
    for (part, p) in d.real_parts() {
        for (element, e) in p.elements.iter().enumerate() {
            for (param, value) in &e.params {
                if let Some((low, high)) = edges(d, part, e, param, *value).filter(|(low, high)| low < high) {
                    let knob = Knob::Param { part, element, param: param.clone() };
                    // The models draw a share of their current from any voltage. A
                    // chip far below the one it works at may as well draw none.
                    let draws = matches!((e.kind, param.as_str()), (ElementKind::Ldo, "iq") | (ElementKind::Load, "amps"));
                    all.push(Factor { asleep: draws.then_some(0.0), ..Factor::new(knob, low, high) });
                }
            }
        }
        for (stimulus, s) in d.def(part).stimuli.iter().enumerate() {
            let Some(range) = s.range else { continue };
            // A finger and the air are not properties of a board.
            let outside = s.name == "pressed" || s.default.unit == Unit::Celsius || acted.contains(&(part, s.name.as_str()));
            if !outside && range.min.is_finite() && range.max.is_finite() {
                all.push(Factor::new(Knob::Stimulus { part, stimulus }, range.min, range.max));
            }
        }
    }
    all
}

/// Stimuli that the scenarios change: what they stand for is up to the operator.
fn acted_on(d: &Design) -> BTreeSet<(PartId, &str)> {
    let actions = d.scenarios.iter().flat_map(|s| &s.steps).map(|s| &s.action);
    let stimuli = actions.filter_map(|a| match a {
        Action::Set { part, stimulus, .. } | Action::Pulse { part, stimulus, .. } => Some((*part, stimulus.as_str())),
        Action::Send { .. } | Action::Ambient { .. } => None,
    });
    stimuli.collect()
}

/// Least and largest value of a parameter among pieces that the maker calls good.
fn edges(d: &Design, part: PartId, e: &Element, param: &str, value: f64) -> Option<(f64, f64)> {
    let by = |share: f64| Some((value * (1.0 - share), value * (1.0 + share)));
    let p = &d.parts[part];
    match (e.kind, param) {
        (ElementKind::Resistor, "ohms") if d.def(part).class == PartClass::Resistor => {
            by(p.params.get("tolerance").map_or(INNER_RESISTOR, |t| t.value))
        }
        (ElementKind::Resistor, "ohms") => by(INNER_RESISTOR),
        (ElementKind::Capacitor, "farads") => by(CAPACITOR),
        (ElementKind::Inductor, "henries") => by(INDUCTOR),
        (ElementKind::Inductor, "dcr") => by(COIL_OHMS),
        // More voltage for the same current is less saturation current.
        (ElementKind::Diode, "is") if d.def(part).class == PartClass::Led => {
            let at = |volts: f64| value * (-volts / (e.params.get("n").unwrap_or(&1.0) * THERMAL_VOLTS)).exp();
            Some((at(LIGHT_VOLTS.1), at(-LIGHT_VOLTS.0)))
        }
        (ElementKind::Diode, "is") => Some((value / JUNCTION, value * JUNCTION)),
        (ElementKind::Diode, "rs") => by(SERIES_OHMS),
        (ElementKind::Nmos | ElementKind::Pmos, "vto" | "kp") => by(TRANSISTOR),
        (ElementKind::Ldo, "volts") => {
            let output = d.def(part).pins.iter().find(|p| p.kind == PinKind::PowerOut).and_then(|p| p.operating);
            output.filter(|r| r.min.is_finite() && r.max.is_finite()).map_or(by(REGULATOR_VOLTS), |r| Some((r.min, r.max)))
        }
        (ElementKind::Ldo, "iq") => by(REGULATOR_OWN),
        (ElementKind::Ldo, "dropout_ohms") => by(REGULATOR_DROP),
        (ElementKind::Ldo, "limit" | "short") => by(REGULATOR_LIMIT),
        (ElementKind::Load, "amps") => by(LOAD_AMPS),
        _ => None,
    }
}

/// Number of boards that show the effect of each of `factors` things by itself.
pub fn runs(factors: usize) -> usize {
    (factors + 1).next_power_of_two()
}

/// Edge at which a factor is on a board: entry of Sylvester's Hadamard matrix.
/// Column 0 is constant and belongs to the mean.
pub fn at_high_edge(run: usize, factor: usize) -> bool {
    (run & (factor + 1)).count_ones() % 2 == 1
}

/// A few of all `runs` that between them have every factor at both edges: all are low
/// on the first, and one with a single bit shows every factor high whose number has it.
pub fn one_of_few(run: usize, runs: usize) -> bool {
    run == 0 || run.is_power_of_two() || run + 1 == runs
}

/// The board and the room in which each factor has the value that `at` picks
/// between its edges, 0..1; `asleep` for what is measured without power.
pub fn board(d: &Design, factors: &[Factor], asleep: bool, at: impl Fn(usize) -> f64) -> (Design, Room) {
    let mut d = d.clone();
    let mut room = Room::USUAL;
    for (i, f) in factors.iter().enumerate() {
        let low = f.asleep.filter(|_| asleep).unwrap_or(f.low);
        let value = low + (f.high - low) * at(i);
        match &f.knob {
            Knob::Param { part, element, param } => {
                d.parts[*part].elements[*element].params.insert(param.clone(), value);
            }
            Knob::Stimulus { part, stimulus } => {
                // Two pieces of one type differ.
                let own = d.def(*part).clone();
                if d.parts.iter().filter(|p| p.def == d.parts[*part].def).count() > 1 {
                    d.defs.push(own);
                    d.parts[*part].def = d.defs.len() - 1;
                }
                let def = d.parts[*part].def;
                d.defs[def].stimuli[*stimulus].default.value = value;
            }
            Knob::Celsius => room.celsius = value,
            Knob::Supply => room.supply = value,
        }
    }
    (d, room)
}

/// Everything a good board may read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spread {
    pub low: f64,
    pub high: f64,
    /// Edge of every factor on the board that reads most, if one was sought. The
    /// opposite edges make the board that reads least.
    pub top: Vec<bool>,
}

impl Spread {
    pub fn include(&mut self, v: f64) {
        (self.low, self.high) = (self.low.min(v), self.high.max(v));
    }
}

/// The spread of a reading from what the boards of [`at_high_edge`] read: every
/// single effect added up, and what they leave unexplained. Where two values act
/// on each other the board at `top` may still read more.
pub fn worst(readings: &[f64], factors: usize) -> Spread {
    let n = readings.len();
    let mean = readings.iter().sum::<f64>() / n as f64;
    let signed = |run: usize, factor: usize| if at_high_edge(run, factor) { readings[run] } else { -readings[run] };
    let effects: Vec<f64> = (0..factors.min(n - 1)).map(|f| (0..n).map(|run| signed(run, f)).sum::<f64>() / n as f64).collect();
    // What the sum of the single effects does not explain: they act on each other.
    let explained = |run: usize| effects.iter().enumerate().map(|(f, e)| if at_high_edge(run, f) { *e } else { -*e }).sum::<f64>();
    let interplay = (0..n).map(|run| (readings[run] - mean - explained(run)).abs()).fold(0.0, f64::max);
    let reach = effects.iter().map(|e| e.abs()).sum::<f64>() + interplay;
    Spread { low: mean - reach, high: mean + reach, top: effects.iter().map(|e| *e > 0.0).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_are_orthogonal() {
        let n = runs(40);
        assert_eq!(n, 64);
        for a in 0..n - 1 {
            assert_eq!((0..n).filter(|run| at_high_edge(*run, a)).count(), n / 2);
            for b in 0..a {
                assert_eq!((0..n).filter(|run| at_high_edge(*run, a) == at_high_edge(*run, b)).count(), n / 2);
            }
        }
    }

    #[test]
    fn a_few_boards_show_both_edges() {
        for n in [2, 8, 64, 256] {
            let few: Vec<usize> = (0..n).filter(|run| one_of_few(*run, n)).collect();
            assert!(few.len() <= 10, "{few:?}");
            for f in 0..n - 1 {
                let high = few.iter().filter(|run| at_high_edge(**run, f)).count();
                assert!(high > 0 && high < few.len(), "factor {f} of {n}");
            }
        }
    }

    #[test]
    fn worst_of_all_corners() {
        /// 1 for a factor at its high edge, -1 at its low one.
        type Signs<'a> = &'a dyn Fn(usize) -> f64;
        // Five factors and a product of two of them: all 32 corners against 8 runs.
        let f = |s: Signs| 10.0 + 3.0 * s(0) - 2.0 * s(1) + 0.5 * s(2) + s(3) - 0.1 * s(4) + 0.2 * s(0) * s(1);
        let sign = |high: bool| if high { 1.0 } else { -1.0 };
        let corners: Vec<f64> = (0..32).map(|c| f(&|i| sign(c >> i & 1 == 1))).collect();
        let (low, high) = corners.iter().fold((f64::MAX, f64::MIN), |r, v| (r.0.min(*v), r.1.max(*v)));
        let n = runs(5);
        let read = |f: &dyn Fn(Signs) -> f64| (0..n).map(|run| f(&|i| sign(at_high_edge(run, i)))).collect::<Vec<f64>>();
        // Without the product the runs alone say it exactly.
        let exact = worst(&read(&|s| f(s) - 0.2 * s(0) * s(1)), 5);
        assert!((exact.low - 3.4).abs() < 1e-9 && (exact.high - 16.6).abs() < 1e-9, "{exact:?}");
        let mut found = worst(&read(&f), 5);
        assert!(found.high - found.low < 1.2 * (high - low), "{found:?} is far wider than {low}..{high}");
        // The product hides behind the third factor; the two boards at the ends show it.
        let top = found.top.clone();
        found.include(f(&|i| sign(top[i])));
        found.include(f(&|i| sign(!top[i])));
        assert!(found.low <= low && found.high >= high, "{found:?} misses {low}..{high}");
    }
}
