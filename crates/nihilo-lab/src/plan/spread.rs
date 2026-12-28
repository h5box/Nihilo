//! Good boards that differ: every value of every part, the room and the supply
//! of the jig at one edge or the other.
//!
//! A column of a Hadamard matrix says for each board at which edge a value is.
//! The columns are orthogonal, so the runs together give the effect of every
//! single value, and with their signs the worst board without trying 2^n of them.

use super::bench::Room;
use super::station;
use crate::redteam::TURNED;
use nihilo_ir::math::Exact as _;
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
    Param {
        part: PartId,
        element: usize,
        param: String,
    },
    Stimulus {
        part: PartId,
        stimulus: usize,
    },
    /// What is around the board, by the name and unit of the stimuli that stand for it.
    Around(String, Unit),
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
    /// The part that differs.
    pub fn part(&self) -> Option<PartId> {
        match self.knob {
            Knob::Param { part, .. } | Knob::Stimulus { part, .. } => Some(part),
            Knob::Around(..) | Knob::Celsius | Knob::Supply => None,
        }
    }
    /// Whether it is about the same value, whatever that is.
    pub fn is_like(&self, other: &Factor) -> bool {
        self.knob == other.knob
    }
    /// Whether it is what somebody measures beside the jig.
    pub fn is_around(&self, a: &Around) -> bool {
        match &self.knob {
            Knob::Celsius => a.unit == Unit::Celsius,
            Knob::Around(name, unit) => (name, *unit) == (&a.name, a.unit),
            _ => false,
        }
    }
    /// Its value where `at`, 0..1, lies between its edges.
    pub fn value(&self, at: f64) -> f64 {
        self.low + (self.high - self.low) * at
    }
    /// `eye.lux at 100`
    pub fn at(&self, d: &Design, high: bool) -> String {
        let value = if high { self.high } else { self.low };
        match &self.knob {
            Knob::Param { part, element, param } => {
                let p = &d.parts[*part];
                let unit = p.elements[*element].kind.param_unit(param);
                format!("{param} of `{}` at {}", p.path, format_si(value, unit))
            }
            Knob::Stimulus { part, stimulus } => {
                let s = &d.def(*part).stimuli[*stimulus];
                format!("`{}.{}` at {}", d.parts[*part].path, s.name, format_si(value, s.default.unit))
            }
            Knob::Around(name, unit) => format!("`{name}` around the board at {}", format_si(value, *unit)),
            Knob::Celsius => format!("the room at {}", format_si(value, Unit::Celsius)),
            Knob::Supply => format!("the supply at {} of its voltage", format_si(value, Unit::Percent)),
        }
    }
}

/// What tells the boards that fail from the others if one thing alone does: a factor
/// that is at one edge on all that do and at the other on all that do not.
pub fn culprit(d: &Design, factors: &[Factor], fails: &[(usize, bool)]) -> Option<String> {
    let splits = |f: usize, high: bool| fails.iter().all(|(run, fails)| at_high_edge(*run, f) == (*fails == high));
    let mut edges = (0..factors.len()).flat_map(|f| [(f, false), (f, true)]);
    edges.find(|(f, high)| splits(*f, *high)).map(|(f, high)| factors[f].at(d, high))
}

/// What moves a reading most from board to board, at the edge at which it is highest.
pub fn mover(d: &Design, factors: &[Factor], read: &[(usize, f64)]) -> Option<String> {
    let effect = |f: usize| read.iter().map(|(run, v)| if at_high_edge(*run, f) { *v } else { -*v }).sum::<f64>();
    let most = (0..factors.len()).map(|f| (f, effect(f))).max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
    (most.1 != 0.0).then(|| factors[most.0].at(d, most.1 > 0.0))
}

/// Everything that differs between good boards on a good jig.
pub fn factors(d: &Design) -> Vec<Factor> {
    let mut all = vec![
        Factor::new(Knob::Celsius, station::ROOM.0, station::ROOM.1),
        Factor::new(Knob::Supply, 1.0 - station::SUPPLY_ERROR, 1.0 + station::SUPPLY_ERROR),
    ];
    let acted = acted_on(d);
    for (part, p) in d.real_parts() {
        for (element, e) in p.elements.iter().enumerate().filter(|(_, e)| !e.is_left_out()) {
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
        for (stimulus, s) in d.def(part).stimuli.iter().enumerate().filter(|(_, s)| s.ask.is_none()) {
            let Some(range) = on_benches(s, acted.contains(&(part, s.name.as_str()))) else { continue };
            if range.min < range.max && range.min.is_finite() && range.max.is_finite() {
                all.push(Factor::new(Knob::Stimulus { part, stimulus }, range.min, range.max));
            }
        }
    }
    let around = around(d).into_iter().filter(|a| a.unit != Unit::Celsius);
    all.extend(around.map(|a| Factor::new(Knob::Around(a.name, a.unit), a.range.min, a.range.max)));
    all
}

/// What a stimulus may be from one bench to another. Without a word about that, only what
/// no scenario changes may be anything.
fn on_benches(s: &StimulusDef, is_acted_on: bool) -> Option<Range> {
    s.bench.or_else(|| s.range.filter(|_| !is_given(s) && !is_acted_on))
}

/// What somebody can measure beside the jig. All parts are in the same air.
pub fn around(d: &Design) -> Vec<Around> {
    let acted = acted_on(d);
    let mut all: Vec<Around> = Vec::new();
    for (part, _) in d.real_parts() {
        for s in &d.def(part).stimuli {
            let Some(ask) = &s.ask else { continue };
            let is_warmth = s.default.unit == Unit::Celsius;
            let room = is_warmth.then(|| Range::new(station::ROOM.0, station::ROOM.1));
            let range = room.or_else(|| on_benches(s, acted.contains(&(part, s.name.as_str()))));
            let Some(range) = range.filter(|r| r.min < r.max && r.min.is_finite() && r.max.is_finite()) else { continue };
            match all.iter_mut().find(|a| if is_warmth { a.unit == Unit::Celsius } else { (&a.name, a.unit) == (&s.name, s.default.unit) })
            {
                Some(a) => {
                    a.range = Range::new(a.range.min.min(range.min), a.range.max.max(range.max));
                    a.ask.within = a.ask.within.max(ask.within);
                }
                None => {
                    let usual = if is_warmth { Room::USUAL.celsius } else { s.default.value };
                    all.push(Around { name: s.name.clone(), unit: s.default.unit, usual, range, ask: ask.clone() });
                }
            }
        }
    }
    all
}

/// What one good board may be in and another not, each piece like the next: how full a cell is.
pub fn states(factors: &[Factor]) -> Vec<Factor> {
    factors.iter().filter(|f| matches!(f.knob, Knob::Stimulus { .. })).cloned().collect()
}

/// What is not the same from one piece of a part to the next. Weather, supply and
/// stimuli are up to the scenarios.
pub fn pieces(d: &Design) -> Vec<Factor> {
    factors(d).into_iter().filter(|f| matches!(f.knob, Knob::Param { .. })).collect()
}

/// Whether the operator sees to it: a finger on a button, a cell the right way round, the air in the room.
fn is_given(s: &StimulusDef) -> bool {
    s.name == "pressed" || s.name == TURNED || s.default.unit == Unit::Celsius
}

/// Says what the test takes for granted: whatever a scenario changes and no package
/// says anything about stays on a test bench as it starts.
pub fn taken_for_granted(d: &Design) -> Option<Diag> {
    let one = |(part, name): (PartId, &str)| {
        let s = d.def(part).stimuli.iter().find(|s| s.name == name)?;
        let silent = d.def(part).on_board() && !is_given(s) && s.bench.is_none();
        silent.then(|| format!("`{}.{name}` is {}", d.parts[part].path, format_si(s.default.value, s.default.unit)))
    };
    let all: Vec<String> = acted_on(d).into_iter().filter_map(one).collect();
    let text = format!("the limits of the test hold only where {}", all.join(" and "));
    let help = "good boards fail where it is not; `bench MIN..MAX` in the package says what there is on a test bench";
    (!all.is_empty()).then(|| Diag::note("Q010", text).help(help))
}

/// Stimuli that the scenarios change: what they stand for is up to the operator.
fn acted_on(d: &Design) -> BTreeSet<(PartId, &str)> {
    let actions = d.scenarios.iter().flat_map(|s| &s.steps).map(|s| &s.action);
    let stimuli = actions.filter_map(|a| match a {
        Action::Set { part, stimulus, .. } | Action::Pulse { part, stimulus, .. } => Some((*part, stimulus.as_str())),
        Action::Send { .. } | Action::Hang { .. } | Action::Ambient { .. } => None,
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
            let at = |volts: f64| value * (-volts / (e.params.get("n").unwrap_or(&1.0) * THERMAL_VOLTS)).exp_();
            Some((at(LIGHT_VOLTS.1), at(-LIGHT_VOLTS.0)))
        }
        (ElementKind::Diode, "is") => Some((value / JUNCTION, value * JUNCTION)),
        (ElementKind::Diode, "rs") => by(SERIES_OHMS),
        (ElementKind::Nmos | ElementKind::Pmos, "vto" | "kp") => by(TRANSISTOR),
        (ElementKind::Ldo, "volts") => {
            let output = d.def(part).pins.iter().find(|p| p.kind == PinKind::PowerOut).and_then(|p| p.operating);
            // One that begins at nothing belongs to a switch: that is what it lets through, not what it makes.
            output
                .filter(|r| r.min.is_finite() && r.max.is_finite() && r.min * r.max > 0.0)
                .map_or(by(REGULATOR_VOLTS), |r| Some((r.min, r.max)))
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
    ((run & (factor + 1)).count_ones() % 2 == 1) != (run & OPPOSITE != 0)
}

const OPPOSITE: usize = 1 << (usize::BITS - 1);

/// The board on which every factor is at the other edge.
pub fn opposite(run: usize) -> usize {
    run ^ OPPOSITE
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
            Knob::Around(name, unit) => {
                let own = d.defs.iter_mut().flat_map(|def| &mut def.stimuli);
                own.filter(|s| (&s.name, s.default.unit) == (name, *unit) && s.ask.is_some()).for_each(|s| s.default.value = value);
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
    fn the_opposite_board() {
        for (run, factor) in (0..64).flat_map(|run| (0..63).map(move |factor| (run, factor))) {
            assert_ne!(at_high_edge(run, factor), at_high_edge(opposite(run), factor));
            assert_eq!(opposite(opposite(run)), run);
        }
    }

    /// A sensor of air, and what happens to it.
    fn device(story: &str) -> Design {
        let source = "use sensor/sht40\ndevice X {\n net V 3.3V\n net GND ground\n net SDA\n net SCL\n env: Sht40\n \
             env.VDD -- V\n env.VSS -- GND\n env.SDA -- SDA\n env.SCL -- SCL\n}\n";
        compiled(format!("{source}scenario s for 1s {{\n{story}}}\n"))
    }

    fn compiled(source: String) -> Design {
        let mut p = nihilo_lang::Project::detached();
        p.overlay.insert(p.manifest.device.hardware.clone(), source);
        let compiled = nihilo_lang::compile(&p);
        compiled.design.unwrap_or_else(|| panic!("{:?}", compiled.diags))
    }

    /// The operational amplifiers of a STM32G431 are in the circuit for those who ask for them. What is not there has no tolerance.
    #[test]
    fn what_is_not_in_the_circuit_does_not_vary() {
        let source = |given: &str| format!("use mcu/stm32\ndevice X {{\n net V 3.3V\n net GND ground\n mcu: Stm32g431cb({given})\n}}\n");
        let inner = |given: &str| {
            let d = compiled(source(given));
            let all = factors(&d);
            all.iter()
                .filter(
                    |f| matches!(&f.knob, Knob::Param { part, element, .. } if d.parts[*part].elements[*element].name.starts_with("op")),
                )
                .count()
        };
        assert_eq!(inner(""), 0);
        assert!(inner("amplifiers: 1") > 0);
    }

    /// Limits allow for what there is on a test bench. Where no package says what that
    /// is and a scenario changes it, the plan says what it takes for granted.
    #[test]
    fn what_there_is_on_a_test_bench() {
        let range = |d: &Design, name: &str| {
            let named = |f: &&Factor| match &f.knob {
                Knob::Stimulus { part, stimulus } => d.def(*part).stimuli[*stimulus].name == name,
                Knob::Around(own, _) => own == name,
                _ => false,
            };
            factors(d).iter().find(named).map(|f| (f.low, f.high))
        };
        let calm = device("");
        let mut d = device("at 0s set env.humidity 90%\n at 0s set env.noise 2\n at 0s set env.temperature 30C\n");
        for d in [&calm, &d] {
            assert_eq!((range(d, "humidity"), range(d, "noise")), (Some((0.1, 0.95)), Some((0.0, 1.0))));
            assert_eq!(taken_for_granted(d), None);
        }
        d.defs.iter_mut().flat_map(|def| &mut def.stimuli).for_each(|s| s.bench = None);
        assert_eq!((range(&d, "humidity"), range(&d, "deviation")), (None, Some((-1.0, 1.0))));
        let note = taken_for_granted(&d).expect("nobody says anything about the bench");
        assert_eq!(note.code, "Q010");
        assert_eq!(note.message, "the limits of the test hold only where `env.humidity` is 45% and `env.noise` is 1");
        // No good board has a cell the wrong way round, whatever its package says about the bench.
        d.defs.iter_mut().flat_map(|def| &mut def.stimuli).filter(|s| s.name == "deviation").for_each(|s| s.name = "turned".into());
        assert_eq!(range(&d, "turned"), None);
    }

    /// What a switch lets through may be anything from nothing to its highest supply. That is no
    /// scatter among good pieces, as the range of what a regulator makes is.
    #[test]
    fn a_switch_makes_no_voltage_of_its_own() {
        let volts = |part: &str, wires: &str| {
            let mut p = nihilo_lang::Project::detached();
            let source = format!(
                "use power/{part}
device X {{
 net VIN 24V
 net GND ground
 net OUT
{wires}}}
"
            );
            p.overlay.insert(p.manifest.device.hardware.clone(), source);
            let compiled = nihilo_lang::compile(&p);
            let d = compiled.design.unwrap_or_else(|| panic!("{:?}", compiled.diags));
            let own = factors(&d).into_iter().find(|f| match &f.knob {
                Knob::Param { part, element, param } => param == "volts" && d.parts[*part].elements[*element].kind == ElementKind::Ldo,
                _ => false,
            });
            own.map(|f| (f.low, f.high)).unwrap()
        };
        let (low, high) = volts(
            "tps26600",
            " gate: Tps26600
 gate.IN -- VIN
 gate.GND -- GND
 gate.OUT -- OUT
",
        );
        assert!(low > 60.0 && high < 70.0, "good pieces open between {low} V and {high} V");
        let (low, high) = volts(
            "tlv702",
            " ldo: Tlv70233
 ldo.IN -- VIN
 ldo.GND -- GND
 ldo.OUT -- OUT
",
        );
        assert!(low < 3.3 && high > 3.3 && high - low < 0.3, "a regulator of 3.3 V makes {low} V to {high} V");
    }

    /// Two sensors are in one and the same air; another thing by the same name is not that.
    #[test]
    fn one_air_for_all() {
        let mut d = device("");
        let (part, _) = d.real_parts().find(|(id, _)| d.def(*id).stimuli.iter().any(|s| s.ask.is_some())).unwrap();
        let mut other = d.def(part).clone();
        for s in other.stimuli.iter_mut().filter(|s| s.name == "humidity") {
            s.bench = Some(Range::new(0.05, 0.5));
        }
        let mut third = other.clone();
        third.stimuli.retain(|s| s.name == "humidity");
        third.stimuli[0].default = Quantity::new(1.0, Unit::Gram);
        for def in [other, third] {
            let mut twin = d.parts[part].clone();
            twin.def = d.defs.len();
            d.defs.push(def);
            d.parts.push(twin);
        }
        let all: Vec<(String, Unit, Range)> = around(&d).into_iter().map(|a| (a.name, a.unit, a.range)).collect();
        let named = |name: &str, unit, low, high| (name.to_string(), unit, Range::new(low, high));
        let grams = named("humidity", Unit::Gram, 0.05, 0.5);
        assert_eq!(all, [named("temperature", Unit::Celsius, 15.0, 35.0), named("humidity", Unit::Percent, 0.05, 0.95), grams]);
        let factors: Vec<Factor> = factors(&d).into_iter().filter(|f| matches!(f.knob, Knob::Around(..))).collect();
        assert_eq!(factors.len(), 2);
        let (wet, _) = board(&d, &factors, false, |f| if f == 0 { 1.0 } else { 0.0 });
        let values: Vec<f64> =
            wet.defs.iter().flat_map(|def| &def.stimuli).filter(|s| s.name == "humidity").map(|s| s.default.value).collect();
        assert_eq!(values, [0.95, 0.95, 0.05]);
    }

    /// The voltage of a regulator lies in the range that its output promises. An output that may stand at 0 V,
    /// that of a switch or a charger, promises none.
    #[test]
    fn a_switch_promises_no_voltage() {
        let source = "use power/ap2112k\ndevice X {\n net V5 5V\n net V 3.3V\n net GND ground\n u: Ap2112k33\n \
             u.VIN -- V5\n u.EN -- V5\n u.GND -- GND\n u.VOUT -- V\n}\n";
        let mut d = compiled(source.into());
        let ldo = |d: &Design| {
            let has = |id: &PartId| d.parts[*id].elements.iter().position(|e| e.kind == ElementKind::Ldo).map(|e| (*id, e));
            let (part, element) = d.real_parts().find_map(|(id, _)| has(&id)).expect("the device has a regulator");
            edges(d, part, &d.parts[part].elements[element], "volts", 5.0).expect("it differs from piece to piece")
        };
        for (promised, seen) in [(Range::new(4.95, 5.2), (4.95, 5.2)), (Range::new(0.0, 23.0), (4.9, 5.1))] {
            let pins = d.defs.iter_mut().flat_map(|def| &mut def.pins);
            pins.filter(|p| p.kind == PinKind::PowerOut).for_each(|p| p.operating = Some(promised));
            assert_eq!(ldo(&d), seen);
        }
    }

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

    /// All boards name it, and so do the few on which a person tries everything.
    #[test]
    fn what_is_to_blame() {
        let d = device("");
        let factors: Vec<Factor> = (0..40).map(|f| Factor::new(Knob::Celsius, f as f64, 100.0 + f as f64)).collect();
        let n = runs(factors.len());
        for few in [false, true] {
            let boards: Vec<usize> = (0..n).filter(|run| !few || one_of_few(*run, n)).collect();
            let blamed =
                |fails: &dyn Fn(usize) -> bool| culprit(&d, &factors, &boards.iter().map(|run| (*run, fails(*run))).collect::<Vec<_>>());
            for f in 0..factors.len() {
                assert_eq!(blamed(&|run| at_high_edge(run, f)), Some(format!("the room at {}C", 100 + f)));
                assert_eq!(blamed(&|run| !at_high_edge(run, f)), Some(format!("the room at {f}C")));
            }
            assert_eq!(blamed(&|_| true), None);
            assert_eq!(blamed(&|run| at_high_edge(run, 3) && at_high_edge(run, 7)), None);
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
