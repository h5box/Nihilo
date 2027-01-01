//! Takes out of a layout what means nothing: numbers that are none, parts and
//! nets that do not exist, areas without an inside. What comes after can then
//! compute without fear, and the reader learns what was wrong.

use nihilo_geom::{Point, area, union};
use nihilo_ir::*;
use serde_json::json;
use std::collections::BTreeMap;

/// How far beyond the board something may lie, and how wide a track or via may be, and
/// still be meant.
const BEYOND_MM: f64 = 50.0;
/// Two ways to measure an area differ by less, unless its outline crosses itself.
const CROSSED_MM2: f64 = 1e-3;

/// One kind of damage, with everything that has it.
#[derive(Default)]
struct Damage(BTreeMap<&'static str, Vec<String>>);

impl Damage {
    fn add(&mut self, what: &'static str, who: String) {
        self.0.entry(what).or_default().push(who);
    }

    /// Notes the first complaint that applies. True if there is none.
    fn passes(&mut self, who: impl Fn() -> String, complaints: &[(bool, &'static str)]) -> bool {
        let first = complaints.iter().find(|c| c.0);
        if let Some((_, what)) = first {
            self.add(what, who());
        }
        first.is_none()
    }

    fn findings(self) -> Diags {
        let mut out = Diags::default();
        for (what, mut who) in self.0 {
            who.dedup();
            let more = if who.len() > 3 { format!(" and {} more", who.len() - 3) } else { String::new() };
            let d = Diag::error("F003", format!("the layout is damaged: {what}: {}{more}", who[..who.len().min(3)].join(", ")));
            let d = d.help("make the layout again; it was not checked where it is damaged");
            out.push(d.data(json!({ "damage": what, "count": who.len(), "items": who })));
        }
        out
    }
}

struct Judge<'a> {
    d: &'a Design,
    damage: Damage,
}

/// The part of a layout that can be measured, and what had to be left out.
/// Placements ascend by part, each part once; rings run the way they should.
pub fn sound(d: &Design, l: &Layout) -> (Layout, Diags) {
    let mut j = Judge { d, damage: Damage::default() };
    let sound = Layout {
        placements: j.placements(&l.placements),
        tracks: l.tracks.iter().enumerate().filter(|(i, t)| j.track(*i, t)).map(|(_, t)| *t).collect(),
        vias: l.vias.iter().enumerate().filter(|(i, v)| j.via(*i, v)).map(|(_, v)| *v).collect(),
        spots: l.spots.iter().enumerate().filter(|(i, s)| j.spot(*i, s)).map(|(_, s)| *s).collect(),
        pours: l.pours.iter().filter_map(|p| j.pour(p)).collect(),
        texts: l.texts.iter().filter(|t| j.text(t)).cloned().collect(),
        unrouted: l.unrouted.iter().filter(|u| j.unrouted(u)).cloned().collect(),
        filling: l.filling.clone(),
    };
    (sound, j.damage.findings())
}

impl Judge<'_> {
    fn net(&self, net: NetId) -> String {
        self.d.nets.get(net).map_or(format!("net {net}"), |n| n.name.clone())
    }

    fn unknown(&self, net: NetId) -> (bool, &'static str) {
        (net >= self.d.nets.len(), "a net that does not exist")
    }

    fn far(&self, p: Point) -> bool {
        let b = &self.d.board;
        p.0 < -BEYOND_MM || p.1 < -BEYOND_MM || p.0 > b.width_mm + BEYOND_MM || p.1 > b.height_mm + BEYOND_MM
    }

    /// Complaints about points: some are no numbers, or are nowhere near the board.
    fn place(&self, points: &[Point]) -> [(bool, &'static str); 2] {
        let finite = points.iter().all(|p| p.0.is_finite() && p.1.is_finite());
        [(!finite, "coordinates that are not numbers"), (finite && points.iter().any(|p| self.far(*p)), "far away from the board")]
    }

    fn placements(&mut self, all: &[Placement]) -> Vec<Placement> {
        let d = self.d;
        let mut out: Vec<Placement> = Vec::new();
        for p in all {
            let name = || d.parts.get(p.part).map_or(format!("part {}", p.part), |x| x.path.clone());
            let real = p.part < d.parts.len() && d.def(p.part).on_board();
            let [nan, far] = self.place(&[(p.x_mm, p.y_mm)]);
            let nan = (nan.0 || !p.rot_deg.is_finite(), nan.1);
            let twice = (out.iter().any(|o| o.part == p.part), "a part that is placed twice");
            if self.damage.passes(name, &[(!real, "a part that is not on this board"), twice, nan, far]) {
                out.push(*p);
            }
        }
        if !out.is_sorted_by_key(|p| p.part) {
            out.sort_by_key(|p| p.part);
            self.damage.add("placements out of order", "they have to ascend by part".into());
        }
        for (id, part) in d.real_parts() {
            if !all.iter().any(|p| p.part == id) {
                self.damage.add("a part without a place", part.path.clone());
            }
        }
        out
    }

    fn track(&mut self, i: usize, t: &Track) -> bool {
        let who = || format!("track {i} of {}", self.net(t.net));
        let [nan, far] = self.place(&[t.from, t.to]);
        let [none, wide] = size(&[t.width_mm]);
        let complaints = [self.unknown(t.net), nan, far, none, wide];
        let who = who();
        self.damage.passes(|| who.clone(), &complaints)
    }

    fn via(&mut self, i: usize, v: &Via) -> bool {
        let who = format!("via {i} of {}", self.net(v.net));
        let [nan, far] = self.place(&[(v.x_mm, v.y_mm)]);
        let [none, wide] = size(&[v.drill_mm, v.diameter_mm]);
        let complaints = [self.unknown(v.net), nan, far, none, wide];
        self.damage.passes(|| who.clone(), &complaints)
    }

    fn spot(&mut self, i: usize, s: &Spot) -> bool {
        let who = format!("contact {i} of {}", self.net(s.net));
        let [nan, far] = self.place(&[(s.x_mm, s.y_mm)]);
        let [none, wide] = size(&[s.diameter_mm]);
        let complaints = [self.unknown(s.net), nan, far, none, wide];
        self.damage.passes(|| who.clone(), &complaints)
    }

    fn pour(&mut self, p: &Pour) -> Option<Pour> {
        let who = format!("an area of {}", self.net(p.net));
        let unknown = [self.unknown(p.net)];
        if !self.damage.passes(|| who.clone(), &unknown) {
            return None;
        }
        let polygons: Vec<Polygon> = p.polygons.iter().filter_map(|x| self.polygon(x, &who)).flatten().collect();
        (!polygons.is_empty()).then_some(Pour { polygons, ..*p })
    }

    fn polygon(&mut self, p: &Polygon, who: &str) -> Option<Vec<Polygon>> {
        let rings = || std::iter::once(&p.outer).chain(&p.holes);
        let points: Vec<Point> = rings().flatten().copied().collect();
        let [nan, far] = self.place(&points);
        let empty = (!nan.0 && !far.0 && rings().any(|r| surrounds_nothing(r)), "an outline that surrounds nothing");
        if !self.damage.passes(|| who.to_string(), &[nan, far, empty]) {
            return None;
        }
        let turned = |r: &Vec<Point>, positive: bool| {
            if (ring_area(r) > 0.0) == positive { r.clone() } else { r.iter().rev().copied().collect() }
        };
        let right = Polygon { outer: turned(&p.outer, true), holes: p.holes.iter().map(|h| turned(h, false)).collect() };
        let whole = union(std::slice::from_ref(&right), &[]);
        if (area(&whole) - area(std::slice::from_ref(&right))).abs() > CROSSED_MM2 {
            self.damage.add("an outline that crosses itself", who.to_string());
            return Some(whole);
        }
        if right != *p {
            self.damage.add("an outline that runs the wrong way round", who.to_string());
        }
        Some(vec![right])
    }

    fn text(&mut self, t: &SilkText) -> bool {
        let [nan, far] = self.place(&[(t.x_mm, t.y_mm)]);
        let nan = (nan.0 || !t.rot_deg.is_finite(), nan.1);
        self.damage.passes(|| format!("the text {:?}", t.text), &[nan, far])
    }

    fn unrouted(&mut self, u: &Unrouted) -> bool {
        let who = format!("a missing connection of {}", self.net(u.net));
        let [nan, far] = self.place(&[u.from, u.to]);
        let complaints = [self.unknown(u.net), nan, far];
        self.damage.passes(|| who.clone(), &complaints)
    }
}

/// Complaints about widths.
fn size(all: &[f64]) -> [(bool, &'static str); 2] {
    let some = all.iter().all(|x| *x > 0.0);
    [(!some, "copper without a width"), (some && all.iter().any(|x| *x > BEYOND_MM), "copper wider than 50 mm")]
}

/// Also a ring like an 8 has no area in sum, but it does surround something.
fn surrounds_nothing(r: &[Point]) -> bool {
    let full = |r: Vec<Point>| area(&union(&[r.into()], &[])) > 0.0;
    let some = ring_area(r).abs() > 1e-9 || full(r.to_vec()) || full(r.iter().rev().copied().collect());
    r.len() < 3 || !some
}

/// Positive for a ring that runs counter-clockwise.
fn ring_area(r: &[Point]) -> f64 {
    area(&[Polygon::from(r.to_vec())])
}
