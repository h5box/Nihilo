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

/// Contacts that no spark is sent into, by the reason.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spared {
    pub grounded: Vec<String>,
    pub loose: Vec<String>,
    /// In the housing, says the package.
    pub inside: Vec<String>,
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
    pub spreads: Vec<Spread>,
}

impl Surface {
    pub fn of(d: &Design) -> Surface {
        let (contacts, spared) = contacts(d);
        let (feeds, fixed_feeds) = feeds(d);
        Surface {
            contacts,
            spared,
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

fn feeds(d: &Design) -> (Vec<Feed>, Vec<String>) {
    let (mut out, mut fixed) = (Vec::new(), Vec::new());
    for (part, p) in harness(d) {
        let def = d.def(part);
        let outputs: Vec<usize> = (0..def.pins.len()).filter(|i| def.pins[*i].kind == PinKind::PowerOut).collect();
        for &pin in &outputs {
            let Some(net) = p.pins[pin].filter(|net| *net != d.ground) else { continue };
            let name = if outputs.len() == 1 { p.path.clone() } else { format!("{}.{}", p.path, def.pins[pin].name) };
            let sources = || p.elements.iter().filter(|e| e.kind == ElementKind::Supply);
            let direct = |e: &&Element| e.nodes.first() == Some(&Node::Pin(pin));
            // Something may lie between a source and the only pin that it can feed.
            let only = || sources().find(|e| outputs.len() == 1 && e.bind.contains_key("volts"));
            let Some(e) = only().or_else(|| sources().find(direct)) else {
                fixed.push(name);
                continue;
            };
            let knob = e.bind.get("volts").cloned();
            let pin = PinRef { part, pin };
            let is_contact = |r: &PinRef| d.def(r.part).class == PartClass::Connector;
            let said = d.plugged(pin).find(is_contact);
            let contact = said.or_else(|| d.pins_on(net).map(|(r, _)| r).find(is_contact)).map(|r| d.pin_path(r));
            out.push(Feed {
                name,
                part,
                pin,
                net,
                element: e.name.clone(),
                volts: knob.as_ref().map_or(e.params["volts"], |k| untouched(d, part, k)),
                knob,
                ohms: e.params["ohms"],
                plug: cable::plug(d, pin),
                usb: is_usb(d, part),
                contact,
            });
        }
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

/// Terminals that can say something to the device.
pub fn serials(d: &Design) -> Vec<Serial> {
    // A plug and a test point hear nothing.
    let hears = |net: NetId| {
        d.pins_on(net).any(|(r, _)| !matches!(d.def(r.part).class, PartClass::Harness | PartClass::Connector | PartClass::TestPoint))
    };
    let one = |(part, p): (PartId, &Part)| {
        let port = d.def(part).ports.iter().find(|x| x.interface == Interface::Uart)?;
        let (_, pin) = port.roles.iter().find(|(role, _)| role == "rx")?;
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
