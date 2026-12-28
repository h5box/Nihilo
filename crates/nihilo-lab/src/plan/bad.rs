//! Boards with one mistake each: what they read at each step.

use super::around::Near;
use super::bench::{self, Bench, Reading, Room, Stand};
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
use std::collections::{BTreeMap, BTreeSet};

/// A net where so many mistakes would show is worth a word.
const MORE: usize = 3;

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
    pub leads: bench::Leads,
    pub all: &'a [Candidate],
    pub faults: &'a [Fault],
    /// Of a good board, see [`Bench::pace`].
    pub pace: f64,
    pub cases: Vec<Case>,
    pub keep: &'a Keep<'a>,
    /// For each case what it read at the first steps.
    pub readings: Vec<Vec<Reading>>,
    /// For each case whether all steps were tried on it, or as many as it takes to throw it away with any plan.
    pub tried: Vec<bool>,
}

impl Shop<'_> {
    /// The first `count` steps on the circuits that `wanted` names. A board that fails a step which any plan has needs no
    /// others, and one that has failed any step which the jig can do needs none from `enough` on.
    pub fn test(
        &mut self,
        count: usize,
        enough: Option<usize>,
        ranges: &[Vec<Spread>],
        wanted: &[bool],
        w: &mut Watch,
    ) -> Result<(), Diags> {
        // The widest limits the plan may get. What fails even these is found.
        let widest: Vec<TestAction> =
            self.all.iter().zip(ranges).map(|(c, r)| limits::limited(&c.step.action, r, &resolution(c), &[])).collect();
        let one = |case: &usize| {
            let stand = Stand::new(self.p, &self.cases[*case].design, self.leads.clone(), self.f).map_err(super::first)?;
            let mut b = Bench::new(&stand, &stand.design, Room::USUAL)?;
            b.mistrust(self.pace)?;
            let mut readings = Vec::new();
            let mut found = false;
            for (i, (c, widest)) in self.all[..count].iter().zip(&widest).enumerate() {
                if found && enough == Some(i) {
                    return Ok((readings, false));
                }
                let r = b.step(&c.step.action);
                let fails = !passes(widest, &r);
                readings.push(r);
                found |= fails && c.reached;
                if fails && c.needed {
                    break;
                }
            }
            Ok::<_, Diag>((readings, true))
        };
        // Without a step there is nothing to build a board for.
        let jobs: Vec<usize> = (0..self.cases.len()).filter(|c| wanted[*c] && count > 0).collect();
        // With one step more, or a limit that lies elsewhere, a board may be tried for longer.
        let steps: Vec<_> = self.all[..count].iter().zip(&widest).map(|(c, widest)| (&c.step.action, c.needed, widest)).collect();
        let steps = plain(&(steps, enough, self.pace));
        let done = w.each_kept(
            &jobs,
            self.keep,
            |case| format!("faulty {case} {steps}"),
            one,
            10,
            |n, of| format!("test plan: {n} of {of} faulty boards"),
        )?;
        for (case, r) in jobs.into_iter().zip(done) {
            // What cannot be simulated is not tried again either.
            let (readings, whole) = r.unwrap_or_else(|e| (vec![Reading::Lost(e.message)], true));
            self.readings[case] = readings;
            self.tried[case] = whole && count == self.all.len();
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

    /// Mistakes after which the board reads at every net and in every step as good boards do, and what a contact
    /// more would find of those that the `chosen` steps miss.
    pub fn beyond(&self, d: &Design, chosen: &[usize], ranges: &[Vec<Spread>]) -> (Vec<Fault>, Vec<Diag>) {
        let finds = self.verdicts(self.all.len(), ranges).1;
        let mut whole = vec![false; self.faults.len()];
        for (case, readings) in self.cases.iter().zip(&self.readings) {
            let known = readings.len() == self.all.len() && !readings.iter().any(|r| matches!(r, Reading::Lost(_)));
            case.faults.iter().for_each(|f| whole[*f] = known);
        }
        let missed: Vec<usize> = (0..self.faults.len()).filter(|f| chosen.iter().all(|s| !finds[*s][*f])).collect();
        // No step measures from one unused contact of a plug to the next. It could.
        let unused = |r: PinRef| d.def(r.part).class == PartClass::Connector && d.parts[r.part].pins[r.pin].is_none();
        let apart = |f: &&usize| !matches!(self.faults[**f], Fault::Bridge { a, b } if unused(a) && unused(b));
        let unseen =
            missed.iter().filter(apart).filter(|f| whole[**f] && finds.iter().all(|step| !step[**f])).map(|f| self.faults[*f]).collect();
        let mut by_net: BTreeMap<NetId, BTreeSet<usize>> = BTreeMap::new();
        for (c, finds) in self.all.iter().zip(&finds).filter(|(c, _)| !c.reached) {
            let net = match &c.step.action {
                TestAction::MeasureOhms { from, to, .. } if *to == d.ground => from,
                TestAction::MeasureFarads { net, .. } | TestAction::MeasureDrop { net, .. } | TestAction::MeasureVolts { net, .. } => net,
                // Between two nets either may be the one without a contact.
                _ => continue,
            };
            by_net.entry(*net).or_default().extend(missed.iter().filter(|f| finds[**f]));
        }
        let one = |(net, found): (NetId, BTreeSet<usize>)| {
            (found.len() >= MORE).then(|| {
                let text = format!("no contact gets to {}, where a meter would find {} mistakes more", d.nets[net].name, found.len());
                let help = if d.board.spots == Some(Face::Top) {
                    "add a test point to it: `tp: TestPoint`, `tp.P --` the net"
                } else {
                    "add a test point to it: `tp: TestPoint`, `tp.P --` the net, and `place tp bottom`"
                };
                Diag::note("Q014", text).help(help)
            })
        };
        (unseen, by_net.into_iter().filter_map(one).collect())
    }
}

/// Worth of the last digit of every number in the line that a step waits for.
pub fn resolution(c: &Candidate) -> Vec<f64> {
    c.line.as_ref().map_or_else(Vec::new, Line::resolution)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::Kept;
    use nihilo_lang::compile;
    use std::sync::atomic::AtomicBool;

    /// Nobody writes firmware on a board that a meter has found, and lets it run, unless he is asked to: in the simulation that takes
    /// longer than all else.
    #[test]
    fn what_a_meter_finds_does_not_run() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/plan/blink");
        let p = Project::load(&dir).unwrap();
        let d = compile(&p).design.unwrap();
        let f = nihilo_native::build_firmware(&p, &d).unwrap();
        let net = |name: &str| d.net_called(name).unwrap();
        let step = |needed, action| Candidate { needed, ..Candidate::new(String::new(), action, 1.0) };
        let all = [
            step(false, TestAction::MeasureOhms { from: net("key"), to: d.ground, min: 0.0, max: 0.0, after_seconds: 0.0, held: None }),
            step(true, TestAction::Power { net: net("VBUS"), volts: 5.0, limit_amps: 1.0 }),
            step(
                true,
                TestAction::Flash { net: d.net_called("mcu.PD1").unwrap(), clock: None, image: String::new(), sha256: String::new() },
            ),
            step(false, TestAction::MeasureVolts { net: net("light"), min: 0.0, max: 0.0 }),
        ];
        let only = |low, high| vec![Spread { low, high, top: Vec::new() }];
        let ranges = [only(1e5, OPEN_OHMS), Vec::new(), Vec::new(), only(0.0, 0.0)];
        let (sw, dled) = (d.part_by_path("sw").unwrap(), d.part_by_path("dled").unwrap());
        let ends: Vec<PinRef> = (0..d.parts[sw].pins.len()).map(|pin| PinRef { part: sw, pin }).collect();
        let on = |name: &str| ends.iter().copied().find(|r| d.parts[r.part].pins[r.pin] == Some(net(name))).unwrap();
        let faults = [Fault::Bridge { a: on("key"), b: on("GND") }, Fault::Missing { part: dled }];
        let nowhere = Kept::nowhere();
        let keep = Keep::new(&nowhere, String::new());
        let cases = cases(&d, &faults);
        let (readings, tried) = (vec![Vec::new(); 2], vec![false; 2]);
        let mut shop = Shop {
            p: &p,
            f: &f,
            leads: bench::Line::None.into(),
            all: &all,
            faults: &faults,
            pace: 0.0,
            cases,
            keep: &keep,
            readings,
            tried,
        };
        let mut w = Watch { progress: &mut |_| {}, cancel: &AtomicBool::new(false) };
        shop.test(4, Some(3), &ranges, &[true; 2], &mut w).unwrap();
        assert_eq!((shop.readings.iter().map(Vec::len).collect::<Vec<_>>(), &shop.tried), (vec![3, 4], &vec![false, true]));
        // What it was found by is not in the plan.
        shop.test(4, None, &ranges, &[true, false], &mut w).unwrap();
        assert_eq!((shop.readings.iter().map(Vec::len).collect::<Vec<_>>(), &shop.tried), (vec![4, 4], &vec![true, true]));
    }
}
