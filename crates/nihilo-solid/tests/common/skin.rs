//! A skin as somebody could have drawn it: a bumpy hollow body with a round opening below, in one piece or in two halves.

use nihilo_ir::math::Exact as _;
use nihilo_solid::Mesh;
use std::f64::consts::{PI, TAU};

pub struct Shell {
    pub half_mm: [f64; 3],
    /// How high its middle stands.
    pub high_mm: f64,
    pub wall_mm: f64,
    /// Of the outside, towards +x.
    pub dent_mm: f64,
    /// Half the angle of the opening, seen from the middle.
    pub open_deg: f64,
    pub rows: u32,
    pub columns: u32,
    /// Only the left half, where y is above 0, or the right one.
    pub half: Option<bool>,
}

impl Default for Shell {
    fn default() -> Shell {
        Shell { half_mm: [80.0, 60.0, 70.0], high_mm: 50.0, wall_mm: 2.6, dent_mm: 0.0, open_deg: 25.0, rows: 60, columns: 120, half: None }
    }
}

impl Shell {
    pub fn mesh(&self) -> Mesh {
        let mut out = Mesh::default();
        let (start, turn) = self.half.map_or((0.0, TAU), |left| (if left { 0.0 } else { PI }, PI));
        // A half has a last row of corners, a whole goes on with the first.
        let across = self.columns + u32::from(self.half.is_some());
        let point = |i: u32, j: u32, inner: bool| {
            // From the top down to the rim of the opening.
            let down = (PI - self.open_deg.to_radians()) * f64::from(i) / f64::from(self.rows);
            let (s, c) = down.sin_cos_();
            let (t, u) = (turn * f64::from(j) / f64::from(self.columns) + start).sin_cos_();
            let way = [s * u, s * t, c];
            let bump = 1.0 + 0.07 * (3.0 * way[0]).sin_() * way[2] + 0.05 * way[0] * way[0];
            let skin = [0, 1, 2].map(|k| self.half_mm[k] * bump * way[k]);
            let dent = if way[0] > 0.98 { self.dent_mm } else { 0.0 };
            let less = if inner { self.wall_mm } else { dent };
            // Inwards across the ellipsoid, which the bumps change little.
            let across = [0, 1, 2].map(|k| way[k] / self.half_mm[k]);
            let l = across.iter().map(|v| v * v).sum::<f64>().sqrt();
            let p = [0, 1, 2].map(|k| skin[k] - less * across[k] / l);
            [p[0], p[1], p[2] + self.high_mm]
        };
        let sheets = [false, true].map(|inner| {
            let first = out.corners.len() as u32;
            out.corners.push(point(0, 0, inner));
            for i in 1..=self.rows {
                out.corners.extend((0..across).map(|j| point(i, j, inner)));
            }
            first
        });
        let at = |sheet: usize, i: u32, j: u32| sheets[sheet] + if i == 0 { 0 } else { 1 + (i - 1) * across + j % across };
        for j in 0..self.columns {
            for i in 0..self.rows {
                let [a, b, c, d] = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)].map(|(i, j)| [at(0, i, j), at(1, i, j)]);
                if i > 0 {
                    out.triangles.push([a[0], c[0], d[0]]);
                    out.triangles.push([a[1], d[1], c[1]]);
                }
                out.triangles.push([a[0], b[0], c[0]]);
                out.triangles.push([a[1], c[1], b[1]]);
            }
            let [a, b] = [j, j + 1].map(|j| [at(0, self.rows, j), at(1, self.rows, j)]);
            out.triangles.push([a[0], a[1], b[1]]);
            out.triangles.push([a[0], b[1], b[0]]);
        }
        if self.half.is_some() {
            for i in 0..self.rows {
                for (j, last) in [(0, false), (self.columns, true)] {
                    let [a, b] = [i, i + 1].map(|i| [at(0, i, j), at(1, i, j)]);
                    let two = [[a[0], a[1], b[1]], [a[0], b[1], b[0]]];
                    out.triangles.extend(two.map(|t| if last { [t[0], t[2], t[1]] } else { t }));
                }
            }
        }
        out
    }
}

pub fn stl(mesh: &Mesh) -> Vec<u8> {
    mesh.stl("skin")
}
