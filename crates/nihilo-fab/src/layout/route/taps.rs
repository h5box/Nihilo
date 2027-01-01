//! Pins that take the voltage of their net at one other pin alone. While routing, each is a net
//! of its own that ends in a short track out of the pad of that other pin: so nothing else of
//! the net comes near it, neither tracks nor areas.

use super::scene::{CLEAR_OF_KEEPOUT, Kind, Scene, Sheets, Terminal};
use nihilo_geom::{Point, Shape};
use nihilo_ir::*;
use std::collections::BTreeSet;

/// How far the track out of the pad goes beyond where the net of the pad has to keep away.
const STUB_MM: f64 = 0.1;
/// How deep it reaches into the pad beyond its round end.
const DEEP_MM: f64 = 0.1;

/// The device with a net for every tap.
pub struct Split {
    pub design: Design,
    /// By tap, its net, and that to which it belongs in the device.
    nets: Vec<(NetId, NetId)>,
}

/// Where a track leaves a pad.
struct Way {
    from: Point,
    to: Point,
    layer: Copper,
}

impl Split {
    pub fn new(d: &Design) -> Split {
        let (mut design, mut nets) = (d.clone(), Vec::new());
        for t in &d.taps {
            let pin = &mut design.parts[t.pin.part].pins[t.pin.pin];
            let Some(old) = *pin else { continue };
            let new = design.nets.len();
            *pin = Some(new);
            design.nets[old].pins.retain(|p| *p != t.pin);
            let net = Net {
                kind: NetKind::Signal,
                class: NetClass { peak_volts: design.nets[old].class.peak_volts, ..NetClass::default() },
                pins: vec![t.pin],
                ..design.nets[old].clone()
            };
            design.nets.push(net);
            nets.push((new, old));
        }
        Split { design, nets }
    }

    /// Adds the ends of the taps to the scene. Returns their tracks.
    pub fn open(&self, s: &mut Scene, placements: &[Placement]) -> Vec<Track> {
        let mut out: Vec<Track> = Vec::new();
        for (t, (net, _)) in self.taps().zip(&self.nets) {
            let Some(p) = placements.iter().find(|p| p.part == t.at.part) else { continue };
            let Some(way) = self.way(s, p, t.at) else { continue };
            let width = s.board.rules.track_mm;
            s.pads.push(Terminal {
                net: Some(*net),
                part: p.part,
                pin: None,
                shape: Shape::stroke(way.from, way.to, width),
                // Only its end is where the raster takes over.
                at: way.to,
                size: (width, width),
                rot_deg: 0.0,
                corner: width / 2.0,
                on: Sheets::one(way.layer),
                kind: Kind::Surface,
                hot: false,
                open: false,
                arm: Some(way.from),
            });
            out.push(Track { net: *net, layer: way.layer, width_mm: width, from: way.from, to: way.to });
        }
        out
    }

    fn taps(&self) -> impl Iterator<Item = &Tap> {
        self.design.taps.iter().filter(|t| self.design.parts[t.pin.part].pins[t.pin.pin].is_some())
    }

    /// Out of one of the pads of a pin, towards the middle of its part if that can be: there the
    /// current of others has left the pad already.
    fn way(&self, s: &Scene, p: &Placement, at: PinRef) -> Option<Way> {
        let (fp, r) = (self.design.footprint(p.part), &s.board.rules);
        let own = fp.pads.iter().filter(|pad| self.design.pad_pin(p.part, pad) == Some(at) && pad.kind != PadKind::Npth);
        let others: Vec<&Pad> = fp.pads.iter().filter(|pad| self.design.pad_pin(p.part, pad) != Some(at)).collect();
        let count = others.len().max(1) as f64;
        let middle = others.iter().fold((0.0, 0.0), |m, o| (m.0 + o.x / count, m.1 + o.y / count));
        let mut ways: Vec<(f64, Way)> = Vec::new();
        for pad in own {
            let to_middle = (middle.0 - pad.x, middle.1 - pad.y);
            for (ux, uy, deep, broad) in
                [(1.0, 0.0, pad.w, pad.h), (0.0, 1.0, pad.h, pad.w), (-1.0, 0.0, pad.w, pad.h), (0.0, -1.0, pad.h, pad.w)]
            {
                let inwards = (ux * to_middle.0 + uy * to_middle.1) / nihilo_geom::length((to_middle.0, to_middle.1)).max(1e-9);
                // Several of them leave side by side, beginning in the middle.
                let lane = r.track_mm + r.clearance_mm;
                let lanes = ((broad - r.track_mm).max(0.0) / 2.0 / lane) as i32;
                for k in -lanes..=lanes {
                    let along = |by: f64| {
                        let aside = f64::from(k) * lane;
                        p.apply((pad.x + ux * by - uy * aside, pad.y + uy * by + ux * aside))
                    };
                    let from = along((deep / 2.0 - r.track_mm / 2.0 - DEEP_MM).max(0.0));
                    let to = along(deep / 2.0 + r.clearance_mm + r.track_mm / 2.0 + STUB_MM);
                    // It ends on the raster, so that whatever goes on meets it exactly.
                    let node = s.lines.nearest(to);
                    let by = (node.0 - to.0, node.1 - to.1);
                    let (from, to) = ((from.0 + by.0, from.1 + by.1), node);
                    let layer = s.board.copper(p.face);
                    ways.push((-inwards + 1e-3 * f64::from(k.abs()), Way { from, to, layer }));
                }
            }
        }
        ways.sort_by(|a, b| a.0.total_cmp(&b.0));
        ways.into_iter().map(|(_, way)| way).find(|way| self.is_free(s, p, at, way))
    }

    fn is_free(&self, s: &Scene, p: &Placement, at: PinRef, way: &Way) -> bool {
        let r = &s.board.rules;
        let stub = Shape::stroke(way.from, way.to, r.track_mm);
        let own: Vec<Shape> = self.pads(p, at).collect();
        let layer = way.layer.index();
        let is_own = |t: &&Terminal| own.iter().any(|o| o.distance_to(t.at) == 0.0);
        s.inside(way.to, r.track_mm / 2.0)
            && s.pads.iter().filter(|t| t.on.has(layer) && !is_own(t)).all(|t| t.shape.distance(&stub) >= r.clearance_mm)
            && s.holes.iter().all(|h| own.iter().any(|o| o.distance(&h.shape) == 0.0) || h.shape.distance(&stub) >= h.keep.unwrap_or(0.0))
            && s.closed.iter().filter(|k| k.tracks && k.on.has(layer)).all(|k| k.area.distance(&stub) > CLEAR_OF_KEEPOUT)
            && s.gaps.iter().all(|(on, gap)| *on != way.layer || gap.distance(&stub) > 0.0)
    }

    fn pads<'a>(&'a self, p: &'a Placement, pin: PinRef) -> impl Iterator<Item = Shape> + 'a {
        let pads = self.design.footprint(p.part).pads.iter();
        pads.filter(move |pad| self.design.pad_pin(p.part, pad) == Some(pin)).map(|pad| nihilo_geom::place::pad(p, pad))
    }

    /// The net of the device to which one belongs.
    pub fn old(&self, net: NetId) -> NetId {
        self.nets.iter().find(|(new, _)| *new == net).map_or(net, |(_, old)| *old)
    }

    /// The other way round for a finished layout: what leads from the pin of a tap to the pad where it ends gets the net of the tap.
    pub fn part(&self, l: &mut Layout) {
        for (t, (new, old)) in self.taps().zip(&self.nets) {
            let of = |pin: PinRef| -> Vec<Shape> { l.placement(pin.part).map_or(Vec::new(), |p| self.pads(p, pin).collect()) };
            let ends = of(t.at);
            // In which layer the pads are; None for those with a hole.
            let on = |pin: PinRef| {
                let mut pads = self.design.footprint(pin.part).pads.iter().filter(|pad| self.design.pad_pin(pin.part, pad) == Some(pin));
                let flat = pads.all(|p| p.kind == PadKind::Smd);
                l.placement(pin.part).filter(|_| flat).map(|p| self.design.board.copper(p.face))
            };
            let (here, there) = (on(t.pin), on(t.at));
            let mut reached: Vec<(Option<Copper>, Shape)> = of(t.pin).into_iter().map(|s| (here, s)).collect();
            let (mut tracks, mut vias) = (BTreeSet::new(), BTreeSet::new());
            while let Some((layer, from)) = reached.pop() {
                for (i, x) in l.tracks.iter().enumerate().filter(|(_, x)| x.net == *old && layer.is_none_or(|on| on == x.layer)) {
                    let shape = Shape::stroke(x.from, x.to, x.width_mm);
                    if shape.distance(&from) == 0.0 && tracks.insert(i) {
                        // Beyond the pad where it ends the copper is that of the net.
                        let is_last = there.is_none_or(|on| on == x.layer)
                            && ends.iter().any(|e| [x.from, x.to].iter().any(|p| e.distance_to(*p) == 0.0));
                        if !is_last {
                            reached.push((Some(x.layer), shape));
                        }
                    }
                }
                for (i, v) in l.vias.iter().enumerate().filter(|(_, v)| v.net == *old) {
                    let shape = Shape::disc((v.x_mm, v.y_mm), v.diameter_mm);
                    if shape.distance(&from) == 0.0 && vias.insert(i) {
                        reached.push((None, shape));
                    }
                }
            }
            tracks.into_iter().for_each(|i| l.tracks[i].net = *new);
            vias.into_iter().for_each(|i| l.vias[i].net = *new);
        }
    }

    /// Gives the copper back to the nets of the device. A tap without an end is missing.
    pub fn close(&self, s: &Scene, l: &mut Layout) {
        for (t, (new, _)) in self.taps().zip(&self.nets) {
            let ends = s.pads.iter().filter(|p| p.net == Some(*new) && p.part == t.at.part).count();
            let middle = |pin: PinRef| {
                let p = l.placement(pin.part)?;
                let pad = self.design.footprint(pin.part).pads.iter().find(|pad| self.design.pad_pin(pin.part, pad) == Some(pin))?;
                Some(p.apply((pad.x, pad.y)))
            };
            if let (0, Some(from), Some(to)) = (ends, middle(t.pin), middle(t.at)) {
                l.unrouted.push(Unrouted::new(*new, from, to));
            }
        }
        let old = |net: &mut NetId| *net = self.old(*net);
        l.tracks.iter_mut().for_each(|t| old(&mut t.net));
        l.vias.iter_mut().for_each(|v| old(&mut v.net));
        l.pours.iter_mut().for_each(|p| old(&mut p.net));
        l.filling.under.iter_mut().for_each(|t| old(&mut t.net));
        for u in &mut l.unrouted {
            old(&mut u.net);
            u.obstacle.iter_mut().flat_map(|o| &mut o.nets).for_each(old);
        }
    }
}
