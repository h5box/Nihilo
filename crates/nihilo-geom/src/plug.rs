//! How plugs get to their sockets, along the board and through its edge. The case is
//! opened there, the test jig leaves them their way, and the placer keeps two of them
//! from needing the same one.

use crate::Point;
use nihilo_ir::{Design, Layer, Opening, OpeningKind, PartId, Placement, Side};

/// How a plug gets to its socket.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    pub part: PartId,
    pub side: Side,
    /// From and to along the edge, in board coordinates.
    pub along: (f64, f64),
    /// How far the mouth of the socket is outside the edge of the board.
    pub mouth: f64,
    /// Counted from the upper side of the board.
    pub z: (f64, f64),
}

impl Way {
    /// By how much this plug, with its grip, and that of another part would have to move
    /// apart along the edge to be plugged in at the same time; 0 if they can.
    pub fn shared(&self, other: &Way) -> f64 {
        let shared = |p: (f64, f64), q: (f64, f64)| p.1.min(q.1) - p.0.max(q.0);
        let meet = self.part != other.part && self.side == other.side && shared(self.z, other.z) > 1e-9;
        let middle = |w: &Way| (w.along.0 + w.along.1) / 2.0;
        let width = |w: &Way| w.along.1 - w.along.0;
        let by = (width(self) + width(other)) / 2.0 - (middle(self) - middle(other)).abs();
        if meet && by > 1e-9 { by } else { 0.0 }
    }

    /// Whether something from and to these heights is as high as the plug.
    pub fn meets(&self, (low, high): (f64, f64)) -> bool {
        low < self.z.1 && high > self.z.0
    }

    /// Two corners of what the plug passes outside of the board, whose size is given.
    pub fn before(&self, (width, height): (f64, f64)) -> (Point, Point) {
        const FAR: f64 = 1000.0;
        let (from, to) = self.along;
        match self.side {
            Side::Left => ((-FAR, from), (0.0, to)),
            Side::Right => ((width, from), (width + FAR, to)),
            Side::Bottom => ((from, -FAR), (to, 0.0)),
            Side::Top => ((from, height), (to, height + FAR)),
        }
    }

    pub fn shifted(&self, x: f64, y: f64) -> Way {
        let by = if matches!(self.side, Side::Left | Side::Right) { y } else { x };
        Way { along: (self.along.0 + by, self.along.1 + by), ..*self }
    }
}

/// Distance along an edge of the board, and how far outside of it a point is.
pub fn local(d: &Design, side: Side, p: Point) -> (f64, f64) {
    let b = &d.board;
    match side {
        Side::Left => (p.1, -p.0),
        Side::Right => (p.1, p.0 - b.width_mm),
        Side::Bottom => (p.0, -p.1),
        Side::Top => (p.0, p.1 - b.height_mm),
    }
}

/// Where a plug comes from: the way the part faces or, if its footprint does not say,
/// the way from its middle to the opening. A unit vector.
pub fn direction(d: &Design, at: &Placement, o: &Opening) -> Option<Point> {
    let body = d.body(at.part);
    let (x, y) = match d.footprint(at.part).edge {
        Some(e) => outwards(e.faces),
        None => (o.at_mm.0 - body.offset_mm.0, o.at_mm.1 - body.offset_mm.1),
    };
    let (from, to) = (at.apply((0.0, 0.0)), at.apply((x, y)));
    let l = (x * x + y * y).sqrt();
    (l > 0.1).then(|| ((to.0 - from.0) / l, (to.1 - from.1) / l))
}

fn outwards(side: Side) -> Point {
    match side {
        Side::Left => (-1.0, 0.0),
        Side::Right => (1.0, 0.0),
        Side::Top => (0.0, 1.0),
        Side::Bottom => (0.0, -1.0),
    }
}

/// The edge that a direction points to; `None` at a slant.
fn side(towards: Point) -> Option<Side> {
    match towards {
        (x, _) if x > 0.999 => Some(Side::Right),
        (x, _) if x < -0.999 => Some(Side::Left),
        (_, y) if y > 0.999 => Some(Side::Top),
        (_, y) if y < -0.999 => Some(Side::Bottom),
        _ => None,
    }
}

/// The edge that a part looks at which belongs to one; `None` for others and at a slant.
pub fn faces(d: &Design, at: &Placement) -> Option<Side> {
    let (from, to) = (at.apply((0.0, 0.0)), at.apply(outwards(d.footprint(at.part).edge?.faces)));
    side((to.0 - from.0, to.1 - from.1))
}

/// The way of a plug, unless it comes from above or at a slant.
pub fn way(d: &Design, at: &Placement, o: &Opening) -> Option<Way> {
    let side = side(direction(d, at, o)?)?;
    let (middle, mouth) = local(d, side, at.apply((o.at_mm.0, o.at_mm.1)));
    let z = |height: f64| if at.layer == Layer::Bottom { -d.board.thickness_mm - height } else { height };
    let (a, b) = (z(o.at_mm.2 - o.size_mm.1 / 2.0), z(o.at_mm.2 + o.size_mm.1 / 2.0));
    let half = o.size_mm.0 / 2.0;
    Some(Way { part: at.part, side, along: (middle - half, middle + half), mouth, z: (a.min(b), a.max(b)) })
}

/// The ways of all plugs that come along the board and at right angles to an edge.
pub fn ways<'a>(d: &'a Design, at: &'a Placement) -> impl Iterator<Item = Way> + 'a {
    d.body(at.part).openings.iter().filter(|o| o.kind == OpeningKind::Plug).filter_map(|o| way(d, at, o))
}
