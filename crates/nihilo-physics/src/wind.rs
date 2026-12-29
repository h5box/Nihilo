//! How warm the scenarios make a board, each by the air that it says there is: docs/PHYSICS.md, "Moving air".

use crate::judge::too_hot;
use crate::load::most_of_all;
use crate::{CopperHeat, Growing, Heats, Once, copper_heat, copper_heat_once, endurance, growing, heat_after, heat_with};
use nihilo_geom::share;
use nihilo_ir::*;

const TEN_MINUTES: f64 = 600.0;

/// What of a [`PhysicsReport`] is about heat.
#[derive(Default)]
pub struct Warmth {
    pub thermal: Option<ThermalReport>,
    pub lasting: Option<ThermalReport>,
    pub endurance: Option<Endurance>,
    pub ten_minutes: Option<ThermalReport>,
    pub seldom: Vec<Seldom>,
    pub winds: Vec<Wind>,
    pub calms: Vec<Calm>,
}

/// What makes heat, with what [`Heats`] only borrows.
struct Load {
    watts: Vec<f64>,
    growing: Vec<Growing>,
    copper: Vec<CopperHeat>,
}

impl Load {
    fn heats(&self, air: f64) -> Heats<'_> {
        Heats { watts: &self.watts, growing: &self.growing, copper: &self.copper, air }
    }

    /// Of the scenarios for good.
    fn usual(d: &Design, l: &Layout, runs: &[SimReport]) -> Load {
        Load { watts: crate::watts(d, runs), growing: growing(d, runs, false), copper: copper_heat(d, l, runs, false) }
    }

    /// If their worst seconds went on. None if that is no more.
    fn lasting(d: &Design, l: &Layout, runs: &[SimReport], usual: &Load) -> Option<Load> {
        let copper = copper_heat(d, l, runs, true);
        let all = |c: &[CopperHeat]| c.iter().map(|c| c.watts).sum::<f64>();
        // Copper may be the only thing that a busy second warms more.
        let watts = crate::lasting_watts(d, runs).or_else(|| (all(&copper) > 1.02 * all(&usual.copper)).then(|| usual.watts.clone()))?;
        Some(Load { watts, growing: growing(d, runs, true), copper })
    }
}

/// Runs in the same air.
struct Alike {
    usual: Load,
    thermal: ThermalReport,
    lasting: Option<ThermalReport>,
    endurance: Option<Endurance>,
    ten_minutes: Option<ThermalReport>,
    seldom: Vec<Seldom>,
}

fn alike(d: &Design, l: &Layout, runs: &[SimReport], air: f64) -> Alike {
    let room = d.limits.ambient_c.max;
    let usual = Load::usual(d, l, runs);
    let before = usual.heats(air);
    let late = Load::lasting(d, l, runs, &usual);
    let then = late.as_ref().map(|x| x.heats(air));
    let limits = || {
        let lasting = then.as_ref().map(|then| heat_with(d, l, then, room));
        let endurance = then.as_ref().zip(lasting.as_ref()).map(|(then, lasting)| endurance(d, l, &before, then, lasting));
        (lasting, endurance)
    };
    let sooner = || {
        let seldom = || share::each(&crate::seldom(d, runs), |once| while_it_lasts(d, l, runs, &before, once));
        share::both(|| then.as_ref().map(|then| heat_after(d, l, &before, then, room, TEN_MINUTES)), seldom)
    };
    let ((lasting, endurance), (thermal, (ten_minutes, seldom))) =
        share::both(limits, || share::both(|| heat_with(d, l, &before, room), sooner));
    Alike { thermal, endurance, ten_minutes, lasting, seldom, usual }
}

/// What happens once in a while, to a board at rest under what is usual.
fn while_it_lasts(d: &Design, l: &Layout, runs: &[SimReport], before: &Heats, once: &Once) -> Seldom {
    let copper = copper_heat_once(d, l, runs, once.scenario);
    let then = Heats { watts: &once.watts, growing: &once.growing, copper: &copper, air: before.air };
    let thermal = heat_after(d, l, before, &then, d.limits.ambient_c.max, once.seconds);
    Seldom { scenario: once.scenario.into(), seconds: once.seconds, every: once.every, thermal }
}

/// Still air of a run in which it moves at other times.
struct Pause<'a> {
    of: &'a SimReport,
    nodes: Vec<(&'a NodeReport, &'a Aired)>,
    /// The stretch before it.
    before: Option<Vec<(&'a NodeReport, &'a Aired)>>,
    /// The scenario ends with it.
    last: bool,
}

/// A run of nothing but these stretches, one for each device, by `load` of them.
fn stretch(
    of: &SimReport,
    nodes: &[(&NodeReport, &Aired)],
    load: impl Fn(&Aired) -> (Vec<AirLoad>, Vec<Vec<f64>>, Option<End>, f64),
) -> SimReport {
    let mut seconds = 0.0;
    let one = |(n, a): &(&NodeReport, &Aired)| {
        let (loads, busy, end, lasts) = load(a);
        seconds = lasts;
        let part = |(p, x): (&PartStress, AirLoad)| PartStress {
            avg_amps: x.avg_amps,
            avg_watts: x.avg_watts,
            second_amps: x.second_amps,
            second_watts: x.second_watts,
            ..*p
        };
        let parts = n.parts.iter().zip(loads).map(part).collect();
        NodeReport { parts, busy, end, nets: n.nets.clone(), pins: n.pins.clone(), supply: n.supply, ..NodeReport::default() }
    };
    let nodes = nodes.iter().map(one).collect();
    SimReport {
        scenario: of.scenario.clone(),
        fidelity: of.fidelity,
        passed: of.passed,
        seconds,
        host_seconds: 0.0,
        checks: Vec::new(),
        nodes,
    }
}

/// The whole of it.
fn whole(a: &Aired) -> (Vec<AirLoad>, Vec<Vec<f64>>, Option<End>, f64) {
    (a.parts.clone(), a.busy.clone(), Some(a.end.clone()), a.seconds)
}

/// What goes on after it: its end.
fn end(a: &Aired) -> (Vec<AirLoad>, Vec<Vec<f64>>, Option<End>, f64) {
    let load = |(amps, watts): (&f64, &f64)| AirLoad { avg_amps: *amps, avg_watts: *watts, ..AirLoad::default() };
    (a.end.amps.iter().zip(&a.end.watts).map(load).collect(), Vec::new(), None, 1.0)
}

/// Every part with the load of its worst second. How long that lasts at most says [`lasts`]. Heat of less than a second counts
/// as if it were spread over a whole one, as everywhere.
fn worst(a: &Aired) -> (Vec<AirLoad>, Vec<Vec<f64>>, Option<End>, f64) {
    let spread = a.seconds.min(1.0);
    let load = |p: &AirLoad| {
        let larger = |average: f64, second: f64| if second.abs() > (average * spread).abs() { second } else { average * spread };
        AirLoad { avg_amps: larger(p.avg_amps, p.second_amps), avg_watts: larger(p.avg_watts, p.second_watts), ..AirLoad::default() }
    };
    (a.parts.iter().map(load).collect(), Vec::new(), None, 1.0)
}

/// Seconds after which every part would have made all the heat of the stretch, had it gone on like in its worst second. With the same
/// heat at no greater rate nothing gets warmer than this makes it: what comes earlier has more time to go away.
fn lasts(nodes: &[(&NodeReport, &Aired)]) -> f64 {
    let one = |a: &Aired| {
        let of = |(p, w): (&AirLoad, AirLoad)| if w.avg_watts > 0.0 { p.avg_watts * a.seconds / w.avg_watts } else { 0.0 };
        a.parts.iter().zip(worst(a).0).map(of).fold(0.0, f64::max)
    };
    let seconds = nodes.iter().map(|(_, a)| a.seconds).fold(0.0, f64::max);
    nodes.iter().map(|(_, a)| one(a)).fold(0.0, f64::max).clamp(1.0, seconds.max(1.0))
}

/// The heat of a run that lasts only as long as it does, however seldom it may come.
fn passing(d: &Design, l: &Layout, run: SimReport) -> Load {
    let runs = [run];
    let (watts, growing) = most_of_all(d, &runs[0]).into_iter().unzip();
    Load { watts, growing, copper: copper_heat_once(d, l, &runs, &runs[0].scenario) }
}

/// Everything about the heat of a board.
pub fn warmth(d: &Design, l: &Layout, runs: &[SimReport]) -> Warmth {
    // Moments when the air changes are those of the scenario, alike for every device of a run.
    let stretches = |r: &'_ SimReport| r.nodes.iter().map(|n| n.airs.len()).min().unwrap_or(0);
    let from = |r: &SimReport| stretches(r) > 0;
    if !runs.iter().any(from) {
        let a = alike(d, l, runs, 0.0);
        let (thermal, lasting, endurance, ten_minutes, seldom) = (Some(a.thermal), a.lasting, a.endurance, a.ten_minutes, a.seldom);
        return Warmth { thermal, lasting, endurance, ten_minutes, seldom, ..Warmth::default() };
    }
    let mut still: Vec<SimReport> = runs.iter().filter(|r| !from(r)).cloned().collect();
    let mut windy: Vec<(f64, Vec<SimReport>)> = Vec::new();
    let mut pauses = Vec::new();
    for r in runs {
        for i in 0..stretches(r) {
            let here = |i: usize| -> Vec<(&NodeReport, &Aired)> { r.nodes.iter().map(|n| (n, &n.airs[i])).collect() };
            let (nodes, last) = (here(i), i + 1 == stretches(r));
            let speed = nodes[0].1.speed;
            if speed > 0.0 {
                let run = stretch(r, &nodes, whole);
                match windy.iter_mut().find(|w| w.0 == speed) {
                    Some(w) => w.1.push(run),
                    None => windy.push((speed, vec![run])),
                }
                continue;
            }
            if last {
                still.push(stretch(r, &nodes, end));
            }
            pauses.push(Pause { of: r, before: (i > 0).then(|| here(i - 1)), nodes, last });
        }
    }
    windy.sort_by(|a, b| a.0.total_cmp(&b.0));
    let room = d.limits.ambient_c.max;
    let rest = alike(d, l, &still, 0.0);
    let wind = |(air, runs): &(f64, Vec<SimReport>)| {
        let a = alike(d, l, runs, *air);
        let without = heat_with(d, l, &a.usual.heats(0.0), room);
        let until = endurance(d, l, &a.usual.heats(*air), &a.usual.heats(0.0), &without);
        let mut scenarios: Vec<String> = runs.iter().map(|r| r.scenario.clone()).collect();
        scenarios.dedup();
        Wind { air: *air, scenarios, thermal: a.thermal, lasting: a.lasting, endurance: a.endurance, seldom: a.seldom, without, until }
    };
    let calm = |p: &Pause| {
        let then = passing(d, l, stretch(p.of, &p.nodes, worst));
        let earlier = p.before.as_ref().map(|nodes| (nodes[0].1.speed, passing(d, l, stretch(p.of, nodes, whole))));
        let after = earlier.as_ref().map_or(0.0, |e| e.0);
        // What the scenario begins with comes to a board at rest.
        let before = earlier.as_ref().map_or(rest.usual.heats(0.0), |(air, load)| load.heats(*air));
        let shown = p.last && earlier.as_ref().is_some_and(|(_, load)| too_hot(d, &heat_with(d, l, &load.heats(0.0), room)));
        let thermal = heat_after(d, l, &before, &then.heats(0.0), room, lasts(&p.nodes));
        let a = p.nodes[0].1;
        Calm { scenario: p.of.scenario.clone(), at: a.at, seconds: a.seconds, after, shown, thermal }
    };
    Warmth {
        winds: share::each(&windy, wind),
        calms: share::each(&pauses, calm),
        thermal: Some(rest.thermal),
        lasting: rest.lasting,
        endurance: rest.endurance,
        ten_minutes: rest.ten_minutes,
        seldom: rest.seldom,
    }
}
