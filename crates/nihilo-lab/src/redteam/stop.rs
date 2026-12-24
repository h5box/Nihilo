//! What becomes of a supply when cables are out, and the worst moment to pull them: the
//! processor stops in the middle of what a part tells it. The part has supply enough to go
//! on: it holds the data line low and waits for a clock that does not come. In the field
//! this takes some bad luck.

use super::attack::{Move, Start};
use super::device::{Surface, rails};
use super::moments::{decay, falls_to, holds};
use super::stand::Stand;
use nihilo_ir::*;

/// What certain cables do to the device when they are pulled.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cut {
    /// How long they have to be out for the slowest net to fall to a level: its name, the
    /// level, seconds.
    pub falls: Vec<(String, f64, f64)>,
    pub stop: Option<Stop>,
}

impl Cut {
    /// From waves of the undisturbed device: `traffic`, and what follows after `start` when
    /// the moves `out` are made. Leaves out what the cuts `known` do as well.
    pub fn of(stand: &Stand, surface: &Surface, out: Vec<Move>, start: Start, traffic: &[Wave], known: &[Cut]) -> Result<Cut, Diag> {
        let d = &stand.bench.d;
        let out: Vec<(f64, Move)> = out.into_iter().map(|m| (0.0, m)).collect();
        let rails: Vec<NetId> = rails(d).map(|(net, ..)| net).collect();
        let mut falls = decay(d, &stand.watch(start, LONGEST, &rails, &out)?, &rails);
        falls.retain(|(net, level, _)| !known.iter().flat_map(|c| &c.falls).any(|(n, l, _)| (n, l) == (net, level)));
        let stop = if known.iter().any(|c| c.stop.is_some()) { None } else { find(stand, surface, &out, traffic)? };
        Ok(Cut { falls, stop })
    }
}

/// A cut that stops the processor like this.
#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    /// Path of the processor, and address of the part it was reading.
    pub mcu: String,
    pub address: u8,
    /// When the device has worked for so long, the supply goes, seconds.
    pub at: f64,
    /// Then so long until the processor has stopped.
    pub after: f64,
}

/// So many moments are tried.
const TRIES: usize = 6;
/// And each so many times: the supply lasts a little longer or shorter with what the device
/// does meanwhile, and a bit is over in a few microseconds.
const AIMS: usize = 10;
/// Any longer and the line would be low for another reason.
const LOOK: f64 = 0.5e-3;

fn find(stand: &Stand, surface: &Surface, out: &[(f64, Move)], traffic: &[Wave]) -> Result<Option<Stop>, Diag> {
    let d = &stand.bench.d;
    let Some((mcu, net, level)) = processor(d) else { return Ok(None) };
    for bus in &surface.buses {
        let nets = [net, bus.sda, bus.scl];
        // Cut at any time, to learn how long the supply lasts.
        let lasts = |at: f64, seconds: f64| {
            let waves = stand.watch(Start::Working(at), seconds, &nets, out)?;
            Ok::<_, Diag>((waves.iter().find(|w| w.net == net).and_then(|w| stops(w, level)), waves))
        };
        let bit = 1.0 / bus.hertz;
        let (Some(about), _) = lasts(0.0, LONGEST)? else { continue };
        let moments: Vec<(u8, f64)> = holds(bus, traffic).into_iter().filter(|(_, t)| *t > about + LOOK).collect();
        for (address, moment) in moments.iter().step_by(moments.len().div_ceil(TRIES).max(1)) {
            // By how much a cut that comes later stops it later, and what the last try taught.
            let (mut at, mut pace, mut before) = (moment - about, 1.0, None);
            for i in 0..AIMS {
                let (Some(after), waves) = lasts(at, about + 2.0 * LOOK)? else { break };
                if let [Some(supply), Some(sda), Some(scl)] = nets.map(|net| settled(&waves, net))
                    && sda < 0.3 * supply
                    && scl > 0.7 * supply
                {
                    return Ok(Some(Stop { mcu, address: *address, at, after }));
                }
                let late = at + after - moment;
                if let Some((a, l)) = before.filter(|(a, _): &(f64, f64)| (at - a).abs() > 10.0 * bit) {
                    pace = ((late - l) / (at - a)).clamp(0.3, 3.0);
                }
                before = Some((at, late));
                at -= late / pace;
                // What is left is chance: the clock is high for less than half of a bit.
                if late.abs() < 2.0 * bit {
                    at += bit * ((i as f64 * 0.38).fract() - 0.5);
                }
            }
        }
    }
    Ok(None)
}

/// The voltage at the end, if it has been about the same for a while.
fn settled(waves: &[Wave], net: NetId) -> Option<f64> {
    let points = &waves.iter().find(|w| w.net == net)?.points;
    let (end, volts) = *points.last()?;
    points.iter().rev().take_while(|p| p.0 > end - LOOK).all(|p| (p.1 - volts).abs() < 0.2).then_some(volts)
}

/// When a processor stops that needs this voltage. As soon as it has stopped it draws next to
/// nothing and the voltage may stay where it is: how it came down before tells the moment.
fn stops(supply: &Wave, level: f64) -> Option<f64> {
    let above = [level * 1.02, level * 1.005];
    let [(high, first), (low, second)] = falls_to(supply, &above)[..] else { return None };
    Some(second + (second - first) * (low - level) / (high - low))
}

/// Longest time a supply is waited for, seconds.
const LONGEST: f64 = 3.0;

/// Path and supply of the first processor, and the voltage at which it stops.
fn processor(d: &Design) -> Option<(String, NetId, f64)> {
    d.real_parts().find_map(|(id, p)| {
        let b = d.def(id).behavior.as_ref().filter(|_| d.def(id).class == PartClass::Mcu)?;
        Some((p.path.clone(), p.pins[b.supply?]?, b.supply_off))
    })
}
