//! Designators from the silkscreen for parts that are on no list, and what has to be
//! said about such parts.

use super::{Finder, own, some};
use crate::layers::side_name;
use crate::library::Library;
use crate::silk::{self, Writing};
use nihilo_geom::{Point, Shape};
use nihilo_ir::{Diag, Diags, PartClass, RectMm};
use std::collections::BTreeMap;

/// A designator is not further from the drawing of its part than this, in heights of
/// its letters.
const REACH: f64 = 3.0;
/// The next part has to be so much further away, in millimetres.
const CLEAR_MM: f64 = 0.7;

impl Finder<'_> {
    /// Names parts after what is printed next to them, where that is beyond doubt.
    pub(super) fn label(&mut self, library: &Library, writings: &[Writing]) {
        let known: Vec<String> = self.list.iter().map(|l| l.designator.to_ascii_uppercase()).collect();
        let free = writings.iter().filter_map(|w| Some((w, silk::designator(w)?))).filter(|(_, d)| !known.contains(d));
        let mut free: Vec<(&Writing, String)> = free.collect();
        let mut all: Vec<String> = free.iter().map(|(_, n)| n.clone()).collect();
        all.sort_unstable();
        let twice: Vec<&String> = all.windows(2).filter(|w| w[0] == w[1]).map(|w| &w[0]).collect();
        free.retain(|(_, n)| !twice.contains(&n));
        let sides: Vec<Vec<Shape>> = self.parts.iter().map(|p| sides(library, p)).collect();
        // What stands between two parts is clear once one of them has a name.
        while self.name(library, &sides, &free) > 0 {
            free.retain(|(_, n)| !self.parts.iter().any(|p| p.designator == *n));
        }
    }

    /// Gives parts without a name the one that can only be meant for them. How many it
    /// were.
    fn name(&mut self, library: &Library, sides: &[Vec<Shape>], free: &[(&Writing, String)]) -> usize {
        let gap = |n: usize, at: Point| sides[n].iter().map(|s| s.distance_to(at)).fold(f64::INFINITY, f64::min);
        let open: Vec<usize> = (0..self.parts.len()).filter(|n| self.parts[*n].designator.is_empty()).collect();
        let mut claims: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
        for (w, name) in free {
            let fits = |n: &&usize| {
                let p = &self.parts[**n];
                p.fit.layer == w.layer && may_be_called(library.types[p.ty].def.class, name)
            };
            let mut near: Vec<(f64, usize)> = open.iter().filter(fits).map(|n| (gap(*n, w.at), *n)).collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let alone = near.len() < 2 || near[1].0 > near[0].0 + CLEAR_MM;
            if let Some((_, n)) = near.first().filter(|(d, _)| *d < REACH * w.height && alone) {
                claims.entry(*n).or_default().push(name);
            }
        }
        let single = claims.into_iter().filter_map(|(n, names)| if let [name] = names[..] { Some((n, name)) } else { None });
        single.map(|(n, name)| self.parts[n].designator = name.to_string()).count()
    }

    /// Parts that only their pads tell of.
    pub(super) fn unlisted(&self, library: &Library, notes: &mut Diags) {
        let mut groups: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for (n, p) in self.parts.iter().enumerate().filter(|(_, p)| p.by_pads) {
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

/// Whether the letters of a designator suit a part.
fn may_be_called(class: PartClass, name: &str) -> bool {
    let letters = name.trim_end_matches(|c: char| c.is_ascii_digit());
    match class.prefix() {
        "U" => matches!(letters, "U" | "IC" | "DS" | "LCD" | "OLED" | "DISP" | "M" | "MOD" | "A"),
        letter => own::class(name).prefix() == letter,
    }
}

/// Where a designator is printed beside: the room that a part takes on the board, and
/// the edges of its body. A module that stands above the board has other parts, and their
/// designators, below it.
fn sides(library: &Library, p: &super::Part) -> Vec<Shape> {
    let t = &library.types[p.ty];
    let f = t.footprint(p.footprint);
    let placed = |x: f64, y: f64| crate::search::placed(p.fit.at, p.fit.rot, p.fit.layer, (x, y));
    let RectMm { x0, y0, x1, y1 } = f.courtyard;
    let room = Shape::rect(placed((x0 + x1) / 2.0, (y0 + y1) / 2.0), (x1 - x0, y1 - y0), p.fit.rot, 0.0);
    let body = f.body.as_ref().unwrap_or(&t.def.body);
    let ((w, h, _), (x, y, _)) = (body.size_mm, body.offset_mm);
    let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].map(|(a, b)| placed(x + a * w, y + b * h));
    let edges = (0..4).map(|i| Shape::stroke(corners[i], corners[(i + 1) % 4], 0.0));
    std::iter::once(room).chain(edges).collect()
}
