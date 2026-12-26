//! What lies over the board and is soldered to nothing: a cell, a motor, a weight.

use crate::math::Exact as _;
use crate::{BoardSpec, Face, Side};
use serde::{Deserialize, Serialize};

/// A box that lies over one side of the board and is delivered with it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LooseBody {
    pub name: String,
    /// The side that it lies over.
    pub side: Face,
    /// Width and depth as it lies without `rot_deg`, and its height.
    pub size_mm: (f64, f64, f64),
    /// Its middle, seen from the component side.
    pub x_mm: f64,
    pub y_mm: f64,
    pub rot_deg: f64,
    /// Between the surface of the board and the body.
    pub above_mm: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass_g: Option<f64>,
}

impl LooseBody {
    /// Under which name [`Design::stated`](crate::Design::stated) has the statement of the one with this number.
    pub fn said(number: usize) -> String {
        format!("body {number}")
    }

    /// From the surface of the board to its far side.
    pub fn top_mm(&self) -> f64 {
        self.above_mm + self.size_mm.2
    }

    /// Its corners in plan, counter-clockwise.
    pub fn corners(&self) -> [(f64, f64); 4] {
        let (w, h) = (self.size_mm.0 / 2.0, self.size_mm.1 / 2.0);
        let (s, c) = self.rot_deg.to_radians().sin_cos_();
        [(-w, -h), (w, -h), (w, h), (-w, h)].map(|(x, y)| (self.x_mm + x * c - y * s, self.y_mm + x * s + y * c))
    }

    /// How far it reaches beyond one side of the rectangle around the board; 0 if it does not.
    pub fn over_edge_mm(&self, b: &BoardSpec, side: Side) -> f64 {
        let beyond = |(x, y): (f64, f64)| match side {
            Side::Left => -x,
            Side::Right => x - b.width_mm,
            Side::Bottom => -y,
            Side::Top => y - b.height_mm,
        };
        self.corners().into_iter().map(beyond).fold(0.0, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_that_is_longer_than_its_board() {
        let b = BoardSpec { width_mm: 60.0, height_mm: 30.0, ..BoardSpec::default() };
        let cell = |rot_deg| LooseBody {
            name: "cell".into(),
            side: Face::Top,
            size_mm: (65.0, 18.0, 18.0),
            x_mm: 30.0,
            y_mm: 15.0,
            rot_deg,
            above_mm: 3.0,
            mass_g: None,
        };
        let over =
            |rot: f64| [Side::Left, Side::Right, Side::Bottom, Side::Top].map(|s| (cell(rot).over_edge_mm(&b, s) * 1e6).round() / 1e6);
        assert_eq!((over(0.0), cell(0.0).top_mm()), ([2.5, 2.5, 0.0, 0.0], 21.0));
        assert_eq!(over(90.0), [0.0, 0.0, 17.5, 17.5]);
    }
}
