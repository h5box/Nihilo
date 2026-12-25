//! Sheet metal: a flat form with flanges bent up or down at its edges.
//!
//! A flange is made of ordinary features, so that the solid is the one that comes back from the maker; what
//! it was before it was bent is kept beside them.

use crate::math::Exact as _;
use crate::solid::{Feature, Form, Loop, Piece, Pose, SolidSpec, Work};
use serde::{Deserialize, Serialize};

/// Sides of a sheet at which it can be bent, and by how many degrees about z the side is turned from `back`.
const EDGES: [(&str, f64); 4] = [("back", 0.0), ("left", 90.0), ("front", 180.0), ("right", -90.0)];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Flange {
    pub name: String,
    /// The feature and the side of it at which the bend begins.
    pub on: String,
    pub side: String,
    /// From where the outer faces of both would meet to the free end.
    pub length_mm: f64,
    /// Towards `top` of what it is bent from, or towards `bottom`.
    pub up: bool,
    pub angle_deg: f64,
    /// Inside of the bend.
    pub radius_mm: f64,
    pub thick_mm: f64,
    pub wide_mm: f64,
    /// Its middle from the middle of the side, to the right for somebody who stands on `top` and looks at the
    /// side.
    pub beside_mm: f64,
}

/// The edge of a sheet: how long it is, how thick the sheet is, and where its middle lies at the bottom.
/// Of `at`, y points out of the sheet and z to its top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub long_mm: f64,
    pub thick_mm: f64,
    pub at: Pose,
}

/// `None` unless it is a side of a flat box.
pub fn edge(form: &Form, side: &str) -> Option<Edge> {
    let Form::Box { low, high } = form else { return None };
    let (_, turn) = EDGES.iter().find(|e| e.0 == side)?;
    let size = [0, 1, 2].map(|i| high[i] - low[i]);
    if size[2] >= size[0].min(size[1]) {
        return None;
    }
    let [x, y] = [0, 1].map(|i| (low[i] + high[i]) / 2.0);
    let (long_mm, at) = match side {
        "back" => (size[0], [x, high[1]]),
        "front" => (size[0], [x, low[1]]),
        "left" => (size[1], [low[0], y]),
        _ => (size[1], [high[0], y]),
    };
    let at = Pose::at(at[0], at[1], low[2]).turned([0.0, 0.0, 1.0], *turn);
    Some(Edge { long_mm, thick_mm: size[2], at })
}

/// Sine and cosine that are exact for a right angle.
fn turn(degrees: f64) -> (f64, f64) {
    let (s, c) = degrees.to_radians().sin_cos_();
    if degrees == 90.0 { (1.0, 0.0) } else { (s, c) }
}

impl Flange {
    /// From where the outer faces would meet back to where the bend begins or ends.
    pub fn setback_mm(&self) -> f64 {
        let half = if self.angle_deg == 90.0 { 1.0 } else { (self.angle_deg.to_radians() / 2.0).tan_() };
        (self.radius_mm + self.thick_mm) * half
    }

    /// The flat part behind the bend.
    pub fn straight_mm(&self) -> f64 {
        self.length_mm - self.setback_mm()
    }

    /// What the bend takes of the flat sheet; `neutral` is the part of the thickness, from inside, at which
    /// the material becomes neither longer nor shorter.
    pub fn allowance_mm(&self, neutral: f64) -> f64 {
        self.angle_deg.to_radians() * (self.radius_mm + neutral * self.thick_mm)
    }

    fn middle(&self, edge: &Edge) -> Pose {
        Pose::at(self.beside_mm, 0.0, 0.0).then(&edge.at)
    }

    /// Where the flat part stands, seen from its edge: as if it were the sheet itself, x along the edge, y to the
    /// free end and z to the top.
    pub fn place(&self, edge: &Edge) -> Pose {
        let (s, c) = turn(self.angle_deg);
        let (inner, outer) = (self.radius_mm, self.radius_mm + self.thick_mm);
        // The bottom of the sheet runs outside of a bend that goes up and inside of one that goes down.
        let (radius, sign) = if self.up { (outer, 1.0) } else { (inner, -1.0) };
        let end = Pose::at(0.0, radius * s, sign * radius * (1.0 - c)).turned([1.0, 0.0, 0.0], sign * self.angle_deg);
        end.then(&self.middle(edge))
    }

    /// The bend, the flat part that has the name of the flange, and beside a flange that is
    /// narrower than its edge the slots that keep the sheet from tearing.
    pub fn features(&self, edge: &Edge) -> Vec<(String, Work)> {
        let t = self.thick_mm;
        let (inner, outer) = (self.radius_mm, self.radius_mm + t);
        let (below, above, sign) = if self.up { (outer, inner, 1.0) } else { (inner, outer, -1.0) };
        let centre = if self.up { outer } else { -inner };
        let on = |radius: f64, degrees: f64| {
            let (s, c) = turn(degrees);
            [radius * s, centre - sign * radius * c]
        };
        let a = self.angle_deg;
        let pieces = vec![
            Piece { to: on(below, a), via: Some(on(below, a / 2.0)) },
            Piece { to: on(above, a), via: None },
            Piece { to: on(above, 0.0), via: Some(on(above, a / 2.0)) },
            Piece { to: on(below, 0.0), via: None },
        ];
        let bend = Form::Prism { outline: Loop::Path { start: on(below, 0.0), pieces }.into(), height: self.wide_mm };
        // Drawn in y and z, and along x.
        let across = Pose { at_mm: [-self.wide_mm / 2.0, 0.0, 0.0], ..Pose::facing(0, true) };
        let half = self.wide_mm / 2.0;
        let flat = Form::Box { low: [-half, 0.0, 0.0], high: [half, self.straight_mm(), t] };
        let mut out = vec![
            (format!("{}.bend", self.name), Work::Add { form: bend, places: vec![across.then(&self.middle(edge))] }),
            (self.name.clone(), Work::Add { form: flat, places: vec![self.place(edge)] }),
        ];
        let slots = [-1.0, 1.0].into_iter().filter(|side| edge.long_mm / 2.0 - side * self.beside_mm - half > 1e-6);
        let slots: Vec<Pose> = slots.map(|side| Pose::at(side * (half + t / 2.0), 0.0, 0.0).then(&self.middle(edge))).collect();
        if !slots.is_empty() {
            let slot = Form::Box { low: [-t / 2.0, -t, -0.1 * t], high: [t / 2.0, 0.1 * t, 1.1 * t] };
            out.push((format!("{}.relief", self.name), Work::Cut { form: slot, places: slots }));
        }
        out
    }
}

impl SolidSpec {
    /// The edge at which a flange begins, or `None` when what it names is no edge of a sheet.
    pub fn edge_of(&self, f: &Flange) -> Option<Edge> {
        let on = self.features.iter().find(|x| x.name == f.on)?;
        let Work::Add { form, places } = &on.work else { return None };
        let [place] = places[..] else { return None };
        edge(form, &f.side).map(|e| Edge { at: e.at.then(&place), ..e })
    }

    /// Adds a flange at an edge that is there; without one nothing.
    pub fn flange(mut self, f: Flange) -> SolidSpec {
        let Some(edge) = self.edge_of(&f) else { return self };
        self.features.extend(f.features(&edge).into_iter().map(|(name, work)| Feature { name, work, span: None }));
        self.flanges.push(f);
        self
    }
}
