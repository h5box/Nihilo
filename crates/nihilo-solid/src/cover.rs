//! What lies behind a skin and what looks out of it.
//!
//! A skin has openings, so no line says where its inside begins. A ball does: it rolls around the outside and into every hollow
//! that is wide enough for it. Where no point of it can get to is behind the skin.

use crate::Mesh;
use crate::grid::{FAR, Grid};
use crate::making::spots;
use crate::rays::{V, sub};
use nihilo_ir::math::Exact as _;
use std::collections::VecDeque;

/// The longest side of the skin has so many cells, and none is finer or coarser than this.
const CELLS: f64 = 150.0;
const CELL_MM: [f64; 2] = [0.4, 2.0];
/// Less than this nobody sees or measures on a print.
const SEEN_MM: f64 = 1.0;
/// From one point of a part that is looked at to the next.
const POINTS_MM: f64 = 2.0;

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

pub(crate) struct Cover {
    grid: Grid,
    /// Half of the widest opening that nothing looks out of.
    radius: f64,
    /// From each cell to the nearest middle of the ball, in cells, squared.
    ball: Vec<f32>,
}

impl Cover {
    /// None around nothing.
    pub fn new(skins: &[Mesh], openings_mm: f64) -> Option<Cover> {
        let radius = openings_mm / 2.0;
        let ends = skins.iter().filter(|m| !m.triangles.is_empty()).map(crate::drawn::ends);
        let (low, high) = ends.reduce(|a, b| ([0, 1, 2].map(|i| a.0[i].min(b.0[i])), [0, 1, 2].map(|i| a.1[i].max(b.1[i]))))?;
        let size = sub(high, low);
        let cell = (size.into_iter().fold(0.0, f64::max) / CELLS).clamp(CELL_MM[0], CELL_MM[1]);
        // The ball has to get around it.
        let grid = Grid::around((low, high), cell, radius + 3.0 * cell);
        let mut near = vec![FAR; grid.len()];
        skins.iter().for_each(|m| grid.fill(m, &mut near));
        grid.away(&mut near);
        // Middles of the ball: as far from the skin as it is thick, and with a way to them from outside.
        let least = (radius / cell).powi_(2) as f32;
        let mut ball = vec![FAR; near.len()];
        let mut open = VecDeque::from([0]);
        ball[0] = 0.0;
        while let Some(i) = open.pop_front() {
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
                        open.push_back(j);
                    }
                }
            }
        }
        grid.away(&mut ball);
        Some(Cover { grid, radius, ball })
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

    pub fn help(&self, name: &str) -> String {
        let wide = 2.0 * self.radius;
        format!(
            "move it, or make the skin larger there; if it may be seen, add it behind `shows`: `skin .. shows {name}`. An opening wider than {wide} mm hides nothing behind it, unless `openings {}mm` says so",
            1.4 * wide
        )
    }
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
}
