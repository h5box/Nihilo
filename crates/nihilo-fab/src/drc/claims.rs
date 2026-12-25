//! Nets are read from the copper. A track, a via or an area belongs to the pads it
//! hangs on, whatever the layout says.

use super::fault::{list, spot};
use super::gaps::pairs;
use super::scene::{EPS_MM, Scene, What};
use nihilo_ir::*;
use serde_json::json;
use std::collections::BTreeMap;

/// The layout with the nets that its copper really has, and what had to be changed.
/// None if every claim is right.
pub fn corrected(s: &Scene) -> Option<(Layout, Diags)> {
    let graph = Graph::new(s)?;
    let real = graph.nets(s);
    let mut l = s.l.clone();
    let mut wrong: BTreeMap<(NetId, NetId), Vec<String>> = BTreeMap::new();
    let mut areas: BTreeMap<(usize, usize), NetId> = BTreeMap::new();
    for (i, what) in graph.what.iter().enumerate() {
        let Some(net) = real[i] else { continue };
        let (claim, at) = match *what {
            What::Pad(..) => continue,
            What::Track(i) => {
                let t = &mut l.tracks[i];
                (std::mem::replace(&mut t.net, net), format!("a track at {}", spot(t.from, Some(s.d.board.copper_name(t.layer)))))
            }
            What::Via(i) => {
                let v = &mut l.vias[i];
                (std::mem::replace(&mut v.net, net), format!("a via at {}", spot((v.x_mm, v.y_mm), None)))
            }
            What::Spot(i) => {
                let c = &mut l.spots[i];
                (std::mem::replace(&mut c.net, net), format!("a contact at {}", spot((c.x_mm, c.y_mm), Some(c.face.into()))))
            }
            What::Area(i, k) => {
                areas.insert((i, k), net);
                let p = &l.pours[i];
                (p.net, format!("an area at {}", spot(p.polygons[k].outer[0], Some(s.d.board.copper_name(p.layer)))))
            }
        };
        if claim != net {
            wrong.entry((claim, net)).or_default().push(at);
        }
    }
    if wrong.is_empty() {
        return None;
    }
    // One pour for each polygon, because each may hang on another net.
    l.pours = (l.pours.iter().enumerate())
        .flat_map(|(i, p)| p.polygons.iter().enumerate().map(move |(k, x)| (i, k, p, x)))
        .map(|(i, k, p, x)| Pour { net: areas.get(&(i, k)).copied().unwrap_or(p.net), layer: p.layer, polygons: vec![x.clone()] })
        .collect();
    let mut out = Diags::default();
    for ((claim, net), mut at) in wrong {
        at.sort();
        at.dedup();
        let (claim, net) = (&s.d.nets[claim].name, &s.d.nets[net].name);
        let text = format!("the layout is damaged: copper that claims to be {claim} hangs only on pads of {net}: {}", list(&at, 3));
        let help = format!("give it the net {net}, or lay it where {claim} is; it was checked as {net}");
        out.push(
            Diag::error("F003", text)
                .about(claim.clone())
                .about(net.clone())
                .help(help)
                .data(json!({ "claims": claim, "is": net, "items": at })),
        );
    }
    Some((l, out))
}

/// What touches what, on every layer and through the board.
struct Graph {
    what: Vec<What>,
    next: Vec<Vec<usize>>,
}

impl Graph {
    /// None if nothing touches copper of another net.
    fn new(s: &Scene) -> Option<Graph> {
        let mut touching: Vec<(What, What)> = Vec::new();
        let mut conflict = false;
        for copper in &s.copper {
            pairs(copper, EPS_MM, |a, b| {
                if !conflict && !s.related(a, b) && a.gap(b, EPS_MM).is_some() {
                    conflict = true;
                }
            });
        }
        if !conflict {
            return None;
        }
        for copper in &s.copper {
            pairs(copper, EPS_MM, |a, b| {
                if a.gap(b, EPS_MM).is_some() {
                    touching.push((a.what, b.what));
                }
            });
        }
        // Pads with a hole and vias are the same thing on every layer.
        let mut what: Vec<What> = s.copper.iter().flatten().map(|c| c.what).collect();
        what.sort_unstable();
        what.dedup();
        let index = |w: What| what.binary_search(&w).expect("all copper is listed");
        let mut next = vec![Vec::new(); what.len()];
        for (a, b) in touching {
            next[index(a)].push(index(b));
            next[index(b)].push(index(a));
        }
        Some(Graph { what, next })
    }

    /// For everything that hangs on pads of one net and claims to be of another: the net
    /// of the pads. Where pads of several nets hang together there is a short, and the
    /// claims tell best who made it.
    fn nets(&self, s: &Scene) -> Vec<Option<NetId>> {
        let claim = |w: What| match w {
            What::Pad(part, i) => s.d.pad_net(part, &s.d.footprint(part).pads[i]),
            What::Track(i) => Some(s.l.tracks[i].net),
            What::Via(i) => Some(s.l.vias[i].net),
            What::Spot(i) => Some(s.l.spots[i].net),
            What::Area(i, _) => Some(s.l.pours[i].net),
        };
        let mut out = vec![None; self.what.len()];
        let mut seen = vec![false; self.what.len()];
        for start in 0..self.what.len() {
            if std::mem::replace(&mut seen[start], true) {
                continue;
            }
            let mut all = vec![start];
            let mut k = 0;
            while k < all.len() {
                for n in &self.next[all[k]] {
                    if !std::mem::replace(&mut seen[*n], true) {
                        all.push(*n);
                    }
                }
                k += 1;
            }
            let pad = |i: &&usize| matches!(self.what[**i], What::Pad(..));
            let mut nets: Vec<NetId> = all.iter().filter(pad).filter_map(|i| claim(self.what[*i])).collect();
            nets.sort_unstable();
            nets.dedup();
            if let [net] = nets[..] {
                all.iter().filter(|i| !pad(i) && claim(self.what[**i]) != Some(net)).for_each(|i| out[*i] = Some(net));
            }
        }
        out
    }
}
