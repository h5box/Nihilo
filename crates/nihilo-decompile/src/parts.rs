//! Which part stands on which pads.

use nihilo_ir::math::Exact as _;
mod around;
mod claims;
mod guess;
mod labels;
pub mod own;
mod promise;
mod set;
mod turns;
mod unplaced;

pub use claims::some;

use crate::board::Board;
use crate::geometry::distance;
use crate::library::{Candidate, Library};
use crate::register::Spot;
use crate::search::{ALIKE, Field, Fit, SAME, Slack, Where, placed, turn};
use crate::silk::Writing;
use crate::tables::{Listed, Lists};
use crate::values;
use nihilo_geom::Point;
use nihilo_ir::{Diag, Diags, PadKind, PartClass, PinKind};
use std::collections::{BTreeMap, BTreeSet};

/// A part whose place, angle and pads are known.
#[derive(Clone, Debug)]
pub struct Part {
    pub designator: String,
    /// Index in [`Found::list`].
    pub listed: Option<usize>,
    pub ty: usize,
    pub footprint: usize,
    /// Rows of the catalog that it may be, in their order. Empty where the type
    /// has none or where the row is not known.
    pub rows: Vec<usize>,
    pub fit: Fit,
    /// The number means this type and no other.
    pub certain: bool,
    /// It could as well stand the other way round.
    pub turnable: bool,
    /// Nothing tells on which side of its holes it stands.
    pub side_assumed: bool,
    /// No list has it: its pads alone say what it is.
    pub by_pads: bool,
}

#[derive(Default)]
pub struct Found {
    pub parts: Vec<Part>,
    /// What the lists and the files say, one entry for each part.
    pub list: Vec<Listed>,
}

/// Farthest that a list may place a part from its pattern's middle, its origin or
/// its first pad.
const LIST_MM: f64 = 0.3;
/// Farthest that a drawing which is not that of the registry may lead astray the angle of a part.
const ASKEW_DEG: f64 = 5.0;

struct Finder<'a> {
    board: &'a Board,
    field: Field<'a>,
    list: Vec<Listed>,
    /// Where the lists have their parts.
    spots: Vec<Spot>,
    /// The part that every pad belongs to.
    owner: Vec<Option<usize>>,
    hole_used: Vec<bool>,
    /// Pads of each designator, where the files tell.
    named: BTreeMap<String, Vec<usize>>,
    parts: Vec<Part>,
    /// Other ways in which each part may stand.
    poses: Vec<Vec<Fit>>,
    /// The list is that of another board.
    foreign: bool,
    /// Parts of the list that it does not place: found by the designators on the board,
    /// and by the number of places that they fit.
    by_text: Vec<usize>,
    by_number: Vec<usize>,
}

/// Copper by the number of its net, with a pin that is on it.
pub fn pin_on(board: &Board, found: &Found, library: &Library) -> BTreeMap<usize, (usize, usize)> {
    let mut pin_on = BTreeMap::new();
    for (p, part) in found.parts.iter().enumerate() {
        let t = &library.types[part.ty];
        for (pad, land) in t.footprint(part.footprint).pads.iter().zip(&part.fit.lands) {
            let copper = land.and_then(|l| board.lands.pads[l].net);
            let pin = t.def.pins.iter().position(|pin| pin.pads.contains(&pad.num));
            if let (Some(copper), Some(pin)) = (copper, pin) {
                pin_on.entry(copper).or_insert((p, pin));
            }
        }
    }
    pin_on
}

pub fn find(board: &Board, lists: Lists, writings: &[Writing], library: &mut Library, notes: &mut Diags) -> Found {
    let field = Field::new(&board.lands.pads, &board.holes);
    let spots = crate::register::register(&lists.parts, &field, board.outline.min, notes);
    let mut finder = Finder {
        board,
        owner: vec![None; field.lands.len()],
        hole_used: vec![false; board.holes.len()],
        named: BTreeMap::new(),
        field,
        list: lists.parts,
        spots,
        parts: Vec::new(),
        poses: Vec::new(),
        foreign: false,
        by_text: Vec::new(),
        by_number: Vec::new(),
    };
    finder.names();
    finder.known(library, notes);
    finder.unplaced(library, writings, notes);
    finder.patterns(library, 3);
    finder.claimed(library, notes);
    finder.patterns(library, 1);
    finder.rest(library, writings, notes);
    finder.turn(library, notes);
    finder.label(library, writings);
    finder.adopt(library);
    finder.tell_places(notes);
    finder.unlisted(library, notes);
    finder.missing(library, notes);
    Found { parts: finder.parts, list: finder.list }
}

/// A resistor, capacitor or inductor with a value that its number does not stand for.
fn contradiction(library: &Library, l: &Listed, c: &Candidate) -> Option<Diag> {
    let is_a = |class: &PartClass| l.designator.strip_prefix(class.prefix()).is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()));
    let class = [PartClass::Resistor, PartClass::Capacitor, PartClass::Inductor].into_iter().find(is_a)?;
    let said = values::of_class(&l.value, class)?.value?;
    let t = &library.types[c.ty];
    let is = c.row.map_or("", |r| t.rows[r].get("value"));
    if t.def.class == class && values::loose(is).is_none_or(|v| values::equal(v, said)) {
        return None;
    }
    let number = if l.lcsc.is_empty() { &l.mpn } else { &l.lcsc };
    let what = if is.is_empty() { t.def.name.clone() } else { format!("{}({is})", t.def.name) };
    let text = format!("{}: the list says `{}`, but {number} is a {what}, and the number is taken", l.designator, l.value);
    Some(Diag::warning("D013", text).about(&l.designator).help("look at the old board which of the two is right"))
}

/// A type and size that a line of the list may mean, with the rows it may be.
type Options = BTreeMap<(usize, usize), Vec<usize>>;
/// A type, one of its footprints, and the ways in which that fits.
type Offer = (usize, usize, Vec<Fit>);

impl Finder<'_> {
    /// Pads by the part that the files say they belong to. Such a part is as good
    /// as one on a list.
    fn names(&mut self) {
        for (i, l) in self.field.lands.iter().enumerate() {
            if let Some(part) = &l.label.part {
                self.named.entry(part.clone()).or_default().push(i);
            }
        }
        let listed: BTreeSet<&str> = self.list.iter().map(|l| l.designator.as_str()).collect();
        let new: Vec<Listed> = self
            .named
            .keys()
            .filter(|n| !listed.contains(n.as_str()))
            .map(|n| Listed { designator: n.clone(), ..Default::default() })
            .collect();
        self.spots.resize(self.list.len() + new.len(), Spot::default());
        self.list.extend(new);
        self.list.iter_mut().for_each(|l| l.designator = l.designator.trim().to_string());
    }

    fn done(&self, i: usize) -> bool {
        self.parts.iter().any(|p| p.listed == Some(i))
    }

    /// Parts whose number or value the registry knows.
    fn known(&mut self, library: &Library, notes: &mut Diags) {
        let mut wanted: Vec<(usize, bool, Options)> = Vec::new();
        for (i, l) in self.list.iter().enumerate().filter(|(_, l)| !l.absent) {
            let candidates = library.identify(l);
            let certain = candidates.first().is_some_and(|c| c.certain);
            if let Some(c) = candidates.first().filter(|_| certain) {
                notes.0.extend(contradiction(library, l, c));
            }
            let options = options(library, &candidates);
            if !options.is_empty() {
                wanted.push((i, certain, options));
            }
        }
        // Large patterns first: a small one may fit onto a part of theirs.
        let size = |o: &Options| o.keys().map(|(ty, f)| library.types[*ty].footprint(*f).pads.len()).max().unwrap_or(0);
        wanted.sort_by_key(|(i, _, o)| (std::cmp::Reverse(size(o)), *i));
        for (i, certain, options) in &wanted {
            if !self.settle(library, *i, *certain, options) && *certain {
                self.misfit(library, *i, options, notes);
            }
        }
    }

    /// Puts a listed part onto its pads; false if none fit.
    fn settle(&mut self, library: &Library, i: usize, certain: bool, options: &Options) -> bool {
        let own = self.named.get(&self.list[i].designator);
        let place = self.spots[i].at;
        if own.is_none() && place.is_none() {
            return false;
        }
        let free = |l: usize| self.owner[l].is_none() && own.is_none_or(|o| o.contains(&l));
        let mut best: Option<(f64, Offer)> = None;
        for slack in [SAME, self.slack(i, certain)] {
            for (ty, footprint) in options.keys() {
                let pattern = library.types[*ty].footprint(*footprint);
                let reach = pattern.pads.iter().map(|p| p.x.hypot_(p.y)).fold(0.0, f64::max) + 5.0;
                let around = place.filter(|_| own.is_none()).map_or(Where::Anywhere, |p| Where::Near(p, reach));
                let fits = self.field.fits(pattern, slack, around, &free);
                for fit in &fits {
                    let off = place.map_or(0.0, |p| self.off(library, *ty, *footprint, fit, p));
                    if own.is_none() && (off > LIST_MM || !self.is_straight(i, fit)) {
                        continue;
                    }
                    let score = off + fit.off;
                    if best.as_ref().is_none_or(|b| score < b.0 - 1e-6) {
                        let ground = fit.ground();
                        let poses = fits.iter().filter(|f| f.ground() == ground).cloned().collect();
                        best = Some((score, (*ty, *footprint, poses)));
                    }
                }
            }
            if best.is_some() {
                break;
            }
        }
        let Some((_, offer)) = best else { return false };
        self.take(i, certain, options, offer);
        true
    }

    /// Nobody knows yet how the list counts angles, but both signs and quarters more or less are the same lines. Pads
    /// of several parts may lie like those of one that stands askew.
    fn is_straight(&self, i: usize, fit: &Fit) -> bool {
        let quarter = |angle: f64| turn(4.0 * angle, 0.0).abs() < 4.0 * ASKEW_DEG;
        self.list[i].rot.is_none_or(|r| quarter(fit.rot - r) || quarter(fit.rot + r))
    }

    /// The offer is the part on the list.
    fn take(&mut self, i: usize, certain: bool, options: &Options, (ty, footprint, poses): Offer) {
        let part = Part {
            designator: self.list[i].designator.clone(),
            listed: Some(i),
            ty,
            footprint,
            rows: options[&(ty, footprint)].clone(),
            fit: poses[0].clone(),
            certain,
            turnable: false,
            side_assumed: false,
            by_pads: false,
        };
        self.add(part, poses);
    }

    /// The same part may be drawn differently; without its number the sizes have to
    /// agree better.
    fn slack(&self, i: usize, certain: bool) -> Slack {
        if certain || values::size_code(&self.list[i].footprint).is_some() { ALIKE } else { Slack { place: 0.1, shape: 0.2, round: false } }
    }

    /// Distance between a place on the list and the point of the part it may mean.
    fn off(&self, library: &Library, ty: usize, footprint: usize, fit: &Fit, p: Point) -> f64 {
        let t = &library.types[ty];
        let f = t.footprint(footprint);
        let frame = t.source.cpl.unwrap_or_default();
        let b =
            nihilo_geom::Rect::around(f.pads.iter().flat_map(|p| [(p.x - p.w / 2.0, p.y - p.h / 2.0), (p.x + p.w / 2.0, p.y + p.h / 2.0)]));
        let middle = b.map_or((0.0, 0.0), |b| ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0));
        let first = f.pads.iter().find(|p| p.kind == PadKind::Tht).map(|p| (p.x, p.y));
        [Some((0.0, 0.0)), Some((frame.x_mm, frame.y_mm)), Some(middle), first]
            .into_iter()
            .flatten()
            .map(|q| distance(placed(fit.at, fit.rot, fit.layer, q), p))
            .fold(f64::MAX, f64::min)
    }

    fn add(&mut self, part: Part, poses: Vec<Fit>) {
        let n = self.parts.len();
        for l in part.fit.lands.iter().flatten() {
            self.owner[*l] = Some(n);
        }
        for h in &part.fit.holes {
            self.hole_used[*h] = true;
        }
        self.parts.push(part);
        self.poses.push(poses);
    }

    fn misfit(&self, library: &Library, i: usize, options: &Options, notes: &mut Diags) {
        let l = &self.list[i];
        if !self.named.contains_key(&l.designator) && self.spots[i].at.is_none() {
            return;
        }
        let Some((ty, _)) = options.keys().next() else { return };
        let number = if l.lcsc.is_empty() { &l.mpn } else { &l.lcsc };
        let text = format!(
            "{number} is a {} in the registry, but the pads where the list places {} are others",
            library.types[*ty].def.name, l.designator
        );
        notes.push(Diag::warning("D013", text).about(&l.designator).help("check the number and that the list belongs to this board"));
    }

    /// Patterns of the registry with at least so many pads on pads that nobody has
    /// claimed: parts that are soldered by hand are on no list.
    fn patterns(&mut self, library: &Library, least: usize) {
        let mut patterns: Vec<(usize, usize, usize)> = Vec::new();
        for (ty, t) in library.types.iter().enumerate().filter(|(_, t)| t.own.is_none()) {
            for (i, f) in t.def.footprints.iter().enumerate() {
                patterns.push((f.pads.len(), ty, i));
            }
        }
        patterns.retain(|(n, ..)| *n >= least);
        patterns.sort_by_key(|(n, ty, i)| (std::cmp::Reverse(*n), *ty, *i));
        for size in patterns.chunk_by(|a, b| a.0 == b.0) {
            // Several types may share a pattern.
            let mut offers: BTreeMap<Vec<usize>, Vec<Offer>> = BTreeMap::new();
            for (_, ty, footprint) in size {
                let pattern = library.types[*ty].footprint(*footprint);
                let free = |l: usize| self.owner[l].is_none();
                let mut by_ground: BTreeMap<Vec<usize>, Vec<Fit>> = BTreeMap::new();
                for fit in self.field.fits(pattern, SAME, Where::Anywhere, &free) {
                    if self.believable(library, *ty, *footprint, &fit) {
                        by_ground.entry(fit.ground()).or_default().push(fit);
                    }
                }
                for (ground, poses) in by_ground {
                    offers.entry(ground).or_default().push((*ty, *footprint, poses));
                }
            }
            self.prefer_listed(library, &mut offers);
            for (ground, types) in offers {
                if ground.iter().any(|l| self.owner[*l].is_some()) {
                    continue;
                }
                self.offer(library, &ground, types);
            }
        }
    }

    /// Where several types have the same pads, as a pin header and a display that stands on one, it is the one that the list
    /// still looks a place for, if it has as many of them as there are such places.
    fn prefer_listed(&self, library: &Library, offers: &mut BTreeMap<Vec<usize>, Vec<Offer>>) {
        let mut waiting: BTreeMap<usize, usize> = BTreeMap::new();
        for (i, l) in self.list.iter().enumerate() {
            if self.foreign || l.absent || l.at.is_some() || self.done(i) || self.named.contains_key(&l.designator) {
                continue;
            }
            let types: BTreeSet<usize> = library.identify(l).iter().filter(|c| c.certain).map(|c| c.ty).collect();
            for ty in types {
                *waiting.entry(ty).or_default() += 1;
            }
        }
        for (ty, count) in &waiting {
            let free = |ground: &[usize]| ground.iter().all(|l| self.owner[*l].is_none());
            let mut own: Vec<&mut Vec<Offer>> = offers
                .iter_mut()
                .filter(|(ground, types)| free(ground) && types.iter().any(|t| t.0 == *ty))
                .map(|(_, types)| types)
                .collect();
            // Two parts of the list for one place: nobody knows which of them it is.
            let shared = own.iter().any(|types| types.iter().any(|t| t.0 != *ty && waiting.contains_key(&t.0)));
            if own.len() == *count && !shared {
                own.iter_mut().for_each(|types| types.retain(|t| t.0 == *ty));
            }
        }
    }

    /// Takes a pattern for a part, if it can only be one.
    fn offer(&mut self, library: &Library, ground: &[usize], types: Vec<Offer>) {
        let label = self.field.lands[ground[0]].label.part.clone();
        let listed = label.as_ref().and_then(|l| self.list.iter().position(|e| e.designator == *l));
        if listed.is_some_and(|i| self.done(i)) {
            return;
        }
        // What the list says about it has been tried before.
        let another = |l: &Listed| l.absent || !l.lcsc.is_empty() || !l.mpn.is_empty() || values::is_product(&l.value);
        let unknown = listed.is_some_and(|i| another(&self.list[i]));
        let one = types.len() == 1 && library.types[types[0].0].rows.is_empty();
        if unknown || !one || label.is_none() && self.is_placed(library, &types[0]) {
            return;
        }
        let Some((ty, footprint, poses)) = types.into_iter().next() else { return };
        let designator = label.unwrap_or_default();
        let by_pads = listed.is_none_or(|i| self.spots[i].at.is_none() && self.list[i].value.is_empty());
        self.add(
            Part {
                designator,
                listed,
                ty,
                footprint,
                rows: Vec::new(),
                fit: poses[0].clone(),
                certain: false,
                turnable: false,
                side_assumed: false,
                by_pads,
            },
            poses,
        );
    }

    /// Whether the list has a part right there. Its number is another one, so these pads are for a part of its own.
    fn is_placed(&self, library: &Library, (ty, footprint, poses): &Offer) -> bool {
        self.list.iter().zip(&self.spots).enumerate().any(|(i, (l, spot))| {
            let there = |p: Point| self.off(library, *ty, *footprint, &poses[0], p) < LIST_MM;
            !self.done(i) && l.side.is_none_or(|s| s == poses[0].layer) && spot.at.is_some_and(there)
        })
    }

    /// Whether pads that look like a pattern can be that part: they are not a piece
    /// of a larger one, the files do not divide them, and the nets make sense.
    fn believable(&self, library: &Library, ty: usize, footprint: usize, fit: &Fit) -> bool {
        let lands = &self.field.lands;
        let ground = fit.ground();
        let parts: BTreeSet<&Option<String>> = ground.iter().map(|l| &lands[*l].label.part).collect();
        if parts.len() > 1 {
            return false;
        }
        if let Some(Some(name)) = parts.first() {
            return self.named.get(name).is_some_and(|all| all.len() == ground.len());
        }
        let pitch = ground
            .iter()
            .enumerate()
            .flat_map(|(i, a)| ground[..i].iter().map(move |b| distance(lands[*a].at, lands[*b].at)))
            .fold(f64::MAX, f64::min);
        let continues = |l: &usize| {
            let own = &lands[*l];
            self.field.near(own.at, 1.05 * pitch).into_iter().any(|o| {
                let other = &lands[o];
                let alike = (other.form.w - own.form.w).abs() < 0.05 && (other.form.h - own.form.h).abs() < 0.05;
                !ground.contains(&o)
                    && alike
                    && other.hole.is_some() == own.hole.is_some()
                    && self.owner[o].is_none()
                    && other.layer == own.layer
            })
        };
        if ground.len() > 2 && ground.iter().any(continues) {
            return false;
        }
        self.sensible(library, ty, footprint, fit)
    }

    /// No supply pin on ground, and one ground.
    fn sensible(&self, library: &Library, ty: usize, footprint: usize, fit: &Fit) -> bool {
        let t = &library.types[ty];
        let f = t.footprint(footprint);
        let of = |power: bool| {
            let kinds = |k: PinKind| if power { matches!(k, PinKind::PowerIn | PinKind::PowerOut) } else { k == PinKind::Ground };
            let mut nets = BTreeSet::new();
            for pin in t.def.pins.iter().filter(|p| kinds(p.kind)) {
                for (pad, land) in f.pads.iter().zip(&fit.lands) {
                    if let Some(l) = land
                        && pin.pads.contains(&pad.num)
                    {
                        nets.extend(self.field.lands[*l].net);
                    }
                }
            }
            nets
        };
        let (grounds, supplies) = (of(false), of(true));
        grounds.len() <= 1 && grounds.is_disjoint(&supplies)
    }

    /// Listed parts that stand nowhere.
    fn missing(&self, library: &Library, notes: &mut Diags) {
        let help = "a placement list, X2 attributes or readable designators on the silkscreen would tell; until then the source lacks it";
        // Designators with the same value.
        let mut nowhere: Vec<(String, Vec<&str>)> = Vec::new();
        for (i, l) in self.list.iter().enumerate() {
            if self.done(i) || l.absent || l.designator.is_empty() {
                continue;
            }
            // Screws and marks are on some lists too.
            let on_hole = self.spots[i].at.is_some_and(|p| self.board.holes.iter().any(|h| distance(h.from, p) < 0.5));
            if on_hole {
                continue;
            }
            let what = if l.value.is_empty() { String::new() } else { format!(" ({})", l.value) };
            if let Some(owner) = self.goes_with(&l.designator) {
                // The registry knows what else has to be bought for its own parts.
                if library.types[owner.ty].def.accessories.is_empty() {
                    let text =
                        format!("{}{what} goes with {} and has no pads of its own; the source lacks it", l.designator, owner.designator);
                    notes.push(Diag::note("D010", text).about(&l.designator));
                }
                continue;
            }
            let Some(p) = self.spots[i].at else {
                match nowhere.iter_mut().find(|(w, _)| *w == what) {
                    _ if self.foreign => {}
                    Some((_, names)) => names.push(&l.designator),
                    None => nowhere.push((what, vec![&l.designator])),
                }
                continue;
            };
            let text = format!("{}{what} is on the list, but at {} there are no pads left for it", l.designator, self.shown(p));
            notes.push(Diag::warning("D010", text).about(&l.designator).help("until it has a place, the source lacks it"));
        }
        let lines: Vec<String> = nowhere.iter().map(|(what, names)| format!("{}{what}", names.join(", "))).collect();
        let text = match nowhere.iter().map(|(_, names)| names.len()).sum() {
            0 => return,
            1 => format!("{} is on the list, but nothing says where it stands", lines[0]),
            _ => format!("{} are on the list, but nothing says where they stand", lines.join("; ")),
        };
        notes.push(Diag::warning("D010", text).help(help));
    }

    /// The part that a line such as `U3-1` belongs to: its pin header, or its socket.
    fn goes_with(&self, designator: &str) -> Option<&Part> {
        let (owner, _) = designator.rsplit_once('-').filter(|(_, n)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))?;
        self.parts.iter().find(|p| p.designator == owner)
    }

    /// A point as the new board counts, from its lower left corner.
    fn shown(&self, p: Point) -> String {
        let min = self.board.outline.min;
        format!("{:.2}, {:.2} mm", p.0 - min.0, p.1 - min.1)
    }
}

fn options(library: &Library, candidates: &[Candidate]) -> Options {
    let mut out = Options::new();
    for c in candidates {
        for f in library.types[c.ty].footprints(c.row) {
            out.entry((c.ty, f)).or_default().extend(c.row);
        }
    }
    out
}
