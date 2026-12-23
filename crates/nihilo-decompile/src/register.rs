//! Lays a placement list onto the board. Lists differ in unit, in origin, and in
//! whether the lower side is seen from above or from below.

use crate::geometry::distance;
use crate::lands::Land;
use crate::search::Field;
use crate::tables::Listed;
use nihilo_geom::{Grid, Point, Rect};
use nihilo_ir::{Diag, Diags, Layer};
use std::collections::BTreeMap;

/// How well a position has to be met by the middle of two pads, or by a pad.
const NEAR_MM: f64 = 0.06;
/// Pads of one part are not further apart than this, or it does not matter.
const REACH_MM: f64 = 12.0;

/// From the numbers of a list to the coordinates of the board.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Motion {
    mm: f64,
    mirrored: bool,
    by: Point,
}

impl Motion {
    fn apply(&self, p: Point) -> Point {
        let x = if self.mirrored { -p.0 } else { p.0 };
        (x * self.mm + self.by.0, p.1 * self.mm + self.by.1)
    }
}

/// Points at which a list may place a part.
struct Middles {
    at: Vec<Point>,
    grid: Grid,
}

impl Middles {
    /// The middle between any two pads that are alike, and every plated pad: some
    /// programs place a part with wires by its first one.
    fn new(field: &Field, side: Layer) -> Middles {
        let mut out = Middles { at: Vec::new(), grid: Grid::new(1.0) };
        let on_side = |l: &Land| l.hole.is_some() || l.layer == side;
        for (i, a) in field.lands.iter().enumerate().filter(|(_, l)| on_side(l)) {
            if a.hole.is_some() {
                out.push(a.at);
            }
            let like = |b: &Land| {
                let size = |l: &Land| (l.form.w.min(l.form.h), l.form.w.max(l.form.h));
                on_side(b) && a.hole.is_some() == b.hole.is_some() && distance(size(a), size(b)) < 0.05
            };
            for j in field.near(a.at, REACH_MM).into_iter().filter(|j| *j > i && like(&field.lands[*j])) {
                let b = field.lands[j].at;
                out.push(((a.at.0 + b.0) / 2.0, (a.at.1 + b.1) / 2.0));
            }
        }
        out
    }

    fn push(&mut self, p: Point) {
        self.grid.insert(Rect { min: p, max: p });
        self.at.push(p);
    }

    fn nearest(&self, p: Point, reach: f64) -> Option<Point> {
        let near = self.grid.near(&Rect { min: p, max: p }.grown(reach));
        near.into_iter().map(|i| self.at[i]).filter(|q| distance(*q, p) <= reach).min_by(|a, b| distance(*a, p).total_cmp(&distance(*b, p)))
    }

    fn share(&self, list: &[Point], m: Motion) -> f64 {
        let hit = list.iter().filter(|p| self.nearest(m.apply(**p), NEAR_MM).is_some()).count();
        hit as f64 / list.len().max(1) as f64
    }

    /// The shift that brings most positions to a middle.
    fn vote(&self, list: &[Point], mut m: Motion) -> Motion {
        const CELL: f64 = 0.1;
        let mut votes: BTreeMap<(i64, i64), usize> = BTreeMap::new();
        for p in list.iter().step_by(1 + list.len() / 40) {
            let p = m.apply(*p);
            for q in &self.at {
                *votes.entry((((q.0 - p.0) / CELL).round() as i64, ((q.1 - p.1) / CELL).round() as i64)).or_default() += 1;
            }
        }
        // The right shift may fall between two cells.
        let around = |c: &(i64, i64)| {
            (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))).filter_map(|d| votes.get(&(c.0 + d.0, c.1 + d.1))).sum::<usize>()
        };
        let Some(best) = votes.keys().max_by_key(|c| (around(c), std::cmp::Reverse(c.0.abs() + c.1.abs()))) else { return m };
        m.by = (m.by.0 + best.0 as f64 * CELL, m.by.1 + best.1 as f64 * CELL);
        let rest: Vec<Point> = list
            .iter()
            .filter_map(|p| {
                let p = m.apply(*p);
                self.nearest(p, 1.5 * CELL).map(|q| (q.0 - p.0, q.1 - p.1))
            })
            .collect();
        let middle = |f: fn(&Point) -> f64| {
            let mut v: Vec<f64> = rest.iter().map(f).collect();
            v.sort_by(f64::total_cmp);
            v.get(v.len() / 2).copied().unwrap_or(0.0)
        };
        m.by = (m.by.0 + middle(|p| p.0), m.by.1 + middle(|p| p.1));
        m
    }
}

/// What the list says about the place of a part, in the coordinates of the board.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    /// None where the list says nothing or does not fit.
    pub at: Option<Point>,
    /// Middle of its first pad.
    pub first: Option<Point>,
}

/// The spot of every part of the list.
pub fn register(list: &[Listed], field: &Field, corner: Point, notes: &mut Diags) -> Vec<Spot> {
    let mut out = vec![Spot::default(); list.len()];
    let mut before: Option<Motion> = None;
    for side in Layer::ALL {
        let of_side: Vec<usize> =
            (0..list.len()).filter(|i| list[*i].at.is_some() && list[*i].side.unwrap_or(Layer::Top) == side).collect();
        if of_side.is_empty() || field.lands.is_empty() {
            continue;
        }
        let points: Vec<Point> = of_side.iter().filter_map(|i| list[*i].at).collect();
        let middles = Middles::new(field, side);
        let units: Vec<f64> = match list[of_side[0]].unit {
            Some(mm) => vec![mm],
            None => vec![1.0, 25.4, 0.0254],
        };
        let Some((motion, share)) = best(&points, &middles, &units, corner, before) else { continue };
        let name = crate::layers::side_name(side);
        if share < 0.3 && points.len() >= 5 {
            notes.push(
                Diag::warning(
                    "D015",
                    format!(
                        "the placement list does not fit the pads of the {name}: only {:.0} % of its positions meet some",
                        share * 100.0
                    ),
                )
                .help("check that the list belongs to this version of the board; it is used for numbers and values only"),
            );
            continue;
        }
        let as_before = before.is_some_and(|b| distance(b.by, motion.by) < 0.01 && b.mm == motion.mm);
        if distance(motion.by, (0.0, 0.0)) > 0.02 && !as_before {
            let text = format!(
                "the placement list of the {name} has another origin than the copper: shifted by {:.3}, {:.3} mm",
                motion.by.0, motion.by.1
            );
            notes.push(Diag::note("D015", text));
        }
        if motion.mirrored {
            notes.push(Diag::note("D015", format!("the placement list shows the {name} from below; its positions were mirrored")));
        }
        before = Some(motion);
        for (i, p) in of_side.iter().zip(&points) {
            out[*i] = Spot { at: Some(motion.apply(*p)), first: list[*i].first.map(|p| motion.apply(p)) };
        }
    }
    out
}

fn best(points: &[Point], middles: &Middles, units: &[f64], corner: Point, before: Option<Motion>) -> Option<(Motion, f64)> {
    let mut tried: Vec<(Motion, f64)> = Vec::new();
    let mut attempt = |m: Motion| {
        tried.push((m, middles.share(points, m)));
        tried.last().is_some_and(|(_, share)| *share > 0.7)
    };
    // What is usual comes first, and a good fit ends the search.
    for mirrored in [false, true] {
        for mm in units {
            for by in [(0.0, 0.0), corner].into_iter().chain(before.map(|b| b.by)) {
                if attempt(Motion { mm: *mm, mirrored, by }) {
                    return tried.pop();
                }
            }
        }
    }
    if points.len() >= 5 {
        for mirrored in [false, true] {
            for mm in units {
                if attempt(middles.vote(points, Motion { mm: *mm, mirrored, by: (0.0, 0.0) })) {
                    return tried.pop();
                }
            }
        }
    }
    // The first of equals: max_by would take the last.
    tried.into_iter().rev().max_by(|a, b| a.1.total_cmp(&b.1))
}
