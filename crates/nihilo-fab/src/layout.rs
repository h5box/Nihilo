//! Places parts, routes connections, pours ground, puts letters where there is
//! room.

use nihilo_ir::math::Exact as _;
mod arranged;
mod back;
mod cool;
mod crew;
mod demands;
mod letters;
pub use letters::{named_already, unnamed};
mod pairs;
mod place;
mod pour;
mod reads;
mod remarks;
mod route;
mod spots;
mod vias;
mod warm;

pub use arranged::arranged;
use back::Flows;
pub use demands::{Most, Shown};
pub use reads::reads;
pub use remarks::remarks;
pub use route::{filled, route};
pub use vias::{pierced, silent_ground, unpierced};
pub use warm::said_of_ground;

use crate::drc::{Judge, drc};
use crew::{Crew, news};
use nihilo_ir::{BoardSpec, BoardText, Design, Diags, Layout, NetId, Placement, TextPlace, Track, Unit, format_si};
use place::{Found, Placer, Random};
use route::{Care, FURTHER, insist, route_quick};
use std::collections::BTreeSet;
use std::num::NonZero;
use warm::Warm;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutOptions {
    pub seed: u64,
    /// How many complete attempts to compare.
    pub effort: u32,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        LayoutOptions { seed: 1, effort: 8 }
    }
}

/// Fails only when the parts do not fit. Connections it cannot make are listed
/// in `unrouted`.
pub fn layout(d: &Design, o: &LayoutOptions) -> Result<Layout, Diags> {
    layout_for(d, &Shown::default(), o, &mut |_| {})
}

/// The same with room for currents that a run has shown where the source states
/// none. `say` hears of them, and why it takes longer than usual.
pub fn layout_for(d: &Design, shown: &Shown, o: &LayoutOptions, say: &mut dyn FnMut(&str)) -> Result<Layout, Diags> {
    layout_heard(d, shown, o, &mut |heard| {
        if let Heard::Word(what) = heard {
            say(what);
        }
    })
}

/// What somebody hears who waits for a layout.
pub enum Heard<'a> {
    Word(&'a str),
    /// The best board so far. Others are still tried, so connections may be missing, and it is none to be made.
    Board(&'a Layout),
}

/// The same for somebody who wants to look at the board long before it is the best that can be found.
pub fn layout_heard(d: &Design, shown: &Shown, o: &LayoutOptions, hear: &mut dyn FnMut(Heard)) -> Result<Layout, Diags> {
    if let Some(unable) = d.one_ground_only("the layout") {
        return Err(unable.into());
    }
    let say = &mut |what: &str| hear(Heard::Word(what));
    let with = shown.laid_for(d);
    if !shown.nets.is_empty() {
        let each = shown.nets.iter().map(|(n, amps)| format!("{} {}", d.nets[*n].name, format_si(*amps, Unit::Ampere)));
        say(&format!("room for currents that the scenarios showed: {}", each.collect::<Vec<_>>().join(", ")));
    }
    let flows = Flows::of(d, shown);
    if let Some(back) = &flows.ground {
        let by = match back.told {
            back::Told::Runs => "in the scenarios",
            back::Told::Nets => "by what the source states of the nets beside it",
        };
        say(&format!("{} carries {} {by}, and may have no neck", d.nets[d.ground].name, format_si(back.amps(), Unit::Ampere)));
    }
    if !shown.volts.is_empty() {
        let each = shown.volts.iter().map(|(n, volts)| format!("{} {}", d.nets[*n].name, format_si(*volts, Unit::Volt)));
        say(&format!("distance for voltages that the scenarios showed: {}", each.collect::<Vec<_>>().join(", ")));
    }
    layout_on(&with, &flows, o, &mut Crew::new(threads(), hear)).map(whole_nm)
}

/// The design without the words that belong to parts and pins, if it has any: they need no room of their own before all else has.
pub fn unlettered(d: &Design) -> Option<Design> {
    let fixed = |t: &&BoardText| matches!(t.place, TextPlace::At { .. });
    let texts: Vec<BoardText> = d.board.texts.iter().filter(fixed).cloned().collect();
    (texts.len() < d.board.texts.len()).then(|| Design { board: BoardSpec { texts, ..d.board.clone() }, ..d.clone() })
}

/// What was laid out without these words, with them. None where one of them or a designator that is looked for finds no room.
pub fn lettered(d: &Design, l: Layout) -> Option<Layout> {
    let letters = letters::letters(d, &l);
    (letters.lost == 0).then(|| whole_nm(Layout { texts: letters.texts, ..l }))
}

/// Whole nanometres, as the files for the factory have them: so a number is as short as it can be, and no reader comes to another one.
pub fn whole_nm(mut l: Layout) -> Layout {
    // Not -0, which another text stands for.
    let nm = |v: &mut f64| *v = (*v * 1e6).round() / 1e6 + 0.0;
    l.placements.iter_mut().for_each(|p| [&mut p.x_mm, &mut p.y_mm].into_iter().for_each(nm));
    l.filling.cuts.iter_mut().for_each(|c| [&mut c.x_mm, &mut c.y_mm].into_iter().for_each(nm));
    l.tracks
        .iter_mut()
        .chain(&mut l.filling.under)
        .for_each(|t| [&mut t.width_mm, &mut t.from.0, &mut t.from.1, &mut t.to.0, &mut t.to.1].into_iter().for_each(nm));
    l.vias.iter_mut().for_each(|v| [&mut v.x_mm, &mut v.y_mm, &mut v.drill_mm, &mut v.diameter_mm].into_iter().for_each(nm));
    l.spots.iter_mut().for_each(|s| [&mut s.x_mm, &mut s.y_mm, &mut s.diameter_mm].into_iter().for_each(nm));
    l.texts.iter_mut().for_each(|t| [&mut t.x_mm, &mut t.y_mm].into_iter().for_each(nm));
    l
}

/// By how much the warmest place of a large current is warmer than the board, where that is more than the rule of the product allows; else 0.
pub fn warmest_kelvin(d: &Design, shown: &Shown, l: &Layout) -> f64 {
    warm::too_warm(&warm::warm_ways(&shown.laid_for(d), &Flows::of(d, shown), l)).map_or(0.0, warm::kelvin)
}

/// So many times the usual room between parts, tried one after the other while connections
/// are missing.
const ROOMIER: [f64; 3] = [2.0, 3.0, 4.5];
/// One of so many pads without its connection is few enough for that.
const FEW: usize = 15;

/// So often are so many more arrangements tried while copper gets too warm.
const COOLER: usize = 3;
/// First number of the attempts with more room between pins, beyond those of all others.
const MORE: usize = 1 << 20;
/// Of so many arrangements one is routed. To place parts is cheaper than to route them, and on a
/// tight board the search knows quite well: with what it liked best 0 to 4 connections were
/// missing, with the rest up to 30.
const SIFTED: usize = 4;
const BATCH: usize = 4;

/// What somebody who waits is told.
const PLACING: &str = "placing the parts";
const ROUTING: &str = "laying the tracks";

/// Gives every net of a finished layout a spot that has no place for a contact, wants one and has room for it.
pub fn add_spots(d: &Design, l: &mut Layout) {
    spots::add(d, &mut Judge::default(), l);
}

/// The number of threads changes the time it takes and nothing else.
fn layout_on(d: &Design, flows: &Flows, o: &LayoutOptions, crew: &mut Crew) -> Result<Layout, Diags> {
    let mut placer = Placer::new(d)?;
    let effort = o.effort.max(1) as usize;
    let seed = |k: usize| Random::new(Random::new(o.seed).next() ^ k as u64).next();
    let mut first = fresh(crew, effort, |k| placer.search(seed(k)));
    // On a tight board the wish for an upright picture must not cost the board.
    if !first.iter().any(Found::is_right)
        && let Some(lenient) = placer.with_any_picture()
    {
        let turned = fresh(crew, effort, |k| lenient.search(seed(k)));
        let least = |found: &[Found]| found.iter().map(|f| (f.clashes, f.missed)).min();
        if least(&turned) < least(&first) {
            (placer, first) = (lenient, turned);
        }
    }
    if !first.iter().any(Found::is_right) {
        // The one that comes closest says what is wrong.
        let best = first.iter().min_by(|a, b| (a.clashes, a.missed).cmp(&(b.clashes, b.missed)).then(a.cost.total_cmp(&b.cost)));
        if let Some(why) = placer.excuse(best.expect("there is at least one attempt")) {
            return Err(why);
        }
        if let Some(what) = missing_wish(d, &first) {
            crew.say(&what);
        }
    }
    let mut best = race(d, flows, crew, None, &first).expect("one of them has no clashes");
    let mut seen = best.score;
    let mut show = |crew: &mut Crew, best: &Attempt| {
        if best.score != seen {
            crew.show(&best.layout);
            seen = best.score;
        }
    };
    crew.show(&best.layout);
    // Parts that stand as close as the length of their wires wants may leave no way for them.
    // Where many are missing that is not the reason, and every attempt takes long.
    let pads = d.nets.iter().enumerate().filter(|(n, _)| *n != d.ground).map(|(_, n)| n.pins.len()).sum::<usize>();
    if best.score.unrouted > 0 {
        crew.say(&format!("{}; trying more room between the pins of both sides", lacks(d, &best.layout)));
        let (spread, few) = (placer.spread(), effort.div_ceil(2));
        let mut found = crew.all(PLACING, SIFTED * few, |k| spread.search(seed(MORE + k)));
        found.sort_by(|a, b| (a.clashes, a.missed).cmp(&(b.clashes, b.missed)).then(a.cost.total_cmp(&b.cost)));
        found.truncate(few);
        let mut other = spread;
        if let Some(askew) = other.askew() {
            found = crew.all(PLACING, few, |k| askew.improve(&found[k], seed(MORE + SIFTED * few + k)));
            other = askew;
        }
        let before = best.score;
        best = race(d, flows, crew, Some(best), &found).expect("there is one already");
        if best.score < before {
            placer = other;
        }
        // Only then: it takes several times as long as other places for the parts.
        show(crew, &best);
        best = best.insisting(d, flows, crew);
        show(crew, &best);
    }
    for (k, times) in ROOMIER.into_iter().enumerate() {
        if best.score.unrouted == 0 || best.score.unrouted * FEW > pads {
            break;
        }
        crew.say(&format!("{}; trying more room between the parts", lacks(d, &best.layout)));
        let roomy = placer.with_room(times);
        let own = |i: usize| seed(effort * (k + 2) + i);
        let half = effort.div_ceil(2);
        let found = crew.all(PLACING, 2 * half, |i| if i < half { roomy.search(own(i)) } else { roomy.improve(&best.found, own(i)) });
        let before = best.score;
        best = race(d, flows, crew, Some(best), &found).expect("there is one already").insisting(d, flows, crew);
        if best.score < before {
            placer = roomy;
        }
        show(crew, &best);
    }
    // Which arrangement leaves room for the copper of a large current shows only afterwards.
    if best.score.unrouted == 0 {
        best = best.cooler(d, flows, crew);
        show(crew, &best);
    }
    for k in 0..COOLER {
        if best.score.unrouted > 0 || best.score.warm == 0.0 {
            break;
        }
        let (first, last, all) = (k * BATCH + 1, (k + 1) * BATCH, COOLER * BATCH);
        crew.say(&format!("{}; trying other places, {first} to {last} of {all}", best.warmest.as_deref().unwrap_or_default()));
        let own = |i: usize| seed(effort * (ROOMIER.len() + 2) + k * BATCH + i);
        let found = crew.all(PLACING, BATCH, |i| placer.search(own(i)));
        // One that lacks a connection could only win if the tracks that are laid anew for the heat happened to find it. That takes minutes.
        let complete = race(d, flows, crew, None, &found).filter(|other| other.score.unrouted == 0);
        if let Some(other) = complete.map(|other| other.cooler(d, flows, crew)).filter(|other| other.score < best.score) {
            best = other;
            show(crew, &best);
        }
    }
    // The others start from what came out best.
    let again = crew.all(PLACING, effort.saturating_sub(first.len()), |k| placer.improve(&best.found, seed(first.len() + k)));
    let last = race(d, flows, crew, Some(best), &again).expect("there is one already").insisting(d, flows, crew);
    let done = last.cooler(d, flows, crew).layout;
    Ok(crew.one("adding vias where much flows, and contacts for the jig", || {
        let mut done = done.clone();
        let mut judge = Judge::default();
        vias::add(d, &flows.most, &mut judge, &mut done);
        spots::add(d, &mut judge, &mut done);
        done
    }))
}

/// Routes parts that have their places, and goes on where much flows until the copper stays
/// cool or no attempt helps. Without letters.
pub fn route_cool(d: &Design, placements: Vec<Placement>, seed: u64) -> Layout {
    let first = route(d, placements, seed);
    let flows = Flows::of(d, &Shown::default());
    let ways = warm::warm_ways(d, &flows, &first);
    cool::cooled(d, &flows, (&first, &ways), seed, &mut Crew::quiet(threads())).map_or(first, |(cooler, _)| cooler)
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, NonZero::get)
}

/// What the source asks for and none of these arrangements keeps, by the one that comes closest. The tracks take many times as long as
/// the places: whoever wants to change the source hears of it before.
fn missing_wish(d: &Design, found: &[Found]) -> Option<String> {
    if found.iter().any(Found::is_right) {
        return None;
    }
    let closest = found.iter().filter(|f| f.clashes == 0).min_by(|a, b| a.missed.cmp(&b.missed).then(a.cost.total_cmp(&b.cost)))?;
    let missed = crate::drc::missed(d, &closest.placements);
    let first = &missed.0.first()?.message;
    let more = if missed.0.len() > 1 { format!(", and {} more like it", missed.0.len() - 1) } else { String::new() };
    Some(format!("{first}{more}; unless other places turn up later such a board is refused, and the tracks are laid all the same"))
}

/// Searches from scratch: half of all attempts, or all of them and some more if none of
/// those is as it should be but one almost is.
fn fresh(crew: &mut Crew, effort: usize, search: impl Fn(usize) -> Found + Sync) -> Vec<Found> {
    /// Clashes that are left.
    const ALMOST: usize = 2;
    /// Where a board is tight the least effort is not enough.
    const TRIES: usize = 4;
    let mut found = crew.all(PLACING, effort.div_ceil(2), &search);
    let begun = found.len();
    if !found.iter().any(|f| f.is_right() && f.turned == 0) && found.iter().any(|f| f.clashes <= ALMOST) {
        found.extend(crew.all(PLACING, effort.max(TRIES) - begun, |k| search(begun + k)));
    }
    found
}

/// Finishes the arrangements that can win and returns the best of all, the first
/// of the best.
fn race(d: &Design, flows: &Flows, crew: &mut Crew, mut best: Option<Attempt>, found: &[Found]) -> Option<Attempt> {
    let mut rest: Vec<&Found> = found.iter().filter(|f| f.clashes == 0).collect();
    rest.sort_by_key(|f| (f.missed, f.untidy));
    while let Some(first) = rest.first() {
        let hope = Score::least(first);
        if best.as_ref().is_some_and(|b| b.score <= hope) {
            break;
        }
        let alike = rest.iter().take_while(|f| Score::least(f) == hope).count();
        let later = rest.split_off(alike);
        let attempts = crew.all(ROUTING, alike, |k| Attempt::finish(d, flows, rest[k]));
        best = best.into_iter().chain(attempts).reduce(|a, b| if b.score < a.score { b } else { a });
        rest = later;
    }
    best
}

/// A complete layout, and the arrangement it began with.
struct Attempt {
    found: Found,
    layout: Layout,
    score: Score,
    /// What is said of the place where the current of a net warms its copper most, if too much.
    warmest: Option<String>,
    /// Where currents warm the copper.
    ways: Vec<Warm>,
    /// Whether all ways of the router were tried.
    insisted: bool,
}

/// What attempts are compared by, the first field first. Less is better.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
struct Score {
    unrouted: usize,
    /// Kelvin above the board at the warmest place of a large current; 0 if none is too warm.
    warm: f64,
    /// Other findings of the rule check, but for missed wishes.
    faults: usize,
    /// Wishes of the source, among them its texts and the designators of parts
    /// that are soldered by hand.
    missed: usize,
    /// Groups of circuits that repeat and do not stand in rows.
    untidy: usize,
    /// Millimetres of track, with what vias, letters and the looks of the
    /// arrangement are worth in them.
    length: f64,
}

impl Score {
    /// What an arrangement can come to at best.
    fn least(f: &Found) -> Score {
        Score { unrouted: 0, warm: 0.0, faults: 0, missed: f.missed, untidy: f.untidy, length: f64::NEG_INFINITY }
    }
}

impl Attempt {
    /// Routes and letters an arrangement.
    fn finish(d: &Design, flows: &Flows, found: &Found) -> Attempt {
        Attempt::new(d, flows, found.clone(), route_quick(d, found.placements.clone(), &Attempt::care(flows, found)))
    }

    fn care(flows: &Flows, found: &Found) -> Care {
        Care { seed: found.seed, flows: flows.clone(), ..Care::default() }
    }

    /// Goes on with connections that the quick ways of the router left open. That takes long, so
    /// only the best arrangement gets it, and only once.
    fn insisting(self, d: &Design, flows: &Flows, crew: &mut Crew) -> Attempt {
        if self.score.unrouted == 0 || self.insisted {
            return self;
        }
        let care = Attempt::care(flows, &self.found);
        let again = |k| insist(d, &self.layout, &care, k).map(|l| Attempt::new(d, flows, self.found.clone(), l));
        let complete = |other: &Option<Attempt>| other.as_ref().is_some_and(|other| other.score.unrouted == 0);
        let what = format!("{}; beginning anew", lacks(d, &self.layout));
        let others = crew.until(&what, FURTHER, again, complete).into_iter().flatten();
        let best = others.reduce(|a, b| if b.score < a.score { b } else { a });
        let other = best.filter(|other| other.score.unrouted < self.score.unrouted);
        Attempt { insisted: true, ..other.unwrap_or(self) }
    }

    /// The same arrangement with other tracks, if large currents warm its copper less then.
    fn cooler(self, d: &Design, flows: &Flows, crew: &mut Crew) -> Attempt {
        let what_counts = |s: &Score| (s.unrouted, s.warm, s.faults, s.missed);
        let cooled = cool::cooled(d, flows, (&self.layout, &self.ways), self.found.seed, crew);
        let other =
            cooled.map(|(l, ways)| crew.one("checking what is cooler", || Attempt::judged(d, self.found.clone(), l.clone(), ways.clone())));
        other.filter(|other| what_counts(&other.score) <= what_counts(&self.score)).unwrap_or(self)
    }

    /// Letters and judges what is routed.
    fn new(d: &Design, flows: &Flows, found: Found, layout: Layout) -> Attempt {
        news(|| "looking where the copper gets warm".into());
        let ways = warm::warm_ways(d, flows, &layout);
        Attempt::judged(d, found, layout, ways)
    }

    /// The same where it is known how warm the copper gets. What is printed changes nothing about that.
    fn judged(d: &Design, found: Found, mut layout: Layout, ways: Vec<Warm>) -> Attempt {
        /// Connections that are missing, and wishes.
        const COUNTED: [&str; 2] = ["F002", "F021"];
        news(|| "printing the names and checking the board".into());
        let letters = letters::letters(d, &layout);
        layout.texts = letters.texts;
        let warm = warm::too_warm(&ways);
        let score = Score {
            unrouted: layout.unrouted.len(),
            warm: warm.map_or(0.0, warm::kelvin),
            faults: drc(d, &layout).0.iter().filter(|f| !COUNTED.contains(&&f.code[..])).count(),
            missed: found.missed + letters.lost,
            untidy: found.untidy,
            length: length(d, &layout) + letters.cost + found.looks,
        };
        let warmest = warm.map(|f| f.message.clone());
        Attempt { found, layout, score, warmest, ways, insisted: false }
    }
}

/// What the best layout so far lacks, by the names of its nets.
fn lacks(d: &Design, l: &Layout) -> String {
    /// More names help nobody who reads along.
    const NAMED: usize = 5;
    let nets: BTreeSet<NetId> = l.unrouted.iter().map(|u| u.net).collect();
    let names: Vec<&str> = nets.iter().take(NAMED).map(|n| d.nets[*n].name.as_str()).collect();
    let more = if nets.len() > NAMED { format!(" and {} more", nets.len() - NAMED) } else { String::new() };
    let what = if l.unrouted.len() == 1 { "connection is" } else { "connections are" };
    format!("{} {what} missing, of {}{more}", l.unrouted.len(), names.join(", "))
}

/// Of all tracks, with what a via is worth. Those into the ground do not count:
/// they are no detour.
fn length(d: &Design, l: &Layout) -> f64 {
    const VIA_MM: f64 = 2.5;
    let vias = l.vias.iter().filter(|v| v.net != d.ground).count();
    // No `hypot`: machines round it differently.
    let track = |t: &Track| ((t.from.0 - t.to.0).powi_(2) + (t.from.1 - t.to.1).powi_(2)).sqrt();
    l.tracks.iter().map(track).sum::<f64>() + VIA_MM * vias as f64
}

impl Found {
    /// Nothing clashes and all wishes are kept.
    fn is_right(&self) -> bool {
        self.clashes == 0 && self.missed == 0
    }
}

#[cfg(test)]
#[allow(dead_code)]
#[path = "../tests/layout/devices.rs"]
mod devices;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../tests/layout/legible.rs"]
mod legible;
#[cfg(test)]
mod tests;
