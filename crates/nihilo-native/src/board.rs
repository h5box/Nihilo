//! Tables that tell the runtime which parts a design has; see `rt/board.h`.

use crate::cc::hash;
use crate::circuit::{DRIVE_OHMS, PULL_OHMS};
use crate::names::model_header;
use crate::number::Numbers;
use nihilo_ir::bus::{PIN_FARADS, TRACE_FARADS_PER_PIN};
use nihilo_ir::{
    Behavior, BehaviorKind, Design, Diag, ElementKind, Interface, NetId, NetKind, Node, Part, PartClass, PartId, PinKind, PinRef,
    StimulusDef, Threshold,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// The behaviour of a part type: a C file, compiled with the names of that type.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Model {
    pub package: String,
    pub file: String,
    /// What the file calls its `nh_model`.
    pub symbol: String,
    /// Header in front of the file. It also gives the model a name of its own, so
    /// that two types can share a file.
    pub names: String,
    pub own_symbol: String,
}

impl Model {
    pub fn of(d: &Design, part: PartId) -> Option<Model> {
        let def = d.def(part);
        let Behavior { file, symbol, .. } = def.behavior.as_ref()?;
        let names = model_header(d, part);
        let key = hash([def.package.as_bytes(), file.as_bytes(), names.as_bytes()]);
        let own_symbol = format!("{symbol}_{}", &key[..12]);
        let names = format!("{names}#define {symbol} {own_symbol}\n");
        Some(Model { package: def.package.clone(), file: file.clone(), symbol: symbol.clone(), names, own_symbol })
    }
}

/// Names the design apart from its values. A session refuses a design for which
/// the image was not made.
pub fn identity(d: &Design) -> String {
    let part = |id: PartId, p: &Part| {
        let def = d.def(id);
        let elements: Vec<_> = p.elements.iter().map(|e| (&e.name, e.kind, &e.nodes, &e.bind)).collect();
        let stimuli: Vec<_> = def.stimuli.iter().map(|s| &s.name).collect();
        let params: Vec<_> = p.params.keys().collect();
        serde_json::to_vec(&(&p.path, &p.pins, elements, stimuli, params, &def.pins, &def.ports, &def.behavior)).expect("names and numbers")
    };
    let mut all: Vec<Vec<u8>> = d.parts.iter().enumerate().map(|(id, p)| part(id, p)).collect();
    let further = (0..d.nets.len()).filter(|n| *n != d.ground && d.is_zero(*n)).map(|n| format!(" {n}"));
    all.push(format!("{} {}{}", d.nets.len(), d.ground, further.collect::<String>()).into_bytes());
    hash(all.iter().map(Vec::as_slice))[..32].to_string()
}

/// What the functions that translated code calls of a controller's model begin with.
pub fn soc(d: &Design, chip: PartId) -> Option<String> {
    let m = Model::of(d, chip)?;
    let twin = d.mcus().filter_map(|other| Model::of(d, other)).any(|other| other.symbol == m.symbol && other != m);
    Some(if twin { m.own_symbol } else { m.symbol })
}

/// Header in front of the model of a controller, if another type with functions of the same names
/// is on the board. `arm` is what the model of an Arm chip says of its core.
pub fn soc_names(d: &Design, m: &Model) -> String {
    let twin =
        d.mcus().filter(|chip| Model::of(d, *chip).as_ref() == Some(m)).find_map(|chip| soc(d, chip)).filter(|name| *name != m.symbol);
    let define = |f| twin.iter().map(move |name| format!("#define {}_{f} {name}_{f}\n", m.symbol));
    ["read", "write", "csr", "event", "ram", "arm"].into_iter().flat_map(define).collect()
}

/// Number and definition of a stimulus. They are counted through all parts.
pub fn knob<'d>(d: &'d Design, part: PartId, name: &str) -> Option<(usize, &'d StimulusDef)> {
    let before: usize = (0..part).map(|p| d.def(p).stimuli.len()).sum();
    let stimuli = &d.def(part).stimuli;
    let found = stimuli.iter().position(|s| s.name == name)?;
    Some((before + found, &stimuli[found]))
}

/// One C file. The same text for designs that differ in values only.
pub fn source(d: &Design) -> Result<String, Diag> {
    let mut t = Tables::new(d);
    for (id, part) in d.parts.iter().enumerate() {
        t.part(id, part);
    }
    let n = &t.numbers;
    let (nets, nodes) = (n.net_count(), n.net_count() + t.inside.len());
    let counts = [
        d.parts.len(),
        n.pin_count(),
        n.param_count(),
        t.knobs.len(),
        t.value_count,
        t.ports.len(),
        nets,
        t.talkers.len(),
        t.joints.len(),
        nodes,
    ];
    let counts = counts.map(|c| c.to_string()).join(", ");
    if let Some(d) = t.wrong.first() {
        return Err(d.clone());
    }
    let mut out = String::from("#include \"board.h\"\n\n");
    for symbol in &t.models {
        let _ = writeln!(out, "extern const nh_model {symbol};");
    }
    let mut table = |head: &str, rows: &[String], last: &str| {
        let _ = writeln!(out, "\nconst {head} = {{\n{}    {last},\n}};", rows.iter().map(|r| format!("    {r},\n")).collect::<String>());
    };
    table("nh_part_info nh_parts[]", &t.parts, "{0}");
    table("nh_pin_info nh_pins[]", &t.pins, "{0}");
    table("nh_knob_info nh_knobs[]", &t.knobs, "{0}");
    table("nh_port_info nh_ports[]", &t.ports, "{0}");
    table("nh_talker_info nh_talkers[]", &t.talkers, "{0}");
    table("nh_joint_info nh_joints[]", &t.joints, "{0}");
    table("nh_motor_info nh_motors[]", &t.motors, "{0}");
    let fixed = |net: usize| d.nets.get(net).is_some_and(|n| n.kind != NetKind::Signal);
    table("bool nh_fixed[]", &(0..nets).map(|n| fixed(n).to_string()).collect::<Vec<_>>(), "0");
    table("bool nh_loaded[]", &(0..nodes).map(|n| t.loaded.contains(&n).to_string()).collect::<Vec<_>>(), "0");
    let unsure = t.unsure();
    table("bool nh_unsure[]", &(0..nodes).map(|n| unsure.contains(&n).to_string()).collect::<Vec<_>>(), "0");
    table("int nh_binds[]", &t.binds, "0");
    table("int nh_chips[]", &d.mcus().map(|p| p.to_string()).collect::<Vec<_>>(), "-1");
    let _ = writeln!(out, "\nconst nh_board_info nh_board = {{\"{}\", {counts}, {}, {}}};", identity(d), d.mcus().count(), t.motors.len());
    Ok(out)
}

/// Rows of the tables, as far as they are written.
struct Tables<'a> {
    d: &'a Design,
    numbers: Numbers,
    models: Vec<String>,
    parts: Vec<String>,
    pins: Vec<String>,
    knobs: Vec<String>,
    ports: Vec<String>,
    binds: Vec<String>,
    talkers: Vec<String>,
    joints: Vec<String>,
    motors: Vec<String>,
    wrong: Vec<Diag>,
    /// Nodes inside of parts.
    inside: BTreeMap<(PartId, String), usize>,
    /// Nodes on which something hangs that is no joint.
    loaded: Vec<usize>,
    /// Those of them that may hold a level: a capacitor holds none for long.
    holding: BTreeSet<usize>,
    value_count: usize,
    /// Outputs of controllers that lead to the gates of a bridge, straight or through a resistor.
    gates: Vec<PinRef>,
}

/// Those outputs, the first 64: so many bits has `nh_gates` in `rt/core.h`, and that is ten bridges of three phases.
pub(crate) fn gates(d: &Design) -> Vec<PinRef> {
    let mut nets: BTreeSet<NetId> = BTreeSet::new();
    for (id, part) in d.parts.iter().enumerate() {
        let bridges = d.def(id).ports.iter().filter(|p| p.interface == Interface::Bridge);
        nets.extend(
            bridges
                .flat_map(|p| &p.roles)
                .filter(|(_, pin)| d.def(id).pins[*pin].kind == PinKind::Input)
                .filter_map(|(_, pin)| part.pins[*pin]),
        );
    }
    let beyond = |part: &Part| match part.pins[..] {
        [Some(a), Some(b)] if part.elements.iter().any(|e| e.kind == ElementKind::Resistor) => [(a, b), (b, a)]
            .into_iter()
            .find(|(a, b)| nets.contains(a) && !nets.contains(b) && d.nets[*b].kind == NetKind::Signal)
            .map(|(_, b)| b),
        _ => None,
    };
    let more: Vec<NetId> = d.parts.iter().filter_map(beyond).collect();
    nets.extend(more);
    let pins = d.mcus().flat_map(|part| (0..d.parts[part].pins.len()).map(move |pin| PinRef { part, pin }));
    let drives = |p: &PinRef| d.def(p.part).pins[p.pin].kind.is_digital() && d.def(p.part).pins[p.pin].kind != PinKind::Input;
    pins.filter(|p| drives(p) && d.parts[p.part].pins[p.pin].is_some_and(|net| nets.contains(&net))).take(64).collect()
}

/// `NH_CHIP_PORT` and `NH_CHIP_PORTS` of `rt/nh_model.h`.
const CHIP_PORT: usize = 64;
const CHIP_PORTS: usize = 32;

/// How `rt/nh_model.h` calls an interface that carries messages, and its roles in order.
fn wire(i: Interface) -> Option<(&'static str, &'static [&'static str])> {
    Some(match i.name() {
        "uart" => ("NH_UART", &["tx", "rx"]),
        "half" => ("NH_HALF", &["data"]),
        "rs485" => ("NH_RS485", &["a", "b"]),
        "can" => ("NH_CAN", &["tx", "rx"]),
        "canbus" => ("NH_CANBUS", &["h", "l"]),
        "usbfs" => ("NH_USBFS", &["dp", "dm"]),
        "spi" => ("NH_SPI", &["sck", "mosi", "miso", "cs"]),
        "i2s" => ("NH_I2S", &["bck", "play", "record", "ws"]),
        _ => return None,
    })
}

/// What `rt/talk.c` calls an element that lets a direct current through.
fn joint(kind: ElementKind) -> Option<&'static str> {
    Some(match kind {
        ElementKind::Resistor => "NH_J_RESISTOR",
        ElementKind::Inductor => "NH_J_COIL",
        ElementKind::Switch => "NH_J_SWITCH",
        ElementKind::Supply => "NH_J_SUPPLY",
        ElementKind::Diode => "NH_J_DIODE",
        ElementKind::Nmos => "NH_J_NMOS",
        ElementKind::Pmos => "NH_J_PMOS",
        _ => return None,
    })
}

impl<'a> Tables<'a> {
    fn new(d: &'a Design) -> Self {
        Tables {
            d,
            numbers: Numbers::of(d),
            models: Vec::new(),
            parts: Vec::new(),
            pins: Vec::new(),
            knobs: Vec::new(),
            ports: Vec::new(),
            binds: Vec::new(),
            talkers: Vec::new(),
            joints: Vec::new(),
            motors: Vec::new(),
            wrong: Vec::new(),
            inside: BTreeMap::new(),
            loaded: Vec::new(),
            holding: BTreeSet::new(),
            value_count: 0,
            gates: gates(d),
        }
    }

    fn part(&mut self, id: PartId, part: &Part) {
        let def = self.d.def(id);
        let model = Model::of(self.d, id).map(|m| m.own_symbol);
        let supplied = def.behavior.as_ref().is_some_and(|b| b.supply.is_some());
        let n = &self.numbers;
        let params: usize = part.elements.iter().map(|e| e.kind.params().len()).sum();
        let columns = [
            [n.first_pin(id), part.pins.len()],
            [n.first_param(id), params],
            [self.knobs.len(), def.stimuli.len()],
            [self.value_count, part.params.len()],
        ];
        let (first_port, first_talker) = (self.ports.len(), self.talkers.len());
        self.value_count += part.params.len();
        self.add_pins(id, part);
        self.add_knobs(id, part);
        self.add_ports(id);
        self.add_talkers(id);
        self.add_joints(id, part);
        let columns = columns.iter().flatten().map(|c| c.to_string()).collect::<Vec<_>>().join(", ");
        let address = model.as_ref().map_or("NULL".to_string(), |m| format!("&{m}"));
        let ports = self.ports.len() - first_port;
        let talkers = self.talkers.len() - first_talker;
        let core = self.d.mcus().position(|chip| chip == id).map_or("-1".to_string(), |core| core.to_string());
        let harness = def.class == PartClass::Harness;
        self.parts.push(format!(
            "{{{}, {address}, {supplied}, {columns}, {first_port}, {ports}, {first_talker}, {talkers}, {core}, {harness}}}",
            quoted(&part.path)
        ));
        if let Some(m) = model.filter(|m| !self.models.contains(m)) {
            self.models.push(m);
        }
    }

    fn add_pins(&mut self, id: PartId, part: &Part) {
        let whole = self.d.def(id);
        for (pin, def) in whole.pins.iter().enumerate().take(part.pins.len()) {
            let net = self.numbers.net(PinRef { part: id, pin });
            let open_drain = def.kind == PinKind::OpenDrain;
            let sends = def.kind.is_digital() && def.kind != PinKind::Input;
            let supply = def.supply.as_deref().and_then(|s| whole.pin(s)).map(|pin| self.numbers.net(PinRef { part: id, pin }));
            let ideal = part.params.get("volts").map_or(3.3, |v| v.value);
            let siemens = |has: bool, ohms: Option<f64>, usual: f64| if has { 1.0 / ohms.unwrap_or(usual).max(1e-3) } else { 0.0 };
            let own = if def.kind.is_digital() || def.kind == PinKind::Analog { PIN_FARADS } else { 0.0 };
            let trace = if part.pins[pin].is_some() { TRACE_FARADS_PER_PIN } else { 0.0 };
            let level = |t: Option<Threshold>, ratio| t.unwrap_or(Threshold { ratio, offset: 0.0 });
            let (up, down) = (level(def.vih, 0.7), level(def.vil, 0.3));
            let gate = self.gates.iter().position(|p| *p == PinRef { part: id, pin }).map_or(0, |i| i + 1);
            self.pins.push(format!(
                "{{{id}, {net}, {}, {open_drain}, {sends}, {}, {ideal:?}, {:?}, {:?}, {:?}, {:?}, {:?}, {:?}, {:?}, {gate}, {}}}",
                def.kind.has_input(),
                supply.map_or("-1".into(), |n| n.to_string()),
                siemens(sends, def.drive_ohms, DRIVE_OHMS),
                siemens(def.kind.is_digital(), def.pull_ohms, PULL_OHMS),
                def.farads.unwrap_or(own) + trace,
                up.ratio,
                up.offset,
                down.ratio,
                down.offset,
                quoted(&def.name)
            ));
        }
    }

    /// Ports of a part with a model, and those a chip gives its pins to.
    fn add_talkers(&mut self, id: PartId) {
        let def = self.d.def(id);
        let Some(behavior) = &def.behavior else { return };
        for (i, p) in def.ports.iter().enumerate() {
            let Some((kind, roles)) = wire(p.interface) else { continue };
            let pin = |role: &&str| p.roles.iter().find(|(r, _)| r == role).map(|(_, pin)| self.numbers.first_pin(id) + pin);
            let pins: Vec<String> = (0..4).map(|k| roles.get(k).and_then(pin).map_or("-1".into(), |n| n.to_string())).collect();
            self.talkers.push(format!("{{{id}, {i}, {kind}, {{{}}}, {:?}}}", pins.join(", "), p.max_hertz.unwrap_or(0.0)));
        }
        if matches!(behavior.kind, BehaviorKind::Mcu(_)) {
            let port = |k| format!("{{{id}, {k}, NH_NO_PORT, {{-1, -1, -1, -1}}, 0.0}}");
            self.talkers.extend((CHIP_PORT..CHIP_PORT + CHIP_PORTS).map(port));
        }
    }

    fn add_joints(&mut self, id: PartId, part: &Part) {
        let is_motor = |e: &nihilo_ir::Element| matches!(e.kind, ElementKind::Pmsm | ElementKind::Dcmotor);
        let motors = part.elements.iter().filter(|e| is_motor(e)).count();
        let shafts = self.d.def(id).ports.iter().filter(|p| p.interface == Interface::Shaft);
        let turns: Vec<usize> = shafts.flat_map(|p| p.roles.iter().map(|r| r.1)).collect();
        let mut param = self.numbers.first_param(id);
        for e in &part.elements {
            if e.is_left_out() {
                param += e.kind.params().len();
                continue;
            }
            let nodes: Vec<usize> = e.nodes.iter().map(|n| self.node(id, n)).collect();
            let params = e.kind.params().len();
            match joint(e.kind) {
                Some(kind) => {
                    let at: Vec<String> = (0..3).map(|i| nodes.get(i).map_or("-1".into(), |n| n.to_string())).collect();
                    self.joints.push(format!("{{{kind}, {id}, {{{}}}, {param}, {params}}}", at.join(", ")));
                }
                None => {
                    if e.kind != ElementKind::Capacitor {
                        self.holding.extend(&nodes);
                    }
                    self.loaded.extend(nodes);
                }
            }
            if is_motor(e) {
                match &turns[..] {
                    [pin] if motors == 1 => self.motors.push(format!("{{{}, {param}}}", self.numbers.first_pin(id) + pin)),
                    _ => self.wrong.push(
                        Diag::error(
                            "S015",
                            format!("motor `{}` of `{}` is not the one motor with the one shaft of its part", e.name, part.path),
                        )
                        .about(&part.path)
                        .help("the part of a motor has one pin that turns, `port out shaft { shaft PIN }`, and no second motor"),
                    ),
                }
            }
            param += params;
        }
    }

    /// Nodes on which something hangs whose effect on a level `rt/talk.c` cannot work out: `holding`, and pins of
    /// which neither a model nor an element of the circuit says what they do. Contacts that lead out of the device
    /// do nothing by themselves.
    fn unsure(&self) -> BTreeSet<usize> {
        let mut out = self.holding.clone();
        for (id, part) in self.d.parts.iter().enumerate() {
            let def = self.d.def(id);
            if matches!(def.class, PartClass::Connector | PartClass::TestPoint) {
                continue;
            }
            for (pin, p) in def.pins.iter().enumerate().take(part.pins.len()) {
                let in_circuit = || part.elements.iter().any(|e| e.nodes.contains(&Node::Pin(pin)));
                let known = match p.kind {
                    PinKind::Input | PinKind::NoConnect => true,
                    PinKind::Output | PinKind::Bidir | PinKind::OpenDrain => def.behavior.is_some() || in_circuit(),
                    _ => in_circuit(),
                };
                if !known {
                    out.insert(self.numbers.net(PinRef { part: id, pin }));
                }
            }
        }
        out
    }

    fn node(&mut self, part: PartId, node: &Node) -> usize {
        match node {
            Node::Pin(pin) => self.numbers.net(PinRef { part, pin: *pin }),
            Node::Internal(name) => {
                let next = self.numbers.net_count() + self.inside.len();
                *self.inside.entry((part, name.clone())).or_insert(next)
            }
        }
    }

    fn add_knobs(&mut self, id: PartId, part: &Part) {
        for s in &self.d.def(id).stimuli {
            let first = self.binds.len();
            for e in &part.elements {
                let bound = e.kind.params().iter().filter(|(p, _)| e.bind.get(*p) == Some(&s.name));
                self.binds.extend(bound.filter_map(|(p, _)| self.numbers.param(self.d, id, &e.name, p)).map(|n| n.to_string()));
            }
            self.knobs.push(format!("{{{id}, {}, {first}, {}}}", s.name == "temperature", self.binds.len() - first));
        }
    }

    /// I2C targets: ports of this interface that have an address.
    fn add_ports(&mut self, id: PartId) {
        let def = self.d.def(id);
        for (i, p) in def.ports.iter().enumerate().filter(|(_, p)| p.interface == Interface::I2c) {
            let pin = |role: &str| p.roles.iter().find(|(r, _)| r == role).map(|(_, pin)| self.numbers.first_pin(id) + pin);
            if let (Some(address), Some(sda), Some(scl), true) = (p.address, pin("sda"), pin("scl"), def.behavior.is_some()) {
                self.ports.push(format!("{{{id}, {i}, {sda}, {scl}, {address}, {:?}}}", p.max_hertz.unwrap_or(0.0)));
            }
        }
    }
}

/// As a C string.
pub fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for b in text.bytes() {
        match b {
            b'"' | b'\\' => out.extend(['\\', b as char]),
            b' '..=b'~' => out.push(b as char),
            _ => {
                let _ = write!(out, "\\{b:03o}");
            }
        }
    }
    out + "\""
}
