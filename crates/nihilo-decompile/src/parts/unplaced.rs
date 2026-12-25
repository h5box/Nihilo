//! Parts that a list names without saying where they are, as for a board that was
//! soldered by hand. Their pads fit on some places of the board. The designator beside
//! one tells which of them is meant, or there are as many places as parts.

use super::around::alike;
use super::labels::{Site, designators, meant, sides};
use super::promise::{Apart, Pattern, pattern};
use super::{Finder, Options, some};
use crate::geometry::distance;
use crate::lands::Land;
use crate::library::Library;
use crate::search::{Fit, SAME, Slack, Where, placed, turn};
use crate::silk::Writing;
use crate::values::size_code;
use nihilo_geom::Shape;
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Diag, Diags, Face};
use std::collections::{BTreeMap, BTreeSet};

/// A line of the list that needs a place.
struct Open {
    i: usize,
    certain: bool,
    /// What the registry has for it.
    options: Options,
    /// Else what the name of its footprint says.
    pattern: Option<Pattern>,
}

impl Open {
    /// Two pads fit in many places, more of them only where they belong.
    fn is_plain(&self) -> bool {
        matches!(self.pattern, Some(Pattern::Two(_)))
    }
}

/// The ways in which each type and footprint may stand on some pads.
type Ways = BTreeMap<(usize, usize), Vec<Fit>>;

/// Farthest from the designator that the pads of a part may be whose body nobody knows.
const FAR_MM: f64 = 10.0;

/// From pin to pin of a DIP, and what is usual from row to row.
const PITCH_MM: f64 = 2.54;
const ACROSS_MM: [f64; 3] = [7.62, 15.24, 10.16];

/// Pads on which patterns fit.
struct Place {
    ground: Vec<usize>,
    /// Those of the registry.
    ways: Ways,
    /// What a list tells, and the room that this takes.
    pattern: Option<(Pattern, Vec<Shape>)>,
}

impl Place {
    fn suits(&self, open: &Open) -> bool {
        let told = self.pattern.as_ref().is_some_and(|(p, _)| Some(*p) == open.pattern);
        told || open.options.keys().any(|k| self.ways.contains_key(k))
    }
}

impl Finder<'_> {
    /// Finds the pads of listed parts.
    pub(super) fn unplaced(&mut self, library: &mut Library, writings: &[Writing], notes: &mut Diags) {
        let mut open = self.open(library);
        let mut places = self.patterns_of(library, &open);
        places.extend(self.rows(&open));
        places.extend(self.pairs(&open, &places));
        let sites = self.sites(library, &places);
        let printed = designators(writings);
        let text = |finder: &Finder, o: &Open| {
            let name = &finder.list[o.i].designator;
            printed.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)).map(|(w, _)| *w)
        };
        let is_near = |o: &Open, w: &Writing, s: &Site| if o.certain { s.is_beside(w) } else { s.is_within(w, FAR_MM) };
        let beside = |o: &Open| text(self, o).map(|w| sites.iter().any(|s| is_near(o, w, s) && places[s.of].suits(o)));
        if let Some(astray) = astray(library, &open, &places, beside) {
            let names: Vec<&str> = astray.iter().map(|o| self.list[o.i].designator.as_str()).collect();
            let text = format!("the list seems to be that of another board: {} are not on this one, or have other pads", some(&names));
            notes.push(Diag::warning("D015", text).help("nothing was taken from it; give the bill of materials of this board"));
            self.foreign = true;
            return;
        }
        // Two pads may be pins of a chip that has not been found yet.
        let mut plain_too = false;
        loop {
            let now = open.iter().filter(|o| plain_too || !o.is_plain());
            let known: Vec<(&Open, &Writing)> = now.filter_map(|o| Some((o, text(self, o)?))).collect();
            let texts: Vec<&Writing> = known.iter().map(|(_, w)| *w).collect();
            let suits = |t: usize, s: &Site| self.is_free(&places[s.of]) && places[s.of].suits(known[t].0);
            let mut found: Vec<(&Open, &Site)> = meant(&sites, &texts, suits).into_iter().map(|(t, n)| (known[t].0, &sites[n])).collect();
            let pads: Vec<usize> = found.iter().flat_map(|(_, s)| places[s.of].ground.iter().copied()).collect();
            // Where two want one pad, nobody knows which of them is right.
            found.retain(|(_, s)| places[s.of].ground.iter().all(|l| pads.iter().filter(|p| *p == l).count() == 1));
            let before = self.parts.len();
            if found.is_empty() {
                for (o, place) in self.as_many(&open, &places) {
                    if self.stand(library, o, place, None) {
                        self.by_number.push(o.i);
                    }
                }
            }
            for (o, site) in found {
                if self.stand(library, o, &places[site.of], Some(site.layer)) {
                    self.by_text.push(o.i);
                }
            }
            if self.parts.len() == before {
                if plain_too {
                    break;
                }
                plain_too = true;
            }
            open.retain(|o| !self.done(o.i));
        }
    }

    /// Parts that only their pads told of are those on the list, if there are as many.
    pub(super) fn adopt(&mut self, library: &Library) {
        let mut open = self.open(library);
        open.retain(|o| !o.options.is_empty());
        let lines = lines(&open);
        for line in &lines {
            let is_one = |options: &Options, p: &super::Part| p.by_pads && p.listed.is_none() && options.contains_key(&(p.ty, p.footprint));
            let own: Vec<usize> = (0..self.parts.len()).filter(|n| is_one(&line[0].options, &self.parts[*n])).collect();
            let shared = lines.iter().any(|l| !std::ptr::eq(l, line) && own.iter().any(|n| is_one(&l[0].options, &self.parts[*n])));
            if own.len() != line.len() || shared || own.iter().any(|n| !self.parts[*n].designator.is_empty()) {
                continue;
            }
            for (o, n) in line.iter().zip(own) {
                let part = &mut self.parts[n];
                part.designator.clone_from(&self.list[o.i].designator);
                part.rows.clone_from(&o.options[&(part.ty, part.footprint)]);
                (part.listed, part.certain, part.by_pads) = (Some(o.i), o.certain, false);
                self.by_number.push(o.i);
            }
        }
    }

    /// Says how parts were found that no list places.
    pub(super) fn tell_places(&self, notes: &mut Diags) {
        let names = |of: &[usize]| some(&of.iter().map(|i| self.list[*i].designator.as_str()).collect::<Vec<_>>());
        if !self.by_text.is_empty() {
            let parts = names(&self.by_text);
            let text = match self.by_text.len() {
                1 => format!("no list says where {parts} stands: that is printed beside pads that fit"),
                _ => format!("no list says where {parts} stand: their designators are printed beside pads that fit"),
            };
            notes.push(
                Diag::warning("D022", text).help("compare their values with the old board: a designator may stand nearer to another part"),
            );
        }
        if !self.by_number.is_empty() {
            let parts = names(&self.by_number);
            let text = match self.by_number.len() {
                1 => format!("no list says where {parts} stands: there is one place that its pads fit on"),
                _ => format!("no list says where {parts} stand: their pads fit on as many places as there are such parts"),
            };
            notes.push(Diag::note("D022", text).help("which of several equal parts is which cannot be told, and does not matter"));
        }
    }

    fn open(&self, library: &Library) -> Vec<Open> {
        // Places that do not fit the board are those of another one, and so is the list.
        if self.foreign || (0..self.list.len()).any(|i| self.list[i].at.is_some() && self.spots[i].at.is_none()) {
            return Vec::new();
        }
        let waits = |i: &usize| {
            let l = &self.list[*i];
            !l.absent && l.at.is_none() && !self.named.contains_key(&l.designator) && !self.done(*i)
        };
        let open = |i: usize| {
            let l = &self.list[i];
            let candidates = library.identify(l);
            let certain = candidates.first().is_some_and(|c| c.certain);
            let mut options = super::options(library, &candidates);
            // A value may come in any size, and the list names one.
            let size = |(ty, f): &(usize, usize)| size_code(&library.types[*ty].footprint(*f).name);
            options.retain(|key, _| certain || l.footprint.is_empty() || size(key).is_some_and(|s| size_code(&l.footprint) == Some(s)));
            let pattern = pattern(l).filter(|_| options.is_empty());
            (!options.is_empty() || pattern.is_some()).then_some(Open { i, certain, options, pattern })
        };
        (0..self.list.len()).filter(waits).filter_map(open).collect()
    }

    /// All free pads that a pattern of the open parts fits on.
    fn patterns_of(&self, library: &Library, open: &[Open]) -> Vec<Place> {
        let mut wanted: BTreeMap<(usize, usize), (usize, Slack)> = BTreeMap::new();
        for o in open {
            let slack = self.slack(o.i, o.certain);
            for key in o.options.keys() {
                let (count, most) = wanted.entry(*key).or_insert((0, slack));
                *count += 1;
                if slack.place > most.place {
                    *most = slack;
                }
            }
        }
        let mut found: BTreeMap<Vec<usize>, Ways> = BTreeMap::new();
        for ((ty, footprint), (count, slack)) in wanted {
            let pattern = library.types[ty].footprint(footprint);
            let look = |slack: Slack| {
                let mut fits = self.field.fits(pattern, slack, Where::Anywhere, &|l| self.owner[l].is_none());
                fits.retain(|f| self.believable(library, ty, footprint, f));
                fits
            };
            // Boards that Nihilo made have our patterns, others have some that are alike.
            let exact = look(SAME);
            let grounds: BTreeSet<Vec<usize>> = exact.iter().map(Fit::ground).collect();
            for fit in if grounds.len() < count { look(slack) } else { exact } {
                found.entry(fit.ground()).or_default().entry((ty, footprint)).or_default().push(fit);
            }
        }
        found.into_iter().map(|(ground, ways)| Place { ground, ways, pattern: None }).collect()
    }

    /// Every two rows of free pins that may be those of an open part.
    fn rows(&self, open: &[Open]) -> Vec<Place> {
        let mut out: Vec<Place> = Vec::new();
        for told in patterns(open, |p| if let Pattern::Rows(r) = p { Some(r) } else { None }) {
            let mut seen: BTreeSet<Vec<usize>> = BTreeSet::new();
            for across in ACROSS_MM.into_iter().filter(|a| told.across.is_none_or(|t| (t - a).abs() < 0.2)) {
                for (first, quarter) in (0..self.field.lands.len()).flat_map(|l| (0..4).map(move |q| (l, q))) {
                    let Some((ground, room)) = self.two_rows(first, quarter, told.pins / 2, across) else { continue };
                    if seen.insert(ground.clone()) {
                        out.push(Place { ground, ways: Ways::new(), pattern: Some((Pattern::Rows(told), vec![room])) });
                    }
                }
            }
        }
        out
    }

    /// Two rows of free pins that begin at a pad, in one of the directions of its sides,
    /// and are not longer than they should be.
    fn two_rows(&self, first: usize, quarter: i32, pins: usize, across: f64) -> Option<(Vec<usize>, Shape)> {
        let one = &self.field.lands[first];
        let rot = one.form.rot + 90.0 * f64::from(quarter);
        let at = |k: f64, y: f64| placed(one.at, rot, Face::Top, (PITCH_MM * k, y));
        let pin = |k: f64, y: f64| {
            let near = self.field.near(at(k, y), 0.1).into_iter();
            near.filter(|l| self.field.lands[*l].hole.is_some() && alike(one, &self.field.lands[*l])).min()
        };
        let mut ground = Vec::new();
        for y in [0.0, across] {
            if pin(-1.0, y).is_some() || pin(pins as f64, y).is_some() {
                return None;
            }
            for k in 0..pins {
                ground.push(pin(k as f64, y).filter(|l| self.owner[*l].is_none())?);
            }
        }
        ground.sort_unstable();
        let middle = at((pins - 1) as f64 / 2.0, across / 2.0);
        Some((ground, Shape::rect(middle, (PITCH_MM * pins as f64, across + one.form.w.max(one.form.h)), rot, 0.0)))
    }

    /// Every two free pads that may be those of an open part, and not two pins of a chip
    /// on one of the places.
    fn pairs(&self, open: &[Open], places: &[Place]) -> Vec<Place> {
        let told = patterns(open, |p| if let Pattern::Two(a) = p { Some(a) } else { None });
        let farthest = told.iter().map(|a| a.to).fold(0.0, f64::max);
        let rows = places.iter().filter(|p| p.pattern.is_some());
        let taken: BTreeSet<usize> = rows.flat_map(|p| p.ground.iter().copied()).collect();
        let free = |l: &usize| self.owner[*l].is_none() && !taken.contains(l);
        let mut out = Vec::new();
        for a in (0..self.field.lands.len()).filter(free).filter(|_| !told.is_empty()) {
            let one = &self.field.lands[a];
            for b in self.field.near(one.at, farthest).into_iter().filter(free).filter(|b| *b > a) {
                let other = &self.field.lands[b];
                let one_side = one.hole.is_some() || one.layer == other.layer;
                // What joins one net with itself is no part.
                let joins = one.net.is_none() || one.net != other.net;
                let Some((far, facing)) = across(one, other).filter(|_| one_side && joins && alike(one, other)) else { continue };
                let fitting = told.iter().filter(|t| t.from < far && far < t.to && (facing || !t.chip));
                let place =
                    |t: &Apart| Place { ground: vec![a, b], ways: Ways::new(), pattern: Some((Pattern::Two(*t), room(one, other, t))) };
                out.extend(fitting.map(place));
            }
        }
        out
    }

    fn is_free(&self, place: &Place) -> bool {
        place.ground.iter().all(|l| self.owner[*l].is_none())
    }

    /// Equal parts of the list and the places for them, if there are as many and nothing
    /// else on the list could stand on their pads. Two pads by themselves tell too little.
    fn as_many<'a>(&self, open: &'a [Open], places: &'a [Place]) -> Vec<(&'a Open, &'a Place)> {
        let lines = lines(open);
        let free: Vec<&Place> = places.iter().filter(|p| self.is_free(p)).collect();
        let places_of = |line: &Vec<&Open>| free.iter().copied().filter(|p| p.suits(line[0])).collect::<Vec<_>>();
        let all: Vec<Vec<&Place>> = lines.iter().map(places_of).collect();
        let mut users: BTreeMap<usize, usize> = BTreeMap::new();
        for pad in all.iter().flatten().flat_map(|p| &p.ground) {
            *users.entry(*pad).or_default() += 1;
        }
        let alone = |own: &[&Place]| own.iter().flat_map(|p| &p.ground).all(|pad| users[pad] == 1);
        // Parts of one shape are not of one value.
        let equal = |l: &[&Open]| l[0].pattern.is_none() || l.len() == 1 && !l[0].is_plain();
        let sure = lines.into_iter().zip(all).filter(|(l, own)| equal(l) && l.len() == own.len() && alone(own));
        sure.flat_map(|(line, own)| line.into_iter().zip(own)).collect()
    }

    /// Puts a part onto a place, on one side of the board if that is known. False if
    /// another part has taken it.
    fn stand(&mut self, library: &mut Library, open: &Open, place: &Place, side: Option<Face>) -> bool {
        if !self.is_free(place) {
            return false;
        }
        if place.pattern.is_some() {
            self.list[open.i].side = side;
            self.own(library, open.i, &place.ground);
            return true;
        }
        let here = |f: &&Fit| side.is_none_or(|s| f.layer == s);
        let best = place.ways.iter().filter(|(k, _)| open.options.contains_key(k)).filter_map(|(k, fits)| {
            let poses: Vec<Fit> = fits.iter().filter(here).cloned().collect();
            let off = poses.iter().map(|f| f.off).reduce(f64::min)?;
            Some((off, *k, poses))
        });
        let Some((_, (ty, footprint), poses)) = best.min_by(|a, b| a.0.total_cmp(&b.0)) else { return false };
        self.take(open.i, open.certain, &open.options, (ty, footprint, poses));
        true
    }

    /// The places as somebody sees them who looks for the pads beside a designator.
    fn sites(&self, library: &Library, places: &[Place]) -> Vec<Site> {
        let mut out = Vec::new();
        for (of, place) in places.iter().enumerate() {
            for layer in Face::ALL {
                let first = &self.field.lands[place.ground[0]];
                if let Some((_, sides)) = place.pattern.as_ref().filter(|_| first.hole.is_some() || first.layer == layer) {
                    out.push(Site { of, layer, sides: sides.clone() });
                }
                let seen = place.ways.iter().find_map(|(k, fits)| Some((*k, fits.iter().find(|f| f.layer == layer)?)));
                if let Some(((ty, footprint), fit)) = seen {
                    out.push(Site { of, layer, sides: sides(library, ty, footprint, fit) });
                }
            }
        }
        out
    }
}

/// What the open parts need, each once.
fn patterns<T: PartialEq>(open: &[Open], of: impl Fn(Pattern) -> Option<T>) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    for t in open.iter().filter_map(|o| of(o.pattern?)) {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

/// Distance between two pads that lie in line with their own sides, and whether each is
/// not longer than wide, seen from the other.
fn across(a: &Land, b: &Land) -> Option<(f64, bool)> {
    let angle = (b.at.1 - a.at.1).atan2_(b.at.0 - a.at.0).to_degrees();
    let mut facing = true;
    for l in [a, b] {
        let quarters = (turn(l.form.rot, angle) / 90.0).round();
        if turn(l.form.rot + 90.0 * quarters, angle).abs() > 1.0 {
            return None;
        }
        let (long, wide) = if quarters as i32 % 2 == 0 { (l.form.w, l.form.h) } else { (l.form.h, l.form.w) };
        facing &= long < 1.1 * wide;
    }
    Some((distance(a.at, b.at), facing))
}

/// What a part takes of the board that stands on two pads: these and its body.
fn room(a: &Land, b: &Land, apart: &Apart) -> Vec<Shape> {
    let middle = ((a.at.0 + b.at.0) / 2.0, (a.at.1 + b.at.1) / 2.0);
    let angle = (b.at.1 - a.at.1).atan2_(b.at.0 - a.at.0).to_degrees();
    let wide = a.form.w.max(a.form.h);
    let pads = (distance(a.at, b.at) + wide, wide);
    [Some(pads), apart.body].into_iter().flatten().map(|size| Shape::rect(middle, size, angle, 0.0)).collect()
}

/// Parts of the list that are not on the board, if they are too many for a list of this
/// board. It names most parts of its list, and has their pads `beside` the names.
fn astray<'a>(library: &Library, open: &'a [Open], places: &[Place], beside: impl Fn(&Open) -> Option<bool>) -> Option<Vec<&'a Open>> {
    let named = open.iter().filter(|o| beside(o).is_some()).count();
    let is_here = |o: &&Open| beside(o).unwrap_or_else(|| 2 * named <= open.len() && places.iter().any(|p| p.suits(o)));
    // Chips tell more than resistors, whose pads fit everywhere.
    let is_chip = |o: &Open| {
        let mut patterns = o.options.keys().map(|(ty, f)| library.types[*ty].footprint(*f));
        !o.is_plain() && patterns.all(|p| p.pads.len() > 2)
    };
    let out: Vec<&Open> = open.iter().filter(|o| !is_here(o)).collect();
    let (chips, lost) = (open.iter().filter(|o| is_chip(o)).count(), out.iter().filter(|o| is_chip(o)).count());
    (out.len() > 1 && 3 * out.len() > open.len() || lost > 1 && 2 * lost >= chips).then_some(out)
}

/// Lines of the list for one and the same part.
fn lines(open: &[Open]) -> Vec<Vec<&Open>> {
    let mut out: Vec<Vec<&Open>> = Vec::new();
    for o in open {
        match out.iter_mut().find(|l| l[0].options == o.options && l[0].pattern == o.pattern) {
            Some(line) => line.push(o),
            None => out.push(vec![o]),
        }
    }
    out
}
