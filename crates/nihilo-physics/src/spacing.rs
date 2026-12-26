//! Copper of nets with many volts between them: how close it comes.
//!
//! IPC-2221B, table 6-1, millimetres by the largest voltage. A pad with its solder is bare, tracks,
//! vias and areas are under the mask, and laminate insulates best.

use nihilo_geom::classes::PIN_RELIEF_MM;
use nihilo_geom::copper::{self, Origin};
use nihilo_geom::{Grid, Point, Rect, Shape, TOLERANCE_MM, distance, edges, gap, point_segment};
use nihilo_ir::*;
use std::collections::BTreeMap;

/// Below, what every board keeps anyway is enough.
pub const FROM_VOLTS: f64 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cover {
    /// Column B1.
    Laminate,
    /// Column B4, permanent polymer coating.
    Mask,
    /// Column A6, leads of parts without a coating.
    Bare,
}

/// The least that the standard allows.
pub fn least_mm(cover: Cover, volts: f64) -> f64 {
    const VOLTS: [f64; 9] = [15.0, 30.0, 50.0, 100.0, 150.0, 170.0, 250.0, 300.0, 500.0];
    let (row, per_volt) = match cover {
        Cover::Laminate => ([0.05, 0.05, 0.1, 0.1, 0.2, 0.2, 0.2, 0.2, 0.25], 0.0025),
        Cover::Mask => ([0.05, 0.05, 0.13, 0.13, 0.4, 0.4, 0.4, 0.4, 0.8], 0.00305),
        Cover::Bare => ([0.13, 0.25, 0.4, 0.5, 0.8, 0.8, 0.8, 0.8, 1.5], 0.00305),
    };
    VOLTS.iter().position(|v| volts <= *v).map_or(row[8] + (volts - 500.0) * per_volt, |i| row[i])
}

/// What keeps clear of dirt and damage as well. Others ask for 0.64 mm bare and 0.3 mm under the
/// mask from 31 to 100 V, half as much again as the standard for leads and twice as much as under
/// the mask.
pub fn better_mm(cover: Cover, volts: f64) -> f64 {
    let least = least_mm(cover, volts);
    match cover {
        Cover::Laminate => least,
        Cover::Mask => least.max(0.3),
        Cover::Bare => least.max(0.65),
    }
}

/// Between which two voltages the largest one between two nets lies, over all runs, V. Only the
/// extremes of each net are known, not whether they came at the same time.
pub fn volts_between(runs: &[SimReport], a: NetId, b: NetId) -> (f64, f64) {
    let one = |r: &NodeReport| {
        let (a, b) = (r.nets.get(a)?, r.nets.get(b)?);
        // When `a` is highest, `b` is no higher than it ever gets.
        let surely = (a.max_volts - b.max_volts).abs().max((a.min_volts - b.min_volts).abs());
        Some((surely, (a.max_volts - b.min_volts).max(b.max_volts - a.min_volts)))
    };
    runs.iter().flat_map(|r| &r.nodes).filter_map(one).fold((0.0, 0.0), |m, x| (f64::max(m.0, x.0), f64::max(m.1, x.1)))
}

enum Form<'a> {
    Solid(Shape),
    Area(&'a [Polygon]),
}

struct Conductor<'a> {
    net: NetId,
    form: Form<'a>,
    pad: Option<PartId>,
    track: Option<&'a Track>,
}

impl Conductor<'_> {
    fn is_pad_of(&self, part: PartId, net: NetId) -> bool {
        self.pad == Some(part) && self.net == net
    }
}

/// Every two nets with more than [`FROM_VOLTS`] between them that come closer than
/// [`better_mm`], at the place that is worst. Pads of one part are as far apart as its maker
/// made them and do not count, nor does a track where it leaves one of them.
pub fn spacings(d: &Design, l: &Layout, runs: &[SimReport]) -> Vec<Spacing> {
    let mut volts: BTreeMap<(NetId, NetId), (f64, f64)> = BTreeMap::new();
    for a in 0..d.nets.len() {
        for b in a + 1..d.nets.len() {
            let v = volts_between(runs, a, b);
            if v.1 > FROM_VOLTS {
                volts.insert((a, b), v);
            }
        }
    }
    let Some(most) = volts.values().map(|v| v.1).reduce(f64::max) else { return Vec::new() };
    let reach = [Cover::Laminate, Cover::Mask, Cover::Bare].map(|c| better_mm(c, most)).into_iter().fold(0.0, f64::max);
    let mut worst: BTreeMap<(NetId, NetId), (f64, Spacing)> = BTreeMap::new();
    for layer in d.board.coppers() {
        let outside = d.board.face(layer).is_some();
        let solid = copper::pieces(d, l, layer).into_iter().filter_map(|p| {
            let pad = if let Origin::Pad(part, _) = p.origin { Some(part) } else { None };
            let track = if let Origin::Track(i) = p.origin { Some(&l.tracks[i]) } else { None };
            Some(Conductor { net: p.net?, form: Form::Solid(p.shape), pad, track })
        });
        let areas = l.pours.iter().filter(|p| p.layer == layer).map(|p| Conductor {
            net: p.net,
            form: Form::Area(&p.polygons),
            pad: None,
            track: None,
        });
        let all: Vec<Conductor> = solid.chain(areas).collect();
        for_near(&all, reach, |a, b| {
            let nets = (a.net.min(b.net), a.net.max(b.net));
            let Some(&(least_volts, most_volts)) = volts.get(&nets) else { return };
            if a.pad.is_some() && a.pad == b.pad {
                return;
            }
            let cover = match (outside, a.pad.and(b.pad)) {
                (false, _) => Cover::Laminate,
                (_, Some(_)) => Cover::Bare,
                _ => Cover::Mask,
            };
            let (gap_mm, at) = apart(a, b);
            let better = better_mm(cover, most_volts);
            let share = gap_mm / better;
            // Below what the standard asks for, the pins are no excuse.
            let excused =
                || gap_mm >= least_mm(cover, most_volts) - 1e-6 && (leaves_pin(&all, a, b, better) || leaves_pin(&all, b, a, better));
            if share < 1.0 - 1e-6 && worst.get(&nets).is_none_or(|w| share < w.0) && !excused() {
                let bare = cover == Cover::Bare;
                let layer = d.board.copper_name(layer);
                worst.insert(nets, (share, Spacing { nets, layer, at, bare, gap_mm, least_volts, most_volts }));
            }
        });
    }
    worst.into_values().map(|w| w.1).collect()
}

/// Whether a track comes closer than `better` to a pad only where it leaves a pin of the same part, and there no closer than the two pins
/// are to each other.
fn leaves_pin(all: &[Conductor], track: &Conductor, pad: &Conductor, better: f64) -> bool {
    const LOOK_MM: f64 = 0.01;
    let (Some(t), Some(part), Form::Solid(shape)) = (track.track, pad.pad, &pad.form) else { return false };
    let pins = all.iter().filter(|c| c.is_pad_of(part, track.net));
    let pins: Vec<(&Shape, f64)> =
        pins.filter_map(|c| if let Form::Solid(s) = &c.form { Some((s, s.distance(shape))) } else { None }).collect();
    let (dx, dy) = (t.to.0 - t.from.0, t.to.1 - t.from.1);
    let steps = (nihilo_geom::length((dx, dy)) / LOOK_MM).ceil().max(1.0) as usize;
    (0..=steps).map(|k| k as f64 / steps as f64).map(|k| (t.from.0 + k * dx, t.from.1 + k * dy)).all(|q| {
        let gap = shape.distance_to(q) - t.width_mm / 2.0;
        gap >= better - 1e-6 || pins.iter().any(|(own, apart)| own.distance_to(q) <= PIN_RELIEF_MM && gap >= apart - 1e-6)
    })
}

/// Calls `f` with every two pieces of which the boxes are no farther apart than `reach`.
fn for_near<'a>(all: &[Conductor<'a>], reach: f64, mut f: impl FnMut(&Conductor<'a>, &Conductor<'a>)) {
    const CELL_MM: f64 = 2.0;
    let mut grid = Grid::new(CELL_MM);
    let mut solid: Vec<&Conductor> = Vec::new();
    let mut areas: Vec<&Conductor> = Vec::new();
    for c in all {
        match &c.form {
            Form::Solid(s) => {
                let bounds: Rect = s.bounds();
                grid.near(&bounds.grown(reach)).into_iter().for_each(|k| f(solid[k], c));
                grid.insert(bounds);
                solid.push(c);
            }
            Form::Area(_) => areas.push(c),
        }
    }
    for (i, a) in areas.iter().enumerate() {
        solid.iter().chain(&areas[i + 1..]).filter(|c| c.net != a.net).for_each(|c| f(a, c));
    }
}

/// Millimetres between two pieces and a place where it is so.
fn apart(a: &Conductor, b: &Conductor) -> (f64, Point) {
    match (&a.form, &b.form) {
        (Form::Solid(x), Form::Solid(y)) => {
            let bounds = x.bounds();
            let middle = ((bounds.min.0 + bounds.max.0) / 2.0, (bounds.min.1 + bounds.max.1) / 2.0);
            (x.distance(y), x.closest(y).map_or(middle, |(p, _)| p))
        }
        (Form::Area(x), Form::Solid(y)) | (Form::Solid(y), Form::Area(x)) => {
            (distance(x, y), closest(x, &[y.polygon(TOLERANCE_MM).into()]))
        }
        (Form::Area(x), Form::Area(y)) => (gap(x, y), closest(x, y)),
    }
}

/// Where the rims of two areas are closest: at a corner of one of them.
fn closest(a: &[Polygon], b: &[Polygon]) -> Point {
    let corners = |a: &[Polygon], b: &[Polygon]| {
        let all = edges(a).map(|(p, _)| (edges(b).map(|(q, r)| point_segment(p, q, r)).fold(f64::INFINITY, f64::min), p));
        all.fold((f64::INFINITY, (0.0, 0.0)), |m, x| if x.0 < m.0 { x } else { m })
    };
    let (one, other) = (corners(a, b), corners(b, a));
    if one.0 <= other.0 { one.1 } else { other.1 }
}
