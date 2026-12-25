//! Currents that a run has shown, for nets of which the source says none.

use nihilo_ir::math::Exact as _;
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

/// The most that goes from a net through a part: what its pins are made for (`max`), and what the
/// runs have shown if they tell of this net.
pub fn takes(d: &Design, most: &[Most], net: NetId, part: PartId) -> f64 {
    let pins = d.def(part).pins.iter().zip(&d.parts[part].pins).filter(|(_, n)| **n == Some(net));
    let made_for = pins.map(|(pin, _)| pin.max_amps.unwrap_or(f64::INFINITY)).sum::<f64>();
    let shown = || most.iter().find(|m| (m.net, m.part) == (net, part)).map_or(0.0, |m| m.amps);
    if most.iter().any(|m| m.net == net) { made_for.min(shown()) } else { made_for }
}

/// What a track of this width carries for good. A current of a second counts as the smaller one that
/// asks for as much copper.
fn amps(d: &Design, width_mm: f64) -> f64 {
    let exact = nihilo_physics::lasting_amps(d, width_mm);
    let digit = 10f64.powi_(exact.log10_().floor() as i32 - 1);
    // What a run measures is off by some millionths. Whole numbers over whole numbers print as what
    // they are.
    let steps = (exact / digit - 1e-3).ceil();
    if digit < 1.0 { steps / (1.0 / digit).round() } else { steps * digit }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    #[test]
    fn a_part_takes_what_it_is_made_for_and_what_was_seen() {
        let mut project = Project::detached();
        let source = "use passive\ndevice Two { net GND ground\n net A\n A -- a: Res(1k) -- GND\n A -- b: Res(1k) -- GND\n\
                      board { size 30mm x 30mm; test-points none } }";
        project.overlay.insert("hw/main.nhl".into(), source.into());
        let mut d = compile(&project).design.unwrap();
        let [a, b] = ["a", "b"].map(|p| d.part_by_path(p).unwrap());
        let net = d.net_by_name("A").unwrap();
        assert_eq!(takes(&d, &[], net, a), f64::INFINITY);
        let def = d.parts[a].def;
        d.defs[def].pins.iter_mut().for_each(|p| p.max_amps = Some(3.0));
        assert_eq!(takes(&d, &[], net, a), 3.0);
        // Of what the runs tell of this net, a part that they do not name takes nothing.
        let most = |amps| [Most { net, part: a, amps }];
        assert_eq!([2.0, 5.0].map(|x| takes(&d, &most(x), net, a)), [2.0, 3.0]);
        assert_eq!(takes(&d, &most(2.0), net, b), 0.0);
        assert_eq!(takes(&d, &most(2.0), d.ground, b), 3.0);
    }
}
