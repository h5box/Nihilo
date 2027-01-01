//! What of a device the world can reach.

use super::attack::CONNECTED;
use super::cable::{self, Wire};
use super::proof::FOLLOWS_AMBIENT;
use nihilo_ir::*;
use std::collections::BTreeSet;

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
    /// The pin of the harness through which it comes, and the net of the device.
    pub pin: PinRef,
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
    /// Cells that a person puts in, one way round or the other.
    pub cells: bool,
    /// Its voltage comes about inside a power brick, a charger or a battery, where nobody can turn it. For another voltage
    /// its plug is pulled and a laboratory supply put on the net. `volts` is unknown until the device has run.
    pub inside: bool,
    /// Nothing but the source and the wires of its cable stand between the two pins, so that turning it turns the feed.
    pub bare: bool,
    /// Its other pole, where that is not on the ground of the device: a protection or a transistor lies between the two.
    pub back: Option<PinRef>,
    /// How full a battery is has a stimulus of its own, and it has neither tolerance nor ripple.
    pub battery: bool,
    /// Scenarios that plug it in or take it away while another feed keeps the processors at work, as the
    /// charger of a device with a cell of its own.
    pub goes: Vec<String>,
}

impl Feed {
    /// What the device has to work with.
    pub fn range(&self) -> Range {
        let around = |v: f64| Range::new(v * (1.0 - SUPPLY_TOLERANCE), v * (1.0 + SUPPLY_TOLERANCE));
        if self.battery {
            return Range::new(self.volts, self.volts);
        }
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
    /// Every piece has some value of the range for good.
    pub differs: bool,
}

/// A parameter of the electrical model that differs from piece to piece.
#[derive(Clone, Debug)]
pub struct Spread {
    pub part: PartId,
    pub element: String,
    pub param: String,
    pub value: Range,
}

/// A part that wires of the harness end on and that is no connector, by its class.
#[derive(Clone, Debug, PartialEq)]
pub struct Wired {
    pub part: String,
    pub class: PartClass,
    pub pins: Vec<String>,
}

/// Contacts that no spark is sent into, by the reason.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spared {
    pub grounded: Vec<String>,
    pub loose: Vec<String>,
    /// In the housing, says the package.
    pub inside: Vec<String>,
    /// Not struck because the class of their part does not call them contacts.
    pub wired: Vec<Wired>,
}

/// Everything that can be attacked.
#[derive(Clone)]
pub struct Surface {
    pub contacts: Vec<Contact>,
    /// Names of contacts that are not struck.
    pub spared: Spared,
    pub feeds: Vec<Feed>,
    /// Harness parts that feed the device in a way nothing can change.
    pub fixed_feeds: Vec<String>,
    pub buses: Vec<Wires>,
    pub serials: Vec<Serial>,
    pub buttons: Vec<Button>,
    pub knobs: Vec<Knob>,
    /// What instruments of the harness could do and no scenario asks for.
    pub unasked: Vec<String>,
    pub spreads: Vec<Spread>,
}

impl Surface {
    pub fn of(d: &Design) -> Surface {
        let (contacts, spared) = contacts(d);
        let (feeds, fixed_feeds) = feeds(d);
        let (knobs, unasked) = knobs(d);
        Surface {
            contacts,
            spared: Spared { wired: wired(d), ..spared },
            feeds,
            fixed_feeds,
            buses: buses(d),
            serials: serials(d),
            buttons: buttons(d),
            knobs,
            unasked,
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
            // What a proof leaves out of the scenario: a feed that it plugs in is plugged in all along.
            if k.stimulus == CONNECTED && out.feeds.iter().any(|f| f.part == k.part) {
                continue;
            }
            k.default = at_start(d, sc, k.part, &k.stimulus);
        }
        out
    }
}

fn contacts(d: &Design) -> (Vec<Contact>, Spared) {
    let (mut struck, mut spared) = (Vec::<Contact>::new(), Spared::default());
    for (part, p) in d.real_parts().filter(|(id, _)| d.def(*id).class == PartClass::Connector) {
        let usb = is_usb(d, part);
        for (pin, net) in p.pins.iter().enumerate() {
            let name = d.pin_path(PinRef { part, pin });
            match *net {
                None => spared.loose.push(name),
                Some(net) if net == d.ground => spared.grounded.push(name),
                _ if d.def(part).pins[pin].inside => spared.inside.push(name),
                Some(net) => match struck.iter_mut().find(|c| c.net == net) {
                    Some(c) => c.usb &= usb,
                    None => struck.push(Contact { name, net, usb }),
                },
            }
        }
    }
    (struck, spared)
}

/// Pads for wires, holders of cells and boards of others that something of the harness is wired to.
fn wired(d: &Design) -> Vec<Wired> {
    let outside = |net: NetId| d.pins_on(net).any(|(r, _)| d.def(r.part).is_virtual());
    let one = |(part, p): (PartId, &Part)| {
        let def = d.def(part);
        let class = def.class;
        if !matches!(class, PartClass::Other | PartClass::Battery | PartClass::Module | PartClass::TestPoint) {
            return None;
        }
        // Where only the net is known, a chip on it need not be what the wire ends on.
        let bare = p.elements.is_empty() && def.behavior.is_none() && class != PartClass::TestPoint;
        let wired = |(pin, net): &(usize, &Option<NetId>)| {
            let here = PinRef { part, pin: *pin };
            net.is_some_and(|net| net != d.ground && (d.plugs.iter().any(|(_, real)| *real == here) || bare && outside(net)))
        };
        let pins: Vec<String> = p.pins.iter().enumerate().filter(wired).map(|(pin, _)| d.pin_path(PinRef { part, pin })).collect();
        (!pins.is_empty()).then(|| Wired { part: p.path.clone(), class, pins })
    };
    d.real_parts().filter_map(one).collect()
}

/// The nets of two contacts beside each other in one connector, which a slipping wire or a whisker of
/// solder joins.
pub fn neighbours(d: &Design) -> Vec<[NetId; 2]> {
    let connectors = d.real_parts().filter(|(id, _)| d.def(*id).class == PartClass::Connector);
    connectors.flat_map(|(_, p)| p.pins.windows(2).filter_map(|two| Some([two[0]?, two[1]?])).filter(|[a, b]| a != b)).collect()
}

pub fn is_usb(d: &Design, part: PartId) -> bool {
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

/// The harness, and the cells of the device, on its board or at the end of a cable: they can be put in
/// the wrong way round like any other source.
fn sources(d: &Design) -> impl Iterator<Item = (PartId, &Part)> {
    d.parts.iter().enumerate().filter(|(id, _)| !d.def(*id).on_board() || d.def(*id).class == PartClass::Battery)
}

/// Of a laboratory supply that stands in for another source.
const STAND_IN_OHMS: f64 = 0.05;

pub(super) fn feeds(d: &Design) -> (Vec<Feed>, Vec<String>) {
    let (mut out, mut fixed) = (Vec::new(), Vec::new());
    for (part, p) in sources(d) {
        let def = d.def(part);
        // Cells have two wires like a resistor, and a pin on which a source stands is one that feeds. What the harness shows as a
        // voltage is none, but a battery is one wherever it is.
        let plus = |pin: usize, kind: ElementKind| p.elements.iter().any(|e| e.kind == kind && e.nodes.first() == Some(&Node::Pin(pin)));
        let feeds = |pin: &usize| {
            def.pins[*pin].kind == PinKind::PowerOut
                || plus(*pin, ElementKind::Battery)
                || !def.is_virtual() && plus(*pin, ElementKind::Supply)
        };
        let outputs: Vec<usize> = (0..def.pins.len()).filter(feeds).collect();
        for &pin in &outputs {
            // A value that a part of the bench shows as a voltage feeds nobody.
            let feeds = |net: &NetId| *net != d.ground && d.pins_on(*net).any(|(r, _)| r.part != part);
            let Some(net) = p.pins[pin].filter(feeds) else { continue };
            let name = if outputs.len() == 1 { p.path.clone() } else { format!("{}.{}", p.path, def.pins[pin].name) };
            let sources = || p.elements.iter().filter(|e| e.kind == ElementKind::Supply);
            let direct = |e: &&Element| e.nodes.first() == Some(&Node::Pin(pin));
            // Something may lie between a source and the only pin that it can feed.
            let only = || sources().find(|e| outputs.len() == 1 && e.bind.contains_key("volts"));
            let e = only().or_else(|| sources().find(direct));
            if e.is_none() && outputs.len() != 1 {
                fixed.push(name);
                continue;
            }
            let knob = e.and_then(|e| e.bind.get("volts").cloned());
            let cell = || p.elements.iter().find(|e| e.kind == ElementKind::Battery);
            let back = way_back(d, part, pin, e.or_else(cell)).filter(|r| p.pins[r.pin] != Some(d.ground));
            let pin = PinRef { part, pin };
            let is_contact = |r: &PinRef| d.def(r.part).class == PartClass::Connector;
            let said = d.plugged(pin).find(is_contact);
            let contact = said.or_else(|| d.pins_on(net).map(|(r, _)| r).find(is_contact)).map(|r| d.pin_path(r));
            let holds_cells = |r: PinRef| d.def(r.part).class == PartClass::Battery;
            let cells = holds_cells(pin) || d.plugged(pin).any(holds_cells) || d.pins_on(net).any(|(r, _)| holds_cells(r));
            out.push(Feed {
                name,
                part,
                pin,
                net,
                element: e.map_or(String::new(), |e| e.name.clone()),
                volts: match (&knob, e) {
                    (Some(k), _) => untouched(d, part, k),
                    (None, Some(e)) => e.params["volts"],
                    (None, None) => 0.0,
                },
                knob,
                ohms: e.map_or(STAND_IN_OHMS, |e| e.params["ohms"]),
                plug: cable::plug(d, pin),
                usb: is_usb(d, part),
                contact,
                cells,
                inside: e.is_none(),
                bare: e.is_some_and(|e| {
                    let ground = |n: &Node| matches!(n, Node::Pin(p) if def.pins[*p].kind == PinKind::Ground);
                    e.nodes.get(1).is_some_and(ground) && turns_with_its_source(p, e, pin.pin)
                }),
                back,
                battery: cell().is_some(),
                goes: Vec::new(),
            });
        }
    }
    (out, fixed)
}

/// The connected pin that the current of a source comes back through. Where none is called a ground, it is the one that is the
/// fewest elements away from the minus of the source.
fn way_back(d: &Design, part: PartId, pin: usize, source: Option<&Element>) -> Option<PinRef> {
    let p = &d.parts[part];
    let connected = |i: &usize| *i != pin && p.pins[*i].is_some();
    let grounds = |i: &usize| d.def(part).pins[*i].kind == PinKind::Ground;
    if let Some(ground) = (0..p.pins.len()).filter(connected).find(grounds) {
        return Some(PinRef { part, pin: ground });
    }
    let source = source?;
    let mut reached = vec![source.nodes.get(1)?];
    let mut next = 0;
    while let Some(from) = reached.get(next).copied() {
        next += 1;
        match from {
            Node::Pin(i) if connected(i) => return Some(PinRef { part, pin: *i }),
            Node::Pin(i) if *i == pin => continue,
            _ => {}
        }
        for e in p.elements.iter().filter(|e| !std::ptr::eq(*e, source) && e.nodes.contains(from)) {
            reached.extend(e.nodes.iter().filter(|n| !reached.contains(n)).collect::<Vec<_>>());
        }
    }
    None
}

/// Whether a voltage of the other sign in the source does the same as both wires of the part the other way round. A resistor, a coil, a
/// contact and two diodes that stand against each other know no direction; what else is in the part does, and has to be none.
fn turns_with_its_source(p: &Part, source: &Element, pin: usize) -> bool {
    use ElementKind::*;
    let on = |n: &Node| p.elements.iter().filter(|e| e.nodes.contains(n)).collect::<Vec<_>>();
    let alike = |a: &Element, b: &Element| a.params == b.params && a.bind == b.bind;
    // The same diode from the other side, with nothing else between the two.
    let opposed = |e: &Element| {
        let meets = |end: usize| matches!(on(&e.nodes[end])[..], [a, b] if a.nodes[end] == b.nodes[end] && a.kind == b.kind && alike(a, b));
        (0..2).any(|end| matches!(e.nodes[end], Node::Internal(_)) && meets(end))
    };
    let either = |e: &&Element| match e.kind {
        Resistor | Inductor | Switch | Capacitor => true,
        Diode => opposed(e),
        _ => std::ptr::eq(*e, source),
    };
    if !p.elements.iter().all(|e| either(&e)) {
        return false;
    }
    // Along what carries a current for good.
    let mut reached = vec![&source.nodes[0]];
    let mut next = 0;
    while let Some(from) = reached.get(next).copied() {
        next += 1;
        for e in on(from).into_iter().filter(|e| matches!(e.kind, Resistor | Inductor | Switch)) {
            reached.extend(e.nodes.iter().filter(|n| *n != &source.nodes[1] && !reached.contains(n)).collect::<Vec<_>>());
        }
    }
    reached.contains(&&Node::Pin(pin))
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

/// Terminals that can say something to the device.
pub fn serials(d: &Design) -> Vec<Serial> {
    // A plug and a test point hear nothing.
    let hears = |net: NetId| {
        d.pins_on(net).any(|(r, _)| !matches!(d.def(r.part).class, PartClass::Harness | PartClass::Connector | PartClass::TestPoint))
    };
    let one = |(part, p): (PartId, &Part)| {
        let port = d.def(part).ports.iter().find(|x| x.interface == Interface::Uart)?;
        // Some name the roles as the device sees them, others as the terminal does.
        let (_, pin) = port.roles.iter().find(|(_, pin)| d.def(part).pins[*pin].kind == PinKind::Output)?;
        let value = |name: &str, silent: f64| p.params.get(name).map_or(silent, |q| q.value);
        let net = p.pins[*pin].filter(|net| hears(*net))?;
        Some(Serial { name: p.path.clone(), part, net, baud: value("baud", 115_200.0), volts: value("volts", 3.3) })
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

/// Nets beside ground on which a source of the harness stands: the minus of a cell whose protection
/// lies in that line, and every cell of a pack but the lowest.
pub fn feet(d: &Design) -> BTreeSet<NetId> {
    let foot = |p: &Part, e: &Element| match e.nodes.get(1) {
        Some(Node::Pin(pin)) if e.kind == ElementKind::Supply => p.pins[*pin].filter(|net| *net != d.ground),
        _ => None,
    };
    sources(d).flat_map(|(_, p)| p.elements.iter().filter_map(move |e| foot(p, e))).collect()
}

/// What scenarios make of a stimulus, from the smallest to the largest value, and its start value.
fn asked(d: &Design, part: PartId, stimulus: &str) -> Option<Range> {
    let set = |action: &Action| match action {
        Action::Set { part: p, stimulus: s, value, .. } | Action::Pulse { part: p, stimulus: s, value, .. } => {
            (*p == part && s == stimulus).then_some(*value)
        }
        _ => None,
    };
    let start = untouched(d, part, stimulus);
    let all = d.scenarios.iter().flat_map(|sc| &sc.steps).filter_map(|s| set(&s.action)).filter(|v| *v != start);
    all.fold(None, |r: Option<Range>, v| {
        let r = r.unwrap_or(Range::new(start, start));
        Some(Range::new(r.min.min(v), r.max.max(v)))
    })
}

/// What the knobs of such a part say happens around it: heat, a finger, a cable, what pulls at a shaft, unless
/// they say otherwise.
pub fn is_told_by_the_world(class: PartClass) -> bool {
    matches!(class, PartClass::Sensor | PartClass::Switch | PartClass::Harness | PartClass::Motor | PartClass::Servo)
}

/// The class of a part, by who has it in hands. A battery is delivered with the device, but is plugged or soldered in,
/// turned round, emptied and filled by people, like what the harness brings.
pub fn handled(d: &Design, part: PartId) -> PartClass {
    let class = d.def(part).class;
    if class == PartClass::Battery { PartClass::Harness } else { class }
}

fn knobs(d: &Design) -> (Vec<Knob>, Vec<String>) {
    let (mut out, mut unasked) = (Vec::new(), Vec::new());
    for (part, p) in d.parts.iter().enumerate() {
        for s in &d.def(part).stimuli {
            let default = s.default.value;
            let name = format!("{}.{}", p.path, s.name);
            let asked = asked(d, part, &s.name);
            if s.instrument && asked.is_none() {
                unasked.push(name);
                continue;
            }
            let range = asked.filter(|_| s.instrument).or(s.range).unwrap_or(Range::new(default, default));
            // The air around what hangs at the device is that of the device, unless a scenario says otherwise.
            let air = d.def(part).class == PartClass::Harness && s.name == FOLLOWS_AMBIENT && asked.is_none();
            let (low, high) = (range.min.max(d.limits.ambient_c.min), range.max.min(d.limits.ambient_c.max));
            out.push(Knob {
                name,
                part,
                stimulus: s.name.clone(),
                default,
                unit: s.default.unit,
                range: if air && low <= high { Range::new(low, high) } else { range },
                differs: s.differs || !is_told_by_the_world(handled(d, part)),
            });
        }
    }
    (out, unasked)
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
                    // Of a switch the range is what it may carry, and what it regulates to lies beyond. That of
                    // a charger begins at nothing, as empty as a cell can be.
                    Some(Node::Pin(out)) => match def.pins[*out].operating.filter(|r| r.contains(e.params["volts"]) && !r.contains(0.0)) {
                        Some(range) => ("volts", unloaded(d, p, e, range)),
                        None => continue,
                    },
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

/// What a regulator makes without a load and with an input no higher than its output, so that with
/// what this device asks of it no piece leaves the range of its datasheet: that holds for every load
/// and input.
fn unloaded(d: &Design, p: &Part, e: &Element, range: Range) -> Range {
    let volts = e.params["volts"];
    let input = match e.nodes.first() {
        Some(Node::Pin(pin)) => p.pins[*pin].and_then(|net| d.nets[net].volts),
        _ => None,
    };
    let higher = e.params["line"] * (input.unwrap_or(volts) - volts).max(0.0);
    let limit = e.params["limit"];
    let lower = e.params["out_ohms"] * d.limits.supply_amps.map_or(limit, |a| a.min(limit));
    Range::new((range.min + lower).min(volts), (range.max - higher).max(volts))
}

fn around(value: f64, tolerance: f64) -> Range {
    Range::new(value * (1.0 - tolerance), value * (1.0 + tolerance))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A supply with several outputs feeds the device through each of them.
    #[test]
    fn a_supply_with_two_outputs() {
        let mut p = nihilo_lang::Project::detached();
        let twin = "package \"1.0.0\"\nbrief \"Two rails\"\npart Twin {\n class harness\n brief \"Two rails\"\n pin 1 A power-out\n \
             pin 2 B power-out\n pin 3 N ground\n stimulus high 5V 0V..30V \"one\"\n stimulus low 3.3V 0V..30V \"other\"\n \
             model { supply a A N volts high ohms 0.05ohm; supply b B N volts low ohms 0.05ohm }\n}\n";
        let files = [("package.nhl".to_string(), twin.as_bytes().into())].into();
        p.registry.insert(nihilo_lang::Package { path: "lab/twin".into(), files });
        let device = "use lab/twin\ndevice X {\n net HIGH 5V\n net LOW 3.3V\n net GND ground\n \
             harness { t: Twin; t.A -- HIGH; t.B -- LOW; t.N -- GND }\n HIGH -- r: Res(10k) -- GND\n LOW -- s: Res(10k) -- GND\n}\n\
             scenario on for 1ms { expect volts LOW 3.2V..3.4V }\n";
        p.overlay.insert(p.manifest.device.hardware.clone(), device.into());
        let c = nihilo_lang::compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let (feeds, fixed) = feeds(&d);
        let seen: Vec<(&str, Option<&str>, f64)> = feeds.iter().map(|f| (f.name.as_str(), f.knob.as_deref(), f.volts)).collect();
        assert_eq!(seen, [("t.A", Some("high"), 5.0), ("t.B", Some("low"), 3.3)]);
        assert!(fixed.is_empty(), "{fixed:?}");
        // What it shows to a meter on the bench feeds nothing.
        let shown = device.replace("harness {", "harness { net SHOWN;").replace("t.B -- LOW", "t.B -- SHOWN");
        p.overlay.insert(p.manifest.device.hardware.clone(), shown);
        let c = nihilo_lang::compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        assert_eq!(super::feeds(&d).0.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["t.A"]);
    }

    /// A supply behind a contact and a coil of cable is turned round in front of them, so that the cable stays between it and the device. Behind
    /// a diode it is not: that would keep the turned voltage away.
    #[test]
    fn what_is_turned_round_with_its_cable() {
        let bare = |model: &str| {
            let mut p = nihilo_lang::Project::detached();
            let part = format!(
                "package \"1.0.0\"\nbrief \"Cable\"\npart Cable {{\n class harness\n brief \"Cable\"\n pin 1 P power-out\n pin 2 N ground\n \
                 stimulus volts 24V 0V..30V \"before the plug\"\n model {{ {model} }}\n}}\n"
            );
            p.registry.insert(nihilo_lang::Package {
                path: "lab/cable".into(),
                files: [("package.nhl".to_string(), part.into_bytes().into())].into(),
            });
            let device = "use lab/cable\ndevice X {\n net IN 24V\n net GND ground\n harness { c: Cable; c.P -- IN; c.N -- GND }\n \
                 IN -- r: Res(10k) -- GND\n}\nscenario on for 1ms { expect volts IN 23V..25V }\n";
            p.overlay.insert(p.manifest.device.hardware.clone(), device.into());
            let c = nihilo_lang::compile(&p);
            let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
            super::feeds(&d).0[0].bare
        };
        let source = "supply s inner N volts volts ohms 10mohm;";
        let spark = "diode a line m is 1e-12A bv 60V rbv 1ohm; diode b N m is 1e-12A bv 60V rbv 1ohm;";
        let wire = "inductor l line P henries 1uH dcr 42mohm";
        assert!(bare("supply s P N volts volts ohms 10mohm"));
        assert!(bare(&format!("{source} resistor r inner line ohms 1mohm; {spark} {wire}")));
        assert!(!bare(&format!("{source} diode d inner line is 1e-12A; {wire}")));
        assert!(!bare(&format!("{source} resistor r inner line ohms 1mohm; diode a N line is 1e-12A; {wire}")));
    }

    /// A device for 0 to 40 C is not taken out into the frost, unless a scenario of its own does it. An instrument that stands
    /// for a sensor of its own keeps the range of its package.
    #[test]
    fn the_air_around_the_harness() {
        let mut p = nihilo_lang::Project::detached();
        let oven = "package \"1.0.0\"\nbrief \"Oven\"\npart Oven {\n class harness\n brief \"Oven\"\n pin 1 A power-out\n pin 2 N ground\n \
             stimulus temperature 25C -40C..125C \"air\"\n model { supply a A N volts 5V ohms 1ohm }\n}\n";
        let files = [("package.nhl".to_string(), oven.as_bytes().into())].into();
        p.registry.insert(nihilo_lang::Package { path: "lab/oven".into(), files });
        let mut air = |step: &str| {
            let device = format!(
                "use lab/oven\ndevice X {{\n net HIGH 5V\n net GND ground\n harness {{ o: Oven; o.A -- HIGH; o.N -- GND }}\n \
                 HIGH -- r: Res(10k) -- GND\n limits {{ ambient 0C..40C }}\n}}\n\
                 scenario on for 1ms {{ {step} expect volts HIGH 4.9V..5.1V }}\n"
            );
            p.overlay.insert(p.manifest.device.hardware.clone(), device);
            let c = nihilo_lang::compile(&p);
            let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
            knobs(&d).0.into_iter().find(|k| k.name == "o.temperature").unwrap().range
        };
        assert_eq!(air(""), Range::new(0.0, 40.0));
        assert_eq!(air("set o.temperature 90C;"), Range::new(-40.0, 125.0));
    }

    /// A regulator says between which voltages its output lies. A switch says what it may carry,
    /// and no piece of it makes 0 V of 5 V.
    #[test]
    fn a_switch_is_no_regulator() {
        let mut p = nihilo_lang::Project::detached();
        let device = "use power/tps2553\nuse power/ap2112k\nuse world/bench-supply\ndevice X {\n net VIN 5V\n net VOUT\n net V3V3 3.3V\n \
             net GND ground\n sw: Tps2553dbvr\n sw.IN -- VIN\n sw.GND -- GND\n sw.EN -- VIN\n sw.ILIM -- set: Res(27k) -- GND\n \
             sw.OUT -- VOUT\n VOUT -- load: Res(1k) -- GND\n ldo: Ap2112k33\n ldo.VIN -- VIN\n ldo.EN -- VIN\n ldo.GND -- GND\n \
             ldo.VOUT -- V3V3\n harness { b: BenchSupply; b.P -- VIN; b.N -- GND }\n}\n\
             scenario on for 1ms { expect volts V3V3 0V..3.4V }\n";
        p.overlay.insert(p.manifest.device.hardware.clone(), device.into());
        let c = nihilo_lang::compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let volts: Vec<(String, Range)> =
            spreads(&d).into_iter().filter(|s| s.param == "volts").map(|s| (d.parts[s.part].path.clone(), s.value)).collect();
        // 3.25 V to 3.35 V in its datasheet, for every input and load.
        assert!(
            matches!(&volts[..], [(ldo, r)] if ldo == "ldo" && (3.25..3.26).contains(&r.min) && (3.345..3.35).contains(&r.max)),
            "{volts:?}"
        );
    }

    /// The minus of a cell that lies behind its protection, and a charger, whose output may be as low as
    /// the cell is.
    #[test]
    fn a_cell_with_its_charger() {
        let mut p = nihilo_lang::Project::detached();
        let parts = "package \"1.0.0\"\nbrief \"Of a cell\"\npart Cell {\n class harness\n brief \"Cell\"\n pin 1 P passive\n pin 2 N passive\n \
             model { supply s P N volts 3.7V ohms 0.1ohm }\n}\npart Charger {\n class other\n brief \"Charger\"\n pin 1 VCC power-in operating 4V..8V\n \
             pin 2 BAT power-out operating 0V..4.242V\n pin 3 GND ground\n model { ldo pass VCC BAT GND VCC volts 4.2V dropout_ohms 0.6ohm limit 0.5A }\n \
             footprint \"X\" { pad 1 rect 1mm x 1mm at 0mm 0mm; pad 2 rect 1mm x 1mm at 2mm 0mm; pad 3 rect 1mm x 1mm at 4mm 0mm }\n \
             body 1mm x 1mm x 1mm\n}\n";
        let files = [("package.nhl".to_string(), parts.as_bytes().into())].into();
        p.registry.insert(nihilo_lang::Package { path: "lab/cell".into(), files });
        let device = "use lab/cell\nuse world/bench-supply\nuse connector/header\ndevice X {\n net VIN 5V\n net VBAT 4.2V\n net MINUS\n \
             net GND ground\n u: Charger\n u.VCC -- VIN\n u.BAT -- VBAT\n u.GND -- GND\n j: Header4\n j.P1 -- VBAT\n j.P2 -- MINUS\n \
             j.P3 -- GND\n j.P4 -- VIN\n MINUS -- r: Res(100) -- GND\n harness { b: BenchSupply; b.P -- VIN; b.N -- GND\n \
             c: Cell; c.P -- j.P1; c.N -- j.P2 }\n}\nscenario on for 1ms { expect volts VBAT 0V..5V }\n";
        p.overlay.insert(p.manifest.device.hardware.clone(), device.into());
        let c = nihilo_lang::compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        assert!(spreads(&d).iter().all(|s| s.param != "volts"), "{:?}", spreads(&d));
        let feet: Vec<&str> = feet(&d).into_iter().map(|net| d.nets[net].name.as_str()).collect();
        assert_eq!(feet, ["MINUS"]);
    }

    /// The output of a regulator differs from piece to piece. An electronic fuse has none of its own.
    #[test]
    fn only_a_regulator_has_a_spread() {
        let mut p = nihilo_lang::Project::detached();
        let part = |name: &str, volts: &str, made: &str| {
            format!(
                "part {name} {{\n class other\n brief \"x\"\n pin 1 IN power-in operating 2V..6V\n pin 2 GND ground\n \
                 pin 3 OUT power-out operating {made}\n model {{ ldo pass IN OUT GND IN volts {volts} dropout_ohms 0.1ohm limit 1A iq 1uA }}\n \
                 footprint \"x\" {{ pad 1 rect 1mm x 1mm at 0mm 0mm; pad 2 rect 1mm x 1mm at 2mm 0mm; pad 3 rect 1mm x 1mm at 4mm 0mm }}\n}}\n"
            )
        };
        let two = format!("package \"1.0.0\"\nbrief \"x\"\n{}{}", part("Made", "3.3V", "3.2V..3.4V"), part("Passed", "9V", "0V..6V"));
        let files = [("package.nhl".to_string(), two.into_bytes().into())].into();
        p.registry.insert(nihilo_lang::Package { path: "lab/two".into(), files });
        let device = "use lab/two\ndevice X {\n net VIN 5V\n net V3 3.3V\n net SAFE 5V\n net GND ground\n \
             made: Made\n made.IN -- VIN\n made.OUT -- V3\n made.GND -- GND\n \
             passed: Passed\n passed.IN -- VIN\n passed.OUT -- SAFE\n passed.GND -- GND\n}\n";
        p.overlay.insert(p.manifest.device.hardware.clone(), device.into());
        let c = nihilo_lang::compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let seen: Vec<(String, Range)> =
            spreads(&d).into_iter().filter(|s| s.param == "volts").map(|s| (d.parts[s.part].path.clone(), s.value)).collect();
        // As far as input and load do not make up for a part of it.
        assert!(
            matches!(&seen[..], [(made, r)] if made == "made" && (3.2..3.25).contains(&r.min) && (3.35..=3.4).contains(&r.max)),
            "{seen:?}"
        );
    }

    /// Whichever way round the port of a terminal is, it speaks where its output is, never against that of the device.
    #[test]
    fn a_terminal_speaks_at_its_output() {
        for (role, package) in [("tx", "world/serial-node"), ("rx", "world/terminal")] {
            let mut p = nihilo_lang::Project::detached();
            let part = if role == "tx" { "SerialNode" } else { "Terminal" };
            let device = format!(
                "use {package}\nuse logic/level-shift\ndevice X {{\n net V3 3.3V\n net GND ground\n net SAID\n net HEARD\n \
                 u: LevelShift\n u.VCC -- V3\n u.GND -- GND\n u.A -- SAID\n u.Y -- HEARD\n \
                 harness {{ t: {part}; t.TX -- SAID; t.RX -- HEARD; t.GND -- GND }}\n}}\n"
            );
            p.overlay.insert(p.manifest.device.hardware.clone(), device);
            let c = nihilo_lang::compile(&p);
            let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
            let nets: Vec<&str> = serials(&d).iter().map(|s| d.nets[s.net].name.as_str()).collect();
            assert_eq!(nets, ["SAID"], "{package}");
        }
    }

    /// What ends in the housing of a socket is neither struck nor mixed up with its neighbour.
    #[test]
    fn a_pin_behind_a_transformer() {
        let mut p = nihilo_lang::Project::detached();
        let jack = |inside: &str| {
            format!(
                "package \"1.0.0\"\nbrief \"Jack\"\npart Jack {{\n class connector\n brief \"Jack\"\n pin 1 T passive {inside}\n \
                 pin 2 R passive {inside}\n pin 3 G passive {inside}\n pin 4 SHELL passive\n footprint \"HDR-TH_4P-P2.54-V-M\" {{ pad 1 tht circle 1.7mm x 1.7mm at 0mm 0mm drill 1mm; pad 2 tht circle 1.7mm x 1.7mm at 3mm 0mm drill 1mm; pad 3 tht circle 1.7mm x 1.7mm at 6mm 0mm drill 1mm; pad 4 tht circle 1.7mm x 1.7mm at 9mm 0mm drill 1mm }}\n body 12mm x 3mm x 5mm leads 3mm\n}}\n"
            )
        };
        let device = "use lab/jack\nuse world/bench-supply\ndevice X {\n net A 5V\n net B\n net GND ground\n j: Jack\n j.T -- A\n j.R -- B\n \
             j.G -- GND\n j.SHELL -- s: Res(1k) -- GND\n A -- r: Res(10k) -- B -- q: Res(10k) -- GND\n \
             harness { psu: BenchSupply; psu.P -- A; psu.N -- GND }\n}\nscenario on for 1ms { expect volts A 4V..6V }\n";
        p.overlay.insert(p.manifest.device.hardware.clone(), device.into());
        let mut seen = |inside: &str| {
            let files = [("package.nhl".to_string(), jack(inside).into_bytes().into())].into();
            p.registry.insert(nihilo_lang::Package { path: "lab/jack".into(), files });
            let c = nihilo_lang::compile(&p);
            let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
            let (struck, spared) = contacts(&d);
            (struck.into_iter().map(|c| c.name).collect::<Vec<_>>(), spared, cable::pairs(&d).len())
        };
        let grounded = vec!["j.G".to_string()];
        assert_eq!(
            seen(""),
            (["j.T", "j.R", "j.SHELL"].map(String::from).into(), Spared { grounded: grounded.clone(), ..Spared::default() }, 1)
        );
        let inside = ["j.T", "j.R"].map(String::from).into();
        assert_eq!(seen("inside"), (vec!["j.SHELL".into()], Spared { grounded, inside, ..Spared::default() }, 0));
    }
}
