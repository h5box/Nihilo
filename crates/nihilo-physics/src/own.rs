//! How much too high a thermometer reads because of the device that it is part of, scenario by scenario.

use crate::load::often;
use crate::{Heats, copper_heat, growing, heat_with, watts};
use nihilo_geom::share;
use nihilo_ir::*;

/// Of one thermometer.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnWarmth {
    pub part: PartId,
    /// Kelvin above the room if this scenario went on for good, the coolest first.
    pub rises: Vec<(String, f64)>,
}

/// Whether it is there to measure how warm it is around the device.
pub(crate) fn feels_the_room(d: &Design, part: PartId, makes_heat: impl Fn(PartId) -> bool) -> bool {
    // What it is there for has to make heat, else the word excuses the heat of others.
    let feels = |h: &PlacementHint| matches!(h, PlacementHint::Feels { part } if makes_heat(*part));
    d.def(part).stimuli.iter().any(|s| s.default.unit == Unit::Celsius) && !d.parts[part].hints.iter().any(feels)
}

/// Whether [`own_warmth`] may have something to say.
pub fn has_thermometer(d: &Design) -> bool {
    d.real_parts().any(|(part, _)| d.def(part).on_board() && feels_the_room(d, part, |_| true))
}

/// All thermometers for the air on the board. What happens only once in a while does not go on, and is left out. In still air.
pub fn own_warmth(d: &Design, l: &Layout, runs: &[SimReport]) -> Vec<OwnWarmth> {
    let makes_heat = |part: PartId| runs.iter().any(|r| watts(d, std::slice::from_ref(r))[part] > 0.0);
    let there: Vec<PartId> = l.placements.iter().map(|p| p.part).filter(|p| feels_the_room(d, *p, makes_heat)).collect();
    if there.is_empty() {
        return Vec::new();
    }
    let usual: Vec<&SimReport> = runs.iter().filter(|r| often(d, r).is_none()).collect();
    let warmed = share::each(&usual, |r| {
        let alone = std::slice::from_ref(*r);
        let (watts, growing, copper) = (watts(d, alone), growing(d, alone, false), copper_heat(d, l, alone, false));
        let t = heat_with(d, l, &Heats { watts: &watts, growing: &growing, copper: &copper, air: 0.0 }, d.limits.ambient_c.max);
        there.iter().map(|p| t.parts.iter().find(|h| h.part == *p).map(|h| h.junction_c - t.ambient_c)).collect::<Vec<_>>()
    });
    let of = |(i, part): (usize, &PartId)| {
        let mut rises: Vec<(String, f64)> = usual.iter().zip(&warmed).filter_map(|(r, all)| Some((r.scenario.clone(), all[i]?))).collect();
        rises.sort_by(|a, b| a.1.total_cmp(&b.1));
        OwnWarmth { part: *part, rises }
    };
    there.iter().enumerate().map(of).filter(|x| !x.rises.is_empty()).collect()
}
