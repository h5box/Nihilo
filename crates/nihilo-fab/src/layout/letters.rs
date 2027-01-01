//! Texts on the silkscreen: those of the source, and the designators of parts,
//! as many as there is room for.

mod side;
pub(crate) mod spots;

use nihilo_geom::{Point, Rect, font, place, surface};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use side::{Names, Side, Text};
use spots::{Spot, along, beside, field, turned};
use std::collections::BTreeSet;

/// Between a text and what it names.
const GAP_MM: f64 = 0.15;
/// Between two texts.
const TEXT_GAP_MM: f64 = 0.2;
/// How far from its pad a text of the source may be.
const REACH_MM: f64 = 10.0;
/// What it costs that the name of a pin is out of line with those of the others.
const OUT_OF_LINE: f64 = 10.0;
/// What a board is worse by for every part without its designator.
const NAMELESS: f64 = 2.0;
/// What a text is worth in millimetres of distance: a text of the source, the
/// designator of a part that is soldered by hand, that of a part with more than two contacts, any other.
/// Whoever looks for a fault starts from the connector or the chip, and resistors are many.
const WORTH: [f64; 4] = [1000.0, 200.0, 60.0, 12.0];
/// What it costs that the designators of two neighbours in a row of like parts
/// stand on different sides of them.
const ODD: f64 = 0.6;

struct Label {
    text: String,
    layer: Face,
    worth: f64,
    /// Where it can stand, the best one first.
    choices: Vec<Choice>,
    /// The middle of what it names.
    home: Point,
    /// Labels of its neighbours in a row of like parts.
    row: Vec<usize>,
}

struct Choice {
    at: (f64, f64),
    rot_deg: f64,
    bounds: Rect,
    cost: f64,
}

pub struct Letters {
    pub texts: Vec<SilkText>,
    /// Texts of the source, and designators of parts that are soldered by hand,
    /// that found no place or cannot be read in theirs.
    pub lost: usize,
    /// What they are worse than they could be, in millimetres of track.
    pub cost: f64,
}

/// The texts of a finished layout.
pub fn letters(d: &Design, l: &Layout) -> Letters {
    let sides = Face::ALL.map(|layer| Side::new(d, l, layer));
    let mut labels = texts(d, l, &sides);
    labels.extend(designators(d, l, &sides, labels.len()));
    let chosen = assign(&labels);
    let print = |(l, c): (&Label, Option<usize>)| {
        let c = &l.choices[c?];
        Some(SilkText { text: l.text.clone(), face: l.layer, x_mm: c.at.0, y_mm: c.at.1, rot_deg: c.rot_deg })
    };
    let nowhere = labels.iter().zip(&chosen).filter(|(l, c)| l.worth >= WORTH[1] && c.is_none()).count();
    let lost = nowhere + d.board.texts.iter().filter(|t| is_lost(d, t, &sides)).count();
    let cost = |(l, c): (&Label, &Option<usize>)| match c {
        Some(c) if l.worth >= WORTH[1] => l.choices[*c].cost,
        Some(_) => 0.0,
        None => NAMELESS,
    };
    let cost = labels.iter().zip(&chosen).map(cost).sum();
    Letters { texts: labels.iter().zip(chosen).filter_map(print).collect(), lost, cost }
}

/// Width and height with the pen, and how far its middle is above that of the
/// capital letters.
fn size(text: &str, rules: &DesignRules) -> ((f64, f64), f64) {
    let points = font::strokes(text).concat();
    let Some(b) = Rect::around(points) else { return ((0.0, 0.0), 0.0) };
    let mm = |v: f64| v * rules.silk_text_mm;
    // Texts are centred already across.
    let w = 2.0 * mm(b.max.0.max(-b.min.0)) + rules.silk_width_mm;
    ((w, mm(b.max.1 - b.min.1) + rules.silk_width_mm), mm(b.max.1 + b.min.1) / 2.0)
}

/// The room of a text whose capital letters are centred there.
fn there(d: &Design, text: &str, at: (f64, f64), rot_deg: f64) -> Text<'static> {
    let (size, above) = size(text, &d.board.rules);
    let (dx, dy) = Placement { part: 0, x_mm: 0.0, y_mm: 0.0, rot_deg, face: Face::Top }.apply((0.0, above));
    Text::turned((at.0 + dx, at.1 + dy), size, rot_deg)
}

/// Whether a text of the source is where nobody can read it.
fn is_lost(d: &Design, t: &BoardText, sides: &[Side; 2]) -> bool {
    match t.place {
        TextPlace::At { x_mm, y_mm, rot_deg } => !sides[0].readable(&there(d, &t.text, (x_mm, y_mm), rot_deg)),
        TextPlace::Near { .. } => false,
    }
}

/// Texts of the source.
fn texts(d: &Design, l: &Layout, sides: &[Side; 2]) -> Vec<Label> {
    let one = |t: &BoardText| {
        let layer = surface::text_face(d, l, t);
        let mut label = Label { text: t.text.clone(), layer, worth: WORTH[0], choices: Vec::new(), home: (0.0, 0.0), row: Vec::new() };
        match t.place {
            TextPlace::At { x_mm, y_mm, rot_deg } => {
                let bounds = there(d, &t.text, (x_mm, y_mm), rot_deg).bounds;
                label.choices = vec![Choice { at: (x_mm, y_mm), rot_deg, bounds, cost: 0.0 }];
            }
            TextPlace::Near { part, pin } => {
                let Some(at) = l.placement(part) else { return label };
                let pads = pin.map_or(Vec::new(), |pin| pads_of(d, PinRef { part, pin }));
                let names = if pads.is_empty() { Names::Part(part) } else { Names::Pads(part, &pads) };
                let spots = |size: (f64, f64)| match &pads[..] {
                    [] => {
                        let plan = sides[at.face.index()].plan(part).expect("the part is on this side");
                        along((plan.min, plan.max), size, GAP_MM)
                    }
                    _ => pads.iter().flat_map(|i| field(middle(d, at, *i), size, REACH_MM)).collect(),
                };
                label.choices = choices(d, &sides[layer.index()], &Print { text: &t.text, layer, names, under: false }, spots);
            }
        }
        label
    };
    let mut labels: Vec<Label> = d.board.texts.iter().map(one).collect();
    let at_pins = |t: &BoardText| match t.place {
        TextPlace::Near { part, pin: Some(_) } => Some((part, surface::text_face(d, l, t))),
        _ => None,
    };
    for (part, layer) in d.board.texts.iter().filter_map(at_pins).collect::<BTreeSet<(PartId, Face)>>() {
        if let Some(at) = l.placement(part) {
            line_up(d, at, layer, sides, &mut labels);
        }
    }
    labels
}

fn pads_of(d: &Design, r: PinRef) -> Vec<usize> {
    let fp = d.footprint(r.part);
    (0..fp.pads.len()).filter(|i| d.pad_pin(r.part, &fp.pads[*i]) == Some(r)).collect()
}

fn middle(d: &Design, at: &Placement, pad: usize) -> (f64, f64) {
    let pad = &d.footprint(at.part).pads[pad];
    at.apply((pad.x, pad.y))
}

/// Gives the names of several pins of a part on one side of the board a common side, distance and
/// direction, if there is one where all can be printed.
fn line_up(d: &Design, at: &Placement, layer: Face, sides: &[Side; 2], labels: &mut [Label]) {
    /// Of [`beside`].
    const WAYS: usize = 8;
    const STEP: f64 = 0.1;
    const STEPS: usize = 20;
    let plan = sides[at.face.index()].plan(at.part).expect("the part is on this side");
    let named = |t: &BoardText| match t.place {
        TextPlace::Near { part, pin: Some(pin) } if part == at.part => Some(pads_of(d, PinRef { part, pin })),
        _ => None,
    };
    let here = d.board.texts.iter().enumerate().filter(|(i, _)| labels[*i].layer == layer);
    let own: Vec<(usize, Vec<usize>)> = here.filter_map(|(i, t)| Some((i, named(t)?))).collect();
    if own.len() < 2 || own.iter().any(|(_, pads)| pads.is_empty()) {
        return;
    }
    let one = |(i, pads): &(usize, Vec<usize>), way: usize, more: f64| {
        let spot = |size| {
            let s = beside(middle(d, at, pads[0]), (plan.min, plan.max), size, GAP_MM + more)[way];
            vec![Spot { cost: s.cost + more, ..s }]
        };
        let print = Print { text: &labels[*i].text, layer, names: Names::Pads(at.part, pads), under: false };
        choices(d, &sides[layer.index()], &print, spot).pop()
    };
    let lines = (0..WAYS).flat_map(|way| (0..=STEPS).map(move |k| (way, k as f64 * STEP)));
    let whole = lines.filter_map(|(way, more)| own.iter().map(|o| one(o, way, more)).collect::<Option<Vec<Choice>>>());
    let apart = |line: &Vec<Choice>| {
        let clear = |(i, c): (usize, &Choice)| line[..i].iter().all(|o| !o.bounds.grown(TEXT_GAP_MM).touches(&c.bounds));
        line.iter().enumerate().all(clear)
    };
    let worst = |line: &Vec<Choice>| line.iter().map(|c| c.cost).fold(0.0, f64::max);
    let line = whole.filter(apart).min_by(|a, b| worst(a).total_cmp(&worst(b)));
    let least = line.as_ref().map_or(0.0, worst);
    for (i, _) in &own {
        for c in &mut labels[*i].choices {
            c.cost += least + OUT_OF_LINE;
        }
    }
    for ((i, _), choice) in own.iter().zip(line.into_iter().flatten()) {
        labels[*i].choices.insert(0, choice);
    }
}

/// The parts whose name found no room on the board.
pub fn unnamed<'l>(d: &Design, l: &'l Layout) -> Vec<&'l Placement> {
    let parts = l.placements.iter().zip(named_already(d, l)).filter(|(_, named)| !named).map(|(p, _)| p);
    parts.filter(|p| !l.texts.iter().any(|t| t.text == d.parts[p.part].refdes)).collect()
}

/// So near to bare copper a text of the source says what it is.
const BESIDE_MM: f64 = 1.5;

/// For every placement whether it is bare copper of which the source names each contact: nobody buys it or puts it on, so `TP3` beside `BAT+`
/// says nothing to anybody.
pub fn named_already(d: &Design, l: &Layout) -> Vec<bool> {
    let bare = |p: &Placement| d.is_bare(p.part);
    let yards: Vec<Option<Rect>> =
        l.placements.iter().map(|p| bare(p).then(|| place::rect(p, &d.footprint(p.part).courtyard).bounds())).collect();
    let mut words = vec![0; yards.len()];
    for t in &d.board.texts {
        let face = surface::text_face(d, l, t);
        let named = match t.place {
            TextPlace::Near { part, .. } => l.placements.iter().position(|p| p.part == part),
            TextPlace::At { x_mm, y_mm, rot_deg } => {
                let text = there(d, &t.text, (x_mm, y_mm), rot_deg).bounds;
                let far = |b: &Rect| {
                    let gap = |a: f64, b: f64| a.max(b).max(0.0);
                    gap(b.min.0 - text.max.0, text.min.0 - b.max.0).hypot_(gap(b.min.1 - text.max.1, text.min.1 - b.max.1))
                };
                let near = yards.iter().enumerate().filter(|(k, _)| l.placements[*k].face == face);
                let near = near.filter_map(|(k, b)| Some((far(b.as_ref()?), k))).filter(|(mm, _)| *mm <= BESIDE_MM);
                near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, k)| k)
            }
        };
        if let Some(k) = named {
            words[k] += 1;
        }
    }
    l.placements.iter().zip(words).map(|(p, n)| bare(p) && n >= d.def(p.part).pins.len()).collect()
}

/// `first` is the number of the first of these labels.
fn designators(d: &Design, l: &Layout, sides: &[Side; 2], first: usize) -> Vec<Label> {
    let rows = rows(d, &l.placements);
    let named = named_already(d, l);
    let one = |(k, p): (usize, &Placement)| {
        let part = &d.parts[p.part];
        let side = &sides[p.face.index()];
        let plan = side.plan(p.part).expect("the part is on this side");
        let around = |b: Rect| move |size: (f64, f64)| along((b.min, b.max), size, GAP_MM);
        let print = |under: bool| Print { text: &part.refdes, layer: p.face, names: Names::Part(p.part), under };
        let worth = match part.source.by_hand {
            true => WORTH[1],
            false if part.pins.len() > 2 => WORTH[2],
            false => WORTH[3],
        };
        let mut choices = if named[k] { Vec::new() } else { choices(d, side, &print(false), around(plan)) };
        if choices.is_empty() && part.source.by_hand {
            // Whoever solders it sees until then what is printed below its body.
            let yard = place::rect(p, &d.footprint(p.part).courtyard).bounds();
            choices = self::choices(d, side, &print(true), around(yard));
        }
        let home = ((plan.min.0 + plan.max.0) / 2.0, (plan.min.1 + plan.max.1) / 2.0);
        let row = rows[k].iter().map(|n| first + n).collect();
        Label { text: part.refdes.clone(), layer: p.face, worth, choices, home, row }
    };
    l.placements.iter().enumerate().map(one).collect()
}

/// For every placement its neighbours in rows and columns of like parts.
fn rows(d: &Design, all: &[Placement]) -> Vec<Vec<usize>> {
    /// Farther apart nobody sees a row.
    const FAR_MM: f64 = 15.0;
    const EXACT_MM: f64 = 0.01;
    let kind = |p: &Placement| (d.parts[p.part].def, d.parts[p.part].footprint, p.face);
    let next = |p: &Placement, (x, y): (f64, f64)| {
        let ahead = |q: &Placement| {
            let (dx, dy) = (q.x_mm - p.x_mm, q.y_mm - p.y_mm);
            let (along, aside) = (dx * x + dy * y, dx * y - dy * x);
            (kind(p) == kind(q) && along > 0.0 && along < FAR_MM && aside.abs() < EXACT_MM).then_some(along)
        };
        let row = all.iter().enumerate().filter_map(|(k, q)| Some((k, ahead(q)?)));
        row.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, _)| k)
    };
    let ways = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];
    all.iter().map(|p| ways.iter().filter_map(|w| next(p, *w)).collect()).collect()
}

/// Where nobody would take the name of a pin for that of another pin of its part:
/// for every one of the spots, which are given for the width and height of the text.
pub fn names_pin(
    d: &Design,
    at: &Placement,
    layer: Face,
    pads: &[usize],
    text: &str,
    spots: impl Fn((f64, f64)) -> Vec<Spot>,
) -> Vec<bool> {
    let side = Side::of_pads(d, at, layer);
    let print = Print { text, layer, names: Names::Pads(at.part, pads), under: false };
    let count = spots(size(text, &d.board.rules).0).len();
    (0..count).map(|k| !choices(d, &side, &print, |size| vec![spots(size)[k]]).is_empty()).collect()
}

/// A text that looks for a place.
struct Print<'a> {
    text: &'a str,
    layer: Face,
    names: Names<'a>,
    /// It may stand below the body of its part.
    under: bool,
}

/// The spots where a text can be read and understood, the best one first. `spots`
/// gets its width and height.
fn choices(d: &Design, side: &Side, p: &Print, spots: impl Fn((f64, f64)) -> Vec<Spot>) -> Vec<Choice> {
    let (size, above) = size(p.text, &d.board.rules);
    // Seen from below as from above, upright letters read from the right. Letters
    // with a tail are off the middle of the capitals.
    let laid = |upright: bool| match (upright, p.layer) {
        (false, _) => (0.0, (0.0, -above)),
        (true, Face::Top) => (90.0, (above, 0.0)),
        (true, Face::Bottom) => (-90.0, (-above, 0.0)),
    };
    let strokes = [false, true].map(|upright| {
        let (rot_deg, (x_mm, y_mm)) = laid(upright);
        surface::letters(&SilkText { text: p.text.into(), face: p.layer, x_mm, y_mm, rot_deg }, &d.board.rules)
    });
    let one = |s: &Spot| {
        let round = |v: f64| (v * 100.0).round() / 100.0;
        let centre = (round(s.at.0), round(s.at.1));
        let text = Text::new(centre, turned(size, s.upright)).written(&strokes[usize::from(s.upright)]);
        let cost = side.cost(&text, p.names, p.under)? + s.cost;
        let (rot_deg, (dx, dy)) = laid(s.upright);
        Some(Choice { at: (centre.0 + dx, centre.1 + dy), rot_deg, bounds: text.bounds, cost })
    };
    let mut out: Vec<Choice> = spots(size).iter().filter_map(one).collect();
    out.sort_by(|a, b| a.cost.total_cmp(&b.cost).then(a.at.0.total_cmp(&b.at.0)).then(a.at.1.total_cmp(&b.at.1)));
    out
}

/// One choice for every label that finds one. Those that are worth most come
/// first, then those that have the fewest places to go.
fn assign(labels: &[Label]) -> Vec<Option<usize>> {
    const ROUNDS: usize = 6;
    let mut a = Assignment { labels, chosen: vec![None; labels.len()] };
    let mut order: Vec<usize> = (0..labels.len()).collect();
    order.sort_by(|i, j| labels[*j].worth.total_cmp(&labels[*i].worth).then(labels[*i].choices.len().cmp(&labels[*j].choices.len())));
    for i in &order {
        a.chosen[*i] = a.best(*i);
    }
    for _ in 0..ROUNDS {
        let mut changed = false;
        for i in &order {
            changed |= a.improve(*i);
        }
        if !changed {
            break;
        }
    }
    a.chosen
}

struct Assignment<'a> {
    labels: &'a [Label],
    chosen: Vec<Option<usize>>,
}

impl Assignment<'_> {
    /// Labels in the way of a choice.
    fn blockers(&self, i: usize, choice: usize) -> impl Iterator<Item = usize> + '_ {
        let (own, room) = (&self.labels[i], self.labels[i].choices[choice].bounds.grown(TEXT_GAP_MM));
        (0..self.labels.len()).filter(move |j| {
            let other = &self.labels[*j];
            let taken = self.chosen[*j].map(|c| &other.choices[c].bounds);
            *j != i && other.layer == own.layer && taken.is_some_and(|b| b.touches(&room))
        })
    }

    /// The best choice that nothing is in the way of.
    fn best(&self, i: usize) -> Option<usize> {
        let mut best: Option<(usize, f64)> = None;
        for (c, choice) in self.labels[i].choices.iter().enumerate() {
            let least = best.map_or(f64::INFINITY, |b| b.1);
            if choice.cost >= least {
                break;
            }
            let price = self.price(i, c);
            if price < least && self.blockers(i, c).next().is_none() {
                best = Some((c, price));
            }
        }
        best.map(|b| b.0)
    }

    /// What a choice costs, seen together with the neighbours in the row.
    fn price(&self, i: usize, choice: usize) -> f64 {
        let own = &self.labels[i];
        let seen = |l: &Label, c: &Choice| {
            let (min, max) = (c.bounds.min, c.bounds.max);
            (c.rot_deg, (min.0 + max.0) / 2.0 - l.home.0, (min.1 + max.1) / 2.0 - l.home.1)
        };
        let here = seen(own, &own.choices[choice]);
        let odd = |j: &&usize| {
            let other = &self.labels[**j];
            let there = self.chosen[**j].map(|c| seen(other, &other.choices[c]));
            // Where one is longer than the other, flush ends are half a letter apart.
            there.is_some_and(|t| t.0 != here.0 || (t.1 - here.1).abs() > 0.5 || (t.2 - here.2).abs() > 0.5)
        };
        own.choices[choice].cost + ODD * own.row.iter().filter(odd).count() as f64
    }

    fn cost(&self, i: usize) -> f64 {
        self.chosen[i].map_or(self.labels[i].worth, |c| self.price(i, c))
    }

    /// Finds a better place, also by sending a few others elsewhere if that pays.
    fn improve(&mut self, i: usize) -> bool {
        const MOST: usize = 3;
        let (before, now) = (self.chosen[i], self.cost(i));
        let better = self.labels[i].choices.iter().take_while(|c| c.cost < now).count();
        for c in 0..better {
            let others: Vec<usize> = self.blockers(i, c).collect();
            if others.len() > MOST {
                continue;
            }
            let sum = |a: &Self| a.cost(i) + others.iter().map(|j| a.cost(*j)).sum::<f64>();
            let (paid, places) = (sum(self), others.iter().map(|j| self.chosen[*j]).collect::<Vec<_>>());
            for j in &others {
                self.chosen[*j] = None;
            }
            self.chosen[i] = Some(c);
            for j in &others {
                self.chosen[*j] = self.best(*j);
            }
            if sum(self) < paid - 1e-9 {
                return true;
            }
            self.chosen[i] = before;
            for (j, was) in others.iter().zip(places) {
                self.chosen[*j] = was;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
