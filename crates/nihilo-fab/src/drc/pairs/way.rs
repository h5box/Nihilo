//! The way of one net from pad to pad, read from its tracks and vias.

use super::super::scene::{Form, Scene, What};
use nihilo_geom::Point;
use nihilo_ir::NetId;
use nihilo_ir::math::Exact as _;
use std::collections::BTreeMap;

/// Points of one track closer than this are one.
const SAME_MM: f64 = 1e-4;

/// How far it is, and the vias on the way, by their index in the layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub mm: f64,
    pub vias: Vec<usize>,
}

/// A place where copper of the net can be left or entered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Node {
    /// By its number in the copper of its layer.
    Pad(usize, usize),
    Via(usize, usize),
    /// Layer, and the point in steps of [`SAME_MM`].
    Point(usize, i64, i64),
}

/// All ways of a net.
pub struct Ways {
    nodes: BTreeMap<Node, usize>,
    /// What leads on from each node, how long that is and the via that it is.
    next: Vec<Vec<(usize, f64, Option<usize>)>>,
}

impl Ways {
    pub fn new(s: &Scene, net: NetId) -> Ways {
        let mut w = Ways { nodes: BTreeMap::new(), next: Vec::new() };
        for (layer, copper) in s.copper.iter().enumerate() {
            let mine: Vec<_> = copper.iter().enumerate().filter(|(_, c)| c.net == Some(net)).collect();
            let tracks: Vec<_> =
                mine.iter().filter_map(|(_, c)| if let What::Track(t) = c.what { Some(&s.l.tracks[t]) } else { None }).collect();
            for t in &tracks {
                let length = (t.to.0 - t.from.0).hypot_(t.to.1 - t.from.1);
                let at = |mm: f64| {
                    let part = if length > 0.0 { mm / length } else { 0.0 };
                    (t.from.0 + part * (t.to.0 - t.from.0), t.from.1 + part * (t.to.1 - t.from.1))
                };
                // How far along the track the closest point to another one is.
                let along = |p: Point| {
                    let dot = (p.0 - t.from.0) * (t.to.0 - t.from.0) + (p.1 - t.from.1) * (t.to.1 - t.from.1);
                    if length > 0.0 { (dot / length).clamp(0.0, length) } else { 0.0 }
                };
                let apart = |p: Point, q: Point| (p.0 - q.0).hypot_(p.1 - q.1);
                let mut cuts = vec![0.0, length];
                for end in tracks.iter().flat_map(|o| [o.from, o.to]) {
                    cuts.extend(Some(along(end)).filter(|mm| apart(at(*mm), end) < SAME_MM));
                }
                for (i, c) in &mine {
                    let (Form::Solid(shape), What::Pad(..) | What::Via(_)) = (&c.form, c.what) else { continue };
                    let (middle, node) = match c.what {
                        What::Via(v) => ((s.l.vias[v].x_mm, s.l.vias[v].y_mm), Node::Via(layer, v)),
                        _ => (c.bounds.middle(), Node::Pad(layer, *i)),
                    };
                    let mm = along(middle);
                    if shape.distance_to(at(mm)) == 0.0 {
                        cuts.push(mm);
                        w.join(node, point(layer, at(mm)), apart(at(mm), middle), None);
                    }
                }
                cuts.sort_by(f64::total_cmp);
                cuts.windows(2).for_each(|c| w.join(point(layer, at(c[0])), point(layer, at(c[1])), c[1] - c[0], None));
            }
        }
        // A via, and a pad with a hole, is the same thing in every layer.
        let depth = |layer: usize| s.d.board.copper_depth_mm(nihilo_ir::Copper(layer as u8));
        for layer in 1..s.copper.len() {
            for v in (0..s.l.vias.len()).filter(|v| s.l.vias[*v].net == net) {
                w.join(Node::Via(layer - 1, v), Node::Via(layer, v), depth(layer) - depth(layer - 1), Some(v));
            }
            let pads = |layer: usize| s.copper[layer].iter().enumerate().filter(|(_, c)| c.net == Some(net));
            for (i, a) in pads(layer - 1) {
                for (k, b) in pads(layer) {
                    if matches!((a.what, b.what), (What::Pad(p, x), What::Pad(q, y)) if (p, x) == (q, y)) {
                        w.join(Node::Pad(layer - 1, i), Node::Pad(layer, k), 0.0, None);
                    }
                }
            }
        }
        w
    }

    fn number(&mut self, n: Node) -> usize {
        let new = self.next.len();
        let i = *self.nodes.entry(n).or_insert(new);
        if i == new {
            self.next.push(Vec::new());
        }
        i
    }

    fn join(&mut self, a: Node, b: Node, mm: f64, via: Option<usize>) {
        let (a, b) = (self.number(a), self.number(b));
        if a != b {
            self.next[a].push((b, mm, via));
            self.next[b].push((a, mm, via));
        }
    }

    /// The shortest way between two groups of pads, each a layer and a number in its copper.
    pub fn between(&self, from: &[(usize, usize)], to: &[(usize, usize)]) -> Option<Way> {
        let of = |pads: &[(usize, usize)]| -> Vec<usize> {
            pads.iter().filter_map(|(layer, i)| self.nodes.get(&Node::Pad(*layer, *i)).copied()).collect()
        };
        let (from, to) = (of(from), of(to));
        let mut far = vec![f64::INFINITY; self.next.len()];
        let mut back: Vec<Option<(usize, Option<usize>)>> = vec![None; self.next.len()];
        let mut open = vec![true; self.next.len()];
        from.iter().for_each(|i| far[*i] = 0.0);
        loop {
            // A net has some hundred points at most.
            let near = (0..far.len()).filter(|i| open[*i] && far[*i].is_finite()).min_by(|a, b| far[*a].total_cmp(&far[*b]))?;
            open[near] = false;
            if to.contains(&near) {
                let (mut vias, mut at) = (Vec::new(), near);
                while let Some((before, via)) = back[at] {
                    vias.extend(via);
                    at = before;
                }
                vias.reverse();
                vias.dedup();
                return Some(Way { mm: far[near], vias });
            }
            for (i, mm, via) in &self.next[near] {
                if far[near] + mm < far[*i] {
                    far[*i] = far[near] + mm;
                    back[*i] = Some((near, *via));
                }
            }
        }
    }
}

fn point(layer: usize, (x, y): Point) -> Node {
    let steps = |v: f64| (v / SAME_MM).round() as i64;
    Node::Point(layer, steps(x), steps(y))
}
