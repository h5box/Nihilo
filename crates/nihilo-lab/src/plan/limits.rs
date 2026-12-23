//! From what good boards read to what the jig lets pass.

use super::bench::Reading;
use super::draft::value;
use super::spread::worst;
use super::station;
use nihilo_ir::*;

/// Between the worst good board and the limit lies a quarter of the spread of
/// good boards, for what the models of the parts leave out.
const GUARD: f64 = 0.25;
/// Consumption of a chip from piece to piece. Its model has a single value.
const CHIPS: f64 = 0.3;
/// A person notices when a light or a tone is this many times stronger or weaker.
const EYE: f64 = 3.0;
/// Digits of a limit.
const DIGITS: i32 = 3;

/// How the numbers of a step are compared.
#[derive(Clone, Copy, PartialEq)]
enum Scale {
    Linear,
    /// Ratios count.
    Log,
}

/// Numbers that a step reads. None if there was nothing to read.
pub fn numbers(r: &Reading) -> Option<Vec<f64>> {
    match r {
        Reading::Number(v) => Some(vec![*v]),
        Reading::Text { numbers, .. } => Some(numbers.clone()),
        Reading::Seen(seen) => Some(seen.iter().map(|(_, text)| value(text)).collect()),
        Reading::Done => Some(Vec::new()),
        _ => None,
    }
}

/// The range of a number over all good boards, from its readings on the boards of
/// [`at_high_edge`](super::spread::at_high_edge).
pub fn spread(action: &TestAction, readings: &[f64], factors: usize) -> (f64, f64) {
    let (min, max) = readings.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |r, v| (r.0.min(*v), r.1.max(*v)));
    if min == max {
        return (min, max);
    }
    match action {
        TestAction::MeasureOhms { .. } | TestAction::MeasureFarads { .. } => {
            // A meter that shows "open" on some boards shows no number to reckon with.
            if max >= OPEN_OHMS {
                return (min, max);
            }
            let logs: Vec<f64> = readings.iter().map(|v| v.max(1e-12).ln()).collect();
            let (low, high) = worst(&logs, factors);
            (low.exp(), high.exp())
        }
        _ => worst(readings, factors),
    }
}

/// A meter sees more of a board without power than its models tell.
pub fn asleep(d: &Design, action: &TestAction, range: (f64, f64)) -> (f64, f64) {
    let TestAction::MeasureOhms { from, .. } = action else { return range };
    let supply = |(r, pin): &(PinRef, &PinDef)| matches!(pin.kind, PinKind::PowerIn | PinKind::PowerOut) && !d.def(r.part).is_virtual();
    let chips = d.pins_on(*from).filter(supply).count() as f64;
    let low = 1.0 / (1.0 / range.0.max(1e-3) + chips / station::ASLEEP);
    (low, if range.1 >= station::LEAKY { OPEN_OHMS } else { range.1 })
}

/// The step with limits around what good boards read, `good`, one range for each
/// number, and between them and what boards with a fault read, `bad`.
pub fn limited(action: &TestAction, good: &[(f64, f64)], resolution: &[f64], bad: &[Vec<f64>]) -> TestAction {
    let mut action = action.clone();
    let others = |i: usize| bad.iter().filter_map(move |b| b.get(i).copied());
    match &mut action {
        TestAction::MeasureOhms { min, max, .. } => {
            (*min, *max) = bounds(good[0], Scale::Log, station::ohms_error, others(0));
            if good[0].1 >= station::OPEN {
                *max = OPEN_OHMS;
            }
        }
        TestAction::MeasureFarads { min, max, .. } => (*min, *max) = bounds(good[0], Scale::Log, station::farads_error, others(0)),
        TestAction::MeasureVolts { min, max, .. } => (*min, *max) = bounds(good[0], Scale::Linear, station::volts_error, others(0)),
        TestAction::MeasureSupplyAmps { min, max } => {
            (*min, *max) = bounds(good[0], Scale::Linear, |i| station::amps_error(i) + CHIPS * i, others(0));
            *min = min.max(0.0);
        }
        TestAction::Expect { numbers, .. } => {
            // A number that never changes is part of the text.
            let one = |i: usize| match good[i] {
                (low, high) if low == high => (low, high),
                range => bounds(range, Scale::Linear, |_| resolution[i], others(i)),
            };
            *numbers = (0..good.len()).map(one).map(|(min, max)| Range::new(min, max)).collect();
        }
        TestAction::Operator { sees, .. } => {
            for (i, e) in sees.iter_mut().enumerate() {
                see(e, good[i]);
            }
        }
        TestAction::Power { .. } | TestAction::Flash { .. } | TestAction::Send { .. } => {}
    }
    action
}

/// What a person can tell apart, unless the source has a range of its own.
fn see(e: &mut Expectation, good: (f64, f64)) {
    let (low, high) = (good.0.min(good.1), good.0.max(good.1));
    match e {
        Expectation::Lit { range, .. } if !range.min.is_finite() => *range = Range::new(outward(low / 2.0, false), f64::INFINITY),
        Expectation::Amps { range, .. } if !range.min.is_finite() && !range.max.is_finite() => {
            let dark = 0.1e-3;
            let min = if low > dark { outward(low / EYE, false) } else { f64::NEG_INFINITY };
            *range = Range::new(min, outward(high.max(dark) * EYE, true));
        }
        _ => {}
    }
}

fn bounds(good: (f64, f64), scale: Scale, error: impl Fn(f64) -> f64, others: impl Iterator<Item = f64> + Clone) -> (f64, f64) {
    let to = |v: f64| if scale == Scale::Log { v.max(1e-12).ln() } else { v };
    let from = |v: f64| if scale == Scale::Log { v.exp() } else { v };
    let (low, high) = (to(good.0 - error(good.0)), to(good.1 + error(good.1)));
    let guard = GUARD * (high - low);
    let below = others.clone().map(to).filter(|v| *v < low).fold(f64::NEG_INFINITY, f64::max);
    let above = others.map(to).filter(|v| *v > high).fold(f64::INFINITY, f64::min);
    let (min, max) = (low - guard.min((low - below) / 2.0), high + guard.min((above - high) / 2.0));
    (outward(from(min), false), outward(from(max), true))
}

/// To a few digits, away from the good boards.
fn outward(v: f64, up: bool) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let digits = DIGITS - 1 - v.abs().log10().floor() as i32;
    let turn = |x: f64| if up { x.ceil() } else { x.floor() };
    // Dividing by a power of ten gives the closest number to the decimal one.
    if digits >= 0 { turn(v * 10f64.powi(digits)) / 10f64.powi(digits) } else { turn(v / 10f64.powi(-digits)) * 10f64.powi(-digits) }
}

/// Whether the jig lets this reading pass.
pub fn passes(action: &TestAction, r: &Reading) -> bool {
    let within = |v: f64, min: f64, max: f64| v >= min && v <= max;
    match (action, r) {
        (TestAction::MeasureOhms { min, max, .. }, Reading::Number(v)) => within(*v, *min, *max),
        (TestAction::MeasureFarads { min, max, .. }, Reading::Number(v)) => within(*v, *min, *max),
        (TestAction::MeasureVolts { min, max, .. }, Reading::Number(v)) => within(*v, *min, *max),
        (TestAction::MeasureSupplyAmps { min, max }, Reading::Number(v)) => within(*v, *min, *max),
        (TestAction::Expect { numbers, .. }, Reading::Text { numbers: read, .. }) => {
            numbers.is_empty() || (numbers.len() == read.len() && numbers.iter().zip(read).all(|(range, v)| range.contains(*v)))
        }
        (TestAction::Operator { .. }, Reading::Seen(seen)) => seen.iter().all(|(ok, _)| *ok),
        (_, Reading::Done) => true,
        // Nobody knows; that is no reason to throw a board away.
        (_, Reading::Lost(_)) => true,
        _ => false,
    }
}

/// `4.97 V`, as an instrument would show it.
pub fn amount(action: &TestAction, v: f64) -> String {
    let unit = match action {
        TestAction::MeasureOhms { .. } if v >= OPEN_OHMS => return "open".into(),
        TestAction::MeasureOhms { .. } => Unit::Ohm,
        TestAction::MeasureFarads { .. } => Unit::Farad,
        TestAction::MeasureVolts { .. } => Unit::Volt,
        TestAction::MeasureSupplyAmps { .. } => Unit::Ampere,
        _ => Unit::One,
    };
    format_si(three(v), unit)
}

fn three(v: f64) -> f64 {
    if v == 0.0 || !v.is_finite() { v } else { format!("{v:.2e}").parse().unwrap_or(v) }
}

impl Reading {
    /// In words, for a list of faults.
    pub fn show(&self, action: &TestAction) -> String {
        match self {
            Reading::Number(v) => amount(action, *v),
            Reading::Done => "well".into(),
            Reading::Refused(why) | Reading::Wrong(why) => why.clone(),
            Reading::Text { line, .. } => format!("`{line}`"),
            Reading::Seen(seen) => {
                let bad: Vec<&str> = seen.iter().filter(|s| !s.0).map(|s| s.1.as_str()).collect();
                if bad.is_empty() { "as it should".into() } else { format!("not as it should: {}", bad.join(", ")) }
            }
            Reading::Overload(amps) => format!("takes {} from the supply", format_si(three(*amps), Unit::Ampere)),
            Reading::Lost(why) => format!("the simulator gives up: {why}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_lie_between_good_and_bad() {
        let exact = |_: f64| 0.0;
        // Nothing near: a quarter of the spread.
        assert_eq!(bounds((9.0, 11.0), Scale::Linear, exact, [0.0, 50.0].into_iter()), (8.5, 11.5));
        // A bad board close by: half way.
        assert_eq!(bounds((9.0, 11.0), Scale::Linear, exact, [8.8, 11.1].into_iter()), (8.9, 11.1));
        // One among the good ones changes nothing.
        assert_eq!(bounds((9.0, 11.0), Scale::Linear, exact, [10.0].into_iter()), (8.5, 11.5));
        assert_eq!(bounds((100.0, 10000.0), Scale::Log, exact, [1.0].into_iter()), (31.6, 31700.0));
        assert_eq!((outward(1.2345, true), outward(-1.2345, true), outward(123456.0, false)), (1.24, -1.23, 123000.0));
    }
}
