//! Currents that a run has shown, for nets of which the source says none.

use nihilo_ir::*;
use serde::{Deserialize, Serialize};

/// The most that one part puts into a net or takes from it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Most {
    pub net: NetId,
    pub part: PartId,
    pub amps: f64,
}

/// What runs have shown. Two digits of every number, rounded up, so that a run which differs a
/// little gives the same board.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    pub nets: Vec<(NetId, f64)>,
    pub most: Vec<Most>,
}

impl Shown {
    /// From `nihilo_physics::demands`. The larger of a run and of what the source states counts, and
    /// where it states something, any part may take all of it: somebody has thought about more than
    /// was simulated. Ground is an area anyway.
    pub fn by(d: &Design, demands: &[Demand]) -> Shown {
        let mut s = Shown::default();
        for x in demands.iter().filter(|x| x.net != d.ground) {
            let (amps_shown, said) = (amps(d, x.width_mm), d.nets[x.net].class.amps);
            if said.is_some_and(|said| said >= amps_shown) {
                continue;
            }
            s.nets.push((x.net, amps_shown));
            if said.is_some() {
                continue;
            }
            for (pin, width) in &x.pins {
                let amps = amps(d, *width);
                match s.most.iter_mut().find(|m| (m.net, m.part) == (x.net, pin.part)) {
                    Some(m) => m.amps += amps,
                    None => s.most.push(Most { net: x.net, part: pin.part, amps }),
                }
            }
        }
        s
    }

    /// The design as if the source had stated these currents.
    pub fn stated(&self, d: &Design) -> Design {
        let mut d = d.clone();
        self.nets.iter().for_each(|(net, amps)| d.nets[*net].class.amps = Some(*amps));
        d
    }
}

/// What a track of this width carries for good. A current of a second counts as the smaller one that
/// asks for as much copper.
fn amps(d: &Design, width_mm: f64) -> f64 {
    let exact = nihilo_physics::lasting_amps(d, width_mm);
    let digit = 10f64.powi(exact.log10().floor() as i32 - 1);
    // What a run measures is off by some millionths. Whole numbers over whole numbers print as what
    // they are.
    let steps = (exact / digit - 1e-3).ceil();
    if digit < 1.0 { steps / (1.0 / digit).round() } else { steps * digit }
}
