//! What goes on while nothing on a bus can say anything: firmware that waits for ever for a sensor, and a motor that
//! meanwhile runs with its last command.

use super::attack::{Move, Start};
use super::device::Wires;
use super::lists::STRONG_OHMS;
use super::loads::{ON, SMALL, course, feeds};
use super::proof::Proof;
use super::stand::Stand;
use super::unseen::effort;
use crate::crew::Watch;
use nihilo_ir::*;
use serde_json::json;

/// Firmware has so long to notice that nobody answers, and then it is looked at for as long again, s.
const HALF: f64 = 0.5;
/// Beyond this share of its time the core does nothing but wait in a loop, unless it always does.
const STUCK: f64 = 0.99;
const USUAL: f64 = 0.9;

/// How a device takes it that a bus is held, in one scenario.
#[derive(Clone, Debug, PartialEq)]
pub struct Blind {
    pub bus: String,
    pub scenario: String,
    /// Loads that went on, and their watts.
    pub loads: Vec<(PartId, f64)>,
    /// Controllers that did nothing any more but wait.
    pub stuck: Vec<PartId>,
}

/// Holds each bus in the usual scenario and in those with a load of their own, while the load is at work.
pub fn look(stand: &Stand, buses: &[Wires], elsewhere: &[AtWork], w: &mut Watch) -> Result<Vec<Blind>, Diags> {
    let d = &stand.bench.d;
    if buses.is_empty() {
        return Ok(Vec::new());
    }
    w.say("looking at what goes on while a bus is held");
    let usual = &stand.proof.scenario;
    // What the harness, a motor or a heater takes. What feeds the device is no load, nor what steers one.
    let outside = |p: PartId| {
        let def = d.def(p);
        !feeds(d, p) && (!def.on_board() || matches!(def.class, PartClass::Motor | PartClass::Servo))
    };
    let c = course(stand, usual)?;
    let most = (0..d.parts.len()).filter(|p| outside(*p)).max_by(|a, b| c.most(*a).total_cmp(&c.most(*b)));
    let mut all = vec![(usual, most.map_or(0.0, |p| c.when(p)))];
    let soon = |x: &&AtWork| x.at <= effort(stand);
    all.extend(elsewhere.iter().filter(soon).filter_map(|x| Some((d.scenarios.iter().find(|s| s.name == x.scenario)?, x.at))));
    let cases: Vec<(&Scenario, f64, Option<&Wires>)> =
        all.iter().flat_map(|(sc, at)| std::iter::once(None).chain(buses.iter().map(Some)).map(move |b| (*sc, *at, b))).collect();
    let run = |(sc, at, bus): &(&Scenario, f64, Option<&Wires>)| {
        let proof = Proof::new(d, sc, &stand.feeds);
        stand.undisturbed(Start::Working(0.0), |run| {
            proof.begin(d, run, None, &[])?;
            run.wait(*at)?;
            if let Some(b) = bus {
                run.act(&Move::Inject(b.sda, nihilo_native::Injection::Source { volts: 0.0, ohms: STRONG_OHMS }))?;
            }
            run.wait(HALF)?;
            run.s.reset_stats()?;
            run.wait(HALF)?;
            Ok(run.s.report()?.swap_remove(0))
        })
    };
    let seen = w.each_of_few("a held bus", &cases, |(sc, ..)| format!("`{}`", sc.name), run)?.into_iter().collect::<Result<Vec<_>, _>>()?;
    let mut out = Vec::new();
    for (cases, seen) in cases.chunks(buses.len() + 1).zip(seen.chunks(buses.len() + 1)) {
        let calm = &seen[0];
        for ((sc, _, bus), held) in cases.iter().zip(seen).skip(1) {
            let load = |p: PartId| {
                let (usual, now) = (calm.parts[p].avg_watts, held.parts[p].avg_watts);
                (outside(p) && usual >= SMALL && now >= ON * usual).then_some((p, now))
            };
            let waits = |(a, b): (&FirmwareUse, &FirmwareUse)| (a.busy < USUAL && b.busy > STUCK).then_some(b.chip);
            let loads: Vec<_> = (0..d.parts.len()).filter_map(load).collect();
            let stuck: Vec<_> = calm.firmware.iter().zip(&held.firmware).filter_map(waits).collect();
            if !loads.is_empty() || !stuck.is_empty() {
                let bus = bus.map_or(String::new(), |b| b.name.clone());
                out.push(Blind { bus, scenario: sc.name.clone(), loads, stuck });
            }
        }
    }
    Ok(out)
}

/// One finding for each bus: the scenario in which most went on. That firmware waits for ever is a warning, that a load goes on
/// alone need not have to do with the bus.
pub fn told(d: &Design, all: &[Blind]) -> Vec<Diag> {
    let mut out: Vec<(&Blind, Diag)> = Vec::new();
    for b in all {
        let rank = |b: &Blind| (!b.stuck.is_empty(), b.loads.iter().map(|x| x.1).fold(0.0, f64::max));
        if out.iter().any(|(o, _)| o.bus == b.bus && rank(o) >= rank(b)) {
            continue;
        }
        out.retain(|(o, _)| o.bus != b.bus);
        out.push((b, one(d, b)));
    }
    out.into_iter().map(|x| x.1).collect()
}

fn one(d: &Design, b: &Blind) -> Diag {
    let path = |p: &PartId| d.parts[*p].path.as_str();
    let loads: Vec<String> = b.loads.iter().map(|(p, w)| format!("{} went on with {}", path(p), super::loads::watts(*w))).collect();
    let chips: Vec<&str> = b.stuck.iter().map(path).collect();
    let waits = (!chips.is_empty()).then(|| format!("the firmware of {} did nothing but wait", chips.join(", ")));
    let what: Vec<String> = waits.into_iter().chain(loads).collect();
    let text = format!("while nobody could speak on {} for a second in `{}`, {}", b.bus, b.scenario, what.join(", and "));
    let data = json!({
        "bus": b.bus, "scenario": b.scenario, "stuck": chips,
        "loads": b.loads.iter().map(|(p, w)| json!({ "part": path(p), "watts": w })).collect::<Vec<_>>(),
    });
    let help = match (b.stuck.is_empty(), b.loads.is_empty()) {
        (false, true) => "give up after some milliseconds and say that the sensor is silent: one that is dead stays so",
        (false, false) => {
            "give up after some milliseconds and switch off what is steered by it: a sensor that is dead stays so. What has to hold then \
             belongs into `safety`, and `nihilo faults` breaks the sensor for good"
        }
        _ => {
            "nothing is wrong with that if it runs without what hangs on the bus. If it is steered by it, switch it off once nobody \
             answers, write what has to hold then into `safety`, and `nihilo faults` breaks the sensor for good"
        }
    };
    let new = if b.stuck.is_empty() { Diag::note } else { Diag::warning };
    let subjects = b.stuck.iter().chain(b.loads.iter().map(|x| &x.0));
    subjects.fold(new("R024", text), |x, p| x.about(path(p))).help(help).data(data)
}
