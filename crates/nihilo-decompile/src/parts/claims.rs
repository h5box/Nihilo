//! Pads of parts that the registry does not know: those the files name, those
//! around a place on the list, and what is left in the end.

use super::own::{self, Frame, draw, frame};
use super::{Finder, LIST_MM, Part};
use crate::geometry::distance;
use crate::lands::Land;
use crate::layers::side_name;
use crate::library::Library;
use crate::register::Spot;
use crate::search::{Fit, REDRAWN, SAME, Where, is_seen, middle, placed, turn};
use crate::silk::Writing;
use crate::tables::Listed;
use nihilo_geom::{Point, Rect};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Diag, Diags, Face, Footprint, PartClass};
use std::collections::BTreeMap;

/// Unplated holes this close to the pads of a part guide it.
const PEG_MM: f64 = 1.5;
/// Larger holes are for screws.
const LARGEST_PEG_MM: f64 = 2.0;
/// Places that a note lists before it only counts.
const PLACES_SHOWN: usize = 6;

impl Finder<'_> {
    pub(super) fn claimed(&mut self, library: &mut Library, notes: &mut Diags) {
        for i in 0..self.list.len() {
            if self.done(i) {
                continue;
            }
            let Some(lands) = self.named.get(&self.list[i].designator) else { continue };
            let lands: Vec<usize> = lands.iter().copied().filter(|l| self.owner[*l].is_none()).collect();
            // What nobody placed may still be a pattern of the registry.
            if lands.is_empty() || self.spots[i].at.is_none() && self.list[i].value.is_empty() && self.pattern_waits(library, &lands) {
                continue;
            }
            self.divide(library, i, lands, notes);
        }
        self.by_place(library);
        self.guessed(library, notes);
    }

    /// Gives named pads to their part. A footprint has pads on one side only, so an
    /// edge connector with contacts on both becomes two parts.
    fn divide(&mut self, library: &mut Library, i: usize, lands: Vec<usize>, notes: &mut Diags) {
        let on = |f: &Finder, l: usize, side: Face| f.field.lands[l].hole.is_none() && f.field.lands[l].layer == side;
        let count = |side: Face| lands.iter().filter(|l| on(self, **l, side)).count();
        let less = if count(Face::Top) < count(Face::Bottom) { Face::Top } else { Face::Bottom };
        let (behind, front): (Vec<usize>, Vec<usize>) = lands.iter().partition(|l| on(self, **l, less));
        if front.is_empty() || behind.is_empty() {
            return self.own(library, i, &lands);
        }
        self.own(library, i, &front);
        let mut other = Listed { designator: format!("{}_B", self.list[i].designator), ..self.list[i].clone() };
        // The angle on the list is that of the other side.
        (other.at, other.rot, other.first, other.side) = (None, None, None, Some(less));
        let text = format!(
            "{} has pads on both sides, which no footprint can have; the source has two parts for it, the second is {}",
            self.list[i].designator, other.designator
        );
        notes.push(Diag::note("D012", text).about(&other.designator));
        self.list.push(other);
        self.spots.push(Spot::default());
        self.own(library, self.list.len() - 1, &behind);
    }

    /// Parts of which the lists only say where they are, such as test points: the
    /// type of the registry whose pads are there.
    fn by_place(&mut self, library: &Library) {
        for i in 0..self.list.len() {
            let l = &self.list[i];
            let told = !(l.value.is_empty() && l.lcsc.is_empty() && l.mpn.is_empty());
            let Some(at) = self.spots[i].at.filter(|_| !told && !l.absent && !self.done(i)) else { continue };
            let class = own::class(&l.designator);
            let free = |l: usize| self.owner[l].is_none();
            let mut offers: Vec<(usize, Vec<Fit>)> = Vec::new();
            for (ty, t) in library.types.iter().enumerate() {
                if t.own.is_some() || !t.rows.is_empty() || t.def.class.prefix() != class.prefix() {
                    continue;
                }
                let pattern = t.footprint(0);
                let reach = pattern.pads.iter().map(|p| p.x.hypot_(p.y)).fold(0.0, f64::max) + LIST_MM;
                let mut fits = self.field.fits(pattern, SAME, Where::Near(at, reach), &free);
                fits.retain(|f| self.off(library, ty, 0, f, at) < LIST_MM);
                if !fits.is_empty() {
                    offers.push((ty, fits));
                }
            }
            if offers.len() == 1 {
                let (ty, fits) = offers.remove(0);
                let part = Part { certain: false, ..self.part(i, ty, None, &fits[0]) };
                self.add(part, fits);
            }
        }
    }

    /// Whether pads without anything written about them are for [`Finder::patterns`].
    fn pattern_waits(&self, library: &Library, lands: &[usize]) -> bool {
        let of_size = |f: &&Footprint| (0..f.pads.len()).filter(|i| is_seen(f, *i)).count() == lands.len();
        library
            .types
            .iter()
            .filter(|t| t.own.is_none() && t.rows.is_empty())
            .flat_map(|t| &t.def.footprints)
            .filter(of_size)
            .any(|f| !self.field.fits(f, SAME, Where::Anywhere, &|l| lands.contains(&l)).is_empty())
    }

    /// Gives pads to a listed part, with a type of the project's own.
    pub(super) fn own(&mut self, library: &mut Library, i: usize, lands: &[usize]) {
        let l = self.list[i].clone();
        let on: Vec<&Land> = lands.iter().map(|l| &self.field.lands[*l]).collect();
        let side = on.iter().find(|l| l.hole.is_none()).map_or(l.side.unwrap_or(Face::Top), |l| l.layer);
        let (convention, _) = self.convention(library, side);
        let rot = l.rot.map(|r| convention.rot(r));
        let around = Rect::around(on.iter().map(|l| l.at)).map(|r| r.grown(3.0));
        let place =
            self.spots[i].at.filter(|p| around.is_some_and(|r| r.min.0 <= p.0 && p.0 <= r.max.0 && r.min.1 <= p.1 && p.1 <= r.max.1));
        let mut frame = frame(&on, place, rot);
        frame.layer = side;
        let across = on.iter().map(|l| distance(l.at, on[0].at)).fold(0.1, f64::max);
        let first = own::first(&on, &self.spots[i]);
        let fitted = !l.absent;
        // A pad by itself that no list has is a place for a needle, a wire or a screw.
        let bare = l.designator.is_empty() && lands.len() == 1;
        let class = if bare { PartClass::TestPoint } else { own::class(&l.designator) };
        let row = own::row(&l, class);
        let series = fitted && row.cells.contains_key("value");
        // The same drawing with the same electrical side has a type already.
        for (ty, t) in library.types.iter().enumerate() {
            let Some(o) = &t.own else { continue };
            let same = if series {
                o.series && t.def.class == class
            } else {
                !o.series && o.fitted == fitted && t.def.class == class && (bare || alike(&o.listed, &l, class))
            };
            if !same {
                continue;
            }
            let pattern = t.footprint(0);
            let slack = if !l.footprint.is_empty() && o.listed.footprint == l.footprint { REDRAWN } else { SAME };
            let mut poses = self.field.fits(pattern, slack, Where::Near(on[0].at, across), &|x| lands.contains(&x));
            poses.retain(|f| f.layer == frame.layer && f.lands.iter().flatten().count() == lands.len() && self.numbered(pattern, f));
            let begins =
                |f: &Fit| first.is_some_and(|(k, _)| pattern.pads.iter().zip(&f.lands).any(|(p, l)| p.num == "1" && *l == Some(lands[k])));
            let off = |f: &Fit| turn(f.rot, frame.rot).abs();
            poses.sort_by(|a, b| begins(b).cmp(&begins(a)).then(off(a).total_cmp(&off(b))));
            if poses.is_empty() {
                continue;
            }
            let row = series.then(|| add_row(&mut library.types[ty].rows, row.clone()));
            let part = self.part(i, ty, row, &poses[0]);
            trim(&mut library.types[ty].def.footprints[0], &poses[0], self.field.lands);
            // Its own drawing is measured by the angle of the list.
            let poses = if rot.is_some() && turn(poses[0].rot, frame.rot).abs() < 1.0 { vec![poses[0].clone()] } else { poses };
            self.add(part, poses);
            return;
        }
        let pegs = self.pegs(&on);
        let bare: Vec<_> = pegs.iter().map(|h| &self.board.holes[*h]).collect();
        let name = if l.footprint.is_empty() { format!("{}-pads", lands.len()) } else { l.footprint.clone() };
        let drawing = draw(&name, &on, &bare, &self.board.holes, &frame, first);
        // What the list calls one socket is not what others of its shape are called.
        let value = if own::by_shape(class) && !l.footprint.is_empty() { String::new() } else { l.value.clone() };
        let mut new = own::new(library, drawing, &Listed { value, ..l.clone() }, class, fitted, series);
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
            let at = placed(frame.at, frame.rot, frame.layer, (p.x, p.y));
            let far = |l: &usize| distance(self.field.lands[*l].at, at);
            let k = (0..left.len()).min_by(|a, b| far(&left[*a]).total_cmp(&far(&left[*b])))?;
            Some(left.swap_remove(k))
        };
        let lands = f.pads.iter().enumerate().map(|(i, p)| if is_seen(f, i) { nearest(p, &mut left) } else { None }).collect();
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

    /// Pads that belong to nothing known become parts too: they are on the board and
    /// have a net.
    pub(super) fn rest(&mut self, library: &mut Library, writings: &[Writing], notes: &mut Diags) {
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
        let mut names = self.names_of(&groups, writings);
        let (mut places, mut named): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        for (g, mut lands) in groups.into_iter().enumerate() {
            lands.sort_unstable();
            let given = self.field.lands[lands[0]].label.part.clone().unwrap_or_default();
            let printed = names.remove(&g);
            let i = match self.list.iter().position(|l| !given.is_empty() && l.designator == given) {
                Some(i) if !self.done(i) => i,
                _ => match printed.as_ref().and_then(|n| self.waiting(n)) {
                    Some(i) => i,
                    None => {
                        self.list.push(Listed { designator: printed.clone().unwrap_or_default(), ..Default::default() });
                        self.spots.push(Spot::default());
                        self.list.len() - 1
                    }
                },
            };
            self.own(library, i, &lands);
            let part = self.parts.last_mut().expect("just added");
            part.certain = false;
            if let Some(name) = printed {
                named.push(name);
                continue;
            }
            let (at, side) = (part.fit.at, side_name(part.fit.layer));
            let what = if lands.len() == 1 { "one".to_string() } else { lands.len().to_string() };
            places.push(format!("{what} at {} on the {side}", self.shown(at)));
        }
        if !named.is_empty() {
            let text = format!("no list says which pads belong to {}: those beside the designators were taken", some(&named));
            notes.push(Diag::warning("D022", text).help("compare the number of pads with the old board"));
        }
        if places.is_empty() {
            return;
        }
        let more = places.len().saturating_sub(PLACES_SHOWN);
        places.truncate(PLACES_SHOWN);
        let tail = if more == 0 { String::new() } else { format!("; and in {more} more places") };
        let text = format!("pads that belong to no part on the lists: {}{tail}", places.join("; "));
        notes.push(Diag::note("D011", text).help("they are parts of the source without a value; say there what they are"));
    }
}

/// Where a pour surrounds a pad, the opening of the mask makes it larger than it is
/// elsewhere.
fn trim(f: &mut Footprint, fit: &Fit, lands: &[Land]) {
    let micron = |v: f64| (v * 1000.0).round() / 1000.0;
    for (p, l) in f.pads.iter_mut().zip(&fit.lands) {
        let Some(form) = l.map(|l| &lands[l].form) else { continue };
        let across = ((form.rot - fit.rot).rem_euclid(180.0) - 90.0).abs() < 45.0;
        let (w, h) = if across { (form.h, form.w) } else { (form.w, form.h) };
        (p.w, p.h) = (p.w.min(micron(w)), p.h.min(micron(h)));
    }
}

/// Whether two pads that nobody knows look like one part.
fn neighbours(a: &Land, b: &Land) -> bool {
    if a.label.part.is_some() || b.label.part.is_some() {
        return a.label.part == b.label.part;
    }
    if a.hole.is_some() != b.hole.is_some() || a.hole.is_none() && a.layer != b.layer {
        return false;
    }
    let size = |l: &Land| (l.form.w.min(l.form.h), l.form.w.max(l.form.h));
    let d = distance(a.at, b.at);
    // Fingers of an edge connector are not all of one length.
    let finger = |l: &Land| l.hole.is_none() && size(l).1 > 2.0 * size(l).0;
    let abreast = turn(a.form.rot, b.form.rot).abs() < 1.0 && (size(a).0 - size(b).0).abs() < 0.05;
    if finger(a) && finger(b) && abreast && d < 2.0 * size(a).0 {
        return true;
    }
    if distance(size(a), size(b)) >= 0.1 {
        return false;
    }
    // Rows of pins; pads of small parts; round pads by themselves are for needles.
    if a.hole.is_some() { d < 2.8 } else { d < size(a).1.max(0.8) * 2.2 && a.form.shape != nihilo_ir::PadShape::Circle }
}

/// Two lines about parts of one class that mean the same thing.
fn alike(a: &Listed, b: &Listed, class: PartClass) -> bool {
    if own::by_shape(class) && !a.footprint.is_empty() {
        return a.lcsc == b.lcsc && a.mpn == b.mpn && a.footprint == b.footprint;
    }
    let told = !(a.lcsc.is_empty() && a.mpn.is_empty() && a.value.is_empty());
    told && a.lcsc == b.lcsc && a.mpn == b.mpn && a.value == b.value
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
