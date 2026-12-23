//! Pads of parts that the registry does not know: those the files name, those
//! around a place on the list, and what is left in the end.

use super::own::{self, Frame, draw, frame};
use super::{Finder, Part};
use crate::geometry::distance;
use crate::lands::Land;
use crate::library::Library;
use crate::search::{Fit, SAME, Slack, middle, turn};
use crate::tables::Listed;
use nihilo_geom::{Point, Rect};
use nihilo_ir::{Diag, Diags, Footprint, Layer, PadKind, PartClass, sin_cos_deg};
use std::collections::BTreeMap;

/// Pads of a part are not further from its place than this.
const REACH_MM: f64 = 45.0;
/// Unplated holes this close to the pads of a part guide it.
const PEG_MM: f64 = 1.5;
/// Larger holes are for screws.
const LARGEST_PEG_MM: f64 = 2.0;

impl Finder<'_> {
    pub(super) fn claimed(&mut self, library: &mut Library, notes: &mut Diags) {
        for i in 0..self.list.len() {
            if self.done(i) {
                continue;
            }
            let Some(lands) = self.named.get(&self.list[i].designator) else { continue };
            let lands: Vec<usize> = lands.iter().copied().filter(|l| self.owner[*l].is_none()).collect();
            // What nobody placed may still be a pattern of the registry.
            if lands.is_empty() || self.places[i].is_none() && self.list[i].value.is_empty() && self.pattern_waits(library, &lands) {
                continue;
            }
            self.own(library, i, &lands);
        }
        self.guessed(library, notes);
    }

    /// Whether pads without anything written about them are for [`Finder::patterns`].
    fn pattern_waits(&self, library: &Library, lands: &[usize]) -> bool {
        let of_size = |f: &&Footprint| f.pads.iter().filter(|p| p.kind != PadKind::Npth).count() == lands.len();
        library
            .types
            .iter()
            .filter(|t| t.own.is_none() && t.rows.is_empty())
            .flat_map(|t| &t.def.footprints)
            .filter(of_size)
            .any(|f| !self.field.fits(f, SAME, None, &|l| lands.contains(&l)).is_empty())
    }

    /// Gives pads to a listed part, with a type of the project's own.
    fn own(&mut self, library: &mut Library, i: usize, lands: &[usize]) {
        let l = self.list[i].clone();
        let on: Vec<&Land> = lands.iter().map(|l| &self.field.lands[*l]).collect();
        let side = on.iter().find(|l| l.hole.is_none()).map_or(l.side.unwrap_or(Layer::Top), |l| l.layer);
        let (convention, _) = self.convention(library, side);
        let rot = l.rot.map(|r| convention.rot(r));
        let around = Rect::around(on.iter().map(|l| l.at)).map(|r| r.grown(3.0));
        let place = self.places[i].filter(|p| around.is_some_and(|r| r.min.0 <= p.0 && p.0 <= r.max.0 && r.min.1 <= p.1 && p.1 <= r.max.1));
        let mut frame = frame(&on, place, rot);
        frame.layer = side;
        let fitted = !l.absent;
        let class = own::class(&l.designator);
        let row = own::row(&l, class);
        let series = fitted && row.cells.contains_key("value");
        // The same drawing with the same electrical side has a type already.
        for (ty, t) in library.types.iter().enumerate() {
            let Some(o) = &t.own else { continue };
            let same = if series { o.series && t.def.class == class } else { !o.series && o.fitted == fitted && alike(&o.listed, &l) };
            if !same {
                continue;
            }
            let mut poses = self.field.fits(t.footprint(0), SAME, None, &|x| lands.contains(&x));
            poses.retain(|f| f.layer == frame.layer && f.lands.iter().flatten().count() == lands.len());
            poses.sort_by(|a, b| turn(a.rot, frame.rot).abs().total_cmp(&turn(b.rot, frame.rot).abs()));
            if poses.is_empty() {
                continue;
            }
            let row = series.then(|| add_row(&mut library.types[ty].rows, row.clone()));
            let part = self.part(i, ty, row, &poses[0]);
            // Its own drawing is measured by the angle of the list.
            let poses = if rot.is_some() && turn(poses[0].rot, frame.rot).abs() < 1.0 { vec![poses[0].clone()] } else { poses };
            self.add(part, poses);
            return;
        }
        let pegs = self.pegs(&on);
        let bare: Vec<_> = pegs.iter().map(|h| &self.board.holes[*h]).collect();
        let name = if l.footprint.is_empty() { format!("{}-pads", lands.len()) } else { l.footprint.clone() };
        let drawing = draw(&name, &on, &bare, &self.board.holes, &frame);
        let mut new = own::new(library, drawing, &l, class, fitted, series);
        if series {
            new.rows.push(row);
        }
        library.types.push(new);
        let ty = library.types.len() - 1;
        let fit = self.fit_of(library.types[ty].footprint(0), lands, pegs, &frame);
        let part = self.part(i, ty, series.then_some(0), &fit);
        self.add(part, vec![fit]);
    }

    fn part(&self, i: usize, ty: usize, row: Option<usize>, fit: &Fit) -> Part {
        Part {
            designator: self.list[i].designator.clone(),
            listed: Some(i),
            ty,
            footprint: 0,
            rows: row.into_iter().collect(),
            fit: fit.clone(),
            certain: true,
            turnable: false,
            side_assumed: false,
            by_pads: false,
        }
    }

    /// The pads in the order of the pattern that was drawn from them.
    fn fit_of(&self, f: &Footprint, lands: &[usize], pegs: Vec<usize>, frame: &Frame) -> Fit {
        let mut left = lands.to_vec();
        let nearest = |p: &nihilo_ir::Pad, left: &mut Vec<usize>| {
            let at = crate::search::placed(frame.at, frame.rot, frame.layer, (p.x, p.y));
            let far = |l: &usize| distance(self.field.lands[*l].at, at);
            let k = (0..left.len()).min_by(|a, b| far(&left[*a]).total_cmp(&far(&left[*b])))?;
            Some(left.swap_remove(k))
        };
        let lands = f.pads.iter().map(|p| if p.kind == PadKind::Npth { None } else { nearest(p, &mut left) }).collect();
        Fit { at: frame.at, rot: frame.rot, layer: frame.layer, lands, holes: pegs, off: 0.0 }
    }

    /// Unplated holes between the pads of a part or close to them.
    fn pegs(&self, lands: &[&Land]) -> Vec<usize> {
        let Some(r) = Rect::around(lands.iter().map(|l| l.at)) else { return Vec::new() };
        if lands.len() < 2 {
            return Vec::new();
        }
        let r = r.grown(PEG_MM);
        let holds = |p: Point| r.min.0 <= p.0 && p.0 <= r.max.0 && r.min.1 <= p.1 && p.1 <= r.max.1;
        let holes = self.board.holes.iter().enumerate();
        let own = holes.filter(|(i, h)| !self.hole_used[*i] && h.diameter <= LARGEST_PEG_MM && self.is_bare(*i) && holds(middle(h)));
        own.map(|(i, _)| i).collect()
    }

    /// A hole without plating.
    pub(super) fn is_bare(&self, hole: usize) -> bool {
        let h = &self.board.holes[hole];
        h.plated == Some(false)
            || h.plated.is_none() && !self.board.lands.vias.contains(&hole) && !self.field.lands.iter().any(|l| l.hole == Some(hole))
    }

    /// Parts whose pads only the list helps to find: they lie around the place it
    /// gives.
    fn guessed(&mut self, library: &mut Library, notes: &mut Diags) {
        let mut groups: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
        for (i, l) in self.list.iter().enumerate() {
            if !self.done(i) && self.places[i].is_some() && !self.named.contains_key(&l.designator) {
                let kind: String = l.designator.chars().take_while(char::is_ascii_alphabetic).collect();
                groups.entry((l.footprint.clone(), kind)).or_default().push(i);
            }
        }
        let mut groups: Vec<Vec<usize>> = groups.into_values().collect();
        while !groups.is_empty() {
            // What fits most parts and is small is the safest; it narrows the choice
            // for the others.
            let offers: Vec<Option<(f64, Vec<(usize, Vec<usize>)>)>> = groups.iter().map(|g| self.guess(g)).collect();
            let best = (0..offers.len()).filter(|k| offers[*k].is_some()).min_by(|a, b| {
                let cost = |k: &usize| offers[*k].as_ref().map_or(f64::MAX, |o| o.0);
                cost(a).total_cmp(&cost(b))
            });
            let Some(best) = best else { break };
            let group = groups.remove(best);
            let Some((_, claims)) = offers.into_iter().nth(best).flatten() else { break };
            let mut left = group;
            for (i, lands) in claims {
                if lands.iter().all(|l| self.owner[*l].is_none()) {
                    self.own(library, i, &lands);
                    left.retain(|k| *k != i);
                }
            }
            if !left.is_empty() {
                groups.push(left);
            }
        }
        let guessed: Vec<&str> = self
            .parts
            .iter()
            .filter(|p| library.types[p.ty].own.is_some() && !self.named.contains_key(&p.designator))
            .map(|p| p.designator.as_str())
            .collect();
        if !guessed.is_empty() {
            let text = format!(
                "the files do not say which pads belong together; those around the listed places were taken for {}",
                some(&guessed)
            );
            notes.push(Diag::note("D016", text).help("Gerber files with X2 attributes would tell"));
        }
    }

    /// Pads for as many parts with the same footprint as possible, and what
    /// speaks against them.
    fn guess(&self, group: &[usize]) -> Option<(f64, Vec<(usize, Vec<usize>)>)> {
        let count = pads_of(&self.list[group[0]]);
        let mut best: Option<(f64, Vec<(usize, Vec<usize>)>)> = None;
        for i in group.iter().take(4) {
            for (cost, lands) in self.boxes(*i, count).into_iter().take(6) {
                let on: Vec<&Land> = lands.iter().map(|l| &self.field.lands[*l]).collect();
                let at = self.places[*i];
                let frame = frame(&on, at, None);
                let pattern = draw("", &on, &[], &self.board.holes, &frame).footprint;
                let mut claims = vec![(*i, lands.clone())];
                let mut taken = lands.clone();
                for other in group.iter().filter(|o| *o != i) {
                    let Some(p) = self.places[*other] else { continue };
                    let free = |l: usize| self.owner[l].is_none() && !taken.contains(&l);
                    let fits = self.field.fits(&pattern, Slack { place: 0.05, shape: 0.06 }, Some((p, REACH_MM)), &free);
                    if let Some(f) = fits.into_iter().find(|f| distance(f.at, p) < 0.1) {
                        taken.extend(f.ground());
                        claims.push((*other, f.ground()));
                    }
                }
                let cost = cost + 1000.0 * (1.0 - claims.len() as f64 / group.len() as f64);
                if best.as_ref().is_none_or(|b| cost < b.0) {
                    best = Some((cost, claims));
                }
            }
        }
        best
    }

    /// Free pads in rectangles around a listed place, or with a corner there; the
    /// best first.
    fn boxes(&self, i: usize, count: Option<usize>) -> Vec<(f64, Vec<usize>)> {
        let (Some(at), l) = (self.places[i], &self.list[i]) else { return Vec::new() };
        let side = l.side.unwrap_or(Layer::Top);
        let on_side = |l: &usize| self.field.lands[*l].hole.is_some() || self.field.lands[*l].layer == side;
        let mut near: Vec<usize> = self.field.near(at, REACH_MM).into_iter().filter(|l| self.owner[*l].is_none() && on_side(l)).collect();
        near.sort_by(|a, b| distance(self.field.lands[*a].at, at).total_cmp(&distance(self.field.lands[*b].at, at)));
        near.truncate(120);
        let (s, c) = sin_cos_deg(l.rot.unwrap_or(0.0));
        // The direction of the list, without knowing how it counts: quarters are
        // tried, and both signs give the same rectangle.
        let points: Vec<Point> = near
            .iter()
            .map(|l| {
                let p = self.field.lands[*l].at;
                let d = (p.0 - at.0, p.1 - at.1);
                (c * d.0 + s * d.1, c * d.1 - s * d.0)
            })
            .collect();
        let mut out: Vec<(f64, Vec<usize>)> = Vec::new();
        const EDGE: f64 = 0.05;
        // Quadrants that a rectangle reaches into: all, or one or two of them.
        for (xs, ys) in [
            ((-1.0, 1.0), (-1.0, 1.0)),
            ((0.0, 1.0), (-1.0, 0.0)),
            ((0.0, 1.0), (0.0, 1.0)),
            ((-1.0, 0.0), (-1.0, 0.0)),
            ((-1.0, 0.0), (0.0, 1.0)),
        ] {
            let within = |p: &Point, w: f64, h: f64| {
                p.0 >= xs.0 * w - EDGE && p.0 <= xs.1 * w + EDGE && p.1 >= ys.0 * h - EDGE && p.1 <= ys.1 * h + EDGE
            };
            let centred = xs.0 < 0.0 && xs.1 > 0.0;
            // A part that is placed by its corner has a pad there.
            if !centred && !points.iter().any(|p| p.0.hypot(p.1) < 0.1) {
                continue;
            }
            let sizes = |of: fn(&Point) -> f64| {
                let mut v: Vec<f64> = points.iter().map(|p| of(p).abs()).chain([0.0]).collect();
                v.sort_by(f64::total_cmp);
                v.dedup_by(|a, b| (*a - *b).abs() < EDGE);
                v.truncate(40);
                v
            };
            for w in sizes(|p| p.0) {
                for h in sizes(|p| p.1) {
                    let inside: Vec<usize> = (0..points.len()).filter(|k| within(&points[*k], w, h)).collect();
                    if inside.is_empty() || count.is_some_and(|n| n != inside.len()) || count.is_none() && inside.len() > 100 {
                        continue;
                    }
                    let lone = inside.len() == 1 && count != Some(1);
                    if lone {
                        continue;
                    }
                    let cost = self.unlikely(&inside, &points, &near, (w, h), centred);
                    let mut lands: Vec<usize> = inside.iter().map(|k| near[*k]).collect();
                    lands.sort_unstable();
                    if !out.iter().any(|(_, l)| *l == lands) {
                        out.push((cost, lands));
                    }
                }
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        out
    }

    /// What speaks against pads belonging to one part: a large area, pads of many
    /// kinds, no symmetry.
    fn unlikely(&self, inside: &[usize], points: &[Point], near: &[usize], size: (f64, f64), centred: bool) -> f64 {
        let land = |k: &usize| &self.field.lands[near[*k]];
        let like = |a: &Land, b: &Land| {
            let sorted = |l: &Land| (l.form.w.min(l.form.h), l.form.w.max(l.form.h));
            a.hole.is_some() == b.hole.is_some() && distance(sorted(a), sorted(b)) < 0.1
        };
        let mut kinds: Vec<&usize> = Vec::new();
        for k in inside {
            if !kinds.iter().any(|o| like(land(o), land(k))) {
                kinds.push(k);
            }
        }
        // Pads come in pairs, mirrored in one of the axes.
        let mirrored = |sx: f64, sy: f64| {
            let alone = |k: &&usize| {
                let p = points[**k];
                !inside.iter().any(|o| distance(points[*o], (sx * p.0, sy * p.1)) < 0.1 && like(land(o), land(k)))
            };
            inside.iter().filter(alone).count() as f64 / inside.len() as f64
        };
        let odd = if centred { mirrored(-1.0, 1.0).min(mirrored(1.0, -1.0)).min(mirrored(-1.0, -1.0)) } else { 0.2 };
        // The bounding box of the pads should be the rectangle, not much smaller.
        let own = Rect::around(inside.iter().map(|k| points[*k])).unwrap_or(Rect { min: (0.0, 0.0), max: (0.0, 0.0) });
        let spare = if centred {
            let off = |lo: f64, hi: f64| (lo + hi).abs() / 2.0;
            off(own.min.0, own.max.0) + off(own.min.1, own.max.1)
        } else {
            0.0
        };
        let reach = size.0.hypot(size.1);
        reach + 20.0 * odd + 4.0 * (kinds.len() - 1) as f64 + 10.0 * spare.min(2.0)
    }

    /// Pads that belong to nothing known become parts too: they are on the board and
    /// have a net.
    pub(super) fn rest(&mut self, library: &mut Library, notes: &mut Diags) {
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut group_of: BTreeMap<usize, usize> = BTreeMap::new();
        let free: Vec<usize> = (0..self.field.lands.len()).filter(|l| self.owner[*l].is_none()).collect();
        for l in &free {
            if group_of.contains_key(l) {
                continue;
            }
            let g = groups.len();
            groups.push(vec![*l]);
            group_of.insert(*l, g);
            let mut k = 0;
            while k < groups[g].len() {
                let a = &self.field.lands[groups[g][k]];
                for o in self.field.near(a.at, 8.0) {
                    let b = &self.field.lands[o];
                    if self.owner[o].is_none() && !group_of.contains_key(&o) && neighbours(a, b) {
                        group_of.insert(o, g);
                        groups[g].push(o);
                    }
                }
                k += 1;
            }
        }
        for mut lands in groups {
            lands.sort_unstable();
            let name = self.field.lands[lands[0]].label.part.clone().unwrap_or_default();
            let i = match self.list.iter().position(|l| !name.is_empty() && l.designator == name) {
                Some(i) if !self.done(i) => i,
                _ => {
                    self.list.push(Listed::default());
                    self.places.push(None);
                    self.list.len() - 1
                }
            };
            self.own(library, i, &lands);
            let part = self.parts.last_mut().expect("just added");
            part.certain = false;
            let (at, side, count) = (part.fit.at, part.fit.layer, lands.len());
            let what = if count == 1 { "a pad".to_string() } else { format!("{count} pads") };
            let text = format!("{what} at {} on the {} belong to no part on the lists", self.shown(at), crate::layers::side_name(side));
            notes.push(Diag::note("D011", text));
        }
    }
}

/// Whether two pads that nobody knows look like one part.
fn neighbours(a: &Land, b: &Land) -> bool {
    if a.label.part.is_some() || b.label.part.is_some() {
        return a.label.part == b.label.part;
    }
    let size = |l: &Land| (l.form.w.min(l.form.h), l.form.w.max(l.form.h));
    let like = distance(size(a), size(b)) < 0.1;
    if a.hole.is_some() != b.hole.is_some() || !like || a.hole.is_none() && a.layer != b.layer {
        return false;
    }
    // Rows of pins; pads of small parts; round pads by themselves are for needles.
    let d = distance(a.at, b.at);
    if a.hole.is_some() { d < 2.8 } else { d < size(a).1.max(0.8) * 2.2 && a.form.shape != nihilo_ir::PadShape::Circle }
}

/// Two lines that mean the same thing.
fn alike(a: &Listed, b: &Listed) -> bool {
    let class = |l: &Listed| own::class(&l.designator);
    if a.lcsc.is_empty() && a.mpn.is_empty() && a.value.is_empty() {
        return false;
    }
    a.lcsc == b.lcsc && a.mpn == b.mpn && a.value == b.value && class(a) == class(b)
}

fn add_row(rows: &mut Vec<crate::library::Row>, row: crate::library::Row) -> usize {
    match rows.iter().position(|r| r.cells == row.cells) {
        Some(i) => i,
        None => {
            rows.push(row);
            rows.len() - 1
        }
    }
}

/// `R1, R2, R3 and 12 more`
pub fn some<S: AsRef<str>>(names: &[S]) -> String {
    let mut names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
    names.sort_by_key(|n| nihilo_ir::natural(n));
    match names.len() {
        n if n > 8 => format!("{} and {} more", names[..6].join(", "), n - 6),
        _ => names.join(", "),
    }
}

/// How many pads the name of a footprint promises: `SOIC-8`, `R_0603`, `SOT-23-5`,
/// `PinHeader_2x05`. None where it does not say.
fn pads_of(l: &Listed) -> Option<usize> {
    let name = l.footprint.to_ascii_uppercase();
    let number = |s: &str| s.chars().take_while(char::is_ascii_digit).collect::<String>().parse::<usize>().ok();
    // 2x05, 1X4
    let bytes = name.as_bytes();
    for (i, _) in name.match_indices('X') {
        let before: String = name[..i].chars().rev().take_while(char::is_ascii_digit).collect::<String>().chars().rev().collect();
        let after = &name[i + 1..];
        let digits = after.chars().take_while(char::is_ascii_digit).count();
        let decimal = bytes.get(i + 1 + digits) == Some(&b'.') || name[..i - before.len()].ends_with('.');
        if let (Ok(rows @ 1..=3), Some(n @ 1..=80)) = (before.parse::<usize>(), number(after))
            && !decimal
            && !name[..i - before.len()].ends_with(|c: char| c.is_ascii_alphanumeric())
        {
            return Some(rows * n);
        }
    }
    const PACKAGES: [&str; 24] = [
        "TSSOP-", "SOIC-", "SSOP-", "MSOP-", "VSSOP-", "HTSSOP-", "QSOP-", "LQFP-", "TQFP-", "QFP-", "PQFP-", "DIP-", "SOP-", "SO-",
        "PDIP-", "SOJ-", "TSOP-", "PLCC-", "SOT-23-", "SOT-353-", "SOT-363-", "SC-70-", "TO-220-", "TO-92-",
    ];
    for p in PACKAGES {
        if let Some(i) = name.find(p)
            && let Some(n) = number(&name[i + p.len()..])
        {
            // A thermal pad has a number of its own.
            return Some(n + usize::from(name[i + p.len()..].contains("-1EP")));
        }
    }
    if name.contains("SOT-23") || name.contains("SOT23") || name.contains("SOT-323") || name.contains("SC-70") {
        return Some(3);
    }
    if name.contains("SOT-223") {
        return Some(4);
    }
    let class = own::class(&l.designator);
    let sizes = crate::values::size_code(&l.footprint).is_some();
    let two = sizes || ["SOD-", "SOD1", "DO-", "SMA", "SMB", "SMC", "MELF"].iter().any(|p| name.contains(p));
    match class {
        PartClass::Resistor | PartClass::Capacitor | PartClass::Inductor | PartClass::Diode | PartClass::Led => Some(2),
        PartClass::TestPoint => Some(1),
        PartClass::Transistor => Some(3),
        _ if two => Some(2),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_promise_pads() {
        let n = |designator: &str, footprint: &str| {
            pads_of(&Listed { designator: designator.into(), footprint: footprint.into(), ..Default::default() })
        };
        assert_eq!(n("U1", "SOIC-8_3.9x4.9mm_P1.27mm"), Some(8));
        assert_eq!(n("U1", "TSSOP-20_4.4x6.5mm_P0.65mm"), Some(20));
        assert_eq!(n("U1", "HTSSOP-16-1EP_4.4x5mm_P0.65mm_EP3.4x5mm"), Some(17));
        assert_eq!(n("J1", "PinHeader_2x05_P2.54mm_Vertical"), Some(10));
        assert_eq!(n("J1", "PinHeader_1x04_P2.54mm_Vertical"), Some(4));
        assert_eq!(n("U3", "SOT-23-5"), Some(5));
        assert_eq!(n("Q3", "SOT-23"), Some(3));
        assert_eq!(n("R3", "R_0603_1608Metric"), Some(2));
        assert_eq!(n("C3", "CP_Radial_D8.0mm_P3.80mm"), Some(2));
        assert_eq!(n("U3", "DIP-16_W7.62mm"), Some(16));
        assert_eq!(n("J1", "USB_C_Receptacle"), None);
        assert_eq!(n("J1", "RJ45_8.5x12mm"), None);
    }
}
