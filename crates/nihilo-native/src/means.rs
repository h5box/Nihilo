//! What the mean of a bridge leaves out: stretches of a scenario, once by the mean and once pulse by pulse.
//!
//! A second of a converter is half a million pulses, so `Fine` takes their mean. That this is allowed for a
//! circuit is not taken on trust: the moments when its supplies come up and when it takes most from its own are
//! run both ways from the same state.

use crate::build::Image;
use crate::circuit::fastest_mean;
use crate::judge::{Overload, overloads};
use crate::session::{RunOptions, Session, SessionOptions, Snapshot};
use nihilo_ir::{Design, Diag, Fidelity, NetId, NodeReport, PartId, Scenario, SimReport};
use serde::{Deserialize, Serialize};

/// Periods of the fastest bridge in one stretch.
const PERIODS: f64 = 3000.0;
/// Parts of a scenario that are looked at for the one with the heaviest load.
const LOOKS: f64 = 200.0;
/// Share of its nominal voltage from which on a supply counts as coming up.
const UP: f64 = 0.1;

/// One stretch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub scenario: String,
    /// Seconds of the scenario when it begins, and its length.
    pub at: f64,
    pub seconds: f64,
    /// Mean voltages of the supply nets, by the mean of the bridges and with every pulse.
    pub nets: Vec<(NetId, [f64; 2])>,
    /// The same of the amperes that all supplies give.
    pub amps: [f64; 2],
    /// From the lowest to the highest voltage of the same nets, in the second half: a coil that carried the mean of its
    /// current at the edge of a pulse swings for a while. The mean has no ripple, so the first says how far a supply
    /// moves by itself.
    pub swing: Vec<[f64; 2]>,
    /// The part whose heat differs most, and the watts.
    pub heat: Option<(PartId, [f64; 2])>,
    /// What happened to the parts and pins of each device in the second half as well, by the mean and with every pulse.
    pub mean: Vec<NodeReport>,
    pub pulses: Vec<NodeReport>,
}

impl Window {
    /// Ratings that the pulses break and their mean in `run`, the whole scenario, does not: the diode of a converter has no
    /// current in the mean. Peaks count as they are. What takes a second to hurt is that of the scenario by the mean and
    /// what the pulses add to it in this stretch: whatever else happens here, such as a capacitor that is charged once, has
    /// its place in the scenario already. They add less elsewhere, for this is the stretch with the heaviest load: currents
    /// by the share of what the supplies give in the worst second of the scenario, and heat by its square, for less than
    /// that no resistance makes of the same mean current.
    pub fn beyond(&self, d: &Design, run: &SimReport) -> Vec<Overload> {
        let taken: f64 = run.nodes.iter().map(|n| n.supply.second_amps.max(n.supply.avg_amps)).sum();
        let share = if self.amps[1] > 0.0 { (taken / self.amps[1]).clamp(0.0, 1.0) } else { 0.0 };
        let amps = |pulses: f64, mean: f64| share * (pulses.abs() - mean.abs()).max(0.0);
        let of = |((pulses, mean), whole): ((&NodeReport, &NodeReport), &NodeReport)| {
            let mut n = NodeReport { airs: whole.airs.clone(), ..pulses.clone() };
            for (i, ((s, m), w)) in n.parts.iter_mut().zip(&mean.parts).zip(&whole.parts).enumerate() {
                let more = amps(s.avg_amps, m.avg_amps);
                (s.avg_amps, s.second_amps) = (w.avg_amps.abs() + more, w.second_amps.abs() + more);
                if let Some(b) = &mut s.beside {
                    let [m, w] = [m, w].map(|x| x.beside.unwrap_or_default());
                    let more = amps(b.avg_amps, m.avg_amps);
                    (b.avg_amps, b.second_amps) = (w.avg_amps.abs() + more, w.second_amps.abs() + more);
                }
                let more = share * share * (s.avg_watts - m.avg_watts).max(0.0);
                (s.avg_watts, s.second_watts) = (w.avg_watts + more, w.second_watts + more);
                for air in &mut n.airs {
                    let p = &mut air.parts[i];
                    [&mut p.avg_watts, &mut p.second_watts, &mut air.end.watts[i]].into_iter().for_each(|w| *w += more);
                }
                s.lasting_watts = w.lasting_watts.map(|w| w + more);
            }
            for ((s, m), w) in n.pins.iter_mut().zip(&mean.pins).zip(&whole.pins) {
                let more = amps(s.clamp_sustained_amps, m.clamp_sustained_amps);
                s.clamp_sustained_amps = w.clamp_sustained_amps.abs() + more;
            }
            let known = overloads(d, whole);
            overloads(d, &n).into_iter().filter(move |o| !known.iter().any(|k| k.subject == o.subject && k.what == o.what))
        };
        self.pulses.iter().zip(&self.mean).zip(&run.nodes).flat_map(of).collect()
    }

    /// The net that differs most, by which share of its nominal voltage.
    pub fn worst(&self, d: &Design) -> Option<(NetId, f64)> {
        let off = |&(n, [mean, pulses]): &(NetId, [f64; 2])| Some((n, (mean - pulses).abs() / d.nets[n].volts?.abs()));
        self.nets.iter().filter_map(off).max_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// The stretch in which the supplies of this scenario come up, and that in which most is taken. Empty without a
/// bridge that goes by its mean. `at` hears now and then how far it is.
pub fn windows(image: &Image, d: &Design, sc: &Scenario, at: crate::At) -> Result<Vec<Window>, Diag> {
    let Some(seconds) = fastest_mean(d).map(|hertz| (PERIODS / hertz).min(sc.duration)) else { return Ok(Vec::new()) };
    let mut s = Session::start(image, d, &SessionOptions { fidelity: Fidelity::Fine, nodes: sc.nodes, chain: sc.chain })?;
    s.begin(d, sc, &RunOptions::default())?;
    let origin = s.now();
    let stride = sc.duration / LOOKS;
    let supplies: Vec<NetId> = (0..d.nets.len()).filter(|&n| d.nets[n].volts.is_some_and(|v| v != 0.0)).collect();
    let share = |n: NetId, volts: f64| volts / d.nets[n].volts.unwrap_or(1.0);
    // From where the last supply comes up, and from where the most is taken, both early enough for a whole stretch.
    let mut rising: Option<(f64, Snapshot)> = None;
    let mut heaviest: Option<(f64, f64, Snapshot)> = None;
    let mut start = (0.0, s.snapshot()?);
    let (mut before, mut charge) = (Vec::new(), 0.0);
    for k in 0..LOOKS as u64 {
        let t = k as f64 * stride;
        at(t)?;
        if t + seconds <= sc.duration {
            start = (t, s.snapshot()?);
        }
        s.run_until(origin + (k + 1) as f64 * stride)?;
        let nodes = s.counts()?;
        let now: Vec<f64> = nodes.iter().flat_map(|n| supplies.iter().map(|&i| share(i, n.nets[i].final_volts))).collect();
        before.resize(now.len(), 0.0);
        if now.iter().zip(&before).any(|(now, before)| *now >= UP && *before < UP) {
            rising = Some(start.clone());
        }
        before = now;
        let all: f64 = nodes.iter().map(|n| n.supply.avg_amps).sum::<f64>() * (s.now() - origin);
        let amps = (all - charge) / stride;
        charge = all;
        if heaviest.as_ref().is_none_or(|h| amps > h.0) {
            heaviest = Some((amps, start.0, start.1.clone()));
        }
    }
    let heaviest = heaviest.map(|(_, t, state)| (t, state));
    let mut chosen: Vec<(f64, Snapshot)> = rising.into_iter().chain(heaviest).collect();
    chosen.dedup_by(|a, b| a.0 == b.0);
    chosen.into_iter().map(|(t, state)| compared(&mut s, sc, &supplies, (t, seconds), &state)).collect()
}

/// What ratings are held against.
fn judged(n: &NodeReport) -> NodeReport {
    NodeReport { parts: n.parts.clone(), pins: n.pins.clone(), nets: n.nets.clone(), ..NodeReport::default() }
}

fn compared(s: &mut Session, sc: &Scenario, supplies: &[NetId], (at, seconds): (f64, f64), state: &Snapshot) -> Result<Window, Diag> {
    let mut run = |pulses: bool| {
        s.restore(state)?;
        if pulses {
            s.every_pulse()?;
        }
        s.reset_stats()?;
        s.run_until(s.now() + seconds / 2.0)?;
        let first = s.report()?;
        s.reset_stats()?;
        s.run_until(s.now() + seconds / 2.0)?;
        Ok([first, s.report()?])
    };
    let both = [run(false)?, run(true)?];
    let halves = |k: usize| both[k][0].iter().zip(&both[k][1]);
    // Of several devices the one that differs most.
    let volts = |k: usize, n: NetId| halves(k).map(move |(a, b)| (a.nets[n].avg_volts + b.nets[n].avg_volts) / 2.0);
    let most = |a: &[f64; 2], b: &[f64; 2]| (a[0] - a[1]).abs().total_cmp(&(b[0] - b[1]).abs());
    let of = |n: NetId| volts(0, n).zip(volts(1, n)).map(|(a, b)| [a, b]).max_by(most).unwrap_or_default();
    let swing = |n: NetId| [0, 1].map(|k| both[k][1].iter().map(|r| r.nets[n].max_volts - r.nets[n].min_volts).fold(0.0, f64::max));
    let watts =
        |k: usize| halves(k).flat_map(|(a, b)| a.parts.iter().zip(&b.parts).map(|(a, b)| (a.avg_watts + b.avg_watts) / 2.0).enumerate());
    let heat = watts(0).zip(watts(1)).map(|((part, a), (_, b))| (part, [a, b])).filter(|(_, w)| w[0] != w[1]);
    Ok(Window {
        scenario: sc.name.clone(),
        at,
        seconds,
        nets: supplies.iter().map(|&n| (n, of(n))).collect(),
        amps: [0, 1].map(|k| halves(k).map(|(a, b)| (a.supply.avg_amps + b.supply.avg_amps) / 2.0).sum()),
        swing: supplies.iter().map(|&n| swing(n)).collect(),
        heat: heat.max_by(|a, b| most(&a.1, &b.1)),
        mean: both[0][1].iter().map(judged).collect(),
        pulses: both[1][1].iter().map(judged).collect(),
    })
}
