//! Logic: one driver per wire, levels the receiver understands, no floating
//! inputs, I2C within its standard.

use crate::facts::{Facts, Role};
use nihilo_ir::bus::i2c_pullup_window;
use nihilo_ir::*;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

/// The highest supply on which logic of 5 V works.
const SHIFTED_VOLTS: f64 = 5.5;

pub fn check(f: &Facts, out: &mut Diags) {
    for net in 0..f.d.nets.len() {
        contention(f, net, out);
        if f.d.nets[net].kind == NetKind::Signal {
            levels(f, net, out);
            stuck_high(f, net, out);
            floating(f, net, out);
            crossed(f, net, out);
            unpulled(f, net, out);
        }
    }
    half_duplex(f, out);
    unsent(f, out);
    selects(f, out);
    addresses(f, out);
    for b in &f.d.buses {
        if let (Interface::I2c, Some(hertz)) = (b.interface, b.hertz) {
            i2c(f, b, hertz, out);
        }
    }
}

/// Two outputs that can drive at once. The answers of an SPI bus take turns, as long as each chip
/// has a select line of its own, and so do outputs that one line switches on at different levels.
fn both_drive(f: &Facts, drivers: &[PinRef]) -> Option<(PinRef, PinRef)> {
    let pairs = drivers.iter().enumerate().flat_map(|(i, a)| drivers[i + 1..].iter().map(move |b| (*a, *b)));
    pairs.into_iter().find(|(a, b)| match (when(f, a), when(f, b)) {
        (When::Never, _) | (_, When::Never) => false,
        (When::At(x, high), When::At(y, other)) => x == y && high == other,
        _ => true,
    })
}

/// When an output drives: at one level of a net that somebody leads, or whatever happens.
enum When {
    Always,
    Never,
    At(NetId, bool),
}

fn when(f: &Facts, r: &PinRef) -> When {
    let def = f.d.def(r.part);
    let own = def.pins[r.pin].off_while.as_ref().and_then(|(by, high)| Some((def.pin(by)?, !high)));
    let selected = || {
        let answers = |p: &&PortDef| p.interface == Interface::Spi && p.roles.iter().any(|(role, pin)| role == "miso" && *pin == r.pin);
        let (_, cs) = def.ports.iter().find(answers)?.roles.iter().find(|(role, _)| role == "cs")?;
        Some((*cs, false))
    };
    let Some((pin, on)) = own.or_else(selected) else { return When::Always };
    let Some(net) = f.d.parts[r.part].pins[pin] else { return When::Always };
    match f.d.nets[net].kind {
        NetKind::Signal => When::At(net, on),
        // Held off by its board: only what a package says outright counts.
        kind if own.is_some() && (kind == NetKind::Power) != on => When::Never,
        _ => When::Always,
    }
}

fn contention(f: &Facts, net: NetId, out: &mut Diags) {
    let n = &f.d.nets[net];
    // A pin that goes both ways pushes as well while its chip answers. With the chip select on a supply it speaks I2C, and the
    // pin is a bit of its address.
    let answers = |r: &PinRef| {
        let on = |p: &PortDef, role: &str| p.roles.iter().find(|(x, _)| x == role).map(|(_, pin)| *pin);
        let selected = |cs: usize| f.d.parts[r.part].pins[cs].is_some_and(|n| f.d.nets[n].kind != NetKind::Power);
        let spi = f.d.def(r.part).ports.iter().filter(|p| p.interface == Interface::Spi && on(p, "miso") == Some(r.pin));
        !f.d.is_mcu(r.part) && spi.filter_map(|p| on(p, "cs")).any(selected)
    };
    let pushes = |r: &PinRef, role: Role| role == Role::Drives || (role == Role::Free && n.kind == NetKind::Signal && answers(r));
    let drivers: Vec<PinRef> = f.digital(net).filter(|(r, _, role)| pushes(r, *role)).map(|(r, _, _)| r).collect();
    if n.kind != NetKind::Signal {
        // One that feeds the net is no short; whether it can is said with C006.
        let feeds = f.lives_on(net).map(|(r, _)| r);
        for r in drivers.iter().filter(|r| Some(**r) != feeds) {
            out.push(
                f.about(Diag::error("C008", format!("output {} is shorted to {}", f.d.pin_path(*r), n.name)), r.part)
                    .about(f.d.pin_path(*r))
                    .about(&n.name),
            );
        }
    } else if let Some((a, b)) = both_drive(f, &drivers) {
        out.push(
            f.about(Diag::error("C007", format!("{} and {} both drive {}", f.d.pin_path(a), f.d.pin_path(b), n.name)), a.part)
                .about(f.d.pin_path(a))
                .about(f.d.pin_path(b))
                .about(&n.name)
                .help("two push-pull outputs on one wire fight; separate them or use open-drain"),
        );
    }
}

/// Volts at which it switches, with a small hysteresis: an input that watches a voltage. The two levels of
/// logic lie far apart.
fn is_comparator(pin: &PinDef) -> bool {
    matches!((pin.vih, pin.vil), (Some(up), Some(down)) if up.ratio == 0.0 && down.ratio == 0.0 && down.offset > 0.85 * up.offset)
}

/// A divider between supplies alone, and all of it below the lower threshold: made for the moment when the
/// supply is too high.
fn surely_low(f: &Facts, net: NetId, pin: &PinDef, high: f64) -> bool {
    // Each arm may be several resistors in a row.
    let (mut nets, mut at) = (vec![net], 0);
    while let Some(&here) = nets.get(at) {
        at += 1;
        if f.digital(here).any(|(_, _, role)| role == Role::Drives) {
            return false;
        }
        for (_, _, to) in f.resistors(here) {
            if f.d.nets[to].kind == NetKind::Signal && !nets.contains(&to) {
                nets.push(to);
            }
        }
    }
    pin.vil.is_some_and(|down| high < down.offset)
}

fn levels(f: &Facts, net: NetId, out: &mut Diags) {
    if let Some(level) = f.high_level(net) {
        level_of(f, net, level, "", out);
    }
    // Only what is higher then says something new.
    let held = f.high_level(net).map_or(0.0, |(v, _)| v);
    if let Some(level) = f.level_unplugged(net).filter(|(v, _)| *v > held * (1.0 + 1e-6)) {
        level_of(f, net, level, ", when what holds it lower is unplugged", out);
    }
}

/// What a level does to the pins of a net; `when` says at which moment, if it is not always.
fn level_of(f: &Facts, net: NetId, (high, driver): (f64, String), when: &str, out: &mut Diags) {
    for (r, pin, role) in f.digital(net) {
        let name = f.d.pin_path(r);
        if name == driver || f.d.def(r.part).is_virtual() {
            continue;
        }
        let supply = f.cell_volts(r);
        let show = |v| format_si(v, Unit::Volt);
        let ceiling = [pin.absolute.map(|a| a.max), pin.absolute_over_supply.and_then(|o| Some(supply? + o))]
            .into_iter()
            .flatten()
            .fold(f64::INFINITY, f64::min);
        if high > ceiling {
            out.push(
                f.about(
                    Diag::error("C010", format!("{driver} puts {} on {name}, which survives {}{when}", show(high), show(ceiling))),
                    r.part,
                )
                .about(name)
                .about(driver.clone())
                .help("use a level shifter or a divider"),
            );
            continue;
        }
        if let Some(range) = pin.operating.filter(|range| high > range.max * (1.0 + 1e-6)) {
            let text = format!("{driver} puts {} on {name}, which is made for {}{when}", show(high), range.show(Unit::Volt));
            out.push(f.about(Diag::error("C003", text), r.part).about(name).about(driver.clone()).help("use a level shifter or a divider"));
            continue;
        }
        if !when.is_empty() || matches!(role, Role::Drives | Role::Other) || f.may_measure(r) {
            continue; // It decides the level itself, or measures it.
        }
        // The gate of a transistor has a threshold but no supply.
        let vih = match (pin.vih, supply) {
            (Some(t), Some(v)) => t.at(v),
            (Some(t), None) if t.ratio == 0.0 => t.offset,
            (None, Some(v)) => 0.7 * v,
            _ => continue,
        };
        let reached = high - sag(f, net, high);
        if reached < vih && !(is_comparator(pin) && surely_low(f, net, pin, high)) {
            out.push(
                f.about(
                    Diag::error(
                        "C009",
                        format!("{name} may not see a high level: {driver} reaches {}, it needs {}", show(reached), show(vih)),
                    ),
                    r.part,
                )
                .about(name)
                .about(driver.clone())
                .help(match supply.filter(|v| *v > SHIFTED_VOLTS) {
                    None => "power both sides from the same supply or use a level shifter".to_string(),
                    Some(v) => format!(
                        "take a driver that reads {} as high (one with a fixed `vih`), or one that is fed with less than {}, which no shifter for logic bears",
                        show(high),
                        show(v)
                    ),
                }),
            );
        }
    }
}

/// How far below its supply the output of a net stays. A pull-up reaches the rail; a loaded output does not quite.
fn sag(f: &Facts, net: NetId, high: f64) -> f64 {
    let Some((out, driver, _)) = f.digital(net).find(|(_, _, role)| *role == Role::Drives) else { return 0.0 };
    let others = f.d.pins_on(net).filter(|(r, _)| *r != out).map(|(r, p)| match f.d.def(r.part).class {
        PartClass::Resistor | PartClass::Capacitor | PartClass::TestPoint => Some(0.0),
        _ if f.d.def(r.part).is_virtual() => None,
        _ => p.takes(high),
    });
    let through: f64 = f.resistors(net).map(|(_, ohms, _)| high / ohms).sum();
    driver.sag(others.sum::<Option<f64>>().map(|i| i + through))
}

/// What pulls a wire low through a resistor shares its voltage with what pulls it up.
fn stuck_high(f: &Facts, net: NetId, out: &mut Diags) {
    if f.digital(net).any(|(_, _, role)| matches!(role, Role::Drives | Role::Sinks | Role::Free)) {
        return;
    }
    // A way to ground that something opens and closes: a switch, a transistor or an output.
    let opens = |n: NetId| {
        f.digital(n).any(|(_, _, role)| matches!(role, Role::Drives | Role::Sinks))
            || f.ways(n).iter().any(|w| {
                matches!(w.element.kind, ElementKind::Switch | ElementKind::Nmos | ElementKind::Npn | ElementKind::Bridge)
                    && f.d.nets[w.to].kind == NetKind::Ground
            })
    };
    let (mut amps, mut siemens, mut by) = (0.0, 0.0, None);
    for (part, ohms, to) in f.resistors(net) {
        siemens += 1.0 / ohms;
        match f.d.nets[to].kind {
            NetKind::Power => amps += f.d.nets[to].volts.unwrap_or(0.0) / ohms,
            NetKind::Signal if opens(to) => by = Some(part),
            NetKind::Ground => {}
            // Whatever is behind that one is not known here.
            NetKind::Signal => return,
        }
    }
    let (Some(by), false) = (by, opens(net)) else { return };
    let low = amps / siemens;
    for (r, pin, role) in f.digital(net) {
        let (Role::Reads, false, Some(supply)) = (role, f.d.def(r.part).is_virtual(), f.cell_volts(r)) else { continue };
        let vil = pin.vil.map_or(0.3 * supply, |t| t.at(supply));
        if low > vil {
            let (name, show) = (f.d.pin_path(r), |v| format_si(v, Unit::Volt));
            let text = format!("{name} may not see a low level: {} pulls it down to {}, it needs {}", f.path(by), show(low), show(vil));
            out.push(
                f.about(Diag::error("C009", text), r.part)
                    .about(name)
                    .about(f.path(by))
                    .help("make the pull-up larger, or the resistor in series smaller"),
            );
        }
    }
}

fn floating(f: &Facts, net: NetId, out: &mut Diags) {
    // Only true inputs count: a processor pin has pull-ups firmware can enable.
    let victims: Vec<PinRef> = f
        .digital(net)
        .filter(|(r, p, role)| *role == Role::Reads && p.kind == PinKind::Input && !f.d.def(r.part).is_virtual())
        .map(|(r, _, _)| r)
        .collect();
    let Some(first) = victims.first() else { return };
    let mut seen = BTreeSet::from([net]);
    let mut todo = vec![net];
    while let Some(n) = todo.pop() {
        let held = f.d.nets[n].kind != NetKind::Signal
            || f.d.pins_on(n).any(|(r, p)| {
                // A chip with a ground of its own, or a reference, is set by what is tied to that.
                let of_its_own = p.kind == PinKind::Analog && victims.iter().all(|v| v.part == r.part);
                of_its_own
                    || matches!(f.role(r), Role::Drives | Role::Free)
                    || (f.role(r) == Role::Sinks && f.high_level(n).is_some())
                    || p.kind == PinKind::PowerOut
                    || f.d.def(r.part).class == PartClass::Connector
                    || !f.d.def(r.part).on_board()
            });
        if held {
            return;
        }
        for w in f.ways(n) {
            // A switch is open most of the time and a transistor may be off.
            let conducts = matches!(
                w.element.kind,
                ElementKind::Resistor
                    | ElementKind::Inductor
                    | ElementKind::Supply
                    | ElementKind::Battery
                    | ElementKind::Pmsm
                    | ElementKind::Dcmotor
            );
            if conducts && seen.insert(w.to) {
                todo.push(w.to);
            }
        }
    }
    let name = f.d.pin_path(*first);
    out.push(
        f.about(Diag::error("C011", format!("input {name} floats: nothing defines its level")), first.part)
            .about(name)
            .help("drive it, or add a pull-up or pull-down resistor"),
    );
}

/// `sda` or `scl`, when a pin serves an I2C bus by its function or by the port it
/// belongs to.
fn i2c_role(d: &Design, r: PinRef) -> Option<&str> {
    let functions = d.functions.iter().filter(|x| x.part == r.part && x.interface == Interface::I2c).flat_map(|x| &x.pins);
    let ports = d.def(r.part).ports.iter().filter(|p| p.interface == Interface::I2c).flat_map(|p| &p.roles);
    functions.chain(ports).find(|(_, pin)| *pin == r.pin).map(|(role, _)| role.as_str())
}

fn crossed(f: &Facts, net: NetId, out: &mut Diags) {
    let end = |role: &str| f.d.pins_on(net).map(|(r, _)| r).find(|r| i2c_role(f.d, *r) == Some(role));
    let (Some(data), Some(clock)) = (end("sda"), end("scl")) else { return };
    let part = if f.d.is_mcu(clock.part) { data.part } else { clock.part };
    let (data, clock) = (f.d.pin_path(data), f.d.pin_path(clock));
    out.push(
        f.about(Diag::error("C014", format!("{data} is the data line of I2C and {clock} the clock, but one wire connects them")), part)
            .about(data)
            .about(clock)
            .help("swap the two wires of one of these parts"),
    );
}

/// Standard mode, UM10204.
const SLOWEST_I2C_HERTZ: f64 = 100e3;

/// Inference sizes the pull-ups of a bus. Where pins are wired one by one, it does
/// not see any.
fn unpulled(f: &Facts, net: NetId, out: &mut Diags) {
    let by_name = f.d.pins_on(net).find(|(r, _)| f.d.is_mcu(r.part) && f.role(*r) == Role::Free);
    let Some(mcu) = by_name.map(|(r, _)| r.part) else { return };
    let mut others = f.d.pins_on(net).map(|(r, _)| r).filter(|r| r.part != mcu && !f.d.def(r.part).is_virtual());
    let Some(target) = others.find(|r| i2c_role(f.d, *r).is_some()) else { return };
    let (siemens, volts) = pull_ups(f, net);
    if siemens > 0.0 {
        // Nobody knows the clock here; a wire that is too slow for the slowest is too slow for all.
        let (low, high) = i2c_pullup_window(volts, f.d.loaded_farads(net), SLOWEST_I2C_HERTZ);
        if 1.0 / siemens > 1.02 * high {
            let [ohms, high] = [1.0 / siemens, high].map(|x| format_si(x, Unit::Ohm));
            let farads = format_si(f.d.loaded_farads(net), Unit::Farad);
            let text = format!(
                "{} has {farads} and {ohms} to its supply: too slow for I2C, which wants {high} at most even at 100kHz",
                f.d.nets[net].name
            );
            let help =
                if low < 1.0 / siemens { "a smaller resistor, or less capacitance at the wire" } else { "less capacitance at the wire" };
            out.push(f.about(Diag::warning("C013", text), target.part).about(&f.d.nets[net].name).help(help));
        }
        return;
    }
    let port = f.d.def(target.part).ports.iter().find(|p| p.interface == Interface::I2c).map_or("i2c", |p| &p.name);
    out.push(
        f.about(Diag::warning("C013", format!("{} has no pull-up; I2C cannot work without one", f.d.nets[net].name)), target.part)
            .about(&f.d.nets[net].name)
            .help(format!("write `{}.i2c(bus) -- {}.{port}`, and fitting ones are added", f.path(mcu), f.path(target.part))),
    );
}

/// Where both sides send on one wire there are moments when neither does.
fn half_duplex(f: &Facts, out: &mut Diags) {
    let mut told = BTreeSet::new();
    for x in f.d.functions.iter().filter(|x| x.interface == Interface::Half) {
        let Some(net) = x.pins.first().and_then(|(_, pin)| f.d.parts[x.part].pins[*pin]) else { continue };
        // One in the way of a spark is no obstacle to what rests.
        let behind = || f.resistors(net).any(|(_, _, to)| f.d.nets[to].kind == NetKind::Signal && pull_ups(f, to).0 > 0.0);
        if pull_ups(f, net).0 > 0.0 || behind() || !told.insert(net) {
            continue;
        }
        let name = &f.d.nets[net].name;
        let text = format!("{name} floats while nobody sends: what it catches then is read as characters");
        let help =
            format!("a pull-up lets it rest high, as a serial wire has to: `{} -- r_rest: Res(10k) -- {}`", x_pin(f, x), supply(f, x));
        out.push(f.about(Diag::warning("C013", text), x.part).about(name).help(help));
    }
}

/// The net that a pull-up of this function leads to.
fn supply<'a>(f: &Facts<'a>, x: &PinFunction) -> &'a str {
    let pin = x.pins.first().map(|(_, pin)| PinRef { part: x.part, pin: *pin });
    pin.and_then(|r| f.d.supply_net(r)).map_or("its supply", |n| &f.d.nets[n].name)
}

/// The pin of a function as the source writes it.
fn x_pin(f: &Facts, x: &PinFunction) -> String {
    let role = x.pins.first().map_or("", |(role, _)| role.as_str());
    format!("{}.{}({}).{role}", f.path(x.part), x.interface.name(), x.label)
}

/// Chips that share the wires of an SPI answer both at once if both believe to be selected.
/// Until the firmware runs, and while the microcontroller sleeps, only a resistor says no.
fn selects(f: &Facts, out: &mut Diags) {
    let mut by_answer: BTreeMap<NetId, Vec<(PinRef, NetId)>> = BTreeMap::new();
    for (part, p) in f.d.real_parts().filter(|(id, _)| !f.d.is_mcu(*id)) {
        for port in f.d.def(part).ports.iter().filter(|p| p.interface == Interface::Spi) {
            let pin = |role: &str| port.roles.iter().find(|(r, _)| r == role).map(|(_, pin)| *pin);
            let net = |role: &str| p.pins[pin(role)?];
            if let (Some(answer), Some(cs), Some(select)) = (net("miso"), pin("cs"), net("cs")) {
                by_answer.entry(answer).or_default().push((PinRef { part, pin: cs }, select));
            }
        }
    }
    for all in by_answer.into_values().filter(|all| all.len() > 1) {
        for (r, net) in all {
            let lets_go = f.d.nets[net].kind == NetKind::Signal && f.d.pins_on(net).any(|(x, _)| f.d.is_mcu(x.part));
            if lets_go && pull_ups(f, net).0 == 0.0 {
                let name = f.d.pin_path(r);
                let text = format!("{name} floats until the firmware runs, and others answer on the same wire");
                let high = f.d.supply_net(r).map_or("its supply", |n| &f.d.nets[n].name);
                let to = f.path(r.part).replace('.', "_");
                let help = format!("a pull-up keeps it off the bus: `{name} -- r_{to}: Res(10k) -- {high}`");
                out.push(f.about(Diag::warning("C013", text), r.part).about(name).help(help));
            }
        }
    }
}

/// A microcontroller lets go of its serial output until the firmware sets it up, and what passes a wire on makes
/// characters of what it catches.
fn unsent(f: &Facts, out: &mut Diags) {
    for x in f.d.functions.iter().filter(|x| x.interface == Interface::Uart) {
        let Some((_, pin)) = x.pins.iter().find(|(role, _)| role == "tx") else { continue };
        let Some(net) = f.d.parts[x.part].pins[*pin] else { continue };
        let pulled = f.resistors(net).any(|(_, _, to)| f.d.nets[to].kind != NetKind::Signal)
            || f.d.pins_on(net).any(|(r, p)| r.part != x.part && p.pull_ohms.is_some());
        let passes_on = |r: &PinRef| {
            let def = f.d.def(r.part);
            def.class == PartClass::Logic && def.ports.is_empty() && def.pins[r.pin].kind.is_digital()
        };
        if let (false, Some((to, _))) = (pulled, f.d.pins_on(net).find(|(r, _)| passes_on(r))) {
            let name = &f.d.nets[net].name;
            let text = format!("{name} floats until the firmware runs, and what {} catches then may go on as characters", f.d.pin_path(to));
            let pin = f.d.pin_path(PinRef { part: x.part, pin: *pin });
            let high = f.d.supply_net(to).map_or("its supply", |n| &f.d.nets[n].name);
            let help = format!(
                "a pull-up lets the line rest high, if the chip has none at this pin after reset: `{pin} -- r_rest: Res(10k) -- {high}`"
            );
            out.push(f.about(Diag::note("C013", text), to.part).about(name).help(help));
        }
    }
}

/// What pulls a wire up to a supply, in siemens, and the highest voltage it pulls to.
fn pull_ups(f: &Facts, net: NetId) -> (f64, f64) {
    let mut siemens = 0.0;
    let mut volts = 0.0f64;
    for (_, ohms, to) in f.resistors(net) {
        if f.d.nets[to].kind == NetKind::Power {
            siemens += 1.0 / ohms;
            volts = volts.max(f.d.nets[to].volts.unwrap_or(0.0));
        }
    }
    for (r, _) in f.d.pins_on(net) {
        for port in &f.d.def(r.part).ports {
            if let Some(ohms) = port.pullup_ohms
                && port.roles.iter().any(|(_, p)| *p == r.pin)
            {
                siemens += 1.0 / ohms;
                volts = volts.max(f.d.supply_net(r).and_then(|n| f.d.nets[n].volts).unwrap_or(0.0));
            }
        }
    }
    (siemens, volts)
}

/// Whatever shares both wires shares the bus, whether its port or its pins were wired.
fn addresses(f: &Facts, out: &mut Diags) {
    let mut taken: BTreeMap<(NetId, NetId, u8), PartId> = BTreeMap::new();
    let mut numbered: BTreeMap<(NetId, u64), PartId> = BTreeMap::new();
    let mut further = Vec::new();
    for (id, p) in f.d.real_parts() {
        let half = f.d.def(id).ports.iter().filter(|p| p.interface == Interface::Half);
        for net in half.filter_map(|port| p.pins[port.roles.iter().find(|(r, _)| r == "data")?.1]) {
            if let Some(number) = crate::bus::number(f.d, id)
                && let Some(other) = numbered.insert((net, number), id)
            {
                let text = format!("{} and {} both answer to the number {number} on one wire", f.path(other), f.path(id));
                out.push(f.about(Diag::error("C012", text), id).about(f.path(other)).help(crate::bus::OWN_NUMBER));
            }
        }
        for port in f.d.def(id).ports.iter().filter(|p| p.interface == Interface::I2c) {
            let net = |role: &str| f.d.parts[id].pins[port.roles.iter().find(|(r, _)| r == role)?.1];
            let (Some(a), Some(data), Some(clock)) = (port.address, net("sda"), net("scl")) else { continue };
            further.extend(port.also.iter().map(|also| ((data, clock, *also), id)));
            if let Some(other) = taken.insert((data, clock, a), id) {
                let text = format!("{} and {} both answer to I2C address 0x{a:02x}", f.path(other), f.path(id));
                out.push(
                    f.about(Diag::error("C012", text), id)
                        .about(f.path(other))
                        .help("choose a variant with another address or use a second bus"),
                );
            }
        }
    }
    // One address for all of a kind is meant to reach several of them. Whoever has it for its own is hit by mistake.
    for (at, id) in further {
        if let Some(own) = taken.get(&at).filter(|own| **own != id) {
            let text = format!("{} answers to I2C address 0x{:02x} as well, which is that of {}", f.path(id), at.2, f.path(*own));
            let help = format!("until its firmware ends that, each write to {} reaches both: let it do so before all else", f.path(*own));
            out.push(f.about(Diag::warning("C012", text), id).about(f.path(*own)).help(help));
        }
    }
}

fn i2c(f: &Facts, b: &Bus, hertz: f64, out: &mut Diags) {
    for (role, net) in &b.nets {
        let name = &f.d.nets[*net].name;
        let (siemens, volts) = pull_ups(f, *net);
        if siemens == 0.0 {
            out.push(
                Diag::error("C013", format!("{name} has no pull-up; the bus {} can never go high", b.name))
                    .at_opt(f.d.nets[*net].origin.as_ref())
                    .about(name),
            );
            continue;
        }
        let farads = f.d.loaded_farads(*net);
        let (low, high) = i2c_pullup_window(volts, farads, hertz);
        let ohms = 1.0 / siemens;
        // Two percent of slack for resistor tolerance.
        if ohms < 0.98 * low || ohms > 1.02 * high {
            out.push(
                Diag::error(
                    "C013",
                    format!(
                        "the pull-ups on {}.{role} add up to {}; {} at {} needs {}..{}",
                        b.name,
                        format_si(ohms, Unit::Ohm),
                        format_si(farads, Unit::Farad),
                        format_si(hertz, Unit::Hertz),
                        format_si(low, Unit::Ohm),
                        format_si(high, Unit::Ohm)
                    ),
                )
                .at_opt(f.d.nets[*net].origin.as_ref())
                .about(name)
                .data(json!({ "ohms": ohms, "low": low, "high": high })),
            );
        }
    }
}
