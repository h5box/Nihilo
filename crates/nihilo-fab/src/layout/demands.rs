//! Currents that a run has shown, for nets of which the source says none.

use nihilo_geom::classes;
use nihilo_ir::*;

/// The most that one part puts into a net or takes from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Most {
    pub net: NetId,
    pub part: PartId,
    pub amps: f64,
}

/// What runs have shown. Two digits of every number, rounded up, so that a run which differs a
/// little gives the same board.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub nets: Vec<(NetId, f64)>,
    pub most: Vec<Most>,
}

impl Shown {
    /// From `nihilo_physics::demands`. What the source states counts instead of a run: somebody
    /// has thought about more than was simulated. Ground is an area anyway.
    pub fn by(d: &Design, demands: &[Demand]) -> Shown {
        let mut s = Shown::default();
        for x in demands.iter().filter(|x| x.net != d.ground && d.nets[x.net].class.amps.is_none()) {
            s.nets.push((x.net, amps(&d.board, x.width_mm)));
            for (pin, width) in &x.pins {
                let amps = amps(&d.board, *width);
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
fn amps(board: &BoardSpec, width_mm: f64) -> f64 {
    let exact = classes::amps_for(board, Copper::TOP, width_mm);
    let digit = 10f64.powi(exact.log10().floor() as i32 - 1);
    // Whole numbers over whole numbers print as what they are.
    let steps = (exact / digit - 1e-9).ceil();
    if digit < 1.0 { steps / (1.0 / digit).round() } else { steps * digit }
}
