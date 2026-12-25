//! Boards with one mistake each: what they read at each step.

use super::around::Near;
use super::bench::{Bench, Reading, Room, Stand};
use super::draft::Candidate;
use super::faults::{absent, damaged, wiring};
use super::limits::{self, passes};
use super::plain;
use super::spread::Spread;
use super::story::Line;
use crate::Watch;
use crate::kept::Keep;
use nihilo_ir::*;
use nihilo_lang::Project;
use nihilo_native::Firmware;
use std::collections::BTreeMap;

/// One circuit that some faults make of the good one.
pub struct Case {
    pub design: Design,
    /// Numbers of the faults.
    pub faults: Vec<usize>,
}

/// Each damaged circuit once, however many faults lead to it.
pub fn cases(d: &Design, faults: &[Fault]) -> Vec<Case> {
    let mut known: BTreeMap<Vec<Vec<PinRef>>, usize> = BTreeMap::new();
    let mut cases: Vec<Case> = Vec::new();
    for (i, fault) in faults.iter().enumerate() {
        let design = damaged(d, *fault);
        let at = *known.entry(wiring(&design)).or_insert(cases.len());
        if at == cases.len() {
            cases.push(Case { design, faults: Vec::new() });
        }
        cases[at].faults.push(i);
    }
    cases
}

/// Everything it takes to try the candidates on faulty boards, and what came of it.
pub struct Shop<'a> {
    pub p: &'a Project,
    pub f: &'a [Firmware],
    pub serial: Option<SerialPort>,
    pub all: &'a [Candidate],
    pub faults: &'a [Fault],
    /// Of a good board, see [`Bench::pace`].
    pub pace: f64,
    pub cases: Vec<Case>,
    pub keep: &'a Keep<'a>,
    /// For each case what it read at the first steps.
    pub readings: Vec<Vec<Reading>>,
}

impl Shop<'_> {
    /// The first `count` steps on the circuits that `wanted` names. A board that
    /// fails a step which any plan has needs no others.
    pub fn test(&mut self, count: usize, ranges: &[Vec<Spread>], wanted: &[bool], w: &mut Watch) -> Result<(), Diags> {
        // The widest limits the plan may get. What fails even these is found.
        let widest: Vec<TestAction> =
            self.all.iter().zip(ranges).map(|(c, r)| limits::limited(&c.step.action, r, &resolution(c), &[])).collect();
        let one = |case: &usize| {
            let stand = Stand::new(self.p, &self.cases[*case].design, self.serial, self.f).map_err(super::first)?;
            let mut b = Bench::new(&stand, &stand.design, Room::USUAL)?;
            b.mistrust(self.pace)?;
            let mut readings = Vec::new();
            for (c, widest) in self.all[..count].iter().zip(&widest) {
                let r = b.step(&c.step.action);
                let over = c.needed && !passes(widest, &r);
                readings.push(r);
                if over {
                    break;
                }
            }
            Ok::<_, Diag>(readings)
        };
        // Without a step there is nothing to build a board for.
        let jobs: Vec<usize> = (0..self.cases.len()).filter(|c| wanted[*c] && count > 0).collect();
        // With one step more, or a limit that lies elsewhere, a board may be tried for longer.
        let steps: Vec<_> = self.all[..count].iter().zip(&widest).map(|(c, widest)| (&c.step.action, c.needed, widest)).collect();
        let steps = plain(&(steps, self.pace));
        let done = w.each_kept(
            &jobs,
            self.keep,
            |case| format!("faulty {case} {steps}"),
            one,
            10,
            |n, of| format!("test plan: {n} of {of} faulty boards"),
        )?;
        for (case, r) in jobs.into_iter().zip(done) {
            self.readings[case] = r.unwrap_or_else(|e| vec![Reading::Lost(e.message)]);
        }
        Ok(())
    }

    /// Limits of the numbers of a step that follow what is around the board, for a place
    /// where that is as usual.
    pub fn near(&self, s: usize, near: &[Option<Near>]) -> Vec<Option<Range>> {
        let others: Vec<Vec<f64>> = self.readings.iter().filter_map(|b| b.get(s)).filter_map(limits::numbers).collect();
        let good: Vec<Spread> = near.iter().map(|n| n.as_ref().map_or_else(Spread::default, |n| n.spread.clone())).collect();
        let action = limits::limited(&self.all[s].step.action, &good, &resolution(&self.all[s]), &others);
        let TestAction::Expect { numbers, .. } = action else { return Vec::new() };
        numbers.into_iter().zip(near).map(|(range, n)| n.as_ref().map(|_| range)).collect()
    }

    /// The first `count` steps with limits between good and faulty boards, and for
    /// each of them which faults fail it.
    pub fn verdicts(&self, count: usize, ranges: &[Vec<Spread>]) -> (Vec<TestAction>, Vec<Vec<bool>>) {
        let limited = |s: usize| {
            let others: Vec<Vec<f64>> = self.readings.iter().filter_map(|b| b.get(s)).filter_map(limits::numbers).collect();
            limits::limited(&self.all[s].step.action, &ranges[s], &resolution(&self.all[s]), &others)
        };
        let steps: Vec<TestAction> = (0..count).map(limited).collect();
        let finds = |s: usize| {
            let mut found: Vec<bool> = self.faults.iter().map(|f| absent(&steps[s], *f)).collect();
            for (case, readings) in self.cases.iter().zip(&self.readings) {
                if readings.get(s).is_some_and(|r| !passes(&steps[s], r)) {
                    case.faults.iter().for_each(|f| found[*f] = true);
                }
            }
            found
        };
        let finds = (0..count).map(finds).collect();
        (steps, finds)
    }
}

/// Worth of the last digit of every number in the line that a step waits for.
pub fn resolution(c: &Candidate) -> Vec<f64> {
    c.line.as_ref().map_or_else(Vec::new, Line::resolution)
}
