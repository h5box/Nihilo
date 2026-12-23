//! `part` blocks: from syntax to [`PartDef`] plus the templates that turn
//! instance arguments into a concrete orderable component.

use crate::parser::{Arg, Node as Syntax, Stmt, StmtKind, Value, Word};
use crate::read::{Args, closest, each_node, mm, quantity, unit_ok, unknown, wrong};
use crate::registry::Package;
use nihilo_ir::*;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct PartTemplate {
    pub def: PartDef,
    pub params: Vec<Param>,
    pub catalog: Vec<Row>,
    pub elements: Vec<ElementTemplate>,
    pub source: Sourcing,
}

pub type Row = BTreeMap<String, ParamValue>;

#[derive(Clone, Debug, PartialEq)]
pub enum ParamValue {
    Num(Quantity),
    Text(String),
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    /// `None` for a text parameter.
    pub unit: Option<Unit>,
    /// A catalog row satisfies this parameter by being at least as large.
    pub at_least: bool,
    pub default: Option<ParamValue>,
}

#[derive(Clone, Debug)]
pub struct ElementTemplate {
    pub name: String,
    pub kind: ElementKind,
    pub nodes: Vec<Node>,
    pub params: Vec<(String, Expr, Span)>,
}

#[derive(Clone, Debug)]
pub enum Expr {
    Number(f64),
    /// Instance parameter, catalog column or stimulus.
    Name(String),
}

/// A template with its arguments filled in.
#[derive(Clone, Debug)]
pub struct Resolved {
    pub value: Option<Quantity>,
    pub params: BTreeMap<String, Quantity>,
    pub options: BTreeMap<String, String>,
    pub source: Sourcing,
    pub footprint: usize,
    pub elements: Vec<Element>,
}

const PART_WORDS: &[&str] = &[
    "brief", "class", "param", "catalog", "source", "cell", "pin", "port", "function", "need", "rating", "stimulus",
    "model", "behavior", "mcu", "footprint", "body", "opening", "through", "driver",
];

pub fn part_template(name: &Word, block: &[Stmt], pkg: &Package, version: &str, diags: &mut Diags) -> PartTemplate {
    let mut t = PartTemplate {
        def: PartDef {
            name: name.text.clone(),
            package: pkg.path.clone(),
            version: version.into(),
            brief: String::new(),
            class: PartClass::Other,
            pins: Vec::new(),
            ports: Vec::new(),
            functions: Vec::new(),
            footprints: Vec::new(),
            body: Body::default(),
            ratings: Ratings::default(),
            needs: Vec::new(),
            stimuli: Vec::new(),
            behavior: None,
            through: None,
            drivers: Vec::new(),
            span: Some(name.span.clone()),
        },
        params: Vec::new(),
        catalog: Vec::new(),
        elements: Vec::new(),
        source: Sourcing::default(),
    };
    let mut cells: BTreeMap<String, PinDef> = BTreeMap::new();
    let mut mcu: Option<McuInfo> = None;

    // Pins first, so that everything else may refer to them in any order.
    let (pins, others): (Vec<&Stmt>, Vec<&Stmt>) = block
        .iter()
        .partition(|s| matches!(&s.kind, StmtKind::Node(n) if matches!(n.head.text.as_str(), "cell" | "pin")));
    let owned = |v: Vec<&Stmt>| v.into_iter().cloned().collect::<Vec<Stmt>>();
    let (pins, others) = (owned(pins), owned(others));

    each_node(&pins, "a part", PART_WORDS, diags, |n, _, _| {
        if n.head.text == "cell" {
            let mut a = Args::new(n);
            let cell = a.word("a cell name")?;
            a.done()?;
            let mut proto = PinDef::new(cell, "", PinKind::Passive);
            for s in n.block.iter().flatten() {
                let StmtKind::Node(attr) = &s.kind else { return Err(Diag::error("E020", "expected a pin attribute").at(&s.span)) };
                let mut args = Args::new(attr);
                if !pin_attribute(&attr.head.text, &mut args, &mut proto, &cells)? {
                    return Err(unknown(&attr.head, "a cell", PIN_ATTRS));
                }
                args.done()?;
            }
            cells.insert(cell.to_string(), proto);
        } else {
            t.def.pins.push(pin(n, &cells)?);
        }
        Ok(true)
    });

    each_node(&others, "a part", PART_WORDS, diags, |n, _, diags| {
        let mut a = Args::new(n);
        let def = &mut t.def;
        match n.head.text.as_str() {
            "brief" => def.brief = a.string("a description")?.into(),
            "class" => {
                let arg = a.next("a part class")?;
                def.class = arg.word().and_then(class).ok_or_else(|| wrong(arg, "a part class"))?;
            }
            "param" => t.params.push(param(&mut a)?),
            "catalog" => {
                let arg = a.next("a CSV file name")?;
                let file = arg.str().ok_or_else(|| wrong(arg, "a CSV file name in quotes"))?;
                let text = pkg.text(file).ok_or_else(|| missing_file(file, arg, pkg))?;
                t.catalog = catalog(text).map_err(|e| Diag::error("E023", format!("{file}: {e}")).at(&arg.span))?;
            }
            "source" => each_node(n.block.as_deref().unwrap_or(&[]), "`source`", SOURCE_WORDS, diags, |n, _, _| {
                source_statement(n, &mut t.source)
            }),
            "port" => def.ports.push(port(n, &mut a, def, diags)?),
            "function" => {
                let f = function(n, &mut a, def, diags)?;
                def.functions.push(f);
                return Ok(true);
            }
            "need" => {
                let need = need(&mut a, def)?;
                def.needs.push(need);
            }
            "rating" => each_node(n.block.as_deref().unwrap_or(&[]), "`rating`", RATING_WORDS, diags, |n, _, _| {
                rating(n, &mut def.ratings)
            }),
            "stimulus" => {
                let name = a.word("a stimulus name")?.to_string();
                let arg = a.next("a default value")?;
                let default = arg.num().ok_or_else(|| wrong(arg, "a default value"))?;
                let range = match a.peek().map(|x| &x.value) {
                    Some(Value::Range(..)) => Some(a.range(default.unit)?),
                    _ => None,
                };
                let brief = if a.peek().is_some() { a.string("a description")?.into() } else { String::new() };
                def.stimuli.push(StimulusDef { name, default, range, brief });
            }
            "model" => {
                for s in n.block.iter().flatten() {
                    let StmtKind::Node(e) = &s.kind else {
                        return Err(Diag::error("E020", "expected a circuit element").at(&s.span));
                    };
                    t.elements.push(element(e, def)?);
                }
            }
            "behavior" => {
                let arg = a.next("a C file name")?;
                let file = arg.str().ok_or_else(|| wrong(arg, "a C file name in quotes"))?;
                if pkg.text(file).is_none() {
                    return Err(missing_file(file, arg, pkg));
                }
                def.behavior = Some(behavior(n, file, def)?);
            }
            "mcu" => mcu = Some(mcu_info(n, diags)),
            "footprint" => {
                let name = a.string("a footprint name in quotes")?.to_string();
                let fp = footprint(name, n.block.as_deref().unwrap_or(&[]), diags);
                def.footprints.push(fp);
            }
            "body" => {
                let x = a.mm()?;
                a.eat_x();
                let y = a.mm()?;
                a.eat_x();
                let z = a.mm()?;
                def.body.size_mm = (x, y, z);
                if a.eat("at") {
                    def.body.offset_mm = (a.mm()?, a.mm()?, a.mm()?);
                }
                if a.eat("color") {
                    def.body.color = a.string("a colour such as \"#202020\"")?.into();
                }
            }
            "opening" => {
                let arg = a.next("an opening kind")?;
                let kind = match arg.word() {
                    Some("plug") => OpeningKind::Plug,
                    Some("window") => OpeningKind::Window,
                    Some("button") => OpeningKind::Button,
                    Some("light") => OpeningKind::Light,
                    Some("vent") => OpeningKind::Vent,
                    Some("sound") => OpeningKind::Sound,
                    _ => return Err(wrong(arg, "plug, window, button, light, vent or sound")),
                };
                let w = a.mm()?;
                a.eat_x();
                let h = a.mm()?;
                let at_mm = if a.eat("at") { (a.mm()?, a.mm()?, a.mm()?) } else { (0.0, 0.0, 0.0) };
                def.body.openings.push(Opening { kind, at_mm, size_mm: (w, h) });
            }
            "through" => {
                let left = pin_arg(a.next("the left pin")?, &def.pins)?;
                let right = pin_arg(a.next("the right pin")?, &def.pins)?;
                def.through = Some((left, right));
            }
            "driver" => {
                while a.peek().is_some() {
                    let arg = a.next("a file name")?;
                    let file = arg.str().ok_or_else(|| wrong(arg, "a file name in quotes"))?;
                    if !pkg.files.contains_key(file) {
                        return Err(missing_file(file, arg, pkg));
                    }
                    def.drivers.push(file.into());
                }
            }
            _ => return Ok(false),
        }
        a.done()?;
        Ok(true)
    });

    if let Some(info) = mcu {
        match &mut t.def.behavior {
            Some(b) => b.kind = BehaviorKind::Mcu(info),
            None => diags.push(Diag::error("E022", "`mcu` also needs a `behavior` with its peripheral model").at(&name.span)),
        }
    }
    finish(&mut t, name, diags);
    t
}

fn missing_file(file: &str, arg: &Arg, pkg: &Package) -> Diag {
    Diag::error("E023", format!("package {} has no file `{file}`", pkg.path)).at(&arg.span)
}

/// Cross-field sanity: things that would otherwise surface as wrong hardware.
fn finish(t: &mut PartTemplate, name: &Word, diags: &mut Diags) {
    let mut complain = |m: String| diags.push(Diag::error("E022", m).at(&name.span));
    let def = &mut t.def;
    if def.pins.is_empty() {
        complain(format!("part {} has no pins", def.name));
    }
    for (i, p) in def.pins.iter().enumerate() {
        if def.pins[..i].iter().any(|q| q.name == p.name) {
            complain(format!("pin {} is defined twice", p.name));
        }
        if let Some(s) = &p.supply
            && !def.pins.iter().any(|q| q.name == *s)
        {
            complain(format!("pin {} names the unknown supply {s}", p.name));
        }
    }
    if def.is_virtual() {
        return;
    }
    if def.footprints.is_empty() {
        complain(format!("part {} has no footprint", def.name));
    }
    for fp in &def.footprints {
        for p in &def.pins {
            for pad in &p.pads {
                if !fp.pads.iter().any(|x| x.num == *pad) {
                    complain(format!("footprint {} has no pad {pad} for pin {}", fp.name, p.name));
                }
            }
        }
        for pad in fp.pads.iter().filter(|p| !p.num.is_empty()) {
            if !def.pins.iter().any(|p| p.pads.contains(&pad.num)) {
                complain(format!("pad {} of footprint {} belongs to no pin", pad.num, fp.name));
            }
        }
    }
    for fp in &mut def.footprints {
        if fp.courtyard == RectMm::default() {
            fp.courtyard = default_courtyard(fp, &def.body);
        }
    }
}

fn default_courtyard(fp: &Footprint, body: &Body) -> RectMm {
    let (bw, bh, _) = body.size_mm;
    let (bx, by, _) = body.offset_mm;
    let mut r = RectMm { x0: bx - bw / 2.0, y0: by - bh / 2.0, x1: bx + bw / 2.0, y1: by + bh / 2.0 };
    for p in &fp.pads {
        r.x0 = r.x0.min(p.x - p.w / 2.0);
        r.y0 = r.y0.min(p.y - p.h / 2.0);
        r.x1 = r.x1.max(p.x + p.w / 2.0);
        r.y1 = r.y1.max(p.y + p.h / 2.0);
    }
    const EXCESS: f64 = 0.25;
    RectMm { x0: r.x0 - EXCESS, y0: r.y0 - EXCESS, x1: r.x1 + EXCESS, y1: r.y1 + EXCESS }
}

fn class(w: &str) -> Option<PartClass> {
    Some(match w {
        "resistor" => PartClass::Resistor,
        "capacitor" => PartClass::Capacitor,
        "inductor" => PartClass::Inductor,
        "diode" => PartClass::Diode,
        "led" => PartClass::Led,
        "transistor" => PartClass::Transistor,
        "regulator" => PartClass::Regulator,
        "mcu" => PartClass::Mcu,
        "sensor" => PartClass::Sensor,
        "display" => PartClass::Display,
        "logic" => PartClass::Logic,
        "connector" => PartClass::Connector,
        "switch" => PartClass::Switch,
        "sounder" => PartClass::Sounder,
        "test-point" => PartClass::TestPoint,
        "harness" => PartClass::Harness,
        "other" => PartClass::Other,
        _ => return None,
    })
}

// ------------------------------------------------------------------- pins

const PIN_ATTRS: &[&str] = &[
    "cell", "supply", "operating", "absolute", "over-supply", "vih", "vil", "drive", "pull", "max", "leakage",
    "capacitance", "required",
];

fn pin_kind(w: &str) -> Option<PinKind> {
    Some(match w {
        "power-in" => PinKind::PowerIn,
        "power-out" => PinKind::PowerOut,
        "ground" => PinKind::Ground,
        "input" => PinKind::Input,
        "output" => PinKind::Output,
        "bidir" => PinKind::Bidir,
        "open-drain" => PinKind::OpenDrain,
        "analog" => PinKind::Analog,
        "passive" => PinKind::Passive,
        "no-connect" => PinKind::NoConnect,
        _ => return None,
    })
}

/// `pin 3 VDD power-in operating 1.08V..3.6V`; several pads: `pin A4 B9 VBUS passive`.
fn pin(n: &Syntax, cells: &BTreeMap<String, PinDef>) -> Result<PinDef, Diag> {
    // Everything before the kind word is pads and then the name.
    let kind_at = n.args.iter().position(|a| a.word().and_then(pin_kind).is_some()).ok_or_else(|| {
        Diag::error("E021", "a pin needs a kind").at(&n.head.span).help(
            "power-in, power-out, ground, input, output, bidir, open-drain, analog, passive or no-connect",
        )
    })?;
    if kind_at < 2 {
        return Err(Diag::error("E021", "a pin needs a pad number and a name before its kind")
            .at(&n.head.span)
            .help("for example `pin 3 VDD power-in`"));
    }
    let text = |a: &Arg| match &a.value {
        Value::Num(q) if q.unit == Unit::One => Ok(format!("{}", q.value)),
        Value::Str(s) => Ok(s.clone()),
        Value::Path(p) if p.word().is_some() => Ok(p.word().unwrap().to_string()),
        _ => Err(wrong(a, "a pad number or name")),
    };
    let name = text(&n.args[kind_at - 1])?;
    let pads = n.args[..kind_at - 1].iter().map(text).collect::<Result<Vec<_>, _>>()?;
    let kind = n.args[kind_at].word().and_then(pin_kind).unwrap();
    let mut p = PinDef::new(&name, "", kind);
    let rest = Syntax { head: n.head.clone(), args: n.args[kind_at + 1..].to_vec(), block: None };
    let mut a = Args::new(&rest);
    while let Some(arg) = a.peek() {
        let attr = a.word("a pin attribute")?;
        if !pin_attribute(attr, &mut a, &mut p, cells)? {
            let head = Word { text: attr.into(), span: arg.span.clone() };
            return Err(unknown(&head, "a pin", PIN_ATTRS));
        }
    }
    p.name = name;
    p.pads = pads;
    p.kind = kind;
    Ok(p)
}

fn pin_attribute(
    attr: &str,
    a: &mut Args,
    p: &mut PinDef,
    cells: &BTreeMap<String, PinDef>,
) -> Result<bool, Diag> {
    match attr {
        "cell" => {
            let arg = a.next("a cell name")?;
            let cell = arg.word().and_then(|w| cells.get(w)).ok_or_else(|| wrong(arg, "the name of a `cell`"))?;
            *p = PinDef { name: p.name.clone(), pads: p.pads.clone(), kind: p.kind, ..cell.clone() };
        }
        "supply" => p.supply = Some(a.word("a pin name")?.into()),
        "operating" => p.operating = Some(a.range(Unit::Volt)?),
        "absolute" => p.absolute = Some(a.range(Unit::Volt)?),
        "over-supply" => p.absolute_over_supply = Some(a.quantity(Unit::Volt)?),
        "vih" => p.vih = Some(threshold(a)?),
        "vil" => p.vil = Some(threshold(a)?),
        "drive" => p.drive_ohms = Some(a.quantity(Unit::Ohm)?),
        "pull" => p.pull_ohms = Some(a.quantity(Unit::Ohm)?),
        "max" => p.max_amps = Some(a.quantity(Unit::Ampere)?),
        "leakage" => p.leakage_amps = Some(a.quantity(Unit::Ampere)?),
        "capacitance" => p.farads = Some(a.quantity(Unit::Farad)?),
        "required" => p.required = true,
        _ => return Ok(false),
    }
    Ok(true)
}

/// `0.7` (of the supply), `1.4V`, or `0.22 0.956V` for ratio and offset.
fn threshold(a: &mut Args) -> Result<Threshold, Diag> {
    let first = a.next("a threshold")?;
    match first.num() {
        Some(q) if q.unit == Unit::Volt => Ok(Threshold { ratio: 0.0, offset: q.value }),
        Some(q) if q.unit == Unit::One => {
            let offset = match a.peek().and_then(Arg::num) {
                Some(o) if o.unit == Unit::Volt => a.quantity(Unit::Volt)?,
                _ => 0.0,
            };
            Ok(Threshold { ratio: q.value, offset })
        }
        _ => Err(wrong(first, "a fraction of the supply or a voltage")),
    }
}

pub fn pin_arg(arg: &Arg, pins: &[PinDef]) -> Result<usize, Diag> {
    let name = match &arg.value {
        Value::Path(p) if p.word().is_some() => p.word().unwrap().to_string(),
        Value::Num(q) if q.unit == Unit::One => format!("{}", q.value),
        _ => return Err(wrong(arg, "a pin name")),
    };
    pins.iter().position(|p| p.name == name).ok_or_else(|| {
        let d = Diag::error("E040", format!("this part has no pin `{name}`")).at(&arg.span);
        match closest(&name, pins.iter().map(|p| p.name.as_str())) {
            Some(c) => d.help(format!("did you mean `{c}`?")),
            None => d,
        }
    })
}

// ------------------------------------------------------------------- params, catalog, source

pub fn param(a: &mut Args) -> Result<Param, Diag> {
    let name = a.word("a parameter name")?.to_string();
    let arg = a.next("a parameter type")?;
    let unit = match arg.word() {
        Some("resistance") => Some(Unit::Ohm),
        Some("capacitance") => Some(Unit::Farad),
        Some("inductance") => Some(Unit::Henry),
        Some("voltage") => Some(Unit::Volt),
        Some("current") => Some(Unit::Ampere),
        Some("power") => Some(Unit::Watt),
        Some("frequency") => Some(Unit::Hertz),
        Some("time") => Some(Unit::Second),
        Some("length") => Some(Unit::Metre),
        Some("temperature") => Some(Unit::Celsius),
        Some("ratio") => Some(Unit::Percent),
        Some("baud") => Some(Unit::Baud),
        Some("number") => Some(Unit::One),
        Some("text") => None,
        _ => {
            return Err(wrong(arg, "a parameter type").help(
                "resistance, capacitance, inductance, voltage, current, power, frequency, time, length, temperature, \
                 ratio, baud, number or text",
            ));
        }
    };
    let at_least = a.eat("at-least");
    let default = match a.peek() {
        None => None,
        Some(_) => Some(param_value(a.next("a default")?, unit)?),
    };
    Ok(Param { name, unit, at_least, default })
}

fn param_value(arg: &Arg, unit: Option<Unit>) -> Result<ParamValue, Diag> {
    match unit {
        Some(u) => quantity(arg, u).map(|v| ParamValue::Num(Quantity::new(v, u))),
        None => match (arg.word(), arg.str()) {
            (Some(s), _) | (_, Some(s)) => Ok(ParamValue::Text(s.into())),
            _ => Err(wrong(arg, "a word or a string")),
        },
    }
}

/// CSV with a header line; `#` starts a comment line.
fn catalog(text: &str) -> Result<Vec<Row>, String> {
    let mut lines = text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.starts_with('#'));
    let (_, header) = lines.next().ok_or("the catalog is empty")?;
    let columns = csv_fields(header)?;
    let mut rows = Vec::new();
    for (i, line) in lines {
        let fields = csv_fields(line)?;
        if fields.len() != columns.len() {
            return Err(format!("line {}: {} fields, but the header has {}", i + 1, fields.len(), columns.len()));
        }
        // An empty field says nothing about that column.
        let cells = columns.iter().cloned().zip(fields).filter(|(_, f)| !f.is_empty());
        rows.push(cells.map(|(c, f)| (c.clone(), cell(&c, &f))).collect());
    }
    Ok(rows)
}

fn cell(column: &str, text: &str) -> ParamValue {
    // `0805` is a name here, not eight hundred and five.
    const NAMES: &[&str] = &["footprint", "maker", "mpn", "lcsc", "datasheet", "as_of", "lifecycle"];
    match Quantity::parse(text) {
        Ok(q) if !NAMES.contains(&column) => ParamValue::Num(q),
        _ => ParamValue::Text(text.to_string()),
    }
}

fn csv_fields(line: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.trim_end_matches('\r').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut field).trim().to_string()),
            c => field.push(c),
        }
    }
    if quoted {
        return Err("a quoted field is not closed".into());
    }
    out.push(field.trim().to_string());
    Ok(out)
}

const SOURCE_WORDS: &[&str] = &["maker", "mpn", "lcsc", "price", "lifecycle", "datasheet", "as-of", "basic"];

fn source_statement(n: &Syntax, s: &mut Sourcing) -> Result<bool, Diag> {
    let mut a = Args::new(n);
    match n.head.text.as_str() {
        "maker" => s.maker = a.string("a manufacturer")?.into(),
        "mpn" => s.mpn = a.string("a part number")?.into(),
        "lcsc" => s.lcsc = Some(a.string("an LCSC number")?.into()),
        // `price 0.12USD` or `price 0.10USD from 100`
        "price" => {
            let usd = a.quantity(Unit::Usd)?;
            let quantity = if a.eat("from") { a.count("a quantity")? } else { 1 };
            s.price_usd.push((quantity, usd));
            s.price_usd.sort_by_key(|(q, _)| *q);
        }
        "lifecycle" => {
            let arg = a.next("a lifecycle state")?;
            s.lifecycle = arg.word().and_then(lifecycle).ok_or_else(|| wrong(arg, "active, not-recommended or obsolete"))?;
        }
        "datasheet" => s.datasheet = Some(a.string("a URL")?.into()),
        "as-of" => s.as_of = Some(a.string("a date")?.into()),
        "basic" => s.basic = true,
        _ => return Ok(false),
    }
    a.done()?;
    Ok(true)
}

fn lifecycle(w: &str) -> Option<Lifecycle> {
    Some(match w {
        "active" => Lifecycle::Active,
        "not-recommended" => Lifecycle::NotRecommended,
        "obsolete" => Lifecycle::Obsolete,
        _ => return None,
    })
}

// ------------------------------------------------------------------- ports, functions, needs

fn port(n: &Syntax, a: &mut Args, def: &PartDef, diags: &mut Diags) -> Result<PortDef, Diag> {
    let name = a.word("a port name")?.to_string();
    let arg = a.next("an interface")?;
    let interface = arg.word().and_then(Interface::parse).ok_or_else(|| wrong(arg, "an interface such as I2C"))?;
    let mut port =
        PortDef { name, interface, roles: Vec::new(), address: None, max_hertz: None, pullup_ohms: None };
    for s in n.block.iter().flatten() {
        let StmtKind::Node(m) = &s.kind else {
            diags.push(Diag::error("E020", "expected `role PIN`").at(&s.span));
            continue;
        };
        let mut a = Args::new(m);
        match m.head.text.as_str() {
            "address" => {
                let v = a.count("a 7-bit address")?;
                if v > 0x77 {
                    return Err(Diag::error("E021", format!("0x{v:02x} is not a 7-bit I2C address")).at(&s.span));
                }
                port.address = Some(v as u8);
            }
            "max" => port.max_hertz = Some(a.quantity(Unit::Hertz)?),
            "pull-up" => port.pullup_ohms = Some(a.quantity(Unit::Ohm)?),
            role => port.roles.push((role.to_string(), pin_arg(a.next("a pin")?, &def.pins)?)),
        }
        a.done()?;
    }
    Ok(port)
}

/// ```text
/// function pwm out {
///     map PD2 TIM1 channel 1 { remap TIM1 0; attr inverted 1 }
/// }
/// ```
fn function(n: &Syntax, a: &mut Args, def: &PartDef, diags: &mut Diags) -> Result<FunctionDef, Diag> {
    let arg = a.next("a function name")?;
    let interface = arg.word().and_then(Interface::parse).ok_or_else(|| wrong(arg, "a function such as pwm"))?;
    let mut roles = Vec::new();
    while a.peek().is_some() {
        roles.push(a.word("a role name")?.to_string());
    }
    if roles.is_empty() {
        return Err(Diag::error("E021", "a function needs at least one role, for example `function pwm out`").at(&n.head.span));
    }
    let mut maps = Vec::new();
    each_node(n.block.as_deref().unwrap_or(&[]), "a function", &["map"], diags, |m, _, diags| {
        if m.head.text != "map" {
            return Ok(false);
        }
        let mut a = Args::new(m);
        let pins =
            roles.iter().map(|r| pin_arg(a.next(&format!("a pin for {r}"))?, &def.pins)).collect::<Result<_, _>>()?;
        // Plain GPIO needs no peripheral.
        let peripheral = if a.peek().is_some() { a.word("a peripheral name")?.to_string() } else { String::new() };
        let channel = if a.eat("channel") { Some(a.count("a channel number")?) } else { None };
        a.done()?;
        let mut map = FunctionMap { pins, peripheral, channel, remap: BTreeMap::new(), attrs: BTreeMap::new() };
        each_node(m.block.as_deref().unwrap_or(&[]), "`map`", &["remap", "attr"], diags, |x, _, _| {
            let mut a = Args::new(x);
            match x.head.text.as_str() {
                "remap" => {
                    map.remap.insert(a.word("a remap field")?.into(), a.count("a remap value")?);
                }
                "attr" => {
                    map.attrs.insert(a.word("a name")?.into(), a.count("a number")? as i64);
                }
                _ => return Ok(false),
            }
            a.done()?;
            Ok(true)
        });
        maps.push(map);
        Ok(true)
    });
    Ok(FunctionDef { interface, roles, maps })
}

fn need(a: &mut Args, def: &PartDef) -> Result<Need, Diag> {
    let arg = a.next("what is needed")?;
    let what = arg.word().unwrap_or("");
    Ok(match what {
        // need decoupling VDD 100nF within 3mm
        "decoupling" => {
            let pin = pin_arg(a.next("a pin")?, &def.pins)?;
            let farads = a.quantity(Unit::Farad)?;
            let within_mm = if a.eat("within") { a.mm()? } else { 3.0 };
            Need::Decoupling { pin, farads, within_mm }
        }
        "pull-up" => Need::PullUp { pin: pin_arg(a.next("a pin")?, &def.pins)?, ohms: a.quantity(Unit::Ohm)? },
        "pull-down" => Need::PullDown { pin: pin_arg(a.next("a pin")?, &def.pins)?, ohms: a.quantity(Unit::Ohm)? },
        "access" => Need::Access { pin: pin_arg(a.next("a pin")?, &def.pins)? },
        _ => return Err(wrong(arg, "decoupling, pull-up, pull-down or access")),
    })
}

const RATING_WORDS: &[&str] =
    &["watts", "volts", "amps", "peak-amps", "theta-ja", "junction", "ambient", "esd-hbm"];

fn rating(n: &Syntax, r: &mut Ratings) -> Result<bool, Diag> {
    let mut a = Args::new(n);
    match n.head.text.as_str() {
        "watts" => r.watts = Some(a.quantity(Unit::Watt)?),
        "volts" => r.volts = Some(a.quantity(Unit::Volt)?),
        "amps" => r.amps = Some(a.quantity(Unit::Ampere)?),
        "peak-amps" => r.peak_amps = Some(a.quantity(Unit::Ampere)?),
        "theta-ja" => r.theta_ja = Some(a.quantity(Unit::CelsiusPerWatt)?),
        "junction" => r.junction_c = Some(a.range(Unit::Celsius)?),
        "ambient" => r.ambient_c = Some(a.range(Unit::Celsius)?),
        "esd-hbm" => r.esd_hbm_volts = Some(a.quantity(Unit::Volt)?),
        _ => return Ok(false),
    }
    a.done()?;
    Ok(true)
}

// ------------------------------------------------------------------- electrical and behavioural models

/// `resistor coil A n1 ohms 16ohm`; a value may be a number, a parameter, a
/// catalog column or a stimulus. Pin names win over internal node names.
fn element(n: &Syntax, def: &PartDef) -> Result<ElementTemplate, Diag> {
    const KINDS: &[&str] =
        &["resistor", "capacitor", "inductor", "diode", "nmos", "pmos", "ldo", "switch", "supply", "load"];
    let kind = ElementKind::parse(&n.head.text).ok_or_else(|| unknown(&n.head, "`model`", KINDS))?;
    let mut a = Args::new(n);
    let name = a.word("a name for the element")?.to_string();
    let mut nodes = Vec::new();
    for _ in 0..kind.terminals() {
        let arg = a.next("a pin or node")?;
        let node = match &arg.value {
            Value::Path(p) if p.word().is_some() => p.word().unwrap().to_string(),
            Value::Num(q) if q.unit == Unit::One => format!("{}", q.value),
            _ => return Err(wrong(arg, "a pin or node name")),
        };
        nodes.push(match def.pin(&node) {
            Some(i) => Node::Pin(i),
            None => Node::Internal(node),
        });
    }
    let mut params = Vec::new();
    while a.peek().is_some() {
        let key = a.next("a parameter")?;
        let k = key.word().ok_or_else(|| wrong(key, "a parameter name"))?;
        if !kind.params().iter().any(|(p, _)| *p == k) {
            let head = Word { text: k.into(), span: key.span.clone() };
            let known: Vec<&str> = kind.params().iter().map(|(p, _)| *p).collect();
            return Err(unknown(&head, kind.name(), &known));
        }
        let v = a.next("a value")?;
        let expr = match &v.value {
            Value::Num(q) => {
                let unit = kind.param_unit(k);
                if !unit_ok(*q, unit) && q.unit != Unit::One {
                    return Err(wrong(v, unit.noun()));
                }
                Expr::Number(q.value)
            }
            Value::Path(p) if p.word().is_some() => Expr::Name(p.word().unwrap().into()),
            _ => return Err(wrong(v, "a number or a parameter name")),
        };
        params.push((k.to_string(), expr, v.span.clone()));
    }
    for (p, default) in kind.params() {
        if default.is_none() && !params.iter().any(|(k, _, _)| k == p) {
            return Err(Diag::error("E022", format!("{} {name} needs `{p}`", kind.name())).at(&n.head.span));
        }
    }
    Ok(ElementTemplate { name, kind, nodes, params })
}

fn behavior(n: &Syntax, file: &str, def: &PartDef) -> Result<Behavior, Diag> {
    let mut b = Behavior {
        kind: BehaviorKind::Device,
        file: file.into(),
        symbol: String::new(),
        supply: None,
        supply_on: 0.0,
        supply_off: 0.0,
    };
    for s in n.block.iter().flatten() {
        let StmtKind::Node(m) = &s.kind else { return Err(Diag::error("E020", "unexpected statement").at(&s.span)) };
        let mut a = Args::new(m);
        match m.head.text.as_str() {
            "symbol" => b.symbol = a.word("a C symbol")?.into(),
            // supply VDD on 1.0V off 0.9V
            "supply" => {
                b.supply = Some(pin_arg(a.next("a pin")?, &def.pins)?);
                if a.eat("on") {
                    b.supply_on = a.quantity(Unit::Volt)?;
                }
                if a.eat("off") {
                    b.supply_off = a.quantity(Unit::Volt)?;
                }
            }
            _ => return Err(unknown(&m.head, "`behavior`", &["symbol", "supply"])),
        }
        a.done()?;
    }
    if b.symbol.is_empty() {
        return Err(Diag::error("E022", "`behavior` needs the `symbol` of its nh_model").at(&n.head.span));
    }
    Ok(b)
}

fn mcu_info(n: &Syntax, diags: &mut Diags) -> McuInfo {
    let mut m = McuInfo {
        isa: String::new(),
        flash_base: 0,
        flash_bytes: 0,
        ram_base: 0,
        ram_bytes: 0,
        startup: Vec::new(),
        linker_script: String::new(),
        include: String::new(),
        cflags: Vec::new(),
    };
    const WORDS: &[&str] = &["isa", "flash", "ram", "startup", "linker-script", "include", "cflags"];
    each_node(n.block.as_deref().unwrap_or(&[]), "`mcu`", WORDS, diags, |x, _, _| {
        let mut a = Args::new(x);
        match x.head.text.as_str() {
            "isa" => m.isa = a.word("an instruction set")?.into(),
            "flash" => {
                m.flash_bytes = a.quantity(Unit::Byte)? as u32;
                a.eat("at");
                m.flash_base = a.count("an address")?;
            }
            "ram" => {
                m.ram_bytes = a.quantity(Unit::Byte)? as u32;
                a.eat("at");
                m.ram_base = a.count("an address")?;
            }
            "startup" => {
                while a.peek().is_some() {
                    m.startup.push(a.string("a file name")?.into());
                }
            }
            "linker-script" => m.linker_script = a.string("a file name")?.into(),
            "include" => m.include = a.string("a directory")?.into(),
            "cflags" => {
                while a.peek().is_some() {
                    m.cflags.push(a.string("a compiler flag")?.into());
                }
            }
            _ => return Ok(false),
        }
        a.done()?;
        Ok(true)
    });
    m
}

// ------------------------------------------------------------------- geometry

const FOOTPRINT_WORDS: &[&str] = &["pad", "hole", "dual", "courtyard", "silk", "pin1", "edge", "cpl-rotation"];

fn footprint(name: String, block: &[Stmt], diags: &mut Diags) -> Footprint {
    let mut fp = Footprint { name, ..Default::default() };
    each_node(block, "a footprint", FOOTPRINT_WORDS, diags, |n, _, _| {
        let mut a = Args::new(n);
        match n.head.text.as_str() {
            // pad 1 smd roundrect 0.8mm x 0.95mm at -0.825mm 0mm [drill 1mm [x 1.6mm]] [no-paste]
            "pad" => {
                let arg = a.next("a pad number")?;
                let num = match &arg.value {
                    Value::Num(q) if q.unit == Unit::One => format!("{}", q.value),
                    Value::Str(s) => s.clone(),
                    Value::Path(p) if p.word().is_some() => p.word().unwrap().into(),
                    _ => return Err(wrong(arg, "a pad number")),
                };
                let kind = if a.eat("tht") {
                    PadKind::Tht
                } else {
                    a.eat("smd");
                    PadKind::Smd
                };
                let shape = pad_shape(&mut a)?;
                let w = a.mm()?;
                a.eat_x();
                let h = a.mm()?;
                a.eat("at");
                let (x, y) = (a.mm()?, a.mm()?);
                let drill = if a.eat("drill") { Some(drill(&mut a)?) } else { None };
                if (kind == PadKind::Tht) != drill.is_some() {
                    return Err(Diag::error("E022", "through-hole pads need a drill, surface pads must not have one")
                        .at(&n.head.span));
                }
                let paste = kind == PadKind::Smd && !a.eat("no-paste");
                fp.pads.push(Pad { num, kind, shape, x, y, w, h, drill, paste });
            }
            // hole 0.65mm at 2.89mm -2.6mm
            "hole" => {
                let d = drill(&mut a)?;
                a.eat("at");
                let (x, y) = (a.mm()?, a.mm()?);
                fp.pads.push(Pad {
                    num: String::new(),
                    kind: PadKind::Npth,
                    shape: if d.0 == d.1 { PadShape::Circle } else { PadShape::Oval },
                    x,
                    y,
                    w: d.0,
                    h: d.1,
                    drill: Some(d),
                    paste: false,
                });
            }
            // dual 20 pitch 0.65mm span 5.8mm pad 1.5mm x 0.4mm [roundrect]:
            // pins 1..n/2 down the left side, the rest up the right side.
            "dual" => {
                let count = a.count("a pin count")?;
                a.eat("pitch");
                let pitch = a.mm()?;
                a.eat("span");
                let span = a.mm()?;
                a.eat("pad");
                let w = a.mm()?;
                a.eat_x();
                let h = a.mm()?;
                let shape = if a.peek().is_some() { pad_shape(&mut a)? } else { PadShape::RoundRect };
                let half = count / 2;
                for i in 0..count {
                    let left = i < half;
                    let row = if left { i } else { count - 1 - i } as f64;
                    let y = ((half as f64 - 1.0) / 2.0 - row) * pitch;
                    fp.pads.push(Pad {
                        num: (i + 1).to_string(),
                        kind: PadKind::Smd,
                        shape,
                        x: mm(if left { -span / 2.0 } else { span / 2.0 } / 1e3),
                        y: mm(y / 1e3),
                        w,
                        h,
                        drill: None,
                        paste: true,
                    });
                }
            }
            // courtyard 3mm x 1.5mm [at 0mm 0.2mm]
            "courtyard" => {
                let w = a.mm()?;
                a.eat_x();
                let h = a.mm()?;
                let (x, y) = if a.eat("at") { (a.mm()?, a.mm()?) } else { (0.0, 0.0) };
                fp.courtyard = RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 };
            }
            "silk" => {
                let from = (a.mm()?, a.mm()?);
                a.eat("to");
                let to = (a.mm()?, a.mm()?);
                let width_mm = if a.eat("width") { a.mm()? } else { 0.15 };
                fp.silk.push(SilkLine { from, to, width_mm });
            }
            "pin1" => fp.pin1_mark = Some((a.mm()?, a.mm()?)),
            // edge bottom 3.65mm
            "edge" => {
                let arg = a.next("a direction")?;
                let faces = arg.word().and_then(side).ok_or_else(|| wrong(arg, "left, right, top or bottom"))?;
                fp.edge = Some(EdgeMount { faces, offset_mm: a.mm()? });
            }
            "cpl-rotation" => fp.cpl_rotation_deg = a.quantity(Unit::Degree)?,
            _ => return Ok(false),
        }
        a.done()?;
        Ok(true)
    });
    fp
}

pub fn side(w: &str) -> Option<Side> {
    Some(match w {
        "left" => Side::Left,
        "right" => Side::Right,
        "top" => Side::Top,
        "bottom" => Side::Bottom,
        _ => return None,
    })
}

fn drill(a: &mut Args) -> Result<(f64, f64), Diag> {
    let w = a.mm()?;
    if a.eat("x") { Ok((w, a.mm()?)) } else { Ok((w, w)) }
}

fn pad_shape(a: &mut Args) -> Result<PadShape, Diag> {
    for (word, shape) in [
        ("rect", PadShape::Rect),
        ("roundrect", PadShape::RoundRect),
        ("oval", PadShape::Oval),
        ("circle", PadShape::Circle),
    ] {
        if a.eat(word) {
            return Ok(shape);
        }
    }
    Err(match a.peek() {
        Some(arg) => wrong(arg, "rect, roundrect, oval or circle"),
        None => a.next("a pad shape").unwrap_err(),
    })
}

// ------------------------------------------------------------------- instantiation

impl PartTemplate {
    #[cfg(test)]
    fn resolve(
        &self,
        args: &[Arg],
        at: &Span,
        minimums: &BTreeMap<String, f64>,
    ) -> Result<Resolved, Diag> {
        let given = self.bind_args(args, at)?;
        self.resolve_values(given, at, minimums)
    }

    /// Positional arguments fill parameters in declaration order.
    pub fn bind_args(&self, args: &[Arg], at: &Span) -> Result<Row, Diag> {
        let mut given = Row::new();
        for (i, arg) in args.iter().enumerate() {
            let param = match &arg.name {
                Some(n) => self.params.iter().find(|p| p.name == n.text).ok_or_else(|| {
                    let names: Vec<&str> = self.params.iter().map(|p| p.name.as_str()).collect();
                    let d = Diag::error("E031", format!("{} has no parameter `{}`", self.def.name, n.text)).at(&n.span);
                    match closest(&n.text, names.iter().copied()) {
                        Some(c) => d.help(format!("did you mean `{c}`?")),
                        None => d.help(format!("its parameters: {}", names.join(", "))),
                    }
                })?,
                None => self.params.get(i).ok_or_else(|| {
                    Diag::error("E031", format!("{} takes {} argument(s)", self.def.name, self.params.len())).at(&arg.span)
                })?,
            };
            if given.insert(param.name.clone(), param_value(arg, param.unit)?).is_some() {
                return Err(Diag::error("E031", format!("`{}` is given twice", param.name)).at(&arg.span));
            }
        }
        if let Some(p) = self.params.iter().find(|p| p.default.is_none() && !given.contains_key(&p.name)) {
            return Err(Diag::error("E031", format!("{} needs `{}`", self.def.name, p.name)).at(at));
        }
        Ok(given)
    }

    /// Picks a catalog row for bound arguments. `minimums` raises at-least
    /// parameters that the user left open.
    pub fn resolve_values(&self, given: Row, at: &Span, minimums: &BTreeMap<String, f64>) -> Result<Resolved, Diag> {
        let mut env = Row::new();
        for p in &self.params {
            let mut v = given.get(&p.name).or(p.default.as_ref()).cloned();
            if let (Some(ParamValue::Num(q)), Some(min)) = (&mut v, minimums.get(&p.name))
                && !given.contains_key(&p.name)
            {
                q.value = q.value.max(*min);
            }
            if let Some(v) = v {
                env.insert(p.name.clone(), v);
            }
        }
        let mut source = self.source.clone();
        let mut footprint = 0;
        if !self.catalog.is_empty() {
            let row = self.pick(&env, at)?;
            for (k, v) in row {
                // The row's own unit-less number inherits the parameter's unit.
                let unit = self.params.iter().find(|p| p.name == *k).and_then(|p| p.unit);
                let v = match (v, unit) {
                    (ParamValue::Num(q), Some(u)) => ParamValue::Num(Quantity::new(q.value, u)),
                    (v, _) => v.clone(),
                };
                env.insert(k.clone(), v);
            }
            row_source(row, &mut source).map_err(|e| Diag::error("E023", e).at(at))?;
            if let Some(ParamValue::Text(name)) = row.get("footprint") {
                footprint = self.def.footprints.iter().position(|f| f.name == *name).ok_or_else(|| {
                    Diag::error("E023", format!("catalog names the unknown footprint {name}")).at(at)
                })?;
            }
        }
        let elements = self.elements(&env, at)?;
        let num = |v: &ParamValue| if let ParamValue::Num(q) = v { Some(*q) } else { None };
        Ok(Resolved {
            value: self.params.first().and_then(|p| env.get(&p.name)).and_then(num),
            params: env.iter().filter_map(|(k, v)| Some((k.clone(), num(v)?))).collect(),
            options: env
                .iter()
                .filter_map(|(k, v)| if let ParamValue::Text(t) = v { Some((k.clone(), t.clone())) } else { None })
                .collect(),
            source,
            footprint,
            elements,
        })
    }

    /// The best row that satisfies every parameter: one still recommended by its
    /// maker, stocked on the assembly line, cheap - in this order.
    fn pick(&self, env: &Row, at: &Span) -> Result<&Row, Diag> {
        let fits = |row: &Row, p: &Param| match (row.get(&p.name), env.get(&p.name)) {
            (None, _) | (_, None) => true,
            (Some(ParamValue::Num(r)), Some(ParamValue::Num(w))) if p.at_least => r.value >= w.value * (1.0 - 1e-9),
            (Some(ParamValue::Num(r)), Some(ParamValue::Num(w))) => same(r.value, w.value),
            (Some(ParamValue::Text(r)), Some(ParamValue::Text(w))) => r == w,
            _ => false,
        };
        let price = |r: &Row| match r.get("usd") {
            Some(ParamValue::Num(q)) => q.value,
            Some(ParamValue::Text(t)) => price_breaks(t).ok().and_then(|p| Some(p.first()?.1)).unwrap_or(f64::MAX),
            None => f64::MAX,
        };
        let aged = |r: &Row| matches!(r.get("lifecycle"), Some(ParamValue::Text(t)) if t != "active");
        let stocked = |r: &Row| matches!(r.get("basic"), Some(ParamValue::Num(q)) if q.value != 0.0);
        let best = self.catalog.iter().filter(|r| self.params.iter().all(|p| fits(r, p))).min_by(|a, b| {
            let class = |r: &Row| (aged(r), !stocked(r));
            class(a).cmp(&class(b)).then(price(a).total_cmp(&price(b)))
        });
        best.ok_or_else(|| {
            let wanted: Vec<String> = self
                .params
                .iter()
                .filter_map(|p| match env.get(&p.name)? {
                    ParamValue::Num(q) if p.at_least => Some(format!("{} at least {q}", p.name)),
                    ParamValue::Num(q) => Some(format!("{} {q}", p.name)),
                    ParamValue::Text(t) => Some(format!("{} {t}", p.name)),
                })
                .collect();
            let d = Diag::error("E032", format!("no {} in the catalog with {}", self.def.name, wanted.join(", "))).at(at);
            match self.near_values(env) {
                Some(h) => d.help(h),
                None => d,
            }
        })
    }

    fn near_values(&self, env: &Row) -> Option<String> {
        let p = self.params.first()?;
        let ParamValue::Num(want) = env.get(&p.name)? else { return None };
        let have = self.values();
        let below = have.iter().rev().find(|v| **v < want.value);
        let above = have.iter().find(|v| **v > want.value);
        let show = |v: &f64| format_si(*v, p.unit.unwrap_or(Unit::One));
        match (below, above) {
            _ if have.iter().any(|v| same(*v, want.value)) => {
                Some(format!("{} exists, but not with the other requirements", show(&want.value)))
            }
            (Some(b), Some(a)) => Some(format!("the nearest stocked values are {} and {}", show(b), show(a))),
            (Some(x), None) | (None, Some(x)) => Some(format!("the nearest stocked value is {}", show(x))),
            (None, None) => None,
        }
    }

    /// Distinct catalog values of the principal parameter, ascending.
    pub fn values(&self) -> Vec<f64> {
        let Some(p) = self.params.first() else { return Vec::new() };
        let mut v: Vec<f64> = self
            .catalog
            .iter()
            .filter_map(|r| if let Some(ParamValue::Num(q)) = r.get(&p.name) { Some(q.value) } else { None })
            .collect();
        v.sort_by(f64::total_cmp);
        v.dedup_by(|a, b| same(*a, *b));
        v
    }

    fn elements(&self, env: &Row, at: &Span) -> Result<Vec<Element>, Diag> {
        let mut out = Vec::new();
        for t in &self.elements {
            let mut params: BTreeMap<String, f64> =
                t.kind.params().iter().map(|(k, d)| (k.to_string(), d.unwrap_or(0.0))).collect();
            let mut bind = BTreeMap::new();
            for (key, expr, span) in &t.params {
                let v = match expr {
                    Expr::Number(v) => *v,
                    Expr::Name(name) => {
                        let stimulus = self.def.stimuli.iter().find(|s| s.name == *name);
                        match (stimulus, env.get(name)) {
                            (Some(s), _) => {
                                bind.insert(key.clone(), name.clone());
                                s.default.value
                            }
                            (None, Some(ParamValue::Num(q))) => q.value,
                            _ => {
                                return Err(Diag::error(
                                    "E040",
                                    format!("`{name}` is neither a stimulus, a parameter nor a catalog column"),
                                )
                                .at(if t.params.is_empty() { at } else { span }));
                            }
                        }
                    }
                };
                params.insert(key.clone(), v);
            }
            out.push(Element { name: t.name.clone(), kind: t.kind, nodes: t.nodes.clone(), params, bind });
        }
        Ok(out)
    }
}

pub fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs())
}

/// `0.0012` or `100:0.0012 1000:0.0009`.
fn price_breaks(text: &str) -> Result<Vec<(u32, f64)>, String> {
    let mut out = Vec::new();
    for item in text.split_whitespace() {
        let (q, p) = item.split_once(':').ok_or_else(|| format!("`{item}` is not `quantity:price`"))?;
        let bad = |_| format!("`{item}` is not `quantity:price`");
        out.push((q.parse().map_err(|_| bad(()))?, p.parse().map_err(|_| bad(()))?));
    }
    out.sort_by_key(|(q, _)| *q);
    Ok(out)
}

fn row_source(row: &Row, s: &mut Sourcing) -> Result<(), String> {
    let text = |k: &str| match row.get(k) {
        Some(ParamValue::Text(t)) => Some(t.clone()),
        _ => None,
    };
    if let Some(v) = text("maker") {
        s.maker = v;
    }
    if let Some(v) = text("mpn") {
        s.mpn = v;
    }
    s.lcsc = text("lcsc").or(s.lcsc.take());
    s.datasheet = text("datasheet").or(s.datasheet.take());
    s.as_of = text("as_of").or(s.as_of.take());
    match row.get("usd") {
        Some(ParamValue::Num(q)) => s.price_usd = vec![(1, q.value)],
        Some(ParamValue::Text(t)) => s.price_usd = price_breaks(t)?,
        None => {}
    }
    if let Some(ParamValue::Num(q)) = row.get("basic") {
        s.basic = q.value != 0.0;
    }
    if let Some(v) = text("lifecycle") {
        s.lifecycle = lifecycle(&v).ok_or_else(|| format!("unknown lifecycle `{v}`"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse;

    fn template(src: &str, files: &[(&str, &str)]) -> (PartTemplate, Diags) {
        let mut d = Diags::default();
        let stmts = parse("p.nhl", src, &mut d);
        let StmtKind::Node(n) = &stmts[0].kind else { panic!() };
        let mut pkg = Package { path: "test/part".into(), files: BTreeMap::new() };
        for (k, v) in files {
            pkg.files.insert(k.to_string(), v.as_bytes().to_vec().into());
        }
        let name = Word { text: n.args[0].word().unwrap().into(), span: n.args[0].span.clone() };
        let t = part_template(&name, n.block.as_ref().unwrap(), &pkg, "1.0.0", &mut d);
        (t, d)
    }

    const RES: &str = r#"part Res {
        class resistor
        param value resistance
        param watts power at-least 50mW
        catalog "c.csv"
        pin 1 A passive
        pin 2 B passive
        through A B
        model { resistor r A B ohms value }
        footprint "0603" { pad 1 roundrect 0.8mm x 0.95mm at -0.825mm 0mm; pad 2 roundrect 0.8mm x 0.95mm at 0.825mm 0mm }
        footprint "0805" { pad 1 roundrect 1mm x 1.4mm at -0.9mm 0mm; pad 2 roundrect 1mm x 1.4mm at 0.9mm 0mm }
    }"#;
    const CSV: &str = "value,watts,footprint,mpn,lcsc,usd,basic\n\
        1k,100mW,0603,A-1K,C1,0.002,1\n1k,125mW,0805,B-1K,C2,0.004,1\n4.7k,100mW,0603,A-4K7,C3,100:0.002 1000:0.001,0\n";

    fn args(src: &str) -> Vec<Arg> {
        let mut d = Diags::default();
        let s = parse("i.nhl", &format!("x: T({src})"), &mut d);
        let StmtKind::Instance(i) = &s[0].kind else { panic!() };
        i.args.clone()
    }

    fn at() -> Span {
        Span { file: "i.nhl".into(), line: 1, col: 1, end_line: 1, end_col: 2 }
    }

    #[test]
    fn catalog_row_decides_everything_orderable() {
        let (t, d) = template(RES, &[("c.csv", CSV)]);
        assert!(d.0.is_empty(), "{:#?}", d.0);
        let r = t.resolve(&args("1k"), &at(), &BTreeMap::new()).unwrap();
        assert_eq!((r.source.mpn.as_str(), r.footprint, r.source.basic), ("A-1K", 0, true));
        assert_eq!(r.elements[0].params["ohms"], 1000.0);
        assert_eq!(r.value.unwrap().to_string(), "1kΩ");
        // A stronger requirement moves to the bigger, dearer part.
        let r = t.resolve(&args("1k, watts: 120mW"), &at(), &BTreeMap::new()).unwrap();
        assert_eq!((r.source.mpn.as_str(), r.footprint), ("B-1K", 1));
        let min = BTreeMap::from([("watts".to_string(), 0.11)]);
        assert_eq!(t.resolve(&args("1k"), &at(), &min).unwrap().source.mpn, "B-1K");
        // What the user wrote is never overridden.
        assert_eq!(t.resolve(&args("1k, watts: 60mW"), &at(), &min).unwrap().source.mpn, "A-1K");
        assert_eq!(t.resolve(&args("4.7k"), &at(), &BTreeMap::new()).unwrap().source.price_usd.len(), 2);
    }

    #[test]
    fn unstocked_value_names_its_neighbours() {
        let (t, _) = template(RES, &[("c.csv", CSV)]);
        let e = t.resolve(&args("2k"), &at(), &BTreeMap::new()).unwrap_err();
        assert_eq!(e.code, "E032");
        assert_eq!(e.help.unwrap(), "the nearest stocked values are 1kΩ and 4.7kΩ");
        assert_eq!(t.resolve(&args("3V"), &at(), &BTreeMap::new()).unwrap_err().code, "E021");
        assert_eq!(t.resolve(&args("1k, wats: 1W"), &at(), &BTreeMap::new()).unwrap_err().code, "E031");
        assert_eq!(t.resolve(&args(""), &at(), &BTreeMap::new()).unwrap_err().code, "E031");
    }

    #[test]
    fn stimulus_becomes_a_binding() {
        let (t, d) = template(
            r#"part Key { class harness; pin 1 A passive; pin 2 B passive
               stimulus pressed 0 0..1 "finger on the key"
               model { switch s A B closed pressed ron 0.1 } }"#,
            &[],
        );
        assert!(d.0.is_empty(), "{:#?}", d.0);
        let r = t.resolve(&[], &at(), &BTreeMap::new()).unwrap();
        assert_eq!(r.elements[0].bind["closed"], "pressed");
        assert_eq!(r.elements[0].params["roff"], 1e9);
    }

    #[test]
    fn dual_row_numbering_goes_round() {
        let (t, d) = template(
            r#"part U { pin 1 A passive; pin 2 B passive; pin 3 C passive; pin 4 D passive
               footprint "so4" { dual 4 pitch 1mm span 5mm pad 1mm x 0.5mm } }"#,
            &[],
        );
        assert!(d.0.is_empty(), "{:#?}", d.0);
        let p: Vec<(f64, f64)> = t.def.footprints[0].pads.iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(p, [(-2.5, 0.5), (-2.5, -0.5), (2.5, -0.5), (2.5, 0.5)]);
    }

    #[test]
    fn pads_and_pins_must_match() {
        let (_, d) = template(
            r#"part U { pin 1 A passive; pin 3 B passive supply VX
               footprint "f" { pad 1 rect 1mm x 1mm at 0mm 0mm; pad 2 rect 1mm x 1mm at 2mm 0mm } }"#,
            &[],
        );
        let m: Vec<&str> = d.0.iter().map(|d| d.message.as_str()).collect();
        assert!(m.iter().any(|m| m.contains("no pad 3 for pin B")), "{m:?}");
        assert!(m.iter().any(|m| m.contains("pad 2 of footprint f belongs to no pin")), "{m:?}");
        assert!(m.iter().any(|m| m.contains("unknown supply VX")), "{m:?}");
    }
}
