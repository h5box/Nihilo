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
use crate::partdef::{ParamValue, PartTemplate, Row};
use nihilo_ir::*;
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

fn part_type(e: &mut Elab, name: &str, package: &str) -> Option<Rc<PartTemplate>> {
    if !e.types.contains_key(name) {
        e.require_package(package);
    }
    match e.types.get(name) {
        Some(TypeDef::Part(t)) => Some(t.clone()),
        _ => {
            e.diags.push(Diag::error("E010", format!("inference needs `{name}` from package {package}")));
            None
        }
    }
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

/// Total resistance from `net` to any supply other than ground through
/// resistors, plus pull-ups built into parts on the net.
fn pull_to_supply(e: &Elab, g: &Groups, values: &[Option<f64>], net: usize) -> Option<f64> {
    let mut siemens = 0.0;
    for &(p, pin) in &g.nets[net].pins {
        let def = &e.parts[p].template.def;
        if def.class == PartClass::Resistor && def.pins.len() == 2 {
            let far = g.of_pin(e, p, 1 - pin);
            if far.is_some_and(|n| g.nets[n].kind == NetKind::Power)
                && let Some(r) = values[p]
            {
                siemens += 1.0 / r;
            }
        }
        for port in &def.ports {
            if port.roles.iter().any(|(_, x)| *x == pin)
                && let Some(r) = port.pullup_ohms
            {
                siemens += 1.0 / r;
            }
        }
    }
    (siemens > 0.0).then(|| 1.0 / siemens)
}

fn principal_values(e: &mut Elab, g: &Groups) -> Vec<Option<f64>> {
    // Failures are reported again, once, when the design is built.
    let saved = e.diags.clone();
    let v = resolve_parts(e, g).into_iter().map(|r| Some(r?.value?.value)).collect();
    e.diags = saved;
    v
}

fn decoupling(e: &mut Elab, notes: &mut Vec<Diag>) {
    let g = group(e, None);
    let Some(ground) = g.ground() else { return };
    let values = principal_values(e, &g);
    for part in 0..e.parts.len() {
        let def = e.parts[part].template.def.clone();
        for need in &def.needs {
            let Need::Decoupling { pin, farads, within_mm } = *need else { continue };
            let Some(net) = g.of_pin(e, part, pin) else { continue };
            // Only what the source wrote counts, not what this loop adds.
            let provided = (0..values.len()).any(|c| {
                let d = &e.parts[c].template.def;
                d.class == PartClass::Capacitor
                    && values[c].is_some_and(|v| v >= 0.5 * farads)
                    && e.parts[c].hints.iter().any(|h| {
                        matches!(h, PlacementHint::Near { part: p, pin: q, .. } if *p == part && q.is_none_or(|q| q == pin))
                    })
                    && {
                        let ends = [g.of_pin(e, c, 0), g.of_pin(e, c, 1)];
                        ends.contains(&Some(net)) && ends.contains(&Some(ground))
                    }
            });
            if provided {
                continue;
            }
            let Some(cap) = part_type(e, "Cap", "passive") else { return };
            let owner = e.parts[part].path.clone();
            let name = &def.pins[pin].name;
            let path = format!("{owner}.c_{}{}", name.to_lowercase(), suffix(e, &format!("{owner}.c_{}", name.to_lowercase())));
            let supply = e.pin_terminal(part, pin);
            add_passive(e, cap, path.clone(), farads, (supply, terminal_on(&g, ground)), (part, Some(pin), within_mm), "I001");
            notes.push(
                Diag::note("I001", format!("added {} from {owner}.{name} to ground", format_si(farads, Unit::Farad)))
                    .at_opt(e.parts[part].at.as_ref())
                    .about(path)
                    .help(format!("{} asks for it within {within_mm}mm of the pin", def.name)),
            );
        }
    }
}

/// `""`, or `2`, `3`.. when the path is taken.
fn suffix(e: &Elab, base: &str) -> String {
    let taken = |p: &str| e.parts.iter().any(|x| x.path == p);
    if !taken(base) {
        return String::new();
    }
    (2..).map(|i| i.to_string()).find(|s| !taken(&format!("{base}{s}"))).unwrap()
}

fn pulls(e: &mut Elab, notes: &mut Vec<Diag>) {
    let g = group(e, None);
    let values = principal_values(e, &g);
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
                g.ground()
            };
            let Some(target) = target else { continue };
            let provided = net.is_some_and(|n| {
                n == target
                    || g.nets[n].pins.iter().any(|&(r, k)| {
                        e.parts[r].template.def.class == PartClass::Resistor
                            && values[r].is_some()
                            && g.of_pin(e, r, 1 - k) == Some(target)
                    })
            });
            if provided {
                continue;
            }
            let Some(res) = part_type(e, "Res", "passive") else { return };
            let owner = e.parts[part].path.clone();
            let name = def.pins[pin].name.clone();
            let path = format!("{owner}.r_{}", name.to_lowercase());
            let t = e.pin_terminal(part, pin);
            add_passive(e, res, path.clone(), ohms, (t, terminal_on(&g, target)), (part, Some(pin), 10.0), "I003");
            notes.push(
                Diag::note(
                    "I003",
                    format!("added a {} {} on {owner}.{name}", format_si(ohms, Unit::Ohm), if up { "pull-up" } else { "pull-down" }),
                )
                .at_opt(e.parts[part].at.as_ref())
                .about(path)
                .help(format!("{} must not float", name)),
            );
        }
    }
}

/// Capacitance a digital pin adds when its datasheet does not say.
const PIN_FARADS: f64 = 10e-12;
/// Allowance for the traces of a small board.
const TRACE_FARADS: f64 = 15e-12;

/// What a set of I2C nets needs, per UM10204: the pull-up may not sink more
/// than 3 mA at 0.4 V and must charge the bus within the rise-time limit.
pub fn i2c_pullup_window(volts: f64, farads: f64, hertz: f64) -> (f64, f64) {
    let rise = if hertz > 400e3 {
        120e-9
    } else if hertz > 100e3 {
        300e-9
    } else {
        1000e-9
    };
    ((volts - 0.4) / 3e-3, rise / (0.8473 * farads))
}

fn i2c_pullups(e: &mut Elab, notes: &mut Vec<Diag>) {
    for r in 0..e.requests.len() {
        if e.requests[r].interface != Interface::I2c {
            continue;
        }
        let g = group(e, None);
        let values = principal_values(e, &g);
        let (mcu, label) = (e.requests[r].part, e.requests[r].label.clone());
        let Some(supply) = mcu_supply(e, &g, mcu) else { continue };
        let volts = g.nets[supply].volts.unwrap_or(3.3);
        let roles = e.parts[mcu].template.def.functions.iter().find(|f| f.interface == Interface::I2c).unwrap().roles.clone();
        let nets: Vec<usize> = (0..roles.len()).filter_map(|i| g.of[e.requests[r].first_terminal + i]).collect();
        if nets.len() != roles.len() {
            continue;
        }
        let mut hertz = 400e3f64;
        for &(p, pin) in &g.nets[nets[0]].pins {
            for port in &e.parts[p].template.def.ports {
                if port.interface == Interface::I2c && port.roles.iter().any(|(_, x)| *x == pin) {
                    hertz = hertz.min(port.max_hertz.unwrap_or(400e3));
                }
            }
        }
        for (role, net) in roles.iter().zip(&nets) {
            let farads = TRACE_FARADS
                + g.nets[*net].pins.iter().map(|&(p, pin)| e.parts[p].template.def.pins[pin].farads.unwrap_or(PIN_FARADS)).sum::<f64>();
            let (low, high) = i2c_pullup_window(volts, farads, hertz);
            let existing = pull_to_supply(e, &g, &values, *net);
            if existing.is_some_and(|x| x <= high) {
                continue;
            }
            let Some(res) = part_type(e, "Res", "passive") else { return };
            // Weakest resistor that still leaves 30 % of the rise time spare
            // once the pull-ups already on the bus are counted.
            let target = 0.7 * high;
            let need = existing.map_or(target, |x| 1.0 / (1.0 / target - 1.0 / x));
            let Some(ohms) = res.values().into_iter().rev().find(|v| *v <= need && *v >= low) else {
                e.diags.push(
                    Diag::error("C013", format!("no stocked pull-up suits {label}.{role} at {}", format_si(hertz, Unit::Hertz)))
                        .at(&e.requests[r].span.clone())
                        .help(format!("it needs {}..{}; lower the bus capacitance or speed", format_si(low, Unit::Ohm), format_si(need, Unit::Ohm))),
                );
                continue;
            };
            let path = format!("{label}.r_{role}");
            let t = terminal_on(&g, *net);
            add_passive(e, res, path.clone(), ohms, (t, terminal_on(&g, supply)), (mcu, None, 15.0), "I002");
            notes.push(
                Diag::note("I002", format!("added a {} pull-up on {label}.{role}", format_si(ohms, Unit::Ohm)))
                    .at(&e.requests[r].span.clone())
                    .about(path)
                    .help(format!(
                        "{} of bus capacitance at {} allows {}..{}",
                        format_si(farads, Unit::Farad),
                        format_si(hertz, Unit::Hertz),
                        format_si(low, Unit::Ohm),
                        format_si(high, Unit::Ohm)
                    )),
            );
        }
    }
}

fn mcu_supply(e: &Elab, g: &Groups, mcu: usize) -> Option<usize> {
    let def = &e.parts[mcu].template.def;
    let pin = def.pins.iter().position(|p| p.kind == PinKind::PowerIn)?;
    g.of_pin(e, mcu, pin)
}

/// Whether this pin pushes a level onto its net.
fn drives(e: &Elab, g: &Groups, part: usize, pin: usize) -> bool {
    let def = &e.parts[part].template.def;
    match def.pins[pin].kind {
        PinKind::Output => true,
        // A bidirectional pin drives when the source uses it as an output.
        PinKind::Bidir => e.requests.iter().any(|r| {
            let f = def.functions.iter().find(|f| f.interface == r.interface);
            r.part == part
                && f.is_some_and(|f| {
                    f.roles.iter().enumerate().any(|(i, role)| {
                        let out = matches!(r.interface, Interface::Output | Interface::Pwm)
                            || (r.interface == Interface::Uart && role == "tx")
                            || (r.interface == Interface::Spi && role != "miso");
                        out && r.choice.is_some_and(|c| f.maps[c].pins[i] == pin) && g.of_pin(e, part, pin).is_some()
                    })
                })
        }),
        _ => false,
    }
}

/// The supply voltage of whatever drives a net, looking through one series
/// resistor.
fn driver_volts(e: &Elab, g: &Groups, net: usize, through: bool) -> Option<(f64, usize)> {
    let mut hops = Vec::new();
    for &(p, pin) in &g.nets[net].pins {
        let def = &e.parts[p].template.def;
        if drives(e, g, p, pin) {
            let supply = def.pins[pin].supply.as_deref().and_then(|s| def.pin(s));
            let volts = supply.and_then(|s| g.of_pin(e, p, s)).and_then(|n| g.nets[n].volts);
            if let Some(v) = volts {
                return Some((v, p));
            }
        }
        if through && def.class == PartClass::Resistor && def.pins.len() == 2 {
            hops.extend(g.of_pin(e, p, 1 - pin).filter(|n| g.nets[*n].kind == NetKind::Signal && *n != net));
        }
    }
    hops.into_iter().find_map(|n| driver_volts(e, g, n, false))
}

fn level_shift(e: &mut Elab, notes: &mut Vec<Diag>) {
    let g = group(e, None);
    for net in 0..g.nets.len() {
        if g.nets[net].kind != NetKind::Signal {
            continue;
        }
        let Some((high, driver)) = driver_volts(e, &g, net, true) else { continue };
        for &(part, pin) in &g.nets[net].pins {
            let def = e.parts[part].template.def.clone();
            let p = &def.pins[pin];
            if p.kind != PinKind::Input || def.is_virtual() {
                continue;
            }
            let Some(supply_pin) = p.supply.as_deref().and_then(|s| def.pin(s)) else { continue };
            let Some(supply) = g.of_pin(e, part, supply_pin) else { continue };
            let Some(volts) = g.nets[supply].volts else { continue };
            let vih = p.vih.map_or(0.7 * volts, |t| t.at(volts));
            let limit = [p.absolute.map(|r| r.max), p.absolute_over_supply.map(|o| volts + o)]
                .into_iter()
                .flatten()
                .fold(f64::INFINITY, f64::min);
            // 0.4 V is the usual sag of a loaded CMOS output.
            let too_low = high - 0.4 < vih;
            let too_high = high > limit;
            if !too_low && !too_high {
                continue;
            }
            let Some(shifter) = part_type(e, "LevelShift", "logic/level-shift") else { return };
            let owner = e.parts[part].path.clone();
            let path = format!("{owner}.shift_{}", p.name.to_lowercase());
            let at = here(e, part);
            let s = e.add_part(path.clone(), shifter.clone(), Row::new(), Some(at.clone()), Some("I004"));
            let term = |e: &Elab, name: &str| e.pin_terminal(s, shifter.def.pin(name).expect("LevelShift has A, Y, VCC and GND"));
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
                e.connect(gnd, terminal_on(&g, ground), &at);
            }
            e.parts[s].hints.push(PlacementHint::Near { part, pin: Some(pin), within_mm: 10.0 });
            let why = if too_low {
                format!("{owner}.{} needs {} for a high level", p.name, format_si(vih, Unit::Volt))
            } else {
                format!("{owner}.{} survives only {}", p.name, format_si(limit, Unit::Volt))
            };
            notes.push(
                Diag::note(
                    "I004",
                    format!("added a level shifter between {} and {owner}.{}", e.parts[driver].path, p.name),
                )
                .at(&at)
                .about(path)
                .help(format!("{why}, but {} drives {}", e.parts[driver].path, format_si(high, Unit::Volt))),
            );
        }
    }
}

fn test_points(e: &mut Elab, notes: &mut Vec<Diag>) {
    if !e.wants_test_points {
        return;
    }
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
                let name = g.of_pin(e, part, pin).map_or_else(
                    || e.parts[part].template.def.pins[pin].name.clone(),
                    |n| g.nets[n].name.clone(),
                );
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
    for (name, terminal, span, why) in wanted {
        let net = if terminal == usize::MAX { g.nets.iter().position(|n| n.name == name) } else { g.of[terminal] };
        // A through-hole contact can be probed from below already.
        let reachable = net.is_some_and(|n| {
            g.nets[n].pins.iter().any(|&(p, pin)| {
                let def = &e.parts[p].template.def;
                def.class == PartClass::TestPoint
                    || def.footprints.first().is_some_and(|f| {
                        def.class == PartClass::Connector
                            && f.pads.iter().any(|x| x.kind == PadKind::Tht && def.pins[pin].pads.contains(&x.num))
                            && !def.pins[pin].name.eq_ignore_ascii_case("shield")
                    })
            })
        });
        let path = format!("tp.{}", name.to_lowercase().replace('.', "_"));
        if reachable || e.parts.iter().any(|p| p.path == path) {
            continue;
        }
        let Some(tp) = part_type(e, "TestPoint", "passive") else { return };
        let at = span.clone().unwrap_or(Span { file: "<inferred>".into(), line: 1, col: 1, end_line: 1, end_col: 1 });
        let p = e.add_part(path.clone(), tp, Row::new(), Some(at.clone()), Some("I005"));
        e.parts[p].hints.push(PlacementHint::Bottom);
        let on = match net {
            Some(n) => terminal_on(&g, n),
            None => terminal,
        };
        let t = e.pin_terminal(p, 0);
        e.connect(t, on, &at);
        notes.push(Diag::note("I005", format!("added a test point on {name}")).at_opt(span.as_ref()).about(path).help(why));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pullup_window_matches_the_i2c_specification() {
        // UM10204 example: 3.3 V, 100 pF, fast mode.
        let (low, high) = i2c_pullup_window(3.3, 100e-12, 400e3);
        assert!((low - 966.7).abs() < 0.1);
        assert!((high - 3540.0).abs() < 1.0);
    }
}
