//! The clock of the firmware counts milliseconds in 32 bits and begins anew after 49.7 days, the one of
//! microseconds after 72 minutes. A run is over long before, so here the clock begins shortly before that.

use super::attack::{Attack, Cause, During, Start};
use super::bench::Bench;
use super::proof::{Held, Proof};
use super::stand::Stand;
use crate::Watch;
use nihilo_ir::*;
use nihilo_lang::Project;
use nihilo_native::firmware::clock_from;
use nihilo_native::{Firmware, build_firmware, build_with};
use std::sync::atomic::AtomicBool;

/// Far from both ends, and the microseconds begin at 0. What a device does not do from here on it does not do
/// because its program takes 0 for the start, and not because the clock begins anew.
const FAR_MS: u32 = 1 << 30;

/// The same device with a clock that begins anew in the middle of the scenario.
pub struct Wrapped {
    firmware: Vec<Firmware>,
    far: Vec<Firmware>,
    /// Of the first, for whoever keeps what an attack has shown.
    pub hash: String,
}

/// `None` if no firmware has the clock of `hal.h` in it.
pub fn wrapped(p: &Project, d: &Design, firmware: &[Firmware], sc: &Scenario) -> Result<Option<Wrapped>, Diags> {
    let from = |ms| build_firmware(p, &clock_from(d, ms));
    let made = from(((sc.duration * 500.0).round() as u32).max(1).wrapping_neg())?;
    if made.iter().zip(firmware).all(|(a, b)| a.sha256 == b.sha256) {
        return Ok(None);
    }
    let hash = made.iter().map(|f| f.sha256.as_str()).collect::<Vec<_>>().join(" ");
    Ok(Some(Wrapped { firmware: made, far: from(FAR_MS)?, hash }))
}

/// It takes the whole scenario, `seconds` long: only in the middle the clock begins anew.
pub fn attack(seconds: f64) -> Attack {
    let a = Attack::new("clock", "wrap", Cause::Clock).from(Start::Starting(0.0)).owes(During::Everything);
    // The scenario runs once, and nobody comes from another one.
    Attack { length: seconds, lasts: true, ..a }
}

impl Wrapped {
    /// `usual` is the device whose clock begins at 0.
    pub fn stand<'a>(&self, p: &Project, usual: &Stand, cancel: &'a AtomicBool, w: &mut Watch) -> Result<Stand<'a>, Diags> {
        let (d, nodes, chain) = (&usual.bench.d, usual.bench.nodes, usual.bench.chain);
        let stand = |firmware: &[Firmware], proof: Proof, w: &mut Watch| -> Result<Stand<'a>, Diags> {
            let image = build_with(p, d, firmware)?;
            Stand::told(Bench::new(d.clone(), image, nodes, chain, cancel), usual.feeds().to_vec(), proof, w)
        };
        w.say("watching the device long after its start");
        let far = stand(&self.far, usual.proof.clone(), w)?;
        let mut proof = usual.proof.clone();
        if let Some(seen) = far.learn(vec![usual.proof.clone()], &[], w)?.pop() {
            let less = |held: &mut Vec<Held>, seen: Vec<Held>| held.iter_mut().zip(seen).for_each(|(h, s)| *h = (*h).min(s));
            less(&mut proof.first, seen.first);
            less(&mut proof.again, seen.again);
            // Of what is broken from the start on another attack tells.
            let known = |text: &String| usual.proof.broken.iter().any(|(t, _)| t == text);
            proof.broken = seen.broken.into_iter().filter(|(text, _)| !known(text)).collect();
        }
        stand(&self.firmware, proof, w)
    }
}
