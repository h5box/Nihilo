//! From what good boards read to what the jig lets pass.

use super::bench::Reading;
use super::draft::value;
use super::spread::{Spread, worst};
use super::station;
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;

/// Between the worst good board and the limit lies a quarter of the spread of
/// good boards, for what the models of the parts leave out.
const GUARD: f64 = 0.25;
/// A few boards hardly meet the one on which all effects add up. How far they lie
/// apart counts this many times.
const UNSEEN: f64 = 2.0;
/// Consumption of a chip from piece to piece. Its model has a single value.
const CHIPS: f64 = 0.3;
/// A person notices when a light or a tone is this many times stronger or weaker.
const EYE: f64 = 3.0;
/// Nobody can say whether a light that should be dark takes less than this, A.
const DIM: f64 = 0.1e-3;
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
/// [`at_high_edge`](super::spread::at_high_edge), or with 0 `factors` on a few of them.
pub fn spread(action: &TestAction, readings: &[f64], factors: usize, few: bool) -> Spread {
    let mut seen = Spread { low: f64::INFINITY, high: f64::NEG_INFINITY, top: Vec::new() };
    readings.iter().for_each(|v| seen.include(*v));
    if seen.low == seen.high {
        return seen;
    }
    match action {
        TestAction::MeasureOhms { .. } | TestAction::MeasurePlugs { .. } | TestAction::MeasureFarads { .. } => {
            // A meter that shows "open" on some boards shows no number to reckon with.
            if seen.high >= OPEN_OHMS {
                return seen;
            }
            let logs: Vec<f64> = readings.iter().map(|v| v.max(1e-12).ln_()).collect();
            let logs = worst(&logs, factors);
            Spread { low: logs.low.exp_(), high: logs.high.exp_(), top: logs.top }
        }
        // How many pixels are lit depends on the digits, not on the sum of all effects.
        // The limits of what people see are wide anyway.
        TestAction::Operator { .. } => seen,
        TestAction::Expect { .. } | TestAction::MeasureVolts { .. } | TestAction::MeasureSupplyAmps { .. }
            if factors == 0 && (few || matches!(action, TestAction::Expect { .. })) =>
        {
            let (middle, reach) = ((seen.low + seen.high) / 2.0, (seen.high - seen.low) / 2.0);
            Spread { low: middle - UNSEEN * reach, high: middle + UNSEEN * reach, top: Vec::new() }
        }
        _ => worst(readings, factors),
    }
}

/// The range over all moments, if a board with nominal values reads `nominal` at some of
/// them. A number in a text that is another one then tells of the operator: how often
/// somebody pressed a button, how long the board has been waiting. It may be any.
pub fn at_any_moment(action: &TestAction, good: Spread, nominal: &[f64], resolution: f64) -> Spread {
    let mut seen = Spread { low: f64::INFINITY, high: f64::NEG_INFINITY, top: Vec::new() };
    nominal.iter().for_each(|v| seen.include(*v));
    if nominal.is_empty() {
        return good;
    }
    match action {
        // The others read as much more and less than this one as they do now.
        TestAction::MeasureVolts { .. } | TestAction::MeasureSupplyAmps { .. } => {
            let reach = (good.high - good.low) / 2.0;
            Spread { low: good.low.min(seen.low - reach), high: good.high.max(seen.high + reach), ..good }
        }
        TestAction::Expect { .. } if seen.low >= good.low - resolution && seen.high <= good.high + resolution => good,
        TestAction::Expect { .. } => Spread { low: f64::NEG_INFINITY, high: f64::INFINITY, ..good },
        _ => Spread { low: good.low.min(seen.low), high: good.high.max(seen.high), ..good },
    }
}

/// A meter sees more of a board without power than its models tell.
pub fn asleep(d: &Design, action: &TestAction, good: Spread) -> Spread {
    let TestAction::MeasureOhms { from, .. } = action else { return good };
    let supply = |(r, pin): &(PinRef, &PinDef)| matches!(pin.kind, PinKind::PowerIn | PinKind::PowerOut) && d.def(r.part).on_board();
    let chips = d.pins_on(*from).filter(supply).count() as f64;
    let low = 1.0 / (1.0 / good.low.max(1e-3) + chips / station::ASLEEP);
    Spread { low, high: if good.high >= station::LEAKY { OPEN_OHMS } else { good.high }, ..good }
}

/// Whether a net of so many `volts` may read nearly anything: nothing at all as well as all
/// of it, or a range of twice its voltage.
pub fn says_nothing(volts: f64, (min, max): (f64, f64)) -> bool {
    const NOTHING: f64 = 0.2;
    volts > 0.0 && (max - min > 2.0 * volts || (min < NOTHING * volts && max >= volts))
}

/// The step with limits around what good boards read, `good`, one range for each
/// number, and between them and what boards with a fault read, `bad`.
pub fn limited(action: &TestAction, good: &[Spread], resolution: &[f64], bad: &[Vec<f64>]) -> TestAction {
    let good: Vec<(f64, f64)> = good.iter().map(|s| (s.low, s.high)).collect();
    let mut action = action.clone();
    let others = |i: usize| bad.iter().filter_map(move |b| b.get(i).copied());
    match &mut action {
        TestAction::MeasureOhms { min, max, .. } | TestAction::MeasurePlugs { min, max, .. } => {
            // Beyond that a meter shows the same for all of them.
            let shown = |v: f64| v.min(station::OPEN);
            (*min, *max) = bounds((shown(good[0].0), shown(good[0].1)), Scale::Log, station::ohms_error, others(0).map(shown));
            if good[0].1 >= station::OPEN {
                *max = OPEN_OHMS;
            }
            if good[0].0 <= station::ohms_error(0.0) {
                *min = 0.0;
            }
        }
        TestAction::MeasureFarads { min, max, .. } => {
            (*min, *max) = bounds(good[0], Scale::Log, station::farads_error, others(0));
            // The meter may show nothing at all on a good board.
            if good[0].0 <= station::farads_error(good[0].0) {
                *min = 0.0;
            }
        }
        TestAction::MeasureDrop { min, max, .. } => (*min, *max) = bounds(good[0], Scale::Linear, station::drop_error, others(0)),
        TestAction::MeasureVolts { min, max, .. } => (*min, *max) = bounds(good[0], Scale::Linear, station::volts_error, others(0)),
        TestAction::MeasureSupplyAmps { min, max } => {
            (*min, *max) = bounds(good[0], Scale::Linear, |i| station::amps_error(i) + CHIPS * i, others(0));
            *min = min.max(0.0);
        }
        TestAction::Expect { numbers, .. } => {
            // A number that never changes is part of the text, and another one may be any.
            let one = |i: usize| match good[i] {
                (low, high) if low == high || (low.is_infinite() && high.is_infinite()) => (low, high),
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
        // It is right as soon as the picture is there.
        Expectation::Lit { range, by, .. } if !range.min.is_finite() => {
            (*range, *by) = (Range::new(outward(low / 2.0, false), f64::INFINITY), Some(station::GAZE));
        }
        Expectation::Amps { range, .. } if !range.min.is_finite() && !range.max.is_finite() => {
            let min = if low > station::FAINT { outward(low / EYE, false) } else { f64::NEG_INFINITY };
            *range = Range::new(min, outward(high.max(DIM) * EYE, true));
        }
        _ => {}
    }
}

fn bounds(good: (f64, f64), scale: Scale, error: impl Fn(f64) -> f64, others: impl Iterator<Item = f64> + Clone) -> (f64, f64) {
    let to = |v: f64| if scale == Scale::Log { v.max(1e-12).ln_() } else { v };
    let from = |v: f64| if scale == Scale::Log { v.exp_() } else { v };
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
    let digits = DIGITS - 1 - v.abs().log10_().floor() as i32;
    let turn = |x: f64| if up { x.ceil() } else { x.floor() };
    // Dividing by a power of ten gives the closest number to the decimal one.
    if digits >= 0 { turn(v * 10f64.powi_(digits)) / 10f64.powi_(digits) } else { turn(v / 10f64.powi_(-digits)) * 10f64.powi_(-digits) }
}

/// The limits of the numbers that [`numbers`] reads at this step.
pub fn ranges(action: &TestAction) -> Vec<(f64, f64)> {
    match action {
        TestAction::MeasureOhms { min, max, .. }
        | TestAction::MeasurePlugs { min, max, .. }
        | TestAction::MeasureDrop { min, max, .. }
        | TestAction::MeasureFarads { min, max, .. }
        | TestAction::MeasureVolts { min, max, .. }
        | TestAction::MeasureSupplyAmps { min, max } => vec![(*min, *max)],
        TestAction::Expect { numbers, .. } => numbers.iter().map(|r| (r.min, r.max)).collect(),
        _ => Vec::new(),
    }
}

/// Whether the jig lets this reading pass.
pub fn passes(action: &TestAction, r: &Reading) -> bool {
    let within = |v: f64, min: f64, max: f64| v >= min && v <= max;
    match (action, r) {
        (TestAction::MeasureOhms { min, max, .. }, Reading::Number(v)) => within(*v, *min, *max),
        (TestAction::MeasurePlugs { min, max, .. }, Reading::Number(v)) => within(*v, *min, *max),
        (TestAction::MeasureDrop { min, max, .. }, Reading::Number(v)) => within(*v, *min, *max),
        (TestAction::MeasureFarads { min, max, .. }, Reading::Number(v)) => within(*v, *min, *max),
        (TestAction::MeasureVolts { min, max, .. }, Reading::Number(v)) => within(*v, *min, *max),
        (TestAction::MeasureSupplyAmps { min, max }, Reading::Number(v)) => within(*v, *min, *max),
        (TestAction::Expect { numbers, .. }, Reading::Text { numbers: read, .. }) => {
            numbers.is_empty() || (numbers.len() == read.len() && numbers.iter().zip(read).all(|(range, v)| range.contains(*v)))
        }
        (TestAction::Operator { sees, .. }, Reading::Seen(seen)) => {
            // Somebody may have looked at the board before there were limits.
            let as_wanted = |(e, (ok, text)): (&Expectation, &(bool, String))| *ok && e.range().is_none_or(|r| r.contains(value(text)));
            seen.len() == sees.len() && sees.iter().zip(seen).all(as_wanted)
        }
        (_, Reading::Done) => true,
        // Nobody knows; that is no reason to throw a board away.
        (_, Reading::Lost(_)) => true,
        _ => false,
    }
}

/// `4.97 V`, as an instrument would show it.
pub fn amount(action: &TestAction, v: f64) -> String {
    let unit = match action {
        TestAction::MeasureOhms { .. } | TestAction::MeasurePlugs { .. } if v >= OPEN_OHMS => return "open".into(),
        TestAction::MeasureOhms { .. } | TestAction::MeasurePlugs { .. } => Unit::Ohm,
        TestAction::MeasureDrop { .. } => Unit::Volt,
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

/// What the simulator measured, without digits that nobody needs.
fn tidy(measured: &str) -> String {
    match Quantity::parse(measured) {
        Ok(q) if q.value.abs() < 1e-7 => format_si(0.0, q.unit),
        Ok(q) => format_si(three(q.value), q.unit),
        Err(_) => measured.into(),
    }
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
                let bad: Vec<String> = seen.iter().filter(|s| !s.0).map(|s| tidy(&s.1)).collect();
                if bad.is_empty() { "as it should".into() } else { format!("not as it should: {}", bad.join(", ")) }
            }
            Reading::Overload(amps) => {
                format!("the supply runs into its limit: it would have to give {}", format_si(three(*amps), Unit::Ampere))
            }
            Reading::Lost(why) => format!("the simulator gives up: {why}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_that_lets_everything_pass() {
        let of_five = |min, max| says_nothing(5.0, (min, max));
        // What a rail that nothing drives reads, and what it reads at work and switched off.
        assert!(of_five(0.593, 7.75) && of_five(1.5, 12.0));
        assert!(!of_five(4.8, 5.2) && !of_five(-0.01, 0.02) && !of_five(-0.1, 1.8));
    }

    #[test]
    fn both_limits_count() {
        let (min, max) = (2.0, 3.0);
        let steps = [
            TestAction::MeasureOhms { from: 1, to: 0, min, max, after_seconds: 0.0, held: None },
            TestAction::MeasureFarads { net: 1, min, max },
            TestAction::MeasureVolts { net: 1, min, max },
            TestAction::MeasureSupplyAmps { min, max },
        ];
        for step in steps {
            let pass = [1.9, 2.0, 2.5, 3.0, 3.1].map(|v| passes(&step, &Reading::Number(v)));
            assert_eq!(pass, [false, true, true, true, false], "{step:?}");
            assert!(!passes(&step, &Reading::Overload(0.3)) && !passes(&step, &Reading::Refused(String::new())), "{step:?}");
        }
    }

    #[test]
    fn an_open_net_is_no_short() {
        let open = Spread { low: OPEN_OHMS, high: OPEN_OHMS, top: Vec::new() };
        let action = TestAction::MeasureOhms { from: 1, to: 0, min: 0.0, max: 0.0, after_seconds: 0.0, held: None };
        let TestAction::MeasureOhms { min, max, .. } = limited(&action, &[open], &[], &[vec![0.05]]) else { panic!() };
        assert!(min > 1e6 && min < station::OPEN && max == OPEN_OHMS, "{min} to {max}");
    }

    /// 36 pF of a chip's pins are 0.0000 uF for whoever reads the meter.
    #[test]
    fn a_good_board_may_show_no_capacitance() {
        let action = TestAction::MeasureFarads { net: 1, min: 0.0, max: 0.0 };
        let limits = |low, high| limited(&action, &[Spread { low, high, top: Vec::new() }], &[], &[vec![206e-9]]);
        let few = limits(30e-12, 40e-12);
        assert!(passes(&few, &Reading::Number(0.0)) && !passes(&few, &Reading::Number(206e-9)), "{few:?}");
        let many = limits(90e-9, 110e-9);
        assert!(!passes(&many, &Reading::Number(0.0)) && passes(&many, &Reading::Number(100e-9)), "{many:?}");
    }

    #[test]
    fn a_dark_light_fails_whoever_looked() {
        let any = Range::new(f64::NEG_INFINITY, f64::INFINITY);
        let sees = vec![Expectation::Amps { part: 3, range: any, from: 0.0, to: 2.0 }];
        let look = TestAction::Operator {
            prompt: String::new(),
            prompt_zh: String::new(),
            acts: Vec::new(),
            sees,
            fitted: Vec::new(),
            seconds: 2.5,
        };
        // Both were watched without any limits, so the simulator calls both well.
        let (good, dark) = (Reading::Seen(vec![(true, "1.2mA".into())]), Reading::Seen(vec![(true, "0A".into())]));
        assert!(passes(&look, &good) && passes(&look, &dark));
        let look = limited(&look, &[Spread { low: 1e-3, high: 1.5e-3, top: Vec::new() }], &[], &[]);
        assert!(passes(&look, &good) && !passes(&look, &dark));
    }

    #[test]
    fn few_boards_prove_less() {
        let said = TestAction::Expect { text: "V={}".into(), within_seconds: 1.0, numbers: Vec::new(), never: Vec::new() };
        let few = spread(&said, &[4.9, 5.1, 5.0], 0, false);
        assert!((few.low - 4.8).abs() < 1e-9 && (few.high - 5.2).abs() < 1e-9, "{few:?}");
        // A number that never changes stays part of the text.
        let same = spread(&said, &[2.0, 2.0], 0, false);
        assert_eq!((same.low, same.high), (2.0, 2.0));
    }

    #[test]
    fn what_depends_on_the_moment() {
        let good = || Spread { low: 3.2, high: 3.4, top: vec![true] };
        let volts = TestAction::MeasureVolts { net: 1, min: 0.0, max: 0.0 };
        // Nothing but noise, then a bus that carries something at some moments.
        let steady = at_any_moment(&volts, good(), &[3.3, 3.3], 0.0);
        assert!((steady.low - 3.2).abs() < 1e-9 && (steady.high - 3.4).abs() < 1e-9, "{steady:?}");
        let busy = at_any_moment(&volts, good(), &[3.3, 3.0], 0.0);
        assert!((busy.low - 2.9).abs() < 1e-9 && (busy.high - 3.4).abs() < 1e-9 && busy.top == [true], "{busy:?}");
        let said = TestAction::Expect { text: "V={}".into(), within_seconds: 1.0, numbers: Vec::new(), never: Vec::new() };
        assert_eq!(at_any_moment(&said, good(), &[3.41], 0.1), good());
        let count = at_any_moment(&said, good(), &[7.0], 1.0);
        assert_eq!((count.low, count.high), (f64::NEG_INFINITY, f64::INFINITY));
        // Such a number stays a gap in the text, whatever others read.
        let TestAction::Expect { numbers, .. } = limited(&said, &[count], &[1.0], &[vec![5.0], vec![9.0]]) else { panic!() };
        assert_eq!(numbers, [Range::new(f64::NEG_INFINITY, f64::INFINITY)]);
    }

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
