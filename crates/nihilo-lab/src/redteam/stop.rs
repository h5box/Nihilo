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
const AIMS: usize = 5;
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
            let after = waves.iter().find(|w| w.net == net).and_then(|w| Some(falls_to(w, &[level]).first()?.1));
            Ok::<_, Diag>((after, waves))
        };
        let (Some(about), _) = lasts(0.0, LONGEST)? else { continue };
        let moments: Vec<(u8, f64)> = holds(bus, traffic).into_iter().filter(|(_, t)| *t > about + LOOK).collect();
        for (address, moment) in moments.iter().step_by(moments.len().div_ceil(TRIES).max(1)) {
            let mut at = moment - about;
            for _ in 0..AIMS {
                let (Some(after), waves) = lasts(at, about + 2.0 * LOOK)? else { break };
                let last = |net: NetId| waves.iter().find(|w| w.net == net).and_then(|w| w.points.last()).map_or(0.0, |p| p.1);
                if last(bus.sda) < 0.3 * last(net) && last(bus.scl) > 0.7 * last(net) {
                    return Ok(Some(Stop { mcu, address: *address, at, after }));
                }
                at = moment - after;
            }
        }
    }
    Ok(None)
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
