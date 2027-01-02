//! Knobs that turn without an end. `turned` says how far one stands from where it stood at first, but it has no mark: a device that
//! starts again counts from wherever it stands then, and a scenario that begins at "nothing turned" begins elsewhere for it.

use super::attack::TURNED;
use nihilo_ir::*;
use std::borrow::Cow;
use std::collections::BTreeMap;

/// Detents.
type Places = BTreeMap<PartId, f64>;

/// Somebody who turns one takes a twentieth of a second for a detent: those with 20 and more make a turn in a second.
const DETENT: f64 = 0.05;

/// Where those of a device stand, and from where its scenarios count.
#[derive(Clone, Debug, Default)]
pub struct Knobs {
    /// How far each can be turned at most.
    ends: BTreeMap<PartId, Range>,
    /// What a scenario calls 0.
    zero: Places,
    now: Places,
    /// Every place in which they stood together since the run began, each once.
    been: Vec<Places>,
}

/// How far one goes that turns without an end.
fn ends(d: &Design, part: PartId) -> Option<Range> {
    let def = d.def(part);
    let turned = def.stimuli.iter().filter(|_| def.class == PartClass::Switch).find(|s| s.name == TURNED && s.default.unit == Unit::One);
    turned.and_then(|s| s.range).filter(|r| r.min < 0.0)
}

impl Knobs {
    pub fn of(d: &Design) -> Knobs {
        let ends: BTreeMap<PartId, Range> = (0..d.parts.len()).filter_map(|p| Some((p, ends(d, p)?))).collect();
        let now: Places = ends.keys().map(|p| (*p, 0.0)).collect();
        Knobs { ends, zero: now.clone(), been: vec![now.clone()], now }
    }

    /// Where a scenario means when it says `value`.
    pub fn place(&self, part: PartId, stimulus: &str, value: f64) -> f64 {
        match (self.zero.get(&part), self.ends.get(&part)) {
            (Some(zero), Some(ends)) if stimulus == TURNED => (value + zero).clamp(ends.min, ends.max),
            _ => value,
        }
    }

    /// One was turned to that place.
    pub fn went(&mut self, part: PartId, stimulus: &str, place: f64) {
        if let Some(now) = self.now.get_mut(&part).filter(|_| stimulus == TURNED) {
            *now = place;
            if !self.been.contains(&self.now) {
                self.been.push(self.now.clone());
            }
        }
    }

    /// The scenario as it is played from here, which leaves the knobs where its last steps turn them.
    pub fn played_here<'s>(&mut self, sc: &'s Scenario) -> Cow<'s, Scenario> {
        let turns = |s: &Step| match &s.action {
            Action::Set { part, stimulus, .. } | Action::Pulse { part, stimulus, .. } => stimulus == TURNED && self.now.contains_key(part),
            _ => false,
        };
        if !sc.steps.iter().any(turns) {
            return Cow::Borrowed(sc);
        }
        let mut sc = sc.clone();
        for s in &mut sc.steps {
            if let Action::Set { part, stimulus, value, .. } | Action::Pulse { part, stimulus, value, .. } = &mut s.action {
                *value = self.place(*part, stimulus, *value);
            }
        }
        let mut order: Vec<&Step> = sc.steps.iter().collect();
        order.sort_by(|a, b| a.at.total_cmp(&b.at));
        for s in order {
            match &s.action {
                Action::Set { part, stimulus, value, .. } => self.went(*part, stimulus, *value),
                Action::Pulse { part, stimulus, value, .. } => {
                    let back = self.now.get(part).copied();
                    self.went(*part, stimulus, *value);
                    back.into_iter().for_each(|back| self.went(*part, stimulus, back));
                }
                _ => {}
            }
        }
        Cow::Owned(sc)
    }

    /// From now on scenarios begin with the knobs where they stand. For a device that starts in this moment.
    pub fn begin_here(&mut self) {
        self.zero = self.now.clone();
    }

    /// From now on scenarios begin there. Returns how long it takes to turn them, s.
    pub fn begin_at(&mut self, places: &Places) -> f64 {
        self.zero = places.clone();
        let far = self.now.iter().map(|(part, now)| (places[part] - now).abs()).fold(0.0, f64::max);
        DETENT * far
    }

    /// Places from which a scenario that turns this far may find again what it found at first, for a device that has started at a time
    /// that nobody knows or has missed some detents: those where the knobs have been, the latest first, and then all others that are
    /// no farther away than the scenarios turn them. The second is false if those others are left out, as with more than one knob.
    pub fn places(&self, most: usize) -> (Vec<Places>, bool) {
        let mut out: Vec<Places> = self.been.iter().rev().filter(|p| **p != self.zero).cloned().collect();
        let (Some((part, zero)), 1) = (self.zero.iter().next(), self.zero.len()) else { return (out, self.zero.is_empty()) };
        let all = self.been.iter().map(|p| p[part]);
        let far = (all.clone().fold(*zero, f64::max) - all.fold(*zero, f64::min)).ceil() as i64;
        let others = (1..=far).flat_map(|i| [i, -i]).map(|by| Places::from([(*part, zero + by as f64)]));
        let others: Vec<Places> = others.filter(|p| !out.contains(p)).collect();
        let whole = out.len() + others.len() <= most;
        if whole {
            out.extend(others);
        }
        (out, whole)
    }

    /// Whether anybody has turned one since the run began.
    pub fn turned(&self) -> Option<PartId> {
        self.zero.keys().copied().find(|part| self.been.iter().any(|p| p[part] != self.been[0][part]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn knobs(parts: &[PartId]) -> Knobs {
        let now: Places = parts.iter().map(|p| (*p, 0.0)).collect();
        let ends = parts.iter().map(|p| (*p, Range::new(-10.0, 10.0))).collect();
        Knobs { ends, zero: now.clone(), been: vec![now.clone()], now }
    }

    fn scenario(steps: &[(f64, PartId, f64)]) -> Scenario {
        let step = |(at, part, value): &(f64, PartId, f64)| Step {
            at: *at,
            action: Action::Set { part: *part, stimulus: TURNED.into(), value: *value, over: 0.0 },
            node: None,
        };
        Scenario { steps: steps.iter().map(step).collect(), ..super::super::sample::healthy(&[]).scenarios[0].clone() }
    }

    #[test]
    fn a_scenario_begins_where_the_knob_stands() {
        let mut k = knobs(&[3]);
        let sc = scenario(&[(0.4, 3, -3.0), (0.2, 3, 2.0)]);
        assert_eq!(*k.played_here(&sc), sc);
        assert_eq!(k.turned(), Some(3));
        let at = |places: &[Places]| places.iter().map(|p| p[&3]).collect::<Vec<_>>();
        // Two up and three down are five detents between the ends.
        let (places, whole) = k.places(100);
        assert_eq!((at(&places), whole), (vec![-3.0, 2.0, 1.0, -1.0, -2.0, 3.0, 4.0, -4.0, 5.0, -5.0], true));
        assert!(!k.places(9).1);
        k.begin_here();
        assert_eq!(k.played_here(&sc).steps, scenario(&[(0.4, 3, -6.0), (0.2, 3, -1.0)]).steps);
        // From -6 to 0.
        assert!((k.begin_at(&Places::from([(3, 0.0)])) - 6.0 * DETENT).abs() < 1e-12);
        assert_eq!((k.place(3, TURNED, 1.0), k.place(3, "pressed", 1.0), k.place(4, TURNED, 1.0)), (1.0, 1.0, 1.0));
        assert_eq!(k.place(3, TURNED, 11.0), 10.0);
    }

    #[test]
    fn of_two_knobs_only_the_places_where_they_were() {
        let mut k = knobs(&[1, 2]);
        assert!(k.turned().is_none() && k.places(100) == (vec![], false));
        k.played_here(&scenario(&[(0.1, 2, 4.0), (0.2, 1, 1.0)]));
        let both = |a, b| Places::from([(1, a), (2, b)]);
        assert_eq!(k.places(100), (vec![both(1.0, 4.0), both(0.0, 4.0)], false));
    }
}
