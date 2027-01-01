//! What people do with a device, and what happens to it anyway, as far as its scenarios tell.

use super::attack::{CONNECTED, Move};
use super::device::{serials, untouched};
use nihilo_ir::*;
use std::collections::BTreeMap;

/// One press of a button, one text, or one turn of a knob and back.
#[derive(Clone, Debug, PartialEq)]
pub struct Act {
    pub what: What,
    pub moves: Vec<(f64, Move)>,
    pub seconds: f64,
    /// Somebody wants something of the device, it does not just happen to it.
    pub by_hand: bool,
}

/// What an act and an attack may have in common.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// This terminal sends a text, here without the end of its line.
    Sends(PartId, Vec<u8>),
    Turns(PartId, String),
}

/// Time for the device to do something about it.
const REST: f64 = 0.1;

/// Every act of every scenario once. The presses of buttons come first, since that is how
/// most devices leave a mode.
pub fn acts(d: &Design) -> Vec<Act> {
    let mut out: Vec<Act> = Vec::new();
    for act in d.scenarios.iter().flat_map(|sc| acts_of(d, sc)) {
        if !out.contains(&act) {
            out.push(act);
        }
    }
    out.sort_by_key(|a| !(a.by_hand && matches!(a.what, What::Turns(..))));
    out
}

/// Those of one scenario, in the order of time.
pub fn acts_of(d: &Design, sc: &Scenario) -> Vec<Act> {
    let serials = serials(d);
    let mut out: Vec<Act> = Vec::new();
    for s in &sc.steps {
        let act = match &s.action {
            // Nobody fills a memory while the device runs.
            Action::Send { part, .. } if !d.def(*part).is_virtual() => continue,
            Action::Send { part, bytes } => Act {
                what: What::Sends(*part, bytes.trim_ascii_end().to_vec()),
                moves: vec![(0.0, Move::Send(*part, bytes.clone()))],
                seconds: REST + serials.iter().find(|s| s.part == *part).map_or(0.0, |s| s.takes(bytes.len())),
                by_hand: true,
            },
            Action::Pulse { part, stimulus, value, hold } => turn(d, *part, stimulus, (*value, 0.0), *hold),
            Action::Set { part, stimulus, value, over } if *value != untouched(d, *part, stimulus) => {
                turn(d, *part, stimulus, (*value, *over), until_next(sc, s, *part, stimulus) - s.at)
            }
            Action::Set { .. } | Action::Hang { .. } | Action::Ambient { .. } => continue,
        };
        out.push(act);
    }
    out
}

fn turn(d: &Design, part: PartId, stimulus: &str, (value, over): (f64, f64), hold: f64) -> Act {
    let set = |value, over| Move::Set { part, stimulus: stimulus.to_string(), value, over };
    Act {
        what: What::Turns(part, stimulus.to_string()),
        moves: vec![(0.0, set(value, over)), (hold, set(untouched(d, part, stimulus), 0.0))],
        seconds: hold + REST,
        by_hand: is_by_hand(d, part, stimulus),
    }
}

fn is_by_hand(d: &Design, part: PartId, stimulus: &str) -> bool {
    match d.def(part).class {
        PartClass::Switch => true,
        // A button at the end of a cable, but not the cable.
        PartClass::Harness => {
            stimulus != CONNECTED && d.def(part).stimuli.iter().any(|s| s.name == stimulus && s.default.unit == Unit::One)
        }
        _ => false,
    }
}

/// The scenario, and what somebody does in it once more behind it, at the same pace: what a
/// button has switched on it may switch off again. None if nobody does anything. The promises
/// end where they did.
pub fn there_and_back(d: &Design, sc: &Scenario) -> Option<Scenario> {
    // Between two looks at a display.
    const LOOK: f64 = 0.02;
    let by_hand = |s: &&Step| match &s.action {
        Action::Send { part, .. } => d.def(*part).is_virtual(),
        Action::Set { part, stimulus, .. } | Action::Pulse { part, stimulus, .. } => is_by_hand(d, *part, stimulus),
        Action::Hang { .. } | Action::Ambient { .. } => false,
    };
    let hands: Vec<&Step> = sc.steps.iter().filter(by_hand).collect();
    let first = hands.iter().map(|s| s.at).reduce(f64::min)?;
    let end = sc.duration;
    let mut out = sc.clone();
    out.duration = end + REST + (end - first);
    out.steps.extend(hands.into_iter().map(|s| Step { at: s.at - first + end + REST, ..s.clone() }));
    for e in &mut out.expects {
        let from = (end - LOOK).max(0.0);
        e.check = match e.check.clone() {
            Expectation::Lit { part, range, by: None, .. } => Expectation::LitThroughout { part, range, from, to: end },
            Expectation::Shows { part, picture, differ, by: None, .. } => {
                Expectation::ShowsThroughout { part, picture, differ, from, to: end }
            }
            Expectation::Color { part, range, by: None, .. } => Expectation::ColorThroughout { part, range, from, to: end },
            other => other,
        };
    }
    Some(out)
}

/// How far scenarios turn each knob of a part: to the lowest and to the highest value.
pub fn reach(acts: &[Act], part: PartId) -> Vec<Move> {
    let mut ends: BTreeMap<&str, [f64; 2]> = BTreeMap::new();
    for (_, m) in acts.iter().filter_map(|a| a.moves.first()) {
        if let Move::Set { part: p, stimulus, value, .. } = m
            && *p == part
        {
            let [low, high] = ends.entry(stimulus).or_insert([*value; 2]);
            (*low, *high) = (low.min(*value), high.max(*value));
        }
    }
    let set = |stimulus: &str, value| Move::Set { part, stimulus: stimulus.to_string(), value, over: 0.0 };
    let both = |(stimulus, [low, high]): (&str, [f64; 2])| {
        let high = (high != low).then(|| set(stimulus, high));
        std::iter::once(set(stimulus, low)).chain(high)
    };
    ends.into_iter().flat_map(both).collect()
}

/// When the scenario turns this knob again, or its end.
fn until_next(sc: &Scenario, this: &Step, part: PartId, stimulus: &str) -> f64 {
    let turns_it = |s: &&Step| matches!(&s.action, Action::Set { part: p, stimulus: n, .. } if *p == part && n == stimulus);
    sc.steps.iter().filter(|s| s.at > this.at).filter(turns_it).map(|s| s.at).fold(sc.duration, f64::min)
}

#[cfg(test)]
mod tests {
    use super::super::sample::healthy;
    use super::*;

    #[test]
    fn each_act_once() {
        let d = healthy(&[(
            "    at 465ms press sw for 75ms\n",
            "    at 100ms set env.temperature 50C over 50ms\n    at 300ms set env.temperature 20C\n    at 350ms set env.temperature 25C
    at 450ms send term \"ping\\n\"\n    at 465ms press sw for 75ms\n    at 600ms press sw for 75ms\n    at 650ms set sw.pressed 1\n",
        )]);
        let (sw, env, term) = (d.part_by_path("sw").unwrap(), d.part_by_path("env").unwrap(), d.part_by_path("term").unwrap());
        let set = |part, stimulus: &str, value, over| Move::Set { part, stimulus: stimulus.into(), value, over };
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let all = acts(&d);
        let what: Vec<(&What, bool)> = all.iter().map(|a| (&a.what, a.by_hand)).collect();
        let (press, warm) = (What::Turns(sw, "pressed".into()), What::Turns(env, "temperature".into()));
        let ping = What::Sends(term, b"ping".to_vec());
        assert_eq!(what, [(&press, true), (&press, true), (&warm, false), (&warm, false), (&ping, true)]);
        // Two presses are the same; one that nobody ends lasts as long as the scenario.
        assert_eq!(all[0].moves, [(0.0, set(sw, "pressed", 1.0, 0.0)), (0.075, set(sw, "pressed", 0.0, 0.0))]);
        assert!(near(all[1].moves[1].0, 0.05) && near(all[1].seconds, 0.05 + REST));
        // Back to where it was is no act of its own.
        assert_eq!(all[2].moves[0], (0.0, set(env, "temperature", 50.0, 0.05)));
        assert!(near(all[2].moves[1].0, 0.2) && all[2].moves[1].1 == set(env, "temperature", 25.0, 0.0));
        assert!(near(all[3].moves[1].0, 0.05) && all[3].moves[0].1 == set(env, "temperature", 20.0, 0.0));
        assert_eq!(all[4].moves, [(0.0, Move::Send(term, b"ping\n".to_vec()))]);
        let warm = |value| set(env, "temperature", value, 0.0);
        assert_eq!((reach(&all, env), reach(&all, term)), (vec![warm(20.0), warm(50.0)], vec![]));
        assert_eq!(reach(&all, sw), [set(sw, "pressed", 1.0, 0.0)]);
    }
}
