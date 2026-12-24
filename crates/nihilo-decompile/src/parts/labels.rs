//! Designators from the silkscreen, and what has to be said about parts that are on no
//! list.

use super::promise::promise;
use super::{Finder, own, some};
use crate::layers::side_name;
use crate::library::Library;
use crate::search::{Fit, placed};
use crate::silk::{self, Writing};
use crate::tables::Listed;
use nihilo_geom::{Rect, Shape};
use nihilo_ir::{Diag, Diags, Layer, PartClass, RectMm};
use std::collections::{BTreeMap, BTreeSet};

/// A designator is not further from the drawing of its part than this, in heights of
/// its letters.
const REACH: f64 = 3.0;
/// The next part has to be so much further away, in millimetres.
const CLEAR_MM: f64 = 0.7;

/// Something on one side of the board that a designator may be printed beside.
pub(super) struct Site {
    /// Number of the part or place that it is.
    pub of: usize,
    pub layer: Layer,
    pub sides: Vec<Shape>,
}

impl Site {
    pub fn is_beside(&self, w: &Writing) -> bool {
        self.is_within(w, REACH * w.height)
    }

    pub fn is_within(&self, w: &Writing, far: f64) -> bool {
        self.layer == w.layer && self.gap(w) < far
    }

    fn gap(&self, w: &Writing) -> f64 {
        self.sides.iter().map(|s| s.distance_to(w.at)).fold(f64::INFINITY, f64::min)
    }
}

/// Which text can only be meant for which site: numbers of both. Texts and sites that
/// do not suit each other do not count.
pub(super) fn meant(sites: &[Site], texts: &[&Writing], suits: impl Fn(usize, &Site) -> bool) -> Vec<(usize, usize)> {
    let mut claims: BTreeMap<usize, Vec<(usize, usize)>> = BTreeMap::new();
    let mut choices: Vec<Vec<usize>> = Vec::new();
    for (t, w) in texts.iter().enumerate() {
        let near = sites.iter().enumerate().filter(|(_, s)| s.layer == w.layer && suits(t, s));
        let mut near: Vec<(f64, usize)> = near.map(|(n, s)| (s.gap(w), n)).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let alone = near.len() < 2 || near[1].0 > near[0].0 + CLEAR_MM;
        near.retain(|(d, _)| *d < REACH * w.height);
        if let Some((_, n)) = near.first().filter(|_| alone) {
            claims.entry(sites[*n].of).or_default().push((t, *n));
        }
        choices.push(near.iter().map(|(_, n)| sites[*n].of).collect());
    }
    let only = |claims: Vec<(usize, usize)>| if let [one] = claims[..] { Some(one) } else { None };
    claims.into_values().filter_map(only).filter(|(t, n)| leaves_room(&choices, *t, sites[*n].of)).collect()
}

/// Whether as many texts as before can have a site of their own once one text has got
/// its site. Beside a row of parts every text may be nearest to the next one, and the last
/// has none then.
fn leaves_room(choices: &[Vec<usize>], text: usize, site: usize) -> bool {
    // What the choice has to do with, from text to text.
    let mut texts = vec![text];
    let mut k = 0;
    while k < texts.len() {
        for of in &choices[texts[k]] {
            let others = (0..choices.len()).filter(|t| choices[*t].contains(of));
            let new: Vec<usize> = others.filter(|t| !texts.contains(t)).collect();
            texts.extend(new);
        }
        k += 1;
    }
    let mut owner = BTreeMap::new();
    let before = texts.iter().filter(|t| finds_site(choices, **t, &mut owner, &mut BTreeSet::new())).count();
    let mut owner = BTreeMap::new();
    let others = texts.iter().filter(|t| **t != text);
    others.filter(|t| finds_site(choices, **t, &mut owner, &mut BTreeSet::from([site]))).count() + 1 >= before
}

/// Gives a text one of its sites, and those who have to leave it another one. Sites that
/// were `seen` are not asked for again.
fn finds_site(choices: &[Vec<usize>], text: usize, owner: &mut BTreeMap<usize, usize>, seen: &mut BTreeSet<usize>) -> bool {
    for site in &choices[text] {
        if !seen.insert(*site) {
            continue;
        }
        let other = owner.get(site).copied();
        if other.is_none_or(|o| finds_site(choices, o, owner, seen)) {
            owner.insert(*site, text);
            return true;
        }
    }
    false
}

/// Designators that are printed once. Those that are there twice tell nothing.
pub(super) fn designators(writings: &[Writing]) -> Vec<(&Writing, String)> {
    let mut all: BTreeMap<String, Vec<&Writing>> = BTreeMap::new();
    for (w, name) in writings.iter().filter_map(|w| Some((w, silk::designator(w)?))) {
        all.entry(name).or_default().push(w);
    }
    all.into_iter().filter_map(|(name, at)| if let [w] = at[..] { Some((w, name)) } else { None }).collect()
}

impl Finder<'_> {
    /// A line of the list by its designator, if the list does not say where the part
    /// is and nothing else has told it yet.
    pub(super) fn waiting(&self, name: &str) -> Option<usize> {
        let i = self.list.iter().position(|l| l.designator.eq_ignore_ascii_case(name))?;
        (!self.foreign && self.list[i].at.is_none() && !self.done(i)).then_some(i)
    }

    /// Designators that may be printed for a part that has none yet.
    fn unused<'w>(&self, writings: &'w [Writing]) -> Vec<(&'w Writing, String)> {
        let mut all = designators(writings);
        all.retain(|(_, name)| {
            let listed = !self.foreign && self.list.iter().any(|l| l.designator.eq_ignore_ascii_case(name));
            let given = self.parts.iter().any(|p| p.designator == *name);
            !given && (!listed || self.waiting(name).is_some())
        });
        all
    }

    /// Names parts after what is printed next to them, where that is beyond doubt.
    pub(super) fn label(&mut self, library: &Library, writings: &[Writing]) {
        let site = |(of, p): (usize, &super::Part)| Site { of, layer: p.fit.layer, sides: sides(library, p.ty, p.footprint, &p.fit) };
        let sites: Vec<Site> = self.parts.iter().enumerate().map(site).collect();
        // What stands between two parts is clear once one of them has a name.
        loop {
            let free = self.unused(writings);
            let texts: Vec<&Writing> = free.iter().map(|(w, _)| *w).collect();
            let suits = |t: usize, s: &Site| {
                let p = &self.parts[s.of];
                // Unknown pads that are not those of a part on the list have a line of their own.
                let open = p.listed.is_none() || self.waiting(&free[t].1).is_none();
                p.designator.is_empty() && open && may_be_called(library.types[p.ty].def.class, &free[t].1)
            };
            let found = meant(&sites, &texts, suits);
            if found.is_empty() {
                break;
            }
            for (t, n) in found {
                let name = &free[t].1;
                let listed = self.waiting(name);
                let part = &mut self.parts[sites[n].of];
                part.designator.clone_from(name);
                part.listed = listed.or(part.listed);
            }
        }
    }

    /// Designators printed beside groups of pads that belong to nothing known, by the
    /// number of the group.
    pub(super) fn names_of(&self, groups: &[Vec<usize>], writings: &[Writing]) -> BTreeMap<usize, String> {
        let mut sites: Vec<Site> = Vec::new();
        for (of, group) in groups.iter().enumerate() {
            let lands = || group.iter().map(|l| &self.field.lands[*l]);
            let Some(r) = Rect::around(lands().flat_map(|l| l.ring.iter().copied())) else { continue };
            let middle = ((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0);
            let room = Shape::rect(middle, (r.max.0 - r.min.0, r.max.1 - r.min.1), 0.0, 0.0);
            let through = lands().all(|l| l.hole.is_some());
            let seen = Layer::ALL.into_iter().filter(|side| through || lands().any(|l| l.hole.is_none() && l.layer == *side));
            sites.extend(seen.map(|layer| Site { of, layer, sides: vec![room.clone()] }));
        }
        let mut free = self.unused(writings);
        free.retain(|(_, name)| self.waiting(name).is_some() || is_usual(name));
        let mut names: BTreeMap<usize, String> = BTreeMap::new();
        loop {
            free.retain(|(_, name)| !names.values().any(|n| n == name));
            let texts: Vec<&Writing> = free.iter().map(|(w, _)| *w).collect();
            let suits = |t: usize, s: &Site| {
                let known = self.waiting(&free[t].1).map(|i| &self.list[i]);
                let l = known.cloned().unwrap_or_else(|| Listed { designator: free[t].1.clone(), ..Default::default() });
                !names.contains_key(&s.of) && may_have(&l, groups[s.of].len())
            };
            let found = meant(&sites, &texts, suits);
            if found.is_empty() {
                return names;
            }
            names.extend(found.into_iter().map(|(t, n)| (sites[n].of, free[t].1.clone())));
        }
    }

    /// Parts that only their pads tell of.
    pub(super) fn unlisted(&self, library: &Library, notes: &mut Diags) {
        let mut groups: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for (n, p) in self.parts.iter().enumerate().filter(|(_, p)| p.by_pads) {
            let t = &library.types[p.ty].def.name;
            if let Some(l) = p.listed.map(|i| &self.list[i]).filter(|l| !l.told().is_empty()) {
                let why = if library.identify(l).is_empty() { "which the registry does not know" } else { "which has other pads" };
                let text =
                    format!("{} is {} on the list, {why}; its pads are those of {t}, so it is taken for one", l.designator, l.told());
                notes.push(Diag::warning("D011", text).about(&l.designator).help("compare the part on the old board with both"));
                continue;
            }
            groups.entry(p.ty).or_default().push(match p.designator.is_empty() {
                true => format!("{} on the {}", self.called(n), side_name(p.fit.layer)),
                false => p.designator.clone(),
            });
        }
        for (ty, names) in groups {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let t = &library.types[ty].def.name;
            let text = match names[..] {
                [one] => format!("{one} is on no list; its pads are those of {t}, so it is taken for one"),
                _ => format!("{} are on no list; their pads are those of {t}, so they are taken for that", some(&names)),
            };
            notes.push(Diag::note("D011", text).about(names[0]));
        }
    }
}

/// Whether a part may have so many pads.
fn may_have(l: &Listed, pads: usize) -> bool {
    if let Some(p) = promise(l) {
        return p.broken(pads) == 0.0;
    }
    let name = l.footprint.to_ascii_uppercase();
    // Rows of a plug may be far from each other, and other pads hold it.
    let poles = name.split_once("DSUB-").and_then(|(_, n)| n.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok());
    let one = name.starts_with("MOUNTINGHOLE") || name.contains("PAD");
    pads >= poles.unwrap_or(if one { 1 } else { 2 })
}

/// Whether the letters of a designator suit a part.
fn may_be_called(class: PartClass, name: &str) -> bool {
    match class.prefix() {
        "U" => matches!(letters(name), "U" | "IC" | "DS" | "LCD" | "OLED" | "DISP" | "M" | "MOD" | "A"),
        letter => own::class(name).prefix() == letter,
    }
}

/// Whether the letters stand for a kind of part, unlike those of `PA2` and `V33`.
fn is_usual(name: &str) -> bool {
    own::class(name) != PartClass::Other || matches!(letters(name), "U" | "IC" | "Y" | "F" | "BT")
}

fn letters(name: &str) -> &str {
    name.trim_end_matches(|c: char| c.is_ascii_digit())
}

/// Where a designator is printed beside: the room that a part takes on the board, and
/// the edges of its body. A module that stands above the board has other parts, and their
/// designators, below it.
pub(super) fn sides(library: &Library, ty: usize, footprint: usize, fit: &Fit) -> Vec<Shape> {
    let t = &library.types[ty];
    let f = t.footprint(footprint);
    let placed = |x: f64, y: f64| placed(fit.at, fit.rot, fit.layer, (x, y));
    let RectMm { x0, y0, x1, y1 } = f.courtyard;
    let room = Shape::rect(placed((x0 + x1) / 2.0, (y0 + y1) / 2.0), (x1 - x0, y1 - y0), fit.rot, 0.0);
    let body = f.body.as_ref().unwrap_or(&t.def.body);
    let ((w, h, _), (x, y, _)) = (body.size_mm, body.offset_mm);
    let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].map(|(a, b): (f64, f64)| placed(x + a * w, y + b * h));
    let edges = (0..4).map(|i| Shape::stroke(corners[i], corners[(i + 1) % 4], 0.0));
    std::iter::once(room).chain(edges).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(x: f64, y: f64) -> Writing {
        Writing { text: "C1".into(), at: (x, y), rot: 0.0, height: 1.0, layer: Layer::Top, exact: true, readings: Vec::new() }
    }

    /// Capacitors side by side: millimetres from the first to the middle of each.
    fn row(places: &[f64]) -> Vec<Site> {
        let site = |(of, x): (usize, &f64)| Site { of, layer: Layer::Top, sides: vec![Shape::rect((*x, 0.0), (1.6, 6.0), 0.0, 0.0)] };
        places.iter().enumerate().map(site).collect()
    }

    fn who(sites: &[Site], texts: &[Writing]) -> Vec<(usize, usize)> {
        meant(sites, &texts.iter().collect::<Vec<_>>(), |_, _| true)
    }

    #[test]
    fn a_text_is_for_the_nearest_part() {
        let sites = row(&[0.0, 4.0, 20.0]);
        assert_eq!(who(&sites, &[text(0.0, 4.0), text(4.1, 4.0), text(20.0, 7.0)]), [(0, 0), (1, 1)]);
        // In the middle between two, and two for one.
        assert_eq!(who(&sites, &[text(2.0, 0.0)]), []);
        assert_eq!(who(&sites, &[text(-1.5, 0.0), text(0.0, 4.0)]), []);
    }

    /// As on a sample of KiCad: every text is right of its part, and closer to the next.
    #[test]
    fn a_row_with_shifted_texts() {
        let texts = [3.0, 7.0, 11.0, 15.0].map(|x| text(x, 0.0));
        let sites = row(&[0.0, 4.0, 8.0, 12.0]);
        assert_eq!(who(&sites, &texts), []);
        // Without the last text nothing speaks against the wrong reading.
        assert_eq!(who(&sites, &texts[..3]), [(0, 1), (1, 2), (2, 3)]);
    }

    #[test]
    fn pads_that_a_part_may_have() {
        let of = |designator: &str, footprint: &str, pads| {
            may_have(&Listed { designator: designator.into(), footprint: footprint.into(), ..Default::default() }, pads)
        };
        assert!(of("J1", "DSUB-9_Female_P2.77x2.84mm_MountingHolesOffset9.12mm", 11));
        assert!(!of("J1", "DSUB-9_Female_P2.77x2.84mm_MountingHolesOffset9.12mm", 5));
        assert!(of("P4", "Plug", 2) && !of("P4", "Plug", 1) && of("H1", "MountingHole_3.2mm_M3_Pad", 1));
        assert!(of("U1", "SOIC-8", 8) && !of("U1", "SOIC-8", 4));
    }
}
