//! Currents, voltages across parts, and heat, from the operating points that
//! follow from the netlist alone.

use crate::facts::{Facts, Role};
use crate::power::SUPPLY_OHMS;
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use std::collections::{BTreeMap, BTreeSet};

/// Thermal voltage at 25 °C.
const VT: f64 = 0.02569;
/// Output resistance when the datasheet gives none.
const DRIVE_OHMS: f64 = 40.0;
/// More than any clamp takes for long.
const SHORT_AMPS: f64 = 1.0;

pub fn check(f: &Facts, out: &mut Diags) {
    let mut loads = Loads::new();
    let mut unknown = Vec::new();
    for (id, p) in f.d.real_parts() {
        let too_low = clamp(f, id, out);
        for e in &p.elements {
            let net = |i: usize| match &e.nodes[i] {
                Node::Pin(pin) => p.pins[*pin],
                Node::Internal(_) => None,
            };
            match (e.kind, net(0), net(1)) {
                (ElementKind::Diode, Some(a), Some(k)) if !too_low => diode(f, id, e, a, k, &mut loads, out),
                (ElementKind::Resistor, Some(a), Some(b)) => resistor(f, id, e, a, b, out),
                (ElementKind::Capacitor, Some(a), Some(b)) => capacitor(f, id, a, b, out),
                (ElementKind::Ldo, Some(i), Some(o)) => regulator(f, id, e, i, o, &mut unknown, out),
                (ElementKind::Switch, Some(a), Some(b)) => switch(f, id, e, a, b, out),
                (ElementKind::Nmos | ElementKind::Pmos, Some(drain), Some(gate)) => {
                    if let Some(source) = net(2) {
                        transistor(f, id, e, [drain, gate, source], out);
                    }
                }
                _ => {}
            }
        }
    }
    untold(f, unknown, out);
    for (id, _) in f.d.real_parts() {
        limited(f, id, out);
        resting(f, id, out);
    }
    pin_loads(f, &mut loads, out);
    together(f, loads, out);
}

fn amps(v: f64) -> String {
    format_si(v, Unit::Ampere)
}
fn volts(v: f64) -> String {
    format_si(v, Unit::Volt)
}

/// A source of voltage and what lies between it and the net.
#[derive(Clone, Debug)]
pub struct Path {
    pub volts: f64,
    pub ohms: f64,
    pub pin: Option<PinRef>,
    /// The chip whose own switch it leads through, the one next to the source.
    switch: Option<PartId>,
    /// So many transistors have to conduct at once.
    transistors: usize,
}

/// What a pin carries as long as it is high or low: from its own level to a supply or to ground.
struct Load<'a> {
    part: PartId,
    volts: f64,
    /// Without those of the pin.
    ohms: f64,
    diode: Option<&'a Element>,
}

/// By the pin, and whether it is high.
type Loads<'a> = BTreeMap<(PinRef, bool), Vec<Load<'a>>>;

impl Load<'_> {
    /// When so many volts are lost in the pin.
    fn amps(&self, lost: f64) -> f64 {
        let volts = (self.volts - lost).max(0.0);
        self.diode.map_or(volts / self.ohms.max(1e-3), |e| diode_current(e, volts, self.ohms))
    }
}

/// Each of several loads may be small enough, and all of them too much.
fn together(f: &Facts, loads: Loads, out: &mut Diags) {
    for ((pin, _), all) in loads.iter().filter(|(_, all)| all.len() > 1) {
        let own = own_ohms(f, *pin);
        let sum = |i: f64| all.iter().map(|l| l.amps(i * own)).sum::<f64>();
        let max = f.d.def(pin.part).pins[pin.pin].max_amps;
        if max.is_none_or(|max| all.iter().any(|l| Load { ohms: l.ohms + own, ..*l }.amps(0.0) > max)) {
            continue; // It has been told.
        }
        // The more flows, the less voltage is left to drive it.
        let (mut lo, mut hi) = (0.0, sum(0.0));
        for _ in 0..60 {
            let i = 0.5 * (lo + hi);
            if sum(i) > i { lo = i } else { hi = i }
        }
        let mut names: Vec<&str> = all.iter().map(|l| f.path(l.part)).collect();
        names.dedup();
        pin_limit(f, *pin, lo, &names.join(", "), out);
    }
}

fn own_ohms(f: &Facts, pin: PinRef) -> f64 {
    f.d.def(pin.part).pins[pin.pin].drive_ohms.unwrap_or(DRIVE_OHMS)
}

/// Everything that can pull this net up (`high`) or down, looking through
/// resistors, switches and transistors that may be on.
pub fn sources(f: &Facts, net: NetId, high: bool, came_from: PartId, depth: usize) -> Vec<Path> {
    let n = &f.d.nets[net];
    if let Some(v) = n.volts {
        return vec![Path { volts: v, ohms: 0.0, pin: None, switch: None, transistors: 0 }];
    }
    let mut out = Vec::new();
    for (r, pin, role) in f.digital(net) {
        let drives = role == Role::Drives || (role == Role::Sinks && !high);
        if let (true, Some(v)) = (drives, f.cell_volts(r)) {
            let ohms = pin.drive_ohms.unwrap_or(DRIVE_OHMS);
            out.push(Path { volts: if high { v } else { 0.0 }, ohms, pin: Some(r), switch: None, transistors: 0 });
        }
    }
    if depth == 0 {
        return out;
    }
    for w in f.ways(net) {
        if w.part == came_from || is_made_for_a_moment(f, w.part, w.element) {
            continue;
        }
        let ohms = match w.element.kind {
            ElementKind::Resistor => w.element.params["ohms"],
            ElementKind::Inductor => w.element.params["dcr"],
            ElementKind::Switch => w.element.params["ron"],
            ElementKind::Nmos | ElementKind::Pmos => w.element.params["rds"],
            _ => continue,
        };
        let switch = (w.element.kind == ElementKind::Switch).then_some(w.part);
        let one = usize::from(matches!(w.element.kind, ElementKind::Nmos | ElementKind::Pmos));
        // Coming from its source, which stays below its gate by the threshold.
        let gate = match w.element.nodes.get(1) {
            Some(Node::Pin(g)) if high && w.element.kind == ElementKind::Nmos && !w.forward => f.d.parts[w.part].pins[*g],
            _ => None,
        };
        let gate = gate.and_then(|g| f.d.nets[g].volts.or_else(|| f.high_level(g).map(|(v, _)| v)));
        let most = gate.map_or(f64::INFINITY, |v| (v - w.element.params["vto"]).max(0.0));
        let behind = sources(f, w.to, high, w.part, depth - 1).into_iter();
        out.extend(behind.map(|p| Path {
            volts: p.volts.min(most),
            ohms: p.ohms + ohms,
            switch: p.switch.or(switch),
            transistors: p.transistors + one,
            ..p
        }));
    }
    out
}

/// A short in the harness that is open until a scenario closes it, and that is undone: what it does the scenario shows.
fn is_made_for_a_moment(f: &Facts, part: PartId, e: &Element) -> bool {
    let def = f.d.def(part);
    let by = e.bind.get("closed").and_then(|name| def.stimuli.iter().find(|s| s.name == *name));
    e.kind == ElementKind::Switch && !def.on_board() && by.is_some_and(|s| s.passing && s.default.value < 0.5)
}

/// The lowest breakdown of a clamp is a tenth above its standoff, by the usual tables (14 V and 15.6 V).
const TO_BREAKDOWN: f64 = 1.1;

/// Up to its standoff a clamp does nothing, and between that and its breakdown it may do anything.
fn clamp(f: &Facts, id: PartId, out: &mut Diags) -> bool {
    let Some(standoff) = f.d.def(id).ratings.standoff_volts else { return false };
    let nets: BTreeSet<NetId> = f.d.parts[id].pins.iter().flatten().copied().collect();
    let known = |n: NetId| match f.d.nets[n].kind {
        NetKind::Ground => Some(0.0),
        _ => f.d.nets[n].volts,
    };
    let low = nets.iter().filter_map(|n| known(*n)).fold(f64::INFINITY, f64::min);
    // What the source says, and what may come out of the battery or the socket that feeds it.
    let said =
        |n: NetId| known(n).into_iter().chain(f.d.nets[n].class.peak_volts).reduce(f64::max).map(|v| (v, 1.0, f.d.nets[n].name.clone()));
    let comes = |n: NetId| crate::power::kept_at(f, n).map(|(r, range)| (range.max, TO_BREAKDOWN, f.d.pin_path(r)));
    let over = |x: &(f64, f64, String)| x.0 - low > standoff * x.1;
    let Some((high, _, from)) = nets.iter().find_map(|n| said(*n).filter(over).or_else(|| comes(*n).filter(over))) else { return false };
    let text = format!("{} is made for {} at most, and {from} has {}", f.path(id), volts(standoff), volts(high - low));
    out.push(
        f.about(Diag::error("C020", text), id).help("take a clamp with a standoff voltage no lower than the highest voltage of the net"),
    );
    true
}

/// Whether a full bridge is wired to turn one way only: an input of its own lies at ground. Which of its
/// switches never close together then, its model knows and the simulation shows.
fn is_strapped(f: &Facts, bridge: PartId) -> bool {
    let grounds = f.d.nets.iter().filter(|n| n.kind == NetKind::Ground);
    grounds.flat_map(|n| &n.pins).any(|r| r.part == bridge && f.role(*r) == Role::Reads)
}

fn diode<'a>(f: &Facts, id: PartId, e: &'a Element, a: NetId, k: NetId, loads: &mut Loads<'a>, out: &mut Diags) {
    // The way back through a regulator: a net that is to have more behind it than in front of it is C024.
    let at = |n: &Node| if let Node::Pin(i) = n { f.d.parts[id].pins[*i] } else { None };
    if f.d.parts[id]
        .elements
        .iter()
        .any(|e| e.kind == ElementKind::Ldo && at(&e.nodes[0]) == Some(k) && at(&e.nodes[1]).is_none_or(|out| out == a))
    {
        return;
    }
    // It may break down later than it is rated for.
    let rated = f.d.def(id).ratings.volts.unwrap_or(f64::INFINITY);
    let bv = match e.params["bv"] {
        bv if bv > 0.0 => bv.min(rated),
        _ if rated.is_finite() => rated,
        _ => 0.0,
    };
    if let (true, Some(va), Some(vk)) = (bv > 0.0, f.d.nets[a].volts, f.d.nets[k].volts)
        && vk - va > bv
    {
        // A Zener is made to conduct backwards. A part that says how much it blocks is not.
        let r = &f.d.def(id).ratings;
        let i = (vk - va - bv) / e.params["rbv"].max(1e-3);
        if r.volts.is_none() && r.amps.is_some_and(|max| i <= max) {
            return;
        }
        out.push(f.about(
            Diag::error("C020", format!("{} breaks down permanently: {} across it, {} allowed", f.path(id), volts(vk - va), volts(bv))),
            id,
        ));
        return;
    }
    let mut worst: Option<(f64, Path, Path)> = None;
    for up in sources(f, a, true, id, 3) {
        for down in sources(f, k, false, id, 3) {
            if up.switch.is_some_and(|bridge| down.switch == Some(bridge) && is_strapped(f, bridge)) {
                continue;
            }
            let i = diode_current(e, up.volts - down.volts, up.ohms + down.ohms);
            if worst.as_ref().is_none_or(|w| i > w.0) {
                worst = Some((i, up.clone(), down));
            }
        }
    }
    let Some((i, up, down)) = worst else { return };
    let def = f.d.def(id);
    let ends = format!("its anode is on {}, its cathode on {}", f.d.nets[a].name, f.d.nets[k].name);
    let at_a_rail = f.d.nets[a].kind == NetKind::Ground || f.d.nets[k].kind == NetKind::Power;
    if def.class == PartClass::Led && i == 0.0 && at_a_rail {
        let d = Diag::warning("C026", format!("{} can never light: {ends}", f.path(id)));
        out.push(f.about(d.help("current enters a chain on the left: `V3V3 -- r: Res(1k) -- led: Led(green) -- GND`"), id));
    }
    if def.ratings.amps.is_none() && i > SHORT_AMPS {
        let d = Diag::error("C020", format!("{} conducts, and nothing limits the current: {ends}", f.path(id)));
        out.push(f.about(d.help("turn it around"), id));
    }
    if let Some(max) = def.ratings.amps
        && i > max
    {
        let d = Diag::error("C020", format!("{} carries {}, its limit is {}", f.path(id), amps(i), amps(max)));
        let ohms = up.ohms + down.ohms;
        let d = if def.class == PartClass::Diode && ohms < 2.0 * DRIVE_OHMS {
            d.help(format!("turn it around: {ends}"))
        } else if ohms < 2.0 * DRIVE_OHMS {
            d.help("nothing limits the current; put a resistor in series")
        } else {
            let wanted = ohms * i / (0.5 * max);
            d.help(format!("about {} in series would halve its limit", format_si(wanted, Unit::Ohm)))
        };
        out.push(f.about(d, id));
    }
    // Of two pins the firmware may have one switched at a time.
    if let ((Some(pin), None), high) | ((None, Some(pin)), high) = ((up.pin, down.pin), up.pin.is_some()) {
        let ohms = up.ohms + down.ohms - own_ohms(f, pin);
        loads.entry((pin, high)).or_default().push(Load { part: id, volts: up.volts - down.volts, ohms, diode: Some(e) });
    }
    for pin in [up.pin, down.pin].into_iter().flatten() {
        pin_limit(f, pin, i, f.path(id), out);
    }
}

/// What happens when it closes between two supplies, or between a supply and an output.
fn switch(f: &Facts, id: PartId, e: &Element, a: NetId, b: NetId, out: &mut Diags) {
    for (x, y) in [(a, b), (b, a)] {
        for up in sources(f, x, true, id, 0) {
            for down in sources(f, y, false, id, 0) {
                let i = (up.volts - down.volts) / (up.ohms + down.ohms + e.params["ron"]).max(1e-3);
                if up.pin.is_none() && down.pin.is_none() && i > SHORT_AMPS {
                    let [x, y] = [x, y].map(|n| &f.d.nets[n].name);
                    let d = Diag::error("C028", format!("{} shorts {x} to {y} when it closes", f.path(id)))
                        .help("a button pulls an input to ground: `mcu.in(button) -- sw: Button -- GND`");
                    out.push(f.about(d, id).about(x).about(y));
                }
                for pin in [up.pin, down.pin].into_iter().flatten() {
                    pin_limit(f, pin, i, f.path(id), out);
                }
            }
        }
    }
}

/// Whether a transistor that something switches can be off and on, and what it does while
/// nobody does.
fn transistor(f: &Facts, id: PartId, e: &Element, [drain, gate, source]: [NetId; 3], out: &mut Diags) {
    floating_gate(f, id, gate, source, out);
    // With a gate that is wired to a rail it is on by intention, and also behind the shunt in the minus of a battery: an output
    // that is held there by a larger resistor does not lift it.
    let ways = sources(f, gate, false, id, 1);
    let ohms = |ways: &mut dyn Iterator<Item = &Path>| ways.map(|p| p.ohms).fold(f64::INFINITY, f64::min);
    let driven = ohms(&mut ways.iter().filter(|p| p.pin.is_some()));
    let held = ohms(&mut ways.iter().filter(|p| p.pin.is_none() && p.switch.is_none() && p.transistors == 0));
    if driven.is_infinite() || driven > held {
        return;
    }
    let (d, s) = (&f.d.nets[drain], &f.d.nets[source]);
    // Two of them source to source block in both directions.
    let alone = !f.ways(source).iter().any(|w| w.part != id && w.element.kind == e.kind);
    let swapped = match e.kind {
        ElementKind::Nmos => d.kind == NetKind::Ground,
        _ => d.kind == NetKind::Power && s.kind != NetKind::Power,
    };
    if swapped && alone {
        let text = format!("{} is never off: with its drain on {} its body diode conducts", f.path(id), d.name);
        out.push(f.about(Diag::warning("C027", text).help("swap drain and source"), id));
    } else if let (ElementKind::Pmos, Some(vs), Some((vg, by))) = (e.kind, s.volts, f.high_level(gate))
        && vs - vg > e.params["vto"]
    {
        let text = format!("{} is never off: {by} lifts its gate to {}, but its source is at {}", f.path(id), volts(vg), volts(vs));
        let help = format!("let a resistor to {} lift the gate and an N-channel transistor pull it down", s.name);
        out.push(f.about(Diag::warning("C027", text).help(help), id));
    } else if let (ElementKind::Nmos, NetKind::Signal, Some(vd), Some((vg, by))) = (e.kind, s.kind, d.volts, f.high_level(gate))
        && alone
        && vg - e.params["vto"] < vd
    {
        let text = format!(
            "{} is never fully on: {by} lifts its gate to {}, so its source stays {} or more below {}",
            f.path(id),
            volts(vg),
            volts(vd + e.params["vto"] - vg),
            d.name
        );
        let help = "put it between the load and ground, or switch the supply with a P-channel transistor";
        out.push(f.about(Diag::warning("C027", text).help(help), id));
    }
}

/// The pins of a microcontroller let go until its firmware runs, and what a gate is charged
/// to then is up to chance.
fn floating_gate(f: &Facts, id: PartId, gate: NetId, source: NetId, out: &mut Diags) {
    let signals = |n: &NetId| f.d.nets[*n].kind == NetKind::Signal;
    let near = [gate].into_iter().chain(f.resistors(gate).map(|(_, _, to)| to)).filter(signals);
    let mut drivers = near.flat_map(|n| f.digital(n)).filter(|(_, _, role)| !matches!(role, Role::Reads | Role::Other)).peekable();
    let lets_go = |r: PinRef| f.d.def(r.part).class == PartClass::Mcu;
    if drivers.peek().is_some() && drivers.all(|(r, _, _)| lets_go(r)) && !held(f, gate, 2) {
        let text = format!("the gate of {} floats until the firmware runs: what it switches may twitch or stay on", f.path(id));
        let help = format!(
            "a resistor holds it: `{}.G -- r_{}: Res(100k) -- {}`",
            f.path(id),
            f.path(id).replace('.', "_"),
            f.d.nets[source].name
        );
        out.push(f.about(Diag::warning("C029", text).help(help), id));
    }
}

/// The enable of a driver, which has to keep still while the microcontroller lets go of its pins.
fn resting(f: &Facts, id: PartId, out: &mut Diags) {
    for (pin, def) in f.d.def(id).pins.iter().enumerate() {
        let (Some(high), Some(net)) = (def.rests_high, f.d.parts[id].pins[pin]) else { continue };
        let signals = |n: &NetId| f.d.nets[*n].kind == NetKind::Signal;
        let near = [net].into_iter().chain(f.resistors(net).map(|(_, _, to)| to)).filter(signals);
        let mut drivers = near.flat_map(|n| f.digital(n)).filter(|(_, _, role)| !matches!(role, Role::Reads | Role::Other)).peekable();
        let lets_go = drivers.peek().is_some() && drivers.all(|(r, _, _)| f.d.def(r.part).class == PartClass::Mcu);
        let rail = if high { NetKind::Power } else { NetKind::Ground };
        if !lets_go || !signals(&net) || holds(f, net, rail, 2) {
            continue;
        }
        let name = f.d.pin_path(PinRef { part: id, pin });
        let level = if high { "high" } else { "low" };
        let does = if held(f, net, 2) { "is held at the other level" } else { "floats" };
        let text = format!("{name} {does} until the firmware runs, and only at {level} does {} keep still", f.path(id));
        let to = if high {
            f.d.supply_net(PinRef { part: id, pin }).map_or("its supply", |n| f.d.nets[n].name.as_str())
        } else {
            f.d.nets.iter().find(|n| n.kind == NetKind::Ground).map_or("GND", |n| n.name.as_str())
        };
        let help = format!("a resistor holds it: `{name} -- r_{}: Res(10k) -- {to}`", f.path(id).replace('.', "_"));
        out.push(f.about(Diag::warning("C029", text).help(help), id).about(&f.d.nets[net].name));
    }
}

/// Whether a resistor leads from a net to one of this kind.
fn holds(f: &Facts, net: NetId, rail: NetKind, depth: usize) -> bool {
    let further = |to: NetId| f.d.nets[to].kind == NetKind::Signal && depth > 0 && holds(f, to, rail, depth - 1);
    f.resistors(net).any(|(_, _, to)| f.d.nets[to].kind == rail || further(to))
}

/// Whether resistors keep a net at a supply or at ground while nobody drives it.
fn held(f: &Facts, net: NetId, depth: usize) -> bool {
    f.d.nets[net].kind != NetKind::Signal
        // A controller switches its own on when its firmware runs.
        || f.d.pins_on(net).any(|(r, p)| p.pull_ohms.is_some() && f.d.def(r.part).class != PartClass::Mcu)
        || (depth > 0 && f.resistors(net).any(|(_, _, to)| held(f, to, depth - 1)))
}

/// Current through a diode in series with `ohms` across `v`.
fn diode_current(e: &Element, v: f64, ohms: f64) -> f64 {
    let (is, n, rs) = (e.params["is"], e.params["n"], e.params["rs"]);
    if v <= 0.0 {
        return 0.0;
    }
    let r = (ohms + rs).max(1e-3);
    let (mut lo, mut hi) = (0.0, v / r);
    for _ in 0..60 {
        let i = 0.5 * (lo + hi);
        if n * VT * (i / is).ln_1p_() + r * i > v { hi = i } else { lo = i }
    }
    lo
}

fn pin_limit(f: &Facts, pin: PinRef, i: f64, by: &str, out: &mut Diags) {
    let name = f.d.pin_path(pin);
    if let Some(max) = f.d.def(pin.part).pins[pin.pin].max_amps
        && i > max
    {
        out.push(
            f.about(Diag::error("C021", format!("{name} has to deliver {} to {by}; it can do {}", amps(i), amps(max))), pin.part)
                .about(name)
                .help("raise the series resistance or switch the load with a transistor"),
        );
    }
}

fn pin_loads(f: &Facts, loads: &mut Loads, out: &mut Diags) {
    for net in 0..f.d.nets.len() {
        let drivers: Vec<PinRef> = f
            .digital(net)
            .filter(|(_, p, role)| matches!(role, Role::Drives | Role::Sinks) && p.max_amps.is_some())
            .map(|(r, _, _)| r)
            .collect();
        for pin in drivers {
            for (part, ohms, to) in f.resistors(net) {
                let across = match (f.d.nets[to].kind, f.role(pin)) {
                    (NetKind::Power, _) => f.d.nets[to].volts,
                    (NetKind::Ground, Role::Drives) => f.cell_volts(pin),
                    _ => None,
                };
                if let Some(v) = across {
                    pin_limit(f, pin, v / (ohms + own_ohms(f, pin)), f.path(part), out);
                    let high = f.d.nets[to].kind == NetKind::Ground;
                    loads.entry((pin, high)).or_default().push(Load { part, volts: v, ohms, diode: None });
                }
            }
        }
    }
}

/// Lowest and highest steady voltage of a net, when the netlist fixes it.
fn swing(f: &Facts, net: NetId) -> Option<(f64, f64)> {
    if let Some(v) = f.d.nets[net].volts {
        return Some((v, v));
    }
    f.high_level(net).map(|(v, _)| (0.0, v))
}

/// Largest voltage that can stand between two nets.
fn across(a: Option<(f64, f64)>, b: Option<(f64, f64)>) -> Option<f64> {
    let ((a0, a1), (b0, b1)) = (a?, b?);
    Some((a1 - b0).max(b1 - a0))
}

fn resistor(f: &Facts, id: PartId, e: &Element, a: NetId, b: NetId, out: &mut Diags) {
    // Only ends that are held firmly count: behind a resistor, whatever else is
    // in series takes its share of the voltage.
    let firm = |n: NetId| {
        let driven = f.digital(n).any(|(_, _, role)| role == Role::Drives);
        swing(f, n).filter(|_| driven || f.d.nets[n].volts.is_some())
    };
    let def = f.d.def(id);
    if def.class == PartClass::Fuse {
        fuse(f, id, [a, b], out);
    }
    if def.class == PartClass::Fuse && is_one_supply(f, a, b) {
        return;
    }
    let Some(v) = across(firm(a), firm(b)) else { return switched(f, id, e, a, b, out) };
    let i = v / e.params["ohms"];
    if let Some(max) = def.ratings.amps.filter(|max| i > *max) {
        let text =
            format!("{} carries {} between {} and {}, its limit is {}", f.path(id), amps(i), f.d.nets[a].name, f.d.nets[b].name, amps(max));
        out.push(f.about(Diag::error("C022", text).help("it belongs in series with what takes the current"), id));
        return;
    }
    let Some(max) = def.ratings.watts else { return };
    let watts = v * v / e.params["ohms"];
    let text = format!("{} may dissipate {}, its rating is {}", f.path(id), format_si(watts, Unit::Watt), format_si(max, Unit::Watt));
    if watts > max {
        out.push(f.about(Diag::error("C022", text).help("use a larger package or a higher value"), id));
    } else if watts > 0.7 * max {
        out.push(f.about(Diag::warning("C022", text), id));
    }
}

/// What is declared in front of a fuse and behind it is one supply, less what the fuse and its wires may lose.
const LOST: f64 = 0.1;

fn is_one_supply(f: &Facts, a: NetId, b: NetId) -> bool {
    let [Some(x), Some(y)] = [a, b].map(|n| f.d.nets[n].volts) else { return false };
    x * y > 0.0 && (x - y).abs() <= LOST * x.abs().max(y.abs())
}

/// The largest voltage between two supplies of the device; without any, nothing is known.
fn most_volts(f: &Facts) -> f64 {
    let told = || f.d.nets.iter().filter_map(|n| n.volts);
    if told().next().is_none() {
        return f64::INFINITY;
    }
    told().fold(0.0, f64::max) - told().fold(0.0, f64::min)
}

/// What a resistor turns into heat as long as whatever is in series with it conducts.
/// It may do so for moments only, and nobody knows that here.
fn switched(f: &Facts, id: PartId, e: &Element, a: NetId, b: NetId, out: &mut Diags) {
    let (Some(max), ohms) = (f.d.def(id).ratings.watts, e.params["ohms"]) else { return };
    // What is said of a net holds for everything in it, but where a part would take more than half of the highest supply
    // for itself, the word is about another branch. A capacitor behind it lets that through for moments only, an input
    // next to nothing.
    let told = [a, b].into_iter().filter_map(|n| f.d.nets[n].class.amps).reduce(f64::min);
    // Those that lie beside it share the current by their conductance.
    let siemens: f64 = f.resistors(a).filter(|(_, ohms, to)| *to == b && *ohms > 0.0).map(|(_, ohms, _)| 1.0 / ohms).sum();
    let share = if siemens > 0.0 && ohms > 0.0 { 1.0 / ohms / siemens } else { 1.0 };
    let (whole, told) = (told, told.map(|i| i * share));
    let is_meant = |i: f64| i * ohms <= 0.5 * most_volts(f);
    if let Some(i) = told.filter(|i| is_meant(*i) && ![(a, b), (b, a)].into_iter().any(|(from, to)| only_charges(f, id, from, to))) {
        if i * i * ohms > max {
            let (most, max) = (format_si(i * i * ohms, Unit::Watt), format_si(max, Unit::Watt));
            let of = match whole {
                Some(all) if share < 1.0 => format!("{} of the {}", amps(i), amps(all)),
                _ => format!("the {}", amps(i)),
            };
            let text = format!("{} dissipates {most} with {of} of its net, its rating is {max}", f.path(id));
            out.push(f.about(Diag::warning("C022", text), id).help("use a larger package or a lower value"));
        }
        return;
    }
    let ends = [a, b].map(|n| [true, false].map(|high| sources(f, n, high, id, 3)));
    // The two transistors of a half bridge never conduct at once: what the resistor below them
    // carries is up to the motor, and nobody has said how much that is.
    let watts = |up: &Path, down: &Path| match up.transistors + down.transistors {
        0 | 1 => ((up.volts - down.volts).max(0.0) / (up.ohms + ohms + down.ohms)).powi_(2) * ohms,
        _ => 0.0,
    };
    let between = |up: &[Path], down: &[Path]| up.iter().flat_map(|u| down.iter().map(move |d| watts(u, d))).fold(0.0, f64::max);
    let most = between(&ends[0][0], &ends[1][1]).max(between(&ends[1][0], &ends[0][1]));
    if most > max {
        let (most, max) = (format_si(most, Unit::Watt), format_si(max, Unit::Watt));
        let text = format!("{} dissipates {most} as long as what is in series with it conducts, its rating is {max}", f.path(id));
        out.push(f.about(Diag::warning("C022", text), id).help("use a larger package or a higher value, unless it is only for moments"));
    }
}

/// Whether nothing but capacitors and inputs lies behind a part that leads `from` one net to another. A resistor beside it, between the
/// same two nets, is no way on.
fn only_charges(f: &Facts, part: PartId, from: NetId, net: NetId) -> bool {
    let n = &f.d.nets[net];
    let beside: Vec<PartId> = f.resistors(net).filter(|(_, _, to)| *to == from).map(|(id, ..)| id).collect();
    let mut others =
        f.d.pins_on(net)
            .filter(|(r, _)| r.part != part && !beside.contains(&r.part) && f.d.def(r.part).class != PartClass::TestPoint)
            .peekable();
    let listens = |p: &PinDef| n.class.amps.is_none() && matches!(p.kind, PinKind::Input | PinKind::Analog);
    n.volts.is_none() && others.peek().is_some() && others.all(|(r, p)| f.d.def(r.part).class == PartClass::Capacitor || listens(p))
}

/// Between the outside world and the device it has to carry all that the device may take.
fn fuse(f: &Facts, id: PartId, ends: [NetId; 2], out: &mut Diags) {
    let (Some(max), Some(budget)) = (f.d.def(id).ratings.amps, f.d.limits.supply_amps) else { return };
    let from_outside = |n: NetId| f.d.pins_on(n).any(|(r, p)| !f.d.def(r.part).on_board() && p.kind == PinKind::PowerOut);
    if budget > max && ends.into_iter().any(from_outside) {
        let text = format!("{} is made for {}, and `limits` lets the device take {}", f.path(id), amps(max), amps(budget));
        out.push(f.about(Diag::warning("C022", text).help("take a larger fuse or lower `supply-current`"), id));
    }
}

fn capacitor(f: &Facts, id: PartId, a: NetId, b: NetId, out: &mut Diags) {
    let p = &f.d.parts[id];
    let rated = p.params.get("volts").map(|q| q.value).or(f.d.def(id).ratings.volts);
    let (Some(v), Some(max)) = (across(swing(f, a), swing(f, b)), rated) else { return };
    let text = format!("{} sees {} and is rated {}", p.path, volts(v), volts(max));
    if v > max {
        out.push(f.about(Diag::error("C023", text), id));
    } else if v > 0.8 * max {
        out.push(
            f.about(Diag::warning("C023", text), id)
                .help("ceramic capacitors lose most of their capacitance this close to the rating; use twice the voltage"),
        );
    }
}

/// What hangs on the output of a regulator.
pub struct Behind {
    /// Of those that say what they draw.
    pub amps: f64,
    /// The others.
    silent: Vec<PartId>,
    /// Who makes up that current, and with how much at the most. A resistor is counted as if its other end lay on ground.
    takers: Vec<(String, f64)>,
}

/// Whether nothing takes a steady current from a net that is reached from another one: it leads to capacitors, straight or through
/// more resistors, as what damps an input does.
fn ends_at_capacitors(f: &Facts, net: NetId, from: NetId) -> bool {
    let (mut nets, mut at) = (vec![from, net], 1);
    while let Some(&net) = nets.get(at) {
        at += 1;
        for part in BTreeSet::from_iter(f.d.pins_on(net).map(|(r, _)| r.part)) {
            let p = &f.d.parts[part];
            let all = |kind| !p.elements.is_empty() && p.elements.iter().all(|e| e.kind == kind);
            if all(ElementKind::Resistor) {
                for to in p.pins.iter().flatten() {
                    if !nets.contains(to) {
                        nets.push(*to);
                    }
                }
            } else if !all(ElementKind::Capacitor) {
                return false;
            }
        }
    }
    true
}

pub fn behind(f: &Facts, id: PartId, input: NetId, output: NetId) -> Behind {
    if let Some(amps) = f.d.nets[output].class.amps {
        return Behind { amps, silent: Vec::new(), takers: Vec::new() };
    }
    let mut nets = vec![output];
    let (mut takers, mut silent, mut said) = (Vec::new(), BTreeSet::new(), BTreeSet::new());
    let mut at = 0;
    while let Some(&net) = nets.get(at) {
        at += 1;
        let mut more = Vec::new();
        for w in f.ways(net).into_iter().filter(|w| w.part != id && !f.d.def(w.part).is_virtual()) {
            let ohms = w.element.params.get("ohms").copied().unwrap_or(0.0);
            if w.element.kind == ElementKind::Resistor && ohms > SUPPLY_OHMS {
                // No more than if its other end lay on ground.
                let volts = f.d.nets[net].volts.or(f.d.nets[output].volts).unwrap_or(0.0);
                takers.push((f.path(w.part).to_string(), volts / ohms));
            } else if w.element.kind != ElementKind::Diode || w.forward {
                more.push(w.to);
            }
        }
        for part in BTreeSet::from_iter(f.d.pins_on(net).map(|(r, _)| r.part)) {
            let (p, def) = (&f.d.parts[part], f.d.def(part));
            if part == id || def.is_virtual() {
                continue;
            }
            // Another regulator passes on what is behind it.
            let through: Vec<NetId> = p
                .elements
                .iter()
                .filter(|e| e.kind == ElementKind::Ldo && def.class == PartClass::Regulator)
                .filter_map(|e| match (&e.nodes[0], &e.nodes[1]) {
                    (Node::Pin(i), Node::Pin(o)) if p.pins[*i] == Some(net) => p.pins[*o],
                    _ => None,
                })
                .collect();
            if !through.is_empty() {
                more.extend(through);
                continue;
            }
            let here = def.pins.iter().zip(&p.pins).filter(|(d, n)| d.kind == PinKind::PowerIn && **n == Some(net));
            let mut takes = here.map(|(d, _)| d.draws_amps).peekable();
            // What is plugged in there takes what it likes.
            if takes.peek().is_some() {
                match takes.sum::<Option<f64>>() {
                    Some(i) => takers.push((f.path(part).to_string(), i)),
                    None => _ = silent.insert(part),
                }
            } else if def.class == PartClass::Connector {
                silent.insert(part);
            }
        }
        for n in more {
            if n == input || f.d.nets[n].kind == NetKind::Ground || nets.contains(&n) || !said.insert(n) {
                continue;
            }
            // What is said of a net holds for all that is behind it, but where only capacitors are it is said for the copper.
            match f.d.nets[n].class.amps.filter(|_| !ends_at_capacitors(f, n, net)) {
                Some(i) => takers.push((f.d.nets[n].name.clone(), i)),
                None => nets.push(n),
            }
        }
    }
    Behind { amps: takers.iter().map(|t| t.1).sum(), silent: silent.into_iter().collect(), takers }
}

/// Who a sum of largest currents consists of, the largest first.
fn largest(mut takers: Vec<(String, f64)>) -> Option<String> {
    const NAMED: usize = 4;
    takers.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let rest: f64 = takers.iter().skip(NAMED).map(|t| t.1).sum();
    let mut names: Vec<String> = takers.iter().take(NAMED).map(|(name, i)| format!("{name} {}", amps(*i))).collect();
    if rest > 0.0 {
        names.push(format!("the others {}", amps(rest)));
    }
    (!names.is_empty()).then(|| format!("counted with the most that each takes: {}", names.join(", ")))
}

/// A switch that lets through what the resistor at one of its pins allows. Lamps that share one take their
/// currents in the same moment, and what is too much for it takes the supply away from all of them.
fn limited(f: &Facts, id: PartId, out: &mut Diags) {
    let (def, p) = (f.d.def(id), &f.d.parts[id]);
    for need in &def.needs {
        let Need::Limit { pins: (from, to), by, volts: over } = *need else { continue };
        let (Some(input), Some(output), Some(at)) = (p.pins[from], p.pins[to], p.pins[by]) else { continue };
        // The cell gives what does not come through here.
        if f.cell(output).is_some() || f.d.pins_on(output).any(|(r, _)| f.is_plus(r)) {
            continue;
        }
        let siemens: f64 = f.resistors(at).filter(|(_, ohms, _)| *ohms > 0.0).map(|(_, ohms, _)| 1.0 / ohms).sum();
        let (least, takes) = (over.min * siemens, behind(f, id, input, output).amps);
        if siemens > 0.0 && takes > least {
            let text = format!("{} may stop at {} already, and what is behind it takes up to {}", f.path(id), amps(least), amps(takes));
            let help = if def.ratings.amps.is_some_and(|most| takes * over.max / over.min > most) {
                "let less hang on it: one that lets this through may let more through than it bears".to_string()
            } else {
                format!("{} at most at {}", format_si(over.min / takes, Unit::Ohm), f.d.pin_path(PinRef { part: id, pin: by }))
            };
            out.push(f.about(Diag::warning("C024", text).help(help), id).about(&f.d.nets[output].name));
        }
    }
}

/// A regulator with somebody behind it who does not say what he draws, and what would have to be said of it if all
/// that the device may take went through it.
struct Unknown {
    id: PartId,
    output: NetId,
    silent: Vec<PartId>,
    guessed: Vec<(&'static str, String)>,
}

/// One that has the device to itself is looked at with all of its current. Of several nobody knows how they share that, and
/// a motor or a heater takes most of it past them: one line for the whole device then, and no numbers.
fn untold(f: &Facts, mut unknown: Vec<Unknown>, out: &mut Diags) {
    let regulates = |id: PartId| {
        let def = f.d.def(id);
        def.class == PartClass::Regulator && f.d.parts[id].elements.iter().any(|e| e.kind == ElementKind::Ldo)
    };
    let alone = f.d.real_parts().filter(|(id, _)| regulates(*id)).count() < 2 && crate::safety::acts(f).is_none();
    unknown.retain(|u| !u.guessed.is_empty());
    let Some(first) = unknown.first() else { return };
    let names = |parts: &BTreeSet<PartId>| parts.iter().map(|p| f.path(*p)).collect::<Vec<_>>().join(", ");
    let silent: BTreeSet<PartId> = unknown.iter().flat_map(|u| u.silent.iter().copied()).collect();
    let net = &f.d.nets[first.output];
    let example = format!("`net {} {} amps 50mA`", net.name, volts(net.volts.unwrap_or(0.0)));
    let say = format!("write `draws` at their supply pins, or how much the net carries: {example}");
    if alone {
        for u in &unknown {
            for (code, text) in &u.guessed {
                let help =
                    format!("{} may take that all, for no package says what they draw: {say}", names(&u.silent.iter().copied().collect()));
                out.push(f.about(Diag::note(code, text.clone()).help(help), u.id));
            }
        }
        return;
    }
    let ids: BTreeSet<PartId> = unknown.iter().map(|u| u.id).collect();
    let text = format!("nobody says what {} take, so whether {} can carry that is not looked at here", names(&silent), names(&ids));
    let mut d = Diag::note("C024", text).help(format!("`nihilo sim` measures it; to know it here, {say}"));
    for id in ids.iter().skip(1) {
        d = d.about(f.path(*id));
    }
    out.push(f.about(d, first.id));
}

fn regulator(f: &Facts, id: PartId, e: &Element, input: NetId, output: NetId, unknown: &mut Vec<Unknown>, out: &mut Diags) {
    let (Some(vi), Some(vo)) = (f.d.nets[input].volts, f.d.nets[output].volts) else { return };
    // Bridged: what stands there comes from somewhere else.
    if input == output {
        return;
    }
    if let Some(Node::Pin(pin)) = e.nodes.get(1)
        && f.d.def(id).passes_on(*pin, e.params["volts"])
    {
        return;
    }
    let set = e.params["volts"];
    let at = |net: NetId| f.d.parts[id].pins.iter().position(|n| *n == Some(net)).and_then(|i| f.d.def(id).pins[i].operating);
    let makes = at(output);
    // A switch is modelled as a regulator that never gets as high as it wants to.
    if makes.is_some_and(|r| !r.contains(set)) {
        return;
    }
    let Behind { amps: known, silent, takers } = behind(f, id, input, output);
    // All that the device may take is the most that can come through here. In front of a
    // converter from a higher voltage less of it was enough.
    let highest = f.d.nets.iter().filter_map(|n| n.volts).fold(vi, f64::max);
    let budget = f.d.limits.supply_amps.map(|i| i * highest / vi);
    let load = if silent.is_empty() { known.min(budget.unwrap_or(f64::INFINITY)) } else { budget.unwrap_or(known) };
    // A cell gives what its charger does not, on the same net or behind its fuse and the transistor that guards it.
    let stored = f.cell(output).is_some()
        || f.d.pins_on(output).any(|(r, p)| f.is_plus(r) || p.kind == PinKind::PowerOut && f.d.def(r.part).is_virtual());
    let load = if stored { load.min(e.params["limit"]) } else { load };
    // Each at its most, and they seldom are so together.
    let counted = (load == known).then(|| largest(takers)).flatten();
    // With somebody who does not say what it draws there is reason to look, and none to warn.
    let mut guessed = Vec::new();
    let mut tell = |code: &'static str, text: String, help: Option<&str>, out: &mut Diags| {
        if silent.is_empty() {
            let d = Diag::warning(code, text);
            let help = [counted.as_deref(), help].into_iter().flatten().collect::<Vec<_>>().join("; ");
            out.push(f.about(if help.is_empty() { d } else { d.help(help) }, id));
        } else {
            guessed.push((code, text));
        }
    };
    let headroom = vi - vo;
    let dropout = e.params["dropout_volts"] + e.params["dropout_ohms"] * load;
    if headroom < e.params["dropout_volts"] || headroom <= 0.0 {
        // Many datasheets give the dropout as a resistance, so that none is left without a load.
        let least = e.params["dropout_volts"];
        let needs = if least > 0.0 { format!("{} more", volts(least)) } else { "more than it makes".into() };
        // A supply that varies: at its other end this holds.
        let rises = f.d.nets[input].class.varies_to_volts.is_some_and(|most| most - vo > least.max(0.0));
        if rises {
            let (from, to) = (&f.d.nets[input].name, &f.d.nets[output].name);
            let text =
                format!("below {} at {from} {} no longer holds {to}: its {} go down with it", volts(vo + dropout), f.path(id), volts(vo));
            let help =
                format!("whatever hangs on {to} has to work with less, or stop in time; a converter that steps up and down holds it");
            out.push(f.about(Diag::warning("C024", text).help(help), id).about(to));
        } else {
            let text = format!("{} cannot make {} from {}: it needs {needs}", f.path(id), volts(vo), volts(vi));
            out.push(f.about(Diag::error("C024", text), id));
        }
    } else if headroom < dropout && load <= e.params["limit"] {
        let text = format!(
            "{} may not hold {}: at {} it needs {} more than that, and gets {}",
            f.path(id),
            volts(vo),
            amps(load),
            volts(dropout),
            volts(headroom)
        );
        tell("C024", text, None, out);
    }
    // A net with a cell carries its nominal voltage, and is charged to that of a full one. Which cell a charger
    // without one is for is not known here: it may make what the net is said to carry.
    let cell = f.cell(output).map(|e| e.params["v100"]);
    if let Some(full) = cell.filter(|full| *full > vo && set > 1.03 * vo) {
        if set > 1.03 * full {
            let text = format!("{} delivers {}, but a full cell has {}", f.path(id), volts(set), volts(full));
            out.push(f.about(Diag::error("C024", text), id).about(&f.d.nets[output].name));
        }
    } else if (set - vo).abs() > 0.03 * vo && (cell.is_some() || !makes.is_some_and(|r| r.contains(vo))) {
        out.push(
            f.about(
                Diag::error(
                    "C024",
                    format!("{} delivers {}, but {} is declared as {}", f.path(id), volts(set), f.d.nets[output].name, volts(vo)),
                ),
                id,
            )
            .about(&f.d.nets[output].name),
        );
    }
    if load > e.params["limit"] {
        let text = format!("{} limits at {}, what is behind it may draw {}", f.path(id), amps(e.params["limit"]), amps(load));
        tell("C024", text, None, out);
    }
    let r = &f.d.def(id).ratings;
    if let (Some(theta), Some(junction)) = (r.theta_ja, r.junction_c) {
        // It heats itself with no more than it lets through: a reference that ends at 45 mA not with what a motor may take.
        let through = load.min(e.params["limit"]);
        let watts = headroom.max(0.0) * through + vi * e.params["iq"];
        let hot = f.d.limits.ambient_c.max + watts * theta;
        if hot > junction.max {
            let text = format!("{} would reach {hot:.0} °C with {}; its limit is {:.0} °C", f.path(id), amps(through), junction.max);
            let help = "simulate the worst case and read its real temperature; if it is too high, lower the input voltage or the load";
            tell("C025", text, Some(help), out);
        }
    }
    unknown.push(Unknown { id, output, silent, guessed });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn led_current_follows_the_load_line() {
        let params = [("is", 1e-20), ("n", 2.0), ("rs", 5.0), ("bv", 0.0)];
        let e = Element {
            name: "d".into(),
            kind: ElementKind::Diode,
            nodes: vec![Node::Pin(0), Node::Pin(1)],
            params: params.map(|(k, v)| (k.to_string(), v)).into(),
            bind: Default::default(),
        };
        let i = diode_current(&e, 3.3, 1000.0);
        let v = 2.0 * VT * (i / 1e-20f64).ln_1p_() + 1005.0 * i;
        assert!((v - 3.3).abs() < 1e-9, "{v}");
        assert_eq!(diode_current(&e, -1.0, 10.0), 0.0);
    }
}
