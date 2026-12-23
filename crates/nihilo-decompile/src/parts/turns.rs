//! Which way round a part stands whose pads look the same after a turn.

use super::Finder;
use crate::layers::side_name;
use crate::library::Library;
use crate::locate::Locator;
use crate::search::{Fit, placed, turn};
use nihilo_ir::{Diag, Diags, Layer, PartClass};

/// How the angles of a list are to be read on one side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Convention {
    sign: f64,
    offset: f64,
    /// Counted from the assembler's drawing of the part, not from that of the
    /// registry.
    drawing: bool,
}

impl Convention {
    fn listed(&self, rot: f64, drawing: f64) -> f64 {
        self.sign * rot + self.offset + if self.drawing { drawing } else { 0.0 }
    }
    /// The angle on the board of a part that has no drawing but the list's.
    pub fn rot(&self, listed: f64) -> f64 {
        (self.sign * (listed - self.offset)).rem_euclid(360.0)
    }

    /// The likely ones first.
    fn all(side: Layer) -> Vec<Convention> {
        let one = |sign, offset, drawing| Convention { sign, offset, drawing };
        let mut out = match side {
            Layer::Top => vec![one(1.0, 0.0, true), one(1.0, 0.0, false)],
            Layer::Bottom => vec![one(-1.0, 0.0, true), one(1.0, 180.0, false), one(-1.0, 0.0, false), one(1.0, 0.0, true)],
        };
        for drawing in [false, true] {
            for sign in [1.0, -1.0] {
                for offset in [0.0, 180.0, 90.0, 270.0] {
                    let c = one(sign, offset, drawing);
                    if !out.contains(&c) {
                        out.push(c);
                    }
                }
            }
        }
        out
    }
}

/// Angles that agree but for rounding.
fn same(a: f64, b: f64) -> bool {
    turn(a, b).abs() < 1.0
}

impl Finder<'_> {
    /// How the list counts, learned from the parts that can stand in one way only.
    /// The second value tells whether there were any.
    pub(super) fn convention(&self, library: &Library, side: Layer) -> (Convention, bool) {
        let mut seen: Vec<(Vec<f64>, f64, f64)> = Vec::new();
        for (part, poses) in self.parts.iter().zip(&self.poses) {
            let t = &library.types[part.ty];
            let Some(listed) = part.listed.and_then(|i| self.list[i].rot).filter(|_| part.fit.layer == side && t.own.is_none()) else {
                continue;
            };
            seen.push((poses.iter().map(|p| p.rot).collect(), t.source.cpl.map_or(0.0, |c| c.rot_deg), listed));
        }
        let score = |c: &Convention| {
            let fits = |s: &&(Vec<f64>, f64, f64)| s.0.iter().any(|rot| same(c.listed(*rot, s.1), s.2));
            // Parts that can be turned say little.
            seen.iter().filter(fits).map(|s| if s.0.len() == 1 { 100 } else { 1 }).sum::<usize>()
        };
        let all = Convention::all(side);
        // The first of equals.
        let best = all.iter().rev().max_by_key(|c| score(c)).copied().unwrap_or(all[0]);
        (best, score(&best) >= 100)
    }

    pub(super) fn turn(&mut self, library: &Library, notes: &mut Diags) {
        let silk = [0, 1].map(|s| self.board.layers.silk[s].as_ref().map(|i| Locator::new(&i.area())));
        let conventions = Layer::ALL.map(|side| self.convention(library, side));
        let mut assumed: [Vec<String>; 2] = Default::default();
        for n in 0..self.parts.len() {
            let part = &self.parts[n];
            let (side, side_index) = (part.fit.layer, part.fit.layer as usize);
            let poses = &self.poses[n];
            let t = &library.types[part.ty];
            let listed = part.listed.and_then(|i| self.list[i].rot);
            let (convention, learned) = conventions[side_index];
            let by_list = |f: &Fit| listed.is_some_and(|l| same(convention.listed(f.rot, t.source.cpl.map_or(0.0, |c| c.rot_deg)), l));
            if poses.len() == 1 {
                if t.own.is_none() && listed.is_some() && learned && !by_list(&poses[0]) {
                    let text = format!("the list turns {} by another angle than its pads show; the pads count", part.designator);
                    notes.push(Diag::note("D014", text).about(&part.designator));
                }
                continue;
            }
            let sensible: Vec<&Fit> = poses.iter().filter(|f| self.sensible(library, part.ty, part.footprint, f)).collect();
            let only = |found: Vec<&Fit>| if let [one] = found[..] { Some(one.clone()) } else { None };
            let marked = |f: &&Fit| {
                let dot = t.footprint(part.footprint).pin1_mark;
                dot.zip(silk[side_index].as_ref()).is_some_and(|(p, s)| s.find(placed(f.at, f.rot, f.layer, p)).is_some())
            };
            let told = self.by_numbers(library, n);
            let turned = only(poses.iter().filter(|f| by_list(f)).collect());
            let polar = !matches!(
                t.def.class,
                PartClass::Resistor | PartClass::Capacitor | PartClass::Inductor | PartClass::Switch | PartClass::TestPoint
            );
            let mut unsure = false;
            let chosen = if let Some(f) = told {
                f
            } else if let Some(f) = turned.clone().filter(|_| learned) {
                f
            } else if let Some(f) = only(poses.iter().filter(marked).collect()).or_else(|| only(sensible)) {
                f
            } else if let Some(f) = turned {
                if polar {
                    assumed[side_index].push(part.designator.clone());
                }
                f
            } else {
                unsure = polar;
                poses.iter().min_by(|a, b| a.rot.total_cmp(&b.rot)).unwrap_or(&poses[0]).clone()
            };
            if unsure {
                let text = format!(
                    "{} may stand another way round: its pads look the same after a turn, and nothing in the files tells",
                    part.designator
                );
                notes.push(
                    Diag::warning("D014", text)
                        .about(&part.designator)
                        .help("compare with the old board and correct the angle in the source"),
                );
            }
            self.parts[n].turnable = unsure;
            self.parts[n].fit = chosen;
        }
        for (names, side) in assumed.iter().zip(Layer::ALL).filter(|(n, _)| !n.is_empty()) {
            let text = format!(
                "no part on the {} shows how the list counts angles; the assembler's way was assumed for {}",
                side_name(side),
                names.join(", ")
            );
            notes.push(Diag::warning("D014", text).help("compare the direction of these parts with the old board"));
        }
    }

    /// The pose whose pads have the numbers that the files give them.
    fn by_numbers(&self, library: &Library, n: usize) -> Option<Fit> {
        let part = &self.parts[n];
        let f = library.types[part.ty].footprint(part.footprint);
        let agrees = |fit: &&Fit| {
            f.pads
                .iter()
                .zip(&fit.lands)
                .all(|(p, l)| l.is_none_or(|l| self.field.lands[l].label.pin.as_ref().is_some_and(|(num, _)| *num == p.num)))
        };
        let mut found = self.poses[n].iter().filter(agrees);
        let first = found.next()?;
        found.next().is_none().then(|| first.clone())
    }
}
