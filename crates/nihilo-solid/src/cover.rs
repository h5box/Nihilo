//! What lies behind a skin and what looks out of it.
//!
//! A skin has openings, so no line says where its inside begins. A ball does: it rolls around the outside and into every hollow
//! that is wide enough for it. Where no point of it can get to is behind the skin.

use crate::Mesh;
use crate::grid::{FAR, Grid};
use crate::making::spots;
use crate::rays::{V, sub};
use nihilo_ir::math::Exact as _;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The longest side of the skin has so many cells, and none is finer or coarser than this.
const CELLS: f64 = 150.0;
const CELL_MM: [f64; 2] = [0.4, 2.0];
/// Less than this nobody sees or measures on a print.
const SEEN_MM: f64 = 1.0;
/// From one point of a part that is looked at to the next.
const POINTS_MM: f64 = 2.0;
/// Of the 26 ways along the rows, columns and diagonals of the cells so many end at the skin where it is around a place. Before a
/// flat side it is 9 of them, in the middle of an opening, where the sides begin to be around it, 17 or a few less.
const AROUND: u8 = 14;
/// Of a part that lies open so many points are asked which hollow they lie in.
const ASKED: usize = 64;
/// Of a list so many are named.
const NAMED: usize = 6;

/// How something sticks out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Out {
    /// Beyond the skin where it does most.
    pub mm: f64,
    /// `mm` is where the ball ends, and it may be more.
    pub or_more: bool,
    pub at_mm: V,
    /// Of its surface.
    pub share: f64,
}

impl Out {
    /// `by 4.2 mm at 10.0 20.0 30.0, with 12 % of its surface`
    pub fn told(&self) -> String {
        let [x, y, z] = self.at_mm.map(|v| (v * 10.0).round() / 10.0 + 0.0);
        let share = (self.share * 100.0).ceil();
        let least = if self.or_more { "at least " } else { "" };
        format!("by {least}{:.1} mm at {x:.1} {y:.1} {z:.1}, with {share} % of its surface", self.mm)
    }
}

/// Where the ball gets into a hollow of the skin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hole {
    /// The middle of the largest ball that fits through.
    pub at_mm: V,
    pub wide_mm: f64,
}

/// The hollows that the ball gets into.
struct Hollows {
    /// By cell, and 0 where the ball does not get to or no skin is around.
    of: Vec<u32>,
    /// By hollow, the widest first.
    holes: Vec<Vec<Hole>>,
}

/// The cells that a piece of a skin fills, at one place. What stays where it is while something else moves is filled only once.
pub struct Filled {
    cell: f64,
    /// The box around the piece, not around its cells.
    ends: (V, V),
    /// As multiples of `cell`.
    at: Vec<[i64; 3]>,
}

impl Filled {
    /// None for nothing.
    pub fn new(mesh: &Mesh, cell: f64) -> Option<Filled> {
        if mesh.triangles.is_empty() {
            return None;
        }
        let ends = crate::drawn::ends(mesh);
        let (grid, first) = Grid::on_lattice(ends, cell, cell);
        let mut cells = vec![FAR; grid.len()];
        grid.fill(mesh, &mut cells);
        let full = cells.iter().enumerate().filter(|(_, v)| **v == 0.0);
        let at = full.map(|(i, _)| {
            let at = grid.place(i);
            [0, 1, 2].map(|k| first[k] + at[k] as i64)
        });
        Some(Filled { cell, ends, at: at.collect() })
    }

    /// How large the cells are for a skin.
    pub fn cell_mm(skins: &[Mesh]) -> f64 {
        let (low, high) = around(skins.iter().filter(|m| !m.triangles.is_empty()).map(crate::drawn::ends)).unwrap_or_default();
        (sub(high, low).into_iter().fold(0.0, f64::max) / CELLS).clamp(CELL_MM[0], CELL_MM[1])
    }
}

fn around(ends: impl Iterator<Item = (V, V)>) -> Option<(V, V)> {
    ends.reduce(|a, b| ([0, 1, 2].map(|i| a.0[i].min(b.0[i])), [0, 1, 2].map(|i| a.1[i].max(b.1[i]))))
}

/// See above.
pub struct Cover {
    grid: Grid,
    /// Half of the widest opening that nothing looks out of.
    radius: f64,
    /// From each cell to the nearest middle of the ball, in cells, squared.
    ball: Vec<f32>,
    /// From each cell to the skin, the same way, but only up to the radius.
    near: Vec<f32>,
    /// Asked for only where something lies open.
    hollows: OnceLock<Hollows>,
}

impl Cover {
    /// None around nothing.
    pub fn new(skins: &[Mesh], openings_mm: f64) -> Option<Cover> {
        let cell = Filled::cell_mm(skins);
        let filled: Vec<Filled> = skins.iter().filter_map(|m| Filled::new(m, cell)).collect();
        Cover::of(filled.iter(), openings_mm)
    }

    /// The same from pieces that are filled already, all with the same cells.
    pub fn of<'a>(skins: impl Iterator<Item = &'a Filled> + Clone, openings_mm: f64) -> Option<Cover> {
        let radius = openings_mm / 2.0;
        let ends = around(skins.clone().map(|f| f.ends))?;
        let cell = skins.clone().next()?.cell;
        // The ball has to get around it.
        let (grid, first) = Grid::on_lattice(ends, cell, radius + 3.0 * cell);
        let mut near = vec![FAR; grid.len()];
        for at in skins.flat_map(|f| &f.at) {
            near[grid.index([0, 1, 2].map(|k| (at[k] - first[k]) as usize))] = 0.0;
        }
        let least = (radius / cell).powi_(2) as f32;
        grid.away(&mut near, least);
        // Middles of the ball: as far from the skin as it is thick, and with a way to them from outside.
        let mut ball = vec![FAR; near.len()];
        let mut open = vec![0];
        ball[0] = 0.0;
        while let Some(i) = open.pop() {
            let at = grid.place(i);
            for k in 0..3 {
                for up in [false, true] {
                    let mut next = at;
                    match (up, next[k]) {
                        (false, 0) => continue,
                        (true, n) if n + 1 == grid.count[k] => continue,
                        (true, _) => next[k] += 1,
                        (false, _) => next[k] -= 1,
                    }
                    let j = grid.index(next);
                    if ball[j] > 0.0 && near[j] >= least {
                        ball[j] = 0.0;
                        open.push(j);
                    }
                }
            }
        }
        // Farther than its radius nobody asks for.
        grid.away(&mut ball, (radius / cell + 2.0).powi_(2) as f32);
        Some(Cover { grid, radius, ball, near, hollows: OnceLock::new() })
    }

    /// How far a point lies beyond the skin, 0 behind it. The ball ends at its radius.
    fn beyond(&self, p: V) -> f64 {
        let g = &self.grid;
        let at = [0, 1, 2].map(|i| (p[i] - g.low[i]) / g.cell);
        if (0..3).any(|i| at[i] < 0.0 || at[i] >= (g.count[i] - 1) as f64) {
            return self.radius;
        }
        // Between the eight cells around it.
        let (cell, part) = (at.map(|v| v as usize), at.map(f64::fract));
        let away: f64 = (0..8)
            .map(|c| {
                let bit = |i: usize| c >> i & 1;
                let weight: f64 = (0..3).map(|i| if bit(i) == 1 { part[i] } else { 1.0 - part[i] }).product();
                weight * f64::from(self.ball[g.index([0, 1, 2].map(|i| cell[i] + bit(i)))]).sqrt()
            })
            .sum();
        (self.radius - away * g.cell).max(0.0)
    }

    pub fn out(&self, mesh: &Mesh) -> Option<Out> {
        let owners = vec![(0, 0); mesh.triangles.len()];
        let spots = spots(mesh, &owners, POINTS_MM);
        // A cell of the skin reaches half a cell beyond it, so what is found is rather too little than too much.
        let least = SEEN_MM.max(self.grid.cell);
        let (mut seen, mut all) = (0.0, 0.0);
        let mut worst: Option<(f64, V)> = None;
        let points = spots.iter().map(|s| (s.at, s.area)).chain(mesh.triangles.iter().flatten().map(|i| (mesh.corners[*i as usize], 0.0)));
        for (at, area) in points {
            let mm = self.beyond(at);
            all += area;
            if mm > least {
                seen += area;
                if worst.is_none_or(|w| mm > w.0) {
                    worst = Some((mm, at));
                }
            }
        }
        let or_more = |mm: f64| mm > self.radius - self.grid.cell;
        worst.map(|(mm, at_mm)| Out { mm, or_more: or_more(mm), at_mm, share: seen / f64::max(all, 1e-9) })
    }

    /// The cells beside one that `by` of the axes differ in at most.
    fn beside(&self, i: usize, by: i32) -> impl Iterator<Item = usize> + '_ {
        let at = self.grid.place(i);
        ways().filter(move |w| w.iter().map(|v| v.abs()).sum::<i32>() <= by).filter_map(move |w| {
            let next = [0, 1, 2].map(|k| at[k].wrapping_add_signed(w[k] as isize));
            (0..3).all(|k| next[k] < self.grid.count[k]).then(|| self.grid.index(next))
        })
    }

    /// Which middles of the ball have the skin around them.
    fn enclosed(&self) -> Vec<bool> {
        let (n, [xs, ys, zs]) = (self.grid.len(), self.grid.count);
        let mut around = vec![0u8; n];
        for w in ways() {
            let step = |v: usize, by: i32, most: usize| v.checked_add_signed(by as isize).filter(|v| *v < most);
            let mut ends = vec![false; n];
            // The next one along the way first.
            let mut look = |i: usize| {
                let [x, y, z] = self.grid.place(i);
                let next = step(x, w[0], xs).zip(step(y, w[1], ys)).zip(step(z, w[2], zs));
                let Some(j) = next.map(|((x, y), z)| self.grid.index([x, y, z])) else { return };
                if self.near[j] == 0.0 || ends[j] {
                    ends[i] = true;
                    around[i] += 1;
                }
            };
            if w > [0; 3] { (0..n).rev().for_each(&mut look) } else { (0..n).for_each(&mut look) }
        }
        (0..n).map(|i| self.ball[i] == 0.0 && around[i] >= AROUND).collect()
    }

    fn hollows(&self) -> &Hollows {
        self.hollows.get_or_init(|| {
            let inside = self.enclosed();
            // Openings may be wider than the ball.
            let mut near: Vec<f32> = self.near.iter().map(|v| if *v == 0.0 { 0.0 } else { FAR }).collect();
            self.grid.away(&mut near, FAR);
            let mut of = vec![0u32; inside.len()];
            let mut holes = Vec::new();
            for first in 0..inside.len() {
                if !inside[first] || of[first] > 0 {
                    continue;
                }
                let which = holes.len() as u32 + 1;
                of[first] = which;
                let (mut open, mut rim) = (vec![first], Vec::new());
                while let Some(i) = open.pop() {
                    let mut is_rim = false;
                    for j in self.beside(i, 1) {
                        is_rim |= self.ball[j] == 0.0 && !inside[j];
                        if inside[j] && of[j] == 0 {
                            of[j] = which;
                            open.push(j);
                        }
                    }
                    if is_rim {
                        rim.push(i);
                    }
                }
                holes.push(self.holes(rim, &near));
            }
            Hollows { of, holes }
        })
    }

    /// The openings that these cells at the rim of a hollow belong to.
    fn holes(&self, rim: Vec<usize>, near: &[f32]) -> Vec<Hole> {
        let mut left: BTreeMap<usize, bool> = rim.iter().map(|i| (*i, true)).collect();
        let mut all: Vec<Hole> = Vec::new();
        for first in rim {
            if !std::mem::replace(left.get_mut(&first).expect("it is of the rim"), false) {
                continue;
            }
            let (mut open, mut one) = (vec![first], Vec::new());
            while let Some(i) = open.pop() {
                one.push(i);
                for j in self.beside(i, 3) {
                    if left.get_mut(&j).is_some_and(|l| std::mem::replace(l, false)) {
                        open.push(j);
                    }
                }
            }
            let most = one.iter().map(|i| near[*i]).fold(0.0, f32::max);
            let sum = one.iter().map(|i| self.grid.middle(*i)).fold([0.0; 3], |a, b| [0, 1, 2].map(|k| a[k] + b[k]));
            let centre = sum.map(|v| v / one.len() as f64);
            // Of a long slot the middle.
            let wide = one.into_iter().filter(|i| near[*i] >= 0.8 * most);
            let far = |i: usize| sub(self.grid.middle(i), centre).iter().map(|v| v * v).sum::<f64>();
            let Some(at) = wide.min_by(|a, b| far(*a).total_cmp(&far(*b)).then(a.cmp(b))) else { continue };
            all.push(Hole { at_mm: self.grid.middle(at), wide_mm: 2.0 * f64::from(most).sqrt() * self.grid.cell });
        }
        all.sort_by(|a, b| b.wide_mm.total_cmp(&a.wide_mm));
        // A crumb beside a wide one is the same.
        let mut out: Vec<Hole> = Vec::new();
        for h in all {
            let is_same = |o: &Hole| sub(o.at_mm, h.at_mm).iter().map(|v| v * v).sum::<f64>().sqrt() < (o.wide_mm + h.wide_mm) / 2.0;
            if !out.iter().any(is_same) {
                out.push(h);
            }
        }
        out
    }

    /// The hollow in which most of what sticks out of the skin lies, if that is no place outside of it.
    pub fn hollow(&self, mesh: &Mesh) -> Option<usize> {
        let owners = vec![(0, 0); mesh.triangles.len()];
        let least = SEEN_MM.max(self.grid.cell);
        let seen: Vec<V> = spots(mesh, &owners, POINTS_MM).iter().map(|s| s.at).filter(|at| self.beyond(*at) > least).collect();
        let reach = (self.radius / self.grid.cell).ceil() as isize + 1;
        let mut votes: BTreeMap<u32, usize> = BTreeMap::new();
        for p in seen.iter().step_by(seen.len().div_ceil(ASKED).max(1)) {
            let at = self.grid.place(self.grid.nearest(*p));
            let mut best = (FAR, 0);
            for x in -reach..=reach {
                for y in -reach..=reach {
                    for z in -reach..=reach {
                        let next = [x, y, z].iter().zip(at).map(|(d, v)| v.wrapping_add_signed(*d)).collect::<Vec<_>>();
                        let far = (x * x + y * y + z * z) as f32;
                        if far < best.0 && (0..3).all(|k| next[k] < self.grid.count[k]) {
                            let i = self.grid.index([next[0], next[1], next[2]]);
                            if self.ball[i] == 0.0 {
                                best = (far, self.hollows().of[i]);
                            }
                        }
                    }
                }
            }
            *votes.entry(best.1).or_default() += 1;
        }
        let (which, _) = votes.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))?;
        (which as usize).checked_sub(1).filter(|w| !self.hollows().holes[*w].is_empty())
    }

    /// `is open at 10.0 20.0 30.0, 43 mm wide: A and B behind it are not covered`, and what helps.
    pub fn told(&self, hollow: usize, names: &[&str]) -> (String, String) {
        let holes = &self.hollows().holes[hollow];
        let one = |h: &Hole| {
            let [x, y, z] = h.at_mm.map(|v| (v * 10.0).round() / 10.0 + 0.0);
            format!("at {x:.1} {y:.1} {z:.1}, {:.0} mm wide", h.wide_mm)
        };
        let places: Vec<String> = holes.iter().take(NAMED).map(one).collect();
        let more = if names.len() > NAMED { format!(" and {} more", names.len() - NAMED) } else { String::new() };
        let what = format!("is open {}, and behind that lie {}{more}", places.join(", and "), names[..names.len().min(NAMED)].join(", "));
        // A tenth more, for the cells and the ball are not finer.
        let enough = (holes[0].wide_mm * 1.1 / 5.0).ceil() * 5.0;
        let help = format!(
            "close it there. If it is meant: `openings {enough}mm` behind the `skin` hides what lies behind openings as wide as this one, and `shows` names what may be seen"
        );
        (what, help)
    }

    pub fn help(&self, name: &str) -> String {
        let wide = 2.0 * self.radius;
        format!(
            "move it, or make the skin larger there; if it may be seen, add it behind `shows`: `skin .. shows {name}`. An opening wider than {wide} mm hides nothing behind it, unless `openings {}mm` says so",
            1.4 * wide
        )
    }
}

/// To the 26 cells around one.
fn ways() -> impl Iterator<Item = [i32; 3]> {
    (0..27).filter(|i| *i != 13).map(|i| [i / 9 - 1, i / 3 % 3 - 1, i % 3 - 1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_ir::solid::Pose;

    fn cup(size: f64, wall: f64, open: f64) -> Vec<Mesh> {
        let half = size / 2.0;
        let block = |low: V, high: V| Mesh::block(low, high);
        vec![
            block([-half, -half, 0.0], [half, half, wall]),
            block([-half, -half, 0.0], [wall - half, half, size]),
            block([half - wall, -half, 0.0], [half, half, size]),
            block([-half, -half, 0.0], [half, wall - half, size]),
            block([-half, half - wall, 0.0], [half, half, size]),
            // The lid leaves a slot.
            block([-half, -half, size - wall], [half - wall - open, half, size]),
        ]
    }

    /// Against the distance of a point from a box, for which there is a formula.
    #[test]
    fn distances_are_those_of_the_formula() {
        let c = Cover::new(&[Mesh::block([0.0; 3], [30.0, 20.0, 10.0])], 40.0).unwrap();
        // Outside of a convex body the middle of the ball comes as close as its radius: beyond the skin is the distance from it.
        for p in [[31.5_f64, 10.0, 5.0], [35.0, 10.0, 5.0], [15.0, -7.0, 5.0], [33.0, 24.0, 5.0], [32.0, 22.0, 11.0], [10.0, 10.0, 22.0]] {
            let far: f64 = (0..3).map(|i| (p[i] - p[i].clamp(0.0, [30.0, 20.0, 10.0][i])).powi_(2)).sum::<f64>().sqrt();
            let mm = c.beyond(p);
            assert!((mm - far).abs() < 1.8 * c.grid.cell, "{p:?}: {mm} instead of {far}, cells of {}", c.grid.cell);
        }
        assert_eq!(c.beyond([15.0, 10.0, 5.0]), 0.0);
        assert_eq!(c.beyond([500.0, 0.0, 0.0]), 20.0);
    }

    #[test]
    fn a_part_behind_an_opening_is_hidden_until_the_ball_gets_in() {
        let part = Mesh::block([-10.0, -10.0, 10.0], [10.0, 10.0, 30.0]);
        let skins = cup(80.0, 2.0, 30.0);
        assert_eq!(Cover::new(&skins, 50.0).unwrap().out(&part), None);
        // A finer ball falls through the slot.
        let out = Cover::new(&skins, 24.0).unwrap().out(&part).unwrap();
        assert!(out.or_more && out.share > 0.9, "{out:?}");
        // Through the wall, by 5 mm.
        let through = Mesh::block([-10.0, -10.0, 10.0], [45.0, 10.0, 30.0]);
        let out = Cover::new(&skins, 50.0).unwrap().out(&through).unwrap();
        assert!((3.9..5.6).contains(&out.mm) && !out.or_more && out.at_mm[0] == 45.0, "{out:?}");
        let same = Cover::new(&skins, 50.0).unwrap().out(&through.placed(&Pose::default())).unwrap();
        assert_eq!(out, same);
    }

    /// Of an opening the place and the width are those of the drawing, once for each hollow.
    #[test]
    fn an_opening_is_named_where_it_is_and_as_wide_as_it_is() {
        // The slot lies at x from 8 to 38, 76 mm long, in the lid.
        let c = Cover::new(&cup(80.0, 2.0, 30.0), 24.0).unwrap();
        let part = Mesh::block([-10.0, -10.0, 10.0], [10.0, 10.0, 30.0]);
        let hollow = c.hollow(&part).expect("it lies in the cup");
        let holes = &c.hollows().holes[hollow];
        let [h] = holes[..] else { panic!("{holes:?}") };
        assert!((h.wide_mm - 30.0).abs() < 3.0 && (h.at_mm[0] - 23.0).abs() < 2.0, "{h:?}");
        assert!(h.at_mm[1].abs() < 6.0 && (h.at_mm[2] - 79.0).abs() < 6.0, "{h:?}");
        // What stands beside the cup is in no hollow, neither is what goes through its wall.
        for (low, high) in [([60.0, -10.0, 10.0], [70.0, 10.0, 30.0]), ([39.0, -10.0, 10.0], [60.0, 10.0, 30.0])] {
            let part = Mesh::block(low, high);
            assert!(c.out(&part).is_some() && c.hollow(&part).is_none(), "{low:?}");
        }
        // With the number that is told it is covered.
        let (what, help) = c.told(hollow, &["Core"]);
        assert!(what.contains("mm wide, and behind that lie Core"), "{what}");
        let enough: f64 = help.split("`openings ").nth(1).unwrap().split("mm").next().unwrap().parse().unwrap();
        assert_eq!(Cover::new(&cup(80.0, 2.0, 30.0), enough).unwrap().out(&part), None, "{help}");
    }

    /// A shell with a piece missing at each flank, as wide as the hollow behind it: one hollow, two openings.
    #[test]
    fn a_shell_that_lacks_both_flanks_has_one_hollow_with_two_openings() {
        let block = |low: V, high: V| Mesh::block(low, high);
        // 160 long, 100 wide, 120 high; at the flanks 90 x 80 are missing.
        let mut skins = vec![
            block([-80.0, -50.0, 0.0], [80.0, 50.0, 2.0]),
            block([-80.0, -50.0, 118.0], [80.0, 50.0, 120.0]),
            block([-80.0, -50.0, 0.0], [-78.0, 50.0, 120.0]),
            block([78.0, -50.0, 0.0], [80.0, 50.0, 120.0]),
        ];
        for y in [-50.0, 48.0] {
            skins.push(block([-80.0, y, 0.0], [-45.0, y + 2.0, 120.0]));
            skins.push(block([45.0, y, 0.0], [80.0, y + 2.0, 120.0]));
            skins.push(block([-45.0, y, 0.0], [45.0, y + 2.0, 20.0]));
            skins.push(block([-45.0, y, 100.0], [45.0, y + 2.0, 120.0]));
        }
        let c = Cover::new(&skins, 25.0).unwrap();
        let part = |x: f64| Mesh::block([x - 10.0, -10.0, 30.0], [x + 10.0, 10.0, 60.0]);
        let (a, b) = (c.hollow(&part(-50.0)), c.hollow(&part(50.0)));
        assert!(a.is_some() && a == b, "{a:?} {b:?}");
        let holes = &c.hollows().holes[a.unwrap()];
        assert_eq!(holes.len(), 2, "{holes:?}");
        for h in holes {
            assert!((h.wide_mm - 80.0).abs() < 8.0 && h.at_mm[0].abs() < 8.0 && (h.at_mm[2] - 60.0).abs() < 4.0, "{h:?}");
            assert!((h.at_mm[1].abs() - 49.0).abs() < 8.0, "{h:?}");
        }
        assert!(holes[0].at_mm[1] * holes[1].at_mm[1] < 0.0, "{holes:?}");
    }
}
