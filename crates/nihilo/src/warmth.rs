//! How warm the parts on the boards of a machine get: each board by the heat that the machine makes in
//! it, with the solver that a device alone has.

use crate::known::physics;
use crate::stages::{Taken, laid_out};
use nihilo_fab::{LayoutOptions, Shown};
use nihilo_ir::machine::{Machine, MachineAction, MachineExpectation, MachineScenario, UnitId};
use nihilo_ir::*;
use nihilo_lab::Watch;
use nihilo_lang::CompiledMachine;
use nihilo_native::{Played, Whole};
use std::collections::BTreeMap;

/// What a finding of a board is about if the machine is the reason: heat, lost volts, copper, contacts.
const BY_LOAD: [&str; 6] = ["P001", "P002", "P003", "P006", "P008", "P012"];

/// The boards of the devices, laid out when somebody asks for them.
pub struct Boards<'a> {
    c: &'a CompiledMachine,
    m: &'a Machine,
    whole: &'a Whole,
    layouts: BTreeMap<usize, Result<Layout, Diags>>,
}

impl<'a> Boards<'a> {
    pub fn new(c: &'a CompiledMachine, m: &'a Machine, whole: &'a Whole) -> Boards<'a> {
        Boards { c, m, whole, layouts: BTreeMap::new() }
    }

    fn layout(&mut self, unit: UnitId, w: &mut Watch) -> Result<&Layout, &Diags> {
        let (design, used) = (self.m.units[unit].design, &self.c.devices[self.m.units[unit].design]);
        // By the source alone: a temperature may not depend on what somebody has run before.
        let lay = || laid_out(&used.project, self.m.design(unit), &Shown::default(), &LayoutOptions::default(), &Taken::default(), w);
        self.layouts.entry(design).or_insert_with(lay).as_ref()
    }

    /// Answers what a scenario expects of temperatures. What stays open has a reason.
    pub fn judge(&mut self, sc: &MachineScenario, p: &mut Played, w: &mut Watch) -> BTreeMap<usize, String> {
        let mut open = BTreeMap::new();
        for (i, e) in sc.expects.iter().enumerate() {
            let MachineExpectation::Temperature { unit, part, range, .. } = e.check else { continue };
            match self.celsius(sc, &p.report, unit, part, w) {
                Ok((least, most, how)) => {
                    let passed = range.contains(least) && range.contains(most);
                    let measured = format!("{}{how}", format_si((most * 10.0).round() / 10.0, Unit::Celsius));
                    let span = e.origin.clone();
                    p.checks[i] = Some(CheckResult { text: e.text.clone(), node: 0, passed, measured, at: None, span });
                }
                Err(why) => {
                    open.insert(i, why);
                }
            }
        }
        open
    }

    /// The lowest and the highest that a part gets, and what is to be known about that.
    fn celsius(
        &mut self,
        sc: &MachineScenario,
        r: &SimReport,
        unit: UnitId,
        part: PartId,
        w: &mut Watch,
    ) -> Result<(f64, f64, String), String> {
        let there = self.whole.part(unit, part).ok_or("the part is not fitted")?;
        // A model that knows its own temperature knows what it has been through.
        if let Some(told) = r.nodes.iter().flat_map(|n| &n.warmth).find(|x| x.part == there) {
            return Ok((told.min_c, told.max_c, format!(" at most within the {} s, says its model", sc.duration)));
        }
        let d = Design {
            limits: Limits { ambient_c: Range::new(ambient(sc), ambient(sc)), ..self.m.design(unit).limits.clone() },
            ..self.m.design(unit).clone()
        };
        let alone = self.whole.of_unit(unit, r);
        let l = self.layout(unit, w).map_err(|e| format!("its board could not be laid out: {}", e.0.first().map_or("", |x| &x.message)))?;
        if l.placement(part).is_none() {
            return Err("the part is not on the board, and its model does not say how warm it is".into());
        }
        let usual = physics(&d, Some(l), &[alone]);
        let hot = usual.thermal.iter().flat_map(|t| &t.parts).find(|x| x.part == part).ok_or("nobody computes its heat")?;
        Ok((hot.junction_c, hot.junction_c, " if the scenario went on like this for good".into()))
    }

    /// What the load of the machine does to each of its boards that the device alone has not been through.
    pub fn findings(&mut self, runs: &[SimReport], w: &mut Watch) -> Diags {
        let mut out = Diags::default();
        for unit in 0..self.m.units.len() {
            let design = self.m.design(unit);
            // The room is that of the machine.
            let d = Design { limits: Limits { ambient_c: self.m.limits.ambient, ..design.limits.clone() }, ..design.clone() };
            let alone: Vec<SimReport> = runs.iter().map(|r| self.whole.of_unit(unit, r)).collect();
            // A board that cannot be laid out gets no package either, and that is told there.
            let Ok(l) = self.layout(unit, w) else { continue };
            let found = nihilo_physics::findings(&d, &physics(&d, Some(l), &alone));
            let name = &self.m.units[unit].name;
            for mut x in found.0.into_iter().filter(|x| BY_LOAD.contains(&x.code.as_str())) {
                x.message = format!("{name}, as the machine loads it: {}", x.message);
                x.subject.iter_mut().for_each(|s| *s = format!("{name}/{s}"));
                out.push(x);
            }
        }
        out
    }
}

/// The warmest room of a scenario.
fn ambient(sc: &MachineScenario) -> f64 {
    let said = sc.steps.iter().filter_map(|s| if let MachineAction::Ambient { celsius, .. } = s.action { Some(celsius) } else { None });
    said.fold(sc.ambient_c, f64::max)
}
