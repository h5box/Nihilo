//! Which way round a part stands whose pads look the same after a turn.

use super::{Finder, own};
use crate::lands::Land;
use crate::layers::side_name;
use crate::library::Library;
use crate::locate::Ink;
use crate::search::{Fit, placed, turn};
use nihilo_ir::{Diag, Diags, Footprint, Layer, Pad, PartClass, SilkLine};
use std::collections::BTreeMap;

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
        self.placed(listed, 0.0)
    }
    /// The angle on the board that the list means.
    fn placed(&self, listed: f64, drawing: f64) -> f64 {
        (self.sign * (listed - self.offset - if self.drawing { drawing } else { 0.0 })).rem_euclid(360.0)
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
            // A pad by itself has no angle.
            if part.fit.lands.len() < 2 {
                continue;
            }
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
        let silk = [0, 1].map(|s| self.board.layers.silk[s].as_ref().map(Ink::new));
        for n in 0..self.parts.len() {
            self.settle_side(library, n, &silk, notes);
        }
        let conventions = Layer::ALL.map(|side| self.convention(library, side));
        let mut assumed: [Vec<String>; 2] = Default::default();
        let sizes = Sizes::new(self.field.lands);
        for n in 0..self.parts.len() {
            let part = &self.parts[n];
            let side = part.fit.layer as usize;
            let t = &library.types[part.ty];
            let (convention, learned) = conventions[side];
            let listed = part.listed.and_then(|i| self.list[i].rot);
            let drawing = t.source.cpl.map_or(0.0, |c| c.rot_deg);
            let by_list = |f: &Fit| listed.is_some_and(|l| same(convention.listed(f.rot, drawing), l));
            let pattern = t.footprint(part.footprint);
            // The list knows the angle better than two pads a millimetre apart.
            let exact = |f: Fit| match listed.map(|l| convention.placed(l, drawing)) {
                Some(rot) if learned && t.own.is_none() && turn(f.rot, rot).abs() < 0.3 => f.turned_to(rot, pattern),
                _ => f,
            };
            let mut poses = self.poses[n].clone();
            if poses.len() == 1 {
                if t.own.is_none() && listed.is_some() && learned && pattern.pads.len() > 1 && !by_list(&poses[0]) {
                    let text = format!("the list turns {} by another angle than its pads show; the pads count", part.designator);
                    notes.push(Diag::note("D014", text).about(&part.designator));
                }
                self.parts[n].fit = exact(poses.swap_remove(0));
                continue;
            }
            let marked = |f: &Fit| {
                let at = |p| silk[side].as_ref().is_some_and(|s| s.is_at(placed(f.at, f.rot, f.layer, p)));
                pattern.pin1_mark.is_some_and(at)
            };
            // What is certain comes first.
            narrow(&mut poses, |f| self.numbered(pattern, f));
            narrow(&mut poses, |f| learned && by_list(f));
            narrow(&mut poses, marked);
            narrow(&mut poses, |f| self.sensible(library, part.ty, part.footprint, f));
            let polar = !matches!(
                t.def.class,
                PartClass::Resistor
                    | PartClass::Capacitor
                    | PartClass::Inductor
                    | PartClass::Fuse
                    | PartClass::Switch
                    | PartClass::TestPoint
            );
            if narrow(&mut poses, by_list) && polar {
                assumed[side].push(part.designator.clone());
            }
            if !polar {
                poses.sort_by_key(|f| sizes.is_uphill(f, self.field.lands));
            }
            let unsure = polar && poses.len() > 1;
            if unsure {
                let name = self.called(n);
                let text =
                    format!("{name} may stand another way round: its pads look the same after a turn, and nothing in the files tells");
                let help = "compare with the old board and correct the angle in the source";
                notes.push(Diag::warning("D014", text).about(&name).help(help));
            }
            poses.sort_by(|a, b| a.rot.total_cmp(&b.rot));
            let chosen = exact(poses.swap_remove(0));
            self.parts[n].turnable = unsure;
            self.parts[n].fit = chosen;
        }
        for (names, side) in assumed.iter().zip(Layer::ALL).filter(|(n, _)| !n.is_empty()) {
            let text = format!(
                "no part on the {} shows how the list counts angles; the assembler's way was assumed for {}",
                side_name(side),
                super::some(names)
            );
            notes.push(Diag::warning("D014", text).help("compare the direction of these parts with the old board"));
        }
    }

    /// Plated holes look the same from both sides. The list tells on which one the
    /// part is, else its drawing on the silkscreen.
    fn settle_side(&mut self, library: &Library, n: usize, silk: &[Option<Ink>; 2], notes: &mut Diags) {
        let part = &self.parts[n];
        let told = part.listed.and_then(|i| self.list[i].side);
        let has = |side: Layer| self.poses[n].iter().any(|f| f.layer == side);
        if !(has(Layer::Top) && has(Layer::Bottom)) {
            if let Some(side) = told.filter(|s| !has(*s)) {
                let text = format!(
                    "the list puts {} on the {}, but its pads are on the {}; the pads count",
                    part.designator,
                    side_name(side),
                    side_name(part.fit.layer)
                );
                notes.push(Diag::warning("D015", text).about(&part.designator));
            }
            return;
        }
        let pattern = library.types[part.ty].footprint(part.footprint);
        let drawn = |side: Layer| {
            let poses = self.poses[n].iter().filter(|f| f.layer == side);
            poses.map(|f| covered(&pattern.silk, f, silk[side as usize].as_ref())).fold(0.0, f64::max)
        };
        let (top, bottom) = (drawn(Layer::Top), drawn(Layer::Bottom));
        let seen = ((top - bottom).abs() > 0.3).then_some(if top > bottom { Layer::Top } else { Layer::Bottom });
        let side = told.or(seen);
        if side.is_none() {
            let name = self.called(n);
            let text = format!(
                "nothing in the files tells on which side {name} stands; plated holes look the same from both. The top was assumed"
            );
            notes.push(Diag::warning("D014", text).about(&name).help("compare with the old board"));
            self.parts[n].side_assumed = true;
        }
        self.poses[n].retain(|f| f.layer == side.unwrap_or(Layer::Top));
        self.parts[n].fit = self.poses[n][0].clone();
    }

    /// Designator of a part, or where it stands.
    pub(super) fn called(&self, n: usize) -> String {
        let part = &self.parts[n];
        if part.designator.is_empty() { format!("the part at {}", self.shown(part.fit.at)) } else { part.designator.clone() }
    }

    /// Whether the pads have the numbers that the files give them, if any.
    pub(super) fn numbered(&self, pattern: &Footprint, fit: &Fit) -> bool {
        let same = |p: &Pad, l: usize| own::number(&self.field.lands[l]).is_none_or(|n| n == p.num);
        pattern.pads.iter().zip(&fit.lands).all(|(p, l)| l.is_none_or(|l| same(p, l)))
    }
}

/// How many pads each net has.
struct Sizes {
    pads: BTreeMap<usize, usize>,
    /// The net with the most, nearly always the ground.
    largest: Option<usize>,
}

impl Sizes {
    fn new(lands: &[Land]) -> Sizes {
        let mut pads = BTreeMap::new();
        for net in lands.iter().filter_map(|l| l.net) {
            *pads.entry(net).or_insert(0) += 1;
        }
        let largest = pads.iter().rev().max_by_key(|(_, count)| **count).map(|(net, _)| *net);
        Sizes { pads, largest }
    }

    /// Whether somebody would write a part with two pads the other way round, if that
    /// makes no difference: from a supply to what it feeds, and to ground last.
    fn is_uphill(&self, fit: &Fit, lands: &[Land]) -> bool {
        let nets: Vec<Option<usize>> = fit.lands.iter().flatten().map(|l| lands[*l].net).collect();
        let [Some(first), Some(last)] = nets[..] else { return false };
        Some(first) == self.largest || Some(last) != self.largest && self.pads[&first] < self.pads[&last]
    }
}

/// Keeps the poses for which something holds, if it holds for some and not for
/// others. True if that left fewer.
fn narrow(poses: &mut Vec<Fit>, holds: impl Fn(&Fit) -> bool) -> bool {
    let left: Vec<Fit> = poses.iter().filter(|f| holds(f)).cloned().collect();
    let tells = !left.is_empty() && left.len() < poses.len();
    if tells {
        *poses = left;
    }
    tells
}

/// The share of a pattern's drawing that is on the silkscreen.
fn covered(lines: &[SilkLine], fit: &Fit, silk: Option<&Ink>) -> f64 {
    let Some(silk) = silk else { return 0.0 };
    let mut count = [0, 0];
    for l in lines {
        let steps = (crate::geometry::distance(l.from, l.to) / 0.2).ceil().max(1.0);
        for k in 0..=steps as usize {
            let t = k as f64 / steps;
            let p = (l.from.0 + t * (l.to.0 - l.from.0), l.from.1 + t * (l.to.1 - l.from.1));
            count[usize::from(silk.is_at(placed(fit.at, fit.rot, fit.layer, p)))] += 1;
        }
    }
    count[1] as f64 / (count[0] + count[1]).max(1) as f64
}
