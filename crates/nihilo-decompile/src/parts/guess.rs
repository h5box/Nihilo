//! Pads of listed parts whose drawing nobody has: they lie around the place on the
//! list, and parts with the same footprint have the same ones.

use super::around::{Around, POINT_MM};
use super::own::{draw, frame};
use super::{Finder, some};
use crate::lands::Land;
use crate::library::Library;
use crate::search::{Fit, REDRAWN, Where, turn};
use nihilo_ir::{Diag, Diags};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// Parts of a footprint whose surroundings are looked at.
const SAMPLES: usize = 4;
/// Points against a guess if none of the others with the same footprint has such pads.
const MISSED: f64 = 60.0;
/// With so many points the user has to look at it.
const DOUBTFUL: f64 = 12.0;

/// Lines of the list, each with its pads.
type Claims = Vec<(usize, Vec<usize>)>;

/// Pads for lines of the list with the same footprint.
struct Guess {
    cost: f64,
    /// The pads are as many as the list says, and nothing speaks against them.
    sure: bool,
    doubtful: bool,
    claims: Claims,
    /// Pads that were looked at: if one of them finds an owner, the guess is void.
    seen: BTreeSet<usize>,
}

impl Guess {
    /// The safest first. If the number of pads is right, chance is the less likely the
    /// more there are.
    fn before(&self, other: &Guess) -> Ordering {
        let pads = |g: &Guess| if g.sure { g.claims[0].1.len() } else { 0 };
        pads(other).cmp(&pads(self)).then(self.cost.total_cmp(&other.cost))
    }
}

/// Lines with the same footprint, and the pads that fit most of them.
type Open = (Vec<usize>, Option<Guess>);

impl Finder<'_> {
    pub(super) fn guessed(&mut self, library: &mut Library, notes: &mut Diags) {
        let mut groups: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
        for (i, l) in self.list.iter().enumerate() {
            if !self.done(i) && self.spots[i].at.is_some() && !self.named.contains_key(&l.designator) {
                let kind: String = l.designator.chars().take_while(char::is_ascii_alphabetic).collect();
                groups.entry((l.footprint.clone(), kind)).or_default().push(i);
            }
        }
        let mut open: Vec<Open> = groups.into_values().map(|g| self.offer_for(g)).collect();
        // Each narrows the choice for the others.
        let order = |a: &Open, b: &Open| match (&a.1, &b.1) {
            (Some(a), Some(b)) => a.before(b),
            (a, b) => b.is_some().cmp(&a.is_some()),
        };
        let (mut guessed, mut doubtful): (Vec<String>, Vec<String>) = Default::default();
        while let Some(best) = (0..open.len()).min_by(|a, b| order(&open[*a], &open[*b])) {
            let (mut left, Some(guess)) = open.remove(best) else { break };
            for (i, lands) in &guess.claims {
                self.own(library, *i, lands);
                let name = self.list[*i].designator.clone();
                if guess.doubtful {
                    let ty = self.parts.last().expect("just added").ty;
                    library.types[ty].own.iter_mut().for_each(|o| o.doubtful = true);
                    doubtful.push(name.clone());
                }
                guessed.push(name);
                left.retain(|k| k != i);
            }
            let taken = |g: &Guess| guess.claims.iter().flat_map(|(_, lands)| lands).any(|l| g.seen.contains(l));
            for o in open.iter_mut().filter(|o| o.1.as_ref().is_some_and(taken)) {
                *o = self.offer_for(std::mem::take(&mut o.0));
            }
            if !left.is_empty() {
                open.push(self.offer_for(left));
            }
        }
        if !guessed.is_empty() {
            let text = format!(
                "the files do not say which pads belong together; those around the listed places were taken for {}",
                some(&guessed)
            );
            notes.push(Diag::note("D016", text).help("Gerber files with X2 attributes would tell"));
        }
        if !doubtful.is_empty() {
            let text = format!("these parts may have more or fewer pads than the source says: {}", some(&doubtful));
            let help = "compare the footprints in their packages with the old board";
            notes.push(Diag::warning("D016", text).about(&doubtful[0]).help(help));
        }
    }

    fn offer_for(&self, group: Vec<usize>) -> Open {
        let guess = self.guess(&group);
        (group, guess)
    }

    /// Pads for as many parts with the same footprint as possible.
    fn guess(&self, group: &[usize]) -> Option<Guess> {
        let mut seen: BTreeSet<usize> = BTreeSet::new();
        let mut best: Option<Guess> = None;
        for &i in group.iter().take(SAMPLES) {
            let Some(around) = Around::new(self, i) else { continue };
            for candidate in around.divided() {
                seen.extend(around.concerned(candidate.pads));
                let lands: Vec<usize> = candidate.pads.iter().map(|k| around.lands[k]).collect();
                let claims = self.all_with(i, lands, group);
                let missed = 1.0 - claims.len() as f64 / group.len() as f64;
                let cost = candidate.cost() + MISSED * missed - 10.0 * (claims.len() as f64).ln();
                if best.as_ref().is_some_and(|b| b.cost <= cost) {
                    continue;
                }
                let told = around.promise.is_some_and(|p| p.sure);
                let kept = around.promise.is_none_or(|p| p.pads == candidate.pads.len());
                let doubtful = !kept || candidate.against >= DOUBTFUL || missed > 0.0 && !told;
                best = Some(Guess { cost, sure: told && !doubtful, doubtful, claims, seen: BTreeSet::new() });
            }
        }
        let mut best = best?;
        seen.extend(best.claims.iter().flat_map(|(_, lands)| lands));
        best.seen = seen;
        Some(best)
    }

    /// The pads of one part, and those of all in its group that have the same.
    fn all_with(&self, i: usize, mut lands: Vec<usize>, group: &[usize]) -> Claims {
        lands.sort_unstable();
        let on: Vec<&Land> = lands.iter().map(|l| &self.field.lands[*l]).collect();
        let frame = frame(&on, self.spots[i].at, None);
        let pattern = draw("", &on, &[], &self.board.holes, &frame, None).footprint;
        let mut taken: BTreeSet<usize> = lands.iter().copied().collect();
        let mut claims = vec![(i, lands)];
        for &other in group.iter().filter(|o| **o != i) {
            let Some(p) = self.spots[other].at else { continue };
            let free = |l: usize| self.owner[l].is_none() && !taken.contains(&l);
            let fits = self.field.fits(&pattern, REDRAWN, Where::At(p, POINT_MM), &free);
            let turned = |f: &&Fit| pattern.pads.len() == 1 || self.turned_like(i, frame.rot, other, f.rot);
            if let Some(f) = fits.iter().find(turned) {
                taken.extend(f.ground());
                claims.push((other, f.ground()));
            }
        }
        claims
    }

    /// Whether the angles of two parts with the same footprint differ as the list has
    /// it. Nobody knows yet which way it turns, nor how it counts on the other side.
    fn turned_like(&self, i: usize, rot: f64, other: usize, there: f64) -> bool {
        let (a, b) = (&self.list[i], &self.list[other]);
        let (Some(from), Some(to)) = (a.rot, b.rot) else { return true };
        a.side != b.side || [to - from, from - to].into_iter().any(|by| turn(rot + by, there).abs() < 3.0)
    }
}
