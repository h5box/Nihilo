//! Which piece of a design a record is from. No two are alike: their resistors, capacitors and
//! supplies lie somewhere within what they are allowed. But each is the same all the time, so one
//! set of deviations has to do for the whole record.

use super::compare::{Course, Rules};
use super::play::{Script, Stage};
use crate::Watch;
use crate::redteam::attack::Move;
use crate::redteam::device::Surface;
use nihilo_ir::*;

/// A record leaves out small changes, so a number is moved by at least this share to see what it
/// does. Close to the nominal value, circuits are linear enough.
const AT_LEAST: f64 = 0.1;
/// Rounds of the search for the least squares.
const ROUNDS: usize = 200;
/// So many deviations are named, and none that does less than this share of what the first does.
const NAMED: usize = 3;
const COUNTS: f64 = 0.1;

/// Something that differs between two pieces.
struct Deviation {
    nominal: f64,
    /// What it was moved to, and by which shares of that it may differ.
    tried: f64,
    shares: Range,
    knob: Knob,
    /// The course of a device with that.
    course: Option<Course>,
    /// What that did to each look at the record, in units of what the record can tell apart.
    effect: Vec<f64>,
}

enum Knob {
    Param { part: PartId, element: String, param: String },
    Set { part: PartId, stimulus: String },
    Feed(usize),
}

pub struct Pieces<'a> {
    surface: &'a Surface,
    all: Vec<Deviation>,
}

/// How a piece differs: for each deviation the share of what was tried.
pub type Shares = Vec<f64>;

impl<'a> Pieces<'a> {
    pub fn new(d: &Design, surface: &'a Surface, script: &Script) -> Pieces<'a> {
        let mut all = Vec::new();
        let mut add = |nominal: f64, range: Range, least: f64, knob: Knob| {
            let (up, down) = (range.max - nominal, nominal - range.min);
            let most = up.max(down);
            if most <= 0.0 || !range.contains(nominal) {
                return;
            }
            let tried = if up >= down { nominal + most.max(least) } else { nominal - most.max(least) };
            let share = |v: f64| (v - nominal) / (tried - nominal);
            let (a, b) = (share(range.min), share(range.max));
            all.push(Deviation { nominal, tried, shares: Range::new(a.min(b), a.max(b)), knob, course: None, effect: Vec::new() });
        };
        for x in &surface.spreads {
            let element = d.parts[x.part].elements.iter().find(|e| e.name == x.element);
            let Some(&nominal) = element.and_then(|e| e.params.get(&x.param)) else { continue };
            let knob = Knob::Param { part: x.part, element: x.element.clone(), param: x.param.clone() };
            add(nominal, x.value, AT_LEAST * nominal.abs(), knob);
        }
        for (i, f) in surface.feeds.iter().enumerate() {
            if f.element.is_some() && f.knob.as_ref().is_none_or(|k| !script.plays(f.part, k)) {
                add(f.volts, f.range(), 0.0, Knob::Feed(i));
            }
        }
        for k in surface.knobs.iter().filter(|k| !script.plays(k.part, &k.stimulus)) {
            if !matches!(d.def(k.part).class, PartClass::Sensor | PartClass::Switch | PartClass::Harness) && k.stimulus != "temperature" {
                add(k.default, k.range, 0.0, Knob::Set { part: k.part, stimulus: k.stimulus.clone() });
            }
        }
        Pieces { surface, all }
    }

    /// Finds out what each deviation does to the simulated device. Those that do nothing go.
    pub fn learn(&mut self, stage: &Stage, script: &Script, rules: &Rules, nominal: &Course, w: &mut Watch) -> Result<(), Diags> {
        let jobs: Vec<Move> = self.all.iter().filter_map(|x| self.turn(x, x.tried)).collect();
        let found = w.each(&jobs, |m| stage.play(script, std::slice::from_ref(m), script.end).map(|f| f.course()), |_, _| None)?;
        for (x, course) in self.all.iter_mut().zip(found) {
            // One that does not run is no small step from the design.
            x.course = course.ok();
        }
        self.look(rules, nominal, script.end);
        self.all.retain(|x| x.effect.iter().any(|e| *e != 0.0));
        Ok(())
    }

    /// From now on a fit is about the looks until `end`.
    pub fn look(&mut self, rules: &Rules, nominal: &Course, end: f64) {
        let base = rules.values(nominal, end);
        for x in &mut self.all {
            let values = x.course.as_ref().map_or_else(|| base.clone(), |c| rules.values(c, end));
            x.effect = values.iter().zip(&base).map(|(a, b)| a - b).collect();
        }
    }

    /// `new` lists no battery, so there is always something to turn.
    fn turn(&self, x: &Deviation, value: f64) -> Option<Move> {
        Some(match &x.knob {
            Knob::Param { part, element, param } => Move::Param { part: *part, element: element.clone(), param: param.clone(), value },
            Knob::Set { part, stimulus } => Move::Set { part: *part, stimulus: stimulus.clone(), value, over: 0.0 },
            Knob::Feed(i) => return self.surface.feeds[*i].volts(value, 0.0),
        })
    }

    pub fn moves(&self, shares: &[f64]) -> Vec<Move> {
        self.all.iter().zip(shares).filter_map(|(x, s)| self.turn(x, x.nominal + s * (x.tried - x.nominal))).collect()
    }

    /// The deviations of such a piece that do most, in words.
    pub fn told(&self, d: &Design, shares: &[f64]) -> Vec<String> {
        let does = |x: &Deviation, s: f64| s.abs() * x.effect.iter().map(|e| e * e).sum::<f64>().sqrt();
        let mut all: Vec<(f64, &Deviation, f64)> = self.all.iter().zip(shares).map(|(x, s)| (does(x, *s), x, *s)).collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let least = all.first().map_or(0.0, |x| COUNTS * x.0);
        let named = all.iter().filter(|x| x.0 > 0.0 && x.0 >= least).take(NAMED);
        let one = |(_, x, s): &(f64, &Deviation, f64)| {
            let (name, unit) = match &x.knob {
                Knob::Param { part, element, param } => {
                    let kind = d.parts[*part].elements.iter().find(|e| e.name == *element).map(|e| e.kind);
                    (format!("{param} of `{}`", d.parts[*part].path), kind.map_or(Unit::One, |k| k.param_unit(param)))
                }
                Knob::Set { part, stimulus } => {
                    let unit = d.def(*part).stimuli.iter().find(|s| s.name == *stimulus).map_or(Unit::One, |s| s.default.unit);
                    (format!("{stimulus} of `{}`", d.parts[*part].path), unit)
                }
                Knob::Feed(i) => (format!("voltage of the supply `{}`", self.surface.feeds[*i].name), Unit::Volt),
            };
            let show = |v: f64| format_si(v, unit);
            format!("{name}: {} instead of {}", show(x.nominal + s * (x.tried - x.nominal)), show(x.nominal))
        };
        named.map(one).collect()
    }

    /// The deviations that take most away from what is left between two courses, and the mean
    /// square of what stays: least squares within bounds, one number after the other.
    pub fn fit(&self, left: &[f64]) -> (Shares, f64) {
        let mut rest: Vec<f64> = left.to_vec();
        let mut shares = vec![0.0; self.all.len()];
        let norms: Vec<f64> = self.all.iter().map(|x| x.effect.iter().map(|e| e * e).sum()).collect();
        for _ in 0..ROUNDS {
            let mut moved: f64 = 0.0;
            for (i, x) in self.all.iter().enumerate().filter(|(i, _)| norms[*i] > 0.0) {
                let pull: f64 = rest.iter().zip(&x.effect).map(|(r, e)| r * e).sum();
                let next = (shares[i] + pull / norms[i]).clamp(x.shares.min, x.shares.max);
                let step = next - shares[i];
                if step != 0.0 {
                    rest.iter_mut().zip(&x.effect).for_each(|(r, e)| *r -= step * e);
                    shares[i] = next;
                    moved = moved.max(step.abs());
                }
            }
            if moved < 1e-6 {
                break;
            }
        }
        let mean = rest.iter().map(|r| r * r).sum::<f64>() / rest.len().max(1) as f64;
        (shares, mean)
    }
}
