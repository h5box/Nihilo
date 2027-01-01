//! Temperatures below zero that firmware takes for a number without a sign: it shows 65531 for -5 °C, or cools in the frost.
//! No promise says what would be right there, but what a device does two degrees above zero tells what it should do two below.

use super::attack::{Move, Start};
use super::device::Knob;
use super::lists::Facts;
use super::proof::{FOLLOWS_AMBIENT, Proof};
use super::stand::Stand;
use super::unseen::lowest;
use crate::crew::Watch;
use nihilo_ir::*;
use serde_json::json;
use std::collections::BTreeMap;

/// Beside zero, °C, further than the errors of usual sensors reach, and the same distance once more.
const BESIDE: f64 = 2.0;
const STEP: f64 = 2.0 * BESIDE;
/// A number that goes with the temperature does so by the same amount for each degree, to this share: our own choice.
const STRAIGHT: f64 = 0.2;
/// So many steps beside the line a number is another one. The least that a lost sign does, in 8 bits of whole degrees, is 64.
const JUMPS: f64 = 10.0;
/// So little of a step a number moves when only its sign has got lost.
const STANDS: f64 = 0.1;
/// Volts by which a pin does something else, and the share of them by which it does the same.
const OTHER_VOLTS: f64 = 1.0;
const SAME: f64 = 0.1;

/// What a device does wrong below zero.
#[derive(Clone, Debug, PartialEq)]
enum Wrong {
    /// A terminal reads this line, and the numbers below and above zero.
    Tells { terminal: String, line: String, below: f64, above: f64 },
    /// A pin of a controller does what it does at the hottest: mean volts below zero, and above.
    Does { net: NetId, below: f64, above: f64 },
}

/// Turns each temperature that may go below zero, and that no scenario takes there.
pub fn look(stand: &Stand, facts: &Facts, asked: impl Fn(&Knob) -> bool, w: &mut Watch) -> Result<Vec<Diag>, Diags> {
    let d = &stand.bench.d;
    let ends = |k: &Knob| match k.stimulus == FOLLOWS_AMBIENT {
        true => Range::new(k.range.min.max(d.limits.ambient_c.min), k.range.max.min(d.limits.ambient_c.max)),
        false => k.range,
    };
    let cold = |k: &&Knob| {
        let r = ends(k);
        k.unit == Unit::Celsius && !k.differs && r.min <= -BESIDE && r.max >= BESIDE + 3.0 * STEP && lowest(d, k) >= 0.0
    };
    let knobs: Vec<&Knob> = facts.told().filter(|k| asked(k)).filter(cold).collect();
    if knobs.is_empty() {
        return Ok(Vec::new());
    }
    w.say("looking at what the device does below zero");
    let cases: Vec<(&Knob, f64)> =
        knobs.iter().flat_map(|k| [-BESIDE, BESIDE, BESIDE + STEP, ends(k).max].map(|celsius| (*k, celsius))).collect();
    let run = |(k, value): &(&Knob, f64)| {
        let usual = facts.shown_by(k).map_or_else(|| stand.proof.clone(), |sc| Proof::new(d, sc, &stand.feeds));
        let proof = usual.without(k.part).unwrap_or(usual);
        let set = [(0.0, Move::Set { part: k.part, stimulus: k.stimulus.clone(), value: *value, over: 0.0 })];
        stand.undisturbed(Start::Working(0.0), |run| {
            run.play(run.s.now(), &set, 0.0)?;
            // What it has measured before does not count.
            run.wait(proof.seconds())?;
            proof.run(d, run, &set)
        })
    };
    let seen =
        w.each_of_few("below zero", &cases, |(k, value)| format!("{} {value}", k.name), run)?.into_iter().collect::<Result<Vec<_>, _>>()?;
    let mut out = Vec::new();
    for (k, seen) in knobs.iter().zip(seen.chunks(4)) {
        let nodes = seen.iter().map(|r| r.nodes.len()).min().unwrap_or(0);
        let wrong = (0..nodes).find_map(|i| {
            let [below, above, warmer, hottest] = [0, 1, 2, 3].map(|j: usize| &seen[j].nodes[i]);
            tells(below, above, warmer, hottest, ends(k).max).or_else(|| does(d, below, above, warmer, hottest))
        });
        out.extend(wrong.map(|x| told(d, k, &x, ends(k).max)));
    }
    Ok(out)
}

fn tells(below: &NodeReport, above: &NodeReport, warmer: &NodeReport, hottest: &NodeReport, most: f64) -> Option<Wrong> {
    let all = [below, above, warmer, hottest].map(numbers);
    let [below, above, warmer, hottest] = &all;
    for (key, (line, numbers)) in below {
        let (Some((_, a)), Some((_, b)), Some((_, c))) = (above.get(key), warmer.get(key), hottest.get(key)) else { continue };
        for (i, v) in numbers.iter().enumerate() {
            let step = b[i] - a[i];
            let straight = ((c[i] - a[i]) / (most - BESIDE) * STEP - step).abs() <= STRAIGHT * step.abs();
            if step == 0.0 || !straight {
                continue;
            }
            let jumps = (v - (a[i] - step)).abs() > JUMPS * step.abs();
            if jumps || (v - a[i]).abs() < STANDS * step.abs() {
                return Some(Wrong::Tells { terminal: key.0.clone(), line: line.clone(), below: *v, above: a[i] });
            }
        }
    }
    None
}

fn does(d: &Design, below: &NodeReport, above: &NodeReport, warmer: &NodeReport, hottest: &NodeReport) -> Option<Wrong> {
    let steered = |net: NetId| d.nets[net].kind == NetKind::Signal && d.pins_on(net).any(|(r, _)| d.def(r.part).class == PartClass::Mcu);
    (0..d.nets.len()).filter(|net| steered(*net)).find_map(|net| {
        let [b, a, w, h] = [below, above, warmer, hottest].map(|n| n.nets[net].avg_volts);
        let other = (b - a).abs();
        let same = |x: f64, y: f64| (x - y).abs() <= SAME * other;
        (other >= OTHER_VOLTS && same(b, h) && same(a, w)).then_some(Wrong::Does { net, below: b, above: a })
    })
}

/// The last line of each kind that a terminal got, and the numbers in it. Lines are of one kind if only numbers differ.
fn numbers(n: &NodeReport) -> BTreeMap<(String, String), (String, Vec<f64>)> {
    let mut out = BTreeMap::new();
    for (terminal, text) in &n.consoles {
        // The last line may not be complete.
        let complete = text.rfind('\n').map_or("", |end| &text[..end]);
        for line in complete.lines() {
            let (kind, numbers) = split(line);
            if !numbers.is_empty() {
                out.insert((terminal.clone(), kind), (line.trim().to_string(), numbers));
            }
        }
    }
    out
}

/// `T=-2.5 C` is `T=# C` and -2.5.
pub(super) fn split(line: &str) -> (String, Vec<f64>) {
    let (mut kind, mut numbers) = (String::new(), Vec::new());
    let mut rest = line;
    while let Some(first) = rest.chars().next() {
        let unsigned = rest.strip_prefix('-').filter(|_| !kind.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '#'));
        let digits = unsigned.unwrap_or(rest);
        let whole = digits.bytes().take_while(u8::is_ascii_digit).count();
        if whole == 0 {
            kind.push(first);
            rest = &rest[first.len_utf8()..];
            continue;
        }
        let part = digits[whole..].strip_prefix('.').map_or(0, |x| x.bytes().take_while(u8::is_ascii_digit).count());
        let length = rest.len() - digits.len() + whole + if part > 0 { part + 1 } else { 0 };
        numbers.extend(rest[..length].parse::<f64>());
        kind.push('#');
        rest = &rest[length..];
    }
    (kind, numbers)
}

fn told(d: &Design, k: &Knob, x: &Wrong, most: f64) -> Diag {
    let at = |celsius: f64| format_si(celsius, Unit::Celsius);
    let (what, subject, below, above) = match x {
        Wrong::Tells { terminal, line, below, above } => {
            (format!("`{terminal}` reads `{line}`, and {above} at {}", at(BESIDE)), terminal, below, above)
        }
        Wrong::Does { net, below, above } => {
            let name = &d.nets[*net].name;
            let volts = |v: f64| format_si(v, Unit::Volt);
            let text = format!("{name} has {} as at {}, and {} at {}", volts(*below), at(most), volts(*above), at(BESIDE));
            (text, name, below, above)
        }
    };
    let text = format!("below zero the device seems to take {} for another temperature: at {} {what}", k.name, at(-BESIDE));
    let help = "the firmware may read the number of the sensor without its sign: keep it in an `int16_t` or `int32_t`, shift it only as \
                such, and print the sign also when the whole part is 0. If the device is meant to do that, write a scenario that takes the \
                sensor below zero and promises it";
    let data = json!({ "stimulus": k.name, "subject": subject, "below": below, "above": above });
    Diag::warning("R029", text).about(k.name.as_str()).help(help).data(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_a_line() {
        assert_eq!(split("T=-2.5 C, 40 %"), ("T=# C, # %".into(), vec![-2.5, 40.0]));
        assert_eq!(split("T=65531"), ("T=#".into(), vec![65531.0]));
        // Neither a date nor the end of a sentence has a sign or a fraction.
        assert_eq!(split("12-25: 7."), ("#-#: #.".into(), vec![12.0, 25.0, 7.0]));
        assert_eq!(split("-"), ("-".into(), vec![]));
        assert_eq!(split("20 °C"), ("# °C".into(), vec![20.0]));
    }
}
