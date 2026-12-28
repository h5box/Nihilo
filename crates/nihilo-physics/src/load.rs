//! What the runs of the simulator mean for heat and copper: averages over a
//! scenario, which is what warms up, and over its worst seconds, which may last in the field.

use crate::copper::warmer;
use crate::hotloop::net_of;
use crate::judge::stays_cool;
use crate::losses::{Fet, channel_ohms};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// Two scenarios are alike for a net if no pin differs by more than this share of
/// its whole current.
const ALIKE: f64 = 0.02;

/// A switch inside a chip that has more ohms carries a signal.
const SWITCHES_A_LOAD: f64 = 2.0;

/// What of the average heat of a part goes on. In a scenario of less than a second that is what its end
/// shows, and what happened once, such as the charge of the capacitors at the start, is spread over a whole second.
fn goes_on(r: &SimReport, n: &NodeReport, part: PartId) -> f64 {
    let average = n.parts[part].avg_watts;
    match n.end.as_ref().and_then(|e| e.watts.get(part)) {
        Some(end) if r.seconds < 1.0 => end.max(average * r.seconds).min(average),
        _ => average,
    }
}

/// How often the scenario of a run happens at most, where the source says so.
pub(crate) fn often<'a>(d: &'a Design, r: &SimReport) -> Option<&'a Often> {
    d.scenarios.iter().find(|s| s.name == r.scenario)?.seldom.as_ref()
}

/// The share of the time that such a scenario takes at most.
pub(crate) fn share(d: &Design, r: &SimReport) -> Option<f64> {
    Some((r.seconds / often(d, r)?.every).min(1.0))
}

/// Heat of every part, by id, in the scenario that heats it most. What happens once in a while adds what it makes beyond
/// that, spread over the time until it may come again.
pub fn watts(d: &Design, runs: &[SimReport]) -> Vec<f64> {
    loads(d, runs, false).into_iter().map(|x| x.0).collect()
}

/// The same if the worst second of every part went on for good. None if that is no more. Of what happens once in a while
/// the designer has said that it does not go on: there only a second that is clearly worse than the rest of it counts.
pub fn lasting_watts(d: &Design, runs: &[SimReport]) -> Option<Vec<f64>> {
    let average = watts(d, runs);
    let out: Vec<f64> = loads(d, runs, true).into_iter().map(|x| x.0).collect();
    let all: f64 = out.iter().sum();
    out.iter().zip(&average).any(|(o, a)| o - a > ALIKE * all).then_some(out)
}

/// What a scenario that happens once in a while does to a board at rest.
pub struct Once<'a> {
    pub scenario: &'a str,
    pub every: f64,
    /// So long the heat lasts. That of less than a second counts as if it were spread over a whole one, for bodies of
    /// parts count as if they stored none.
    pub seconds: f64,
    pub watts: Vec<f64>,
    pub growing: Vec<Growing>,
}

/// These, each with the heat of its parts while it lasts, and no less than the usual one.
pub fn seldom<'a>(d: &Design, runs: &'a [SimReport]) -> Vec<Once<'a>> {
    let rest = loads(d, runs, false);
    let one = |r: &'a SimReport| {
        let (every, share) = (often(d, r)?.every, r.seconds.min(1.0));
        let load = |part: PartId| {
            let (watts, growing) = most(d, r, part, Of::Whole);
            if share * watts > rest[part].0 { (share * watts, growing.times(share)) } else { rest[part] }
        };
        let (watts, growing) = (0..d.parts.len()).map(load).unzip();
        Some(Once { scenario: &r.scenario, every, seconds: r.seconds.max(1.0), watts, growing })
    };
    runs.iter().filter_map(one).collect()
}

/// Heat of a part that grows as it gets warm, watts at 25 C.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Growing {
    /// Of a current through the channel of a transistor.
    pub channel: f64,
    /// Of a current through copper wire.
    pub wire: f64,
}

impl Growing {
    /// Watts beyond those at 25 C.
    pub(crate) fn more(&self, celsius: f64) -> f64 {
        self.channel * (channel_ohms(celsius) - 1.0) + self.wire * (warmer(celsius) / warmer(25.0) - 1.0)
    }

    fn times(self, share: f64) -> Growing {
        Growing { channel: self.channel * share, wire: self.wire * share }
    }
}

/// What of [`watts`], or of [`lasting_watts`], grows with the temperature: all heat of a coil, of a
/// relay what the current makes in its coil but nothing of its contacts, and of a transistor what its
/// current can make in the resistance of its channel. Only the mean and the largest magnitude of the
/// current are known; their product is no less than its mean square.
/// A transistor that is not driven to the end has its heat set by what surrounds it: that stays.
/// Of a chip that switches a load through its own transistors only the current of its supply is known,
/// which may be that of the load for a part of the time: the largest counts, and no more than all its heat.
pub fn growing(d: &Design, runs: &[SimReport], lasting: bool) -> Vec<Growing> {
    loads(d, runs, lasting).into_iter().map(|x| x.1).collect()
}

/// Of which heat of a part in a scenario one asks.
#[derive(Clone, Copy)]
enum Of {
    /// See [`goes_on`].
    Rest,
    Whole,
    Second,
}

/// Heat of every part, and what of it grows.
fn loads(d: &Design, runs: &[SimReport], lasting: bool) -> Vec<(f64, Growing)> {
    let one = |part: PartId| {
        let larger = |a: (f64, Growing), b: (f64, Growing)| if b.0 > a.0 { b } else { a };
        let usual = runs.iter().filter(|r| often(d, r).is_none()).map(|r| most(d, r, part, Of::Rest));
        let rest = usual.fold(Default::default(), larger);
        let mut out = rest;
        for (r, share) in runs.iter().filter_map(|r| Some((r, share(d, r)?))) {
            let (watts, growing) = most(d, r, part, Of::Whole);
            if watts > rest.0 {
                // Of what it adds the same share grows as of all its heat.
                let (more, grows) = (share * (watts - rest.0), growing.times(share * (watts - rest.0) / watts));
                out = (out.0 + more, Growing { channel: out.1.channel + grows.channel, wire: out.1.wire + grows.wire });
            }
        }
        let seconds = runs.iter().filter(|r| lasting && (often(d, r).is_none() || worse_for_a_while(r, part)));
        seconds.map(|r| most(d, r, part, Of::Second)).fold(out, larger)
    };
    (0..d.parts.len()).map(one).collect()
}

/// All heat that every part makes in one run, and what of it grows.
pub(crate) fn most_of_all(d: &Design, r: &SimReport) -> Vec<(f64, Growing)> {
    (0..d.parts.len()).map(|part| most(d, r, part, Of::Whole)).collect()
}

/// Whether a part has a second in a scenario of several that is clearly worse than the whole of it.
fn worse_for_a_while(r: &SimReport, part: PartId) -> bool {
    let worse = |s: &PartStress| s.second_watts > (1.0 + ALIKE) * s.avg_watts;
    r.seconds > 1.0 && r.nodes.iter().filter_map(|n| n.parts.get(part)).any(worse)
}

/// Heat of a part in the device of a run that has most of it, and what of that grows.
fn most(d: &Design, r: &SimReport, p: PartId, of: Of) -> (f64, Growing) {
    let one = |n: &NodeReport| -> Option<(f64, Growing)> {
        let s = n.parts.get(p)?;
        let (amps, watts) = match of {
            Of::Rest => (s.avg_amps, goes_on(r, n, p)),
            Of::Whole => (s.avg_amps, s.avg_watts),
            Of::Second => (s.second_amps, s.second_watts),
        };
        let elements = &d.parts[p].elements;
        let channels = elements.iter().filter(|e| matches!(e.kind, ElementKind::Nmos | ElementKind::Pmos)).count();
        let growing = match elements.first() {
            Some(e) if e.kind == ElementKind::Inductor => {
                let contacts = elements.iter().any(|e| e.kind == ElementKind::Switch);
                let coil = e.params.get("dcr").map_or(0.0, |ohms| (amps * s.peak_amps).abs() * ohms);
                Growing { wire: if contacts { coil.min(watts) } else { watts }, ..Growing::default() }
            }
            Some(e) if channels == 1 => {
                let ohms = switched_ohms(d, p, e, n, s.peak_amps).unwrap_or(0.0);
                Growing { channel: (amps * s.peak_amps * ohms).min(watts), ..Growing::default() }
            }
            _ => Growing { channel: (s.peak_amps.powi_(2) * inner_ohms(elements)).min(watts), ..Growing::default() },
        };
        Some((watts, growing))
    };
    r.nodes.iter().filter_map(one).fold(Default::default(), |a, b| if b.0 > a.0 { b } else { a })
}

/// Ohms of the transistors with which a chip switches a load, one behind the other. 0 for one that takes volts away
/// and turns them into heat, as a linear regulator does.
fn inner_ohms(elements: &[Element]) -> f64 {
    let regulates = elements.iter().any(|e| matches!(e.kind, ElementKind::Ldo | ElementKind::Nmos | ElementKind::Pmos));
    let switches = elements.iter().filter(|e| e.kind == ElementKind::Switch && !regulates);
    switches.filter_map(|e| e.params.get("ron").copied()).filter(|ohms| *ohms <= SWITCHES_A_LOAD).sum()
}

/// Ohms of a transistor that is on, its source at the end of its swing that a switch at the supply
/// has then. None if it does not carry `amps` as a switch.
fn switched_ohms(d: &Design, p: PartId, e: &Element, n: &NodeReport, amps: f64) -> Option<f64> {
    let fet = Fet::new(e)?;
    let [gate, source] = [1, 2].map(|i| net_of(d, p, &e.nodes[i]).and_then(|net| n.nets.get(net)));
    let (gate, source) = (gate?, source?);
    let volts = if e.kind == ElementKind::Nmos { gate.max_volts - source.max_volts } else { source.max_volts - gate.min_volts };
    (amps > 0.0).then_some(())?;
    Some(fet.on_volts(volts, amps).ok()? / amps)
}

/// The currents of one net, per pin: what it takes out of the net, negative where it
/// feeds it.
pub(crate) type Currents = BTreeMap<PinRef, f64>;

/// What the currents are an average over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Over {
    Scenario,
    Second,
}

/// What flows in a net at one time.
#[derive(Clone, Debug)]
pub(crate) struct Flow {
    pub over: Over,
    pub paths: Paths,
    pub pins: Currents,
}

/// For every net that is made for a current, how much of it the scenarios bring.
pub fn stated(d: &Design, runs: &[SimReport]) -> Vec<StatedCurrent> {
    let nets: Vec<(NetId, f64)> = d.nets.iter().enumerate().filter_map(|(i, n)| Some((i, n.class.amps?))).collect();
    let mut out: Vec<StatedCurrent> = nets.into_iter().map(|(net, amps)| StatedCurrent { net, amps, seen: None }).collect();
    if out.is_empty() {
        return out;
    }
    for r in runs {
        let flows = currents(d, std::iter::once(r));
        for x in &mut out {
            let most = flows.get(&x.net).into_iter().flatten().map(|f| f.pins.values().filter(|a| **a > 0.0).sum::<f64>());
            if let Some(amps) = most.reduce(f64::max).filter(|a| x.seen.as_ref().is_none_or(|(seen, _)| a > seen)) {
                x.seen = Some((amps, r.scenario.clone()));
            }
        }
    }
    out
}

/// Supplies of the outside world that no contact of the board brings to their net, where
/// [`currents`] therefore knows of no way, if they bring more than an ordinary track carries.
pub fn from_nowhere(d: &Design, runs: &[SimReport]) -> Vec<FromNowhere> {
    let flows = currents(d, runs);
    let r = &d.board.rules;
    let nodes = || runs.iter().flat_map(|r| &r.nodes);
    let most = |part: PartId| {
        let usual = nodes().filter_map(|n| n.parts.get(part)).map(|p| p.avg_amps.abs());
        usual.chain(nodes().flat_map(|n| &n.busy).filter_map(|b| b.get(part)).map(|a| a.abs())).fold(0.0, f64::max)
    };
    let mut out = Vec::new();
    for net in (0..d.nets.len()).filter(|n| d.nets[*n].kind == NetKind::Power && !flows.contains_key(n)) {
        let feeds = |x: &(PinRef, &PinDef)| !d.def(x.0.part).on_board() && x.1.kind == PinKind::PowerOut;
        for (pin, _) in d.pins_on(net).filter(feeds).filter(|(r, _)| d.plugged(*r).next().is_none()) {
            let amps = most(pin.part);
            if !stays_cool(d, amps, r.power_track_mm.max(r.track_mm)) {
                out.push(FromNowhere { net, pin, amps });
            }
        }
    }
    out
}

/// The currents of every net that carries any, scenario by scenario and busy second by
/// busy second, the largest first. Those in which every pin takes less than in an earlier one
/// are left out, but no second stands for a scenario: it need not last.
pub(crate) fn currents<'a>(d: &Design, runs: impl IntoIterator<Item = &'a SimReport, IntoIter: Clone>) -> BTreeMap<NetId, Vec<Flow>> {
    let runs = runs.into_iter();
    let through = |c: &Currents| c.values().filter(|a| **a > 0.0).sum::<f64>();
    let mut all: BTreeMap<NetId, Vec<Flow>> = BTreeMap::new();
    let each = |look: &mut dyn FnMut(Over, &[f64])| {
        for n in runs.clone().flat_map(|r| &r.nodes) {
            look(Over::Scenario, &n.parts.iter().map(|s| s.avg_amps).collect::<Vec<_>>());
            n.busy.iter().for_each(|b| look(Over::Second, b));
        }
    };
    each(&mut |over, amps| {
        for (net, (pins, paths)) in balanced(d, amps) {
            all.entry(net).or_default().push(Flow { over, paths, pins });
        }
    });
    // Signals, and supplies of which nobody can tell what feeds them: a motor on a connector may
    // be all there is between one and the other.
    let left: Vec<NetId> = (0..d.nets.len()).filter(|n| d.nets[*n].kind != NetKind::Ground && !all.contains_key(n)).collect();
    each(&mut |over, amps| {
        for &net in &left {
            if let Some((pins, paths)) = switched(d, net, amps) {
                all.entry(net).or_default().push(Flow { over, paths, pins });
            }
        }
    });
    for of_net in all.values_mut() {
        of_net.sort_by(|a, b| through(&b.pins).total_cmp(&through(&a.pins)));
        let mut kept: Vec<Flow> = Vec::new();
        for c in std::mem::take(of_net) {
            let covers = |k: &Flow| {
                let slack = ALIKE * through(&k.pins);
                (k.over == Over::Scenario || c.over == Over::Second)
                    && c.pins.iter().all(|(pin, a)| a.abs() <= k.pins.get(pin).map_or(0.0, |x| x.abs()) + slack)
            };
            if !kept.iter().any(covers) {
                kept.push(c);
            }
        }
        *of_net = kept;
    }
    all
}

/// The pins between which the first element of a part carries what was measured in it. Behind a
/// node of its own the current goes on to the pin where it leaves the part, if there is but one.
fn ends(p: &Part) -> Option<(&Element, [usize; 2])> {
    let sides = |e: &Element| e.kind.ways().first().map(|(a, b)| [e.nodes[*a].clone(), e.nodes[*b].clone()]);
    let first = p.elements.first()?;
    let far = |start: Node| {
        let (mut nodes, mut next) = (vec![start], 0);
        while let Some(n) = nodes.get(next).cloned() {
            next += 1;
            if let Node::Pin(_) = n {
                continue;
            }
            for [a, b] in p.elements[1..].iter().filter_map(sides) {
                for (here, there) in [(&a, &b), (&b, &a)] {
                    if *here == n && !nodes.contains(there) {
                        nodes.push(there.clone());
                    }
                }
            }
        }
        let mut pins = nodes.into_iter().filter_map(|n| if let Node::Pin(i) = n { Some(i) } else { None });
        pins.next().filter(|_| pins.next().is_none())
    };
    let [a, b] = sides(first)?;
    Some((first, [far(a)?, far(b)?]))
}

/// A part between two supplies, and which way its current runs: from the first pin to the
/// second, the other way, or nobody knows yet.
struct Between {
    pins: [PinRef; 2],
    nets: [NetId; 2],
    amps: f64,
    forward: Option<bool>,
    /// What to believe if nothing else tells.
    usual: bool,
    /// A diode carries next to nothing the other way.
    one_way: bool,
}

/// Which way current runs in all of them: to where nothing else feeds a net. Where both ends are fed, out of the one that
/// has got more than the others take, as between a fuse and a transistor in a row. `taken` is what all others take from a net.
fn directed(d: &Design, mut all: Vec<Between>, taken: &[f64]) -> Vec<(PinRef, PinRef, f64)> {
    let from_outside = |net: NetId| d.pins_on(net).any(|(r, p)| !d.def(r.part).on_board() && p.kind == PinKind::PowerOut);
    let passes = |part: PartId| all.iter().any(|b| b.pins[0].part == part);
    let battery = |net: NetId| d.pins_on(net).any(|(r, p)| p.kind == PinKind::PowerOut && !passes(r.part));
    let mut fed: Vec<bool> = (0..d.nets.len()).map(|n| from_outside(n) || battery(n)).collect();
    // Nothing on such a net brings any but these parts, so what comes by one of them has to go on.
    let passed_on: Vec<bool> = fed.iter().map(|fed| !fed).collect();
    loop {
        let mut kept: Vec<f64> = taken.iter().map(|a| -a).collect();
        for b in &all {
            if let Some(forward) = b.forward {
                kept[b.nets[usize::from(forward)]] += b.amps.abs();
                kept[b.nets[usize::from(!forward)]] -= b.amps.abs();
            }
        }
        let overfull = |b: &Between| {
            let full = |net: NetId| passed_on[net] && kept[net] > ALIKE * b.amps.abs();
            let sides = b.nets.map(full);
            (b.forward.is_none() && !b.one_way && b.amps != 0.0 && sides[0] != sides[1]).then_some(sides[0])
        };
        for b in &all {
            if let Some(forward) = b.forward {
                fed[b.nets[usize::from(forward)]] = true;
            }
        }
        let open = |b: &&mut Between| b.forward.is_none();
        match all.iter_mut().filter(open).find(|b| fed[b.nets[0]] != fed[b.nets[1]]) {
            Some(b) => b.forward = Some(fed[b.nets[0]]),
            None => match all.iter().enumerate().find_map(|(i, b)| Some((i, overfull(b)?))) {
                Some((i, forward)) => all[i].forward = Some(forward),
                None => match all.iter_mut().find(|b| b.forward.is_none()) {
                    Some(b) => b.forward = Some(b.usual),
                    None => break,
                },
            },
        }
    }
    let way = |b: Between| if b.forward == Some(false) { (b.pins[1], b.pins[0], b.amps) } else { (b.pins[0], b.pins[1], b.amps) };
    all.into_iter().map(way).collect()
}

/// Whether the current of a part goes on from this pin to the minus of a cell or of a supply with two wires, over other parts and through the
/// wires beside the board, without touching a supply or ground on the way.
fn leads_to_a_minus(d: &Design, from: PinRef, amps: &impl Fn(PartId) -> f64) -> bool {
    let is_source = |part: PartId| {
        let def = d.def(part);
        def.pins.iter().any(|p| p.kind == PinKind::PowerOut) && (def.class == PartClass::Battery || !def.on_board() && def.pins.len() == 2)
    };
    let least = 0.5 * amps(from.part).abs();
    let (mut nets, mut seen, mut next) = (Vec::new(), BTreeSet::from([from.part]), 0);
    let open = |nets: &mut Vec<NetId>, r: PinRef| {
        let net = d.parts[r.part].pins[r.pin].filter(|n| d.nets[*n].kind == NetKind::Signal);
        nets.extend(net.filter(|n| !nets.contains(n)));
    };
    open(&mut nets, from);
    while let Some(net) = nets.get(next).copied() {
        next += 1;
        for (r, pin) in d.pins_on(net) {
            if is_source(r.part) {
                if matches!(pin.kind, PinKind::Passive | PinKind::Ground) {
                    return true;
                }
            } else if (!d.def(r.part).on_board() || amps(r.part).abs() >= least) && seen.insert(r.part) {
                joined(&d.parts[r.part], r.pin).into_iter().for_each(|pin| open(&mut nets, PinRef { part: r.part, pin }));
            }
        }
    }
    false
}

/// The other pins to which current may go on inside a part from one of them.
fn joined(p: &Part, pin: usize) -> Vec<usize> {
    let ways = || p.elements.iter().flat_map(|e| e.kind.ways().iter().map(|(a, b)| [&e.nodes[*a], &e.nodes[*b]]));
    let (start, mut nodes, mut next) = (Node::Pin(pin), vec![Node::Pin(pin)], 0);
    while let Some(here) = nodes.get(next).cloned() {
        next += 1;
        for [a, b] in ways() {
            for (from, to) in [(a, b), (b, a)] {
                if *from == here && !nodes.contains(to) {
                    nodes.push(to.clone());
                }
            }
        }
    }
    nodes.into_iter().filter(|n| *n != start).filter_map(|n| if let Node::Pin(i) = n { Some(i) } else { None }).collect()
}

/// Whether nobody measured what this pin of a part off the board takes or brings: a model in C draws it, or several
/// elements meet there, of which only the first is measured.
fn hides(d: &Design, at: PinRef) -> bool {
    let (part, def) = (&d.parts[at.part], d.def(at.part));
    let here = |e: &&Element| e.nodes.contains(&Node::Pin(at.pin));
    match &def.behavior {
        Some(b) => b.supply != Some(at.pin),
        None => part.elements.iter().filter(here).count() != 1 || part.elements.first().filter(here).is_none(),
    }
}

/// The currents of a net add up to zero: what the parts take comes from the
/// regulator that makes it or from the socket it enters the board by, and goes back
/// there. What hangs on a cable takes its share through the contact that it is plugged into, or
/// through those of all connectors if the source does not say. If more was measured to come than the parts on the board
/// take, the rest leaves by the cables of which nobody knows what they carry, and by these comes what nothing on the
/// board brings. Nets that nothing feeds are left out.
fn balanced(d: &Design, amps: &[f64]) -> BTreeMap<NetId, (Currents, Paths)> {
    let amps = |part: PartId| amps.get(part).copied().unwrap_or(0.0);
    let rail = |pin: PinRef| d.parts[pin.part].pins[pin.pin].filter(|&n| d.nets[n].kind != NetKind::Signal);
    let mut nets: BTreeMap<NetId, Currents> = BTreeMap::new();
    let mut add = |pin: PinRef, amps: f64| {
        if let Some(net) = rail(pin).filter(|_| amps != 0.0) {
            *nets.entry(net).or_default().entry(pin).or_default() += amps;
        }
    };

    // They come last, when all that they feed is known.
    let mut between: Vec<Between> = Vec::new();
    // Pins through which a net without a name may feed a supply, and whether current
    // runs no other way.
    let mut inlets: Vec<(PinRef, f64, bool)> = Vec::new();
    // Pins on ground behind which the minus of a cell lies.
    let mut minuses: Vec<PinRef> = Vec::new();
    let feeds = |part: PartId| !d.def(part).on_board() && d.def(part).pins.iter().any(|p| p.kind == PinKind::PowerOut);
    for (part, p) in d.parts.iter().enumerate().filter(|(part, _)| !feeds(*part)) {
        let def = d.def(part);
        let pin = |pin: usize| PinRef { part, pin };
        let supply = def.behavior.as_ref().and_then(|b| b.supply);
        let mut ends = ends(p);
        if let Some(supply) = supply {
            // A switch or a limiter with a model of its own takes for itself next to nothing of
            // what it passes on.
            let carries = |i: usize| matches!(def.pins[i].kind, PinKind::Passive | PinKind::PowerIn | PinKind::PowerOut);
            ends = ends.filter(|(_, [a, b])| (*a == supply || *b == supply) && carries(*a) && carries(*b));
            if ends.is_none() {
                add(pin(supply), amps(part));
                let grounds: Vec<usize> =
                    (0..def.pins.len()).filter(|&i| def.pins[i].kind == PinKind::Ground && p.pins[i].is_some()).collect();
                for &g in &grounds {
                    add(pin(g), -amps(part) / grounds.len() as f64);
                }
                continue;
            }
        }
        let Some((e, [a, b])) = ends else { continue };
        let volts = |n: NetId| if d.nets[n].kind == NetKind::Ground { 0.0 } else { d.nets[n].volts.unwrap_or(0.0) };
        let mut ends_here = |end: usize, at: PinRef, net: NetId| {
            // Whether current enters the net there: always, never, or either way.
            let enters = match e.kind {
                ElementKind::Pmos | ElementKind::Pnp => Some(end == 0),
                ElementKind::Nmos | ElementKind::Npn | ElementKind::Diode => Some(end == 1),
                _ => None,
            };
            if enters != Some(false) && def.on_board() {
                inlets.push((at, amps(part), enters.is_some()));
            }
            let is_ground = d.nets[net].kind == NetKind::Ground;
            let far = PinRef { part, pin: if at.pin == a { b } else { a } };
            if is_ground && def.on_board() && amps(part) != 0.0 && leads_to_a_minus(d, far, &amps) {
                minuses.push(at);
            }
            add(at, if is_ground { -amps(part) } else { amps(part) });
        };
        match (rail(pin(a)), rail(pin(b))) {
            (Some(x), Some(y)) => {
                let makes = [a, b].map(|i| def.pins[i].kind == PinKind::PowerOut);
                let forward = match volts(x).total_cmp(&volts(y)) {
                    // Out of a regulator, and from the higher one to the lower.
                    _ if e.kind == ElementKind::Ldo => Some(true),
                    Ordering::Greater => Some(true),
                    Ordering::Less => Some(false),
                    Ordering::Equal if makes[0] != makes[1] => Some(makes[1]),
                    Ordering::Equal if supply.is_some() => Some(supply == Some(a)),
                    Ordering::Equal => None,
                };
                between.push(Between {
                    pins: [pin(a), pin(b)],
                    nets: [x, y],
                    amps: amps(part),
                    forward,
                    usual: !matches!(e.kind, ElementKind::Pmos | ElementKind::Pnp),
                    one_way: e.kind == ElementKind::Diode,
                });
            }
            (Some(n), None) => ends_here(0, pin(a), n),
            (None, Some(n)) => ends_here(1, pin(b), n),
            (None, None) => {}
        }
    }
    let taken: Vec<f64> = (0..d.nets.len()).map(|n| nets.get(&n).map_or(0.0, |pins| pins.values().sum())).collect();
    for (from, to, amps) in directed(d, between, &taken) {
        for (pin, amps) in [(from, amps), (to, -amps)] {
            if let Some(net) = rail(pin).filter(|_| amps != 0.0) {
                *nets.entry(net).or_default().entry(pin).or_default() += amps;
            }
        }
    }

    // A socket through which the outside world feeds a supply also takes back
    // what comes through ground.
    let fed_from_outside = |net: NetId| d.pins_on(net).any(|(r, p)| !d.def(r.part).on_board() && p.kind == PinKind::PowerOut);
    let feeders =
        || (0..d.parts.len()).filter(|p| feeds(*p)).flat_map(|p| (0..d.def(p).pins.len()).map(move |pin| PinRef { part: p, pin }));
    // Of a feed whose place the source does not say, any connector on its net may be the one.
    let vague = |net: NetId| {
        let made = |r: &PinRef| d.def(r.part).pins[r.pin].kind == PinKind::PowerOut && d.parts[r.part].pins[r.pin] == Some(net);
        feeders().filter(made).any(|r| d.plugged(r).next().is_none())
    };
    let plugged: BTreeSet<PartId> = feeders().flat_map(|r| d.plugged(r)).map(|r| r.part).collect();
    let socket = |part: PartId| {
        let on_feed = d.parts[part]
            .pins
            .iter()
            .flatten()
            .any(|&n| d.nets[n].kind == NetKind::Power && fed_from_outside(n) && (vague(n) || plugged.contains(&part)));
        d.def(part).class == PartClass::Connector && on_feed
    };
    let mut out = BTreeMap::new();
    // Ground comes last: what leaves by a cable comes back there.
    let (grounds, supplies): (Vec<_>, Vec<_>) = nets.into_iter().partition(|(net, _)| d.nets[*net].kind == NetKind::Ground);
    let mut returns: Currents = BTreeMap::new();
    // What the outside world brings into the supplies through sockets with a contact on ground has to go back there.
    let mut brought_in = 0.0;
    for (net, mut pins) in supplies.into_iter().chain(grounds) {
        for (r, amps) in returns.iter().filter(|(r, _)| d.parts[r.part].pins[r.pin] == Some(net)) {
            *pins.entry(*r).or_default() += amps;
        }
        let mut doors: Vec<PinRef> = d.pins_on(net).map(|(r, _)| r).filter(|r| socket(r.part)).collect();
        // The contacts of the cable, not the shell around them.
        let contact = |r: &PinRef| d.def(r.part).ports.iter().any(|p| p.roles.iter().any(|(_, pin)| *pin == r.pin));
        if doors.iter().any(contact) {
            doors.retain(contact);
        }
        // A feed whose contact is named comes in there and not beside it. One without a name does not come by the
        // contact of a load, if there is another.
        let fed_here = || feeders().filter(|r| d.parts[r.part].pins[r.pin] == Some(net));
        // What feeds the board and touches no ground takes nothing back there: a cell whose minus hangs behind a shunt.
        let is_ground = d.nets[net].kind == NetKind::Ground;
        if is_ground && fed_here().next().is_none() {
            doors.clear();
        }
        let here = |r: PinRef| d.plugged(r).filter(|x| d.parts[x.part].pins[x.pin] == Some(net));
        let better: BTreeSet<PinRef> = if fed_here().all(|r| here(r).next().is_some()) {
            fed_here().flat_map(here).collect()
        } else {
            let hangs = |r: PinRef| !d.def(r.part).on_board() && !feeds(r.part);
            let loaded: BTreeSet<PinRef> = d.pins_on(net).map(|(r, _)| r).filter(|r| hangs(*r)).flat_map(here).collect();
            doors.iter().filter(|r| !loaded.contains(r)).copied().collect()
        };
        if doors.iter().any(|r| better.contains(r)) {
            doors.retain(|r| better.contains(r));
        }
        let mut paths = Paths::Fed;
        let mut outside = 0.0;
        for (p, amps) in pins.clone().into_iter().filter(|(p, _)| !d.def(p.part).on_board()) {
            pins.remove(&p);
            let there: Vec<PinRef> = d.plugged(p).filter(|r| d.parts[r.part].pins[r.pin] == Some(net)).collect();
            if there.is_empty() {
                outside += amps;
            }
            // What hangs on the socket that also feeds the board takes nothing through its copper.
            for r in there.iter().filter(|r| !doors.contains(r)) {
                *pins.entry(*r).or_default() += amps / there.len() as f64;
            }
        }
        let connector = |r: &PinRef| d.def(r.part).class == PartClass::Connector && !doors.iter().any(|door| door.part == r.part);
        let contacts: Vec<PinRef> = d.pins_on(net).map(|(r, _)| r).filter(connector).collect();
        if outside != 0.0 && !contacts.is_empty() {
            contacts.iter().for_each(|c| *pins.entry(*c).or_default() += outside / contacts.len() as f64);
            // Which of two connectors it hangs on is not written.
            if contacts.iter().any(|c| c.part != contacts[0].part) {
                paths = Paths::Assumed;
            }
        }
        // What a regulator delivers is measured, what the parts take is added up;
        // the regulator closes the gap.
        // Contacts of what hangs there and may take or bring more than was measured in it.
        let hides = |r: &PinRef| !d.def(r.part).on_board() && !feeds(r.part) && hides(d, *r);
        let hidden: Vec<PinRef> = d.pins_on(net).map(|(r, _)| r).filter(|r| d.nets[net].kind == NetKind::Power && hides(r)).collect();
        let mut ways: BTreeSet<PinRef> = BTreeSet::new();
        for r in &hidden {
            let there: Vec<PinRef> = d.plugged(*r).filter(|r| d.parts[r.part].pins[r.pin] == Some(net)).collect();
            ways.extend(if there.is_empty() { contacts.clone() } else { there });
        }
        let guessed = ways.iter().any(|w| Some(w.part) != ways.first().map(|f| f.part));
        // A cell with a shunt or a transistor in its minus takes back there what it gives, so that ground feeds it, or is filled, and
        // then it is the other way round. Whichever leaves more of the sockets as they have to be is right.
        let (minuses, others): (Currents, Currents) =
            pins.iter().filter(|(p, _)| is_ground && !doors.contains(p)).partition(|(p, _)| minuses.contains(p));
        let (behind, rest): (f64, f64) = (minuses.values().sum(), others.values().sum());
        let gives = (rest - behind + brought_in).abs() < (rest + behind + brought_in).abs();
        if gives {
            pins.extend(minuses.iter().map(|(p, a)| (*p, -a)));
        }
        let fed = !doors.is_empty();
        // Where nothing else feeds the board, what is known to come into ground leaves there.
        let is_whole = gives && doors.is_empty() && -rest >= 0.5 * -behind;
        let mut doors = if is_whole {
            minuses.keys().copied().collect()
        } else if doors.is_empty() {
            pins.iter().filter(|(_, a)| **a < 0.0).map(|(p, _)| *p).collect()
        } else {
            doors
        };
        let mut brought: f64 = if fed { 0.0 } else { doors.iter().map(|p| -pins[p]).sum() };
        // Neither: it comes through a switch or a diode from a net that is no supply by
        // name. All that the others take passes there, so no pin carries more, and what was measured
        // there has to be enough for it: a divider that measures the net feeds nobody.
        if doors.is_empty() && d.nets[net].kind == NetKind::Power {
            let here = || inlets.iter().filter(|(p, a, _)| *a > 0.0 && d.parts[p.part].pins[p.pin] == Some(net));
            let most = here().map(|x| x.1).fold(0.0, f64::max);
            let taken: f64 = pins.values().sum();
            if here().map(|x| x.1).sum::<f64>() >= 0.5 * taken {
                // A load in series with a resistor may carry the same.
                let strong = here().filter(|x| x.1 > 0.5 * most);
                let door = strong.max_by(|a, b| a.2.cmp(&b.2).then(a.1.total_cmp(&b.1)));
                doors.extend(door.map(|x| x.0));
                brought = door.map_or(0.0, |x| x.1);
            }
            if doors.is_empty() && !fed_from_outside(net) {
                doors.extend(&ways);
                paths = if guessed { Paths::Assumed } else { paths };
            }
        }
        let by_cable = !fed && !doors.is_empty() && doors.iter().all(|p| ways.contains(p));
        ways.retain(|w| !doors.contains(w));
        // Beside the contact by which so much leaves, it comes back.
        let mut back = |w: &PinRef, amps: f64| {
            let ground = |i: &usize| d.parts[w.part].pins[*i].is_some_and(|n| d.nets[n].kind == NetKind::Ground);
            let all: Vec<usize> = (0..d.parts[w.part].pins.len()).filter(ground).collect();
            all.iter().for_each(|&pin| *returns.entry(PinRef { part: w.part, pin }).or_default() -= amps / all.len() as f64);
        };
        let taken: f64 = pins.iter().filter(|(p, _)| !doors.contains(p)).map(|(_, a)| a).sum();
        // More than the parts here take fills a cell, if one hangs there.
        let fills =
            fed && fed_here().any(|r| d.def(r.part).class == PartClass::Battery && d.def(r.part).pins[r.pin].kind == PinKind::PowerOut);
        if !ways.is_empty() && !fills && brought - taken > ALIKE * brought {
            let each = (brought - taken) / ways.len() as f64;
            for w in &ways {
                *pins.entry(*w).or_default() += each;
                back(w, each);
            }
            paths = if guessed { Paths::Assumed } else { paths };
        }
        if doors.is_empty() || is_ground && !is_whole && !doors.iter().any(|p| socket(p.part)) {
            continue;
        }
        let rest: f64 = pins.iter().filter(|(p, _)| !doors.contains(p)).map(|(_, a)| a).sum();
        if by_cable {
            doors.iter().for_each(|w| back(w, -rest / doors.len() as f64));
        }
        for p in &doors {
            pins.insert(*p, -rest / doors.len() as f64);
        }
        let returns_here = |p: &&PinRef| d.parts[p.part].pins.iter().flatten().any(|n| d.nets[*n].kind == NetKind::Ground);
        if fed && !is_ground {
            brought_in += rest * doors.iter().filter(returns_here).count() as f64 / doors.len() as f64;
        }
        out.insert(net, (pins, paths));
    }
    out
}

/// What a run tells about a pin of a net that is no supply.
enum Known {
    /// The magnitude of its average.
    Amps(f64),
    /// Too little to matter where others carry much.
    Hardly,
    Nothing,
}

fn known(d: &Design, at: PinRef, amps: &[f64]) -> Known {
    // The current of a part beside the board is known at the two pins between which it was measured.
    let hangs: Vec<PinRef> = d.hanging(at).collect();
    let measured = |r: &PinRef| ends(&d.parts[r.part]).is_some_and(|(_, pins)| pins.contains(&r.pin));
    if !hangs.is_empty() && hangs.iter().all(measured) {
        return Known::Amps(hangs.iter().map(|r| amps.get(r.part).copied().unwrap_or(0.0).abs()).sum());
    }
    let (part, def) = (&d.parts[at.part], d.def(at.part));
    let kind = def.pins[at.pin].kind;
    let of_part = Known::Amps(amps.get(at.part).copied().unwrap_or(0.0).abs());
    if def.behavior.as_ref().and_then(|b| b.supply) == Some(at.pin) {
        return of_part;
    }
    if kind.is_digital() || kind == PinKind::Analog {
        return Known::Hardly;
    }
    let here = Node::Pin(at.pin);
    match part.elements.first().and_then(|e| Some((e.kind, e.nodes.iter().position(|n| *n == here)?))) {
        // What a capacitor takes it gives back.
        Some((ElementKind::Capacitor, _) | (ElementKind::Nmos | ElementKind::Pmos | ElementKind::Npn | ElementKind::Pnp, 1)) => {
            Known::Hardly
        }
        Some(_) => of_part,
        None => Known::Nothing,
    }
}

/// The transistors of a leg of a bridge on this net, which take turns: those that feed it from a
/// supply and those that lead away from it, none where one of the kinds is missing. Both are never on at
/// once, and what hangs there keeps its current meanwhile, so it carries what all of them carry.
fn taking_turns(d: &Design, net: NetId) -> Vec<PinRef> {
    let channel = |r: &PinRef| {
        let e = d.parts[r.part].elements.first()?;
        let (drain, source) = (e.nodes.first()?, e.nodes.get(2)?);
        let here = Node::Pin(r.pin);
        let far = if *drain == here { source } else { drain };
        // Fed from above: through the source of an n-channel transistor, the drain of a p-channel one.
        let upper = match e.kind {
            ElementKind::Nmos => *source == here,
            ElementKind::Pmos => *drain == here,
            _ => return None,
        };
        let to = net_of(d, r.part, far).filter(|to| *to != net && (*source == here || *drain == here))?;
        (upper == (d.nets[to].kind == NetKind::Power)).then_some(upper)
    };
    let all: Vec<(PinRef, bool)> = d.pins_on(net).filter_map(|(r, _)| Some((r, channel(&r)?))).collect();
    let both = all.iter().any(|x| x.1) && all.iter().any(|x| !x.1);
    if both { all.into_iter().map(|x| x.0).collect() } else { Vec::new() }
}

/// What flows in a net that is no supply by name: a transistor's drain with a motor on it, what
/// lies behind a fuse. The pin known to carry most feeds the others here, whichever way it
/// really goes. What it carries and no other is known to must leave through the pins of which
/// nothing is known, a connector's for instance. If there is one of these, that is certain, and
/// it is no less than what is said here. How it divides among several is a guess. Of a bridge, see
/// [`taking_turns`].
fn switched(d: &Design, net: NetId, amps: &[f64]) -> Option<(Currents, Paths)> {
    // Whatever is soldered or plugged on from outside, and has no contact for that, hangs in a hole.
    let outside = d.nets[net].pins.iter().any(|r| d.def(r.part).off_board);
    let contact = d.nets[net].pins.iter().any(|r| d.def(r.part).class == PartClass::Connector);
    let hole = |r: &PinRef| d.footprint(r.part).pads.iter().any(|p| p.drill.is_some());
    let wired = |r: &PinRef| {
        let plugged = d.hanging(*r).next().is_some();
        d.def(r.part).class != PartClass::TestPoint || plugged || (outside && !contact && hole(r))
    };
    let real = |r: &PinRef| d.def(r.part).on_board() && wired(r);
    let mut pins: Vec<(PinRef, Known)> = d.pins_on(net).map(|(r, _)| r).filter(real).map(|r| (r, known(d, r, amps))).collect();
    let size = |k: &Known| if let Known::Amps(a) = k { *a } else { 0.0 };
    let turns = taking_turns(d, net);
    let outlets: Vec<PinRef> = pins.iter().filter(|(_, k)| matches!(k, Known::Nothing)).map(|(r, _)| *r).collect();
    if !turns.is_empty() && !outlets.is_empty() {
        let mut out: Currents = pins.iter().filter(|(r, _)| turns.contains(r)).map(|(r, k)| (*r, -size(k))).collect();
        // What else is known to take some, such as a resistor that damps the edges, may come back from there.
        let all = -out.values().sum::<f64>();
        if all <= 0.0 {
            return None;
        }
        outlets.iter().for_each(|r| *out.entry(*r).or_default() += all / outlets.len() as f64);
        return Some((out, if outlets.len() == 1 { Paths::Through } else { Paths::Assumed }));
    }
    let most = (0..pins.len()).max_by(|a, b| size(&pins[*a].1).total_cmp(&size(&pins[*b].1)))?;
    let (from, found) = pins.remove(most);
    let all = size(&found);
    if all <= 0.0 || pins.is_empty() {
        return None;
    }
    if pins.iter().all(|(_, k)| matches!(k, Known::Hardly)) {
        pins.iter_mut().for_each(|(_, k)| *k = Known::Nothing);
    }
    let said: f64 = pins.iter().map(|(_, k)| size(k)).sum();
    let open = pins.iter().filter(|(_, k)| matches!(k, Known::Nothing)).count();
    // The others take far less than one brings, or bring far less than it takes: nobody can tell where
    // the rest goes, and it is no more than a guess that any of them carries it.
    if open == 0 && said < 0.5 * all {
        return None;
    }
    // More than there is: some of them bring current, too, and nobody knows which.
    let scale = if said > all || (open == 0 && said > 0.0) { all / said } else { 1.0 };
    let rest = (all - said * scale) / open.max(1) as f64;
    let share = |k: &Known| if matches!(k, Known::Nothing) { rest } else { size(k) * scale };
    let mut out: Currents = pins.iter().map(|(r, k)| (*r, share(k))).filter(|(_, a)| *a > 0.0).collect();
    if out.is_empty() {
        return None;
    }
    out.insert(from, -all);
    let adds_up = if open == 0 { (said - all).abs() <= ALIKE * all } else { open == 1 && said <= all };
    Some((out, if pins.len() == 1 || adds_up { Paths::Through } else { Paths::Assumed }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Package, Project, compile};

    fn sample() -> Design {
        let c = compile(&Project::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel").as_ref()).unwrap());
        c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
    }

    fn one(d: &Design, amps: &[(&str, f64)]) -> SimReport {
        let mut parts = vec![PartStress::default(); d.parts.len()];
        for (path, a) in amps {
            parts[d.part_by_path(path).unwrap()] = PartStress { avg_amps: *a, avg_watts: a * 2.0, ..PartStress::default() };
        }
        SimReport {
            scenario: "boot".into(),
            fidelity: Fidelity::Exact,
            passed: true,
            seconds: 1.0,
            host_seconds: 0.0,
            checks: Vec::new(),
            nodes: vec![NodeReport { parts, ..NodeReport::default() }],
        }
    }

    fn averages(r: &SimReport) -> Vec<f64> {
        r.nodes[0].parts.iter().map(|s| s.avg_amps).collect()
    }

    #[test]
    fn everything_comes_from_the_socket_and_returns() {
        let d = sample();
        let nets =
            balanced(&d, &averages(&one(&d, &[("mcu", 5e-3), ("oled", 8e-3), ("usb.ldo", 14e-3), ("rtop", 34e-6), ("rbot", 34e-6)])));
        for (net, (pins, _)) in &nets {
            let sum: f64 = pins.values().sum();
            assert!(sum.abs() < 1e-12, "{} {sum}", d.nets[*net].name);
        }
        let all: BTreeMap<String, f64> = nets.into_values().flat_map(|n| n.0).map(|(p, a)| (d.pin_path(p), a)).collect();
        let near = |pin: &str, a: f64| assert!((all[pin] - a).abs() < 1e-9, "{pin} {all:?}");
        near("mcu.VDD", 5e-3);
        near("oled.VCC", 8e-3);
        near("oled.GND", -8e-3);
        near("usb.ldo.VIN", 14e-3);
        // Balanced against what is taken, not against what was measured in it.
        near("usb.ldo.VOUT", -13e-3);
        near("rbot.B", -34e-6);
        near("usb.j.VBUS", -14.034e-3);
        near("usb.j.GND", 13.034e-3);
        assert!(!all.contains_key("usb.j.SHELL") && !all.contains_key("link.P4"), "{all:?}");
    }

    #[test]
    fn scenarios_stay_apart() {
        let d = sample();
        let runs = [
            one(&d, &[("mcu", 5e-3), ("oled", 8e-3), ("usb.ldo", 13e-3)]),
            one(&d, &[("mcu", 3e-3), ("oled", 12e-3), ("usb.ldo", 15e-3)]),
            // Hardly more than in the first at one pin, less at the other.
            one(&d, &[("mcu", 5.1e-3), ("oled", 1e-3), ("usb.ldo", 6.1e-3)]),
        ];
        let all = currents(&d, &runs);
        let of = |net: &str| -> Vec<Vec<f64>> {
            all[&d.net_by_name(net).unwrap()].iter().map(|c| c.pins.values().filter(|a| **a > 0.0).copied().collect()).collect()
        };
        let mut both = of("V3V3");
        both.iter_mut().for_each(|c| c.sort_by(f64::total_cmp));
        assert_eq!(both, [[3e-3, 12e-3], [5e-3, 8e-3]]);
        // The regulator is all there is on it.
        assert_eq!(of("VBUS"), [[15e-3]]);
        assert_eq!(watts(&d, &runs)[d.part_by_path("oled").unwrap()], 24e-3);
    }

    /// A supply behind a switch whose other side is no supply by name: the copper that
    /// carries the most must not be the one nobody looks at.
    #[test]
    fn a_supply_behind_a_nameless_net() {
        let behind = |link: &str| {
            let mut p = Project::detached();
            let source = format!(
                "use power/usb-c-3v3, transistor/ao3400a, transistor/ao3401a, diode/smf5v0a, led/ws2812b, passive\n\
                 device T {{\n net VBUS 5V\n net V3V3 3.3V\n net VLED 4.3V\n net GND ground\n\
                 usb: UsbPower\n usb.vbus -- VBUS\n usb.v3v3 -- V3V3\n usb.gnd -- GND\n\
                 a: Ws2812b\n a.VDD -- VLED\n a.VSS -- GND\n\
                 tvs: Smf5v0a\n tvs.K -- VLED\n tvs.A -- GND\n\
                 {link}\n board {{ size 50mm x 38mm }}\n}}\n"
            );
            p.overlay.insert("hw/main.nhl".into(), source);
            let c = compile(&p);
            let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
            let amps = [("a", 36e-3), ("tvs", 1e-9), ("one", 36.5e-3), ("two", 36.5e-3)];
            let nets = balanced(&d, &averages(&one(&d, &amps)));
            let of = &nets.get(&d.net_by_name("VLED").unwrap()).unwrap_or_else(|| panic!("nothing about VLED behind {link}")).0;
            let feeds: Vec<String> = of.iter().filter(|(_, a)| **a < 0.0).map(|(p, _)| d.pin_path(*p)).collect();
            assert!(of.values().sum::<f64>().abs() < 1e-12);
            assert!(of.values().any(|a| (a - 36e-3).abs() < 1e-9), "{of:?}");
            feeds
        };
        let switch = "one: Smf5v0a\n two: Ao3401a\n two.G -- GND\n one.A -- VBUS\n one.K -- two.S";
        assert_eq!(behind(&format!("{switch}\n two.D -- VLED")), ["two.D"]);
        assert_eq!(behind("one: Res(22)\n two: Smf5v0a\n one.A -- VBUS\n one.B -- two.A\n two.K -- VLED"), ["two.K"]);
        assert_eq!(behind("one: Smf5v0a\n two: Res(22)\n one.A -- VBUS\n one.K -- two.A\n two.B -- VLED"), ["two.B"]);
    }

    /// Supply and load of one connector, at contacts of their own: what the load takes comes in by the one and leaves by the other.
    /// Where the source does not say by which connector the supply comes, it is not the one that the load hangs on.
    #[test]
    fn a_load_beside_the_supply() {
        let of = |wires: &str| {
            let mut p = Project::detached();
            let source = format!(
                "use connector/jst-xh, world/bench-supply, world/bench-load, passive\n\
                 device T {{\n net VIN 12V\n net GND ground\n plug: Xh4\n plug.P1 -- VIN\n plug.P2 -- GND\n plug.P3 -- VIN\n plug.P4 -- GND\n\
                 out: Xh2\n out.P1 -- VIN\n out.P2 -- GND\n VIN -- own: Res(10) -- GND\n\
                 harness {{ power: BenchSupply\n load: BenchLoad\n {wires} }}\n board {{ size 50mm x 38mm }}\n}}\n"
            );
            p.overlay.insert("hw/main.nhl".into(), source);
            let c = compile(&p);
            let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
            let nets = balanced(&d, &averages(&one(&d, &[("own", 1.2), ("load", 10.0)])));
            let connector = |p: &PinRef| d.def(p.part).class == PartClass::Connector;
            let all = nets.values().flat_map(|x| x.0.iter()).filter(|(p, a)| connector(p) && a.abs() > 1e-9);
            let mut all: Vec<(String, f64)> = all.map(|(p, a)| (d.pin_path(*p), (a * 1e6).round() / 1e6)).collect();
            all.sort_by(|a, b| a.0.cmp(&b.0));
            all
        };
        let said = |x: &[(&str, f64)]| x.iter().map(|(p, a)| (p.to_string(), *a)).collect::<Vec<_>>();
        let beside = of("power.P -- plug.P1\n power.N -- plug.P2\n load.P -- plug.P3\n load.N -- plug.P4");
        assert_eq!(beside, said(&[("plug.P1", -11.2), ("plug.P2", 11.2), ("plug.P3", 10.0), ("plug.P4", -10.0)]));
        let unsaid = of("power.P -- VIN\n power.N -- GND\n load.P -- out.P1\n load.N -- out.P2");
        let half = 5.6;
        let plug = [("plug.P1", -half), ("plug.P2", half), ("plug.P3", -half), ("plug.P4", half)];
        assert_eq!(unsaid, said(&[&[("out.P1", 10.0), ("out.P2", -10.0)], &plug[..]].concat()));
        // On the same contact it takes nothing through the board.
        let same = of("power.P -- plug.P1\n power.N -- plug.P2\n load.P -- plug.P1\n load.N -- plug.P2");
        assert_eq!(same, said(&[("plug.P1", -1.2), ("plug.P2", 1.2)]));
    }

    /// A cell at one end of a row and its charger at the other: what one part of the row carries the other does, too, whoever feeds
    /// whom. Kirchhoff says so of every net that nothing else hangs on.
    #[test]
    fn a_row_between_two_feeds() {
        let between = |row: &str, own: &str, amps: f64| {
            let mut p = Project::detached();
            let source = format!(
                "use battery/cells, battery/tp4056, connector/jst-ph, connector/usb-c, fuse/0451, transistor/ao3401a, world/usb-host, passive\n\
                 device T {{\n net VBUS 5V\n net CELL 4.2V\n net FUSED 4.2V\n net BAT 4.2V\n net GND ground\n\
                 cell: Lp503035\n j: PhSide2\n j.P1 -- CELL\n j.P2 -- GND\n cell.PLUS -- j.P1\n cell.MINUS -- j.P2\n\
                 usb: UsbC\n usb.VBUS -- VBUS\n usb.GND -- GND\n usb.SHELL -- GND\n\
                 usb.CC1 -- r1: Res(5.1k) -- GND\n usb.CC2 -- r2: Res(5.1k) -- GND\n\
                 charger: Tp4056\n charger.VCC -- VBUS\n charger.GND -- GND\n charger.EP -- GND\n charger.CE -- VBUS\n charger.TEMP -- GND\n\
                 charger.PROG -- r3: Res(1.2k) -- GND\n charger.BAT -- BAT\n\
                 guard: Ao3401a\n guard.G -- GND\n {row}\n BAT -- load: Res(10) -- GND\n {own}\n\
                 harness {{ host: UsbHost\n host.VBUS -- VBUS\n host.GND -- GND }}\n board {{ size 50mm x 38mm }}\n}}\n"
            );
            p.overlay.insert("hw/main.nhl".into(), source);
            let c = compile(&p);
            let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
            let all = [("fuse", 2.2), ("guard", 2.2 - amps), ("load", 2.2 - amps), ("own", amps)];
            let known: Vec<(&str, f64)> = all.into_iter().filter(|(path, _)| d.part_by_path(path).is_some()).collect();
            let nets = balanced(&d, &averages(&one(&d, &known)));
            let of = &nets[&d.net_by_name("FUSED").unwrap()].0;
            assert!(of.values().sum::<f64>().abs() < 1e-12, "{of:?}");
            of.values().map(|a| a.max(0.0)).sum::<f64>()
        };
        for fuse in ["CELL -- fuse: Fuse2410(amps: 3A) -- FUSED", "FUSED -- fuse: Fuse2410(amps: 3A) -- CELL"] {
            for guard in ["guard.D -- FUSED\n guard.S -- BAT", "guard.S -- FUSED\n guard.D -- BAT"] {
                assert_eq!(between(&format!("{fuse}\n {guard}"), "", 0.0), 2.2, "{fuse}, {guard}");
                // What takes some of it in between.
                assert_eq!(between(&format!("{fuse}\n {guard}"), "FUSED -- own: Res(10) -- GND", 0.4), 2.2, "{fuse}, {guard}");
            }
        }
    }

    /// A divider that measures a supply is no way into it, though it leads to a net without a name
    /// and nothing else on the board does: the bench holds its clips on the copper itself.
    #[test]
    fn a_divider_feeds_nothing() {
        let mut p = Project::detached();
        let source = "use led/ws2812b, passive, world/bench-supply\n\
                      device T {\n net VLED 4.3V\n net GND ground\n a: Ws2812b\n a.VDD -- VLED\n a.VSS -- GND\n\
                      VLED -- top: Res(47k) -- more: Res(10k) -- low: Res(5.1k) -- GND\n\
                      harness { s: BenchSupply; s.P -- VLED; s.N -- GND }\n board { size 50mm x 38mm }\n}\n";
        p.overlay.insert("hw/main.nhl".into(), source.into());
        let c = compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let amps = [("s", 36.07e-3), ("a", 36e-3), ("top", 69e-6), ("more", 69e-6), ("low", 69e-6)];
        let all = currents(&d, &[one(&d, &amps)]);
        let top = PinRef { part: d.part_by_path("top").unwrap(), pin: 0 };
        let flows = &all.get(&d.net_by_name("VLED").unwrap()).map(|x| &x[..]).unwrap_or_default();
        assert!(flows.iter().all(|f| f.pins.get(&top).is_none_or(|a| a.abs() < 1e-3)), "{flows:?}");
        // So little needs no word, but nobody would look at the copper of ten amperes.
        assert_eq!(from_nowhere(&d, &[one(&d, &amps)]), []);
        let much = [("s", 10.0), ("a", 9.9), ("top", 69e-6), ("more", 69e-6), ("low", 69e-6)];
        let report = PhysicsReport { from_nowhere: from_nowhere(&d, &[one(&d, &much)]), ..PhysicsReport::default() };
        let told: Vec<_> = crate::findings(&d, &report).0.into_iter().map(|f| (f.code, f.severity, f.message)).collect();
        let text = "s.P feeds VLED with up to 10A and touches no contact of the board: where it comes in nobody can tell, so P002 and \
                    P003 have not judged VLED";
        assert_eq!(told, [("P014".into(), Severity::Warning, text.into())]);
    }

    /// A strip of lamps at the end of a cable: all of its current passes the contacts of the
    /// connector, and whatever switches it lets it through in one direction only.
    #[test]
    fn what_hangs_on_a_cable() {
        let limiter = "package \"1.0.0\"
            part Limiter {
                class regulator
                pin 1 OUT power-out
                pin 2 GND ground
                pin 3 IN power-in
                model { nmos pass IN OUT OUT vto -0.2 kp 30 }
                behavior \"limiter.c\" { symbol limiter; supply IN on 2.3V off 2.2V }
                footprint \"X\" {
                    pad 1 rect 1mm x 1mm at -2mm 0mm
                    pad 2 rect 1mm x 1mm at 0mm 0mm
                    pad 3 rect 1mm x 1mm at 2mm 0mm
                }
            }";
        let look = |plus: &str, wiring: &str| {
            let mut p = Project::detached();
            let files = [("package.nhl", limiter), ("limiter.c", "")].map(|(name, text)| (name.to_string(), text.as_bytes().into()));
            p.registry.insert(Package { path: "power/limiter".into(), files: files.into() });
            let source = format!(
                "use power/usb-c-3v3, transistor/ao3400a, transistor/ao3401a, connector/header, world/usb-host, power/limiter
                part Strip {{
                    class harness
                    pin 1 PLUS passive
                    pin 2 MINUS passive
                    model {{ resistor r PLUS m ohms 2; capacitor c PLUS MINUS farads 5n; switch wire m a closed 1; diode led a MINUS is 1e-20 n 2.5 }}
                }}
                device T {{
                    net VBUS 5V
                    net V3V3 3.3V
                    net VOUT 5V
                    net GND ground
                    usb: UsbPower
                    usb.vbus -- VBUS
                    usb.v3v3 -- V3V3
                    usb.gnd -- GND
                    out: Header4
                    harness {{
                        host: UsbHost
                        host.cable -- usb.cable
                        strip: Strip
                        strip.PLUS -- {plus}
                        strip.MINUS -- out.P2
                    }}
                    {wiring}
                    board {{ size 50mm x 38mm }}
                }}"
            );
            p.overlay.insert("hw/main.nhl".into(), source);
            let c = compile(&p);
            let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
            let amps = [("q", 0.85), ("strip", 0.85)];
            let there: Vec<(&str, f64)> = amps.into_iter().filter(|(p, _)| d.part_by_path(p).is_some()).collect();
            let mut all = Vec::new();
            for (net, (pins, paths)) in balanced(&d, &averages(&one(&d, &there))) {
                assert!(pins.values().sum::<f64>().abs() < 1e-12, "{pins:?}");
                assert_eq!(paths == Paths::Assumed, plus == "VOUT" && d.nets[net].name == "VOUT");
                all.extend(pins.into_iter().map(|(p, a)| format!("{} {}: {a}", d.nets[net].name, d.pin_path(p))));
            }
            all.sort();
            all
        };
        let usb = ["GND usb.j.GND: 0.85", "VBUS usb.j.VBUS: -0.85"];
        for (wiring, wanted) in [
            (
                "q: Ao3401a; q.S -- VBUS; q.D -- VOUT; q.G -- GND; out.P1 -- VOUT; out.P2 -- GND",
                vec!["GND out.P2: -0.85", "VBUS q.S: 0.85", "VOUT out.P1: 0.85", "VOUT q.D: -0.85"],
            ),
            // Turned round, it keeps a wrong polarity out.
            (
                "q: Ao3401a; q.D -- VBUS; q.S -- VOUT; q.G -- GND; out.P1 -- VOUT; out.P2 -- GND",
                vec!["GND out.P2: -0.85", "VBUS q.D: 0.85", "VOUT out.P1: 0.85", "VOUT q.S: -0.85"],
            ),
            (
                "q: Ao3400a; q.D -- VOUT; q.S -- GND; q.G -- V3V3; out.P1 -- VBUS; out.P2 -- VOUT",
                vec!["GND q.S: -0.85", "VBUS out.P1: 0.85", "VOUT out.P2: -0.85", "VOUT q.D: 0.85"],
            ),
            (
                "q: Limiter; q.IN -- VBUS; q.OUT -- VOUT; q.GND -- GND; out.P1 -- VOUT; out.P2 -- GND",
                vec!["GND out.P2: -0.85", "VBUS q.IN: 0.85", "VOUT out.P1: 0.85", "VOUT q.OUT: -0.85"],
            ),
            (
                "q: Ao3401a; q.S -- VBUS; q.D -- VOUT; q.G -- GND; out.P1 -- VOUT; out.P2 -- GND; more: Header4; more.P1 -- VOUT",
                vec!["GND out.P2: -0.85", "VBUS q.S: 0.85", "VOUT out.P1: 0.85", "VOUT q.D: -0.85"],
            ),
            // At another connector than the feed, on the same net.
            ("out.P1 -- VBUS; out.P2 -- GND", vec!["GND out.P2: -0.85", "VBUS out.P1: 0.85"]),
        ] {
            let mut wanted = [wanted, usb.to_vec()].concat();
            wanted.sort();
            assert_eq!(look("out.P1", wiring), wanted, "{wiring}");
        }
        // Which of the two it hangs on is not said.
        let wiring = "q: Ao3401a; q.S -- VBUS; q.D -- VOUT; q.G -- GND; out.P1 -- VOUT; out.P2 -- GND; more: Header4; more.P1 -- VOUT";
        let mut wanted =
            [vec!["GND out.P2: -0.85", "VBUS q.S: 0.85", "VOUT more.P1: 0.425", "VOUT out.P1: 0.425", "VOUT q.D: -0.85"], usb.to_vec()]
                .concat();
        wanted.sort();
        assert_eq!(look("VOUT", wiring), wanted);
    }

    /// What was measured to come and nobody on the board takes leaves by the cables whose load was not measured: that of
    /// a servo with a model in C, that of a switch in a cable. Another box feeds this one the same way.
    /// The leg of a thermistor hangs in a hole of the net that carries the current of a cell. Its own current is known.
    #[test]
    fn a_leg_in_the_minus_of_a_cell() {
        let mut p = Project::detached();
        p.registry.add_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../registry").as_ref());
        let hole = |name: &str, pins: &str| {
            format!(
                "part {name} {{ class test-point\nbrief \"holes\"\npin 1 A passive\npin 2 B passive\nfootprint \"{name}\" {{ {pins} }}\nbody 9mm x 1mm x 0.1mm leads 2mm }}\n"
            )
        };
        let pads = "pad 1 tht circle 3mm x 3mm at -3mm 0mm drill 1.7mm\npad 2 tht circle 3mm x 3mm at 3mm 0mm drill 1.7mm";
        let source = format!(
            "use passive, passive/shunt, battery/cells
            {}{}part Ntc {{ class sensor\noff-board\nbrief \"legs\"\npin 1 A passive\npin 2 B passive\nthrough A B\nmodel {{ resistor r A B ohms 10kohm }}
                source {{ maker \"X\"; mpn \"Y\"; supplier \"Z\"; price 0.25USD; as-of \"2026-12-27\" }}\nbody 4mm x 4mm x 2mm }}
            device Leg {{
                net GND ground; net BM; net BP 4V; net WARM
                wires: Wires; wires.A -- BP; wires.B -- BM
                legs: Legs; legs.A -- WARM; legs.B -- BM; BP -- r: Res(10k) -- WARM
                shunt: Shunt2m; shunt.A -- BM; shunt.B -- GND
                cell: Inr18650P30b; cell.PLUS -- wires.A; cell.MINUS -- wires.B
                ntc: Ntc; ntc.A -- legs.A; ntc.B -- legs.B
                board {{ size 50mm x 50mm }}
            }}",
            hole("Wires", pads),
            hole("Legs", pads)
        );
        p.overlay.insert("hw/main.nhl".into(), source);
        let c = compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let flows = currents(&d, &[one(&d, &[("cell", 8.0), ("shunt", 8.0), ("ntc", 3e-4), ("r", 3e-4)])]);
        let flow = &flows[&d.net_by_name("BM").unwrap()][0];
        let at = |path: &str, pin: usize| flow.pins.get(&PinRef { part: d.part_by_path(path).unwrap(), pin }).copied().unwrap_or(0.0).abs();
        assert!((at("wires", 1) - 8.0).abs() < 1e-3 && at("legs", 1) < 1e-3 && flow.paths == Paths::Through, "{flow:?}");
    }

    /// Between the minus of a cell and ground lie a shunt and a transistor. A run tells no direction, only how much.
    #[test]
    fn a_cell_behind_a_shunt_in_its_minus() {
        let board = |port: &str, harness: &str| {
            let mut p = Project::detached();
            p.registry.add_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../registry").as_ref());
            let source = format!(
                "use passive, passive/shunt, connector/usb-c, connector/screw-terminal, battery/cells, transistor/ao3400a, world/bench-load, world/bench-supply
                device Minus {{
                    net GND ground; net BM; net CM; net BP 4V; net VBUS 5V
                    wires: Screw2; wires.P1 -- BP; wires.P2 -- CM
                    out: Screw2; out.P1 -- BP; out.P2 -- GND
                    q: Ao3400a; q.D -- CM; q.S -- BM; q.G -- BP
                    shunt: Shunt2m; shunt.A -- BM; shunt.B -- GND
                    {port}
                    cell: Inr18650P30b; cell.PLUS -- wires.P1; cell.MINUS -- wires.P2
                    harness {{
                        load: BenchLoad; load.P -- out.P1; load.N -- out.P2
                        {harness} }}
                    board {{ size 50mm x 50mm }}
                }}"
            );
            p.overlay.insert("hw/main.nhl".into(), source);
            let c = compile(&p);
            c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
        };
        let ground = |d: &Design, amps: &[(&str, f64)]| -> BTreeMap<String, f64> {
            let all = balanced(d, &averages(&one(d, amps)));
            all.get(&d.ground).into_iter().flat_map(|n| &n.0).map(|(p, a)| (d.pin_path(*p), *a)).collect()
        };
        let near = |all: &BTreeMap<String, f64>, pin: &str, a: f64| {
            assert!((all.get(pin).copied().unwrap_or(0.0) - a).abs() < 1e-3, "{pin} {a}: {all:?}");
        };
        let d = board(
            "usb: UsbC5V; usb.VBUS -- VBUS -- r: PowerRes(10ohm) -- BP; usb.GND -- GND; usb.SHELL -- GND
             usb.CC1 -- r1: Res(5.1k) -- GND; usb.CC2 -- r2: Res(5.1k) -- GND",
            "port: BenchSupply; port.P -- usb.VBUS; port.N -- usb.GND",
        );
        // The load takes 8 A out of the cell, and they come back through ground and the shunt: next to nothing passes the socket.
        let away = ground(&d, &[("cell", 8.0), ("q", 8.0), ("shunt", 8.0), ("load", 8.0)]);
        [("out.P2", -8.0), ("shunt.B", 8.0), ("usb.GND", 0.0)].iter().for_each(|(pin, a)| near(&away, pin, *a));
        // The socket fills the cell and feeds the load beside it: what has gone through the cell comes into ground by the shunt.
        let filled = ground(&d, &[("cell", 1.0), ("q", 1.0), ("shunt", 1.0), ("load", 0.5), ("r", 1.5), ("port", 1.5)]);
        [("out.P2", -0.5), ("shunt.B", -1.0), ("usb.GND", 1.5)].iter().for_each(|(pin, a)| near(&filled, pin, *a));
        // Without a socket nobody looked at this ground at all.
        let alone = ground(&board("", ""), &[("cell", 8.0), ("q", 8.0), ("shunt", 8.0), ("load", 8.0)]);
        [("out.P2", -8.0), ("shunt.B", 8.0)].iter().for_each(|(pin, a)| near(&alone, pin, *a));
    }

    #[test]
    fn more_comes_than_the_board_takes() {
        let mut grounds = Vec::new();
        let mut look = |wiring: &str, amps: &[(&str, f64)]| {
            let mut p = Project::detached();
            let servo = "package \"1.0.0\"
                part Servo {
                    class servo
                    off-board
                    pin 1 VCC power-in
                    pin 2 GND ground
                    model { capacitor input VCC GND farads 10uF }
                    behavior \"servo.c\" { symbol servo }
                    source { maker \"X\"; mpn \"Y\"; supplier \"Z\"; price 1USD; as-of \"2026-12-24\" }
                }";
            let files = [("package.nhl", servo), ("servo.c", "")].map(|(name, text)| (name.to_string(), text.as_bytes().into()));
            p.registry.insert(Package { path: "servo/any".into(), files: files.into() });
            let source = format!(
                "use connector/header, passive, passive/shunt, servo/any
                part Supply {{ class harness; pin 1 P power-out; pin 2 N ground; model {{ supply s P N volts 5V ohms 10mohm }} }}
                part Cable {{ class harness; pin 1 A passive; pin 2 B passive
                    model {{ capacitor c A B farads 1nF; switch s A B closed 1 }} }}
                device T {{
                    net VOUT 5V; net GND ground; net FUSED 5V
                    j: Header4; j.P1 -- FUSED; j.P2 -- GND
                    FUSED -- shunt: Shunt2m -- VOUT
                    VOUT -- lamp: Res(1k) -- GND
                    one: Header4; one.P1 -- VOUT; one.P2 -- GND
                    two: Header4; two.P1 -- VOUT; two.P2 -- GND
                    harness {{ supply: Supply; supply.P -- j.P1; supply.N -- j.P2 }}
                    {wiring}
                    board {{ size 50mm x 38mm }}
                }}"
            );
            p.overlay.insert("hw/main.nhl".into(), source);
            let c = compile(&p);
            let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
            let all = balanced(&d, &averages(&one(&d, amps)));
            if let Some((pins, _)) = all.get(&d.net_by_name("GND").unwrap()) {
                grounds.push(
                    ["j.P2", "one.P2", "two.P2"].map(|name| pins.iter().find(|(p, _)| d.pin_path(**p) == name).map_or(0.0, |x| *x.1)),
                );
            }
            let (pins, paths) = &all[&d.net_by_name("VOUT").unwrap()];
            assert!(pins.values().sum::<f64>().abs() < 1e-12, "{pins:?}");
            let at = |name: &str| pins.iter().find(|(p, _)| d.pin_path(**p) == name).map_or(0.0, |x| *x.1);
            (["shunt.B", "lamp.A", "one.P1", "two.P1"].map(at), *paths == Paths::Assumed)
        };
        let amps = [("shunt", 9.0), ("lamp", 1.0)];
        let servo = "lift: Servo; lift.VCC -- VOUT; lift.GND -- GND";
        assert_eq!(look(servo, &amps), ([-9.0, 1.0, 4.0, 4.0], true));
        let short = "harness { cable: Cable; cable.A -- two.P1; cable.B -- two.P2 }";
        assert_eq!(look(short, &amps), ([-9.0, 1.0, 0.0, 8.0], false));
        // Nothing comes through the shunt: the other end of the cable feeds this box.
        assert_eq!(look(short, &[("lamp", 1.0)]), ([0.0, 1.0, 0.0, -1.0], false));
        // Nothing hangs there: it is no matter of the connectors that the shunt was said to carry more.
        assert_eq!(look("", &amps), ([-1.0, 1.0, 0.0, 0.0], false));
        assert_eq!(grounds, [[9.0, -4.0, -4.0], [9.0, 0.0, -8.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]]);
    }

    /// The drain of a transistor goes to two connectors, a load hangs on one of them.
    #[test]
    fn a_load_at_one_of_two_connectors() {
        let look = |to: &str| {
            let mut p = Project::detached();
            let source = format!(
                "use transistor/ao3400a, connector/header
                part Lamp {{ class harness; pin 1 PLUS passive; pin 2 MINUS passive; model {{ resistor r PLUS MINUS ohms 2 }} }}
                device T {{
                    net VBUS 5V; net GND ground; net G; net X
                    q: Ao3400a; q.S -- GND; q.G -- G; q.D -- X
                    one: Header4; one.P1 -- X; one.P2 -- VBUS; one.P3 -- G; one.P4 -- GND
                    two: Header4; two.P1 -- X
                    harness {{ lamp: Lamp; lamp.PLUS -- VBUS; lamp.MINUS -- {to} }}
                    board {{ size 50mm x 38mm }}
                }}"
            );
            p.overlay.insert("hw/main.nhl".into(), source);
            let c = compile(&p);
            let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
            let run = one(&d, &[("q", 2.0), ("lamp", 2.0)]);
            let amps: Vec<f64> = run.nodes[0].parts.iter().map(|s| s.avg_amps).collect();
            let (pins, paths) = switched(&d, d.net_by_name("X").unwrap(), &amps).unwrap();
            let at = |name: &str| pins.iter().find(|(p, _)| d.pin_path(**p) == name).map_or(0.0, |x| x.1.abs());
            ([at("one.P1"), at("two.P1"), at("q.D")], paths == Paths::Assumed)
        };
        assert_eq!(look("two.P1"), ([0.0, 2.0, 2.0], false));
        assert_eq!(look("X"), ([1.0, 1.0, 2.0], true));
    }

    /// A leg of a bridge with a motor on a contact: the winding keeps its current while the two
    /// transistors take turns, so all of both goes out there.
    #[test]
    fn a_motor_on_a_bridge() {
        let look = |upper: &str, low: &str, end: &str| {
            let mut p = Project::detached();
            // A hole for a wire is no contact, but what is soldered to it takes the current.
            let free = if end == "one.P1" { "one.P1 -- X; " } else { "" };
            // One of the harness, or one that is bought and wired. A pad without a hole takes no wire.
            let (class, bought, place) = match end {
                "bought" => ("motor; off-board", "source { maker \"X\"; mpn \"Y\"; supplier \"Z\"; price 1USD; as-of \"2026-12-24\" }", ""),
                _ => ("harness", "", "harness"),
            };
            let (open, close) = if place.is_empty() { ("", "") } else { ("{", "}") };
            let end = if end == "bought" { "pad.P" } else { end };
            let source = format!(
                "use transistor/ao3400a, transistor/ao3401a, connector/header, passive
                part Pad {{ class test-point; pin 1 P passive; footprint \"X\" {{ pad 1 tht circle 4mm x 4mm at 0mm 0mm drill 2mm }}; body 2mm x 2mm x 5mm leads 3mm }}
                part Winding {{ class {class}; pin 1 A passive; pin 2 B passive; pin 3 C passive; model {{ inductor l A s henries 1mH; inductor k s B henries 1mH; inductor j s C henries 1mH }}
                    {bought} }}
                device T {{
                    net VBUS 5V; net GND ground; net G; net K; net X; net LOW
                    {upper}
                    lower: Ao3400a; lower.D -- X; lower.S -- {low}; lower.G -- K
                    LOW -- shunt: Res(100) -- GND
                    pad: Pad; pad.P -- X; bed: TestPoint; bed.P -- X
                    {place} {open} m: Winding; m.A -- {end}; m.B -- one.P4; m.C -- one.P2 {close}
                    one: Header4; {free}one.P2 -- VBUS; one.P3 -- G; one.P4 -- GND
                    board {{ size 50mm x 38mm }}
                }}"
            );
            p.overlay.insert("hw/main.nhl".into(), source);
            let c = compile(&p);
            let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
            let amps = averages(&one(&d, &[("upper", 3.0), ("lower", 1.5)]));
            let (pins, paths) = switched(&d, d.net_by_name("X").unwrap(), &amps).unwrap();
            assert!(pins.values().sum::<f64>().abs() < 1e-12 && paths == Paths::Through, "{pins:?}");
            pins.iter().find(|(p, _)| d.pin_path(**p) == end).map_or(0.0, |x| x.1.abs())
        };
        let nmos = "upper: Ao3400a; upper.D -- VBUS; upper.S -- X; upper.G -- G";
        let pmos = "upper: Ao3401a; upper.S -- VBUS; upper.D -- X; upper.G -- G";
        for upper in [nmos, pmos] {
            for end in ["one.P1", "pad.P", "bought"] {
                assert_eq!([look(upper, "GND", end), look(upper, "LOW", end)], [4.5, 4.5], "{upper} {end}");
            }
        }
    }

    /// Capacitors take 0.09 J through a transistor when the supply comes, and the scenario ends after 0.1 s: that is no 0.9 W.
    /// What the same transistor turns into heat until the end is.
    #[test]
    fn a_start_does_not_go_on() {
        let d = sample();
        let mcu = d.part_by_path("mcu").unwrap();
        let look = |seconds: f64, average: f64, end: f64| {
            let mut r = one(&d, &[]);
            r.seconds = seconds;
            r.nodes[0].parts[mcu].avg_watts = average;
            let mut watts = vec![0.0; d.parts.len()];
            watts[mcu] = end;
            r.nodes[0].end = Some(End { seconds: seconds / 2.0, watts, ..End::default() });
            super::watts(&d, &[r])[mcu]
        };
        let same = |seen: f64, expected: f64| assert!((seen - expected).abs() < 1e-12, "{seen} for {expected}");
        same(look(0.1, 0.9, 0.0), 0.09);
        same(look(0.1, 0.9, 0.2), 0.2);
        same(look(0.3, 2.0, 2.0), 2.0);
        same(look(2.0, 0.9, 0.0), 0.9);
        // It got more towards its end: the average of the scenario stays what counts.
        same(look(0.3, 1.0, 1.8), 1.0);
    }

    #[test]
    fn nothing_runs_nothing_flows() {
        let d = sample();
        assert!(currents(&d, &[]).is_empty() && currents(&d, &[one(&d, &[])]).is_empty());
        assert_eq!(watts(&d, &[]), vec![0.0; d.parts.len()]);
    }
}
