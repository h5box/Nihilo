//! What signals do, as the runs have shown it.

use nihilo_ir::bus::i2c_rise_limit;
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;

/// Simulated edges are timed from 30 to 70 % of the swing; the whole of a straight
/// one takes this many times as long.
const WHOLE_EDGE: f64 = 2.5;
/// The usual edge of an output at 3.3 V, for signals of which none was timed. It takes
/// longer where a capacitor has to be charged.
const USUAL_EDGE: f64 = 5e-9;
/// Simulated outputs are mere resistances, and contacts close at once. The
/// transistors of real outputs need at least this long, contacts are not much faster.
const FASTEST_EDGE: f64 = 2.5e-9;
/// Output resistance of a driver that does not say.
pub(crate) const USUAL_OHMS: f64 = 25.0;
/// Serial lines are silent most of the time. While they talk they make at least
/// this many edges per second.
const TALKING: f64 = 1e4;
/// Runs in which a supply sinks below this share of its voltage say nothing about
/// levels and edges: they sink with it.
const STEADY: f64 = 0.9;

/// From the slowest edges and worst levels of the runs: a report for every signal
/// that switched and has a receiver whose thresholds are known.
pub fn edges(d: &Design, runs: &[SimReport]) -> Vec<EdgeReport> {
    (0..d.nets.len()).filter(|&n| d.nets[n].kind == NetKind::Signal).filter_map(|n| edge(d, runs, n)).collect()
}

fn edge(d: &Design, runs: &[SimReport], net: NetId) -> Option<EdgeReport> {
    let (_, vih) = strictest(d, net, true)?;
    let (_, vil) = strictest(d, net, false)?;
    let switched: Vec<&NodeReport> = nodes(runs).filter(|n| n.nets.get(net).is_some_and(|s| s.edges > 0)).collect();
    let supplies = d.supplies_of(net);
    let steady = |n: &&NodeReport| {
        let sinks = |(s, stress): (&NetId, &NetStress)| {
            stress.settled_at.is_some() && stress.settled_min_volts < STEADY * d.nets[*s].volts.unwrap_or(0.0)
        };
        !supplies.iter().filter_map(|s| Some((s, n.nets.get(*s)?))).any(sinks)
    };
    let mut quiet: Vec<&NodeReport> = switched.iter().copied().filter(steady).collect();
    if quiet.is_empty() {
        quiet = switched;
    }
    let each = |of: fn(&NetStress) -> f64| quiet.iter().map(move |n| of(&n.nets[net]));
    // A level that the net never leaves again is its highest or lowest voltage. Without that, a gate that wakes up below its supply gave
    // for 47 ns the 1.7 V that it had itself, which is no high of a net that stays low.
    let middle = (vih + vil) / 2.0;
    let high = |s: &NetStress| s.lowest_high.or((s.final_volts > middle).then_some(s.max_volts));
    let low = |s: &NetStress| s.highest_low.or((s.final_volts < middle).then_some(s.min_volts));
    // Zero is an edge that no run has shown.
    let real = |seconds: f64| if seconds > 0.0 { seconds.max(FASTEST_EDGE / WHOLE_EDGE) } else { 0.0 };
    Some(EdgeReport {
        net,
        rise_seconds: each(|s| s.rise_seconds).reduce(f64::max).map(real)?,
        fall_seconds: each(|s| s.fall_seconds).reduce(f64::max).map(real)?,
        limit_seconds: bus_of(d, net).filter(|b| b.interface == Interface::I2c).and_then(|b| b.hertz).map(i2c_rise_limit),
        high_margin_volts: quiet.iter().filter_map(|n| high(&n.nets[net])).reduce(f64::min).map(|v| v - vih),
        low_margin_volts: quiet.iter().filter_map(|n| low(&n.nets[net])).reduce(f64::max).map(|v| vil - v),
        swings: quiet.iter().map(|n| n.nets[net].swings).max().unwrap_or(0),
    })
}

fn receivers(d: &Design, net: NetId) -> impl Iterator<Item = PinRef> {
    d.pins_on(net).filter(|(r, p)| p.kind.has_input() && listens(d, *r) && !guards(d, *r, p)).map(|x| x.0)
}

/// Whether the threshold of an input lies above its own supply: it opens when there is too much, and no signal gets there.
fn guards(d: &Design, r: PinRef, pin: &PinDef) -> bool {
    let supply = d.supply_net(r).and_then(|net| d.nets[net].volts);
    matches!((pin.vih, supply), (Some(vih), Some(volts)) if volts > 0.0 && vih.at(volts) > volts)
}

/// The receiver that asks for the highest high level, or for the lowest low one, and
/// what it asks for at its nominal supply, V.
pub(crate) fn strictest(d: &Design, net: NetId, high: bool) -> Option<(PinRef, f64)> {
    let asks = |r: PinRef| {
        let pin = &d.def(r.part).pins[r.pin];
        Some((r, if high { pin.vih } else { pin.vil }?.at(volts(d, r)?)))
    };
    let stricter = |a: (PinRef, f64), b: (PinRef, f64)| if (b.1 > a.1) == high && a.1 != b.1 { b } else { a };
    receivers(d, net).filter_map(asks).reduce(stricter)
}

/// The output with the most resistance of those that drive a net, if there are
/// several, and its ohms.
pub(crate) fn weakest(d: &Design, net: NetId) -> Option<(PinRef, f64)> {
    let ohms = |r: PinRef| (r, d.def(r.part).pins[r.pin].drive_ohms.unwrap_or(USUAL_OHMS));
    let all: Vec<(PinRef, f64)> = d.pins_on(net).filter(|(r, _)| talks(d, *r)).map(|(r, _)| ohms(r)).collect();
    all.iter().copied().reduce(|a, b| if b.1 > a.1 { b } else { a }).filter(|_| all.len() > 1)
}

fn nodes(runs: &[SimReport]) -> impl Iterator<Item = &NodeReport> {
    runs.iter().flat_map(|r| &r.nodes)
}

fn bus_of(d: &Design, net: NetId) -> Option<&Bus> {
    d.buses.iter().find(|b| b.nets.iter().any(|(_, n)| *n == net))
}

/// Nominal voltage at which a pin works.
fn volts(d: &Design, r: PinRef) -> Option<f64> {
    match d.supply_net(r) {
        Some(net) => d.nets[net].volts,
        // Thresholds that do not depend on a supply.
        None => Some(0.0),
    }
}

/// The role that the firmware gives to a pin of the microcontroller.
fn role(d: &Design, r: PinRef) -> Option<(Interface, &str)> {
    let mut all = d.functions.iter().filter(|f| f.part == r.part);
    all.find_map(|f| f.pins.iter().find(|(_, pin)| *pin == r.pin).map(|(role, _)| (f.interface, role.as_str())))
}

fn flow(d: &Design, r: PinRef) -> Option<Flow> {
    role(d, r).and_then(|(i, role)| i.flow(role))
}

fn listens(d: &Design, r: PinRef) -> bool {
    !matches!(flow(d, r), Some(Flow::Drives | Flow::Analog))
}

fn talks(d: &Design, r: PinRef) -> bool {
    let kind = d.def(r.part).pins[r.pin].kind;
    kind.is_digital() && kind != PinKind::Input && !matches!(flow(d, r), Some(Flow::Reads | Flow::Analog))
}

/// A signal as a source of radiation: the worst of what the runs have shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Signal {
    pub net: NetId,
    /// From its lowest to its highest level.
    pub volts: f64,
    /// Largest current of its loads; what charges pins and tracks comes on top.
    pub amps: f64,
    /// Transitions per second.
    pub edges: f64,
    /// Seconds of the fastest transition.
    pub ramp: f64,
}

/// Every signal net that switches. The runs count the edges of nets with an input;
/// a net without one follows its neighbour behind a resistor or the gate of its
/// transistor.
pub(crate) fn signals(d: &Design, runs: &[SimReport]) -> Vec<Signal> {
    let links = links(d);
    let (bursts, ohms) = (bursts(d, &links), source_ohms(d));
    let untimed = |net: NetId| USUAL_EDGE.hypot_(lag(d, net, if ohms[net].is_finite() { ohms[net] } else { USUAL_OHMS }));
    let mut found: Vec<Option<Signal>> = (0..d.nets.len()).map(|net| counted(d, runs, net, bursts[net], untimed(net))).collect();
    for _ in 0..d.nets.len() {
        let known = found.clone();
        for l in links.iter().filter(|l| known[l.to].is_none()) {
            let (seen, amps) = strongest(d, runs, l.to);
            let volts = known[l.from].map_or(0.0, |s| seen.min(l.swing(d, &s, ohms[l.from])));
            if let Some(from) = known[l.from].filter(|_| volts > 0.0) {
                found[l.to] = Some(Signal { net: l.to, volts, amps, edges: from.edges, ramp: from.ramp.hypot_(lag(d, l.to, l.ohms)) });
            }
        }
        if found == known {
            break;
        }
    }
    found.into_iter().flatten().collect()
}

/// From 10 to 90 % of an edge that comes to a net through a resistor.
fn lag(d: &Design, net: NetId, ohms: f64) -> f64 {
    2.2 * ohms * farads(d, net)
}

/// Edges per second on every net while the serial line or bus behind it is busy, 0
/// for nets that have none. Resistors and transistors pass them on.
fn bursts(d: &Design, links: &[Link]) -> Vec<f64> {
    let own = |net: NetId| {
        let busy = |r: PinRef| role(d, r).is_some_and(|(i, _)| i.is_serial());
        let clock = bus_of(d, net).and_then(|b| b.hertz).unwrap_or(0.0);
        if d.pins_on(net).any(|(r, _)| busy(r)) { TALKING.max(2.0 * clock) } else { 0.0 }
    };
    let mut out: Vec<f64> = (0..d.nets.len()).map(own).collect();
    for _ in 0..d.nets.len() {
        let before = out.clone();
        links.iter().for_each(|l| out[l.to] = out[l.to].max(before[l.from]));
        if out == before {
            break;
        }
    }
    out
}

fn counted(d: &Design, runs: &[SimReport], net: NetId, burst: f64, untimed: f64) -> Option<Signal> {
    if d.nets[net].kind != NetKind::Signal {
        return None;
    }
    let (mut edges, mut ramp) = (0.0f64, f64::INFINITY);
    for r in runs.iter().filter(|r| r.seconds > 0.0) {
        for s in r.nodes.iter().filter_map(|n| n.nets.get(net)).filter(|s| s.edges > 0) {
            edges = edges.max(s.edges as f64 / r.seconds);
            let timed = [s.rise_seconds, s.fall_seconds].into_iter().filter(|t| *t > 0.0);
            ramp = ramp.min(timed.fold(f64::INFINITY, f64::min) * WHOLE_EDGE);
        }
    }
    if edges == 0.0 {
        return None;
    }
    edges = edges.max(burst);
    let (volts, amps) = strongest(d, runs, net);
    Some(Signal { net, volts, amps, edges, ramp: if ramp.is_finite() { ramp.max(FASTEST_EDGE) } else { untimed } })
}

/// Largest swing of a net and the largest current that lasted a microsecond.
fn strongest(d: &Design, runs: &[SimReport], net: NetId) -> (f64, f64) {
    let (mut volts, mut amps) = (0.0f64, 0.0f64);
    for n in nodes(runs) {
        volts = volts.max(n.nets.get(net).map_or(0.0, |s| s.max_volts - s.min_volts));
        let driven = n.pins.iter().filter(|p| d.parts[p.pin.part].pins[p.pin.pin] == Some(net));
        let through = d.pins_on(net).filter(|(r, _)| carries(d, *r)).filter_map(|(r, _)| n.parts.get(r.part)).map(|p| p.peak_amps);
        amps = driven.map(|p| p.drive_amps).chain(through).fold(amps, f64::max);
    }
    (volts, amps)
}

/// Whether the current measured in a part is that of this pin.
fn carries(d: &Design, r: PinRef) -> bool {
    let Some(e) = d.parts[r.part].elements.first() else { return false };
    let at = |i: usize| e.nodes.get(i) == Some(&Node::Pin(r.pin));
    match e.kind {
        ElementKind::Ldo | ElementKind::Supply | ElementKind::Load => false,
        kind => kind.ways().first().is_some_and(|(a, b)| at(*a) || at(*b)),
    }
}

struct Link {
    from: NetId,
    to: NetId,
    ohms: f64,
    /// All that comes through is what a driver can push, not what the supply of a transistor gives.
    passive: bool,
}

impl Link {
    /// How far a capacitor behind this can move from one edge of the signal to the next, V. That it was
    /// charged once, as the rail of a clamp is, is no signal.
    fn swing(&self, d: &Design, from: &Signal, source_ohms: f64) -> f64 {
        let ohms = self.ohms + if source_ohms.is_finite() { source_ohms } else { USUAL_OHMS };
        let farads = farads(d, self.to);
        if !self.passive || farads == 0.0 { f64::INFINITY } else { from.volts / ohms / (from.edges * farads) }
    }
}

/// Ways on which a signal gets from one net to another.
fn links(d: &Design) -> Vec<Link> {
    let mut out = Vec::new();
    for (_, part) in d.real_parts() {
        for e in &part.elements {
            let signal = |i: usize| match e.nodes.get(i) {
                Some(Node::Pin(p)) => part.pins[*p].filter(|n| d.nets[*n].kind == NetKind::Signal),
                _ => None,
            };
            let mut link = |from: usize, to: usize, ohms: f64| {
                let passive = matches!(e.kind, ElementKind::Resistor | ElementKind::Diode);
                if let (Some(from), Some(to)) = (signal(from), signal(to)) {
                    out.push(Link { from, to, ohms, passive });
                }
            };
            let param = |name: &str| e.params.get(name).copied().unwrap_or(0.0);
            match e.kind {
                ElementKind::Resistor => [(0, 1), (1, 0)].into_iter().for_each(|(a, b)| link(a, b, param("ohms"))),
                ElementKind::Inductor | ElementKind::Diode => [(0, 1), (1, 0)].into_iter().for_each(|(a, b)| link(a, b, 0.0)),
                ElementKind::Nmos | ElementKind::Pmos => [(1, 0), (1, 2)].into_iter().for_each(|(a, b)| link(a, b, 0.0)),
                _ => {}
            }
        }
    }
    out
}

/// Pins, tracks and capacitors that a signal has to charge.
pub(crate) fn farads(d: &Design, net: NetId) -> f64 {
    let placed = d.pins_on(net).filter(|(r, _)| d.def(r.part).on_board()).flat_map(|(r, _)| {
        let on = move |n: &Node| *n == Node::Pin(r.pin);
        d.parts[r.part].elements.iter().filter(move |e| e.kind == ElementKind::Capacitor && e.nodes.iter().any(on))
    });
    d.net_farads(net) + placed.filter_map(|e| e.params.get("farads")).sum::<f64>()
}

/// Ohms between each net and whatever on the board drives it; infinite where
/// nothing does.
pub(crate) fn source_ohms(d: &Design) -> Vec<f64> {
    let mut out = vec![f64::INFINITY; d.nets.len()];
    for (net, ohms) in out.iter_mut().enumerate().filter(|(n, _)| d.nets[*n].kind == NetKind::Signal) {
        let own = d.pins_on(net).filter(|(r, _)| d.def(r.part).on_board() && talks(d, *r));
        *ohms = own.map(|(_, p)| p.drive_ohms.unwrap_or(USUAL_OHMS)).fold(f64::INFINITY, f64::min);
    }
    let transistors = d.real_parts().filter(|(_, p)| p.elements.iter().any(|e| matches!(e.kind, ElementKind::Nmos | ElementKind::Pmos)));
    for (_, part) in transistors {
        for e in &part.elements {
            for node in [0, 2] {
                if let Some(Node::Pin(p)) = e.nodes.get(node)
                    && let Some(net) = part.pins[*p].filter(|n| d.nets[*n].kind == NetKind::Signal)
                {
                    out[net] = out[net].min(e.params.get("rds").copied().unwrap_or(0.0));
                }
            }
        }
    }
    let links = links(d);
    for _ in 0..d.nets.len() {
        let before = out.clone();
        links.iter().for_each(|l| out[l.to] = out[l.to].min(before[l.from] + l.ohms));
        if out == before {
            break;
        }
    }
    out
}

/// Pins of a net on the board: first those that drive it.
pub(crate) fn drivers_first(d: &Design, net: NetId) -> Vec<PinRef> {
    let mut pins: Vec<PinRef> = d.pins_on(net).map(|(r, _)| r).filter(|r| d.def(r.part).on_board()).collect();
    pins.sort_by_key(|r| (!talks(d, *r), *r));
    pins
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support::{design, net, quiet_run, sentinel, sentinel_run};

    /// However seldom a run has seen a serial line, it sends in bursts, and so does
    /// the net behind its resistor, which is the one that leaves the board.
    #[test]
    fn bursts_pass_resistors() {
        let (d, _) = sentinel();
        let all = signals(&d, &[sentinel_run(&d)]);
        let edges = |name: &str| all.iter().find(|s| s.net == net(&d, name)).unwrap().edges;
        for name in ["SERIAL_TX", "link.P2", "SERIAL_RX", "link.P3"] {
            assert_eq!(edges(name), TALKING, "{name}");
        }
        assert_eq!((edges("BUS_SCL"), edges("STATUS"), edges("BUTTON")), (800e3, 2.0, 1.6));
    }

    /// A contact that closes at once is no edge of 0.763 ps, and nobody reads that.
    #[test]
    fn no_edge_is_faster_than_real_ones() {
        let (d, _) = sentinel();
        let mut run = sentinel_run(&d);
        let button = net(&d, "BUTTON");
        for n in &mut run.nodes {
            (n.nets[button].rise_seconds, n.nets[button].fall_seconds) = (0.0, 0.763e-12);
        }
        let e = edges(&d, &[run]).into_iter().find(|e| e.net == button).unwrap();
        assert_eq!((e.rise_seconds, e.fall_seconds), (0.0, 1e-9));
    }

    /// The rail of a clamp is charged by the first edges and stands still from then on, if it has a capacitor.
    /// What it has moved in all is no signal.
    #[test]
    fn what_was_charged_once_stands_still() {
        let volts = |rail: &str| {
            let d = design(&format!(
                "use passive\nuse diode/1n4148w\npart From {{ class logic; pin 1 S output drive 45ohm; pin 2 G ground; body 1mm x 1mm x 1mm leads 3mm\n\
                 footprint \"From\" {{ pad 1 rect 0.3mm x 0.3mm at 0mm 0mm; pad 2 rect 0.3mm x 0.3mm at 0mm 1mm }} }}\n\
                 device T {{ net GND ground; net S; net RAIL; a: From; a.S -- S; a.G -- GND\nS -- up: Diode4148 -- RAIL\n{rail} }}"
            ));
            let mut nets = vec![NetStress::default(); d.nets.len()];
            nets[net(&d, "S")] =
                NetStress { max_volts: 3.3, edges: 24_000, rise_seconds: 4e-9, fall_seconds: 4e-9, ..NetStress::default() };
            nets[net(&d, "RAIL")] = NetStress { max_volts: 2.7, ..NetStress::default() };
            let mut run = quiet_run(&d, 1e-3);
            run.nodes[0].nets = nets;
            signals(&d, &[run]).iter().find(|s| s.net == net(&d, "RAIL")).map_or(0.0, |s| s.volts)
        };
        // 3.3 V behind 45 ohms for 42 ns into 100 nF.
        assert!((0.02..0.04).contains(&volts("RAIL -- c: Cap(100nF) -- GND")), "{}", volts("RAIL -- c: Cap(100nF) -- GND"));
        assert_eq!(volts("RAIL -- r: Res(10k) -- GND"), 2.7);
    }

    /// The middle of a divider comes up with its supply and passes the threshold of an
    /// input on its way. Nobody timed that, but its capacitor makes it no fast signal.
    #[test]
    fn a_capacitor_slows_what_nobody_timed() {
        let (d, _) = sentinel();
        let mut run = sentinel_run(&d);
        for name in ["VSENSE", "STATUS"] {
            run.nodes[0].nets[net(&d, name)] = NetStress { max_volts: 1.6, edges: 1, ..NetStress::default() };
        }
        let all = signals(&d, &[run]);
        let ramp = |name: &str| all.iter().find(|s| s.net == net(&d, name)).unwrap().ramp;
        assert!((USUAL_EDGE..2.0 * USUAL_EDGE).contains(&ramp("STATUS")), "{}", ramp("STATUS"));
        assert!((5e-6..6e-6).contains(&ramp("VSENSE")), "25 ohms and 100 nF: {}", ramp("VSENSE"));
    }

    /// Guards of data lines open above 1.25 times the supply of the chip behind them. No signal has to get there.
    #[test]
    fn a_guard_against_high_volts_asks_for_no_level() {
        let (mut d, _) = sentinel();
        let sda = net(&d, "BUS_SDA");
        let asked = |d: &Design| (strictest(d, sda, true).unwrap().1, strictest(d, sda, false).unwrap().1);
        let usual = asked(&d);
        assert!((1.0..3.0).contains(&usual.0), "{usual:?}");
        let pin = receivers(&d, sda).find(|r| d.def(r.part).class != PartClass::Mcu && d.supply_net(*r).is_some()).unwrap();
        let part = d.parts[pin.part].def;
        let guard = &mut d.defs[part].pins[pin.pin];
        guard.vih = Some(Threshold { ratio: 1.25, offset: 0.0 });
        guard.vil = Some(Threshold { ratio: 1.242, offset: 0.0 });
        assert_eq!(asked(&d), usual);
    }
}
