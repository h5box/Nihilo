//! What of a device the world can reach.

use super::cable::{self, Wire};
use nihilo_ir::*;

/// Volts of a USB source at the plug, USB Type-C 4.4.2: vSafe5V.
pub const USB_VOLTS: Range = Range { min: 4.75, max: 5.5 };
/// Supplies other than USB, as a share of the nominal voltage.
pub const SUPPLY_TOLERANCE: f64 = 0.05;

/// A metal contact that a finger, a cable or a tool can touch. Contacts on the
/// same net are one: whatever happens to one of them happens to all.
#[derive(Clone, Debug)]
pub struct Contact {
    /// `link.P2`, the first of those on the net.
    pub name: String,
    pub net: NetId,
    /// Everything on this net is in a USB socket, where nothing but a USB plug fits.
    pub usb: bool,
}

/// Where the harness feeds the device.
#[derive(Clone, Debug)]
pub struct Feed {
    /// Path of the part, for names.
    pub name: String,
    pub part: PartId,
    pub net: NetId,
    /// The source inside the harness part, and its stimulus for the voltage.
    pub element: String,
    pub knob: Option<String>,
    pub volts: f64,
    pub ohms: f64,
    /// Where it is plugged in.
    pub plug: Wire,
    pub usb: bool,
    /// The contact through which the current comes; without one the supply is
    /// soldered on as far as the design says, and nobody can plug in another.
    pub contact: Option<String>,
}

impl Feed {
    /// What the device has to work with.
    pub fn range(&self) -> Range {
        let around = |v: f64| Range::new(v * (1.0 - SUPPLY_TOLERANCE), v * (1.0 + SUPPLY_TOLERANCE));
        if self.usb && USB_VOLTS.contains(self.volts) { USB_VOLTS } else { around(self.volts) }
    }
}

/// An I2C bus.
#[derive(Clone, Debug)]
pub struct Wires {
    pub name: String,
    pub sda: NetId,
    pub scl: NetId,
    pub hertz: f64,
}

/// A terminal of the harness and the line on which the device listens to it.
#[derive(Clone, Debug)]
pub struct Serial {
    pub name: String,
    pub part: PartId,
    /// What the terminal drives.
    pub net: NetId,
    pub baud: f64,
    /// Level of an idle line.
    pub volts: f64,
}

impl Serial {
    /// Seconds for so many bytes: start bit, eight bits, stop bit.
    pub fn takes(&self, bytes: usize) -> f64 {
        bytes as f64 * 10.0 / self.baud
    }
}

#[derive(Clone, Debug)]
pub struct Button {
    pub name: String,
    pub part: PartId,
    /// The stimulus that is a finger, and the one that says how long the contact
    /// bounces.
    pub press: String,
    pub bounce: Option<(String, Range)>,
}

#[derive(Clone, Debug)]
pub struct Knob {
    /// `env.humidity`
    pub name: String,
    pub part: PartId,
    pub stimulus: String,
    pub default: f64,
    pub unit: Unit,
    pub range: Range,
}

/// A parameter of the electrical model that differs from piece to piece.
#[derive(Clone, Debug)]
pub struct Spread {
    pub part: PartId,
    pub element: String,
    pub param: String,
    pub value: Range,
}

/// Everything that can be attacked.
#[derive(Clone)]
pub struct Surface {
    pub contacts: Vec<Contact>,
    /// Names of contacts that are not struck: on ground, and on nothing.
    pub grounded: Vec<String>,
    pub loose: Vec<String>,
    pub feeds: Vec<Feed>,
    /// Harness parts that feed the device in a way nothing can change.
    pub fixed_feeds: Vec<String>,
    pub buses: Vec<Wires>,
    pub serials: Vec<Serial>,
    pub buttons: Vec<Button>,
    pub knobs: Vec<Knob>,
    pub spreads: Vec<Spread>,
}

impl Surface {
    pub fn of(d: &Design) -> Surface {
        let (contacts, grounded, loose) = contacts(d);
        let (feeds, fixed_feeds) = feeds(d);
        Surface {
            contacts,
            grounded,
            loose,
            feeds,
            fixed_feeds,
            buses: buses(d),
            serials: serials(d),
            buttons: buttons(d),
            knobs: knobs(d),
            spreads: spreads(d),
        }
    }

    /// The same as this scenario finds it.
    pub fn found_by(&self, d: &Design, sc: &Scenario) -> Surface {
        let mut out = self.clone();
        for f in &mut out.feeds {
            if let Some(knob) = &f.knob {
                f.volts = at_start(d, sc, f.part, knob);
            }
        }
        for k in &mut out.knobs {
            k.default = at_start(d, sc, k.part, &k.stimulus);
        }
        out
    }
}

fn contacts(d: &Design) -> (Vec<Contact>, Vec<String>, Vec<String>) {
    let (mut struck, mut grounded, mut loose) = (Vec::<Contact>::new(), Vec::new(), Vec::new());
    for (part, p) in d.real_parts().filter(|(id, _)| d.def(*id).class == PartClass::Connector) {
        let usb = is_usb(d, part);
        for (pin, net) in p.pins.iter().enumerate() {
            let name = d.pin_path(PinRef { part, pin });
            match *net {
                None => loose.push(name),
                Some(net) if net == d.ground => grounded.push(name),
                Some(net) => match struck.iter_mut().find(|c| c.net == net) {
                    Some(c) => c.usb &= usb,
                    None => struck.push(Contact { name, net, usb }),
                },
            }
        }
    }
    (struck, grounded, loose)
}

fn is_usb(d: &Design, part: PartId) -> bool {
    d.def(part).ports.iter().any(|p| p.interface == Interface::Usb)
}

/// Nets of the device with a declared voltage: number, name, volts.
pub fn rails(d: &Design) -> impl Iterator<Item = (NetId, &str, f64)> {
    let supply = |(id, n)| {
        let n: &Net = n;
        Some((id, n.name.as_str(), n.volts.filter(|v| *v > 0.0 && !cable::is_outside(n))?))
    };
    d.nets.iter().enumerate().filter_map(supply)
}

fn harness(d: &Design) -> impl Iterator<Item = (PartId, &Part)> {
    d.parts.iter().enumerate().filter(|(id, _)| d.def(*id).is_virtual())
}

fn feeds(d: &Design) -> (Vec<Feed>, Vec<String>) {
    let (mut out, mut fixed) = (Vec::new(), Vec::new());
    for (part, p) in harness(d) {
        let def = d.def(part);
        let output = def.pins.iter().position(|x| x.kind == PinKind::PowerOut);
        let Some((pin, net)) = output.and_then(|i| Some((i, p.pins[i]?))).filter(|(_, net)| *net != d.ground) else { continue };
        let sources = || p.elements.iter().filter(|e| e.kind == ElementKind::Supply);
        let direct = |e: &&Element| e.nodes.first() == Some(&Node::Pin(pin));
        let Some(e) = sources().find(|e| e.bind.contains_key("volts")).or_else(|| sources().find(direct)) else {
            fixed.push(p.path.clone());
            continue;
        };
        let knob = e.bind.get("volts").cloned();
        let contact = d.pins_on(net).find(|(r, _)| d.def(r.part).class == PartClass::Connector).map(|(r, _)| d.pin_path(r));
        out.push(Feed {
            name: p.path.clone(),
            part,
            net,
            element: e.name.clone(),
            volts: knob.as_ref().map_or(e.params["volts"], |k| untouched(d, part, k)),
            knob,
            ohms: e.params["ohms"],
            plug: cable::plug(d, net),
            usb: is_usb(d, part),
            contact,
        });
    }
    (out, fixed)
}

/// Value of a stimulus that no scenario has touched.
pub fn untouched(d: &Design, part: PartId, stimulus: &str) -> f64 {
    d.def(part).stimuli.iter().find(|s| s.name == stimulus).map_or(0.0, |s| s.default.value)
}

/// Value of a stimulus when a scenario begins.
pub fn at_start(d: &Design, sc: &Scenario, part: PartId, stimulus: &str) -> f64 {
    let mut set = sc.steps.iter().filter(|s| s.at == 0.0).filter_map(|s| match &s.action {
        Action::Set { part: p, stimulus: name, value, over } if *p == part && name == stimulus && *over == 0.0 => Some(*value),
        _ => None,
    });
    set.next_back().unwrap_or_else(|| untouched(d, part, stimulus))
}

fn buses(d: &Design) -> Vec<Wires> {
    let line = |b: &Bus, role: &str| b.nets.iter().find(|(r, _)| r == role).map(|(_, n)| *n);
    let wires = |b: &Bus| {
        let (sda, scl) = (line(b, "sda")?, line(b, "scl")?);
        Some(Wires { name: b.name.clone(), sda, scl, hertz: b.hertz.unwrap_or(100e3) })
    };
    d.buses.iter().filter(|b| b.interface == Interface::I2c).filter_map(wires).collect()
}

pub fn serials(d: &Design) -> Vec<Serial> {
    let one = |(part, p): (PartId, &Part)| {
        let port = d.def(part).ports.iter().find(|x| x.interface == Interface::Uart)?;
        let (_, pin) = port.roles.iter().find(|(role, _)| role == "rx")?;
        let value = |name: &str, silent: f64| p.params.get(name).map_or(silent, |q| q.value);
        Some(Serial { name: p.path.clone(), part, net: p.pins[*pin]?, baud: value("baud", 115_200.0), volts: value("volts", 3.3) })
    };
    harness(d).filter_map(one).collect()
}

/// Switches that a stimulus closes. A stimulus of the same part that is a time says
/// how long the contact bounces.
fn buttons(d: &Design) -> Vec<Button> {
    let one = |(part, p): (PartId, &Part)| {
        let def = d.def(part);
        if def.class != PartClass::Switch {
            return None;
        }
        let press =
            def.stimuli.iter().find(|s| s.default.unit == Unit::One && s.range.is_some_and(|r| r.contains(0.0) && r.contains(1.0)))?;
        let bounce = def.stimuli.iter().find_map(|s| Some((s.name.clone(), s.range.filter(|_| s.default.unit == Unit::Second)?)));
        Some(Button { name: p.path.clone(), part, press: press.name.clone(), bounce })
    };
    d.real_parts().filter_map(one).collect()
}

fn knobs(d: &Design) -> Vec<Knob> {
    let mut out = Vec::new();
    for (part, p) in d.parts.iter().enumerate() {
        for s in &d.def(part).stimuli {
            let default = s.default.value;
            out.push(Knob {
                name: format!("{}.{}", p.path, s.name),
                part,
                stimulus: s.name.clone(),
                default,
                unit: s.default.unit,
                range: s.range.unwrap_or(Range::new(default, default)),
            });
        }
    }
    out
}

/// Ceramic capacitors of class 2 come with 10 or 20 %.
const CAPACITOR_TOLERANCE: f64 = 0.2;

/// What the packages say about how pieces differ. Diodes and transistors have typical
/// values only, and are left as they are.
fn spreads(d: &Design) -> Vec<Spread> {
    let mut out = Vec::new();
    for (part, p) in d.real_parts() {
        let def = d.def(part);
        for e in &p.elements {
            let (param, value) = match e.kind {
                ElementKind::Resistor => match p.params.get("tolerance") {
                    Some(t) => ("ohms", around(e.params["ohms"], t.value)),
                    None => continue,
                },
                ElementKind::Capacitor if def.class == PartClass::Capacitor => ("farads", around(e.params["farads"], CAPACITOR_TOLERANCE)),
                ElementKind::Ldo => match e.nodes.get(1) {
                    Some(Node::Pin(out)) if def.pins[*out].operating.is_some() => ("volts", def.pins[*out].operating.unwrap()),
                    _ => continue,
                },
                _ => continue,
            };
            if !e.bind.contains_key(param) {
                out.push(Spread { part, element: e.name.clone(), param: param.into(), value });
            }
        }
    }
    out
}

fn around(value: f64, tolerance: f64) -> Range {
    Range::new(value * (1.0 - tolerance), value * (1.0 + tolerance))
}
