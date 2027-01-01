//! Takes narrow pieces out of the areas of nets that carry much, where they are known to get hot.
//! Such a piece is the shortest way but not the only one, and more current goes through it than
//! it stands.

use super::Spot;
use super::missing::groups;
use super::scene::Scene;
use crate::drc::width;
use crate::layout::pour::{Anchor, Fill, held_by};
use nihilo_geom::{Shape, area, copper, distance, grow, point_segment, subtract, union};
use nihilo_ir::{Design, Layout, Polygon, Track};

/// Copper that is narrower than this is a neck.
const NECK_MM: f64 = 1.5;
/// The curves of the wide pieces err inwards: what is left of this along their rim is no neck.
const HAIR_MM: f64 = 0.02;
/// A neck is meant by a hot place in it or so close to it.
const NEAR_MM: f64 = 0.5;

/// Takes the necks at these places out, unless something would no longer be connected.
pub fn take_out(d: &Design, s: &Scene, l: &Layout, fills: &mut [Fill], hot: &[Spot]) {
    let thin = s.board.rules.track_mm / 2.0;
    for spot in hot {
        let Some(i) = fills.iter().position(|f| f.net == spot.net && Some(f.layer) == spot.layer) else { continue };
        let there = Shape::disc(spot.at, 0.0);
        let near = |n: &Polygon| distance(std::slice::from_ref(n), &there) <= NEAR_MM;
        let gone: Vec<Polygon> = necks(&fills[i].polygons, s.board.rules.clearance_mm).into_iter().filter(near).collect();
        if gone.is_empty() {
            continue;
        }
        let apart = groups(s, l, spot.net, fills);
        // No slivers stay beside the cut.
        let left = grow(&grow(&subtract(&fills[i].polygons, &gone), -thin), thin);
        let (mut polygons, mut pieces) = (Vec::new(), Vec::new());
        for polygon in left {
            let held = held_by(d, s, l, spot.net, fills[i].layer, &polygon);
            // What nothing but tracks leads to is of no use.
            if held.iter().flatten().any(|a| !matches!(a, Anchor::Track(_))) {
                polygons.push(polygon);
                pieces.extend(held);
            }
        }
        let new = Fill { net: spot.net, layer: fills[i].layer, polygons, pieces };
        let old = std::mem::replace(&mut fills[i], new);
        if groups(s, l, spot.net, fills) > apart {
            fills[i] = old;
        }
    }
}

/// Whether the rule check finds the copper of a net narrower than a track where `t` would lie.
pub fn is_at(d: &Design, l: &Layout, t: &Track) -> bool {
    let limit = d.board.rules.track_mm - 2.0 * width::NECK_MM;
    let areas = l.pours.iter().filter(|p| (p.net, p.layer) == (t.net, t.layer)).flat_map(|p| p.polygons.iter().cloned());
    let whole = union(&areas.collect::<Vec<_>>(), &copper::of_net(d, l, t.layer, t.net));
    whole.iter().flat_map(|p| width::cuts(p, limit)).any(|n| point_segment(n.at(), t.from, t.to) < t.width_mm / 2.0)
}

/// The narrow pieces of an area, each with a gap between the wide ones that it joins.
fn necks(whole: &[Polygon], gap: f64) -> Vec<Polygon> {
    let size = |p: &Polygon| area(std::slice::from_ref(p));
    let mut middles = grow(whole, -NECK_MM / 2.0);
    middles.sort_by(|a, b| size(b).total_cmp(&size(a)));
    let mut wide: Vec<Polygon> = Vec::new();
    for middle in middles {
        wide.extend(subtract(&grow(&[middle], NECK_MM / 2.0), &grow(&wide, gap)));
    }
    grow(&grow(&subtract(whole, &wide), -HAIR_MM), HAIR_MM)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_geom::Point;

    fn rect(a: Point, b: Point) -> Vec<Point> {
        vec![a, (b.0, a.1), b, (a.0, b.1)]
    }

    #[test]
    fn a_neck_is_what_a_wide_track_does_not_fit_into() {
        let sides = [rect((0.0, 0.0), (5.0, 5.0)), rect((9.0, 0.0), (14.0, 5.0)), rect((4.0, 2.0), (10.0, 2.6))];
        let whole = nihilo_geom::union(&sides.map(Polygon::from), &[]);
        let found = necks(&whole, 0.2);
        // The bar between them; the others are the corners, which are round afterwards.
        let long: Vec<&Polygon> = found.iter().filter(|n| area(std::slice::from_ref(n)) > 0.5).collect();
        assert_eq!(long.len(), 1, "{found:?}");
        // Not quite 4 mm long: a wide disc reaches a little into its ends.
        assert!((3.7 * 0.6..4.0 * 0.6).contains(&area(std::slice::from_ref(long[0]))), "{long:?}");
        let wide = necks(&[rect((0.0, 0.0), (5.0, 1.0 + NECK_MM)).into()], 0.2);
        assert!(wide.iter().all(|n| area(std::slice::from_ref(n)) < 0.2), "{wide:?}");
    }
}
