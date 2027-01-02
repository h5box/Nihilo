//! The elaborated device: a flat list of parts and nets plus every constraint
//! the source put on it. This is what all back ends compile from.

use crate::math::Exact as _;
use crate::{
    Body, Diag, Face, Handling, Interface, LooseBody, Opening, OpeningKind, PartClass, PartDef, PinDef, PinKind, Quantity, Range, RectMm,
    Scenario, Side, Sourcing, Span,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type PartId = usize;
pub type NetId = usize;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Design {
    pub name: String,
    pub version: String,
    pub brief: String,
    /// What whoever designed it says to those who order it and put it together, one sentence or more each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub says: Vec<String>,
    /// Packages that the source of the device names with `use`: firmware may include their drivers even if no part of
    /// theirs is on the board.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub used: Vec<String>,
    /// Part types in use, each once.
    pub defs: Vec<PartDef>,
    /// Ordered by path, so output is stable under unrelated edits.
    pub parts: Vec<Part>,
    pub nets: Vec<Net>,
    /// Pins of the harness that the source connects with a pin on the board by name, that one
    /// second: where a cable is plugged in. The nets only say what it is joined with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plugs: Vec<(PinRef, PinRef)>,
    /// The same of real parts beside the board, such as a cell or a sensor on its leads: where they are soldered or plugged in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leads: Vec<(PinRef, PinRef)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pairs: Vec<NetPair>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub taps: Vec<Tap>,
    /// Index of the ground net.
    pub ground: NetId,
    pub functions: Vec<PinFunction>,
    pub buses: Vec<Bus>,
    pub board: BoardSpec,
    /// Where the source says what holds for the whole device: the statements of `board` and
    /// `rules` by their words, `hole 3` for [`BoardSpec::holes`], and `cost` of `limits`.
    pub stated: BTreeMap<String, Span>,
    pub enclosure: Option<EnclosureSpec>,
    pub limits: Limits,
    /// One for every controller that has any, in the order of the parts.
    pub firmware: Vec<FirmwareSpec>,
    /// Of the packages in use, in the order of their names.
    pub libraries: Vec<Library>,
    pub scenarios: Vec<Scenario>,
    /// Those in which a pin comes off. Only `sim` and `fab` play them, on [a device of their own](Design::torn_apart).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub torn: Vec<Scenario>,
    pub search: SearchSpace,
    /// What holds even when a part is broken, if the source says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety: Option<crate::Safety>,
    /// What inference added or decided, with reasons (`I` codes).
    pub notes: Vec<Diag>,
}

impl Design {
    /// Where the first of these words stands that the source has.
    pub fn said(&self, words: &[&str]) -> Option<&Span> {
        words.iter().find_map(|w| self.stated.get(*w))
    }
    pub fn def(&self, part: PartId) -> &PartDef {
        &self.defs[self.parts[part].def]
    }
    pub fn part_by_path(&self, path: &str) -> Option<PartId> {
        self.parts.iter().position(|p| p.path == path)
    }
    pub fn net_by_name(&self, name: &str) -> Option<NetId> {
        self.nets.iter().position(|n| n.name == name)
    }
    pub fn net_of(&self, part: PartId, pin: &str) -> Option<NetId> {
        self.parts[part].pins[self.def(part).pin(pin)?]
    }
    /// The net that a person means: by its name (`V3V3`), by the label of a function
    /// (`led`, `bus.sda`, of several controllers `radio.led`) or by a pin (`mcu.VDD`). A label
    /// that two controllers use for different nets means none of them.
    pub fn net_called(&self, name: &str) -> Option<NetId> {
        let wire = |f: &PinFunction, role: Option<&str>| {
            let (_, pin) = match role {
                Some(r) => f.pins.iter().find(|(x, _)| x == r)?,
                None if f.pins.len() == 1 => &f.pins[0],
                None => return None,
            };
            self.parts[f.part].pins[*pin]
        };
        let by_label = || {
            let (label, role) = name.split_once('.').map_or((name, None), |(l, r)| (l, Some(r)));
            let found: BTreeSet<Option<NetId>> = self.functions.iter().filter(|f| f.label == label).map(|f| wire(f, role)).collect();
            if found.len() == 1 { found.into_iter().next()? } else { None }
        };
        let by_chip = || {
            self.functions.iter().find_map(|f| {
                let rest = name.strip_prefix(&self.parts[f.part].path)?.strip_prefix('.')?;
                match rest.strip_prefix(f.label.as_str())? {
                    "" => wire(f, None),
                    role => wire(f, Some(role.strip_prefix('.')?)),
                }
            })
        };
        let by_pin = || {
            let (part, pin) = name.rsplit_once('.')?;
            self.net_of(self.part_by_path(part)?, pin)
        };
        self.net_by_name(name).or_else(by_label).or_else(by_pin).or_else(by_chip)
    }
    /// Land pattern of a real part; parts of the harness have none.
    pub fn footprint(&self, part: PartId) -> &crate::Footprint {
        &self.def(part).footprints[self.parts[part].footprint]
    }
    pub fn body(&self, part: PartId) -> &Body {
        self.footprint(part).body.as_ref().unwrap_or(&self.def(part).body)
    }
    /// The source puts this part on the solder side.
    pub fn is_below(&self, part: PartId) -> bool {
        self.parts[part].hints.contains(&PlacementHint::Bottom)
    }
    /// How far parts and leads stand off the two faces of the board. Parts that
    /// reach through the lid do not count, nor does the room that a plug needs around its
    /// socket: M001 says what `above` has to be for it.
    pub fn stack(&self) -> Stack {
        let mut s = Stack::default();
        for (id, _) in self.real_parts() {
            let body = self.body(id);
            let (own, other) = if self.is_below(id) { (&mut s.below_mm, &mut s.above_mm) } else { (&mut s.above_mm, &mut s.below_mm) };
            if self.is_below(id) || !body.reaches_through_lid() {
                *own = own.max(body.top_mm());
            }
            *other = other.max(body.leads_mm - self.board.thickness_mm);
        }
        for body in &self.board.bodies {
            let own = if body.side == Face::Bottom { &mut s.below_mm } else { &mut s.above_mm };
            *own = own.max(body.top_mm());
        }
        s
    }
    /// The name of what it is, without which the enclosure could be lower, a part or not.
    pub fn highest(&self) -> Option<&str> {
        let own = self.tallest().map(|id| (self.parts[id].path.as_str(), self.body(id).top_mm()));
        let above = self.board.bodies.iter().filter(|b| b.side == Face::Top && self.enclosure.is_some());
        let all = own.into_iter().chain(above.map(|b| (b.name.as_str(), b.top_mm())));
        all.reduce(|a, b| if b.1 > a.1 { b } else { a }).map(|x| x.0)
    }
    /// The part above all other parts in an enclosure.
    pub fn tallest(&self) -> Option<PartId> {
        let counts = |id: &PartId| !self.is_below(*id) && !self.body(*id).reaches_through_lid();
        let parts = self.real_parts().map(|(id, _)| id).filter(counts);
        parts.max_by(|a, b| self.body(*a).top_mm().total_cmp(&self.body(*b).top_mm())).filter(|_| self.enclosure.is_some())
    }
    /// How far behind the outside of the lid lies what each window shows.
    pub fn windows_mm(&self) -> Vec<(PartId, f64)> {
        self.behind_the_lid(OpeningKind::Window).map(|(id, deep, _)| (id, deep)).collect()
    }
    /// How deep in its hole each light lies, and how wide the hole is.
    pub fn lights_mm(&self) -> Vec<(PartId, f64, f64)> {
        self.behind_the_lid(OpeningKind::Light).map(|(id, deep, (w, h))| (id, deep, w.min(h))).collect()
    }
    fn behind_the_lid(&self, kind: OpeningKind) -> impl Iterator<Item = (PartId, f64, (f64, f64))> {
        let outside = self.enclosure.as_ref().map(|e| self.stack().above_mm + e.above_mm + e.wall_mm);
        let above = self.real_parts().map(|(id, _)| id).filter(|id| !self.is_below(*id));
        above.filter_map(move |id| {
            let o = self.body(id).openings.iter().find(|o| o.kind == kind)?;
            Some((id, outside? - o.at_mm.2, o.size_mm))
        })
    }
    /// Outside of the enclosure (x, y, z), without ears.
    pub fn outer_mm(&self) -> Option<(f64, f64, f64)> {
        let (b, e) = (&self.board, self.enclosure.as_ref()?);
        let around = 2.0 * (e.gap_mm + e.wall_mm);
        let inside = e.below_mm + b.thickness_mm + self.stack().above_mm + e.above_mm;
        Some((b.width_mm + around, b.height_mm + around, inside + 2.0 * e.wall_mm))
    }
    /// The foot of an enclosure that stands on one of its sides.
    pub fn stand(&self) -> Option<StandSize> {
        const PLATE_MM: f64 = 3.0;
        // So much of the plate shows at least in front of the slot.
        const TOE_MM: f64 = 2.0;
        let side = self.enclosure.as_ref()?.stands_on?;
        let (w, h, deep) = self.outer_mm()?;
        let high = PLATE_MM + if matches!(side, Side::Left | Side::Right) { w } else { h } / 2.0;
        let slot = deep / 2.0 + StandSize::AIR_MM + StandSize::LIP_MM + TOE_MM;
        Some(StandSize { plate_mm: PLATE_MM, half_mm: slot.max(high * StandSize::TILT_DEG.to_radians().tan_()) })
    }
    /// How far the highest of shafts, buttons, lamps and displays stands out of the lid.
    pub fn stands_out_mm(&self) -> f64 {
        let plunger = |deep: f64| if deep > REACHABLE_MM { PLUNGER_OUT_MM } else { -deep };
        let buttons = self.behind_the_lid(OpeningKind::Button).map(|(_, deep, _)| plunger(deep));
        let own = [OpeningKind::Shaft, OpeningKind::Light, OpeningKind::Window]
            .into_iter()
            .flat_map(|kind| self.behind_the_lid(kind))
            .map(|(_, deep, _)| -deep);
        buttons.chain(own).fold(0.0, f64::max)
    }
    /// How far the longest shaft of a part on the solder side comes out of the floor.
    pub fn shaft_below_mm(&self) -> f64 {
        let outside = self.enclosure.as_ref().map_or(0.0, |e| e.below_mm + e.wall_mm);
        let below = self.real_parts().map(|(id, _)| id).filter(|id| self.is_below(*id));
        below.map(|id| self.body(id).tip_mm() - outside).fold(0.0, f64::max)
    }
    /// The part whose shaft is what makes the device as high as it is, and how far that ends outside of lid or floor, or above a bare board.
    pub fn highest_shaft_mm(&self) -> Option<(PartId, f64)> {
        let e = self.enclosure.as_ref();
        let lid = e.map_or(0.0, |e| self.stack().above_mm + e.above_mm + e.wall_mm);
        let floor = e.map_or(0.0, |e| e.below_mm + e.wall_mm);
        let out = |id: PartId| {
            let outside = if self.is_below(id) { floor } else { lid };
            let others = if e.is_none() { self.body(id).top_mm() } else { outside };
            (self.body(id).tip_mm() > others).then(|| (id, self.body(id).tip_mm() - outside))
        };
        let least = |id: PartId| if self.is_below(id) || e.is_none() { 0.0 } else { self.stands_out_mm() };
        let shafts = self.real_parts().filter_map(|(id, _)| out(id)).filter(|(id, mm)| *mm >= least(*id));
        shafts.max_by(|a, b| a.1.total_cmp(&b.1))
    }
    /// Which parts reach over the edges of the board, and how far, as the source places them.
    pub fn over_edges_mm(&self) -> Vec<(PartId, Side, f64)> {
        let mut out = Vec::new();
        for (part, p) in self.real_parts() {
            let ((w, h, _), (x, y, _)) = (self.body(part).size_mm, self.body(part).offset_mm);
            for hint in &p.hints {
                match *hint {
                    PlacementHint::Edge { side, .. } => {
                        let Some(e) = self.footprint(part).edge else { continue };
                        let (middle, size) = match e.faces {
                            Side::Left => (-x, w),
                            Side::Right => (x, w),
                            Side::Top => (y, h),
                            Side::Bottom => (-y, h),
                        };
                        out.push((part, side, middle + size / 2.0 - e.offset_mm));
                    }
                    PlacementHint::At { x_mm, y_mm, rot_deg } => {
                        let face = if self.is_below(part) { Face::Bottom } else { Face::Top };
                        let at = crate::Placement { part, x_mm, y_mm, rot_deg, face };
                        let corners = [(-w, -h), (w, -h), (w, h), (-w, h)].map(|c| at.apply((x + c.0 / 2.0, y + c.1 / 2.0)));
                        let most = |f: &dyn Fn((f64, f64)) -> f64| corners.iter().map(|c| f(*c)).fold(f64::NEG_INFINITY, f64::max);
                        out.push((part, Side::Left, most(&|c| -c.0)));
                        out.push((part, Side::Right, most(&|c| c.0) - self.board.width_mm));
                        out.push((part, Side::Bottom, most(&|c| -c.1)));
                        out.push((part, Side::Top, most(&|c| c.1) - self.board.height_mm));
                    }
                    _ => {}
                }
            }
        }
        out.retain(|o| o.2 > 1e-6);
        out
    }
    /// The same beyond the walls of the enclosure.
    pub fn out_of_walls_mm(&self) -> Vec<(PartId, Side, f64)> {
        let Some(e) = &self.enclosure else { return Vec::new() };
        let mut out = self.over_edges_mm();
        out.iter_mut().for_each(|o| o.2 -= e.gap_mm + e.wall_mm);
        out.retain(|o| o.2 > 1e-6);
        out
    }
    /// Whether something of the part is meant to be reached through a wall: a socket or a button.
    pub fn looks_out(&self, part: PartId) -> bool {
        let opened = |o: &Opening| matches!(o.kind, OpeningKind::Plug | OpeningKind::Button | OpeningKind::Shaft);
        self.def(part).class == PartClass::Connector || self.body(part).openings.iter().any(opened)
    }
    /// Outside of what is delivered (x, y, z): the enclosure with its ears, its feet and what stands out of its
    /// lid and walls, or the bare board with everything that stands on it and reaches over its edges.
    pub fn size_mm(&self) -> (f64, f64, f64) {
        let (e, stand) = (self.enclosure.as_ref(), self.stand());
        let ears = e.and_then(|e| e.ears.as_ref());
        let out = if self.enclosure.is_some() { self.out_of_walls_mm() } else { self.over_edges_mm() };
        let on = |side: Side| {
            let ear = ears.filter(|e| e.sides.contains(&side)).map_or(0.0, Ears::reach_mm);
            let own = out.iter().filter(|o| o.1 == side).map(|o| o.2).fold(ear, f64::max);
            // In an enclosure they lie within the walls, which `check` sees to.
            let loose = self.board.bodies.iter().filter(|_| self.enclosure.is_none());
            let foot = stand.filter(|_| e.is_some_and(|e| e.stands_on == Some(side))).map_or(0.0, |s| s.plate_mm);
            loose.map(|b| b.over_edge_mm(&self.board, side)).fold(own, f64::max).max(foot)
        };
        let (x, y) = (on(Side::Left) + on(Side::Right), on(Side::Top) + on(Side::Bottom));
        let deep = |z: f64| {
            let (out, under) = (self.stands_out_mm(), self.shaft_below_mm());
            // Its foot reaches as far to the front as to the back.
            let feet = e.and_then(|e| e.feet).map_or(0.0, |f| f.out_mm());
            stand.map_or(z + out + feet.max(under), |s| s.half_mm.max(z / 2.0 + under) + s.half_mm.max(z / 2.0 + out))
        };
        self.outer_mm().map(|(w, h, z)| (w + x, h + y, deep(z))).unwrap_or_else(|| {
            let b = &self.board;
            let (mut above, mut below) = (0.0f64, 0.0f64);
            for (id, _) in self.real_parts() {
                let body = self.body(id);
                let (own, other) = if self.is_below(id) { (&mut below, &mut above) } else { (&mut above, &mut below) };
                *own = own.max(body.top_mm()).max(body.tip_mm());
                *other = other.max(body.leads_mm - b.thickness_mm);
            }
            for body in &b.bodies {
                let own = if body.side == Face::Bottom { &mut below } else { &mut above };
                *own = own.max(body.top_mm());
            }
            (b.width_mm + x, b.height_mm + y, b.thickness_mm + above + below)
        })
    }
    /// Whether what is delivered is larger than `limits` allow.
    pub fn is_too_large(&self) -> bool {
        const ROUNDING_MM: f64 = 1e-9;
        let ((x, y, z), limit) = (self.size_mm(), self.limits.size_mm);
        limit.is_some_and(|l| x > l.0 + ROUNDING_MM || y > l.1 + ROUNDING_MM || z > l.2 + ROUNDING_MM)
    }
    /// Whether it matters which way round the part lies on its pads.
    pub fn has_direction(&self, part: PartId) -> bool {
        let same_both_ways = [PartClass::Resistor, PartClass::Capacitor, PartClass::Inductor, PartClass::Fuse];
        !same_both_ways.contains(&self.def(part).class) || self.footprint(part).pin1_mark.is_some()
    }
    /// Whether the part lies as well on its pads when it is turned, by a half or a quarter, and is wired wrongly then.
    pub fn fits_turned(&self, part: PartId) -> bool {
        const SAME_MM: f64 = 0.05;
        // Where the pads lie to each other, not to the frame: that is not always their middle.
        let pads: Vec<&crate::Pad> = self.footprint(part).pads.iter().collect();
        let n = pads.len().max(1) as f64;
        let (cx, cy) = (pads.iter().map(|p| p.x).sum::<f64>() / n, pads.iter().map(|p| p.y).sum::<f64>() / n);
        let near = |a: f64, b: f64| (a - b).abs() < SAME_MM;
        [(-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)].into_iter().any(|(cos, sin): (f64, f64)| {
            let lands = pads.iter().map(|p| {
                let (x, y) = (p.x - cx, p.y - cy);
                let (x, y) = (cx + x * cos - y * sin, cy + x * sin + y * cos);
                let (w, h) = if sin == 0.0 { (p.w, p.h) } else { (p.h, p.w) };
                let on = |q: &&&crate::Pad| {
                    near(q.x, x)
                        && near(q.y, y)
                        && near(q.w, w)
                        && near(q.h, h)
                        && q.kind == p.kind
                        && q.drill.is_some() == p.drill.is_some()
                };
                pads.iter().find(on).map(|q| self.pad_net(part, p) != self.pad_net(part, q))
            });
            lands.collect::<Option<Vec<bool>>>().is_some_and(|wrong| wrong.contains(&true))
        })
    }
    /// Parts that exist on the board: neither the simulated harness nor what is off the board.
    pub fn real_parts(&self) -> impl Iterator<Item = (PartId, &Part)> {
        self.parts.iter().enumerate().filter(|(id, _)| self.def(*id).on_board())
    }
    /// Parts that the device is delivered with, on the board or not.
    pub fn delivered_parts(&self) -> impl Iterator<Item = (PartId, &Part)> {
        self.parts.iter().enumerate().filter(|(id, _)| !self.def(*id).is_virtual())
    }
    /// Where a pin of the harness is plugged in, if the source says so.
    pub fn plugged(&self, harness: PinRef) -> impl Iterator<Item = PinRef> {
        self.plugs.iter().filter(move |(h, _)| *h == harness).map(|(_, real)| *real)
    }
    /// What hangs at a pin of the board by the word of the source: pins of the harness and of real parts beside the board.
    pub fn hanging(&self, real: PinRef) -> impl Iterator<Item = PinRef> {
        self.plugs.iter().chain(&self.leads).filter(move |(_, r)| *r == real).map(|(beside, _)| *beside)
    }
    /// The controllers, in the order of the parts.
    pub fn mcus(&self) -> impl Iterator<Item = PartId> {
        (0..self.parts.len()).filter(|&p| self.is_mcu(p))
    }
    pub fn is_mcu(&self, part: PartId) -> bool {
        self.def(part).class == PartClass::Mcu
    }
    pub fn firmware_of(&self, chip: PartId) -> Option<&FirmwareSpec> {
        self.firmware.iter().find(|f| f.chip == chip)
    }
    pub fn pins_on(&self, net: NetId) -> impl Iterator<Item = (PinRef, &PinDef)> {
        self.nets[net].pins.iter().map(|r| (*r, &self.def(r.part).pins[r.pin]))
    }
    /// Whether parts turn together on this net instead of being wired by it. No current flows in it, so no switch between two nets
    /// carries on what one of them does.
    pub fn is_shaft(&self, net: NetId) -> bool {
        self.pins_on(net).any(|(r, _)| self.def(r.part).turns(r.pin))
    }
    /// The pin that a pad of the part's footprint belongs to.
    pub fn pad_pin(&self, part: PartId, pad: &crate::Pad) -> Option<PinRef> {
        let pin = self.def(part).pins.iter().position(|p| p.pads.contains(&pad.num))?;
        Some(PinRef { part, pin })
    }
    pub fn pad_net(&self, part: PartId, pad: &crate::Pad) -> Option<NetId> {
        self.parts[part].pins[self.pad_pin(part, pad)?.pin]
    }
    /// `mcu.PD4`
    pub fn pin_path(&self, r: PinRef) -> String {
        format!("{}.{}", self.parts[r.part].path, self.def(r.part).pins[r.pin].name)
    }
    /// The net that powers a pin's I/O cell.
    pub fn supply_net(&self, r: PinRef) -> Option<NetId> {
        let def = self.def(r.part);
        let supply = def.pin(def.pins[r.pin].supply.as_deref()?)?;
        self.parts[r.part].pins[supply]
    }

    /// The ground that the voltage of a net counts from; of a ground that itself.
    pub fn ground_of(&self, net: NetId) -> NetId {
        self.nets[net].over.unwrap_or(self.ground)
    }

    /// Grounds beside the first one: of a side that an isolator, a coupler or a converter with two windings keeps apart.
    pub fn further_grounds(&self) -> impl Iterator<Item = NetId> {
        (0..self.nets.len()).filter(|n| self.nets[*n].over == Some(*n))
    }

    /// Whether a simulation lets this net lie at 0 V for good. Beside the first ground those do that nothing holds against it: two
    /// circuits that meet at one point only send no current through it, and each keeps the voltages that it has alone.
    pub fn is_zero(&self, net: NetId) -> bool {
        net == self.ground || self.nets[net].over == Some(net) && !self.nets[net].apart
    }

    /// What a stage says that knows one ground only.
    pub fn one_ground_only(&self, what: &str) -> Option<Diag> {
        let other = &self.nets[self.further_grounds().next()?];
        let text = format!("{what} knows one ground, and the device has {} beside {}", other.name, self.nets[self.ground].name);
        let help = "`check` and `sim` know both; nothing else does yet";
        Some(Diag::error("E085", text).at_opt(other.origin.as_ref()).about(&other.name).help(help))
    }

    /// The ground pin that what is said of a pin counts from: the one that it names, else the first of the part that is wired,
    /// else the first.
    pub fn ground_pin(&self, r: PinRef) -> Option<usize> {
        let (def, nets) = (self.def(r.part), &self.parts[r.part].pins);
        if let Some(own) = def.pins[r.pin].against.as_deref() {
            return def.pin(own);
        }
        let grounds = || (0..def.pins.len()).filter(|p| def.pins[*p].kind == PinKind::Ground);
        grounds().find(|p| nets[*p].is_some()).or_else(|| grounds().next())
    }

    /// The nets that power what drives or hears a net, be it that a resistor stands between.
    pub fn supplies_of(&self, net: NetId) -> BTreeSet<NetId> {
        let resistors = self.pins_on(net).map(|(r, _)| r.part).filter(|p| self.def(*p).class == PartClass::Resistor);
        let behind = resistors.flat_map(|p| self.parts[p].pins.iter().flatten().copied()).filter(|n| self.nets[*n].kind == NetKind::Signal);
        behind.chain([net]).flat_map(|n| self.pins_on(n)).filter_map(|(r, _)| self.supply_net(r)).collect()
    }

    /// Whether nothing stands on the board where this part is. Holes for wires keep room for the solder in their package, and are holes.
    pub fn is_flat(&self, part: PartId) -> bool {
        self.body(part).size_mm.2 <= 0.0 || self.is_bare(part) && self.def(part).takes_wires()
    }

    /// Whether a part is nothing but copper of the board: a place for a needle that nobody has to buy. One with a number or
    /// a price is bought like all others.
    pub fn is_bare(&self, part: PartId) -> bool {
        let s = &self.parts[part].source;
        self.def(part).class == PartClass::TestPoint
            && s.mpn.is_empty()
            && s.lcsc.is_none()
            && s.price_usd.is_empty()
            && self.def(part).accessories.is_empty()
    }

    /// The side of the board that has to go through the oven last if both have parts, for the sake of those that bear it once or
    /// had better be in the last pass. C046 tells where that cannot be had for all of them.
    pub fn soldered_last(&self) -> Option<Face> {
        let wants = |what: Handling| {
            let count = |face| {
                let there = |p: &PartId| self.fitted_by_factory(*p) && self.face_of(*p) == face;
                (0..self.parts.len()).filter(there).filter(|p| self.parts[*p].source.handling.contains(&what)).count()
            };
            let (top, bottom) = (count(Face::Top), count(Face::Bottom));
            (top + bottom > 0).then_some(if bottom > top { Face::Bottom } else { Face::Top })
        };
        wants(Handling::Once).or_else(|| wants(Handling::Last))
    }
    pub fn face_of(&self, part: PartId) -> Face {
        if self.is_below(part) { Face::Bottom } else { Face::Top }
    }

    /// Whether the factory can solder a part: it knows it by its number, somebody told how
    /// it lies in its frame, and it is not meant for a pair of hands.
    pub fn fitted_by_factory(&self, part: PartId) -> bool {
        let s = &self.parts[part].source;
        self.def(part).on_board() && !self.is_bare(part) && !s.by_hand && s.lcsc.is_some() && s.cpl.is_some()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stack {
    pub above_mm: f64,
    pub below_mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PinRef {
    pub part: PartId,
    pub pin: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    /// Unique, stable name: `usb.rcc1`.
    pub path: String,
    pub refdes: String,
    pub def: usize,
    /// Principal value of a passive (`1k`), for BOM, silkscreen and search.
    pub value: Option<Quantity>,
    /// Net per pin, parallel to `PartDef::pins`.
    pub pins: Vec<Option<NetId>>,
    pub source: Sourcing,
    /// Index into `PartDef::footprints`.
    pub footprint: usize,
    /// Electrical model with every parameter resolved to a number.
    pub elements: Vec<Element>,
    /// Instance parameters by name, in SI units.
    pub params: BTreeMap<String, Quantity>,
    /// Text parameters, e.g. `color`.
    pub options: BTreeMap<String, String>,
    pub hints: Vec<PlacementHint>,
    pub origin: Option<Span>,
    /// Inference rule that created this part (`I001`), if none did it is from
    /// source.
    pub inferred: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetKind {
    Ground,
    Power,
    #[default]
    Signal,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Net {
    pub name: String,
    pub kind: NetKind,
    /// Declared nominal voltage of a supply net; the end nearer to ground of one that varies.
    pub volts: Option<f64>,
    /// What the source says about it for the copper.
    #[serde(default, skip_serializing_if = "NetClass::is_plain")]
    pub class: NetClass,
    /// The ground that its voltage counts from, where that is not [`Design::ground`]. A further ground counts from itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over: Option<NetId>,
    /// Of a further ground: more than a resistor or a capacitor leads from it to another one, so that it has a voltage against that.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub apart: bool,
    pub pins: Vec<PinRef>,
    pub origin: Option<Span>,
}

/// What a net asks of its copper. The numbers that follow are in `nihilo_geom::classes`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NetClass {
    /// Current that it carries for good.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amps: Option<f64>,
    /// The highest voltage against ground that it reaches, where that is not its nominal one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peak_volts: Option<f64>,
    /// The other end of a supply that is not one voltage: a battery, a socket for several adapters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub varies_to_volts: Option<f64>,
}

impl NetClass {
    pub fn is_plain(&self) -> bool {
        *self == NetClass::default()
    }
}

/// Two nets that swing against each other and are laid side by side.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NetPair {
    pub nets: [NetId; 2],
    /// Impedance between the two.
    pub ohms: f64,
    /// By how much one may be longer than the other.
    #[serde(default = "NetPair::usual_skew")]
    pub skew_mm: f64,
    pub origin: Option<Span>,
}

impl NetPair {
    /// 50 mil, what USB 2 allows: Texas Instruments, SPRAAR7J, appendix A. USB 3 and PCI
    /// Express ask for a tenth of it.
    pub const SKEW_MM: f64 = 1.27;

    fn usual_skew() -> f64 {
        Self::SKEW_MM
    }
}

/// A pin that takes the voltage of its net at one other pin, such as the end of a shunt: its
/// copper goes there alone and meets the rest of the net nowhere else.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tap {
    pub pin: PinRef,
    /// On the same net, of another part.
    pub at: PinRef,
    pub origin: Option<Span>,
}

// ---------------------------------------------------------------------------
// Electrical model

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Node {
    /// Pin index of the owning part.
    Pin(usize),
    /// Node inside the part.
    Internal(String),
}

/// One circuit primitive. A part is modelled as a few of these between its
/// pins. Parameters are addressable from outside as `part.element.param`, e.g.
/// `rled.r.ohms`, which is how search, tolerance analysis and attacks change a
/// circuit without recompiling it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub name: String,
    pub kind: ElementKind,
    pub nodes: Vec<Node>,
    /// Every parameter listed by [`ElementKind::params`] is present.
    pub params: BTreeMap<String, f64>,
    /// Parameters that follow a stimulus of the same part: param -> stimulus.
    pub bind: BTreeMap<String, String>,
}

impl Element {
    /// Takes it out of the circuit. It stays in the list, for the model of the part counts its elements.
    pub fn leave_out(&mut self) {
        let open = Node::Internal(format!("{}.open", self.name));
        self.nodes.fill(open);
    }

    /// Whether [`Element::leave_out`] did.
    pub fn is_left_out(&self) -> bool {
        self.nodes.iter().all(|n| matches!(n, Node::Internal(x) if x.strip_suffix(".open") == Some(&self.name)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElementKind {
    /// `a b`
    Resistor,
    /// `a b`
    Capacitor,
    /// `a b`
    Inductor,
    /// `anode cathode`
    Diode,
    /// `drain gate source`
    Nmos,
    /// `drain gate source`
    Pmos,
    /// `in out gnd enable`
    Ldo,
    /// `a b`: `ron` when `closed` is 1, `roff` when 0.
    Switch,
    /// `plus minus`: a voltage source behind a resistance.
    Supply,
    /// `plus minus`: draws `amps`, fading out linearly below `volts_min`, to nothing at
    /// half of it.
    Load,
    /// `collector base emitter`
    Npn,
    /// `collector base emitter`
    Pnp,
    /// `plus minus out vcc vee`
    Opamp,
    /// `plus minus out ref vcc vee`: `out` is `gain` times plus - minus above `ref`.
    Sense,
    /// `high mid low`: two switches in series with their body diodes. `mid` is at `high` for
    /// `duty` of each period and at `low` for the rest.
    Bridge,
    /// `plus minus`
    Battery,
    /// `u v w`: three phases joined in a star that nobody sees.
    Pmsm,
    /// `a b`: positive current from a to b turns it forwards.
    Dcmotor,
}

impl ElementKind {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "resistor" => Self::Resistor,
            "capacitor" => Self::Capacitor,
            "inductor" => Self::Inductor,
            "diode" => Self::Diode,
            "nmos" => Self::Nmos,
            "pmos" => Self::Pmos,
            "ldo" => Self::Ldo,
            "switch" => Self::Switch,
            "supply" => Self::Supply,
            "load" => Self::Load,
            "npn" => Self::Npn,
            "pnp" => Self::Pnp,
            "opamp" => Self::Opamp,
            "sense" => Self::Sense,
            "bridge" => Self::Bridge,
            "battery" => Self::Battery,
            "pmsm" => Self::Pmsm,
            "dcmotor" => Self::Dcmotor,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Resistor => "resistor",
            Self::Capacitor => "capacitor",
            Self::Inductor => "inductor",
            Self::Diode => "diode",
            Self::Nmos => "nmos",
            Self::Pmos => "pmos",
            Self::Ldo => "ldo",
            Self::Switch => "switch",
            Self::Supply => "supply",
            Self::Load => "load",
            Self::Npn => "npn",
            Self::Pnp => "pnp",
            Self::Opamp => "opamp",
            Self::Sense => "sense",
            Self::Bridge => "bridge",
            Self::Battery => "battery",
            Self::Pmsm => "pmsm",
            Self::Dcmotor => "dcmotor",
        }
    }
    pub fn terminals(self) -> usize {
        match self {
            Self::Nmos | Self::Pmos | Self::Npn | Self::Pnp | Self::Bridge | Self::Pmsm => 3,
            Self::Ldo => 4,
            Self::Opamp => 5,
            Self::Sense => 6,
            Self::Resistor
            | Self::Capacitor
            | Self::Inductor
            | Self::Diode
            | Self::Switch
            | Self::Supply
            | Self::Load
            | Self::Battery
            | Self::Dcmotor => 2,
        }
    }
    /// Pairs of terminals between which what it is there for can flow for long.
    pub fn ways(self) -> &'static [(usize, usize)] {
        match self {
            Self::Capacitor | Self::Opamp | Self::Sense => &[],
            Self::Nmos | Self::Pmos | Self::Npn | Self::Pnp => &[(0, 2)],
            Self::Bridge => &[(0, 1), (1, 2)],
            Self::Pmsm => &[(0, 1), (1, 2), (2, 0)],
            Self::Resistor
            | Self::Inductor
            | Self::Diode
            | Self::Ldo
            | Self::Switch
            | Self::Supply
            | Self::Load
            | Self::Battery
            | Self::Dcmotor => &[(0, 1)],
        }
    }
    /// Parameter names with defaults. `None` means the source must give it.
    pub fn params(self) -> &'static [(&'static str, Option<f64>)] {
        match self {
            // `tc` is the temperature coefficient per °C around 25 °C.
            Self::Resistor => &[("ohms", None), ("tc", Some(0.0))],
            // Ceramics lose capacitance under voltage: at `v_half` volts, half of
            // what can go has gone. 0 means constant. The share `floor` stays at any voltage.
            Self::Capacitor => &[("farads", None), ("esr", Some(0.0)), ("v_half", Some(0.0)), ("floor", Some(0.0))],
            Self::Inductor => &[("henries", None), ("dcr", Some(0.0))],
            // Shockley diode with series resistance and constant junction
            // capacitance; `bv` 0 means no breakdown. `tc_v` shifts the forward
            // voltage in V/°C.
            Self::Diode => &[
                ("is", None),
                ("n", Some(1.0)),
                ("rs", Some(0.0)),
                ("cj", Some(0.0)),
                ("bv", Some(0.0)),
                ("rbv", Some(1.0)),
                ("tc_v", Some(-0.002)),
            ],
            // Level-1 square law; `kp` already includes W/L. The body diode
            // runs source->drain (NMOS) or drain->source (PMOS). `vto` of a
            // PMOS is given as a positive number.
            Self::Nmos | Self::Pmos => &[
                ("vto", None),
                ("kp", None),
                ("lambda", Some(0.0)),
                ("rds", Some(0.0)),
                ("cgs", Some(0.0)),
                ("cgd", Some(0.0)),
                ("cds", Some(0.0)),
                ("body_is", Some(1e-12)),
                ("body_n", Some(1.0)),
                ("body_rs", Some(0.01)),
            ],
            // Regulates `out` to `volts` while in-out exceeds
            // `dropout_ohms * I + dropout_volts`, draws `iq` from `in`. Off below
            // `en_volts` on enable or, if that is 0, below 1 V on `in`, and with `iq` up to 0.5 V on `in` whatever enable says.
            // The current limit falls from `limit` at full
            // output to `short` at 0 V; `short` 0 means no foldback. `line` is
            // the share of input ripple that gets through.
            Self::Ldo => &[
                ("volts", None),
                ("dropout_ohms", None),
                ("dropout_volts", Some(0.0)),
                ("limit", None),
                ("short", Some(0.0)),
                ("iq", Some(0.0)),
                ("en_volts", Some(0.0)),
                ("out_ohms", Some(0.02)),
                ("line", Some(0.001)),
                ("soft_start", Some(0.0)),
            ],
            // `limit` is the current that a load switch lets through in either direction at most; 0 means
            // without limit. `arc` is the voltage of the arc between contacts that have opened under current and stand
            // as far apart as they do; 0 means that the current ends at once.
            Self::Switch => &[("ron", Some(0.05)), ("roff", Some(1e9)), ("closed", Some(0.0)), ("limit", Some(0.0)), ("arc", Some(0.0))],
            Self::Supply => &[("volts", None), ("ohms", Some(0.1))],
            Self::Load => &[("amps", None), ("volts_min", Some(1.0))],
            // Ebers and Moll with the Early voltage; `vaf` 0 means none. `tc_v` is that of a diode.
            Self::Npn | Self::Pnp => &[
                ("is", None),
                ("bf", None),
                ("br", Some(1.0)),
                ("vaf", Some(0.0)),
                ("rb", Some(0.0)),
                ("cbe", Some(0.0)),
                ("cbc", Some(0.0)),
                ("tc_v", Some(-0.002)),
            ],
            // `gain` without feedback and `gbw`, the frequency at which it is down to 1. `slew` is
            // in V/s, 0 means without limit. `ohms` is the resistance of the output, which stays
            // `low` above vee and `high` below vcc and gives no more than `amps`, 0 for whatever
            // `ohms` allows.
            Self::Opamp => &[
                ("gain", Some(1e5)),
                ("gbw", None),
                ("slew", Some(0.0)),
                ("vos", Some(0.0)),
                ("ib", Some(0.0)),
                ("ohms", Some(10.0)),
                ("low", Some(0.0)),
                ("high", Some(0.0)),
                ("amps", Some(0.0)),
                ("iq", Some(0.0)),
            ],
            // `gbw` is its bandwidth times `gain`.
            Self::Sense => &[
                ("gain", None),
                ("gbw", None),
                ("slew", Some(0.0)),
                ("vos", Some(0.0)),
                ("ib", Some(0.0)),
                ("ohms", Some(10.0)),
                ("low", Some(0.0)),
                ("high", Some(0.0)),
                ("amps", Some(0.0)),
                ("iq", Some(0.0)),
            ],
            // `vf` is what a body diode drops at 1 A. For `dead` seconds after one switch opens
            // the other one does not close yet. With `on` 0 both are open.
            Self::Bridge => &[
                ("duty", Some(0.0)),
                ("hertz", None),
                ("ron_high", None),
                ("ron_low", None),
                ("vf", Some(0.8)),
                ("dead", Some(0.0)),
                ("on", Some(1.0)),
            ],
            // Without load it has `v0` when it is empty, `v100` when it is full, and straight
            // lines between. `coulombs` is what it holds then, `charge` the share it starts with.
            // `r1` and `c1` in parallel lie in series with `ohms`. With `charging` 0 it takes
            // no current.
            Self::Battery => &[
                ("v0", None),
                ("v20", None),
                ("v40", None),
                ("v60", None),
                ("v80", None),
                ("v100", None),
                ("ohms", None),
                ("r1", Some(0.0)),
                ("c1", Some(0.0)),
                ("coulombs", None),
                ("charge", Some(1.0)),
                ("charging", Some(1.0)),
            ],
            // `ohms` and `henries` from a terminal to the star point, `kt` in N m for each
            // ampere of amplitude in the phases, `poles` counts north and south.
            Self::Pmsm => &[("ohms", None), ("henries", None), ("kt", None), ("poles", None)],
            // `kt` in N m/A, which is also V s/rad.
            Self::Dcmotor => &[("ohms", None), ("henries", None), ("kt", None)],
        }
    }
    /// What a parameter has to be where `value` describes nothing that exists.
    pub fn impossible(self, param: &str, value: f64) -> Option<&'static str> {
        match param {
            // Which way a voltage or a drift goes is up to the source.
            "tc" | "tc_v" | "volts" | "volts_min" | "vos" | "ib" => (!value.is_finite()).then_some("a number"),
            // Some N-channel transistors conduct until their gate is negative.
            "vto" if self == Self::Nmos => (!value.is_finite()).then_some("a number"),
            // 0 is no limit.
            "limit" if self == Self::Switch => (!(value >= 0.0 && value.is_finite())).then_some("zero or more"),
            "duty" | "charge" | "floor" => (!(0.0..=1.0).contains(&value)).then_some("between 0 and 1"),
            "poles" => (!(value >= 2.0 && value % 2.0 == 0.0 && value.is_finite())).then_some("an even number: twice the pairs of poles"),
            "ohms" | "farads" | "henries" | "is" | "kp" | "limit" | "roff" | "bf" | "br" | "gain" | "gbw" | "hertz" | "kt" | "coulombs" => {
                (!(value > 0.0 && value.is_finite())).then_some("greater than zero")
            }
            _ => (!(value >= 0.0 && value.is_finite())).then_some("zero or more"),
        }
    }
    /// SI unit of a parameter, for display and type checking.
    pub fn param_unit(self, param: &str) -> crate::Unit {
        use crate::Unit::*;
        match param {
            "ohms" | "esr" | "dcr" | "rs" | "rds" | "rbv" | "body_rs" | "dropout_ohms" | "out_ohms" | "ron" | "roff" | "rb" | "r1"
            | "ron_high" | "ron_low" => Ohm,
            "farads" | "cj" | "cgs" | "cgd" | "cds" | "cbe" | "cbc" | "c1" => Farad,
            "henries" => Henry,
            "volts" | "bv" | "vto" | "dropout_volts" | "en_volts" | "volts_min" | "v_half" | "tc_v" | "vaf" | "vos" | "low" | "high"
            | "vf" | "arc" | "v0" | "v20" | "v40" | "v60" | "v80" | "v100" => Volt,
            "amps" | "is" | "limit" | "short" | "iq" | "body_is" | "ib" => Ampere,
            "gbw" | "hertz" => Hertz,
            "soft_start" | "dead" => Second,
            _ => One,
        }
    }
}

// ---------------------------------------------------------------------------
// Firmware binding

/// A resolved `mcu.pwm(buzz)`: which pins and which peripheral the compiler
/// picked. Exported to firmware through the generated `board.h`, so hardware
/// and firmware cannot disagree about it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PinFunction {
    pub part: PartId,
    /// The name given in source, e.g. `buzz`.
    pub label: String,
    pub interface: Interface,
    /// Role and pin index.
    pub pins: Vec<(String, usize)>,
    pub peripheral: String,
    pub channel: Option<u32>,
    pub remap: BTreeMap<String, u32>,
    pub attrs: BTreeMap<String, i64>,
    /// Where the source first asks for it.
    pub origin: Option<Span>,
}

/// Parts talking over a shared interface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bus {
    pub interface: Interface,
    /// The controller whose function owns the bus.
    pub chip: PartId,
    /// Label of that function.
    pub name: String,
    pub nets: Vec<(String, NetId)>,
    /// `(part, port index)` of every member other than this controller.
    pub members: Vec<(PartId, usize)>,
    /// Clock of an I2C bus: what its slowest member and its pull-ups allow.
    pub hertz: Option<f64>,
}

/// What one controller of a device is flashed with.
fn is_false(b: &bool) -> bool {
    !b
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FirmwareSpec {
    pub chip: PartId,
    /// C sources relative to the project root, or a finished image. Never empty.
    pub sources: Vec<String>,
    pub defines: BTreeMap<String, String>,
    /// It is loaded into the RAM and not flashed.
    #[serde(default, skip_serializing_if = "is_false")]
    pub ram: bool,
}

/// Sources of a package that belong to no part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub package: String,
    /// Paths inside the package, or of another one that it uses.
    pub drivers: Vec<String>,
}

impl FirmwareSpec {
    /// The file with the bytes to be flashed that stands there in place of sources.
    pub fn image(&self) -> Option<&str> {
        match &self.sources[..] {
            [only] if only.ends_with(".bin") => Some(only),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Mechanics

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardSpec {
    /// Outline is a rounded rectangle with its lower-left corner at (0, 0).
    pub width_mm: f64,
    pub height_mm: f64,
    pub corner_mm: f64,
    /// Another outline within that rectangle, whose sides it touches and which has no round
    /// corners then: a polygon, counter-clockwise. Empty for a rectangle.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<Corner>,
    pub thickness_mm: f64,
    pub layers: u8,
    /// Name of a [`Stackup`](crate::Stackup). None: the usual one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stackup: Option<String>,
    /// Copper of the two layers outside, micrometres (35 = 1 oz). Those inside have what the
    /// build has, see [`BoardSpec::copper_um_of`].
    pub copper_um: f64,
    pub holes: Vec<BoardHole>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cutouts: Vec<Cutout>,
    pub texts: Vec<BoardText>,
    /// Solder mask, one of [`MASK_COLORS`].
    pub color: String,
    pub finish: Finish,
    pub rules: DesignRules,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heatsinks: Vec<HeatSink>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shaft_magnets: Vec<crate::ShaftMagnet>,
    /// What lies over it and is no part of it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<LooseBody>,
    /// The side on which a jig touches the board: nets get bare [`Spot`](crate::Spot)s there, where there is room. None for
    /// a board without them.
    #[serde(default = "below", skip_serializing_if = "is_below")]
    pub spots: Option<Face>,
    /// More vias beside some pins than the router would give them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vias: Vec<MoreVias>,
}

fn below() -> Option<Face> {
    Some(Face::Bottom)
}

fn is_below(side: &Option<Face>) -> bool {
    *side == below()
}

/// A finger reaches a button that lies no deeper than this in its hole; for others the
/// enclosure has a plunger, which stands out of the lid so far.
pub const REACHABLE_MM: f64 = 1.0;
pub const PLUNGER_OUT_MM: f64 = 1.0;

pub const MASK_COLORS: &[&str] = &["green", "red", "yellow", "blue", "purple", "black", "white"];
/// What the reference factory sells with two layers, see docs/FAB.md.
pub const BOARD_THICKNESSES_MM: &[f64] = &[0.4, 0.6, 0.8, 1.0, 1.2, 1.6, 2.0];
/// The same for copper, in micrometres, each with the narrowest track and gap that can
/// be etched into it.
pub const COPPERS_UM: [(f64, f64); 5] = [(35.0, 0.1), (70.0, 0.16), (87.5, 0.2), (122.5, 0.25), (157.5, 0.3)];

/// What covers the pads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Finish {
    /// Tin without lead.
    #[default]
    Hasl,
    /// Tin with lead; the board is then soldered with lead, too.
    LeadedHasl,
    /// Gold over nickel: flat.
    Enig,
}

impl Default for BoardSpec {
    fn default() -> Self {
        BoardSpec {
            width_mm: 50.0,
            height_mm: 40.0,
            corner_mm: 2.0,
            thickness_mm: 1.6,
            layers: 2,
            stackup: None,
            copper_um: 35.0,
            holes: Vec::new(),
            cutouts: Vec::new(),
            outline: Vec::new(),
            texts: Vec::new(),
            color: "green".into(),
            finish: Finish::default(),
            rules: DesignRules::default(),
            heatsinks: Vec::new(),
            shaft_magnets: Vec::new(),
            bodies: Vec::new(),
            spots: below(),
            vias: Vec::new(),
        }
    }
}

impl BoardSpec {
    /// The finest that the reference factory makes on this board: the thicker the copper,
    /// the less finely it is etched, and into a hole that is more than ten times deeper
    /// than wide no copper gets.
    pub fn finest(&self) -> DesignRules {
        const LIMIT: DesignRules = DesignRules::LIMIT;
        // The thickness is a number with a unit in the source; so much is rounding.
        const ROUNDING_UM: f64 = 0.01;
        let (thickest, widest) = COPPERS_UM[COPPERS_UM.len() - 1];
        let fits = COPPERS_UM.iter().find(|(um, _)| self.copper_um <= um + ROUNDING_UM);
        // Nobody sells thicker copper. It would need more in proportion.
        let etched = fits.map_or(widest * self.copper_um / thickest, |(_, mm)| *mm);
        let via_drill_mm = LIMIT.via_drill_mm.max(self.thickness_mm / 10.0);
        DesignRules {
            track_mm: etched,
            power_track_mm: etched,
            clearance_mm: etched,
            via_drill_mm,
            via_mm: via_drill_mm + LIMIT.via_mm - LIMIT.via_drill_mm,
            ..LIMIT
        }
    }
    /// Rules that leave more room, for the price of the usual ones: nothing asks for more before
    /// `unlike_quoted` in nihilo-fab does. None if the board has them already.
    pub fn finer(&self) -> Option<DesignRules> {
        const ROOMY: DesignRules = DesignRules { track_mm: 0.15, clearance_mm: 0.15, via_mm: 0.5, via_drill_mm: 0.3, ..DesignRules::LIMIT };
        let (now, least) = (&self.rules, self.finest());
        // Thicker copper is etched less finely.
        let better = |now: f64, roomy: f64, least: f64| now.min(roomy.max(least));
        let (via_mm, via_drill_mm) = if now.via_mm > ROOMY.via_mm {
            (ROOMY.via_mm, ROOMY.via_drill_mm.max(least.via_drill_mm))
        } else {
            (now.via_mm, now.via_drill_mm)
        };
        let finer = DesignRules {
            track_mm: better(now.track_mm, ROOMY.track_mm, least.track_mm),
            clearance_mm: better(now.clearance_mm, ROOMY.clearance_mm, least.clearance_mm),
            via_mm,
            via_drill_mm,
            ..*now
        };
        let gained = now.track_mm - finer.track_mm + now.clearance_mm - finer.clearance_mm + now.via_mm - finer.via_mm;
        (gained > 1e-6).then_some(finer)
    }
    /// Between an unplated hole and the edge: outlines are milled to 0.2 mm, holes drilled to
    /// 0.075 mm, and a wall has to be left.
    pub const HOLE_TO_EDGE_MM: f64 = 0.3;
    /// How far inside the board a point lies, its round corners included.
    pub fn depth_mm(&self, x: f64, y: f64) -> f64 {
        let r = self.corner_mm;
        // From the centre of the nearest corner towards the outside.
        let (dx, dy) = (r - x.min(self.width_mm - x), r - y.min(self.height_mm - y));
        if dx > 0.0 && dy > 0.0 { r - dx.hypot_(dy) } else { r - dx.max(dy) }
    }
}

/// Text on the silkscreen of the component side, `silk_text_mm` high.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardText {
    pub text: String,
    pub place: TextPlace,
}

/// `vias 4 near r1.2`: so many on the net of this pin, beside its pads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoreVias {
    pub pin: PinRef,
    pub count: usize,
    pub span: Option<Span>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TextPlace {
    /// Centre of the text.
    At { x_mm: f64, y_mm: f64, rot_deg: f64 },
    /// As close to the part, or to a pad of it, as the silkscreen leaves room.
    Near { part: PartId, pin: Option<usize> },
}

/// Where two sides of an outline would meet, and the radius of the arc that joins them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Corner {
    pub x_mm: f64,
    pub y_mm: f64,
    pub r_mm: f64,
}

impl Corner {
    pub fn at(&self) -> (f64, f64) {
        (self.x_mm, self.y_mm)
    }
}

/// A piece milled out of the board: a rectangle with round corners, turned about its middle.
/// With corners of half its width it is a slot or a circle.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cutout {
    pub x_mm: f64,
    pub y_mm: f64,
    pub w_mm: f64,
    pub h_mm: f64,
    pub corner_mm: f64,
    pub rot_deg: f64,
}

impl Cutout {
    /// The cutter has a diameter, and so has every inner corner and every slot: the factory
    /// takes slots without copper from this width on, <https://jlcpcb.com/capabilities/pcb-capabilities>.
    pub const CUTTER_MM: f64 = 1.0;

    pub fn is_round(&self) -> bool {
        self.w_mm == self.h_mm && self.corner_mm >= self.w_mm / 2.0
    }
}

/// What takes heat out of one side of the board, through a pad or across a gap: fins, a housing, the structure
/// of a machine. It has one temperature.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeatSink {
    pub side: Face,
    /// Middle and size of the area that touches the board.
    pub x_mm: f64,
    pub y_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    /// From it to the air around the device, °C/W.
    pub to_air: f64,
    /// Of the pad between it and the board, all of its area taken together, °C/W. 0 where it stands off.
    pub through: f64,
    /// Air in the place of the pad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<Gap>,
    /// Heat that others give it, a motor in the same housing for example.
    pub watts: f64,
    /// Joules that warm it by one kelvin; 0 where nobody says what it weighs.
    #[serde(default)]
    pub stores: f64,
}

/// Air between the board and what it is screwed to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gap {
    pub mm: f64,
    /// Around the screws of the board that lie over it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacers: Option<Spacers>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spacers {
    pub across_mm: f64,
    /// W/mK.
    pub conductivity: f64,
}

impl HeatSink {
    /// From the board to it, °C/W, if the whole board were as warm as its warmest place: what lies between is never less.
    pub fn least_through(&self, holes: &[BoardHole]) -> f64 {
        let Some(gap) = self.gap else { return self.through };
        // Air conducts 0.026 to 0.034 W/mK, twice as much where it turns over, and black faces at 150 °C exchange 17 W/m2K.
        let air = self.width_mm * self.height_mm * 1e-6 * (0.068 / (gap.mm * 1e-3) + 17.0);
        let metal = |s: Spacers| {
            let ring = |h: &BoardHole| std::f64::consts::PI / 4.0 * (s.across_mm * s.across_mm - h.drill_mm * h.drill_mm).max(0.0) * 1e-6;
            holes.iter().filter(|h| self.reaches(h)).map(|h| s.conductivity * ring(h) / (gap.mm * 1e-3)).sum::<f64>()
        };
        1.0 / (air + gap.spacers.map_or(0.0, metal))
    }

    /// Whether a screw of the board ends in it.
    pub fn reaches(&self, h: &BoardHole) -> bool {
        let a = self.area();
        (a.x0..=a.x1).contains(&h.x_mm) && (a.y0..=a.y1).contains(&h.y_mm)
    }

    /// The area that it touches.
    pub fn area(&self) -> RectMm {
        let (w, h) = (self.width_mm / 2.0, self.height_mm / 2.0);
        RectMm { x0: self.x_mm - w, y0: self.y_mm - h, x1: self.x_mm + w, y1: self.y_mm + h }
    }
}

/// Unplated mounting hole.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardHole {
    pub x_mm: f64,
    pub y_mm: f64,
    /// Nominal diameter of the screw, 2.5 for M2.5.
    pub thread_mm: f64,
    pub drill_mm: f64,
    /// Diameter kept free of parts and copper on both sides, for the head of the
    /// screw and for what the board rests on.
    pub keepout_mm: f64,
}

/// What the layout must obey. The defaults sit comfortably inside what every
/// prototype factory accepts at its base price; see docs/FAB.md.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesignRules {
    /// Narrowest copper anywhere, pours included.
    pub track_mm: f64,
    /// Width of supply tracks once they are 1 mm away from a pad.
    pub power_track_mm: f64,
    /// Copper to copper of another net.
    pub clearance_mm: f64,
    pub via_drill_mm: f64,
    pub via_mm: f64,
    /// Copper to board edge.
    pub edge_mm: f64,
    pub hole_to_hole_mm: f64,
    /// Copper to unplated hole.
    pub hole_clearance_mm: f64,
    /// Between the pads and bodies of two parts, for the nozzle that sets them and the iron
    /// that repairs them.
    pub part_gap_mm: f64,
    /// How much larger than the pad the opening in the solder mask is.
    pub mask_margin_mm: f64,
    pub silk_width_mm: f64,
    pub silk_text_mm: f64,
}

impl Default for DesignRules {
    fn default() -> Self {
        DesignRules {
            track_mm: 0.2,
            power_track_mm: 0.4,
            clearance_mm: 0.2,
            via_drill_mm: 0.3,
            via_mm: 0.6,
            edge_mm: 0.5,
            hole_to_hole_mm: 0.5,
            // The land patterns of USB sockets leave no more than the factory's limit.
            hole_clearance_mm: 0.2,
            part_gap_mm: Self::PART_GAP_MM,
            mask_margin_mm: 0.0,
            silk_width_mm: 0.15,
            silk_text_mm: 1.0,
        }
    }
}

impl DesignRules {
    /// The finest that the reference factory makes of thin copper; [`BoardSpec::finest`] knows
    /// the others.
    pub const LIMIT: DesignRules = DesignRules {
        track_mm: 0.1,
        power_track_mm: 0.1,
        clearance_mm: 0.1,
        via_drill_mm: 0.15,
        via_mm: 0.25,
        edge_mm: 0.2,
        hole_to_hole_mm: 0.45,
        hole_clearance_mm: 0.2,
        // Between chips up to 0402. Its table asks more beside larger parts, 1 mm beside a QFN.
        part_gap_mm: 0.15,
        mask_margin_mm: 0.0,
        silk_width_mm: 0.15,
        silk_text_mm: 1.0,
    };
    /// Copper inside of a board to the plated hole of a pad: nobody sees how far the drill
    /// went astray there. For the hole of a via it is as outside.
    pub const INNER_TO_PAD_HOLE_MM: f64 = 0.3;
    /// Between surface pads the factory wants more than between tracks.
    pub const PAD_TO_PAD_MM: f64 = 0.15;
    /// Without a word in the source.
    pub const PART_GAP_MM: f64 = 0.5;

    /// How a source asks for tracks, gaps and vias like these.
    pub fn words(&self) -> String {
        let [track, clearance, via, drill] =
            [self.track_mm, self.clearance_mm, self.via_mm, self.via_drill_mm].map(|mm| (mm * 1000.0).round() / 1000.0);
        format!("rules {{ track {track}mm; clearance {clearance}mm; via {via}mm drill {drill}mm }}")
    }
    /// All rules with their words in the source.
    pub fn named(&self) -> [(&'static str, f64); 12] {
        [
            ("track", self.track_mm),
            ("power-track", self.power_track_mm),
            ("clearance", self.clearance_mm),
            ("via", self.via_mm),
            ("drill", self.via_drill_mm),
            ("edge", self.edge_mm),
            ("hole-to-hole", self.hole_to_hole_mm),
            ("hole-clearance", self.hole_clearance_mm),
            ("part-gap", self.part_gap_mm),
            ("mask-margin", self.mask_margin_mm),
            ("silk-width", self.silk_width_mm),
            ("silk-text", self.silk_text_mm),
        ]
    }
}

/// A wish about where a part goes. `nihilo_geom::place::misses` measures by how
/// much a layout fails it; the placer minimises that and `drc` reports it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlacementHint {
    /// Exact position of the origin, board coordinates.
    At { x_mm: f64, y_mm: f64, rot_deg: f64 },
    /// At this edge, optionally with its origin at `at_mm` along it, counted from
    /// the lower left corner. A part with an [`EdgeMount`](crate::EdgeMount)
    /// reaches through. Any other stands inside with its longer side along the
    /// edge, unturned if it can be.
    Edge { side: Side, at_mm: Option<f64> },
    /// With a pin: from the centre of its pad to that of the nearest pad of this
    /// part on the same net. Without: gap between the courtyards.
    Near { part: PartId, pin: Option<usize>, within_mm: f64 },
    /// Gap between the courtyards, e.g. of a thermometer and a regulator.
    Away { part: PartId, at_least_mm: f64 },
    /// No wish: this thermometer is there for the heat of that part, not for the room.
    Feels { part: PartId },
    /// Mount on the solder side.
    Bottom,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EnclosureSpec {
    pub wall_mm: f64,
    /// Air gap between board edge and wall.
    pub gap_mm: f64,
    /// Space under the board, for solder joints and for parts on that side.
    pub below_mm: f64,
    /// Air above the tallest part.
    pub above_mm: f64,
    pub corner_mm: f64,
    /// One of [`PLASTICS`](crate::PLASTICS).
    pub material: String,
    pub color: String,
    /// To screw it onto something.
    #[serde(default)]
    pub ears: Option<Ears>,
    /// Parts that may stand out of a wall though nobody plugs or presses anything there, such as an antenna.
    #[serde(default)]
    pub stands_out: Vec<PartId>,
    #[serde(default)]
    pub texts: Vec<CaseText>,
    #[serde(default)]
    pub magnets: Vec<Magnet>,
    pub doors: Vec<Door>,
    #[serde(default)]
    pub feet: Option<Feet>,
    /// The side that is below while it is used. A printed foot holds it so.
    #[serde(default)]
    pub stands_on: Option<Side>,
}

/// Four round feet of rubber that stick to the floor of an enclosure, each in a seat, so that nobody measures where they go.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feet {
    pub across_mm: f64,
    pub thick_mm: f64,
}

impl Feet {
    /// Two printed layers.
    pub const SEAT_MM: f64 = 0.4;
    /// How far they stand out of the floor.
    pub fn out_mm(&self) -> f64 {
        (self.thick_mm - Feet::SEAT_MM).max(0.0)
    }
}

/// Sizes of the foot of an enclosure that stands on one of its sides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StandSize {
    /// Of the plate below the case.
    pub plate_mm: f64,
    /// From the middle of the case to the front and to the back of the plate.
    pub half_mm: f64,
}

impl StandSize {
    /// Between the case and each wall of the slot.
    pub const AIR_MM: f64 = 0.2;
    /// Thickness of these walls: six passes of the nozzle.
    pub const LIP_MM: f64 = 2.4;
    /// So far it may be tilted before it falls, its weight taken to sit in the middle. IEC 62368-1 asks for 10 degrees of heavier things.
    pub const TILT_DEG: f64 = 15.0;
}

/// Words cut into the outside of an enclosure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaseText {
    pub text: String,
    /// The lid, or for [`Face::Bottom`] the base. It is read from there.
    pub face: Face,
    /// Its middle, in the axes of the board.
    pub x_mm: f64,
    pub y_mm: f64,
    /// Counter-clockwise, seen from the component side, as for a part.
    pub rot_deg: f64,
    /// Height of a capital letter.
    pub size_mm: f64,
    /// The program finds the place, as close to what the part shows as there is room; `x_mm`, `y_mm` and `face` mean nothing then.
    #[serde(default)]
    pub beside: Option<BesidePart>,
}

/// What some words in an enclosure belong to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BesidePart {
    pub part: PartId,
    /// None is the half of the case that the part looks at.
    pub face: Option<Face>,
}

/// A plate that is screwed over a hole in the enclosure, so that what lies behind it can be changed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Door {
    /// Of the hole, between which nothing stands.
    pub wide_mm: f64,
    pub high_mm: f64,
    pub face: Face,
    pub x_mm: f64,
    pub y_mm: f64,
}

/// A round magnet that is glued into an enclosure from inside, behind a skin of plastic.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Magnet {
    pub across_mm: f64,
    pub thick_mm: f64,
    /// The lid, or for [`Face::Bottom`] the base.
    pub face: Face,
    pub x_mm: f64,
    pub y_mm: f64,
}

/// Ears on the floor of an enclosure with a hole each, two on a side that is long enough and else one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ears {
    pub hole_mm: f64,
    pub sides: Vec<Side>,
}

impl Ears {
    /// From the wall to the middle of the hole. The head of a screw is less than twice as wide as its
    /// hole.
    pub fn middle_mm(&self) -> f64 {
        self.hole_mm + 0.5
    }
    /// The end is round.
    pub fn radius_mm(&self) -> f64 {
        self.hole_mm / 2.0 + 3.0
    }
    /// How far they stand out of the wall.
    pub fn reach_mm(&self) -> f64 {
        self.middle_mm() + self.radius_mm()
    }
}

impl Default for EnclosureSpec {
    fn default() -> Self {
        EnclosureSpec {
            wall_mm: 2.0,
            gap_mm: 0.4,
            below_mm: 3.0,
            above_mm: 0.8,
            corner_mm: 3.0,
            material: "PLA".into(),
            color: "#2b2f36".into(),
            ears: None,
            stands_out: Vec::new(),
            texts: Vec::new(),
            magnets: Vec::new(),
            doors: Vec::new(),
            feet: None,
            stands_on: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Intent

/// The business and physical envelope the human sets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    /// Pieces to build; prices are taken at this quantity.
    pub quantity: u32,
    /// Maximum cost of one finished device, USD.
    pub cost_usd: Option<f64>,
    /// The number of pieces at which that has to hold, where it is not `quantity`: a price that is
    /// meant for a series is no reason not to order the first five.
    pub cost_pieces: Option<u32>,
    pub ambient_c: Range,
    /// Maximum average supply current, amperes.
    pub supply_amps: Option<f64>,
    /// Maximum outer size (x, y, z).
    pub size_mm: Option<(f64, f64, f64)>,
    /// Of what is delivered, grams.
    #[serde(default)]
    pub mass_g: Option<f64>,
    /// Maximum junction temperature margin is taken from each part; this caps
    /// the hottest spot on the board surface.
    pub board_c: Option<f64>,
    /// How long a full battery has to last, s, at what this scenario draws on average.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lasts: Vec<(f64, String)>,
}

/// How much warmer than the air of the device it may be around a part, for the choice between two that
/// do the same. Only the map of the heat knows it better, and that comes last.
pub const BOARD_WARMS_K: f64 = 25.0;

impl Default for Limits {
    fn default() -> Self {
        Limits {
            quantity: 5,
            cost_usd: None,
            cost_pieces: None,
            ambient_c: Range::new(0.0, 40.0),
            supply_amps: None,
            size_mm: None,
            mass_g: None,
            board_c: None,
            lasts: Vec::new(),
        }
    }
}

impl Limits {
    /// At how many pieces a device may cost no more than `cost_usd`.
    pub fn judged_pieces(&self) -> u32 {
        self.cost_pieces.unwrap_or(self.quantity)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SearchSpace {
    pub vars: Vec<SearchVar>,
    pub goals: Vec<Goal>,
}

/// A part value `evolve` may change. Every choice exists in the catalog.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SearchVar {
    pub part: PartId,
    pub choices: Vec<SearchChoice>,
    pub origin: Option<Span>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SearchChoice {
    pub value: Quantity,
    pub source: Sourcing,
    pub footprint: usize,
    /// Same shape as `Part::elements`, with this value resolved.
    pub elements: Vec<Element>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub metric: Metric,
    pub sense: Sense,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Sense {
    Minimize,
    Maximize,
    /// Hard constraint.
    Within(Range),
}

/// Something measurable about a candidate. A limit has to hold in the worst
/// scenario and on every node; a goal takes the mean over simulated time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Metric {
    /// Material cost of one device, USD.
    Cost,
    /// Number of distinct BOM lines.
    BomLines,
    /// Average supply current, amperes.
    SupplyCurrent,
    /// Average current through a part.
    PartCurrent { part: PartId },
    /// Peak current through a part.
    PartPeakCurrent { part: PartId },
    /// Rise time of a net between 30 % and 70 %, as bus standards count it.
    RiseTime { net: NetId },
    /// Highest minus lowest voltage of a supply net after it has settled. Scenarios
    /// that `set` or `pulse` a harness part with a power output do not count; a net
    /// that never settles does not hold any limit.
    Ripple { net: NetId },
}

/// Which side of a two-pin part a net is on.
pub fn other_pin(pin: usize) -> usize {
    1 - pin
}

impl Net {
    pub fn is_supply(&self) -> bool {
        self.kind != NetKind::Signal
    }
    /// The end of its voltage that is farther from ground.
    pub fn most_volts(&self) -> Option<f64> {
        self.class.varies_to_volts.or(self.volts)
    }
    /// The highest voltage against ground that the source tells of.
    pub fn reaches_volts(&self) -> Option<f64> {
        self.class.peak_volts.or(self.volts)
    }
}

impl PinDef {
    /// How far below its supply this output stays while it is high, V, when it gives so many amperes. CMOS that
    /// gives next to nothing comes within 0.1 V, as the makers state it; under a load of milliamperes, or one that
    /// nobody knows, 0.4 V is the usual figure.
    pub fn sag(&self, amps: Option<f64>) -> f64 {
        const IDLE: f64 = 0.1;
        const LOADED: f64 = 0.4;
        const NOTHING_AMPS: f64 = 100e-6;
        match (amps, self.drive_ohms) {
            (Some(i), Some(ohms)) => (i * ohms).clamp(IDLE, LOADED),
            (Some(i), None) if i <= NOTHING_AMPS => IDLE,
            _ => LOADED,
        }
    }

    /// The most that this pin takes from a wire at such a voltage, amperes, if it is one of logic.
    pub fn takes(&self, volts: f64) -> Option<f64> {
        self.kind.is_digital().then(|| self.pull_ohms.map_or(0.0, |ohms| volts / ohms) + self.leakage_amps.unwrap_or(0.0))
    }

    /// A pin with only a name, a pad and a kind.
    pub fn new(name: &str, pad: &str, kind: PinKind) -> PinDef {
        PinDef {
            name: name.into(),
            pads: vec![pad.into()],
            kind,
            supply: None,
            against: None,
            operating: None,
            per: None,
            absolute: None,
            absolute_over_supply: None,
            vih: None,
            vil: None,
            drive_ohms: None,
            pull_ohms: None,
            max_amps: None,
            leakage_amps: None,
            clamp_max_amps: None,
            draws_amps: None,
            farads: None,
            resolution: None,
            rests_high: None,
            off_while: None,
            required: false,
            optional: false,
            inside: false,
            thermistor: None,
        }
    }
}
