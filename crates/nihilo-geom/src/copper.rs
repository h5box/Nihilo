//! What a layout means in copper and in holes. Everybody who looks at a finished
//! board starts here: rule check, factory files, heat, voltage drop.

use crate::{Shape, edge, place, union};
use nihilo_ir::*;

/// What a piece of copper or a hole is part of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Part and index of the pad in its footprint.
    Pad(PartId, usize),
    /// A paste window, by its index in the footprint: no copper, only on the stencil.
    Window(PartId, usize),
    /// Index in the layout.
    Track(usize),
    Via(usize),
    /// Bare copper for a contact.
    Spot(usize),
    /// Index in the board's holes.
    Screw(usize),
    /// Index in the board's cut-outs.
    Cutout(usize),
    /// Not a hole but beyond the outline: an index in [`edge::missing`](crate::edge::missing).
    Beyond(usize),
}

/// A pad, a track or a via on one layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// None: a pad that is connected to nothing.
    pub net: Option<NetId>,
    pub shape: Shape,
    pub origin: Origin,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    pub net: Option<NetId>,
    pub shape: Shape,
    pub plated: bool,
    pub origin: Origin,
}

/// Copper of one layer without the pours, holes not cut out.
pub fn pieces(d: &Design, l: &Layout, layer: Copper) -> Vec<Piece> {
    let mut out = Vec::new();
    for p in &l.placements {
        for (i, pad) in d.footprint(p.part).pads.iter().enumerate() {
            if p.has_copper(pad, &d.board, layer) {
                out.push(Piece { net: d.pad_net(p.part, pad), shape: place::pad(p, pad), origin: Origin::Pad(p.part, i) });
            }
        }
    }
    for (i, t) in l.tracks.iter().enumerate().filter(|(_, t)| t.layer == layer) {
        out.push(Piece { net: Some(t.net), shape: Shape::stroke(t.from, t.to, t.width_mm), origin: Origin::Track(i) });
    }
    for (i, v) in l.vias.iter().enumerate() {
        out.push(Piece { net: Some(v.net), shape: Shape::disc((v.x_mm, v.y_mm), v.diameter_mm), origin: Origin::Via(i) });
    }
    for (i, s) in l.spots.iter().enumerate().filter(|(_, s)| d.board.copper(s.face) == layer) {
        out.push(Piece { net: Some(s.net), shape: Shape::disc((s.x_mm, s.y_mm), s.diameter_mm), origin: Origin::Spot(i) });
    }
    out
}

/// All copper of one net on one layer, pours included, as areas that do not
/// overlap. Holes are not cut out.
pub fn of_net(d: &Design, l: &Layout, layer: Copper, net: NetId) -> Vec<Polygon> {
    let own = pieces(d, l, layer).into_iter().filter(|p| p.net == Some(net));
    let solid: Vec<Polygon> = own.map(|p| p.shape.polygon(crate::TOLERANCE_MM).into()).collect();
    let poured = l.pours.iter().filter(|p| p.net == net && p.layer == layer);
    let poured: Vec<Polygon> = poured.flat_map(|p| p.polygons.iter().cloned()).collect();
    union(&solid, &poured)
}

/// Every hole in the board, its cut-outs included.
pub fn holes(d: &Design, l: &Layout) -> Vec<Hole> {
    let mut out = Vec::new();
    for p in &l.placements {
        for (i, pad) in d.footprint(p.part).pads.iter().enumerate() {
            if let Some(shape) = place::hole(p, pad) {
                let plated = pad.kind.is_plated();
                let net = d.pad_net(p.part, pad).filter(|_| plated);
                out.push(Hole { net, shape, plated, origin: Origin::Pad(p.part, i) });
            }
        }
    }
    for (i, v) in l.vias.iter().enumerate() {
        let shape = Shape::disc((v.x_mm, v.y_mm), v.drill_mm);
        out.push(Hole { net: Some(v.net), shape, plated: true, origin: Origin::Via(i) });
    }
    for (i, h) in d.board.holes.iter().enumerate() {
        out.push(Hole { net: None, shape: Shape::disc((h.x_mm, h.y_mm), h.drill_mm), plated: false, origin: Origin::Screw(i) });
    }
    for (i, c) in d.board.cutouts.iter().enumerate() {
        out.push(Hole { net: None, shape: place::cutout(c), plated: false, origin: Origin::Cutout(i) });
    }
    for (i, shape) in edge::missing(&d.board).into_iter().enumerate() {
        out.push(Hole { net: None, shape, plated: false, origin: Origin::Beyond(i) });
    }
    out
}
