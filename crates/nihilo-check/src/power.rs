//! Supplies: is everything powered, by something, with a voltage it survives?

use crate::facts::{Facts, Way};
use nihilo_ir::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub fn check(f: &Facts, out: &mut Diags) {
    unconnected(f, out);
    voltages(f, out);
    unfed(f, out);
    decoupled(f, out);
    loaded(f, out);
    clocked(f, out);
    contacts(f, out);
    turned(f, out);
    tied(f, out);
    doubled(f, out);
}

/// A chip that has power and no way to say anything, or half of an interface. Single pins may
/// well be left open: an alarm that nobody needs, the spare pins of a port expander.
fn silent(f: &Facts, id: PartId, out: &mut Diags) {
    let (def, pins) = (f.d.def(id), &f.d.parts[id].pins);
    let feeds = def.pins.iter().any(|p| p.kind == PinKind::PowerOut);
    if def.class == PartClass::Mcu {
        return;
    }
    let signal = |i: &usize| def.pins[*i].kind.is_digital() || def.pins[*i].kind == PinKind::Analog;
    // An input that floats and a pin that has to be wired have been told.
    let told = |i: &usize| def.pins[*i].required || (def.pins[*i].kind == PinKind::Input && def.pins[*i].pull_ohms.is_none());
    let names = |open: &[usize]| open.iter().map(|i| def.pins[*i].name.as_str()).collect::<Vec<_>>().join(", ");
    let signals: Vec<usize> = (0..pins.len()).filter(signal).collect();
    let open = |all: &mut dyn Iterator<Item = usize>| all.filter(|i| pins[*i].is_none() && !told(i)).collect::<Vec<usize>>();
    // The lines of a pair are passive, and to a socket or a module they are signals like the others.
    let paired = matches!(def.class, PartClass::Connector | PartClass::Module)
        && def.pins.iter().zip(pins).any(|(p, net)| p.kind == PinKind::Passive && net.is_some());
    if signals.iter().all(|i| pins[*i].is_none()) {
        let open = open(&mut signals.into_iter());
        if !feeds && !paired && !open.is_empty() {
            let text = format!("{} has power, but nothing is wired to its signals: {}", f.path(id), names(&open));
            out.push(f.about(Diag::warning("C002", text), id).help("wire them, or leave the part out"));
        }
        return;
    }
    for port in &def.ports {
        let open = open(&mut port.roles.iter().map(|(_, pin)| *pin));
        if !open.is_empty() && port.roles.iter().any(|(_, pin)| pins[*pin].is_some()) {
            let text = format!("only a part of {}.{} is wired: {} leads nowhere", f.path(id), port.name, names(&open));
            out.push(f.about(Diag::warning("C002", text), id).help(format!(
                "wire the whole port, `mcu.i2c(bus) -- {}.{}`",
                f.path(id),
                port.name
            )));
        }
    }
}

/// Whether a supply of the part lies on a net that is told to have more than `volts`.
fn supplied_above(f: &Facts, id: PartId, volts: f64) -> bool {
    let pins = f.d.def(id).pins.iter().zip(&f.d.parts[id].pins);
    pins.filter(|(p, _)| p.kind == PinKind::PowerIn).any(|(_, n)| n.is_some_and(|n| f.d.nets[n].volts.is_some_and(|v| v > volts)))
}

/// Voltage of the part's own ground, not 0 for one that watches the upper of two cells.
fn stands_at(f: &Facts, id: PartId) -> f64 {
    let pins = f.d.def(id).pins.iter().zip(&f.d.parts[id].pins).filter(|(p, _)| p.kind == PinKind::Ground);
    let lowest = pins.map(|(_, n)| n.and_then(|n| f.d.nets[n].volts).unwrap_or(0.0)).fold(f64::INFINITY, f64::min);
    if lowest.is_finite() && lowest > 0.0 && supplied_above(f, id, lowest) { lowest } else { 0.0 }
}

fn unconnected(f: &Facts, out: &mut Diags) {
    for (id, p) in f.d.delivered_parts() {
        let def = f.d.def(id);
        let connected = p.pins.iter().filter(|n| n.is_some()).count();
        if connected == 0 && !def.pins.is_empty() && !f.d.is_bare(id) {
            out.push(f.about(Diag::warning("C002", format!("{} is not wired to anything", p.path)), id));
            continue;
        }
        for (pin, net) in def.pins.iter().zip(&p.pins) {
            let name = format!("{}.{}", p.path, pin.name);
            match (pin.kind, net) {
                (_, None) if pin.optional => {}
                (PinKind::PowerIn | PinKind::Ground, None) => {
                    let lacks = if pin.kind == PinKind::Ground { "is not wired to ground" } else { "has no supply" };
                    out.push(
                        f.about(Diag::error("C001", format!("{name} {lacks}")), id)
                            .about(name)
                            .help("wire it, even if another pin of the same part is wired already"),
                    );
                }
                // What watches the upper of two cells stands on the lower one, and its supply lies above that.
                (PinKind::Ground, Some(n)) if f.d.nets[*n].volts.is_some_and(|v| v != 0.0 && !supplied_above(f, id, v)) => {
                    let net = &f.d.nets[*n];
                    let text = format!("{name} is on {}, which has {}", net.name, format_si(net.volts.unwrap_or(0.0), Unit::Volt));
                    out.push(f.about(Diag::error("C001", text), id).about(name).about(&net.name).help("wire it to ground"));
                }
                (_, None) if pin.required => out.push(
                    f.about(Diag::error("C001", format!("{name} must be connected")), id)
                        .about(name)
                        .help(format!("{} does not work without it", def.name)),
                ),
                (PinKind::NoConnect, Some(n)) => out
                    .push(f.about(Diag::error("C001", format!("{name} must stay unconnected")), id).about(name).about(&f.d.nets[*n].name)),
                (PinKind::Input, None) if pin.pull_ohms.is_none() => out.push(
                    f.about(Diag::error("C011", format!("input {name} floats: it is wired to nothing")), id)
                        .about(name)
                        .help("tie it to a supply, to ground, or to what is meant to drive it"),
                ),
                (PinKind::Passive, None) if def.pins.len() == 2 => {
                    out.push(f.about(Diag::warning("C002", format!("{name} leads nowhere")), id).about(name));
                }
                _ => {}
            }
        }
        silent(f, id, out);
    }
    for n in &f.d.nets {
        outside_only(f, n, out);
        let ([only], NetKind::Signal) = (n.pins.as_slice(), n.kind) else { continue };
        let def = f.d.def(only.part);
        // The last in a row of modules has an output to spare.
        let spare = n.name.contains('.') && def.pins[only.pin].kind == PinKind::Output;
        if !def.is_virtual() && def.class != PartClass::TestPoint && !spare {
            out.push(
                Diag::warning("C002", format!("net {} ends at {}", n.name, f.d.pin_path(*only)))
                    .at_opt(n.origin.as_ref())
                    .about(&n.name)
                    .help("wire its other end or remove it"),
            );
        }
    }
}

/// A cable that ends at a contact with nothing behind it: the simulated world is wired to it and the
/// board is not. A whole interface may bring lines that this device has no use for.
fn outside_only(f: &Facts, n: &Net, out: &mut Diags) {
    let (outside, own): (Vec<PinRef>, Vec<PinRef>) = n.pins.iter().partition(|r| f.d.def(r.part).is_virtual());
    let ([contact], [first, ..]) = (own.as_slice(), outside.as_slice()) else { return };
    let def = f.d.def(contact.part);
    if def.class != PartClass::Connector || def.ports.iter().any(|p| p.roles.iter().any(|(_, pin)| *pin == contact.pin)) {
        return;
    }
    let (name, theirs) = (f.d.pin_path(*contact), f.d.pin_path(*first));
    out.push(
        Diag::warning("C002", format!("{theirs} is wired to {name}, and on the board nothing is"))
            .at_opt(n.origin.as_ref())
            .about(&name)
            .help(format!("wire {name} on the board, or take the wire out of the harness")),
    );
}

/// What feeds a net promises to keep it at: its one regulator, or the socket it comes from.
pub fn kept_at(f: &Facts, id: NetId) -> Option<(PinRef, Range)> {
    let net = &f.d.nets[id];
    let pin = |r: &PinRef| &f.d.def(r.part).pins[r.pin];
    let makes = |r: &&PinRef| pin(r).kind == PinKind::PowerOut && !bridged(f, net, r);
    let mut own = net.pins.iter().filter(makes).filter(|r| !f.d.def(r.part).is_virtual());
    match (own.next(), own.next()) {
        (None, _) => from_socket(f, id).or_else(|| {
            let mut makers = net.pins.iter().filter(makes);
            let one = *makers.next().filter(|_| makers.next().is_none())?;
            Some((one, f.works_at(one).filter(|made| made.min > 0.0)?))
        }),
        // What starts at nothing is no promise: a switch passes on what it gets, a charger follows
        // its cell, and may have found an empty one, but does not go below that.
        (Some(one), None) => {
            let made = adjustable(f, *one, id).or_else(|| f.works_at(*one))?;
            let least = f.cell(id).map_or(made.min, |cell| made.min.max(cell.params["v0"]));
            (least > 0.0).then_some((*one, Range { min: least, ..made }))
        }
        _ => None,
    }
}

/// Worst-corner output voltage of an adjustable linear regulator (`Lm317`, `Ams1117Adj`, ...)
/// whose `ldo` element regulates between its output and an external analog ADJ pin:
/// `VOUT = Vref * (1 + R2 / R1) + Iadj * R2`. Returns `None` when the divider is not a plain
/// resistor network to output and ground, so callers fall back to the pin's full operating range.
fn adjustable(f: &Facts, out_pin: PinRef, out_net: NetId) -> Option<Range> {
    let (p, def) = (&f.d.parts[out_pin.part], f.d.def(out_pin.part));
    if def.class != PartClass::Regulator {
        return None;
    }
    let op = f.works_at(out_pin)?;
    let reaches_out = |node: &Node| {
        match node {
        Node::Pin(i) => *i == out_pin.pin,
        Node::Internal(name) => p.elements.iter().any(|r| {
            r.kind == ElementKind::Resistor
                && (matches!((r.nodes.first(), r.nodes.get(1)), (Some(Node::Internal(a)), Some(Node::Pin(b))) if a == name && *b == out_pin.pin)
                    || matches!((r.nodes.first(), r.nodes.get(1)), (Some(Node::Pin(b)), Some(Node::Internal(a))) if a == name && *b == out_pin.pin))
        }),
    }
    };
    let ldo = p.elements.iter().find(|e| {
        e.kind == ElementKind::Ldo
            && e.nodes.get(1).is_some_and(reaches_out)
            && matches!(e.nodes.get(2), Some(Node::Pin(a)) if def.pins[*a].kind == PinKind::Analog)
    })?;
    let Node::Pin(adj_pin) = ldo.nodes[2] else { return None };
    let adj_net = p.pins[adj_pin]?;
    let vref_nom = *ldo.params.get("volts")?;
    if !(vref_nom > 0.0 && op.min.is_finite() && op.max.is_finite()) {
        return None;
    }
    // Reference tolerance from `operating.min` when tighter than 15 % (LM317: 1.20 V -> ±4 %,
    // AMS1117-ADJ: 1.2125 V -> ±3 %), at least ±2 % otherwise.
    let vref_delta = if op.min < vref_nom && vref_nom - op.min <= 0.15 * vref_nom { vref_nom - op.min } else { 0.02 * vref_nom };
    let (vref_min, vref_max) = (vref_nom - vref_delta, vref_nom + vref_delta);
    // Datasheet worst-case adjust current is up to ~2.2x typical (LM317: 50->100 uA, AMS1117: 55->120 uA).
    let iadj_max = ldo.params.get("iq").copied().unwrap_or(0.0).max(0.0) * 2.2;

    if f.d.nets[adj_net].kind == NetKind::Ground {
        return Some(Range::new(vref_min.clamp(op.min, op.max), vref_max.clamp(op.min, op.max)));
    }
    let allowed_on_adj = |r: &PinRef| {
        r.part == out_pin.part || matches!(f.d.def(r.part).class, PartClass::Resistor | PartClass::Capacitor | PartClass::TestPoint)
    };
    if !f.d.nets[adj_net].pins.iter().all(allowed_on_adj) {
        return None;
    }
    let res_bounds = |part: PartId, ohms: f64| {
        let tol = f.d.parts[part].params.get("tolerance").map_or(0.05, |q| q.value).clamp(0.0, 0.5);
        (ohms * (1.0 - tol), ohms * (1.0 + tol))
    };
    let (mut g1_min, mut g1_max) = (0.0_f64, 0.0_f64);
    let (mut g2_min, mut g2_max) = (0.0_f64, 0.0_f64);
    for (part, ohms, mut cur) in f.resistors(adj_net) {
        if f.d.def(part).class != PartClass::Resistor || ohms <= 0.0 {
            return None;
        }
        let (mut lo, mut hi) = res_bounds(part, ohms);
        let mut prev = adj_net;
        let mut seen = BTreeSet::from([adj_net]);
        loop {
            if cur == out_net {
                g1_min += 1.0 / hi;
                g1_max += 1.0 / lo;
                break;
            }
            if f.d.nets[cur].kind == NetKind::Ground {
                g2_min += 1.0 / hi;
                g2_max += 1.0 / lo;
                break;
            }
            if !seen.insert(cur) {
                return None;
            }
            let pins = &f.d.nets[cur].pins;
            if pins.len() != 2 || !pins.iter().all(|r| f.d.def(r.part).class == PartClass::Resistor) {
                return None;
            }
            let next: Vec<(PartId, f64, NetId)> = f.resistors(cur).filter(|(_, _, to)| *to != prev).collect();
            let [(np, nohms, nto)] = next.as_slice() else { return None };
            if *nohms <= 0.0 {
                return None;
            }
            let (nlo, nhi) = res_bounds(*np, *nohms);
            lo += nlo;
            hi += nhi;
            prev = cur;
            cur = *nto;
        }
    }
    if !(g1_min > 0.0 && g2_min > 0.0) {
        return None;
    }
    let (r1_min, r1_max) = (1.0 / g1_max, 1.0 / g1_min);
    let (r2_min, r2_max) = (1.0 / g2_max, 1.0 / g2_min);
    let low = vref_min * (1.0 + r2_min / r1_max);
    let high = vref_max * (1.0 + r2_max / r1_min) + iadj_max * r2_max;
    Some(Range::new(low.clamp(op.min, op.max), high.clamp(op.min, op.max)))
}

/// The contact of a socket, or the plus of a battery, that this net comes from, straight or through fuses and coils, and
/// what may come in there. A net meant for another voltage, that of a charger that was asked for more, is not what it speaks of.
fn from_socket(f: &Facts, id: NetId) -> Option<(PinRef, Range)> {
    let volts = f.d.nets[id].volts?;
    let (mut seen, mut next) = (BTreeSet::from([id]), VecDeque::from([id]));
    while let Some(net) = next.pop_front() {
        for r in &f.d.nets[net].pins {
            let (p, def) = (&f.d.parts[r.part], f.d.def(r.part));
            match def.class {
                PartClass::Connector => {
                    if let Some(range) = def.pins[r.pin].operating.filter(|range| range.contains(volts)) {
                        return Some((*r, range));
                    }
                }
                _ if def.pins[r.pin].kind == PinKind::PowerOut && net != id && (def.is_virtual() || f.is_plus(*r)) => {
                    if let Some(range) = f.works_at(*r).filter(|range| range.min > 0.0 && range.contains(volts)) {
                        return Some((*r, range));
                    }
                }
                PartClass::Fuse | PartClass::Inductor if def.pins.len() == 2 => {
                    next.extend(p.pins.iter().flatten().filter(|n| seen.insert(**n)));
                }
                _ => {}
            }
        }
    }
    None
}

/// What filters a supply is no larger.
const BRIDGE_OHMS: f64 = 10.0;

/// Many chips run without their own regulator when its output is wired to their supply: then it
/// delivers nothing.
fn bridged(f: &Facts, net: &Net, r: &PinRef) -> bool {
    let supply = |x: &PinRef| x.part == r.part && f.d.def(x.part).pins[x.pin].kind == PinKind::PowerIn;
    // A bead or a small resistor in front of either pin changes nothing.
    let near = |w: &Way| match w.element.kind {
        ElementKind::Resistor => w.element.params["ohms"] <= BRIDGE_OHMS,
        ElementKind::Inductor => true,
        _ => false,
    };
    let own = f.d.parts[r.part].pins[r.pin];
    net.pins.iter().any(supply)
        || own.is_some_and(|n| f.ways(n).iter().filter(|w| near(w) && w.part != r.part).any(|w| f.d.nets[w.to].pins.iter().any(supply)))
}

/// Said once for the net, with the supply that it comes from if there is a way to one.
fn undeclared(f: &Facts, id: NetId, out: &mut Diags) {
    let net = &f.d.nets[id];
    let takers: Vec<PinRef> = f.d.pins_on(id).filter(|(_, p)| p.kind == PinKind::PowerIn).map(|(r, _)| r).collect();
    let Some(first) = takers.first() else { return };
    let names: Vec<String> = takers.iter().map(|r| f.d.pin_path(*r)).collect();
    let are = if names.len() > 1 { "are" } else { "is" };
    let text = format!("{} {are} powered by {}, whose voltage is unknown", names.join(", "), net.name);
    let mut d = f.about(Diag::warning("C005", text), first.part).about(&net.name);
    for name in &names {
        d = d.about(name);
    }
    let (example, from) = match origin_of(f, id) {
        Some((volts, from, through)) => (
            volts,
            format!(
                "; it comes from {} through {}",
                f.d.nets[from].name,
                through.iter().map(|p| f.path(*p)).collect::<Vec<_>>().join(", ")
            ),
        ),
        None => (3.3, String::new()),
    };
    let example = format_si(example, Unit::Volt);
    out.push(d.help(format!("declare it, for example `net {} {example}`{from}", net.name.replace('.', "_"))));
}

/// The nearest supply of known voltage whose current reaches this net, and the parts on the way.
fn origin_of(f: &Facts, id: NetId) -> Option<(f64, NetId, Vec<PartId>)> {
    let (mut seen, mut queue) = (BTreeSet::from([id]), VecDeque::from([(id, Vec::new())]));
    while let Some((at, way)) = queue.pop_front() {
        if let Some(volts) = f.d.nets[at].volts.filter(|v| *v > 0.0) {
            return Some((volts, at, way));
        }
        for w in f.ways(at) {
            let lets_in = match w.element.kind {
                ElementKind::Diode => !w.forward,
                ElementKind::Resistor => w.element.params["ohms"] <= SUPPLY_OHMS,
                ElementKind::Inductor => true,
                _ => false,
            };
            if lets_in && f.d.nets[w.to].kind != NetKind::Ground && seen.insert(w.to) {
                queue.push_back((w.to, [vec![w.part], way.clone()].concat()));
            }
        }
    }
    None
}

fn voltages(f: &Facts, out: &mut Diags) {
    for (id, net) in f.d.nets.iter().enumerate() {
        let maker = kept_at(f, id);
        if net.volts.is_none() {
            undeclared(f, id, out);
        }
        for r in &net.pins {
            let def = &f.d.def(r.part).pins[r.pin];
            let name = f.d.pin_path(*r);
            let Some(v) = net.volts else { continue };
            // All that a document says is counted from the part's own ground.
            let floor = stands_at(f, r.part);
            let v = v - floor;
            let maker = maker.map(|(from, made)| (from, Range { min: made.min - floor, max: made.max - floor }));
            let show = |x| format_si(x, Unit::Volt);
            let ceiling = [def.absolute.map(|a| a.max), def.absolute_over_supply.and_then(|o| Some(o + f.cell_volts(*r)? - floor))]
                .into_iter()
                .flatten()
                .fold(f64::INFINITY, f64::min);
            let most = maker.map_or(v, |(_, made)| made.max.max(v));
            if v <= ceiling && most > ceiling {
                let (from, _) = maker.expect("it is what makes more than the nominal voltage");
                let text = format!("{name} may get {} from {} and does not survive that", show(most), f.d.pin_path(from));
                let socket = f.d.def(from.part).class == PartClass::Connector;
                let way = if socket { "; feed it from a regulator, or take a part that bears more" } else { "" };
                out.push(
                    f.about(Diag::error("C004", text), r.part)
                        .about(name)
                        .about(&net.name)
                        .help(format!("its absolute maximum is {}{way}", show(ceiling))),
                );
            } else if v > ceiling || def.absolute.is_some_and(|a| v < a.min) {
                out.push(
                    f.about(Diag::error("C004", format!("{} on {name} destroys it", show(v))), r.part)
                        .about(name)
                        .about(&net.name)
                        .help(format!("its absolute maximum is {}", show(ceiling))),
                );
            } else if def.kind == PinKind::PowerIn
                && let Some(range) = def.operating
                && !range.contains(v)
            {
                out.push(
                    f.about(Diag::error("C003", format!("{name} gets {} but needs {}", show(v), range.show(Unit::Volt))), r.part)
                        .about(name)
                        .about(&net.name),
                );
            } else if def.kind == PinKind::PowerIn
                && let (Some(range), Some((from, made))) = (def.operating, maker)
                && !(range.contains(made.min) && range.contains(made.max))
            {
                let verb = if f.d.def(from.part).class == PartClass::Connector { "brings" } else { "makes" };
                let (from, made, range) = (f.d.pin_path(from), made.show(Unit::Volt), range.show(Unit::Volt));
                out.push(
                    f.about(Diag::warning("C003", format!("{from} {verb} {made}, and {name} needs {range}")), r.part)
                        .about(name)
                        .about(&net.name)
                        .help("not every device made will work as its datasheet says; feed it from another supply"),
                );
            }
        }
    }
}

/// Whether the part stands on this net: a ground, unless its own ground pins are wired to other nets only.
fn is_own_ground(f: &Facts, part: PartId, net: NetId) -> bool {
    let pins = f.d.def(part).pins.iter().zip(&f.d.parts[part].pins);
    let own: Vec<NetId> = pins.filter(|(def, _)| def.kind == PinKind::Ground).filter_map(|(_, n)| *n).collect();
    let is_ground = |n: NetId| f.d.nets[n].kind == NetKind::Ground;
    if own.is_empty() || own.iter().any(|n| is_ground(*n)) { is_ground(net) } else { own.contains(&net) }
}

/// The capacitors that datasheets ask for. The compiler adds those that are missing, but
/// a search or a `value` can make one too small, and whoever adds more can add too much.
fn decoupled(f: &Facts, out: &mut Diags) {
    for (id, p) in f.d.real_parts() {
        for need in &f.d.def(id).needs {
            let Need::Decoupling { pin, to, farads, at_most, esr, .. } = *need else { continue };
            let Some(net) = p.pins[pin] else { continue };
            let is_end = |n: NetId| to.map_or_else(|| is_own_ground(f, id, n), |to| p.pins[to] == Some(n));
            let (name, show) = (f.d.pin_path(PinRef { part: id, pin }), |x| format_si(x, Unit::Farad));
            if let Some(to) = to {
                if p.pins[to] == Some(net) {
                    let other = f.d.pin_path(PinRef { part: id, pin: to });
                    let text =
                        format!("{name} and {other} are on the same net ({}), so no capacitor can lie between them", f.d.nets[net].name);
                    let help = format!("give {name} its own net and put {} between {name} and {other}", show(farads));
                    out.push(f.about(Diag::error("C015", text), id).about(name).about(other).about(&f.d.nets[net].name).help(help));
                    continue;
                }
                astray(f, (id, pin, to), farads, out);
            }
            let all: Vec<(PartId, f64)> = capacitors(f, net, is_end).collect();
            let sum: f64 = all.iter().map(|c| c.1).sum();
            if let Some(most) = at_most
                && sum > most * (1.0 + 1e-9)
                && let Some((c, _)) = all.iter().max_by(|a, b| a.1.total_cmp(&b.1))
            {
                let text = format!("{} is on {name}, which bears {} at most", show(sum), show(most));
                let d = Diag::error("C015", text).help("it charges or swings too slowly for the part: take smaller ones, or fewer");
                out.push(f.about(d, *c).about(name.clone()));
            }
            // The largest that belongs to the pin.
            let near =
                |h: &PlacementHint| matches!(h, PlacementHint::Near { part: q, pin: x, .. } if *q == id && x.is_none_or(|x| x == pin));
            let own = all.iter().filter(|(c, _)| f.d.parts[*c].hints.iter().any(near)).max_by(|a, b| a.1.total_cmp(&b.1));
            let Some(&(c, there)) = own else { continue };
            // The compiler takes half of it for enough, too.
            if there < 0.5 * farads {
                let text = format!("{} has {}, but {name} asks for {}", f.path(c), show(there), show(farads));
                out.push(f.about(Diag::error("C015", text), c).about(name.clone()).help(format!(
                    "give {} {} or more",
                    f.path(c),
                    show(farads)
                )));
            }
            let has = f.d.parts[c].elements.iter().find(|e| e.kind == ElementKind::Capacitor).map(|e| e.params["esr"]);
            if let (Some(range), Some(has)) = (esr, has)
                && !range.contains(has)
            {
                let ohms = |x| format_si(x, Unit::Ohm);
                let text = format!("{} has {} in series, but {name} is stable with {}", f.path(c), ohms(has), range.show(Unit::Ohm));
                let help =
                    if has < range.min { "add a resistor in series, or take another kind of capacitor" } else { "take a ceramic one" };
                out.push(f.about(Diag::error("C015", text), c).about(name).help(help));
            }
        }
    }
}

/// A capacitor of a bootstrap or a charge pump that hangs with its other end somewhere else. The compiler
/// adds the right one all the same, and the wrong one is charged anew at every edge.
fn astray(f: &Facts, (id, pin, to): (PartId, usize, usize), farads: f64, out: &mut Diags) {
    let p = &f.d.parts[id];
    let (Some(net), Some(right)) = (p.pins[pin], p.pins[to]) else { return };
    // Behind a supply anybody may have a capacitor.
    if f.d.nets[net].kind != NetKind::Signal {
        return;
    }
    let between = |a: usize, b: Option<usize>, x: NetId| {
        p.pins[a] == Some(net) && b.map_or(f.d.nets[x].kind == NetKind::Ground, |b| p.pins[b] == Some(x))
            || b.is_some_and(|b| p.pins[b] == Some(net) && p.pins[a] == Some(x))
    };
    let asked = |x: NetId| f.d.def(id).needs.iter().any(|n| matches!(n, Need::Decoupling { pin, to, .. } if between(*pin, *to, x)));
    for (c, there) in capacitors(f, net, |n| n != net && n != right && !asked(n)) {
        // Small ones are snubbers and filters.
        if there < 0.5 * farads {
            continue;
        }
        let Some(other) = f.d.parts[c].pins.iter().flatten().find(|n| **n != net) else { continue };
        let (name, wanted) = (f.d.pin_path(PinRef { part: id, pin }), f.d.pin_path(PinRef { part: id, pin: to }));
        let text = format!("{} leads from {name} to {}, but {name} asks for its capacitor to {wanted}", f.path(c), f.d.nets[*other].name);
        let help = format!("wire the other end to {wanted}, or leave it out: the compiler adds what the datasheet asks for");
        out.push(f.about(Diag::error("C015", text), c).about(name).help(help));
    }
}

/// What tracks and pins add between the ends of a crystal, farads. An estimate.
const STRAY: (f64, f64) = (2e-12, 7e-12);
/// How far the load may be off. For 12 pF, 3 pF of shunt and 7 fF of motional capacitance a tenth
/// moves the frequency by about 17 ppm, as much as a common crystal is allowed anyway.
const LOAD_OFF: f64 = 0.1;

/// The capacitors around a crystal are in series for it: two of 20 pF are 10 pF.
fn loaded(f: &Facts, out: &mut Diags) {
    let show = |x| format_si(x, Unit::Farad);
    for (id, p) in f.d.real_parts() {
        for need in &f.d.def(id).needs {
            let Need::Load { pins: (a, b), farads } = *need else { continue };
            let (Some(a), Some(b)) = (p.pins[a], p.pins[b]) else { continue };
            let sum = |net, is_end: &dyn Fn(NetId) -> bool| capacitors(f, net, is_end).map(|c| c.1).sum::<f64>();
            let ground = |n: NetId| f.d.nets[n].kind == NetKind::Ground;
            let (at_a, at_b) = (sum(a, &ground), sum(b, &ground));
            let series = if at_a > 0.0 && at_b > 0.0 { at_a * at_b / (at_a + at_b) } else { 0.0 };
            let there = series + sum(a, &|n| n == b);
            if there + STRAY.1 >= farads * (1.0 - LOAD_OFF) && there + STRAY.0 <= farads * (1.0 + LOAD_OFF) {
                continue;
            }
            // Two alike, with the middle of what the board may add.
            let each = 2.0 * (farads - (STRAY.0 + STRAY.1) / 2.0);
            let text = format!(
                "{} wants {} between its ends, and the capacitors there make {} with what the board adds",
                f.path(id),
                show(farads),
                Range::new(there + STRAY.0, there + STRAY.1).show(Unit::Farad)
            );
            let d = Diag::warning("C061", text);
            let help = if each > 0.0 { format!("about {} from each end to ground", show(each)) } else { "take them away".into() };
            out.push(f.about(d.help(help), id));
        }
    }
}

/// A chip told to run from a crystal waits for it for ever where there is none, and one that runs otherwise
/// has every baud rate and every delay wrong.
fn clocked(f: &Facts, out: &mut Diags) {
    let show = |x| format_si(x, Unit::Hertz);
    for (id, p) in f.d.real_parts() {
        let def = f.d.def(id);
        for need in &def.needs {
            let Need::Crystal { pins: (a, b), param } = *need else { continue };
            let name = &def.params[param];
            let wanted = p.params.get(name).map_or(0.0, |q| q.value);
            // One of the two ends may have a resistor in between, which spares the crystal.
            let near = |pin: usize| -> Vec<NetId> {
                let signal = |n: &NetId| f.d.nets[*n].kind == NetKind::Signal;
                p.pins[pin].iter().flat_map(|&n| f.resistors(n).map(|(_, _, far)| far).chain([n])).filter(signal).collect()
            };
            let (one, other) = (near(a), near(b));
            let between = |x: &Part| {
                let on = |side: &[NetId], pin: &Option<NetId>| pin.is_some_and(|n| side.contains(&n));
                x.pins
                    .iter()
                    .enumerate()
                    .any(|(i, u)| on(&one, u) && x.pins.iter().enumerate().any(|(k, v)| k != i && u != v && on(&other, v)))
            };
            let crystal = f.d.real_parts().find(|(c, x)| f.d.def(*c).class == PartClass::Crystal && between(x));
            let ends = format!("{} and {}", def.pins[a].name, def.pins[b].name);
            let hertz = crystal.and_then(|(_, x)| x.value).filter(|v| v.unit == Unit::Hertz).map(|v| v.value);
            let (text, help) = match (crystal, hertz) {
                (None, _) if wanted > 0.0 => (
                    format!("{} is to run from a crystal of {}, and there is none between {ends}", f.path(id), show(wanted)),
                    format!("put one there with a capacitor at each end, or leave `{name}` out: the chip has a clock of its own"),
                ),
                (Some((c, _)), _) if wanted == 0.0 => (
                    format!("{} does not know of the crystal {} between {ends} and runs from its own clock", f.path(id), f.path(c)),
                    format!("say its frequency: `{name}: {}`", hertz.map_or("8MHz".into(), |h| format_si(h, Unit::Hertz).replace(' ', ""))),
                ),
                (Some((c, _)), Some(there)) if (there / wanted - 1.0).abs() > 1e-6 => (
                    format!("{} is told of {}, and its crystal {} has {}", f.path(id), show(wanted), f.path(c), show(there)),
                    format!("`{name}: {}`", show(there).replace(' ', "")),
                ),
                _ => continue,
            };
            let d = if wanted > 0.0 { Diag::error("C065", text) } else { Diag::warning("C065", text) };
            out.push(f.about(d.help(help), id));
        }
    }
}

/// Between the contacts of a connector or a switch stands what their nets have.
fn contacts(f: &Facts, out: &mut Diags) {
    for (id, p) in f.d.real_parts() {
        let def = f.d.def(id);
        let (PartClass::Connector | PartClass::Switch, Some(max)) = (def.class, def.ratings.volts) else { continue };
        let volts = |n: &NetId| if f.d.nets[*n].kind == NetKind::Ground { Some(0.0) } else { f.d.nets[*n].volts };
        let all: Vec<f64> = p.pins.iter().flatten().filter_map(volts).collect();
        let between = all.iter().copied().fold(f64::NEG_INFINITY, f64::max) - all.iter().copied().fold(f64::INFINITY, f64::min);
        if between > max {
            let show = |v| format_si(v, Unit::Volt);
            let text = format!("{} stands between the contacts of {}, which is made for {}", show(between), f.path(id), show(max));
            out.push(f.about(Diag::error("C004", text), id).help("take one with a higher rating"));
        }
    }
}

/// What bears its voltage in one direction only, between nets whose voltages are known.
fn turned(f: &Facts, out: &mut Diags) {
    let volts = |n: NetId| if f.d.nets[n].kind == NetKind::Ground { Some(0.0) } else { f.d.nets[n].volts };
    for (id, p) in f.d.real_parts() {
        let def = f.d.def(id);
        for need in &def.needs {
            let Need::Polarity { pins: (plus, minus), reverse } = *need else { continue };
            let (Some(high), Some(low)) = (p.pins[plus], p.pins[minus]) else { continue };
            let (Some(at_plus), Some(at_minus)) = (volts(high), volts(low)) else { continue };
            // The nets are nominal: below a millivolt they are the same.
            if at_minus - at_plus > reverse + 1e-3 {
                let name = |pin: usize| &def.pins[pin].name;
                let text = format!(
                    "{} is the wrong way round: its {} is at {} and its {} at {}",
                    f.path(id),
                    name(plus),
                    format_si(at_plus, Unit::Volt),
                    name(minus),
                    format_si(at_minus, Unit::Volt)
                );
                let help = format!("{} belongs on {}, {} on {}", name(plus), f.d.nets[low].name, name(minus), f.d.nets[high].name);
                out.push(f.about(Diag::error("C018", text).help(help), id));
            }
        }
    }
}

/// Pins for the maker's own tests, and those that choose something nobody else may choose.
fn tied(f: &Facts, out: &mut Diags) {
    for (id, p) in f.d.real_parts() {
        let def = f.d.def(id);
        for need in &def.needs {
            let Need::Tie { pin, to } = *need else { continue };
            let Some(wanted) = p.pins[to] else { continue };
            let there = p.pins[pin].is_some_and(|n| n == wanted || f.resistors(n).any(|(_, _, far)| far == wanted));
            if !there {
                let (name, other) = (f.d.pin_path(PinRef { part: id, pin }), &f.d.nets[wanted].name);
                let is = p.pins[pin].map_or("is open".to_string(), |n| format!("is on {}", f.d.nets[n].name));
                let text = format!("{name} {is}; the maker wants it on the net of {}", def.pins[to].name);
                out.push(f.about(Diag::error("C019", text), id).about(&name).help(format!("`{name} -- {other}`")));
            }
        }
    }
}

/// The capacitors between this net and the other end, and their farads.
fn capacitors(f: &Facts, net: NetId, is_end: impl Fn(NetId) -> bool) -> impl Iterator<Item = (PartId, f64)> {
    f.d.real_parts()
        .filter(|(c, _)| f.d.def(*c).class == PartClass::Capacitor)
        .filter(move |(_, x)| x.pins.contains(&Some(net)) && x.pins.iter().flatten().any(|n| is_end(*n)))
        .filter_map(|(c, x)| Some((c, x.value?.value)))
}

/// Two that deliver into one net drive their currents into each other.
fn doubled(f: &Facts, out: &mut Diags) {
    let delivers = |r: &&PinRef| {
        let def = f.d.def(r.part);
        let host = |p: &PortDef| p.interface == Interface::Usb && p.roles.iter().any(|(role, pin)| role == "vbus" && *pin == r.pin);
        // What starts at nothing passes on what it gets. Where a cell lies it is a charger, and two of them are two sources.
        let charges = || f.d.parts[r.part].pins[r.pin].is_some_and(|net| f.cell(net).is_some());
        let passes = def.pins[r.pin].operating.is_some_and(|made| made.min <= 0.0) && !charges();
        let is_source = (def.pins[r.pin].kind == PinKind::PowerOut && !passes)
            || (def.class == PartClass::Connector && def.ports.iter().any(host))
            || f.is_plus(**r);
        is_source && !def.is_virtual()
    };
    let socket = |r: &&PinRef| delivers(r) && f.d.def(r.part).class == PartClass::Connector;
    for net in f.d.nets.iter().filter(|n| n.kind != NetKind::Ground) {
        let mut parts: BTreeSet<PartId> = net.pins.iter().filter(|r| delivers(r) && !bridged(f, net, r)).map(|r| r.part).collect();
        // A holder gives what the cell in it gives: beside a cell it is no source of its own.
        let has_cell = |p: &PartId| f.d.parts[*p].elements.iter().any(|e| e.kind == ElementKind::Battery);
        if parts.iter().any(has_cell) {
            parts.retain(|p| f.d.def(*p).class != PartClass::Battery || has_cell(p));
        }
        // A diode keeps what is behind it from being fed, and not the one that lies on the net itself.
        if let [only] = Vec::from_iter(&parts).as_slice()
            && let Some((other, through)) = fed_through(f, net, **only)
            && !is_charged(f, **only, other)
        {
            let computer = if net.pins.iter().any(|r| socket(&r)) { "the computer at " } else { "" };
            let at = f.path(**only);
            let text = format!("{} feeds {} through {}, and with it {computer}{at}", f.path(other), net.name, f.path(through));
            let help = format!("put a diode or a switch behind {at}, too, so that nothing flows into it");
            out.push(f.about(Diag::warning("C016", text).help(help), through).about(&net.name));
        }
        // A cell takes what its charger gives. Two cells fill each other.
        let cells: Vec<PartId> = parts.iter().copied().filter(|p| f.d.def(*p).class == PartClass::Battery).collect();
        if let [cell] = cells[..] {
            parts.remove(&cell);
        }
        let Some(last) = parts.pop_last().filter(|_| !parts.is_empty()) else { continue };
        let others: Vec<&str> = parts.iter().map(|&p| f.path(p)).collect();
        let text = format!("{} and {} both feed {}", others.join(", "), f.path(last), net.name);
        let help = "the stronger one feeds the other; join them through diodes or a switch, or use only one";
        out.push(f.about(Diag::warning("C016", text).help(help), last).about(&net.name));
    }
}

/// Whether one of the two is a cell and the other its charger, which starts at nothing: a fuse may lie between them.
fn is_charged(f: &Facts, a: PartId, b: PartId) -> bool {
    let cell = |id: PartId| f.d.def(id).class == PartClass::Battery;
    let starts_at_nothing = |p: &PinDef| p.kind == PinKind::PowerOut && p.operating.is_some_and(|made| made.min <= 0.0);
    let charger = |id: PartId| !cell(id) && f.d.def(id).pins.iter().any(starts_at_nothing);
    (cell(a) && charger(b)) || (cell(b) && charger(a))
}

/// Another source whose current a diode, a coil or a small resistor lets into this net, and the
/// last part on its way.
fn fed_through(f: &Facts, net: &Net, own: PartId) -> Option<(PartId, PartId)> {
    // A socket or a cell gets a current from whatever comes near its voltage, and so does a converter.
    let reaches = |n: NetId| matches!((f.d.nets[n].volts, net.volts), (Some(from), Some(to)) if from >= 0.9 * to);
    let start = f.d.nets.iter().position(|n| std::ptr::eq(n, net))?;
    // The diode inside of a regulator leads from its output to its input.
    let own_way = |p: PartId| f.d.def(p).is_virtual() || f.d.def(p).class == PartClass::Regulator;
    let (mut seen, mut queue) = (BTreeSet::from([start]), VecDeque::from([(start, None)]));
    while let Some((at, first)) = queue.pop_front() {
        for w in f.ways(at) {
            let lets_in = match w.element.kind {
                ElementKind::Diode => !w.forward,
                ElementKind::Resistor => w.element.params["ohms"] <= SUPPLY_OHMS,
                ElementKind::Inductor => true,
                _ => false,
            };
            if !lets_in || own_way(w.part) || f.d.nets[w.to].kind == NetKind::Ground || !seen.insert(w.to) {
                continue;
            }
            let through = first.unwrap_or(w.part);
            let gives = |r: PinRef, p: &PinDef| {
                let def = f.d.def(r.part);
                let usb = def.class == PartClass::Connector && def.ports.iter().any(|x| x.interface == Interface::Usb);
                p.kind == PinKind::PowerOut || f.is_plus(r) || (usb && p.kind != PinKind::Ground)
            };
            let source = f.d.pins_on(w.to).find(|(r, p)| r.part != own && reaches(w.to) && gives(*r, p) && !bridged(f, &f.d.nets[w.to], r));
            if let Some((r, _)) = source {
                return Some((r.part, through));
            }
            queue.push_back((w.to, Some(through)));
        }
    }
    None
}

/// More than this is a signal path, not a supply, unless what is behind it takes next to nothing.
pub const SUPPLY_OHMS: f64 = 100.0;

/// How a resistor feeds the net behind it.
#[derive(PartialEq)]
enum Through {
    Feeds,
    /// Somebody there does not say what it draws, and a milliampere would do no harm.
    Untold,
    Signal,
}

/// Up to a tenth of the voltage may be lost, and to a clamp all that it takes away.
fn through(f: &Facts, ohms: f64, from: NetId, to: NetId) -> Through {
    let takers = || f.d.pins_on(to).filter(|(_, p)| p.kind == PinKind::PowerIn);
    let at = |bv: f64| bv > 0.0 && f.d.nets[to].volts.is_none_or(|v| (bv / v - 1.0).abs() <= 0.1);
    let is_clamp = |w: &Way| w.element.kind == ElementKind::Diode && !w.forward && at(w.element.params["bv"]);
    let is_shunt = |r: PinRef| {
        let (def, p) = (f.d.def(r.part), &f.d.parts[r.part]);
        if def.class != PartClass::Regulator || def.pins[r.pin].name != "CATHODE" || def.pins.iter().any(|x| x.kind == PinKind::PowerIn) {
            return false;
        }
        let grounded = def.pin("ANODE").and_then(|a| p.pins[a]).is_some_and(|n| f.d.nets[n].kind == NetKind::Ground);
        let vref = p
            .elements
            .iter()
            .filter(|e| e.kind == ElementKind::Supply)
            .filter_map(|e| e.params.get("volts").copied())
            .fold(0.0_f64, f64::max);
        let max_v = def.pins[r.pin].absolute.map_or(f64::INFINITY, |a| a.max);
        grounded && vref > 0.0 && f.d.nets[to].volts.is_none_or(|v| v >= 0.9 * vref && v <= max_v)
    };
    if ohms <= SUPPLY_OHMS
        || f.ways(to).iter().any(|w| is_clamp(w) && f.d.nets[w.to].kind == NetKind::Ground)
        || f.d.pins_on(to).any(|(r, _)| is_shunt(r))
    {
        return Through::Feeds;
    }
    let sum: Option<f64> = takers().map(|(_, p)| p.draws_amps).sum();
    match (takers().next().is_some().then_some(sum), f.d.nets[to].volts.or(f.d.nets[from].volts)) {
        (Some(Some(i)), Some(v)) if i * ohms <= 0.1 * v => Through::Feeds,
        (Some(None), Some(v)) if 1e-3 * ohms <= 0.101 * v => Through::Untold,
        _ => Through::Signal,
    }
}

/// Every supply net must be reachable from something that delivers power.
fn unfed(f: &Facts, out: &mut Diags) {
    let mut fed: BTreeSet<NetId> = BTreeSet::new();
    let mut queue: VecDeque<NetId> = VecDeque::new();
    let nets_of = |part: PartId, kind: PinKind| {
        let pins = f.d.def(part).pins.iter().zip(&f.d.parts[part].pins);
        pins.filter(move |(p, _)| p.kind == kind).filter_map(|(_, n)| *n)
    };
    // A regulator gives nothing before it gets something.
    let passes_on = |part: PartId| nets_of(part, PinKind::PowerIn).next().is_some();
    let starved = |part: PartId, fed: &BTreeSet<NetId>| passes_on(part) && !nets_of(part, PinKind::PowerIn).any(|n| fed.contains(&n));
    for (id, net) in f.d.nets.iter().enumerate() {
        let source = net.pins.iter().any(|r| {
            let def = f.d.def(r.part);
            (def.pins[r.pin].kind == PinKind::PowerOut && !passes_on(r.part)) || def.class == PartClass::Connector
        }) || matches!(f.lives_on(id), Some((_, Ok(()))));
        if source && net.kind != NetKind::Ground && fed.insert(id) {
            queue.push_back(id);
        }
    }
    let mut untold = BTreeMap::new();
    while let Some(net) = queue.pop_front() {
        let mut next: Vec<NetId> =
            f.d.pins_on(net).filter(|(_, p)| p.kind == PinKind::PowerIn).flat_map(|(r, _)| nets_of(r.part, PinKind::PowerOut)).collect();
        for w in f.ways(net) {
            let passes = match w.element.kind {
                // The other way round it lets through what lies above its breakdown.
                ElementKind::Diode => {
                    let above = f.d.nets[net].volts.zip(f.d.nets[w.to].volts).map(|(a, b)| a - b);
                    w.forward || (w.element.params["bv"] > 0.0 && above.is_some_and(|v| v >= 0.8 * w.element.params["bv"]))
                }
                ElementKind::Resistor => match through(f, w.element.params["ohms"], net, w.to) {
                    Through::Untold => {
                        untold.entry(w.to).or_insert((w.part, w.element.params["ohms"]));
                        false
                    }
                    way => way == Through::Feeds,
                },
                _ => true,
            };
            if passes {
                next.push(w.to);
            }
        }
        for to in next {
            if f.d.nets[to].kind != NetKind::Ground && fed.insert(to) {
                queue.push_back(to);
            }
        }
        // Only what nothing else feeds hangs on a resistor of which nobody knows whether it will do.
        if queue.is_empty()
            && let Some((&to, &(part, ohms))) = untold.iter().find(|(to, _)| !fed.contains(to))
        {
            let net = &f.d.nets[to];
            let quiet = f.d.pins_on(to).find(|(_, p)| p.kind == PinKind::PowerIn && p.draws_amps.is_none());
            let who = quiet.map_or(String::new(), |(r, _)| f.d.pin_path(r));
            let text =
                format!("{} feeds {} through {}, and nothing says what {who} draws", f.path(part), net.name, format_si(ohms, Unit::Ohm));
            let help = format!(
                "a tenth of the voltage is lost at {}: say `draws` at the pin in the package, or take a resistor of up to {}",
                format_si(0.1 * net.volts.unwrap_or(0.0) / ohms, Unit::Ampere),
                format_si(SUPPLY_OHMS, Unit::Ohm)
            );
            out.push(Diag::warning("C006", text).at_opt(net.origin.as_ref()).about(&net.name).help(help));
            fed.insert(to);
            queue.push_back(to);
        }
    }
    for (id, net) in f.d.nets.iter().enumerate() {
        let used = f.d.pins_on(id).any(|(r, p)| {
            let def = f.d.def(r.part);
            !def.is_virtual() && def.class != PartClass::TestPoint && (net.kind == NetKind::Power || p.kind == PinKind::PowerIn)
        });
        // What a regulator would give is missed where it gets nothing itself.
        let follows = net.pins.iter().any(|r| f.d.def(r.part).pins[r.pin].kind == PinKind::PowerOut && starved(r.part, &fed));
        // The negative supply of a chip may lie on ground.
        if used && !follows && net.kind != NetKind::Ground && !fed.contains(&id) {
            let large = f.resistors(id).filter(|(_, _, to)| fed.contains(to)).min_by(|a, b| a.1.total_cmp(&b.1));
            let help = match large {
                Some((part, ohms, _)) => format!(
                    "{} with {} counts as a signal path: up to {} feed a supply, and more where all that hangs behind says with `draws` that it loses no more than a tenth of the voltage",
                    f.path(part),
                    format_si(ohms, Unit::Ohm),
                    format_si(SUPPLY_OHMS, Unit::Ohm)
                ),
                None => match f.lives_on(id) {
                    Some((_, Err(why))) => why,
                    _ => "it needs a connector, a regulator output or a path from another supply".into(),
                },
            };
            out.push(Diag::error("C006", format!("nothing feeds {}", net.name)).at_opt(net.origin.as_ref()).about(&net.name).help(help));
        }
    }
}

#[cfg(test)]
mod tests {
    use nihilo_ir::Design;
    use nihilo_lang::{Project, compile};
    use std::path::Path;

    fn design(source: &str) -> Design {
        let mut project = Project::detached();
        project.registry.add_dir(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../registry")));
        project.overlay.insert("hw/main.nhl".into(), source.into());
        let c = compile(&project);
        c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
    }

    #[test]
    fn decoupling_refuses_same_net() {
        let buck_short = design(
            r#"
            use passive
            use connector/screw-terminal
            use power/ap63205
            use inductor/fxl0630
            device BuckShort {
                net V12 12V
                net V5 5V
                net SW
                net GND ground
                j: Screw2
                j.P1 -- V12
                j.P2 -- GND
                u: Ap63205
                u.VIN -- V12
                u.EN -- V12
                u.GND -- GND
                u.SW -- SW
                u.BST -- SW
                u.FB -- V5
                SW -- coil: PowerInductor(4.7uH, amps: 3A) -- V5
                V5 -- cout: Cap(22uF, volts: 25V) -- GND
                board { size 50mm x 40mm; test-points none }
            }
            "#,
        );
        let d1 = crate::check(&buck_short);
        assert!(
            d1.0.iter().any(|x| x.code == "C015" && x.message.contains("u.BST") && x.message.contains("u.SW")),
            "expected C015 for u.BST shorted to u.SW, got: {d1:?}"
        );

        let pump_short = design(
            r#"
            use passive
            use connector/screw-terminal
            use motor-driver/h-bridge
            device PumpShort {
                net V12 12V
                net V3V3 3.3V
                net CP_SHORT
                net VCP
                net IPROPI
                net GND ground
                j: Screw2
                j.P1 -- V12
                j.P2 -- GND
                u: Drv8876
                u.VM -- V12
                u.PGND -- GND
                u.GND -- GND
                u.PAD -- GND
                u.CPH -- CP_SHORT
                u.CPL -- CP_SHORT
                u.VCP -- VCP
                u.nSLEEP -- V3V3
                u."EN/IN1" -- V3V3
                u."PH/IN2" -- GND
                u.VREF -- V3V3
                u.IPROPI -- IPROPI -- rip: Res(1.5k) -- GND
                board { size 50mm x 40mm; test-points none }
            }
            "#,
        );
        let d2 = crate::check(&pump_short);
        assert!(
            d2.0.iter().any(|x| x.code == "C015" && x.message.contains("u.CPH") && x.message.contains("u.CPL")),
            "expected C015 for u.CPH shorted to u.CPL, got: {d2:?}"
        );

        // Properly separated BST / SW stays quiet on C015.
        let buck_ok = design(
            r#"
            use passive
            use connector/screw-terminal
            use power/ap63205
            use inductor/fxl0630
            device BuckOk {
                net V12 12V
                net V5 5V
                net SW
                net BST
                net GND ground
                j: Screw2
                j.P1 -- V12
                j.P2 -- GND
                u: Ap63205
                u.VIN -- V12
                u.EN -- V12
                u.GND -- GND
                u.SW -- SW
                u.BST -- BST -- cbst: Cap(100nF, volts: 16V) -- SW
                u.FB -- V5
                SW -- coil: PowerInductor(4.7uH, amps: 3A) -- V5
                V5 -- cout: Cap(22uF, volts: 25V) -- GND
                board { size 50mm x 40mm; test-points none }
            }
            "#,
        );
        let d3 = crate::check(&buck_ok);
        assert!(!d3.0.iter().any(|x| x.code == "C015"), "unexpected C015 on valid buck: {d3:?}");
    }

    #[test]
    fn shunt_regulator_feeds_through_bias_resistor() {
        let cj_2v5 = design(
            r#"
            use passive
            use connector/dc-jack
            use power/cj431
            device CjRef {
                net V5 5V
                net VREF 2.5V
                net GND ground
                j: DcJack
                j.CENTRE -- V5
                j.SLEEVE -- GND
                V5 -- rbias: Res(470) -- VREF
                u: Cj431
                u.CATHODE -- VREF
                u.REF -- VREF
                u.ANODE -- GND
                VREF -- rload: Res(10k) -- GND
                board { size 40mm x 30mm; test-points none; place j edge left }
            }
            "#,
        );
        let d_cj = crate::check(&cj_2v5);
        assert!(!d_cj.0.iter().any(|x| x.code == "C006"), "valid Cj431 refused with C006: {d_cj:?}");

        let tl_5v = design(
            r#"
            use passive
            use connector/dc-jack
            use power/tl431
            device TlRef {
                net V12 12V
                net V5 5V
                net FB
                net GND ground
                j: DcJack
                j.CENTRE -- V12
                j.SLEEVE -- GND
                V12 -- rbias: PowerRes(300) -- V5
                V5 -- r1: Res(10k) -- FB -- r2: Res(10k) -- GND
                u: Tl431ac
                u.CATHODE -- V5
                u.REF -- FB
                u.ANODE -- GND
                board { size 40mm x 30mm; test-points none; place j edge left }
            }
            "#,
        );
        let d_tl = crate::check(&tl_5v);
        assert!(!d_tl.0.iter().any(|x| x.code == "C006"), "valid Tl431ac refused with C006: {d_tl:?}");

        // Without a shunt regulator, a 470 ohm resistor still triggers C006.
        let bare = design(
            r#"
            use passive
            use connector/dc-jack
            device BareRes {
                net V5 5V
                net VREF 2.5V
                net GND ground
                j: DcJack
                j.CENTRE -- V5
                j.SLEEVE -- GND
                V5 -- rbias: Res(470) -- VREF -- rload: Res(10k) -- GND
                board { size 40mm x 30mm; test-points none; place j edge left }
            }
            "#,
        );
        assert!(crate::check(&bare).0.iter().any(|x| x.code == "C006"));

        // A shunt regulator below its own 2.5 V reference cannot clamp the net and still triggers C006.
        let too_low = design(
            r#"
            use passive
            use connector/dc-jack
            use power/cj431
            device TooLow {
                net V5 5V
                net V1V5 1.5V
                net GND ground
                j: DcJack
                j.CENTRE -- V5
                j.SLEEVE -- GND
                V5 -- rbias: Res(470) -- V1V5
                u: Cj431
                u.CATHODE -- V1V5
                u.REF -- V1V5
                u.ANODE -- GND
                board { size 40mm x 30mm; test-points none; place j edge left }
            }
            "#,
        );
        assert!(crate::check(&too_low).0.iter().any(|x| x.code == "C006"));
    }

    #[test]
    fn adjustable_regulator_uses_divider_voltage() {
        let lm317_board = |r1: &str, r2: &str| {
            design(&format!(
                r#"
                use passive
                use connector/dc-jack
                use power/lm317
                use power/ap2112k
                device AdjLm317 {{
                    net V12 12V
                    net V5 5V
                    net V3V3 3.3V
                    net ADJ
                    net GND ground
                    j: DcJack
                    j.CENTRE -- V12
                    j.SLEEVE -- GND
                    reg: Lm317
                    reg.VIN -- V12
                    reg.VOUT -- V5
                    reg.ADJ -- ADJ
                    V5 -- r1: Res({r1}) -- ADJ -- r2: Res({r2}) -- GND
                    ADJ -- cadj: Cap(10uF, volts: 16V) -- GND
                    ldo: Ap2112k33
                    ldo.VIN -- V5
                    ldo.EN -- V5
                    ldo.GND -- GND
                    ldo.VOUT -- V3V3
                    board {{ size 50mm x 35mm; test-points none; place j edge left }}
                }}
                "#
            ))
        };

        // 270 / 820 sets ~5.09 V (worst corner ~4.77..5.42 V), safely within Ap2112k33's 2.5..6.0 V / 6.5 V abs max.
        let ok_lm = crate::check(&lm317_board("270", "820"));
        let lm_errs: Vec<String> =
            ok_lm.0.iter().filter(|x| matches!(x.code.as_str(), "C003" | "C004")).map(|x| format!("{} {}", x.code, x.message)).collect();
        assert_eq!(lm_errs, Vec::<String>::new());

        // 330 / 2k sets ~8.9 V (worst high ~9.56 V) on a net declared 5 V: C004 must still refuse it with ~9 V, not 37 V.
        let high_lm = crate::check(&lm317_board("330", "2k"));
        let c004: Vec<&str> = high_lm.0.iter().filter(|x| x.code == "C004").map(|x| x.message.as_str()).collect();
        assert!(c004.iter().any(|m| m.contains("ldo.VIN") && m.contains("9.") && !m.contains("37V")), "{c004:?}");

        // AMS1117-ADJ configured to ~4.7 V (120 / 330) also passes, while ~9 V (330 / 2k) trips C004 with ~9 V.
        let ams_board = |r1: &str, r2: &str| {
            design(&format!(
                r#"
                use passive
                use connector/dc-jack
                use power/ams1117
                use power/ap2112k
                device AdjAms {{
                    net V12 12V
                    net V5 5V
                    net V3V3 3.3V
                    net ADJ
                    net GND ground
                    j: DcJack
                    j.CENTRE -- V12
                    j.SLEEVE -- GND
                    reg: Ams1117Adj
                    reg.VIN -- V12
                    reg.VOUT -- V5
                    reg.ADJ_GND -- ADJ
                    V5 -- r1: Res({r1}) -- ADJ -- r2: Res({r2}) -- GND
                    ldo: Ap2112k33
                    ldo.VIN -- V5
                    ldo.EN -- V5
                    ldo.GND -- GND
                    ldo.VOUT -- V3V3
                    board {{ size 50mm x 35mm; test-points none; place j edge left }}
                }}
                "#
            ))
        };
        let ok_ams = crate::check(&ams_board("120", "330"));
        assert!(!ok_ams.0.iter().any(|x| matches!(x.code.as_str(), "C003" | "C004")), "{ok_ams:?}");
        let high_ams = crate::check(&ams_board("330", "2k"));
        let ams_c004: Vec<&str> = high_ams.0.iter().filter(|x| x.code == "C004").map(|x| x.message.as_str()).collect();
        assert!(ams_c004.iter().any(|m| m.contains("ldo.VIN") && m.contains("9.") && !m.contains("13.7V")), "{ams_c004:?}");

        // Without a resistor to ground (broken divider), C004 falls back to the datasheet ceiling (37 V).
        let open_adj = design(
            r#"
            use passive
            use connector/dc-jack
            use power/lm317
            use power/ap2112k
            device OpenAdj {
                net V12 12V
                net V5 5V
                net V3V3 3.3V
                net ADJ
                net GND ground
                j: DcJack
                j.CENTRE -- V12
                j.SLEEVE -- GND
                reg: Lm317
                reg.VIN -- V12
                reg.VOUT -- V5
                reg.ADJ -- ADJ
                V5 -- r1: Res(270) -- ADJ
                ldo: Ap2112k33
                ldo.VIN -- V5
                ldo.EN -- V5
                ldo.GND -- GND
                ldo.VOUT -- V3V3
                board { size 50mm x 35mm; test-points none; place j edge left }
            }
            "#,
        );
        assert!(crate::check(&open_adj).0.iter().any(|x| x.code == "C004" && x.message.contains("37V")));
    }
}
