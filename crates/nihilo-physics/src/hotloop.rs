//! The loop of a power stage in which the current stops within nanoseconds: capacitor, two
//! switches in series, and back through ground. What its inductance adds to the supply when a
//! transistor turns off. docs/PHYSICS.md, "The hot loop".

use crate::copper::PLATING_MM;
use crate::inductance::{Plate, Post, loop_of};
use crate::losses::{Fet, MOST_MOVE, MOST_STEPS, VT, settle};
use crate::sheet::{Lattice, Sheet};
use crate::stack::foils;
use nihilo_geom::{Rect, TOLERANCE_MM, copper, intersect, place, union};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use std::collections::BTreeSet;
use std::f64::consts::PI;

/// A resistor above this between a stage and ground is no shunt.
const MOST_OHMS: f64 = 0.1;
/// Capacitors farther from the nearest one than this take little of the first nanoseconds,
/// millimetres. To leave them out makes the loop larger, never smaller.
const REACH_MM: f64 = 10.0;
/// Copper that counts around the parts of a loop, millimetres.
const AROUND_MM: f64 = 3.0;
/// The energy of the field needs memory with the square of the cells and time with the cube.
const MOST_CELLS: f64 = 800.0;
/// Shares of a cell by which grids are shifted. How the edges of copper lie on one moves its result
/// by a tenth; the mean of these four is good to half of that.
const SHIFTS: [(f64, f64); 4] = [(0.0, 0.0), (0.5, 0.25), (0.25, 0.75), (0.75, 0.5)];
const LEAST_CELL_MM: f64 = 0.25;
/// No loop on a board has more nanohenries for each millimetre around it: a square of track 0.1 mm
/// wide and 100 mm long on each side has as many (Grover).
const MOST_NH_PER_MM: f64 = 1.5;
/// Where the current of a part runs if it could not lie lower, millimetres above the board.
const FLAT_MM: f64 = 0.05;
/// Radius of the tube that acts on itself like a square bar, as a share of its side: the
/// geometric mean distance of a square from itself.
const SQUARE_GMD: f64 = 0.447;

/// One element between two nets that lets current pass from `upper` to `lower` or stops it.
#[derive(Clone, Copy)]
struct Switch<'a> {
    part: PartId,
    element: &'a Element,
    upper: NetId,
    lower: NetId,
}

impl Switch<'_> {
    fn is_transistor(&self) -> bool {
        self.element.kind != ElementKind::Diode
    }
}

/// A part of the loop: current goes in at the pads of one net and out at those of the other.
struct Bridge {
    part: PartId,
    nets: [NetId; 2],
}

/// Every power stage whose parts are placed, once per pair of switches. Those are left out in
/// which so little current stops that no loop of their size could harm a transistor.
pub fn hot_loops(d: &Design, l: &Layout, runs: &[SimReport]) -> Vec<HotLoop> {
    let all = switches(d, l);
    let mut out = Vec::new();
    for (high, low) in pairs(d, l, &all) {
        let mut ways: Vec<Bridge> = [high, low].map(|s| Bridge { part: s.part, nets: [s.upper, s.lower] }).into();
        let ground = match shunt(d, low.lower) {
            Some((part, ground)) => {
                ways.push(Bridge { part, nets: [low.lower, ground] });
                ground
            }
            None => low.lower,
        };
        let capacitors = capacitors(d, l, high, ground, low.part);
        ways.extend(capacitors.iter().map(|part| Bridge { part: *part, nets: [high.upper, ground] }));
        let inductance = |flat: bool| if capacitors.is_empty() { None } else { inductance(d, l, &ways, flat, MOST_CELLS) };
        let most = |s: &Switch| runs.iter().flat_map(|r| &r.nodes).map(|n| n.parts[s.part].peak_amps).fold(0.0, f64::max);
        let amps = [high, low].iter().filter(|s| s.is_transistor()).map(most).fold(0.0, f64::max);
        let volts = d.nets[high.upper].most_volts().unwrap_or(0.0);
        if [high, low].iter().filter(|s| s.is_transistor()).all(|s| harmless(d, s, volts, amps, around(d, l, &ways))) {
            continue;
        }
        let henries = inductance(false);
        let over = |henries: f64| -> Option<PeakVolts> {
            let each = [(high, low), (low, high)].into_iter().filter(|(s, _)| s.is_transistor());
            // The one that comes closest to what it bears.
            each.filter_map(|(s, other)| overshoot(d, &s, &other, volts, henries, amps))
                .reduce(|a, b| if b.volts * a.limit_volts > a.volts * b.limit_volts { b } else { a })
        };
        let peak = henries.filter(|_| amps > 0.0).and_then(over);
        // What no choice of parts of the same outline could avoid.
        let least = peak.filter(|p| p.volts > p.limit_volts).and_then(|_| inductance(true)).and_then(over);
        out.push(HotLoop {
            high: high.part,
            low: low.part,
            capacitors,
            supply_volts: volts,
            henries,
            amps,
            peak,
            least_volts: least.map(|p| p.volts),
        });
    }
    out
}

fn switches<'a>(d: &'a Design, l: &Layout) -> Vec<Switch<'a>> {
    let mut out = Vec::new();
    for (part, p) in d.parts.iter().enumerate().filter(|(i, _)| l.placement(*i).is_some() && !d.def(*i).is_virtual()) {
        for element in &p.elements {
            let ends = match element.kind {
                ElementKind::Nmos => [0, 2],
                ElementKind::Pmos => [2, 0],
                ElementKind::Diode => [1, 0],
                _ => continue,
            };
            if let [Some(upper), Some(lower)] = ends.map(|i| net_of(d, part, &element.nodes[i]))
                && upper != lower
            {
                out.push(Switch { part, element, upper, lower });
            }
        }
    }
    out
}

pub(crate) fn net_of(d: &Design, part: PartId, node: &Node) -> Option<NetId> {
    if let Node::Pin(pin) = node { d.parts[part].pins[*pin] } else { None }
}

/// Two switches in series from a supply to ground, one of them a transistor, each with the
/// nearest of its partners.
fn pairs<'a>(d: &Design, l: &Layout, all: &[Switch<'a>]) -> Vec<(Switch<'a>, Switch<'a>)> {
    let grounded = |net: NetId| d.nets[net].kind == NetKind::Ground || shunt(d, net).is_some();
    let supplied = |net: NetId| d.nets[net].kind != NetKind::Ground && d.nets[net].volts.is_some_and(|v| v > 0.0);
    let fits = |high: &Switch, low: &Switch| {
        high.lower == low.upper && high.part != low.part && (high.is_transistor() || low.is_transistor()) && !supplied(high.lower)
    };
    let highs: Vec<usize> = (0..all.len()).filter(|i| supplied(all[*i].upper) && d.nets[all[*i].lower].kind != NetKind::Ground).collect();
    let lows: Vec<usize> = (0..all.len()).filter(|i| grounded(all[*i].lower)).collect();
    let away = |a: usize, b: usize| distance(l, all[a].part, all[b].part);
    let mut found = BTreeSet::new();
    for &h in &highs {
        found.extend(
            lows.iter().copied().filter(|i| fits(&all[h], &all[*i])).min_by(|a, b| away(h, *a).total_cmp(&away(h, *b))).map(|i| (h, i)),
        );
    }
    for &i in &lows {
        found.extend(
            highs.iter().copied().filter(|h| fits(&all[*h], &all[i])).min_by(|a, b| away(i, *a).total_cmp(&away(i, *b))).map(|h| (h, i)),
        );
    }
    found.into_iter().map(|(h, i)| (all[h], all[i])).collect()
}

fn distance(l: &Layout, a: PartId, b: PartId) -> f64 {
    let at = |p: PartId| l.placement(p).map_or((0.0, 0.0), |p| (p.x_mm, p.y_mm));
    let (a, b) = (at(a), at(b));
    (a.0 - b.0).hypot_(a.1 - b.1)
}

/// The two nets and the value of a part that is one element of this kind.
fn single(d: &Design, part: PartId, kind: ElementKind, value: &str) -> Option<([NetId; 2], f64)> {
    let [e] = &d.parts[part].elements[..] else { return None };
    if e.kind != kind || !d.def(part).on_board() {
        return None;
    }
    Some(([net_of(d, part, &e.nodes[0])?, net_of(d, part, &e.nodes[1])?], *e.params.get(value)?))
}

/// The resistor through which a net other than ground gets there.
fn shunt(d: &Design, net: NetId) -> Option<(PartId, NetId)> {
    d.pins_on(net).find_map(|(r, _)| {
        let ([a, b], ohms) = single(d, r.part, ElementKind::Resistor, "ohms")?;
        let far = if a == net { b } else { a };
        (d.nets[net].kind != NetKind::Ground && ohms <= MOST_OHMS && d.nets[far].kind == NetKind::Ground).then_some((r.part, far))
    })
}

/// The capacitors that feed the first nanoseconds.
fn capacitors(d: &Design, l: &Layout, high: Switch, ground: NetId, low: PartId) -> Vec<PartId> {
    let across = |part: PartId| {
        let (nets, _) = single(d, part, ElementKind::Capacitor, "farads")?;
        l.placement(part).filter(|_| nets == [high.upper, ground] || nets == [ground, high.upper])?;
        Some((part, distance(l, part, high.part) + distance(l, part, low)))
    };
    let all: Vec<(PartId, f64)> = (0..d.parts.len()).filter_map(across).collect();
    let nearest = all.iter().map(|x| x.1).fold(f64::INFINITY, f64::min);
    // Both legs of the way grow with the distance.
    all.into_iter().filter(|x| x.1 <= nearest + 2.0 * REACH_MM).map(|x| x.0).collect()
}

/// Millimetres around all these parts, the largest of them laid beside each of the four sides.
fn around(d: &Design, l: &Layout, ways: &[Bridge]) -> f64 {
    let largest = ways.iter().map(|w| d.body(w.part).size_mm).map(|(w, h, _)| w.max(h)).fold(0.0, f64::max);
    let places = ways.iter().filter_map(|w| l.placement(w.part)).map(|p| (p.x_mm, p.y_mm));
    Rect::around(places).map_or(0.0, |r| 2.0 * (r.max.0 - r.min.0 + r.max.1 - r.min.1) + 8.0 * largest)
}

/// Whether even a current that stops at once could not push the drain to its limit, with the most
/// inductance that a loop of this length can have: all of its energy goes into the capacitance.
fn harmless(d: &Design, s: &Switch, volts: f64, amps: f64, around_mm: f64) -> bool {
    let (Some(f), Some(limit)) = (Fet::new(s.element), d.def(s.part).ratings.volts) else { return amps == 0.0 };
    volts + amps * (MOST_NH_PER_MM * around_mm * 1e-9 / (f.cds + f.cgd)).sqrt() < limit
}

/// What this transistor bears when it stops `amps` that then take the way through `henries` and
/// the other switch.
fn overshoot(d: &Design, s: &Switch, other: &Switch, volts: f64, henries: f64, amps: f64) -> Option<PeakVolts> {
    let (fet, limit_volts) = (Fet::new(s.element)?, d.def(s.part).ratings.volts?);
    let gate = net_of(d, s.part, &s.element.nodes[1])?;
    let source = if s.element.kind == ElementKind::Nmos { s.lower } else { s.upper };
    let (volts, seconds) = turn_off(&fet, &Junction::of(other.element)?, volts, amps, henries, off_ohms(d, gate, source)?)?;
    Some(PeakVolts { part: s.part, seconds, volts, limit_volts })
}

/// A diode, by itself or in the body of a transistor.
struct Junction {
    is: f64,
    n: f64,
    rs: f64,
}

impl Junction {
    fn of(e: &Element) -> Option<Junction> {
        let names = if e.kind == ElementKind::Diode { ["is", "n", "rs"] } else { ["body_is", "body_n", "body_rs"] };
        let [is, n, rs] = names.map(|name| e.params.get(name).copied());
        Some(Junction { is: is?, n: n?, rs: rs? })
    }

    /// The current after a step of an inductance that carried `before`, with `push` across both;
    /// `reach` is the step divided by the inductance. Solves `i = before + reach (push - u(i))`.
    fn after(&self, before: f64, push: f64, reach: f64) -> f64 {
        let miss = |i: f64| i - before - reach * (push - self.n * VT * (i / self.is).ln_1p_() - self.rs * i);
        if miss(0.0) >= 0.0 {
            return 0.0;
        }
        let (mut low, mut high) = (0.0, before + reach * push.max(0.0));
        let mut i = high;
        for _ in 0..100 {
            let here = miss(i);
            if here < 0.0 {
                low = i
            } else {
                high = i
            }
            let newton = i - here / (1.0 + reach * (self.n * VT / (i + self.is) + self.rs));
            let next = if newton > low && newton < high { newton } else { (low + high) / 2.0 };
            if (next - i).abs() < 1e-9 * (1.0 + i) {
                return next;
            }
            i = next;
        }
        i
    }
}

/// The highest voltage across a transistor that stops `amps`, and the seconds in which its channel
/// lets go of them, from nine tenths to one. The coil keeps pushing; what the channel no longer
/// takes charges the drain, and above the supply finds its way through `other` and `henries`.
/// Gate and drain follow the equations of the simulator. None where they do not close.
fn turn_off(f: &Fet, other: &Junction, volts: f64, amps: f64, henries: f64, ohms: f64) -> Option<(f64, f64)> {
    let farads = [f.cgs, f.cgd, f.cds];
    // From where above the plateau the gate comes changes nothing.
    let gate = f.vto + 3.0 * (2.0 * amps / f.kp).sqrt() + 1.0;
    let mut at = [gate, f.on_volts(gate, amps).ok()?];
    let (mut through, mut now, mut top) = (0.0, 0.0, 0.0f64);
    let mut fall = [None; 2];
    let ring = 2.0 * PI * (henries * (f.cgd + f.cds)).sqrt();
    let mut step = 1e-4 * (ohms * (f.cgs + f.cgd)).min(ring);
    let mut free = 0.0;
    let scale = [gate, volts];
    for _ in 0..MOST_STEPS {
        // Alexander's SDIRK2, the inductance eliminated from each of its two stages.
        let share = 1.0 - 0.5f64.sqrt();
        let part = share * step;
        let stage = |base: [f64; 2], carried: f64, guess: [f64; 2]| {
            let current = |vd: f64| other.after(carried, vd - volts, part / henries);
            let flows = |x: [f64; 2]| [-x[0] / ohms, amps - f.channel(x[0], x[1].max(0.0)) - current(x[1])];
            settle(&farads, &flows, base, guess, part).map(|x| (x, current(x[1])))
        };
        let both = stage(at, through, at).and_then(|(x, i)| {
            let on = (1.0 - share) / share;
            let base = [0, 1].map(|k| at[k] + on * (x[k] - at[k]));
            stage(base, through + on * (i - through), x)
        });
        let Some((next, i)) = both else {
            step /= 4.0;
            continue;
        };
        let moved = (0..2).map(|k| ((next[k] - at[k]) / scale[k]).abs()).fold(0.0, f64::max);
        if moved > MOST_MOVE {
            step /= 2.0;
            continue;
        }
        (at, through, now) = (next, i.max(0.0), now + step);
        top = top.max(at[1]);
        let left = f.channel(at[0], at[1].max(0.0));
        for (seen, share) in fall.iter_mut().zip([0.9, 0.1]) {
            if seen.is_none() && at[1] > volts && left < share * amps {
                *seen = Some(now);
            }
        }
        // Once the channel is shut, the first swing is the highest.
        free += if left < 1e-3 * amps { step } else { 0.0 };
        if free > ring {
            return Some((top, fall[1]? - fall[0]?));
        }
        if moved < MOST_MOVE / 3.0 {
            step = (step * 1.5).min(ring / 100.0);
        }
    }
    None
}

/// Resistance between the gate and what drives it. None where no package states any: then nobody
/// can tell how fast the transistor turns off.
fn off_ohms(d: &Design, gate: NetId, source: NetId) -> Option<f64> {
    let driver = |net: NetId| d.pins_on(net).filter_map(|(r, p)| p.drive_ohms.filter(|_| !d.def(r.part).is_virtual())).reduce(f64::min);
    let mut siemens = driver(gate).map(|ohms| 1.0 / ohms);
    for (r, _) in d.pins_on(gate) {
        for (kind, value) in [(ElementKind::Resistor, "ohms"), (ElementKind::Diode, "rs")] {
            let Some(([a, b], own)) = single(d, r.part, kind, value) else { continue };
            let far = if a == gate { b } else { a };
            // What holds the gate down while nobody drives it does not turn it off.
            if far != gate && far != source && d.nets[far].kind != NetKind::Ground {
                *siemens.get_or_insert(0.0) += 1.0 / (own + driver(far).unwrap_or(0.0)).max(1e-3);
            }
        }
    }
    siemens.map(|s| 1.0 / s)
}

/// Where a part lies, its pads that count, its outline with them, and how many millimetres above
/// the board its current runs.
type Shell<'a> = (&'a Placement, Vec<&'a Pad>, Polygon, f64);

/// Around the loop that the ways close. `flat`: with all parts as low as copper itself.
fn inductance(d: &Design, l: &Layout, ways: &[Bridge], flat: bool, most_cells: f64) -> Option<f64> {
    let mut bodies: Vec<Shell> = Vec::new();
    for w in ways {
        let at = l.placement(w.part)?;
        let own = |pad: &&Pad| d.pad_net(w.part, pad).is_some_and(|n| w.nets.contains(&n));
        let pads: Vec<&Pad> = d.footprint(w.part).pads.iter().filter(own).collect();
        // Body and pads as the package has them, before it is turned.
        let unplaced = Placement { x_mm: 0.0, y_mm: 0.0, rot_deg: 0.0, face: Face::Top, ..*at };
        let ((w, h, tall), (x, y, gap)) = (d.body(w.part).size_mm, d.body(w.part).offset_mm);
        let corners = [(x - w / 2.0, y - h / 2.0), (x + w / 2.0, y + h / 2.0)];
        let rims = pads.iter().flat_map(|p| {
            let b = place::pad(&unplaced, p).bounds();
            [b.min, b.max]
        });
        let all = Rect::around(corners.into_iter().chain(rims))?;
        let plate = place::rect(at, &RectMm { x0: all.min.0, y0: all.min.1, x1: all.max.0, y1: all.max.1 });
        let high = if flat { FLAT_MM } else { (gap + tall / 2.0).max(FLAT_MM) };
        bodies.push((at, pads, Polygon::from(plate.polygon(TOLERANCE_MM)), high));
    }
    let bounds = Rect::around(bodies.iter().flat_map(|b| b.2.outer.iter().copied()))?.grown(AROUND_MM);
    let board = Rect { min: (0.0, 0.0), max: (d.board.width_mm, d.board.height_mm) };
    let min = (bounds.min.0.max(board.min.0), bounds.min.1.max(board.min.1));
    let max = (bounds.max.0.min(board.max.0), bounds.max.1.min(board.max.1));
    let foils = foils(&d.board);
    let size = (max.0 - min.0) * (max.1 - min.1) * foils.len() as f64;
    let cell = (size / most_cells).sqrt().max(LEAST_CELL_MM);
    let region: Polygon = vec![min, (max.0, min.1), max, (min.0, max.1)].into();
    let mut plates: Vec<Plate> = Vec::new();
    for (layer, foil) in d.board.coppers().zip(&foils) {
        let own: Vec<Polygon> = copper::pieces(d, l, layer).iter().map(|p| p.shape.polygon(TOLERANCE_MM).into()).collect();
        let poured: Vec<Polygon> = l.pours.iter().filter(|p| p.layer == layer).flat_map(|p| p.polygons.clone()).collect();
        plates.push(Plate { z_mm: -foil.depth_mm, copper: intersect(&union(&own, &poured), std::slice::from_ref(&region)) });
    }
    for (at, _, plate, high) in &bodies {
        let below = at.face == Face::Bottom;
        let z_mm = if below { -foils[foils.len() - 1].depth_mm - high } else { *high };
        plates.push(Plate { z_mm, copper: vec![plate.clone()] });
    }
    let on = |(x, y): (f64, f64)| {
        let lattice = Lattice::over(Rect { min: (min.0 - x * cell, min.1 - y * cell), max }, cell);
        loop_of(&plates, &posts(d, l, ways, &bodies, &plates, foils.len(), &lattice), &lattice)
    };
    let each: Vec<f64> = SHIFTS.into_iter().map(on).collect::<Option<_>>()?;
    Some(each.iter().sum::<f64>() / each.len() as f64)
}

/// Upright copper of a loop: the barrels of all holes from layer to layer, and the ways up from the
/// pads into the parts, which follow the `layers` of the board among the plates.
fn posts(d: &Design, l: &Layout, ways: &[Bridge], bodies: &[Shell], plates: &[Plate], layers: usize, lattice: &Lattice) -> Vec<Post> {
    let sheets: Vec<Sheet> = plates[..layers].iter().map(|p| Sheet::cut(&p.copper, lattice)).collect();
    let mut posts = Vec::new();
    for hole in copper::holes(d, l).iter().filter(|h| h.plated) {
        let b = hole.shape.bounds();
        let at = ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0);
        let there: Vec<usize> = (0..sheets.len()).filter(|i| sheets[*i].piece_at(at).is_some()).collect();
        let radius_mm = (b.max.0 - b.min.0).min(b.max.1 - b.min.1) / 2.0 + PLATING_MM;
        posts.extend(there.windows(2).map(|two| Post { at, radius_mm, plates: [two[1], two[0]], counts: false }));
    }
    for (i, (way, (at, pads, ..))) in ways.iter().zip(bodies).enumerate() {
        for pad in pads {
            let ring = place::pad(at, pad).polygon(TOLERANCE_MM);
            for (_, (area, middle)) in lattice.overlaps(&ring) {
                // The current of the loop is the one that enters its first switch.
                let counts = i == 0 && d.pad_net(way.part, pad) == Some(way.nets[0]);
                let plates = [d.board.copper(at.face).index(), layers + i];
                posts.push(Post { at: middle, radius_mm: SQUARE_GMD * area.sqrt(), plates, counts });
            }
        }
    }
    posts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support::{design, net, part, put, rectangle};
    use std::process::Command;

    /// Of the size of a transistor for 60 V and 1.5 milliohm in a package of 5 by 6 mm.
    const LARGE: &str = "vto 2.8V kp 300 lambda 0.02 rds 0.9mohm cgs 6nF cgd 60pF cds 1.4nF body_is 1e-11A body_n 1.05 body_rs 1.5mohm";

    /// Volts at the drain above the supply, by ngspice: a coil of `amps` hangs on the drain, and
    /// the way on through a diode and the inductance opens when the transistor stops them.
    fn spice(f: &Fet, volts: f64, amps: f64, henries: f64, ohms: f64) -> Option<f64> {
        let deck = format!(
            "turning off\n\
             Vsup v 0 {volts}\nLloop v w {henries} ic=0\nIcoil 0 d {amps}\nDbody d w body\n.model body D(is={is} n={n} rs={rs} tnom=24.97)\n\
             Vg drive 0 PWL(0 10 1n 10 1.01n 0)\nRg drive g {ohms}\n\
             Cgs g 0 {cgs}\nCgd g d {cgd}\nCds d 0 {cds}\n\
             Bov ov 0 V = 0.078 * (max((V(g)-{vto})/0.078, 0) + ln(1 + exp(-abs((V(g)-{vto})/0.078))))\n\
             Bgo go 0 V = V(d) < V(ov) ? {kp}*(V(ov)-V(d)/2)*(1+{lambda}*V(d)) : {kp}/2*V(ov)*V(ov)*(1+{lambda}*V(d))/max(V(d),1e-6)\n\
             Bid d 0 I = V(go)*V(d)/(1+{rds}*V(go))\n\
             .options temp=24.97 abstol=1e-6 vntol=1e-5\n.ic v(d)={start} v(g)=10\n.tran 0.1n 400n 0 0.05n uic\n\
             .control\nrun\nmeas tran top max v(d)\nquit\n.endc\n.end\n",
            is = f.body_is,
            n = f.body_n,
            rs = f.body_rs,
            cgs = f.cgs,
            cgd = f.cgd,
            cds = f.cds,
            vto = f.vto,
            kp = f.kp,
            lambda = f.lambda,
            rds = f.rds,
            start = f.on_volts(10.0, amps).unwrap(),
        );
        let dir = std::env::temp_dir().join(format!("nihilo-overshoot-{}-{amps}-{henries}-{ohms}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("edge.cir"), deck).unwrap();
        // A referee that finds no end is stopped, and then there is no verdict to read.
        let out = Command::new("sh").args(["-c", "ulimit -t 60 && exec ngspice -b edge.cir"]).current_dir(&dir).output().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        if out.status.code() == Some(127) {
            return None;
        }
        let found = text.lines().find_map(|l| l.strip_prefix("top")?.split_whitespace().nth(1)?.parse::<f64>().ok());
        Some(found.unwrap_or_else(|| panic!("{text}{}", String::from_utf8_lossy(&out.stderr))) - volts)
    }

    fn stage(extra: &str) -> Design {
        design(&format!(
            "part Fet {{ class transistor; pin 1 S passive; pin 2 G passive; pin 3 D passive
                model {{ nmos m D G S {LARGE} }}
                rating {{ volts 40V }}
                footprint \"F\" {{ pad 1 rect 4mm x 1mm at 0mm -2.6mm; pad 2 rect 0.6mm x 0.6mm at 2.6mm -2.6mm; pad 3 rect 4.6mm x 4mm at 0mm 1mm }}
                body 5mm x 6mm x 1mm }}
            part Block {{ class capacitor; pin 1 A passive; pin 2 B passive; model {{ capacitor c A B farads 10uF }}
                footprint \"C\" {{ pad 1 rect 1.2mm x 2.5mm at -1.5mm 0mm; pad 2 rect 1.2mm x 2.5mm at 1.5mm 0mm }}
                body 3.2mm x 2.5mm x 1.6mm }}
            part Stop {{ class resistor; pin 1 A passive; pin 2 B passive; model {{ resistor r A B ohms 5ohm }}
                footprint \"R\" {{ pad 1 rect 0.5mm x 0.6mm at -0.5mm 0mm; pad 2 rect 0.5mm x 0.6mm at 0.5mm 0mm }}
                body 1mm x 0.5mm x 0.4mm }}
            part Driver {{ class logic; pin 1 A output drive 1ohm; pin 2 B output drive 1ohm; pin 3 GND ground
                footprint \"D\" {{ pad 1 rect 0.3mm x 0.3mm at -1mm 0mm; pad 2 rect 0.3mm x 0.3mm at 0mm 0mm; pad 3 rect 0.3mm x 0.3mm at 1mm 0mm }}
                body 3mm x 1mm x 1mm }}
            device T {{ net V 24V; net SW; net GND ground
                h: Fet; l: Fet; c: Block; u: Driver; rh: Stop; rl: Stop
                h.D -- V; h.S -- SW; l.D -- SW; l.S -- GND; c.A -- V; c.B -- GND; u.GND -- GND
                u.A -- rh.A; rh.B -- h.G; u.B -- rl.A; rl.B -- l.G
                {extra} board {{ size 40mm x 40mm }} }}"
        ))
    }

    /// Transistors and capacitor in a row, all copper of the way as wide as the pads; ground comes
    /// back from the low transistor to the capacitor in a plane below, through vias at both ends.
    fn row(layers: u8) -> (Design, Layout) {
        let mut d = stage("");
        d.board.layers = layers;
        let mut l = Layout::default();
        put(&d, &mut l, &[("c", 20.0, 27.8, 90.0), ("h", 20.0, 21.0, 0.0), ("l", 20.0, 14.0, 0.0)]);
        put(&d, &mut l, &[("u", 32.0, 20.0, 0.0), ("rh", 32.0, 25.0, 0.0), ("rl", 32.0, 15.0, 0.0)]);
        let at = |path: &str, name: &str| {
            let p = l.placement(part(&d, path)).unwrap();
            let pads = &d.footprint(p.part).pads;
            place::pad(p, pads.iter().find(|x| d.pad_net(p.part, x) == Some(net(&d, name))).unwrap()).bounds()
        };
        let both = |a: Rect, b: Rect| {
            let r = Rect::around([a.min, a.max, b.min, b.max]).unwrap();
            rectangle(r.min.0, r.min.1, r.max.0 - r.min.0, r.max.1 - r.min.1)
        };
        let (cap, foot) = (at("c", "GND"), at("l", "GND"));
        let pours = [("V", both(at("c", "V"), at("h", "V"))), ("SW", both(at("h", "SW"), at("l", "SW")))];
        let ends = [cap, foot].map(|r| rectangle(17.5, r.min.1 - 1.2, 5.0, r.max.1 - r.min.1 + 2.4));
        l.pours = pours.map(|(name, p)| Pour { net: net(&d, name), layer: Copper::TOP, polygons: vec![p] }).into();
        l.pours.push(Pour { net: d.ground, layer: Copper::TOP, polygons: ends.to_vec() });
        l.pours.push(Pour { net: d.ground, layer: Copper(1), polygons: vec![rectangle(1.0, 1.0, 38.0, 38.0)] });
        for y_mm in [cap.max.1 + 0.7, foot.min.1 - 0.7] {
            l.vias.extend((0..5).map(|i| Via { net: d.ground, x_mm: 18.0 + i as f64, y_mm, drill_mm: 0.3, diameter_mm: 0.6 }));
        }
        (d, l)
    }

    fn run(d: &Design, amps: f64) -> SimReport {
        let mut run = crate::support::quiet_run(d, 1.0);
        run.nodes[0].parts[part(d, "h")].peak_amps = amps;
        run
    }

    #[test]
    fn overshoot_against_ngspice() {
        let d = stage("");
        let f = Fet::new(&d.parts[part(&d, "h")].elements[0]).unwrap();
        for (amps, nano, ohms) in [(20.0, 5.0, 6.0), (20.0, 20.0, 6.0), (40.0, 5.0, 3.0), (10.0, 10.0, 12.0), (40.0, 2.0, 1.0)] {
            let own = Junction { is: f.body_is, n: f.body_n, rs: f.body_rs };
            let (top, seconds) = turn_off(&f, &own, 24.0, amps, nano * 1e-9, ohms).unwrap();
            let ours = top - 24.0;
            let Some(theirs) = spice(&f, 24.0, amps, nano * 1e-9, ohms) else {
                println!("ngspice is missing: nothing compared");
                return;
            };
            println!("{amps} A, {nano} nH, {ohms} ohm: {:.1} ns, {ours:.2} V, ngspice {theirs:.2}", seconds * 1e9);
            assert!((ours / theirs - 1.0).abs() < 0.01);
        }
    }

    /// A strip 5 mm wide and 0.21 mm above its way back has 0.05 nH/mm, one 1.6 mm above it 0.3: over
    /// some 15 mm that is what a plane right below saves, and it cannot save the parts themselves.
    #[test]
    fn a_plane_right_below() {
        let [two, four] = [2, 4].map(|layers| {
            let (d, l) = row(layers);
            let all = hot_loops(&d, &l, &[run(&d, 30.0)]);
            assert_eq!(all.len(), 1, "{all:?}");
            let x = &all[0];
            let name = |p: PartId| d.parts[p].path.as_str();
            assert_eq!((name(x.high), name(x.low), name(x.capacitors[0]), x.capacitors.len()), ("h", "l", "c", 1));
            println!("{layers} layers: {x:?}");
            let found = crate::findings(&d, &PhysicsReport { hot_loops: all.clone(), ..PhysicsReport::default() }).0;
            println!("{found:?}");
            (x.henries.unwrap() * 1e9, x.peak.unwrap().volts, found.into_iter().map(|f| (f.code, f.severity)).collect::<Vec<_>>())
        });
        assert!((2.5..5.5).contains(&(two.0 - four.0)) && (1.0..3.0).contains(&four.0), "{two:?} {four:?}");
        assert!(two.1 > four.1);
        assert_eq!((two.2, four.2), (vec![("P009".into(), Severity::Error)], vec![("P009".into(), Severity::Warning)]));
    }

    /// Smaller cells find the same loop.
    #[test]
    fn half_the_cells() {
        for layers in [2, 4] {
            let (d, l) = row(layers);
            let [h, low, c] = ["h", "l", "c"].map(|p| part(&d, p));
            let [v, sw] = ["V", "SW"].map(|n| net(&d, n));
            let ways = [(h, [v, sw]), (low, [sw, d.ground]), (c, [v, d.ground])].map(|(part, nets)| Bridge { part, nets });
            let all = [800.0, 1200.0].map(|most| inductance(&d, &l, &ways, false, most).unwrap() * 1e9);
            println!("{layers} layers: {all:.3?} nH, {:.3} with flat parts", inductance(&d, &l, &ways, true, MOST_CELLS).unwrap() * 1e9);
            assert!((all[0] / all[1] - 1.0).abs() < 0.03, "{all:?}");
        }
    }

    /// Without a capacitor there is no loop, and without a word about the driver no voltage.
    #[test]
    fn what_is_not_known() {
        let (d, mut l) = row(4);
        let whole = l.clone();
        l.placements.retain(|p| p.part != part(&d, "c"));
        let all = hot_loops(&d, &l, &[run(&d, 30.0)]);
        assert!(all.len() == 1 && all[0].henries.is_none() && all[0].peak.is_none(), "{all:?}");
        let found = crate::findings(&d, &PhysicsReport { hot_loops: all, ..PhysicsReport::default() }).0;
        assert!(found.len() == 1 && found[0].code == "P009" && found[0].severity == Severity::Warning, "{found:?}");
        let mut silent = d.clone();
        silent.parts.iter_mut().filter(|p| p.path.starts_with('r')).for_each(|p| p.elements.clear());
        let all = hot_loops(&silent, &whole, &[run(&silent, 30.0)]);
        assert!(all.len() == 1 && all[0].henries.is_some() && all[0].peak.is_none(), "{all:?}");
    }
}
