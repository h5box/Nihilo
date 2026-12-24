//! Tables that tell the runtime which parts a design has; see `rt/board.h`.

use crate::cc::hash;
use crate::names::model_header;
use crate::number::Numbers;
use nihilo_ir::{Behavior, BehaviorKind, Design, Diag, Interface, Part, PartId, PinKind, PinRef, StimulusDef};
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
    all.push(format!("{} {}", d.nets.len(), d.ground).into_bytes());
    hash(all.iter().map(Vec::as_slice))[..32].to_string()
}

/// Part with the microcontroller, if there is one.
pub fn mcu(d: &Design) -> Result<Option<PartId>, Diag> {
    let is_mcu = |p: &PartId| d.def(*p).behavior.as_ref().is_some_and(|b| matches!(b.kind, BehaviorKind::Mcu(_)));
    let mut all = (0..d.parts.len()).filter(is_mcu);
    let first = all.next();
    match all.next() {
        Some(second) => Err(Diag::error("C050", "the simulator runs one microcontroller per device")
            .about(&d.parts[second].path)
            .help("`nihilo check` takes all of them; to simulate, make each half a device of its own")),
        None => Ok(first),
    }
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
    let mcu = mcu(d)?;
    for (id, part) in d.parts.iter().enumerate() {
        t.part(id, part);
    }
    let n = &t.numbers;
    let counts = [d.parts.len(), n.pin_count(), n.param_count(), t.knobs.len(), t.value_count, t.ports.len(), n.net_count()];
    let counts = counts.map(|c| c.to_string()).join(", ");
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
    table("int nh_binds[]", &t.binds, "0");
    let mcu = mcu.map_or("-1".to_string(), |p| p.to_string());
    let _ = writeln!(out, "\nconst nh_board_info nh_board = {{\"{}\", {counts}, {mcu}}};", identity(d));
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
    value_count: usize,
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
            value_count: 0,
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
        let first_port = self.ports.len();
        self.value_count += part.params.len();
        self.add_pins(id, part);
        self.add_knobs(id, part);
        self.add_ports(id);
        let columns = columns.iter().flatten().map(|c| c.to_string()).collect::<Vec<_>>().join(", ");
        let address = model.as_ref().map_or("NULL".to_string(), |m| format!("&{m}"));
        let ports = self.ports.len() - first_port;
        self.parts.push(format!("{{{}, {address}, {supplied}, {columns}, {first_port}, {ports}}}", quoted(&part.path)));
        if let Some(m) = model.filter(|m| !self.models.contains(m)) {
            self.models.push(m);
        }
    }

    fn add_pins(&mut self, id: PartId, part: &Part) {
        for (pin, def) in self.d.def(id).pins.iter().enumerate().take(part.pins.len()) {
            let net = self.numbers.net(PinRef { part: id, pin });
            let open_drain = def.kind == PinKind::OpenDrain;
            self.pins.push(format!("{{{id}, {net}, {}, {open_drain}}}", def.kind.has_input()));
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
