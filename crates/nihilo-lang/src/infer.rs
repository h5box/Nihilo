//! Electrical type inference: adds what the datasheets demand but the source
//! did not spell out. Every addition is reported with its reason, and nothing
//! the source already provides is duplicated.
//!
//! | code | rule |
//! |---|---|
//! | `I001` | decoupling capacitor at a supply pin |
//! | `I002` | I2C pull-ups sized from bus capacitance and speed |
//! | `I003` | pull-up or pull-down a pin needs |
//! | `I004` | level shifter between logic domains |
//! | `I005` | test point where the factory must reach a net |

use crate::elab::{Elab, TypeDef};
use crate::netlist::{Groups, group, resolve_parts};
use crate::partdef::{ParamValue, PartTemplate, Resolved, Row};
use crate::pins::function;
use nihilo_ir::bus::{PIN_FARADS, TRACE_FARADS_PER_PIN, i2c_pullup_window};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use std::collections::BTreeSet;
use std::rc::Rc;

pub struct Inferred {
    pub notes: Vec<Diag>,
}

pub fn infer(e: &mut Elab) -> Inferred {
    let mut notes = Vec::new();
    // Level shifting splits nets, so it goes first.
    level_shift(e, &mut notes);
    pulls(e, &mut notes);
    i2c_pullups(e, &mut notes);
    decoupling(e, &mut notes);
    test_points(e, &mut notes);
    Inferred { notes }
}

/// What the parts look like that inference adds. A project may bring its own
/// versions of these packages, so they are checked.
const RES: Added = Added { name: "Res", package: "passive", pins: &[], unit: Some(Unit::Ohm) };
const CAP: Added = Added { name: "Cap", package: "passive", pins: &[], unit: Some(Unit::Farad) };
const TEST_POINT: Added = Added { name: "TestPoint", package: "passive", pins: &[], unit: None };
const LEVEL_SHIFT: Added = Added { name: "LevelShift", package: "logic/level-shift", pins: &["A", "Y", "VCC", "GND"], unit: None };

struct Added {
    name: &'static str,
    package: &'static str,
    pins: &'static [&'static str],
    /// Unit of the first parameter of a part with two pins.
    unit: Option<Unit>,
}

fn part_type(e: &mut Elab, wanted: &Added) -> Option<Rc<PartTemplate>> {
    let Added { name, package, pins, unit } = *wanted;
    if !e.types.contains_key(package) {
        e.require_package(package);
    }
    let Some(TypeDef::Part(t)) = e.types.get(package).and_then(|p| p.get(name)) else {
        e.diags.push(Diag::error("E010", format!("inference needs the part {name} in the package {package}")));
        return None;
    };
    let t = t.clone();
    let fits = match unit {
        Some(u) => t.def.pins.len() == 2 && t.params.first().is_some_and(|p| p.unit == Some(u)),
        None => !t.def.pins.is_empty() && pins.iter().all(|p| t.def.pin(p).is_some()),
    };
    if !fits {
        let must = match unit {
            Some(u) => format!("two pins and {} as its first parameter", u.noun()),
            None if pins.is_empty() => "a pin".into(),
            None => format!("the pins {}", pins.join(", ")),
        };
        e.diags.push(
            Diag::error("E023", format!("{name} in the package {package} needs {must}, because inference uses it"))
                .at_opt(t.def.span.as_ref()),
        );
        return None;
    }
    Some(t)
}

fn here(e: &Elab, part: usize) -> Span {
    e.parts[part].at.clone().unwrap_or(Span { file: "<inferred>".into(), line: 1, col: 1, end_line: 1, end_col: 1 })
}

/// Adds a two-pin passive between two terminals.
fn add_passive(
    e: &mut Elab,
    template: Rc<PartTemplate>,
    path: String,
    value: f64,
    ends: (usize, usize),
    near: (usize, Option<usize>, f64),
    rule: &str,
) -> usize {
    let unit = template.params[0].unit.unwrap_or(Unit::One);
    let given = Row::from([(template.params[0].name.clone(), ParamValue::Num(Quantity::new(value, unit)))]);
    let at = here(e, near.0);
    let p = e.add_part(path, template, given, Some(at.clone()), Some(rule));
    let (a, b) = (e.pin_terminal(p, 0), e.pin_terminal(p, 1));
    e.connect(a, ends.0, &at);
    e.connect(b, ends.1, &at);
    e.parts[p].hints.push(PlacementHint::Near { part: near.0, pin: near.1, within_mm: near.2 });
    p
}

/// A terminal on the given net, to wire something new to it.
fn terminal_on(g: &Groups, net: usize) -> usize {
    g.of.iter().position(|x| *x == Some(net)).expect("every net has a terminal")
}

/// What the parts would be if the design were finished now.
pub fn resolved(e: &mut Elab, g: &Groups) -> Vec<Option<Resolved>> {
    // Failures are reported again, once, when the design is built.
    let saved = e.diags.clone();
    let v = resolve_parts(e, g);
    e.diags = saved;
    v
}

/// Resistors from a net to other nets: `(ohms, other net)`. A part may hold
/// several, as arrays do.
fn resistors<'a>(e: &'a Elab, g: &'a Groups, parts: &'a [Option<Resolved>], net: usize) -> impl Iterator<Item = (f64, usize)> + 'a {
    of_parts(e, g, parts, net, g.nets[net].pins.iter().map(|(p, _)| *p).collect())
}

/// The same without what stands in `harness`.
fn drawn_resistors<'a>(e: &'a Elab, g: &'a Groups, parts: &'a [Option<Resolved>], net: usize) -> impl Iterator<Item = (f64, usize)> + 'a {
    of_parts(e, g, parts, net, on_board(e, g, net).map(|(p, _)| p).collect())
}

fn of_parts<'a>(
    e: &'a Elab,
    g: &'a Groups,
    parts: &'a [Option<Resolved>],
    net: usize,
    mut on: Vec<usize>,
) -> impl Iterator<Item = (f64, usize)> + 'a {
    on.dedup();
    on.into_iter().flat_map(move |p| {
        let elements = parts.get(p).and_then(Option::as_ref).map_or(&[][..], |r| &r.elements);
        elements.iter().filter(|x| x.kind == ElementKind::Resistor).filter_map(move |x| {
            let at = |n: &Node| match n {
                Node::Pin(i) => g.of_pin(e, p, *i),
                Node::Internal(_) => None,
            };
            let (a, b) = (at(&x.nodes[0])?, at(&x.nodes[1])?);
            let far = if a == net { b } else { a };
            ((a == net) != (b == net)).then_some((x.params["ohms"], far))
        })
    })
}

/// The pins on a net that the board has, without what stands in `harness`: that is another one on every bench, and what a
/// board gets must not depend on it.
fn on_board<'a>(e: &'a Elab, g: &'a Groups, net: usize) -> impl Iterator<Item = (usize, usize)> + 'a {
    g.nets[net].pins.iter().copied().filter(|(p, _)| !e.parts[*p].template.def.is_virtual())
}

/// Total resistance from `net` to any supply other than ground through
/// resistors, plus pull-ups built into parts on the net.
fn pull_to_supply(e: &Elab, g: &Groups, parts: &[Option<Resolved>], net: usize) -> Option<f64> {
    let outside: f64 = drawn_resistors(e, g, parts, net).filter(|(_, n)| g.nets[*n].kind == NetKind::Power).map(|(r, _)| 1.0 / r).sum();
    let inside: f64 = on_board(e, g, net)
        .flat_map(|(p, pin)| e.parts[p].template.def.ports.iter().map(move |port| (port, pin)))
        .filter(|(port, pin)| port.roles.iter().any(|(_, x)| x == pin))
        .filter_map(|(port, _)| Some(1.0 / port.pullup_ohms?))
        .sum();
    (outside + inside > 0.0).then(|| 1.0 / (outside + inside))
}

/// The capacitors between a net and any other.
fn drawn_farads(e: &Elab, g: &Groups, parts: &[Option<Resolved>], net: usize) -> f64 {
    let on: BTreeSet<usize> = g.nets[net].pins.iter().map(|(p, _)| *p).collect();
    let drawn = on.into_iter().filter(|p| e.parts[*p].template.def.class == PartClass::Capacitor);
    let elements = drawn.flat_map(|p| parts.get(p).and_then(Option::as_ref).map_or(&[][..], |r| &r.elements));
    elements.filter(|x| x.kind == ElementKind::Capacitor).filter_map(|x| x.params.get("farads")).sum()
}

/// The net that a pin of a part stands on: the ground of the device, or what the ground pins of the part are wired to when that is
/// another one, as with the protector in the minus of a cell. In a part with two sides each pin has the one of its side.
fn own_ground(e: &Elab, g: &Groups, part: usize, pin: usize, ground: usize) -> usize {
    let pins = &e.parts[part].template.def.pins;
    let wired = || (0..pins.len()).filter(|&p| pins[p].kind == PinKind::Ground).filter_map(|p| g.of_pin(e, part, p));
    if pins.iter().any(|p| p.against.is_some()) {
        let named = pins[pin].against.as_deref().and_then(|own| pins.iter().position(|p| p.name == own));
        return named.map_or_else(|| wired().next(), |p| g.of_pin(e, part, p)).unwrap_or(ground);
    }
    if wired().any(|n| n == ground) { ground } else { wired().next().unwrap_or(ground) }
}

/// Added for the supply of a part, by nothing but its least value.
struct Asked {
    part: usize,
    farads: f64,
    note: usize,
}

/// A larger one in the same case has the same inductance and is no worse a neighbour; so much larger, it is another kind of capacitor.
const LARGER: f64 = 10.0;

/// Every product that the assembler does not have on its line costs a feeder. Where another capacitor of the board does what was asked
/// for, a second one of that is taken.
fn like_others(e: &mut Elab, added: &[Asked], notes: &mut [Diag]) {
    let g = group(e, None);
    let parts = resolved(e, &g);
    let mpn = |parts: &[Option<Resolved>], p: usize| parts[p].as_ref().map(|r| r.source.mpn.clone());
    let is_added = |p: usize| added.iter().any(|a| a.part == p);
    let own: BTreeSet<String> = (0..parts.len()).filter(|p| !is_added(*p)).filter_map(|p| mpn(&parts, p)).collect();
    let is_rare = |p: usize| parts[p].as_ref().is_some_and(|r| !r.source.basic && !own.contains(&r.source.mpn));
    let mut changed = Vec::new();
    for a in added.iter().filter(|a| is_rare(a.part)) {
        let Some(asked) = &parts[a.part] else { continue };
        let does = |p: &usize| {
            let same = Rc::ptr_eq(&e.parts[*p].template, &e.parts[a.part].template);
            let fits = |r: &Resolved| {
                let farads = r.value.map_or(0.0, |v| v.value);
                r.footprint == asked.footprint && farads >= a.farads && farads <= LARGER * a.farads
            };
            same && !(is_added(*p) && is_rare(*p)) && parts[*p].as_ref().is_some_and(fits)
        };
        let farads = |p: usize| parts[p].as_ref().and_then(|r| r.value).map_or(f64::INFINITY, |v| v.value);
        let Some(like) = (0..parts.len()).filter(does).min_by(|a, b| farads(*a).total_cmp(&farads(*b)).then(a.cmp(b))) else { continue };
        let given = e.parts[like].given.clone();
        let before = std::mem::replace(&mut e.parts[a.part].given, given);
        changed.push((a, like, before));
    }
    if changed.is_empty() {
        return;
    }
    // Where more volts stand across it the catalog gives another one, and nothing would be gained.
    let now = resolved(e, &g);
    for (a, like, before) in changed {
        if now[a.part].is_none() || mpn(&now, a.part) != mpn(&parts, like) {
            e.parts[a.part].given = before;
            continue;
        }
        let farads = |f: f64| format_si(f, Unit::Farad);
        let value = now[a.part].as_ref().and_then(|r| r.value).map_or(a.farads, |v| v.value);
        let note = &mut notes[a.note];
        note.message = note.message.replacen(&farads(a.farads), &farads(value), 1);
        let why = note.help.take().unwrap_or_default();
        note.help = Some(format!(
            "{why}; {} would do, but the assembler needs a feeder of its own for that, and {} is on the board already",
            farads(a.farads),
            e.parts[like].path
        ));
    }
}

fn decoupling(e: &mut Elab, notes: &mut Vec<Diag>) {
    let g = group(e, None);
    let Some(ground) = g.ground() else { return };
    let parts = resolved(e, &g);
    let written = e.parts.len();
    let mut added = Vec::new();
    for part in 0..written {
        let def = e.parts[part].template.def.clone();
        for need in &def.needs {
            let Need::Decoupling { pin, to, farads, within_mm, volts, at_most, esr } = *need else { continue };
            let net = g.of_pin(e, part, pin);
            if net.is_none() && def.pins[pin].kind == PinKind::PowerIn {
                continue; // `check` reports the missing supply.
            }
            let other = to.map_or(Some(own_ground(e, &g, part, pin, ground)), |to| g.of_pin(e, part, to));
            if net.is_some() && net == other {
                continue; // Both ends on one net, such as the lower supply of an amplifier on ground: none would help.
            }
            // Capacitors between the right two nets that the source wrote.
            let candidates: Vec<usize> = (0..written)
                .filter(|&c| e.parts[c].template.def.class == PartClass::Capacitor)
                .filter(|&c| {
                    let value = parts[c].as_ref().and_then(|r| r.value).map_or(0.0, |v| v.value);
                    let ends = [g.of_pin(e, c, 0), g.of_pin(e, c, 1.min(e.parts[c].template.def.pins.len() - 1))];
                    value >= 0.5 * farads && net.is_some() && other.is_some() && ends.contains(&net) && ends.contains(&other)
                })
                .collect();
            let is_here =
                |h: &PlacementHint| matches!(h, PlacementHint::Near { part: p, pin: q, .. } if *p == part && q.is_none_or(|q| q == pin));
            let provided = candidates.iter().copied().find(|&c| e.parts[c].hints.iter().any(is_here));
            if let Some(c) = provided {
                // It serves this pin, so it keeps the distance the pin asks for.
                for h in e.parts[c].hints.iter_mut().filter(|h| is_here(h)) {
                    if let PlacementHint::Near { pin: q, within_mm: w, .. } = h {
                        (*q, *w) = (Some(pin), w.min(within_mm));
                    }
                }
                continue;
            }
            let Some(cap) = part_type(e, &CAP) else { return };
            let owner = e.parts[part].path.clone();
            let name = &def.pins[pin].name;
            let path = free(e, format!("{owner}.c_{}", name.to_lowercase()));
            let supply = e.pin_terminal(part, pin);
            let end = to.map_or_else(|| terminal_on(&g, other.unwrap_or(ground)), |to| e.pin_terminal(part, to));
            let rated = cap.params.iter().any(|p| p.name == "volts" && p.unit == Some(Unit::Volt));
            let c = add_passive(e, cap, path.clone(), farads, (supply, end), (part, Some(pin), within_mm), "I001");
            if let (Some(v), true) = (volts, rated) {
                e.parts[c].given.insert("volts".into(), ParamValue::Num(Quantity::new(v, Unit::Volt)));
            }
            let mut why = format!("{} asks for it within {within_mm}mm of the pin", def.name);
            let anywhere = |c: &&usize| !e.parts[**c].hints.iter().any(|h| matches!(h, PlacementHint::Near { .. }));
            if let Some(c) = candidates.iter().find(anywhere) {
                let c = &e.parts[*c].path;
                why += &format!("; to use {c} for this, write `place {c} near {owner}.{name}` in `board`");
            }
            let end = to.map_or("ground".into(), |to| format!("{owner}.{}", def.pins[to].name));
            // What makes a regulator stable or a charge pump work is no matter of `at least`.
            if def.pins[pin].kind == PinKind::PowerIn && to.is_none() && volts.is_none() && at_most.is_none() && esr.is_none() {
                added.push(Asked { part: c, farads, note: notes.len() });
            }
            notes.push(
                Diag::note("I001", format!("added {} from {owner}.{name} to {end}", format_si(farads, Unit::Farad)))
                    .at_opt(e.parts[part].at.as_ref())
                    .about(path)
                    .help(why),
            );
        }
    }
    like_others(e, &added, notes);
}

/// The path, with `2`, `3`.. behind it when the source or an earlier part has taken it.
fn free(e: &Elab, path: String) -> String {
    let taken = |p: &str| e.parts.iter().any(|x| x.path == p);
    if !taken(&path) {
        return path;
    }
    (2..).map(|i| format!("{path}{i}")).find(|p| !taken(p)).expect("there are more numbers than parts")
}

fn pulls(e: &mut Elab, notes: &mut Vec<Diag>) {
    let g = group(e, None);
    let parts = resolved(e, &g);
    for part in 0..e.parts.len() {
        let def = e.parts[part].template.def.clone();
        for need in &def.needs {
            let (pin, ohms, up) = match *need {
                Need::PullUp { pin, ohms } => (pin, ohms, true),
                Need::PullDown { pin, ohms } => (pin, ohms, false),
                _ => continue,
            };
            let net = g.of_pin(e, part, pin);
            let target = if up {
                let supply = def.pins[pin].supply.as_deref().and_then(|s| def.pin(s));
                supply.and_then(|s| g.of_pin(e, part, s))
            } else {
                g.ground().map(|ground| own_ground(e, &g, part, pin, ground))
            };
            let Some(own) = target else { continue };
            // Whoever ties or pulls the pin to a rail has decided on its level, whichever it is.
            let rail = |n: usize| g.nets[n].kind != NetKind::Signal;
            if net.is_some_and(|n| rail(n) || drawn_resistors(e, &g, &parts, n).any(|(_, far)| rail(far))) {
                continue;
            }
            let target = net.filter(|_| up).map_or(own, |n| pull_target(e, &g, n, own));
            let other = if target == own {
                String::new()
            } else {
                format!("; it goes to {}, for not all others at the wire suit {}", g.nets[target].name, g.nets[own].name)
            };
            let Some(res) = part_type(e, &RES) else { return };
            let owner = e.parts[part].path.clone();
            let name = def.pins[pin].name.clone();
            let path = free(e, format!("{owner}.r_{}", name.to_lowercase()));
            let t = e.pin_terminal(part, pin);
            add_passive(e, res, path.clone(), ohms, (t, terminal_on(&g, target)), (part, Some(pin), 10.0), "I003");
            notes.push(
                Diag::note(
                    "I003",
                    format!("added a {} {} on {owner}.{name}", format_si(ohms, Unit::Ohm), if up { "pull-up" } else { "pull-down" }),
                )
                .at_opt(e.parts[part].at.as_ref())
                .about(path)
                .help(format!("{name} must not float{other}")),
            );
        }
    }
}

/// Clocks an I2C bus is tried at. Between them only the rise time differs.
const I2C_HERTZ: [f64; 2] = [400e3, 100e3];

fn i2c_pullups(e: &mut Elab, notes: &mut Vec<Diag>) {
    for r in 0..e.requests.len() {
        if e.requests[r].interface != Interface::I2c {
            continue;
        }
        let g = group(e, None);
        let parts = resolved(e, &g);
        let (mcu, label, span) = (e.requests[r].part, e.requests[r].label.clone(), e.requests[r].span.clone());
        let roles = function(&e.parts[mcu].template.def, Interface::I2c).unwrap().roles.clone();
        let nets: Vec<usize> = (0..roles.len()).filter_map(|i| g.of[e.requests[r].first_terminal + i]).collect();
        if nets.len() != roles.len() {
            continue;
        }
        let supply = match bus_supply(e, &g, nets[0]) {
            Ok(Some(s)) => s,
            Ok(None) => continue,
            Err(why) => {
                e.diags.push(
                    Diag::error("C009", format!("these cannot share the bus {label}: {why}"))
                        .at(&span)
                        .help("supply them alike, or give one of them a bus of its own"),
                );
                continue;
            }
        };
        let volts = g.nets[supply].volts.unwrap_or(3.3);
        let slowest = g.nets[nets[0]]
            .pins
            .iter()
            .flat_map(|&(p, pin)| e.parts[p].template.def.ports.iter().map(move |port| (port, pin)))
            .filter(|(port, pin)| port.interface == Interface::I2c && port.roles.iter().any(|(_, x)| x == pin))
            .filter_map(|(port, _)| port.max_hertz)
            .fold(f64::INFINITY, f64::min);
        let Some(res) = part_type(e, &RES) else { return };

        // What each wire needs at a given clock: nothing, or one more resistor.
        struct Wire {
            farads: f64,
            window: (f64, f64),
            add: Option<Option<f64>>,
        }
        let plan = |hertz: f64| -> Vec<Wire> {
            nets.iter()
                .map(|&net| {
                    let own: f64 = on_board(e, &g, net)
                        .map(|(p, pin)| {
                            let def = &e.parts[p].template.def.pins[pin];
                            def.farads.unwrap_or(if def.kind.is_digital() { PIN_FARADS } else { 0.0 }) + TRACE_FARADS_PER_PIN
                        })
                        .sum();
                    // Counting the two pads the pull-up itself will add, and what somebody has drawn at the wire.
                    let farads = own + drawn_farads(e, &g, &parts, net) + 2.0 * TRACE_FARADS_PER_PIN;
                    let (low, high) = i2c_pullup_window(volts, farads, hertz);
                    let existing = pull_to_supply(e, &g, &parts, net);
                    if existing.is_some_and(|x| x <= high) {
                        return Wire { farads, window: (low, high), add: None };
                    }
                    // Weakest resistor that still leaves 30 % of the rise time
                    // spare once the pull-ups already on the bus are counted.
                    let target = 0.7 * high;
                    let need = existing.map_or(target, |x| 1.0 / (1.0 / target - 1.0 / x));
                    let ohms = res.values().into_iter().rev().find(|v| *v <= need && *v >= low);
                    Wire { farads, window: (low, high), add: Some(ohms) }
                })
                .collect()
        };
        let clocks: Vec<f64> = if slowest < I2C_HERTZ[1] { vec![slowest] } else { I2C_HERTZ.iter().map(|h| h.min(slowest)).collect() };
        let plans: Vec<(f64, Vec<Wire>)> = clocks.iter().map(|&h| (h, plan(h))).collect();
        let works = |w: &Wire| !matches!(w.add, Some(None));
        let best = plans.iter().position(|(_, p)| p.iter().all(works));
        let (hertz, wires) = &plans[best.unwrap_or(plans.len() - 1)];
        e.requests[r].hertz = Some(*hertz);
        for ((role, net), w) in roles.iter().zip(&nets).zip(wires) {
            let (low, high) = w.window;
            let show = |v| format_si(v, Unit::Ohm);
            let ohms = match w.add {
                None => continue,
                Some(Some(ohms)) => ohms,
                Some(None) => {
                    e.diags.push(
                        Diag::error("C013", format!("no stocked pull-up suits {label}.{role} at {}", format_si(*hertz, Unit::Hertz)))
                            .at(&span)
                            .help(format!("it needs {}..{}; lower the capacitance of the bus", show(low), show(high))),
                    );
                    continue;
                }
            };
            let path = free(e, format!("{label}.r_{role}"));
            let t = terminal_on(&g, *net);
            add_passive(e, res.clone(), path.clone(), ohms, (t, terminal_on(&g, supply)), (mcu, None, 15.0), "I002");
            notes.push(Diag::note("I002", format!("added a {} pull-up on {label}.{role}", show(ohms))).at(&span).about(path).help(
                format!(
                    "{} of bus capacitance at {} allows {}..{}",
                    format_si(w.farads, Unit::Farad),
                    format_si(*hertz, Unit::Hertz),
                    show(low),
                    show(high)
                ),
            ));
        }
    }
}

/// The lowest supply among the cells on a wire that all of them read as high.
fn bus_supply(e: &Elab, g: &Groups, net: usize) -> Result<Option<usize>, String> {
    let mut cells: Vec<(usize, f64, f64, f64, String)> = Vec::new();
    for &(p, pin) in &g.nets[net].pins {
        let def = &e.parts[p].template.def;
        if !def.pins[pin].kind.is_digital() || def.is_virtual() {
            continue;
        }
        let Some(supply) = supply_net(e, g, p, pin) else { continue };
        let Some(v) = g.nets[supply].volts else { continue };
        cells.push((
            supply,
            v,
            needs_for_high(&def.pins[pin], v),
            survives(e, g, p, pin),
            format!("{}.{}", e.parts[p].path, def.pins[pin].name),
        ));
    }
    let mut supplies: Vec<(f64, usize)> = cells.iter().map(|c| (c.1, c.0)).collect();
    supplies.sort_by(|a, b| a.0.total_cmp(&b.0));
    if supplies.is_empty() {
        return Ok(None);
    }
    if let Some((_, s)) = supplies.iter().find(|(v, _)| cells.iter().all(|c| *v >= c.2 && *v <= c.3)) {
        return Ok(Some(*s));
    }
    let picky = cells.iter().max_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
    let weak = cells.iter().min_by(|a, b| a.3.total_cmp(&b.3)).unwrap();
    let show = |v| format_si(v, Unit::Volt);
    Err(format!("{} needs {} for a high level, {} survives {}", picky.4, show(picky.2), weak.4, show(weak.3)))
}

/// Where a resistor takes a wire up: to the supply of the pin that wants it, or, if somebody else at the wire does not bear that or does not
/// read it as high, to the lowest supply of the others that suits all. If none does, what is wrong with its own is told by `check`.
fn pull_target(e: &Elab, g: &Groups, net: usize, own: usize) -> usize {
    let digital = |&&(p, pin): &&(usize, usize)| {
        let def = &e.parts[p].template.def;
        def.pins[pin].kind.is_digital() && !def.is_virtual()
    };
    let cells: Vec<(usize, usize)> = g.nets[net].pins.iter().filter(digital).copied().collect();
    let suits = |v: f64| {
        cells.iter().all(|&(p, pin)| {
            let def = &e.parts[p].template.def.pins[pin];
            let listens = !matches!(def.kind, PinKind::Output | PinKind::OpenDrain);
            let supply = supply_net(e, g, p, pin).and_then(|n| g.nets[n].volts);
            v <= survives(e, g, p, pin) && (!listens || supply.is_none_or(|supply| v >= needs_for_high(def, supply)))
        })
    };
    let mut others: Vec<(f64, usize)> =
        cells.iter().filter_map(|&(p, pin)| supply_net(e, g, p, pin)).filter_map(|n| Some((g.nets[n].volts?, n))).collect();
    others.sort_by(|a, b| a.0.total_cmp(&b.0));
    let fits = |n: usize| g.nets[n].volts.is_none_or(suits);
    if fits(own) { own } else { others.into_iter().find(|(v, _)| suits(*v)).map_or(own, |(_, n)| n) }
}

fn supply_net(e: &Elab, g: &Groups, part: usize, pin: usize) -> Option<usize> {
    let def = &e.parts[part].template.def;
    g.of_pin(e, part, def.pin(def.pins[pin].supply.as_deref()?)?)
}

/// Level above which the pin reads high for certain.
fn needs_for_high(pin: &PinDef, supply: f64) -> f64 {
    pin.vih.map_or(0.7 * supply, |t| t.at(supply))
}

/// Highest voltage the pin may see for good.
pub fn survives(e: &Elab, g: &Groups, part: usize, pin: usize) -> f64 {
    let p = &e.parts[part].template.def.pins[pin];
    let supply = supply_net(e, g, part, pin).and_then(|n| g.nets[n].volts);
    [p.absolute.map(|r| r.max), p.absolute_over_supply.and_then(|o| Some(supply? + o))].into_iter().flatten().fold(f64::INFINITY, f64::min)
}

/// Whether a microcontroller listens on this role of a function.
pub fn reads(i: Interface, role: &str) -> bool {
    i.flow(role) == Some(Flow::Reads)
}

/// Whether what others put on the wire reaches a pin with this role.
pub fn feels(i: Interface, role: &str) -> bool {
    i != Interface::I2c && i.flow(role).is_some_and(|f| f != Flow::Drives)
}

/// Whether the source uses a microcontroller pin for such a role.
fn used_as(e: &Elab, part: usize, pin: usize, what: impl Fn(Interface, &str) -> bool) -> bool {
    let def = &e.parts[part].template.def;
    e.requests.iter().filter(|r| r.part == part).any(|r| {
        let f = function(def, r.interface).unwrap();
        r.choice.as_ref().is_some_and(|(_, pins)| f.roles.iter().zip(pins).any(|(role, p)| *p == Some(pin) && what(r.interface, role)))
    })
}

/// Whether this pin pushes a level onto its net.
fn drives(e: &Elab, part: usize, pin: usize) -> bool {
    match e.parts[part].template.def.pins[pin].kind {
        PinKind::Output => true,
        PinKind::Bidir => used_as(e, part, pin, |i, role| matches!(i.flow(role), Some(Flow::Drives | Flow::Both))),
        _ => false,
    }
}

/// The highest level an output puts on a net, and the part it belongs to.
fn driver_volts(e: &Elab, g: &Groups, parts: &[Option<Resolved>], net: usize) -> Option<(f64, usize)> {
    let (volts, driver) = level(e, g, parts, net)?;
    Some((volts, driver?))
}

/// The highest level on a net, and the part with the output that puts it there, unless
/// that is a supply. Behind a resistor the net gets the share that other resistors leave it.
pub fn level(e: &Elab, g: &Groups, parts: &[Option<Resolved>], net: usize) -> Option<(f64, Option<usize>)> {
    let direct = |net: usize| {
        g.nets[net]
            .pins
            .iter()
            .filter(|&&(p, pin)| drives(e, p, pin))
            .filter_map(|&(p, pin)| Some((g.nets[supply_net(e, g, p, pin)?].volts?, p)))
            .max_by(|a, b| a.0.total_cmp(&b.0))
    };
    if let Some((volts, driver)) = direct(net) {
        return Some((volts, Some(driver)));
    }
    if let Some(volts) = g.nets[net].volts {
        return Some((volts, None));
    }
    let (mut amps, mut siemens, mut driver) = (0.0, 0.0, None);
    for (ohms, far) in resistors(e, g, parts, net) {
        let volts = match direct(far) {
            Some((v, p)) => {
                driver = Some(p);
                v
            }
            None => match g.nets[far].volts {
                Some(v) => v,
                None => continue,
            },
        };
        amps += volts / ohms;
        siemens += 1.0 / ohms;
    }
    (siemens > 0.0).then(|| (amps / siemens, driver))
}

/// How far below its supply the output stays that drives a net.
fn sag(e: &Elab, g: &Groups, parts: &[Option<Resolved>], net: usize, high: f64, driver: usize) -> f64 {
    let on = &g.nets[net].pins;
    let def = |part: usize| &e.parts[part].template.def;
    let Some(&(_, out)) = on.iter().find(|&&(p, pin)| p == driver && drives(e, p, pin)) else {
        return PinDef::new("", "", PinKind::Output).sag(None); // It drives through a resistor.
    };
    let others = on.iter().filter(|&&at| at != (driver, out)).map(|&(p, pin)| match def(p).class {
        // Counted below by what they lead to, and nothing goes through a capacitor for good.
        PartClass::Resistor | PartClass::Capacitor | PartClass::TestPoint => Some(0.0),
        _ if def(p).is_virtual() => None,
        _ => def(p).pins[pin].takes(high),
    });
    let through: f64 = resistors(e, g, parts, net).map(|(ohms, _)| high / ohms).sum();
    def(driver).pins[out].sag(others.sum::<Option<f64>>().map(|i| i + through))
}

fn level_shift(e: &mut Elab, notes: &mut Vec<Diag>) {
    let g = group(e, None);
    let parts = resolved(e, &g);
    for net in 0..g.nets.len() {
        if g.nets[net].kind != NetKind::Signal {
            continue;
        }
        let Some((high, driver)) = driver_volts(e, &g, &parts, net) else { continue };
        let sag = sag(e, &g, &parts, net, high, driver);
        for &(part, pin) in &g.nets[net].pins {
            let def = e.parts[part].template.def.clone();
            let p = &def.pins[pin];
            let listens = p.kind == PinKind::Input || (p.kind == PinKind::Bidir && used_as(e, part, pin, reads));
            if !listens || def.is_virtual() {
                continue;
            }
            let Some(supply_pin) = p.supply.as_deref().and_then(|s| def.pin(s)) else { continue };
            let Some(volts) = g.of_pin(e, part, supply_pin).and_then(|n| g.nets[n].volts) else { continue };
            let (vih, limit) = (needs_for_high(p, volts), survives(e, &g, part, pin));
            let too_low = high - sag < vih;
            let too_high = high > limit;
            if !too_low && !too_high {
                continue;
            }
            let Some(shifter) = part_type(e, &LEVEL_SHIFT) else { return };
            // Between 3.3 V and a chip on 12 V it would be the first to die. What is wrong with
            // the level then is for the checks to say.
            let bears = |name: &str, volts: f64| {
                let pin = shifter.def.pin(name).map(|i| &shifter.def.pins[i]);
                pin.is_some_and(|x| x.operating.or(x.absolute).is_none_or(|r| volts <= r.max))
            };
            if !bears("VCC", volts) || !bears("A", high) {
                continue;
            }
            let owner = e.parts[part].path.clone();
            let path = free(e, format!("{owner}.shift_{}", p.name.to_lowercase()));
            let at = here(e, part);
            let s = e.add_part(path.clone(), shifter.clone(), Row::new(), Some(at.clone()), Some("I004"));
            let term = |e: &Elab, name: &str| e.pin_terminal(s, shifter.def.pin(name).expect("part_type() has checked it"));
            let (a, y, vcc, gnd) = (term(e, "A"), term(e, "Y"), term(e, "VCC"), term(e, "GND"));
            // Everything that was wired to the receiver now meets the shifter's
            // input; its output is the receiver's only driver.
            let receiver = e.pin_terminal(part, pin);
            for (x, z, _) in &mut e.edges {
                for end in [x, z] {
                    if *end == receiver {
                        *end = a;
                    }
                }
            }
            e.connect(y, receiver, &at);
            let supply_terminal = e.pin_terminal(part, supply_pin);
            e.connect(vcc, supply_terminal, &at);
            if let Some(ground) = g.ground() {
                let own = own_ground(e, &g, part, pin, ground);
                e.connect(gnd, terminal_on(&g, own), &at);
            }
            e.parts[s].hints.push(PlacementHint::Near { part, pin: Some(pin), within_mm: 10.0 });
            let why = if too_low {
                format!("{owner}.{} needs {} for a high level", p.name, format_si(vih, Unit::Volt))
            } else {
                format!("{owner}.{} survives only {}", p.name, format_si(limit, Unit::Volt))
            };
            notes.push(
                Diag::note("I004", format!("added a level shifter between {} and {owner}.{}", e.parts[driver].path, p.name))
                    .at(&at)
                    .about(path)
                    .help(format!("{why}, but {} drives {}", e.parts[driver].path, format_si(high, Unit::Volt))),
            );
        }
    }
}

/// A connector, and where on it, mm, a lead stands.
type Lead = (usize, f64, f64);

/// Which of these nets a jig touches at the leads of connectors, from this side. Leads that are
/// closer together than two contacts can stand serve one net, and the other needs a point of its own.
fn on_leads(e: &Elab, g: &Groups, nets: &[usize], side: Face) -> BTreeSet<usize> {
    let nets: BTreeSet<usize> = nets.iter().copied().collect();
    // Every net with its leads: the connector, and where on it.
    let leads = |net: usize| {
        let of_pin = |&(part, pin): &(usize, usize)| {
            let def = &e.parts[part].template.def;
            // From above it covers them itself, unless it sits below.
            let shows = side == Face::Bottom || e.parts[part].hints.contains(&PlacementHint::Bottom);
            let of = def.footprints.first().filter(|_| def.class == PartClass::Connector && shows);
            // The slots of a metal shell are no round contact.
            let round = |x: &&Pad| x.kind == PadKind::Tht && x.drill.is_some_and(|(a, b)| a == b);
            let pads = of.into_iter().flat_map(|f| &f.pads).filter(round);
            pads.filter(|x| def.pins[pin].pads.contains(&x.num)).map(|x| (part, x.x, x.y)).collect::<Vec<_>>()
        };
        g.nets[net].pins.iter().flat_map(of_pin).collect::<Vec<_>>()
    };
    let all: Vec<(usize, Vec<Lead>)> = nets.into_iter().map(|n| (n, leads(n))).collect();
    let close = |a: &Lead, b: &Lead| a.0 == b.0 && (a.1 - b.1).hypot_(a.2 - b.2) < CONTACTS_APART_MM - 1e-9;
    let mut taken: Vec<Lead> = Vec::new();
    let mut served = BTreeSet::new();
    for (net, own) in &all {
        let free = own.iter().filter(|a| !taken.iter().any(|b| close(a, b)));
        // One that is in nobody's way leaves the most to the others.
        let rivals = |a: &Lead| all.iter().filter(|(n, theirs)| n != net && theirs.iter().any(|b| close(a, b))).count();
        if let Some(lead) = free.min_by_key(|a| rivals(a)) {
            taken.push(*lead);
            served.insert(*net);
        }
    }
    served
}

fn test_points(e: &mut Elab, notes: &mut Vec<Diag>) {
    let Some(side) = e.board.spots else { return };
    let g = group(e, None);
    let mut wanted: Vec<(String, usize, Option<Span>, &str)> = Vec::new();
    for net in &g.nets {
        let powered = net.pins.iter().any(|&(p, _)| !e.parts[p].template.def.is_virtual());
        if net.kind != NetKind::Signal && powered {
            wanted.push((net.name.clone(), usize::MAX, net.span.clone(), "the tester measures every supply"));
        }
    }
    for part in 0..e.parts.len() {
        for need in &e.parts[part].template.def.needs {
            if let Need::Access { pin } = *need {
                let name =
                    g.of_pin(e, part, pin).map_or_else(|| e.parts[part].template.def.pins[pin].name.clone(), |n| g.nets[n].name.clone());
                wanted.push((name, e.pin_terminal(part, pin), e.parts[part].at.clone(), "the factory programs the chip here"));
            }
        }
    }
    for r in &e.requests {
        if r.interface == Interface::Uart {
            for t in [r.first_terminal, r.first_terminal + 1] {
                if let Some(n) = g.of[t] {
                    wanted.push((g.nets[n].name.clone(), t, Some(r.span.clone()), "the tester talks to the firmware here"));
                }
            }
        }
    }
    let net_of = |name: &str, terminal: usize| {
        if terminal == usize::MAX { g.nets.iter().position(|n| n.name == name) } else { g.of[terminal] }
    };
    let nets: Vec<usize> = wanted.iter().filter_map(|(name, terminal, ..)| net_of(name, *terminal)).collect();
    let leads = on_leads(e, &g, &nets, side);
    let mut served = BTreeSet::new();
    for (name, terminal, span, why) in wanted {
        let net = net_of(&name, terminal);
        let has_point = |n: usize| g.nets[n].pins.iter().any(|(p, _)| e.parts[*p].template.def.class == PartClass::TestPoint);
        // One is enough, whoever else asks for the same net.
        if net.is_some_and(|n| has_point(n) || leads.contains(&n)) || !served.insert(net.ok_or(terminal)) {
            continue;
        }
        let path = free(e, format!("tp.{}", name.to_lowercase().replace('.', "_")));
        let Some(tp) = part_type(e, &TEST_POINT) else { return };
        let at = span.clone().unwrap_or(Span { file: "<inferred>".into(), line: 1, col: 1, end_line: 1, end_col: 1 });
        let p = e.add_part(path.clone(), tp, Row::new(), Some(at.clone()), Some("I005"));
        if side == Face::Bottom {
            e.parts[p].hints.push(PlacementHint::Bottom);
        }
        let on = match net {
            Some(n) => terminal_on(&g, n),
            None => terminal,
        };
        let t = e.pin_terminal(p, 0);
        e.connect(t, on, &at);
        notes.push(Diag::note("I005", format!("added a test point on {name}")).at_opt(span.as_ref()).about(path).help(why));
    }
}
