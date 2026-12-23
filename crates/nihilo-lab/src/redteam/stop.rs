//! The moment to cut a supply at, so that the processor stops in the middle of what a
//! part tells it. The part has supply enough to go on: it holds the data line low and
//! waits for a clock that does not come. In the field this takes some bad luck.

use super::attack::Start;
use super::device::{Feed, Surface};
use super::moments::{falls_to, holds};
use super::stand::Stand;
use nihilo_ir::*;

/// A cut that does this.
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
/// Any longer and the line would be low for another reason.
const LOOK: f64 = 0.5e-3;

/// `traffic` are waves of the undisturbed device, `after` is roughly how long the
/// processor runs on without the feed `f`.
pub fn find(stand: &Stand, surface: &Surface, f: &Feed, traffic: &[Wave]) -> Result<Option<Stop>, Diag> {
    let d = &stand.bench.d;
    let Some((mcu, net, level)) = processor(d) else { return Ok(None) };
    for bus in &surface.buses {
        let nets = [net, bus.sda, bus.scl];
        // Cut at any time, to learn how long the supply lasts.
        let lasts = |at: f64, seconds: f64| {
            let waves = stand.watch(Start::Working(at), seconds, &nets, &[(0.0, f.pull())])?;
            let after = waves.iter().find(|w| w.net == net).and_then(|w| Some(falls_to(w, &[level]).first()?.1));
            Ok::<_, Diag>((after, waves))
        };
        let (Some(about), _) = lasts(0.0, LONGEST)? else { continue };
        let moments: Vec<(u8, f64)> = holds(bus, traffic).into_iter().filter(|(_, t)| *t > about + LOOK).collect();
        for (address, moment) in moments.iter().step_by(moments.len().div_ceil(TRIES).max(1)) {
            // How long it lasts depends a little on what the device does meanwhile.
            let (Some(after), _) = lasts(moment - about, about + 2.0 * LOOK)? else { continue };
            let at = moment - after;
            let (Some(after), waves) = lasts(at, after + 2.0 * LOOK)? else { continue };
            let last = |net: NetId| waves.iter().find(|w| w.net == net).and_then(|w| w.points.last()).map_or(0.0, |p| p.1);
            if last(bus.sda) < 0.3 * last(net) && last(bus.scl) > 0.7 * last(net) {
                return Ok(Some(Stop { mcu, address: *address, at, after }));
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
