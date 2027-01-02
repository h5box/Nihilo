//! `part` blocks: from syntax to [`PartDef`] plus the templates that turn
//! instance arguments into a concrete orderable component.

use crate::family::Family;
use crate::inspect::RowInfo;
use crate::lands::PAD_SHAPES;
use crate::parser::{Arg, Node as Syntax, Stmt, StmtKind, Value, Word};
use crate::prices::Prices;
use crate::read::{Args, Words, closest, each_node, interface, listed, lookup, mm, once, quantity, unit_ok, unknown, wrong};
use crate::registry::{Package, Registry};
use nihilo_ir::*;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct PartTemplate {
    pub def: PartDef,
    pub params: Vec<Param>,
    pub catalog: Catalog,
    pub elements: Vec<ElementTemplate>,
    pub source: Sourcing,
    /// The definition for each row of the catalog, if it names columns; `def` is then that of
    /// the first row, or of the one that was picked.
    pub variants: Rc<Vec<PartDef>>,
    /// The columns that it names.
    pub differ_in: Rc<BTreeSet<String>>,
    /// The stimuli that begin with the value of a parameter, and its name.
    pub starts: Vec<(usize, String)>,
    /// What a solid must look like where the part sits, see `solid.rs`.
    pub mount: Option<Vec<Stmt>>,
    /// Of what has none in its package.
    pub prices: Arc<Prices>,
    /// There are complaints about its definition: what uses it adds none.
    pub broken: bool,
}

pub type Row = BTreeMap<String, ParamValue>;

/// Orderable versions of a part, one per row of a CSV file.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    pub file: String,
    pub columns: Vec<String>,
    pub rows: Vec<Row>,
    /// Line of each row in the file.
    pub lines: Vec<usize>,
}

/// Columns that hold names. `0805` is one, not eight hundred and five. An
/// instance may ask for the first four: `Cap(100nF, footprint: "0805")`.
pub const NAMES: &[&str] = &["footprint", "maker", "mpn", "lcsc", "supplier", "datasheet", "as_of", "lifecycle"];
/// Columns that say how to order a row, whatever the part is, see [`row_source`].
pub const ORDERING: &[&str] = &["mpn", "maker", "lcsc", "supplier", "usd", "basic", "footprint", "lifecycle", "datasheet", "as_of", "cpl"];
const SELECTABLE: &[&str] = &["footprint", "maker", "mpn", "lcsc"];

#[derive(Clone, Debug, PartialEq)]
pub enum ParamValue {
    Num(Quantity),
    Text(String),
}

impl std::fmt::Display for ParamValue {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            ParamValue::Num(q) => write!(f, "{q}"),
            ParamValue::Text(t) => write!(f, "{t}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    /// `None` for a text parameter.
    pub unit: Option<Unit>,
    /// A catalog row satisfies this parameter by being at least as large.
    pub at_least: bool,
    pub default: Option<ParamValue>,
    /// What it does, for `nihilo explain`; empty if the package does not say.
    pub brief: String,
}

#[derive(Clone, Debug)]
pub struct ElementTemplate {
    pub name: String,
    pub kind: ElementKind,
    pub nodes: Vec<Node>,
    pub params: Vec<(String, Expr, Span)>,
    /// The parameter without which it is not in the circuit.
    pub only: Option<(String, Span)>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum Expr {
    Number(f64),
    /// Instance parameter, catalog column or stimulus.
    Name(String),
}

/// Whether somebody asks for a part by a number in this unit: for a resistor by its ohms and
/// for a terminal by its speed, but for no sensor by the share of light that its window lets in.
fn tells_parts_apart(unit: Unit) -> bool {
    use Unit::*;
    matches!(unit, Ohm | Farad | Henry | Volt | Ampere | Watt | Hertz | Baud)
}

fn is_called_by_value(class: PartClass) -> bool {
    matches!(class, PartClass::Resistor | PartClass::Capacitor | PartClass::Inductor | PartClass::Crystal)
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
    /// Which row of the catalog it is.
    pub row: Option<usize>,
}

/// Those of which a part has one.
const PART_ONCE: &[&str] = &[
    "brief",
    "class",
    "off-board",
    "plug",
    "mass",
    "forgets",
    "catalog",
    "source",
    "rating",
    "model",
    "behavior",
    "mcu",
    "body",
    "through",
    "mount",
    "lens",
    "screen",
];

const PART_WORDS: &[&str] = &[
    "brief",
    "class",
    "off-board",
    "plug",
    "mass",
    "forgets",
    "assumes",
    "param",
    "catalog",
    "source",
    "accessory",
    "mate",
    "mount",
    "cell",
    "pin",
    "port",
    "function",
    "need",
    "rating",
    "stimulus",
    "model",
    "behavior",
    "mcu",
    "footprint",
    "body",
    "opening",
    "lens",
    "screen",
    "through",
    "driver",
    "fails",
    "tells",
];

/// The files that a part may name.
pub struct PackageFiles<'a> {
    pub own: &'a Package,
    pub registry: &'a Registry,
    /// Packages that lend it theirs.
    pub uses: &'a [String],
    /// Footprints that stand beside the parts of each package, by name.
    pub footprints: &'a BTreeMap<String, BTreeMap<String, Footprint>>,
}

impl PackageFiles<'_> {
    /// A driver or a model, also `"switch/ts1187a/button.c"` of a package that is used.
    fn lent(&self, file: &str, arg: &Arg) -> Result<(&Package, String), Diag> {
        if self.own.files.contains_key(file) {
            return Ok((self.own, file.into()));
        }
        match self.registry.file(&self.own.path, file) {
            Some((of, name)) if self.uses.contains(&of.path) => Ok((of, name.into())),
            Some((of, _)) => {
                Err(missing_file(file, arg, self.own).help(format!("to take it from there, write `use {}` above the part", of.path)))
            }
            None => Err(missing_file(file, arg, self.own)),
        }
    }

    /// A model with what it includes. A package it takes something from has to be used,
    /// or the lock file would not know it.
    fn model_text(&self, of: &Package, file: &str, arg: &Arg) -> Result<String, Diag> {
        let mut text = String::new();
        for (from, name) in self.registry.with_includes(of, file) {
            if ![&of.path, &self.own.path].contains(&&from.path) && !self.uses.contains(&from.path) {
                let d = Diag::error("E010", format!("{file} includes {name} of package {}, which is not used here", from.path));
                return Err(d.at(&arg.span).help(format!("write `use {}` above the part", from.path)));
            }
            text += from.text(&name).unwrap_or_default();
        }
        Ok(text)
    }

    /// A footprint that several parts share, of the package itself or of one that it uses.
    fn shared(&self, name: &str, arg: &Arg) -> Result<Footprint, Diag> {
        let mut places: Vec<&str> = vec![&self.own.path];
        places.extend(self.uses.iter().map(String::as_str).filter(|p| *p != self.own.path));
        let of = |p: &&str| self.footprints.get(*p);
        let found: Vec<(&str, &Footprint)> = places.iter().filter_map(|p| Some((*p, of(p)?.get(name)?))).collect();
        match found[..] {
            [(_, one)] => return Ok(one.clone()),
            [(a, _), (b, _), ..] => {
                let place = |p: &str| if p.is_empty() { "this project".to_string() } else { p.to_string() };
                return Err(Diag::error("E041", format!("footprint \"{name}\" is defined in {} and in {}", place(a), place(b)))
                    .at(&arg.span)
                    .help("use only one of the two packages here, or draw it in a block of its own"));
            }
            [] => {}
        }
        let d = Diag::error("E040", format!("there is no footprint \"{name}\" to share")).at(&arg.span);
        let names = places.iter().filter_map(of).flat_map(|f| f.keys().map(String::as_str));
        Err(d.help(match closest(name, names) {
            Some(c) => format!("did you mean \"{c}\"?"),
            None => "draw it in a block `{ .. }` here, or `use` the package that has it".into(),
        }))
    }
}

pub fn part_template(name: &Word, block: &[Stmt], files: &PackageFiles, version: &str, diags: &mut Diags) -> PartTemplate {
    let table = block.iter().find_map(|s| match &s.kind {
        StmtKind::Node(n) if n.head.text == "catalog" => {
            let file = n.args.first()?.str()?;
            catalog(file, files.own.text(file)?).ok()
        }
        _ => None,
    });
    let Some(family) = table.and_then(|t| Family::new(block, t)) else {
        return read_part(name, block, files, version, None, diags);
    };
    let read = |row: Option<usize>| {
        let mut own = Diags::default();
        let filled = family.of_row(row.map(|i| &family.catalog.rows[i]), &mut own);
        let as_one = OfFamily { family: &family, only_def: row != Some(0) && row.is_some() };
        let t = read_part(name, &filled, files, version, Some(as_one), &mut own);
        (t, own.0)
    };
    let rows = family.catalog.rows.len();
    if rows == 0 {
        let (t, said) = read(None);
        diags.0.extend(said);
        return t;
    }
    let mut all: Vec<(PartTemplate, Vec<Diag>)> = (0..rows).map(|i| read(Some(i))).collect();
    // What is wrong with every row is wrong with the definition, and is said once.
    let (file, lines) = (&family.catalog.file, &family.catalog.lines);
    let common = |d: &Diag, all: &[(PartTemplate, Vec<Diag>)]| rows > 1 && all.iter().all(|(_, said)| said.contains(d));
    for (i, (_, said)) in all.iter().enumerate() {
        for d in said {
            match common(d, &all) {
                true if i > 0 => {}
                true => diags.push(d.clone()),
                false => diags.push(Diag { message: format!("{file}, line {}: {}", lines[i], d.message), ..d.clone() }),
            }
        }
    }
    let broken = all.iter().any(|(t, _)| t.broken);
    let variants: Vec<PartDef> = all.iter().map(|(t, _)| t.def.clone()).collect();
    PartTemplate { variants: Rc::new(variants), differ_in: Rc::new(family.used), broken, ..all.swap_remove(0).0 }
}

/// One row of a family.
struct OfFamily<'a> {
    family: &'a Family<'a>,
    /// The catalog has been looked at with another row.
    only_def: bool,
}

fn read_part(name: &Word, block: &[Stmt], files: &PackageFiles, version: &str, row: Option<OfFamily>, diags: &mut Diags) -> PartTemplate {
    let pkg = files.own;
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
            params: Vec::new(),
            behavior: None,
            through: None,
            drivers: Vec::new(),
            accessories: Vec::new(),
            mates: Vec::new(),
            off_board: false,
            plug: None,
            plug_pins: Vec::new(),
            plug_varies: None,
            analog: Vec::new(),
            mass_g: None,
            forgets: None,
            assumes: Vec::new(),
            fails: Vec::new(),
            tells_temperature: false,
            lens: None,
            screen: None,
            span: Some(name.span.clone()),
        },
        params: Vec::new(),
        catalog: Catalog::default(),
        elements: Vec::new(),
        source: Sourcing::default(),
        variants: Rc::default(),
        differ_in: Rc::default(),
        starts: Vec::new(),
        mount: None,
        prices: files.registry.prices.clone(),
        broken: false,
    };
    let before = diags.0.len();
    let mut cells: BTreeMap<String, PinDef> = BTreeMap::new();
    let mut mcu: Option<McuInfo> = None;
    let mut catalog_at: Option<Span> = None;
    let mut program = String::new();

    once(block, PART_ONCE, diags);
    // Cells first, then pins, so that everything may be used before it is
    // declared.
    let of = |word: &str| {
        let head = |s: &&Stmt| matches!(&s.kind, StmtKind::Node(n) if n.head.text == word);
        block.iter().filter(head).cloned().collect::<Vec<Stmt>>()
    };
    let pins: Vec<Stmt> = [of("cell"), of("pin")].concat();
    let others: Vec<Stmt> = block.iter().filter(|s| !pins.iter().any(|p| p.span == s.span)).cloned().collect();

    let mut pins_at = Vec::new();
    each_node(&pins, "a part", PART_WORDS, diags, |n, at, _| {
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
            pins_at.push(at.clone());
        }
        Ok(true)
    });

    // Whatever names a pin that could not be read would complain about it once more.
    let all_pins = diags.0[before..].iter().all(|d| !d.is_error());
    let pins_done = diags.0.len();

    each_node(&others, "a part", PART_WORDS, diags, |n, _, diags| {
        let mut a = Args::new(n);
        let def = &mut t.def;
        match n.head.text.as_str() {
            "brief" => def.brief = a.string("a description")?.into(),
            "class" => def.class = a.one_of("a part class", CLASSES)?,
            "param" => {
                let p = param(&mut a)?;
                if t.params.iter().any(|x| x.name == p.name) {
                    return Err(Diag::error("E041", format!("`param {}` is given twice", p.name)).at(&n.args[0].span));
                }
                def.params.push(p.name.clone());
                t.params.push(p);
            }
            "catalog" => {
                let arg = a.next("a CSV file name")?;
                let file = arg.str().ok_or_else(|| wrong(arg, "a CSV file name in quotes"))?;
                let text = pkg.text(file).ok_or_else(|| missing_file(file, arg, pkg))?;
                t.catalog = match &row {
                    Some(f) if f.only_def => Catalog { columns: f.family.catalog.columns.clone(), ..Catalog::default() },
                    _ => catalog(file, text).map_err(|e| Diag::error("E023", format!("{file}: {e}")).at(&arg.span))?,
                };
                catalog_at = Some(arg.span.clone());
            }
            "source" => {
                once(n.block.as_deref().unwrap_or(&[]), SOURCE_ONCE, diags);
                each_node(n.block.as_deref().unwrap_or(&[]), "`source`", SOURCE_WORDS, diags, |n, _, _| source_statement(n, &mut t.source))
            }
            // accessory 2 "pin header 1x4" { mpn ".."; price 0.02USD }
            "accessory" => {
                let count = if a.peek().and_then(Arg::num).is_some() { a.some("a number of pieces")? } else { 1 };
                let brief = a.string("what to buy with it")?.into();
                let mut source = Sourcing::default();
                once(n.block.as_deref().unwrap_or(&[]), SOURCE_ONCE, diags);
                each_node(n.block.as_deref().unwrap_or(&[]), "`accessory`", SOURCE_WORDS, diags, |n, _, _| {
                    source_statement(n, &mut source)
                });
                def.accessories.push(Accessory { count, brief, source });
            }
            // mate "housing XHP-3" { .. }, mate each "contact SXH-001T-P0.6" { .. }
            "mate" => {
                let each = a.eat("each");
                let brief = a.string("what to buy for the end of a cable")?.into();
                let mut source = Sourcing::default();
                once(n.block.as_deref().unwrap_or(&[]), SOURCE_ONCE, diags);
                each_node(n.block.as_deref().unwrap_or(&[]), "`mate`", SOURCE_WORDS, diags, |n, _, _| source_statement(n, &mut source));
                def.mates.push(Mate { each, brief, source });
            }
            "port" => def.ports.push(port(n, &mut a, def, diags)?),
            "function" => {
                let f = function(n, &mut a, def, diags)?;
                if def.functions.iter().any(|x| x.interface == f.interface) {
                    return Err(Diag::error("E041", format!("`function {}` is given twice", f.interface.name()))
                        .at(&n.head.span)
                        .help("put all its `map` lines into one block"));
                }
                def.functions.push(f);
                return Ok(true);
            }
            "need" => {
                let need = need(&mut a, def, &t.params)?;
                def.needs.push(need);
            }
            "rating" => {
                once(n.block.as_deref().unwrap_or(&[]), RATING_WORDS, diags);
                each_node(n.block.as_deref().unwrap_or(&[]), "`rating`", RATING_WORDS, diags, |n, _, _| rating(n, &mut def.ratings))
            }
            "stimulus" => {
                let name = a.word("a stimulus name")?.to_string();
                let arg = a.next("a default value")?;
                let param = t.params.iter().find(|p| arg.word() == Some(&p.name));
                let default = match param.map(|p| &p.default) {
                    Some(Some(ParamValue::Num(q))) => Some(*q),
                    Some(_) => return Err(wrong(arg, "a parameter with a number of its own, which counts where none is given")),
                    None => arg.num(),
                };
                let default = default.ok_or_else(|| wrong(arg, "a value to begin with, or a parameter that stands above it"))?;
                t.starts.extend(param.map(|p| (def.stimuli.len(), p.name.clone())));
                let lacks = |what: &str| {
                    let help = "for example `stimulus lux 0 0..65535 \"light on it\"`: scenarios, attacks and the test of finished boards go by it";
                    Diag::error("E022", format!("stimulus {name} needs {what}")).at(&n.head.span).help(help)
                };
                let all = match a.peek().map(|x| &x.value) {
                    Some(Value::Range(..)) => a.range(default.unit)?,
                    _ => return Err(lacks("the range it may have")),
                };
                if !all.contains(default.value) {
                    return Err(wrong(arg, &format!("a value within {}", all.show(default.unit))));
                }
                let bench = if a.eat("bench") {
                    let arg = a.next("a range")?;
                    let own = crate::read::range(arg, default.unit)?;
                    if !(own.min.is_finite() && own.max.is_finite() && all.contains(own.min) && all.contains(own.max)) {
                        let what =
                            format!("`bench` names what there is where finished boards are tested, within {}", all.show(default.unit));
                        return Err(Diag::error("E021", what).at(&arg.span).help("for example `bench 100..1000` for the light on a table"));
                    }
                    Some(own)
                } else {
                    None
                };
                let passing = a.eat("passing");
                if passing && !(def.class == PartClass::Harness || def.class == PartClass::Battery && def.off_board) {
                    let text = "only what is done to a part of the harness or to an `off-board` battery can be `passing`: a device has to \
                                live with its own parts";
                    return Err(Diag::error("E021", text).at(&n.head.span).help("say `class harness` before it, or leave the word out"));
                }
                let instrument = a.eat("instrument");
                let differs = a.eat("differs");
                if differs && (passing || instrument) {
                    return Err(Diag::error(
                        "E021",
                        "what `differs` from piece to piece is neither done to the part now and then nor told to it",
                    )
                    .at(&n.head.span)
                    .help("leave one of the two words out"));
                }
                let aside = a.eat("aside");
                if instrument && def.class != PartClass::Harness && !(def.off_board && aside) {
                    let text =
                        "`instrument` is for what an instrument of the harness is told: the attacks leave it as the scenarios have it";
                    let help = "say `class harness` before it, or `instrument aside` of an `off-board` part that a test finds in some state, or leave the word out";
                    return Err(Diag::error("E021", text).at(&n.head.span).help(help));
                }
                if a.peek().is_none() {
                    return Err(lacks("words that say what it means"));
                }
                let brief = a.string("a description")?.into();
                let ask = if a.eat("ask") {
                    let what = a.string("what to measure, in English")?.to_string();
                    let what_zh = a.string("the same in Chinese")?.to_string();
                    let Some(arg) = a.peek().filter(|_| a.eat("within")) else {
                        let text = "`ask` does not say how far off the answer may be";
                        return Err(Diag::error("E021", text)
                            .at(&n.head.span)
                            .help("for example `ask \"light on the bench\" \"台面照度\" within 50`"));
                    };
                    let within = a.next("how far off the answer may be").and_then(|x| crate::read::quantity(x, default.unit))?;
                    if within < 0.0 {
                        return Err(wrong(arg, "no less than 0"));
                    }
                    Some(Ask { what, what_zh, within })
                } else {
                    None
                };
                let hand = if a.eat("hand") {
                    let does = a.string("what a person does, in English")?.to_string();
                    let does_zh = a.string("the same in Chinese")?.to_string();
                    Some(Hand { does, does_zh })
                } else {
                    None
                };
                def.stimuli.push(StimulusDef {
                    name,
                    default,
                    range: Some(all),
                    bench,
                    passing,
                    differs,
                    instrument,
                    aside,
                    brief,
                    ask,
                    hand,
                });
            }
            "off-board" => def.off_board = true,
            "plug" => {
                def.plug = Some(a.string("the number of the housing in quotes, like \"PHR-2\"")?.to_string());
                def.plug_pins.clear();
                def.plug_varies = None;
                while a.peek().is_some() {
                    if a.eat("varies") {
                        def.plug_varies = Some(a.string("in quotes, who fits the plug the other way round")?.to_string());
                        break;
                    }
                    let pin = if a.eat("empty") { None } else { Some(pin_arg(a.next("the pin at the next contact")?, &def.pins)?) };
                    def.plug_pins.push(pin);
                }
            }
            "mass" => def.mass_g = Some(a.positive(Unit::Gram)?),
            "forgets" => def.forgets = Some(a.string("in quotes, what it no longer knows after its supply was gone")?.to_string()),
            "assumes" => def.assumes.push(a.string("in quotes, what its model leaves out or which number is an estimate")?.to_string()),
            "model" => {
                for s in n.block.iter().flatten() {
                    let StmtKind::Node(e) = &s.kind else {
                        return Err(Diag::error("E020", "expected a circuit element").at(&s.span));
                    };
                    let e = element(e, def)?;
                    if matches!(e.kind, ElementKind::Switch | ElementKind::Opamp | ElementKind::Sense) {
                        let pins = e.nodes.iter().filter_map(|n| if let Node::Pin(p) = n { Some(*p) } else { None });
                        def.analog.extend(pins);
                    }
                    t.elements.push(e);
                }
            }
            "behavior" => {
                let arg = a.next("a C file name")?;
                let file = arg.str().ok_or_else(|| wrong(arg, "a C file name in quotes"))?;
                let (of, name) = files.lent(file, arg)?;
                if of.text(&name).is_none() {
                    return Err(missing_file(file, arg, pkg));
                }
                program = files.model_text(of, &name, arg)?;
                if program.contains(FIRMWARE) {
                    return Err(no_model(file, of, arg));
                }
                def.behavior = Some(behavior(n, file, &program, def)?);
            }
            "mcu" => mcu = Some(mcu_info(n, files, diags)),
            "mount" => {
                let block = n.block.as_deref().unwrap_or(&[]);
                crate::solid::mount(&def.name, block, diags);
                t.mount = Some(block.to_vec());
            }
            "footprint" => {
                let arg = a.first("a footprint name in quotes")?;
                let name = a.string("a footprint name in quotes")?;
                def.footprints.push(match &n.block {
                    Some(block) => footprint(name.into(), block, diags),
                    None => files.shared(name, arg)?,
                });
            }
            "body" => {
                let openings = std::mem::take(&mut def.body.openings);
                def.body = Body { openings, ..body(&mut a)? };
            }
            "opening" => def.body.openings.push(opening(&mut a)?),
            "lens" => def.lens = crate::lens::lens(n, diags),
            "screen" => def.screen = Some(crate::lens::pixels(&mut a)?),
            "through" => {
                let left = pin_arg(a.next("the left pin")?, &def.pins)?;
                let right = pin_arg(a.next("the right pin")?, &def.pins)?;
                def.through = Some((left, right));
            }
            "driver" => {
                def.drivers.extend(drivers(&mut a, files)?);
            }
            // Both look at elements, stimuli and the model, which may stand below them.
            "fails" | "tells" => return Ok(true),
            _ => return Ok(false),
        }
        a.done()?;
        Ok(true)
    });
    if !diags.0[before..].iter().any(Diag::is_error) {
        let of_failure = [of("fails"), of("tells")].concat();
        each_node(&of_failure, "a part", PART_WORDS, diags, |n, _, _| {
            if n.head.text == "tells" {
                crate::safety::tells(n, names(&program, "nh_tell"))?;
                t.def.tells_temperature = true;
                return Ok(true);
            }
            for f in crate::safety::failures(n, &t.def, &t.elements)? {
                if t.def.fails.iter().any(|g| (&g.of, g.mode) == (&f.of, f.mode)) {
                    return Err(Diag::error("E041", format!("`{}` of {} is given twice", f.mode.name(), f.of)).at(&n.head.span));
                }
                t.def.fails.push(f);
            }
            Ok(true)
        });
        // `safety` knows a chip with a thermal resistance anyway, and one that tells how warm its die is heats nothing on purpose.
        if !crate::safety::tells_warmth(&t.def) && names(&program, "NH_TEMPERATURE") {
            let text = format!("the model of {} tells how warm it is, but its package does not say so: nobody hears it", t.def.name);
            let help =
                "write `tells temperature`; without it `safety` cannot ask for it, and `redteam` never tells that the part gets warm";
            diags.push(Diag::warning("E022", text).about(&t.def.name).at_opt(of("behavior").first().map(|n| &n.span)).help(help));
        }
    }

    // A role that takes `any` pin has none so far.
    let outputs = t.def.functions.iter().find(|f| f.interface == Interface::Output);
    let outputs: Vec<usize> = outputs.iter().flat_map(|f| &f.maps).flat_map(|m| m.pins.iter().flatten().copied()).collect();
    let anywhere = t.def.functions.iter_mut().flat_map(|f| &mut f.maps).flat_map(|m| &mut m.pins).filter(|p| p.is_empty());
    let asked = anywhere.map(|p| p.clone_from(&outputs)).count();
    if asked > 0 && outputs.is_empty() && !diags.0[before..].iter().any(Diag::is_error) {
        let text = "`any` means the pins that `function out` lists, and this part has none";
        diags.push(Diag::error("E022", text).at(&name.span).help("write `function out pin { map { pin PA0 PA1 .. } }`"));
    }

    if !all_pins {
        let late = diags.0.split_off(pins_done);
        diags.0.extend(late.into_iter().filter(|d| d.code != "E040"));
    }

    if let Some(info) = mcu {
        match &mut t.def.behavior {
            Some(b) => b.kind = BehaviorKind::Mcu(Box::new(info)),
            None => diags.push(Diag::error("E022", "`mcu` also needs a `behavior` with its peripheral model").at(&name.span)),
        }
    }
    if let Some(b) = &mut t.def.behavior {
        // Names put together by a macro cannot be read here, so then it may be any.
        let any = program.contains("ELEM_##");
        for e in &t.elements {
            let whole = any || names(&program, &format!("ELEMENT_{}", macro_name(&e.name)));
            let set = e.kind.params().iter().map(|(param, _)| *param);
            let set = set.filter(|param| whole || names(&program, &format!("ELEM_{}", macro_name(&format!("{}_{param}", e.name)))));
            b.tunes.extend(set.map(|param| format!("{}.{param}", e.name)));
        }
    }
    if of("class").is_empty() {
        let help = format!("the checks and the parts list go by it: `class` and one of {}", listed(CLASSES));
        diags.push(Diag::error("E022", format!("part {} has no class", name.text)).at(&name.span).help(help));
    }
    let wrong = |diags: &Diags| diags.0[before..].iter().any(Diag::is_error);
    if !wrong(diags) {
        finish(&mut t, name, &pins_at, diags);
        if let Some(at) = catalog_at {
            match &row {
                Some(f) if f.only_def => {}
                Some(f) => t.check_catalog(&at, &program, &f.family.used, diags),
                None => t.check_catalog(&at, &program, &BTreeSet::new(), diags),
            }
        }
    }
    if t.catalog.rows.is_empty() {
        t.prices.fill(&mut t.source);
    }
    let beside = t.def.accessories.iter_mut().map(|a| &mut a.source).chain(t.def.mates.iter_mut().map(|m| &mut m.source));
    beside.for_each(|s| t.prices.fill(s));
    t.broken = wrong(diags);
    t
}

/// `driver "a.h" "a.c"`, of a part or of a package.
pub fn drivers(a: &mut Args, files: &PackageFiles) -> Result<Vec<String>, Diag> {
    let mut named = Vec::new();
    loop {
        let arg = a.next("a file name in quotes")?;
        let file = arg.str().ok_or_else(|| wrong(arg, "a file name in quotes"))?;
        files.lent(file, arg)?;
        named.push(file.into());
        if a.peek().is_none() {
            return Ok(named);
        }
    }
}

fn missing_file(file: &str, arg: &Arg, pkg: &Package) -> Diag {
    let who = if pkg.path.is_empty() { "a part outside a package".into() } else { format!("package {}", pkg.path) };
    Diag::error("E023", format!("{who} has no file `{file}`")).at(&arg.span)
}

/// What drivers for firmware include, and no model does.
const FIRMWARE: &str = "#include \"hal.h\"";

/// A driver where a model belongs. Most often the model lies beside it.
fn no_model(file: &str, of: &Package, arg: &Arg) -> Diag {
    let model = |name: &&String| name.ends_with(".c") && of.text(name).is_some_and(|text| text.contains("nh_model"));
    let models: Vec<String> = of
        .files
        .keys()
        .filter(model)
        .map(|name| match file.rsplit_once('/') {
            Some((at, _)) => format!("`{at}/{}`", name.rsplit('/').next().unwrap_or(name)),
            None => format!("`{name}`"),
        })
        .collect();
    let help = match models.is_empty() {
        true => "a model includes `nh_model.h` and defines a `const nh_model`; what firmware calls belongs behind `driver`".into(),
        false => format!("what firmware calls belongs behind `driver`; beside it lies the model {}", models.join(" or ")),
    };
    Diag::error("E023", format!("`{file}` is a driver for firmware and no model of a part: it includes `hal.h`")).at(&arg.span).help(help)
}

/// Cross-field sanity: things that would otherwise surface as wrong hardware.
fn finish(t: &mut PartTemplate, name: &Word, pins_at: &[Span], diags: &mut Diags) {
    for (p, at) in t.def.pins.iter().zip(pins_at) {
        if let Some(per) = p.per.as_ref().filter(|per| !t.params.iter().any(|x| x.name == **per && x.unit == Some(Unit::One))) {
            let text = format!("pin {} works at so much `per {per}`, and the part has no parameter {per} that is a number", p.name);
            diags.push(Diag::error("E022", text).at(at).help(format!("`param {per} number 4` in the part")));
        }
    }
    let def = &mut t.def;
    if let Some(p) = def.pins.iter().find(|p| p.inside && def.class != PartClass::Connector) {
        let text = format!("pin {} is said to end inside a connector, and {} is none", p.name, def.name);
        diags.push(Diag::error("E022", text).at(&name.span).help("leave out `inside`, or say `class connector`"));
    }
    if def.screen.is_some() && def.class != PartClass::Display {
        let text = format!("{} has a `screen` and is no display", def.name);
        diags.push(Diag::error("E022", text).at(&name.span).help("say `class display`; what a camera takes stands in its `lens`"));
    }
    // A network in the air is there without a wire, and a bracket stands in its holes.
    let stands =
        !def.footprints.is_empty() && def.footprints.iter().all(|f| !f.pads.is_empty() && f.pads.iter().all(|p| p.kind == PadKind::Npth));
    // A camera on its cable is known by what it sees.
    let sees = def.off_board && def.lens.is_some();
    if def.pins.is_empty() && !stands && !sees && !(def.is_virtual() && def.behavior.is_some()) {
        let text = format!("part {} has no pins", def.name);
        let help = "a part without any stands in holes of the board, `hole 3.2mm at 0mm 0mm` in its footprint";
        diags.push(Diag::error("E022", text).at(&name.span).help(help));
    }
    let mut complain = |code: &str, m: String, span: Option<&Span>| diags.push(Diag::error(code, m).at(span.unwrap_or(&name.span)));
    for (i, p) in def.pins.iter().enumerate() {
        let earlier = &def.pins[..i];
        if earlier.iter().any(|q| q.name == p.name) {
            complain("E041", format!("pin {} is defined twice", p.name), None);
        } else if let Some((q, pad)) = earlier.iter().find_map(|q| Some((q, q.pads.iter().find(|x| p.pads.contains(x))?))) {
            complain("E041", format!("pad {pad} belongs to {} and to {}", q.name, p.name), None);
        }
        if let Some((by, _)) = &p.off_while
            && !def.pins.iter().any(|q| q.name == *by)
        {
            complain("E022", format!("pin {} goes off with the unknown pin {by}", p.name), None);
        }
        if let Some(own) = &p.against
            && !def.pins.iter().any(|q| q.name == *own && q.kind == PinKind::Ground)
        {
            complain("E022", format!("pin {} counts from {own}, which is no ground pin of this part", p.name), None);
        }
        match &p.supply {
            Some(s) if !def.pins.iter().any(|q| q.name == *s) => {
                complain("E022", format!("pin {} names the unknown supply {s}", p.name), None);
            }
            Some(_) => {}
            // The defaults are fractions of the supply.
            None => {
                let fixed = |t: Option<Threshold>| t.is_some_and(|t| t.ratio == 0.0);
                if def.listens(i) && !(fixed(p.vih) && fixed(p.vil)) {
                    complain("E022", format!("pin {} needs a `supply`, or `vih` and `vil` in volts", p.name), None);
                }
            }
        }
    }
    for (i, p) in def.pins.iter().enumerate().filter(|(_, p)| p.kind.has_input()) {
        let or = |t: Option<Threshold>, ratio| t.unwrap_or(Threshold { ratio, offset: 0.0 });
        let (high, low) = (or(p.vih, 0.7), or(p.vil, 0.3));
        let supply = p.supply.as_ref().and_then(|s| def.pins.iter().find(|q| q.name == *s)?.operating);
        // Straight lines over the supply: if they cross within what it may be, one end shows it.
        let ends = supply.map_or([1.0, 5.0], |r| [r.min, r.max]);
        if let Some(v) = ends.into_iter().filter(|v| v.is_finite()).find(|v| high.at(*v) < low.at(*v) - 1e-9) {
            let volts = |t: Threshold| format_si(t.at(v), Unit::Volt);
            let supply = p.supply.as_ref().map_or(String::new(), |s| format!(" with {} at {s}", format_si(v, Unit::Volt)));
            let text = format!("pin {} takes {} for high and {} for low{supply}, the wrong way round", p.name, volts(high), volts(low));
            let given = if p.vih.is_some() && p.vil.is_some() { "" } else { "; one that is not given is 0.7 or 0.3 of the supply" };
            let help = format!("`vih` is the lowest voltage that counts as high, `vil` the highest that counts as low{given}");
            diags.push(Diag::error("E021", text).at(&pins_at[i]).help(help));
        }
    }
    let mut complain = |code: &str, m: String, span: Option<&Span>| diags.push(Diag::error(code, m).at(span.unwrap_or(&name.span)));
    let twice = |what: &str, names: Vec<&str>| {
        let second = names.iter().enumerate().find(|(i, name)| names[..*i].contains(name));
        second.map(|(_, name)| format!("{what} {name} is defined twice"))
    };
    let all = [
        twice("port", def.ports.iter().map(|p| p.name.as_str()).collect()),
        twice("stimulus", def.stimuli.iter().map(|s| s.name.as_str()).collect()),
        twice("footprint", def.footprints.iter().map(|f| f.name.as_str()).collect()),
        twice("the element", t.elements.iter().map(|e| e.name.as_str()).collect()),
    ];
    for text in all.into_iter().flatten() {
        complain("E041", text, None);
    }
    for need in &def.needs {
        if let Need::PullUp { pin, .. } = need
            && def.pins[*pin].supply.is_none()
        {
            complain("E022", format!("pin {} needs a `supply` to be pulled up to", def.pins[*pin].name), None);
        }
    }
    // A node inside the part joins at least two things. With one it is a pin
    // name spelt wrong.
    for e in t.elements.iter().filter(|e| e.kind == ElementKind::Battery) {
        let says = |pin: usize| def.pins[pin].kind == PinKind::PowerOut;
        let (why, at) = match e.nodes.first() {
            Some(Node::Pin(pin)) if !says(*pin) => (format!("its plus is at `{}`, which is no `power-out`", def.pins[*pin].name), *pin),
            // Something of the part lies between.
            Some(Node::Internal(_)) if !(0..def.pins.len()).any(says) => ("no pin of the part is `power-out`".to_string(), 0),
            _ => continue,
        };
        let help = "say `power-out` at the pin on which the battery stands: otherwise nobody knows that it feeds the device, and no \
                    attack takes it away";
        let text = format!("nothing tells that the battery `{}` feeds the device: {why}", e.name);
        diags.push(Diag::error("E021", text).at(pins_at.get(at).unwrap_or(&name.span)).help(help));
    }
    let ends = || t.elements.iter().flat_map(|e| e.nodes.iter().map(move |n| (e, n)));
    for (e, n) in ends() {
        if let Node::Internal(n) = n
            && ends().filter(|(_, m)| matches!(m, Node::Internal(m) if m == n)).count() == 1
        {
            let d = Diag::error("E040", format!("there is no pin `{n}`, and nothing else meets {} there", e.name)).at(&e.span);
            diags.push(match closest(n, def.pins.iter().map(|p| p.name.as_str())) {
                Some(c) => d.help(format!("did you mean `{c}`?")),
                None => d,
            });
        }
    }
    if def.is_virtual() {
        return;
    }
    let mut complain = |m: String| diags.push(Diag::error("E022", m).at(&name.span));
    if def.off_board {
        if !def.footprints.is_empty() {
            complain(format!("part {} is off-board, so it has no footprint", def.name));
        }
        if t.source.supplier.is_none() && !t.catalog.columns.iter().any(|c| c == "supplier") {
            complain(format!("part {} is off-board, so its source needs the `supplier` that sells it", def.name));
        }
        if def.needs.iter().any(|n| matches!(n, Need::Decoupling { .. } | Need::Access { .. })) {
            complain(format!("part {} is off-board: nothing on the board can lie near it", def.name));
        }
        if !def.body.openings.is_empty() {
            complain(format!("part {} is off-board: the enclosure opens for what is on the board", def.name));
        }
        return;
    }
    if def.footprints.is_empty() {
        complain(format!("part {} has no footprint", def.name));
    }
    // What turns above or below a part is joined to it by nothing: its pin has no pad.
    let turns = |i: usize| def.ports.iter().any(|p| p.interface == Interface::Shaft && p.roles.iter().any(|r| r.1 == i));
    for fp in &def.footprints {
        for (i, p) in def.pins.iter().enumerate() {
            for pad in &p.pads {
                let there = fp.pads.iter().any(|x| x.num == *pad);
                if there && turns(i) {
                    complain(format!("pin {} is a shaft, which has no pad; footprint {} has one", p.name, fp.name));
                }
                if !there && !turns(i) {
                    complain(format!("footprint {} has no pad {pad} for pin {}", fp.name, p.name));
                }
            }
        }
        for pad in fp.pads.iter().filter(|p| !p.num.is_empty()) {
            if !def.pins.iter().any(|p| p.pads.contains(&pad.num)) {
                complain(format!("pad {} of footprint {} belongs to no pin", pad.num, fp.name));
            }
        }
        // Whether they fit under the board cannot be guessed from the drill.
        if fp.pads.iter().any(|p| p.kind == PadKind::Tht) && fp.body.as_ref().unwrap_or(&def.body).leads_mm <= 0.0 {
            complain(format!("footprint {} has plated holes; say how far the leads reach: `body .. leads 3mm`", fp.name));
        }
    }
    let in_rows = t.catalog.columns.iter().any(|c| c == "cpl");
    for (what, s) in std::iter::once(("it", &t.source)).chain(def.accessories.iter().map(|a| (a.brief.as_str(), &a.source))) {
        let on_line = (s.lcsc.is_some() || t.catalog.columns.iter().any(|c| c == "lcsc")) && !s.by_hand && what == "it";
        if on_line && s.cpl.is_none() && !in_rows {
            complain(format!(
                "{} is placed by machine, so its source needs `cpl`: how the assembler's drawing is turned against this footprint",
                def.name
            ));
        }
    }
    let openings = def.body.openings.clone();
    for fp in &mut def.footprints {
        if let Some(b) = &mut fp.body {
            if b.openings.is_empty() {
                b.openings = openings.clone();
            }
        }
        if fp.courtyard == RectMm::default() {
            fp.courtyard = around(fp, fp.body.as_ref().unwrap_or(&def.body), DesignRules::PART_GAP_MM / 2.0);
        }
        show_mark(fp);
    }
}

/// Nothing may hide the mark.
fn show_mark(fp: &mut Footprint) {
    if let Some((x, y)) = fp.pin1_mark {
        let (c, r) = (&mut fp.courtyard, PIN1_DOT_MM / 2.0);
        *c = RectMm { x0: c.x0.min(x - r), y0: c.y0.min(y - r), x1: c.x1.max(x + r), y1: c.y1.max(y + r) };
    }
}

/// Courtyards for a board whose rules ask for another `part-gap` than the usual one. Where a
/// package wants more than the usual room, for a nut or a finger, it keeps that.
pub fn keep_apart(def: &mut PartDef, gap_mm: f64) {
    const ROUNDING_MM: f64 = 1e-9;
    let (usual, asked) = (DesignRules::PART_GAP_MM / 2.0, gap_mm / 2.0);
    for fp in &mut def.footprints {
        let edge = around(fp, fp.body.as_ref().unwrap_or(&def.body), 0.0);
        let room = |is: f64| {
            if asked > usual {
                is.max(asked)
            } else if is <= usual + ROUNDING_MM {
                is.min(asked)
            } else {
                is
            }
        };
        let c = fp.courtyard;
        fp.courtyard = RectMm {
            x0: edge.x0 - room(edge.x0 - c.x0),
            y0: edge.y0 - room(edge.y0 - c.y0),
            x1: edge.x1 + room(c.x1 - edge.x1),
            y1: edge.y1 + room(c.y1 - edge.y1),
        };
        show_mark(fp);
    }
}

/// Pads and body with a margin. A body that stands on legs leaves room below.
fn around(fp: &Footprint, body: &Body, margin_mm: f64) -> RectMm {
    let mut r = RectMm { x0: f64::MAX, y0: f64::MAX, x1: f64::MIN, y1: f64::MIN };
    let mut cover = |x: f64, y: f64, w: f64, h: f64| {
        r.x0 = r.x0.min(x - w / 2.0 - margin_mm);
        r.y0 = r.y0.min(y - h / 2.0 - margin_mm);
        r.x1 = r.x1.max(x + w / 2.0 + margin_mm);
        r.y1 = r.y1.max(y + h / 2.0 + margin_mm);
    };
    let raised = body.offset_mm.2 >= STANDS_ON_LEGS_MM;
    if !raised || fp.pads.is_empty() {
        cover(body.offset_mm.0, body.offset_mm.1, body.size_mm.0, body.size_mm.1);
    }
    // The holes of a bracket lie far apart, and each takes its own room; between them there is some.
    let (holes, pads): (Vec<&Pad>, Vec<&Pad>) = fp.pads.iter().partition(|p| raised && p.kind == PadKind::Npth);
    for p in if pads.is_empty() { &holes[..holes.len().min(1)] } else { &pads[..] } {
        cover(p.x, p.y, p.w, p.h);
    }
    r
}

/// Gap between board and body from which on something may stand below.
const STANDS_ON_LEGS_MM: f64 = 0.5;

/// `body 1.6mm x 0.8mm x 0.45mm [at 0mm 0mm 0mm] [leads 3mm] [color "#202020"]`
/// `plug 13mm x 7.2mm at 0mm 0mm 1.6mm plugged 9.6mm`
fn opening(a: &mut Args) -> Result<Opening, Diag> {
    let kind = a.one_of("an opening kind", OPENINGS)?;
    let size_mm = a.size2()?;
    let at_mm = if a.eat("at") { (a.mm()?, a.mm()?, a.mm()?) } else { (0.0, 0.0, 0.0) };
    let plugged_mm = if kind == OpeningKind::Plug && a.eat("plugged") { Some(a.size()?) } else { None };
    Ok(Opening { kind, at_mm, size_mm, plugged_mm })
}

fn body(a: &mut Args) -> Result<Body, Diag> {
    let mut b = Body::default();
    let (x, y) = a.size2()?;
    a.eat("x");
    b.size_mm = (x, y, a.size()?);
    if a.eat("at") {
        b.offset_mm = (a.mm()?, a.mm()?, a.mm()?);
    }
    if a.eat("leads") {
        b.leads_mm = a.size()?;
    }
    if a.eat("color") {
        b.color = a.colour()?;
    }
    Ok(b)
}

const CLASSES: &Words<PartClass> = &[
    ("resistor", PartClass::Resistor),
    ("capacitor", PartClass::Capacitor),
    ("inductor", PartClass::Inductor),
    ("fuse", PartClass::Fuse),
    ("diode", PartClass::Diode),
    ("led", PartClass::Led),
    ("transistor", PartClass::Transistor),
    ("regulator", PartClass::Regulator),
    ("mcu", PartClass::Mcu),
    ("sensor", PartClass::Sensor),
    ("display", PartClass::Display),
    ("logic", PartClass::Logic),
    ("connector", PartClass::Connector),
    ("switch", PartClass::Switch),
    ("sounder", PartClass::Sounder),
    ("test-point", PartClass::TestPoint),
    ("motor", PartClass::Motor),
    ("servo", PartClass::Servo),
    ("battery", PartClass::Battery),
    ("gear", PartClass::Gear),
    ("bearing", PartClass::Bearing),
    ("cable", PartClass::Cable),
    ("relay", PartClass::Relay),
    ("crystal", PartClass::Crystal),
    ("module", PartClass::Module),
    ("harness", PartClass::Harness),
    ("other", PartClass::Other),
];

// ------------------------------------------------------------------- pins

pub const PIN_ATTRS: &[&str] = &[
    "cell",
    "supply",
    "against",
    "operating",
    "absolute",
    "over-supply",
    "vih",
    "vil",
    "drive",
    "pull",
    "max",
    "leakage",
    "clamp-max",
    "draws",
    "resolution",
    "rests",
    "off-while",
    "capacitance",
    "required",
    "optional",
    "inside",
    "thermistor",
];

/// Those of them that have no value behind them.
pub const PIN_FLAGS: &[&str] = &["required", "optional", "inside"];

const OPENINGS: &Words<OpeningKind> = &[
    ("plug", OpeningKind::Plug),
    ("window", OpeningKind::Window),
    ("button", OpeningKind::Button),
    ("shaft", OpeningKind::Shaft),
    ("light", OpeningKind::Light),
    ("vent", OpeningKind::Vent),
    ("sound", OpeningKind::Sound),
];

pub const PIN_KINDS: &Words<PinKind> = &[
    ("power-in", PinKind::PowerIn),
    ("power-out", PinKind::PowerOut),
    ("ground", PinKind::Ground),
    ("input", PinKind::Input),
    ("output", PinKind::Output),
    ("bidir", PinKind::Bidir),
    ("open-drain", PinKind::OpenDrain),
    ("analog", PinKind::Analog),
    ("passive", PinKind::Passive),
    ("no-connect", PinKind::NoConnect),
];

/// `pin 3 VDD power-in operating 1.08V..3.6V`; several pads: `pin A4 B9 VBUS passive`.
fn pin(n: &Syntax, cells: &BTreeMap<String, PinDef>) -> Result<PinDef, Diag> {
    // Everything before the kind word is pads and then the name.
    let pin_kind = |a: &Arg| lookup(PIN_KINDS, a.word()?);
    let (kind_at, kind) = n
        .args
        .iter()
        .enumerate()
        .find_map(|(i, a)| Some((i, pin_kind(a)?)))
        .ok_or_else(|| Diag::error("E021", "a pin needs a kind").at(&n.head.span).help(format!("one of {}", listed(PIN_KINDS))))?;
    if kind_at < 2 {
        return Err(Diag::error("E021", "a pin needs a pad number and a name before its kind")
            .at(&n.head.span)
            .help("for example `pin 3 VDD power-in`"));
    }
    let text = |a: &Arg| a.called().map(str::to_string).ok_or_else(|| wrong(a, "a pad number or name"));
    let name = text(&n.args[kind_at - 1])?;
    if name.is_empty() || name.contains(|c: char| c == '.' || c == '"' || c.is_whitespace() || c.is_control()) {
        return Err(Diag::error("E021", format!("a pin cannot be called \"{name}\""))
            .at(&n.args[kind_at - 1].span)
            .help("a path names it, so no dots, quotes and blanks"));
    }
    let pads = n.args[..kind_at - 1].iter().map(text).collect::<Result<Vec<_>, _>>()?;
    let mut p = PinDef::new(&name, "", kind);
    let rest = Syntax { head: n.head.clone(), args: n.args[kind_at + 1..].to_vec(), block: n.block.clone() };
    let mut a = Args::new(&rest);
    while let Some(arg) = a.peek() {
        let attr = a.word("a pin attribute")?;
        if !pin_attribute(attr, &mut a, &mut p, cells)? {
            let head = Word { text: attr.into(), span: arg.span.clone() };
            return Err(unknown(&head, "a pin", PIN_ATTRS));
        }
    }
    a.done()?;
    p.name = name;
    p.pads = pads;
    p.kind = kind;
    if p.optional && (p.required || matches!(kind, PinKind::Ground | PinKind::NoConnect)) {
        let other = if p.required { "`required`" } else { "a ground or a `no-connect` pin" };
        let text = format!("`optional` does not go with {other}");
        return Err(Diag::error("E021", text).at(&n.head.span).help("`optional` says that the maker allows this pin to stay open"));
    }
    Ok(p)
}

fn pin_attribute(attr: &str, a: &mut Args, p: &mut PinDef, cells: &BTreeMap<String, PinDef>) -> Result<bool, Diag> {
    match attr {
        "cell" => {
            let arg = a.next("a cell name")?;
            let cell = arg.word().and_then(|w| cells.get(w)).ok_or_else(|| wrong(arg, "the name of a `cell`"))?;
            *p = PinDef { name: p.name.clone(), pads: p.pads.clone(), kind: p.kind, ..cell.clone() };
        }
        "supply" => {
            let arg = a.next("a pin name")?;
            p.supply = Some(arg.called().ok_or_else(|| wrong(arg, "a pin name"))?.into());
        }
        // against GND2
        "against" => {
            if let (true, Some(arg)) = (p.kind == PinKind::Ground, a.peek()) {
                return Err(wrong(arg, "`against` at a pin that is no ground"));
            }
            let arg = a.next("a ground pin")?;
            p.against = Some(arg.called().ok_or_else(|| wrong(arg, "the name of a ground pin"))?.into());
        }
        "operating" => {
            p.operating = Some(a.range(Unit::Volt)?);
            p.per = if a.eat("per") { Some(a.word("a parameter, the number of cells")?.to_string()) } else { None };
        }
        "absolute" => p.absolute = Some(a.range(Unit::Volt)?),
        "over-supply" => p.absolute_over_supply = Some(a.quantity(Unit::Volt)?),
        "vih" => p.vih = Some(threshold(a)?),
        "vil" => p.vil = Some(threshold(a)?),
        "drive" => p.drive_ohms = Some(a.positive(Unit::Ohm)?),
        "pull" => p.pull_ohms = Some(a.positive(Unit::Ohm)?),
        "max" => p.max_amps = Some(a.positive(Unit::Ampere)?),
        "leakage" => p.leakage_amps = Some(a.quantity(Unit::Ampere)?),
        "clamp-max" => p.clamp_max_amps = Some(a.positive(Unit::Ampere)?),
        "draws" => {
            if let (true, Some(arg)) = (p.kind != PinKind::PowerIn, a.peek()) {
                return Err(wrong(arg, "`draws` at a `power-in` pin only"));
            }
            p.draws_amps = Some(a.positive(Unit::Ampere)?);
        }
        "capacitance" => p.farads = Some(a.quantity(Unit::Farad)?),
        "resolution" => p.resolution = Some(a.positive(Unit::Volt)?),
        "rests" => {
            if let (false, Some(arg)) = (p.kind == PinKind::Input, a.peek()) {
                return Err(wrong(arg, "`rests` at an `input` pin only").help("it says at which level of an input the part keeps still"));
            }
            p.rests_high = Some(match a.next("`low` or `high`")? {
                x if x.word() == Some("low") => false,
                x if x.word() == Some("high") => true,
                other => return Err(wrong(other, "`low` or `high`").help("the level at which the part keeps still: `rests low`")),
            });
        }
        // off-while OE high
        "off-while" => {
            if let (true, Some(arg)) = (matches!(p.kind, PinKind::Input | PinKind::Ground | PinKind::PowerIn), a.peek()) {
                return Err(wrong(arg, "`off-while` at an output only").help("it names the pin that makes this output let go"));
            }
            let arg = a.next("the pin that switches this output off")?;
            let by = arg.called().ok_or_else(|| wrong(arg, "a pin name"))?.to_string();
            let high = match a.next("`low` or `high`")? {
                x if x.word() == Some("low") => false,
                x if x.word() == Some("high") => true,
                other => return Err(wrong(other, "`low` or `high`").help("the level at which the output lets go: `off-while OE high`")),
            };
            p.off_while = Some((by, high));
        }
        "required" => p.required = true,
        "optional" => p.optional = true,
        "inside" => p.inside = true,
        "thermistor" => p.thermistor = Some(a.string("what the chip does without one, in quotes")?.to_string()),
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
    let name = arg.called().ok_or_else(|| wrong(arg, "a pin name"))?;
    pins.iter().position(|p| p.name == name).ok_or_else(|| {
        let d = Diag::error("E040", format!("this part has no pin `{name}`")).at(&arg.span);
        match closest(name, pins.iter().map(|p| p.name.as_str())) {
            Some(c) => d.help(format!("did you mean `{c}`?")),
            None => d,
        }
    })
}

// ------------------------------------------------------------------- params, catalog, source

const PARAM_TYPES: &Words<Option<Unit>> = &[
    ("resistance", Some(Unit::Ohm)),
    ("capacitance", Some(Unit::Farad)),
    ("inductance", Some(Unit::Henry)),
    ("voltage", Some(Unit::Volt)),
    ("current", Some(Unit::Ampere)),
    ("power", Some(Unit::Watt)),
    ("frequency", Some(Unit::Hertz)),
    ("time", Some(Unit::Second)),
    ("length", Some(Unit::Metre)),
    ("temperature", Some(Unit::Celsius)),
    ("ratio", Some(Unit::Percent)),
    ("baud", Some(Unit::Baud)),
    ("number", Some(Unit::One)),
    ("text", None),
];

pub fn param(a: &mut Args) -> Result<Param, Diag> {
    let name = a.word("a parameter name")?.to_string();
    let unit = a.one_of("a parameter type", PARAM_TYPES)?;
    let at_least = a.eat("at-least");
    let default = match a.peek() {
        // A number is not written in quotes: this is what the parameter does.
        Some(x) if unit.is_none() || x.str().is_none() => Some(param_value(a.next("a default")?, unit)?),
        _ => None,
    };
    let brief = match a.peek() {
        Some(_) => a.string("what the parameter does, in quotes")?.to_string(),
        None => String::new(),
    };
    Ok(Param { name, unit, at_least, default, brief })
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
fn catalog(file: &str, text: &str) -> Result<Catalog, String> {
    // Spreadsheets like to put a byte order mark in front.
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = nihilo_ir::lines(text).enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.starts_with('#'));
    let (_, header) = lines.next().ok_or("the catalog is empty")?;
    let mut c = Catalog { file: file.into(), columns: csv_fields(header)?, ..Default::default() };
    if let Some((_, name)) = c.columns.iter().enumerate().find(|(i, name)| c.columns[..*i].contains(name)) {
        return Err(format!("the column `{name}` is there twice"));
    }
    for (i, line) in lines {
        let fields = csv_fields(line)?;
        if fields.len() != c.columns.len() {
            return Err(format!("line {}: {} fields, but the header has {}", i + 1, fields.len(), c.columns.len()));
        }
        // An empty field says nothing about that column.
        let cells = c.columns.iter().cloned().zip(fields).filter(|(_, f)| !f.is_empty());
        c.rows.push(cells.map(|(c, f)| (c.clone(), cell(&c, &f))).collect());
        c.lines.push(i + 1);
    }
    Ok(c)
}

fn cell(column: &str, text: &str) -> ParamValue {
    match Quantity::parse(text) {
        Ok(q) if !NAMES.contains(&column) => ParamValue::Num(q),
        _ => ParamValue::Text(text.to_string()),
    }
}

pub fn csv_fields(line: &str) -> Result<Vec<String>, String> {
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

const SOURCE_WORDS: &[&str] = &[
    "maker",
    "mpn",
    "lcsc",
    "supplier",
    "cpl",
    "look-for",
    "price",
    "lifecycle",
    "datasheet",
    "as-of",
    "basic",
    "standard-only",
    "bake",
    "handling",
    "by-hand",
    "fitting",
];

/// All but the price, which may fall with the quantity.
const SOURCE_ONCE: &[&str] =
    &["maker", "mpn", "lcsc", "supplier", "cpl", "look-for", "lifecycle", "datasheet", "as-of", "fitting", "handling"];

fn source_statement(n: &Syntax, s: &mut Sourcing) -> Result<bool, Diag> {
    let mut a = Args::new(n);
    match n.head.text.as_str() {
        "maker" => s.maker = a.string("a manufacturer")?.into(),
        "mpn" => s.mpn = a.string("a part number")?.into(),
        "lcsc" => s.lcsc = Some(a.string("an LCSC number")?.into()),
        "supplier" => s.supplier = Some(a.string("the name of a shop")?.into()),
        // `price 0.12USD` or `price 0.10USD from 100`
        "price" => {
            let usd = a.positive(Unit::Usd)?;
            let quantity = if a.eat("from") { a.some("a quantity")? } else { 1 };
            if s.price_usd.iter().any(|(q, _)| *q == quantity) {
                return Err(Diag::error("E041", format!("the price from {quantity} pieces is given twice")).at(&n.head.span));
            }
            s.price_usd.push((quantity, usd));
            s.price_usd.sort_by_key(|(q, _)| *q);
        }
        "lifecycle" => s.lifecycle = a.one_of("a lifecycle state", LIFECYCLES)?,
        "datasheet" => s.datasheet = Some(a.string("a URL")?.into()),
        "as-of" => s.as_of = Some(a.string("a date")?.into()),
        "basic" => s.basic = true,
        "standard-only" => s.standard_only = true,
        "bake" => s.bake = true,
        "handling" => loop {
            let what = a.one_of("what must not be done to it", HANDLING)?;
            if !s.handling.contains(&what) {
                s.handling.push(what);
            }
            if a.peek().is_none() {
                break;
            }
        },
        "by-hand" => s.by_hand = true,
        "fitting" => s.fitting = Some(a.string("what to mind when soldering it by hand")?.into()),
        "look-for" => s.look_for = Some(a.string("what to look for in the assembler's preview")?.into()),
        // cpl 270deg at 0mm 1.4mm seen
        "cpl" => {
            let rot_deg = a.quantity(Unit::Degree)?;
            let (x_mm, y_mm) = a.at_or_origin()?;
            let proof = match () {
                () if a.eat("seen") => CplProof::Seen,
                () if a.eat("alike") => CplProof::Alike,
                () if a.eat("guessed") => CplProof::Guessed,
                () => CplProof::Compared,
            };
            s.cpl = Some(CplFrame { x_mm, y_mm, rot_deg, proof });
        }
        _ => return Ok(false),
    }
    a.done()?;
    Ok(true)
}

const LIFECYCLES: &Words<Lifecycle> =
    &[("active", Lifecycle::Active), ("not-recommended", Lifecycle::NotRecommended), ("obsolete", Lifecycle::Obsolete)];

const HANDLING: &Words<Handling> =
    &[("once", Handling::Once), ("last", Handling::Last), ("no-wash", Handling::NoWash), ("leave-cover", Handling::LeaveCover)];

// ------------------------------------------------------------------- ports, functions, needs

fn port(n: &Syntax, a: &mut Args, def: &PartDef, diags: &mut Diags) -> Result<PortDef, Diag> {
    let name = a.word("a port name")?.to_string();
    let interface = interface(a.next("an interface")?, "an interface")?;
    let mut port = PortDef { name, interface, roles: Vec::new(), address: None, also: Vec::new(), max_hertz: None, pullup_ohms: None };
    for s in n.block.iter().flatten() {
        let StmtKind::Node(m) = &s.kind else {
            diags.push(Diag::error("E020", "expected `role PIN`").at(&s.span));
            continue;
        };
        let mut a = Args::new(m);
        match m.head.text.as_str() {
            "address" | "also" => {
                let v = a.count("a 7-bit address")?;
                // The first eight and the last eight mean something else on every bus.
                if !(0x08..=0x77).contains(&v) {
                    return Err(Diag::error("E021", format!("0x{v:02x} is not a 7-bit I2C address of a device")).at(&s.span));
                }
                if m.head.text == "also" {
                    port.also.push(v as u8);
                } else {
                    port.address = Some(v as u8);
                }
            }
            "max" => port.max_hertz = Some(a.positive(Unit::Hertz)?),
            "pull-up" => port.pullup_ohms = Some(a.positive(Unit::Ohm)?),
            role => {
                known_role(interface, &m.head)?;
                if port.roles.iter().any(|(r, _)| r == role) {
                    return Err(Diag::error("E041", format!("`{role}` is given twice")).at(&m.head.span));
                }
                port.roles.push((role.to_string(), pin_arg(a.next("a pin")?, &def.pins)?));
            }
        }
        a.done()?;
    }
    Ok(port)
}

/// Complains about a role that the interface does not have: whatever is joined by it would
/// stay open without a word.
pub fn known_role(interface: Interface, role: &Word) -> Result<(), Diag> {
    if interface.role(&role.text).is_some() {
        return Ok(());
    }
    let names: Vec<&str> = interface.roles().iter().map(|r| r.name).collect();
    let d = Diag::error("E040", format!("{} has no role `{}`", interface.name(), role.text)).at(&role.span);
    Err(match closest(&role.text, names.iter().copied()) {
        Some(c) => d.help(format!("did you mean `{c}`?")),
        None => d.help(format!("its roles: {}", names.join(", "))),
    })
}

/// ```text
/// function pwm out {
///     map PD2 TIM1 channel 1 { remap TIM1 0 }
///     map PD0 TIM1 channel 1 { remap TIM1 0; attr complementary 1 }
///     map TIM3 channel 1 { out PA6 PB4 }
/// }
/// ```
fn function(n: &Syntax, a: &mut Args, def: &PartDef, diags: &mut Diags) -> Result<FunctionDef, Diag> {
    let interface = interface(a.next("a function")?, "a function")?;
    let (mut roles, mut against) = (Vec::new(), None);
    while a.peek().is_some() {
        if interface == Interface::Adc && a.eat("against") {
            against = Some(pin_arg(a.next("the pin of its reference")?, &def.pins)?);
            break;
        }
        let arg = a.next("a role name")?;
        let role = arg.word().ok_or_else(|| wrong(arg, "a role name"))?;
        known_role(interface, &Word { text: role.into(), span: arg.span.clone() })?;
        roles.push(role.to_string());
    }
    a.done()?;
    if roles.is_empty() {
        return Err(Diag::error("E021", "a function needs at least one role, for example `function pwm out`").at(&n.head.span));
    }
    let mut maps = Vec::new();
    each_node(n.block.as_deref().unwrap_or(&[]), "a function", &["map"], diags, |m, _, diags| {
        if m.head.text != "map" {
            return Ok(false);
        }
        let mut a = Args::new(m);
        let is_role = |s: &Stmt| matches!(&s.kind, StmtKind::Node(x) if roles.contains(&x.head.text));
        // Every signal has its own choice, or all of them move together.
        let apart = m.block.iter().flatten().any(is_role);
        let mut pins: Vec<Vec<usize>> = vec![Vec::new(); roles.len()];
        if !apart {
            for (r, pins) in roles.iter().zip(&mut pins) {
                pins.push(pin_arg(a.next(&format!("a pin for {r}"))?, &def.pins)?);
            }
        }
        // Plain GPIO needs no peripheral.
        let peripheral = if a.peek().is_some() { a.word("a peripheral name")?.to_string() } else { String::new() };
        let channel = if a.eat("channel") { Some(a.count("a channel number")?) } else { None };
        a.done()?;
        let mut map = FunctionMap { pins, peripheral, channel, remap: BTreeMap::new(), attrs: BTreeMap::new() };
        let mut told = vec![!apart; roles.len()];
        let words: Vec<&str> = ["remap", "attr"].into_iter().chain(roles.iter().filter(|_| apart).map(String::as_str)).collect();
        each_node(m.block.as_deref().unwrap_or(&[]), "`map`", &words, diags, |x, _, _| {
            let mut a = Args::new(x);
            if let Some(k) = roles.iter().position(|r| apart && *r == x.head.text) {
                if std::mem::replace(&mut told[k], true) {
                    return Err(Diag::error("E041", format!("`{}` is given twice", roles[k])).at(&x.head.span));
                }
                if a.eat("any") {
                    a.done()?;
                    return Ok(true);
                }
                map.pins[k].push(pin_arg(a.next(&format!("a pin for {}, or `any`", roles[k]))?, &def.pins)?);
                while let Ok(arg) = a.next("a pin") {
                    let pin = pin_arg(arg, &def.pins)?;
                    if map.pins[k].contains(&pin) {
                        return Err(Diag::error("E041", format!("{} is given twice", def.pins[pin].name)).at(&arg.span));
                    }
                    map.pins[k].push(pin);
                }
                return Ok(true);
            }
            match x.head.text.as_str() {
                "remap" => {
                    let field = a.word("a remap field")?;
                    if map.remap.insert(field.into(), a.count("a remap value")?).is_some() {
                        return Err(Diag::error("E041", format!("`{field}` is remapped twice")).at(&x.head.span));
                    }
                }
                "attr" => {
                    map.attrs.insert(a.word("a name")?.into(), a.count("a number")? as i64);
                }
                _ => return Ok(false),
            }
            a.done()?;
            Ok(true)
        });
        if let Some(k) = told.iter().position(|t| !t) {
            return Err(Diag::error("E022", format!("`map` names no pins for {}", roles[k]))
                .at(&m.head.span)
                .help(format!("a line `{} PIN PIN ..` with those that can serve, or `{} any`", roles[k], roles[k])));
        }
        maps.push(map);
        Ok(true)
    });
    Ok(FunctionDef { interface, roles, maps, against })
}

fn need(a: &mut Args, def: &PartDef, params: &[Param]) -> Result<Need, Diag> {
    let arg = a.next("what is needed")?;
    let what = arg.word().unwrap_or("");
    Ok(match what {
        // need decoupling VOUT 1uF within 3mm at-most 10uF esr 5mohm..200mohm
        // need decoupling CP to CN 100nF
        "decoupling" => {
            let pin = pin_arg(a.next("a pin")?, &def.pins)?;
            let mut to = None;
            if a.eat("to") {
                let other = a.next("a pin")?;
                to = Some(pin_arg(other, &def.pins)?).filter(|t| *t != pin);
                if to.is_none() {
                    return Err(wrong(other, "another pin than the first"));
                }
            }
            let farads = a.positive(Unit::Farad)?;
            let (mut within_mm, mut at_most, mut esr, mut volts) = (NEAR_MM, None, None, None);
            while let Some(arg) = a.peek() {
                match arg.word() {
                    Some("within") if a.eat("within") => within_mm = a.size()?,
                    Some("at-most") if a.eat("at-most") => {
                        let most = a.next("a capacitance")?;
                        let v = quantity(most, Unit::Farad)?;
                        if v < farads {
                            return Err(crate::read::too_small(most, "at least the capacitance that is needed", v, Unit::Farad));
                        }
                        at_most = Some(v);
                    }
                    Some("esr") if a.eat("esr") => esr = Some(a.range(Unit::Ohm)?),
                    // As the datasheet asks for it: a flying capacitor sees less than its nets.
                    Some("volts") if a.eat("volts") => volts = Some(a.positive(Unit::Volt)?),
                    _ => return Err(wrong(arg, "within, at-most, esr or volts")),
                }
            }
            Need::Decoupling { pin, to, farads, within_mm, at_most, esr, volts }
        }
        "pull-up" => Need::PullUp { pin: pin_arg(a.next("a pin")?, &def.pins)?, ohms: a.positive(Unit::Ohm)? },
        "pull-down" => Need::PullDown { pin: pin_arg(a.next("a pin")?, &def.pins)?, ohms: a.positive(Unit::Ohm)? },
        // need load X1 X2 12pF
        "load" => Need::Load { pins: two_pins(a, def)?, farads: a.positive(Unit::Farad)? },
        // need crystal XI XO hse
        "crystal" => {
            let pins = two_pins(a, def)?;
            let arg = a.next("the parameter that holds its frequency")?;
            let known = |p: &Param| p.unit == Some(Unit::Hertz) && arg.word() == Some(&p.name);
            let param = params.iter().position(known).ok_or_else(|| {
                wrong(arg, "the parameter that holds its frequency")
                    .help("a line above it such as `param hse frequency 0Hz`, and its name here")
            })?;
            Need::Crystal { pins, param }
        }
        // need polarity PLUS MINUS 1V
        "polarity" => {
            let pins = two_pins(a, def)?;
            Need::Polarity { pins, reverse: if a.peek().is_some() { a.positive(Unit::Volt)? } else { 0.0 } }
        }
        // need least-load VOUT 10mA
        "least-load" => Need::LeastLoad { pin: pin_arg(a.next("a pin")?, &def.pins)?, amps: a.positive(Unit::Ampere)? },
        // need most-load OUT 100pF by INN
        "most-load" => {
            let (pin, farads) = (pin_arg(a.next("a pin")?, &def.pins)?, a.positive(Unit::Farad)?);
            a.eat("by");
            Need::MostLoad { pin, farads, by: pin_arg(a.next("the inverting input")?, &def.pins)? }
        }
        // need tie TEST GND
        "tie" => {
            let (pin, to) = two_pins(a, def)?;
            Need::Tie { pin, to }
        }
        // need series DP none
        // need series USB_DP 22ohm..33ohm
        "series" => {
            let pin = pin_arg(a.next("a pin")?, &def.pins)?;
            let ohms = if a.eat("none") {
                None
            } else {
                let at = a.peek();
                let range = a.range(Unit::Ohm)?;
                if let Some(at) = at.filter(|_| range.min < 0.0 || range.max.is_infinite()) {
                    return Err(wrong(at, "the least and the most of them").help("for example `22ohm..33ohm`, or `none`"));
                }
                Some(range)
            };
            Need::Series { pin, ohms }
        }
        // need idle A B 200mV
        "idle" => Need::Idle { pins: two_pins(a, def)?, volts: a.positive(Unit::Volt)? },
        // need limit IN OUT by ISET 5100V..8500V
        "limit" => {
            let pins = two_pins(a, def)?;
            a.eat("by");
            Need::Limit { pins, by: pin_arg(a.next("the pin with the resistor")?, &def.pins)?, volts: a.range(Unit::Volt)? }
        }
        // need diode GND to SW under VIN
        // need diode SW
        "diode" => {
            let anode = pin_arg(a.next("the pin at its anode")?, &def.pins)?;
            let (mut cathode, mut under) = (None, None);
            if a.eat("to") {
                let other = a.next("the pin at its cathode")?;
                cathode = Some(pin_arg(other, &def.pins)?).filter(|k| *k != anode);
                if cathode.is_none() {
                    return Err(wrong(other, "another pin than the first"));
                }
                if a.eat("under") {
                    under = Some(pin_arg(a.next("the pin whose voltage it blocks")?, &def.pins)?);
                }
            }
            Need::Diode { anode, cathode, under }
        }
        "access" => Need::Access { pin: pin_arg(a.next("a pin")?, &def.pins)? },
        // need magnet 30..90 deep 0.459mm circle 1mm
        "magnet" => {
            let at = a.peek().map(|x| x.span.clone());
            let field = a.range(Unit::One)?;
            if !(field.min > 0.0 && field.max.is_finite()) {
                let e = Diag::error("E021", "a chip feels a field between two numbers above 0").help("in millitesla: `need magnet 30..90`");
                return Err(at.iter().fold(e, |e, at| e.at(at)));
            }
            let deep_mm = if a.eat("deep") { a.gap()? } else { 0.0 };
            let circle_mm = if a.eat("circle") { Some(a.size()?) } else { None };
            Need::Magnet(Felt { field, deep_mm, circle_mm })
        }
        _ => {
            return Err(wrong(
                arg,
                "decoupling, pull-up, pull-down, load, crystal, polarity, tie, series, idle, limit, diode, least-load, most-load, access or magnet",
            ));
        }
    })
}

/// Two different pins.
fn two_pins(a: &mut Args, def: &PartDef) -> Result<(usize, usize), Diag> {
    let one = pin_arg(a.next("a pin")?, &def.pins)?;
    let second = a.next("a pin")?;
    let other = pin_arg(second, &def.pins)?;
    if other == one { Err(wrong(second, "another pin than the first")) } else { Ok((one, other)) }
}

/// What `near` means when nothing else is said.
pub const NEAR_MM: f64 = 3.0;

const RATING_WORDS: &[&str] = &[
    "watts",
    "volts",
    "amps",
    "peak-amps",
    "surge",
    "theta-ja",
    "theta-jb",
    "junction",
    "ambient",
    "charge-ambient",
    "esd-hbm",
    "esd-contact",
    "esd-bus",
    "standoff",
    "leaks",
    "gate",
    "base",
    "wires",
    "hot",
    "twin",
];

fn rating(n: &Syntax, r: &mut Ratings) -> Result<bool, Diag> {
    let mut a = Args::new(n);
    match n.head.text.as_str() {
        "watts" => r.watts = Some(a.positive(Unit::Watt)?),
        "volts" => r.volts = Some(a.positive(Unit::Volt)?),
        "amps" => r.amps = Some(a.positive(Unit::Ampere)?),
        "leaks" => r.leaks_amps = Some(a.range(Unit::Ampere)?),
        "hot" => r.hot = Some(a.positive(Unit::One)?),
        "standoff" => r.standoff_volts = Some(a.positive(Unit::Volt)?),
        "gate" | "base" => r.gate_volts = Some(a.positive(Unit::Volt)?),
        "peak-amps" => r.peak_amps = Some(a.positive(Unit::Ampere)?),
        "surge" => r.surge_seconds = Some(a.positive(Unit::Second)?),
        "theta-ja" => r.theta_ja = Some(a.positive(Unit::CelsiusPerWatt)?),
        "theta-jb" => r.theta_jb = Some(a.positive(Unit::CelsiusPerWatt)?),
        "junction" => r.junction_c = Some(a.range(Unit::Celsius)?),
        "ambient" => r.ambient_c = Some(a.range(Unit::Celsius)?),
        "charge-ambient" => r.charge_ambient_c = Some(a.range(Unit::Celsius)?),
        "esd-hbm" => r.esd_hbm_volts = Some(a.positive(Unit::Volt)?),
        "esd-contact" => r.esd_contact_volts = Some(a.positive(Unit::Volt)?),
        "esd-bus" => r.esd_bus_volts = Some(a.positive(Unit::Volt)?),
        "wires" => r.wires_m2 = Some(a.range(Unit::SquareMetre)?),
        "twin" => r.twin_m2 = Some(a.positive(Unit::SquareMetre)?),
        _ => return Ok(false),
    }
    a.done()?;
    Ok(true)
}

// ------------------------------------------------------------------- electrical and behavioural models

/// `resistor coil A n1 ohms 16ohm`; a value may be a number, a parameter, a
/// catalog column or a stimulus. Pin names win over internal node names.
fn element(n: &Syntax, def: &PartDef) -> Result<ElementTemplate, Diag> {
    const KINDS: &[&str] = &[
        "resistor",
        "capacitor",
        "inductor",
        "diode",
        "nmos",
        "pmos",
        "ldo",
        "switch",
        "supply",
        "load",
        "npn",
        "pnp",
        "opamp",
        "sense",
        "bridge",
        "battery",
        "pmsm",
        "dcmotor",
    ];
    let kind = ElementKind::parse(&n.head.text).ok_or_else(|| unknown(&n.head, "`model`", KINDS))?;
    let mut a = Args::new(n);
    let name = a.word("a name for the element")?.to_string();
    let mut nodes = Vec::new();
    for _ in 0..kind.terminals() {
        let arg = a.next("a pin or node")?;
        let node = arg.called().ok_or_else(|| wrong(arg, "a pin or node name"))?;
        nodes.push(match def.pin(node) {
            Some(i) => Node::Pin(i),
            None => Node::Internal(node.into()),
        });
    }
    let mut params = Vec::new();
    let mut only = None;
    while a.peek().is_some() {
        let key = a.next("a parameter")?;
        let k = key.word().ok_or_else(|| wrong(key, "a parameter name"))?;
        if k == "only" && only.is_none() {
            let name = a.next("a parameter of the part")?;
            only = Some((name.word().ok_or_else(|| wrong(name, "a parameter of the part"))?.to_string(), name.span.clone()));
            continue;
        }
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
        if params.iter().any(|(given, _, _)| given == k) {
            return Err(Diag::error("E041", format!("`{k}` of {name} is given twice")).at(&key.span));
        }
        params.push((k.to_string(), expr, v.span.clone()));
    }
    for (p, default) in kind.params() {
        if default.is_none() && !params.iter().any(|(k, _, _)| k == p) {
            return Err(Diag::error("E022", format!("{} {name} needs `{p}`", kind.name())).at(&n.head.span));
        }
    }
    Ok(ElementTemplate { name, kind, nodes, params, only, span: n.head.span.clone() })
}

/// Whether this name stands in a program, not only as a part of longer ones.
fn names(text: &str, name: &str) -> bool {
    let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices(name).any(|(i, _)| {
        let (before, after) = (text[..i].chars().next_back(), text[i + name.len()..].chars().next());
        !after.is_some_and(is_part) && (name.starts_with('.') || !before.is_some_and(is_part))
    })
}

/// `text` is the model with what it includes.
fn behavior(n: &Syntax, file: &str, text: &str, def: &PartDef) -> Result<Behavior, Diag> {
    let mut b = Behavior {
        kind: BehaviorKind::Device,
        file: file.into(),
        symbol: String::new(),
        // A terminal says it letter by letter, a display lets it be read.
        shows_text: names(text, "nh_console") || names(text, ".font"),
        takes_text: names(text, ".console"),
        lines: false,
        supply: None,
        supply_on: 0.0,
        supply_off: 0.0,
        tunes: BTreeSet::new(),
    };
    for s in n.block.iter().flatten() {
        let StmtKind::Node(m) = &s.kind else { return Err(Diag::error("E020", "unexpected statement").at(&s.span)) };
        let mut a = Args::new(m);
        match m.head.text.as_str() {
            "symbol" => b.symbol = a.word("a C symbol")?.into(),
            "lines" => b.lines = true,
            // supply VDD on 1.0V off 0.9V
            "supply" => {
                b.supply = Some(pin_arg(a.next("a pin")?, &def.pins)?);
                if a.eat("on") {
                    b.supply_on = a.quantity(Unit::Volt)?;
                }
                if a.eat("off") {
                    b.supply_off = a.quantity(Unit::Volt)?;
                }
                if b.supply_off < 0.0 || b.supply_on < b.supply_off {
                    let volts = |v| format_si(v, Unit::Volt);
                    let text = format!("it starts at {} and stops at {}", volts(b.supply_on), volts(b.supply_off));
                    let help = "what it stops at is not above what it starts at, and neither is negative: `supply VDD on 1.0V off 0.9V`";
                    return Err(Diag::error("E021", text).at(&m.head.span).help(help));
                }
            }
            _ => return Err(unknown(&m.head, "`behavior`", &["symbol", "supply", "lines"])),
        }
        a.done()?;
    }
    if b.symbol.is_empty() {
        return Err(Diag::error("E022", "`behavior` needs the `symbol` of its nh_model").at(&n.head.span));
    }
    Ok(b)
}

type Field = fn(&mut CoreCycles) -> &mut u8;
const CYCLES: &Words<Field> = &[
    ("load", |c| &mut c.load),
    ("load-use", |c| &mut c.load_use),
    ("store", |c| &mut c.store),
    ("unit-load", |c| &mut c.unit_load),
    ("unit-store", |c| &mut c.unit_store),
    ("jump", |c| &mut c.jump),
    ("branch", |c| &mut c.branch),
    ("multiply-high", |c| &mut c.multiply_high),
    ("divide", |c| &mut c.divide),
    ("divisor-zeros", |c| &mut c.divisor_zeros),
    ("unaligned", |c| &mut c.unaligned),
    ("across", |c| &mut c.across),
    ("jump-use", |c| &mut c.jump_use),
    ("fence", |c| &mut c.fence),
    ("csr", |c| &mut c.csr),
];

fn mcu_info(n: &Syntax, files: &PackageFiles, diags: &mut Diags) -> McuInfo {
    let pkg = files.own;
    let mut m = McuInfo {
        isa: String::new(),
        flash_base: 0,
        flash_bytes: 0,
        ram_base: 0,
        ram_bytes: 0,
        data_ram: None,
        windows: Vec::new(),
        rewritable: 0,
        mapped: 0,
        cache: None,
        data_cache: None,
        cycles: None,
        buses: Vec::new(),
        startup: Vec::new(),
        linker_script: String::new(),
        ram_script: None,
        rom_loader: None,
        native: false,
        uf2: None,
        include: String::new(),
        cflags: Vec::new(),
        program: None,
        programmer: None,
        ram_program: None,
    };
    const WORDS: &[&str] = &[
        "isa",
        "flash",
        "ram",
        "data-ram",
        "window",
        "rewritable",
        "mapped",
        "cache",
        "data-cache",
        "cycles",
        "bus",
        "startup",
        "linker-script",
        "ram-script",
        "rom-loader",
        "uf2",
        "native",
        "include",
        "cflags",
        "program",
        "ram-program",
    ];
    let block = n.block.as_deref().unwrap_or(&[]);
    let single: Vec<&str> = WORDS.iter().copied().filter(|w| !["window", "bus"].contains(w)).collect();
    once(block, &single, diags);
    for word in ["isa", "flash", "ram", "startup", "linker-script"] {
        if !block.iter().any(|s| matches!(&s.kind, StmtKind::Node(x) if x.head.text == word)) {
            diags.push(Diag::error("E022", format!("`mcu` needs `{word}`")).at(&n.head.span));
        }
    }
    let file = |a: &mut Args| -> Result<String, Diag> {
        let arg = a.next("a file name")?;
        let name = arg.str().ok_or_else(|| wrong(arg, "a file name in quotes"))?;
        if pkg.files.contains_key(name) { Ok(name.into()) } else { Err(missing_file(name, arg, pkg)) }
    };
    each_node(block, "`mcu`", WORDS, diags, |x, _, _| {
        let mut a = Args::new(x);
        match x.head.text.as_str() {
            "isa" => m.isa = a.word("an instruction set")?.into(),
            "flash" => {
                m.flash_bytes = a.positive(Unit::Byte)? as u32;
                a.eat("at");
                m.flash_base = a.count("an address")?;
            }
            "ram" => {
                m.ram_bytes = a.positive(Unit::Byte)? as u32;
                a.eat("at");
                m.ram_base = a.count("an address")?;
            }
            "data-ram" => {
                let bytes = a.positive(Unit::Byte)? as u32;
                a.eat("at");
                m.data_ram = Some(MemoryRange { base: a.count("an address")?, bytes });
            }
            "window" => {
                let bytes = a.positive(Unit::Byte)? as u32;
                a.eat("at");
                let base = a.count("an address")?;
                a.eat("of");
                let of = a.count("the address of the bytes it shows")?;
                let (no_lookup, no_allocate) = (a.eat("no-lookup"), a.eat("no-allocate"));
                m.windows.push(MemoryWindow { base, bytes, of, no_lookup, no_allocate });
            }
            "rewritable" => m.rewritable = a.positive(Unit::Byte)? as u32,
            "mapped" => m.mapped = a.positive(Unit::Byte)? as u32,
            "cache" | "data-cache" => {
                let bytes = a.positive(Unit::Byte)? as u32;
                a.eat("line");
                let line = a.count("the bytes of a line")?;
                a.eat("ways");
                let ways = a.count("a number of places")?;
                let cache = Some(MemoryCache { bytes, line, ways, oldest: a.eat("oldest-first") });
                *(if x.head.text == "cache" { &mut m.cache } else { &mut m.data_cache }) = cache;
            }
            "bus" => {
                let bytes = a.positive(Unit::Byte)? as u32;
                a.eat("at");
                let base = a.count("an address")?;
                let mut takes = |word: &str| {
                    if !a.eat(word) {
                        return Err(Diag::error("E022", format!("`bus` needs `{word}` and its cycles")).at(&x.head.span));
                    }
                    let arg = a.peek();
                    let n = u8::try_from(a.count("a number of cycles")?).ok().filter(|n| (1..=CoreCycles::MOST).contains(n));
                    n.ok_or_else(|| wrong(arg.expect("there was a number"), &format!("1 to {} cycles", CoreCycles::MOST)))
                };
                let (load, store) = (takes("load")?, takes("store")?);
                m.buses.push(UnitBus { base, bytes, load, store });
            }
            // cycles load 1 store 1 jump 2; the others as they are without a word
            "cycles" => {
                let mut c = CoreCycles::default();
                while a.peek().is_some() {
                    let field = a.one_of("a kind of instruction", CYCLES)?;
                    let arg = a.peek();
                    let n = u8::try_from(a.count("a number of cycles")?).ok().filter(|n| *n <= CoreCycles::MOST);
                    let wanted = format!("at most {} cycles", CoreCycles::MOST);
                    *field(&mut c) = n.ok_or_else(|| wrong(arg.expect("there was a number"), &wanted))?;
                }
                m.cycles = Some(c);
            }
            "startup" => {
                while a.peek().is_some() {
                    let arg = a.next("a file name")?;
                    let name = arg.str().ok_or_else(|| wrong(arg, "a file name in quotes"))?;
                    files.lent(name, arg)?;
                    m.startup.push(name.into());
                }
            }
            "linker-script" => m.linker_script = file(&mut a)?,
            "ram-script" => m.ram_script = Some(file(&mut a)?),
            "rom-loader" => {
                let chip = a.count("the number of the chip")?;
                let bytes = a.positive(Unit::Byte)? as u32;
                a.eat("at");
                m.rom_loader = Some(RomLoader { chip, ram: MemoryRange { base: a.count("an address")?, bytes } });
            }
            "native" => m.native = true,
            "uf2" => m.uf2 = Some(a.count("the number of a family")?),
            "include" => {
                let arg = a.next("a directory")?;
                let dir = arg.str().ok_or_else(|| wrong(arg, "a directory in quotes"))?;
                if dir != "." && !pkg.files.keys().any(|f| f.starts_with(&format!("{dir}/"))) {
                    return Err(missing_file(&format!("{dir}/"), arg, pkg));
                }
                m.include = dir.into();
            }
            "cflags" => {
                while a.peek().is_some() {
                    m.cflags.push(a.string("a compiler flag")?.into());
                }
            }
            word @ ("program" | "ram-program") => {
                let arg = a.next("a command")?;
                let command = arg.str().filter(|c| c.split_whitespace().any(|word| word.contains("{image}")));
                let command = command.ok_or_else(|| wrong(arg, "a command in quotes with `{image}` in it"))?.to_string();
                let with = a.peek().is_some().then(|| a.string("the programmer that this command needs, in quotes").map(String::from));
                let with = with.transpose()?;
                if word == "program" {
                    (m.program, m.programmer) = (Some(command), with);
                } else {
                    m.ram_program = Some((command, with));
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

const FOOTPRINT_WORDS: &[&str] =
    &["pad", "hole", "dual", "quad", "sot", "grid", "thermal", "body", "opening", "courtyard", "silk", "pin1", "edge", "keepout"];

pub fn footprint(name: String, block: &[Stmt], diags: &mut Diags) -> Footprint {
    let mut fp = Footprint { name, ..Default::default() };
    let (mut has_body, mut opens) = (false, None);
    once(block, &["courtyard", "body", "pin1", "edge"], diags);
    each_node(block, "a footprint", FOOTPRINT_WORDS, diags, |n, _, _| {
        let mut a = Args::new(n);
        match n.head.text.as_str() {
            // pad 1 smd roundrect 0.8mm x 0.95mm at -0.825mm 0mm [drill 1mm [x 1.6mm]] [no-paste]
            "pad" => {
                let arg = a.next("a pad number")?;
                let num = arg.called().ok_or_else(|| wrong(arg, "a pad number"))?.to_string();
                let kind = if a.eat("tht") {
                    PadKind::Tht
                } else {
                    a.eat("smd");
                    PadKind::Smd
                };
                let shape = a.one_of("a pad shape", PAD_SHAPES)?;
                let w = a.size()?;
                // `circle 2.8mm at ..`: once is enough for what is round.
                let once = shape == PadShape::Circle && a.peek().and_then(Arg::word) == Some("at");
                a.eat("x");
                let h = if once { w } else { a.size()? };
                round(shape, w, h, n)?;
                a.eat("at");
                let (x, y) = (a.mm()?, a.mm()?);
                let drill = if a.eat("drill") { Some(drill(&mut a)?) } else { None };
                if (kind == PadKind::Tht) != drill.is_some() {
                    return Err(Diag::error("E022", "through-hole pads need a drill, surface pads must not have one").at(&n.head.span));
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
            // courtyard 3mm x 1.5mm [at 0mm 0.2mm]
            "courtyard" => {
                fp.courtyard = area(&mut a)?;
            }
            "body" => {
                let openings = fp.body.take().unwrap_or_default().openings;
                fp.body = Some(Body { openings, ..body(&mut a)? });
                has_body = true;
            }
            "opening" => {
                let one = opening(&mut a)?;
                fp.body.get_or_insert_default().openings.push(one);
                opens.get_or_insert(n.head.span.clone());
            }
            // keepout 1.5mm x 1.5mm [at 0mm 0mm] [vias | through]
            "keepout" => {
                let area = area(&mut a)?;
                let all = !a.eat("vias");
                let through = all && a.eat("through");
                fp.keepouts.push(Keepout { area, tracks: all, vias: true, pour: all, through });
            }
            "silk" => {
                let from = (a.mm()?, a.mm()?);
                a.eat("to");
                let to = (a.mm()?, a.mm()?);
                let width_mm = if a.eat("width") { a.size()? } else { 0.15 };
                fp.silk.push(SilkLine { from, to, width_mm });
            }
            "pin1" => {
                fp.pin1_mark = Some((a.mm()?, a.mm()?));
            }
            // edge bottom 3.65mm
            "edge" => {
                let faces = a.one_of("a side", SIDES)?;
                fp.edge = Some(EdgeMount { faces, offset_mm: a.mm()? });
            }
            word => {
                if !crate::lands::generate(word, &mut a, &mut fp)? {
                    return Ok(false);
                }
            }
        }
        a.done()?;
        Ok(true)
    });
    if let Some(at) = opens.filter(|_| !has_body) {
        let text = format!("footprint {} has an `opening`, and no `body` that it belongs to", fp.name);
        diags.push(Diag::error("E022", text).at(&at).help("write its `body` beside it, or the `opening` beside the `body` of the part"));
    }
    fp
}

pub const SIDES: &Words<Side> = &[("left", Side::Left), ("right", Side::Right), ("top", Side::Top), ("bottom", Side::Bottom)];

/// A circle as wide as high. Of two sizes the factory would take one.
fn round(shape: PadShape, w: f64, h: f64, n: &Syntax) -> Result<(), Diag> {
    if shape != PadShape::Circle || w == h {
        return Ok(());
    }
    let text = format!("a circle of {w} x {h} mm is none");
    Err(Diag::error("E021", text).at(&n.head.span).help(format!("write `oval {w}mm x {h}mm`, or twice the same size")))
}

fn drill(a: &mut Args) -> Result<(f64, f64), Diag> {
    let w = a.size()?;
    if a.eat("x") { Ok((w, a.size()?)) } else { Ok((w, w)) }
}

/// `3mm x 1.5mm [at 0mm 0.2mm]`
fn area(a: &mut Args) -> Result<RectMm, Diag> {
    let (w, h) = a.size2()?;
    let (x, y) = a.at_or_origin()?;
    Ok(RectMm { x0: mm((x - w / 2.0) / 1e3), y0: mm((y - h / 2.0) / 1e3), x1: mm((x + w / 2.0) / 1e3), y1: mm((y + h / 2.0) / 1e3) })
}

/// For a type that has nothing to set.
pub fn no_arguments(what: &str, name: &str) -> Diag {
    Diag::error("E031", format!("{what} takes no arguments")).help(format!("write `{name}` alone"))
}

// ------------------------------------------------------------------- instantiation

impl PartTemplate {
    #[cfg(test)]
    fn resolve(&self, args: &[Arg], at: &Span, minimums: &BTreeMap<String, f64>) -> Result<Resolved, Diag> {
        let given = self.bind_args(args, at)?;
        self.resolve_values(given, at, minimums)
    }

    /// It is ordered by one number, whatever its parameters are.
    fn has_own_number(&self) -> bool {
        self.catalog.columns.is_empty() && !self.source.mpn.is_empty()
    }

    /// What the CSV file has to say: a value for every parameter it lists, and at
    /// least the principal one. A gap would match any request.
    fn check_catalog(&self, at: &Span, program: &str, in_definition: &BTreeSet<String>, diags: &mut Diags) {
        let c = &self.catalog;
        let mut complain = |m: String| diags.push(Diag::error("E023", format!("{}: {m}", c.file)).at(at));
        match self.params.first() {
            Some(first) if !c.columns.contains(&first.name) => {
                return complain(format!("there is no column `{}`; it has {}", first.name, c.columns.join(", ")));
            }
            None if !c.columns.iter().any(|x| x == "mpn") => {
                return complain("a part with a catalog needs a `param` or a column `mpn` to choose by".into());
            }
            _ => {}
        }
        if c.rows.is_empty() {
            complain("it has a header and no line below, so there is nothing to order".into());
        }
        // A price under a misspelt name would be missing without a word.
        let used = |name: &str| {
            let in_model = |e: &ElementTemplate| {
                e.params.iter().any(|(_, x, _)| matches!(x, Expr::Name(n) if n == name)) || e.only.as_ref().is_some_and(|(n, _)| n == name)
            };
            ORDERING.contains(&name)
                || in_definition.contains(name)
                || self.params.iter().any(|p| p.name == name)
                || self.elements.iter().any(in_model)
                || names(program, &format!("PARAM_{}", macro_name(name)))
        };
        for name in c.columns.iter().filter(|name| !used(name)) {
            let known = ORDERING.iter().copied().chain(self.params.iter().map(|p| p.name.as_str()));
            let near = closest(name, known).filter(|n| !c.columns.iter().any(|x| x == n));
            let help = near.map_or_else(
                || format!("rename it, use it in `model`, or leave it out; to be ordered by, there are {}", ORDERING.join(", ")),
                |n| format!("did you mean `{n}`?"),
            );
            diags.push(Diag::error("E023", format!("{}: nothing uses the column `{name}`", c.file)).at(at).help(help));
        }
        let mut complain = |m: String| diags.push(Diag::error("E023", format!("{}: {m}", c.file)).at(at));
        for (row, line) in c.rows.iter().zip(&c.lines) {
            for p in self.params.iter().filter(|p| c.columns.contains(&p.name)) {
                let fits = match (row.get(&p.name), p.unit) {
                    (Some(ParamValue::Num(q)), Some(u)) => unit_ok(*q, u) || q.unit == Unit::One,
                    (Some(ParamValue::Text(_)), None) => true,
                    _ => false,
                };
                if !fits {
                    complain(format!("line {line} needs {} in the column `{}`", p.unit.map_or("a word", Unit::noun), p.name));
                }
            }
            if let Some(ParamValue::Text(f)) = row.get("footprint")
                && !self.def.footprints.iter().any(|x| x.name == *f)
            {
                complain(format!("line {line} names the unknown footprint {f}"));
            }
            if self.params.is_empty() && !row.contains_key("mpn") {
                complain(format!("line {line} needs a name in the column `mpn`"));
            }
            if let Err(e) = row_source(row, &mut Sourcing::default()) {
                complain(format!("line {line}: {e}"));
            }
        }
    }

    /// Columns by which an instance may insist on a certain product.
    fn selectable(&self) -> impl Iterator<Item = &'static str> + '_ {
        SELECTABLE.iter().copied().filter(|c| self.catalog.columns.iter().any(|x| x == c))
    }

    /// These arguments, but `more` for what that names.
    pub fn with_args(&self, args: &[Arg], more: &[Arg]) -> Vec<Arg> {
        let named = |a: &Arg| more.iter().any(|m| m.name.as_ref().map(|n| &n.text) == a.name.as_ref().map(|n| &n.text));
        let by_name = |(i, a): (usize, &Arg)| {
            let name = a.name.clone().or_else(|| Some(Word { text: self.params.get(i)?.name.clone(), span: a.span.clone() }));
            Arg { name, ..a.clone() }
        };
        args.iter().enumerate().map(by_name).filter(|a| a.name.is_none() || !named(a)).chain(more.iter().cloned()).collect()
    }

    /// Positional arguments fill parameters in declaration order.
    pub fn bind_args(&self, args: &[Arg], at: &Span) -> Result<Row, Diag> {
        let mut given = Row::new();
        if let Some(arg) = args.first().filter(|_| self.params.is_empty() && self.selectable().next().is_none()) {
            return Err(no_arguments(&self.def.name, &self.def.name).at(&arg.span));
        }
        for (i, arg) in args.iter().enumerate() {
            let column = arg.name.as_ref().and_then(|n| self.selectable().find(|c| n.text == **c));
            let (name, unit) = match (&arg.name, column) {
                (_, Some(c)) => (c, None),
                (Some(n), None) => {
                    let p = self.params.iter().find(|p| p.name == n.text).ok_or_else(|| {
                        let mut names: Vec<&str> = self.params.iter().map(|p| p.name.as_str()).collect();
                        self.selectable().for_each(|c| names.push(c));
                        let d = Diag::error("E031", format!("{} has no parameter `{}`", self.def.name, n.text)).at(&n.span);
                        match closest(&n.text, names.iter().copied()) {
                            Some(c) => d.help(format!("did you mean `{c}`?")),
                            None => d.help(format!("its parameters: {}", names.join(", "))),
                        }
                    })?;
                    (p.name.as_str(), p.unit)
                }
                // Without parameters the number of the product is what tells the rows apart.
                (None, None) if i == 0 && self.params.is_empty() && self.selectable().any(|c| c == "mpn") => ("mpn", None),
                (None, None) => {
                    let p = self.params.get(i).ok_or_else(|| {
                        Diag::error("E031", format!("{} takes {} argument(s)", self.def.name, self.params.len())).at(&arg.span)
                    })?;
                    (p.name.as_str(), p.unit)
                }
            };
            if given.insert(name.to_string(), param_value(arg, unit)?).is_some() {
                return Err(Diag::error("E031", format!("`{name}` is given twice")).at(&arg.span));
            }
        }
        let answered = |p: &Param| self.by_number(&given) && self.catalog.columns.contains(&p.name);
        if let Some(p) = self.params.iter().find(|p| p.default.is_none() && !given.contains_key(&p.name) && !answered(p)) {
            return Err(Diag::error("E031", format!("{} needs `{}`", self.def.name, p.name)).at(at));
        }
        if self.params.is_empty() && self.catalog.rows.len() > 1 && !given.contains_key("mpn") && !given.contains_key("lcsc") {
            let all: Vec<String> = self.catalog.rows.iter().filter_map(|r| r.get("mpn")).map(|v| format!("\"{v}\"")).collect();
            let help = match all.len() {
                ..=12 => format!("one of {}", all.join(", ")),
                n => format!("there are {n}, for example {}", all[..12].join(", ")),
            };
            return Err(Diag::error("E031", format!("{} is a family: which one?", self.def.name)).at(at).help(help));
        }
        Ok(given)
    }

    /// Whether these arguments name one product, so that its row has all the numbers.
    fn by_number(&self, given: &Row) -> bool {
        ["mpn", "lcsc"].iter().any(|c| given.contains_key(*c) && self.catalog.columns.iter().any(|x| x == c))
    }

    /// The parameter that comes first, set to what `arg` says.
    pub fn bind_value(&self, arg: &Arg) -> Result<(String, ParamValue), Diag> {
        let none = || Diag::error("E031", format!("{} has no value that could be another", self.def.name)).at(&arg.span);
        let p = self.params.first().ok_or_else(none)?;
        Ok((p.name.clone(), param_value(arg, p.unit)?))
    }

    /// Picks a catalog row for bound arguments. `minimums` raises at-least
    /// parameters that the user left open.
    pub fn resolve_values(&self, given: Row, at: &Span, minimums: &BTreeMap<String, f64>) -> Result<Resolved, Diag> {
        let mut env = Row::new();
        for p in &self.params {
            let mut v = given.get(&p.name).or(p.default.as_ref()).cloned();
            if self.by_number(&given) && self.catalog.columns.contains(&p.name) && !given.contains_key(&p.name) {
                // The row says it. What the device demands of it still has to be met.
                v = minimums.get(&p.name).zip(p.unit).map(|(min, unit)| ParamValue::Num(Quantity::new(*min, unit)));
            } else if let (Some(ParamValue::Num(q)), Some(min)) = (&mut v, minimums.get(&p.name))
                && !given.contains_key(&p.name)
            {
                q.value = q.value.max(*min);
            }
            if let Some(v) = v {
                env.insert(p.name.clone(), v);
            }
        }
        for (k, v) in &given {
            env.entry(k.clone()).or_insert_with(|| v.clone());
        }
        let mut source = self.source.clone();
        let mut footprint = 0;
        let mut picked = None;
        if !self.catalog.rows.is_empty() {
            // What the catalog does not list is the same for every row, namely
            // what the package says.
            let unlisted =
                |p: &&Param| !self.catalog.columns.contains(&p.name) && given.get(&p.name).is_some_and(|v| p.default.as_ref() != Some(v));
            if let Some(p) = self.params.iter().find(unlisted) {
                let all = p.default.as_ref().map_or(String::new(), |v| format!("; every row counts as {v}"));
                return Err(Diag::error("E032", format!("{} does not distinguish `{}`{all}", self.catalog.file, p.name))
                    .at(at)
                    .help(format!("add a column `{}` to the catalog", p.name)));
            }
            let i = self.pick(&env, minimums.get("ambient").copied(), at)?;
            let row = &self.catalog.rows[i];
            picked = Some(i);
            for (k, v) in row {
                env.insert(k.clone(), self.in_unit(k, v));
            }
            // `check_catalog` has been through every row.
            let _ = row_source(row, &mut source);
            self.prices.fill(&mut source);
            if let Some(ParamValue::Text(name)) = row.get("footprint") {
                footprint = self.def.footprints.iter().position(|f| f.name == *name).unwrap_or(0);
            }
        }
        for (s, name) in self.starts.iter().map(|(s, name)| (&self.def.stimuli[*s], name)) {
            if let (Some(ParamValue::Num(q)), Some(range)) = (env.get(name), s.range)
                && !range.contains(q.value)
            {
                let text = format!("`{name}` of {} is {q}, and `{}` begins with it", self.def.name, s.name);
                return Err(Diag::error("E021", text).at(at).help(format!("it can be {}", range.show(s.default.unit))));
            }
        }
        let elements = self.elements(&env, at)?;
        let num = |v: &ParamValue| if let ParamValue::Num(q) = v { Some(*q) } else { None };
        Ok(Resolved {
            // Nobody asks for a microcontroller by its crystal, or for a chip with one order number by a delay
            // of its model.
            value: self
                .params
                .first()
                .filter(|_| self.def.class != PartClass::Mcu && (is_called_by_value(self.def.class) || !self.has_own_number()))
                .and_then(|p| env.get(&p.name))
                .and_then(num)
                .filter(|q| tells_parts_apart(q.unit)),
            params: env.iter().filter_map(|(k, v)| Some((k.clone(), num(v)?))).collect(),
            options: env
                .iter()
                .filter_map(|(k, v)| if let ParamValue::Text(t) = v { Some((k.clone(), t.clone())) } else { None })
                .collect(),
            source,
            footprint,
            elements,
            row: picked,
        })
    }

    /// The same part with the definition of one row.
    pub fn as_row(self: &Rc<Self>, row: Option<usize>) -> Rc<Self> {
        match row.and_then(|i| self.variants.get(i)) {
            Some(def) if *def != self.def => Rc::new(PartTemplate { def: def.clone(), ..PartTemplate::clone(self) }),
            _ => self.clone(),
        }
    }

    /// The same part with stimuli that begin where the parameters of one instance say.
    pub fn with_starts(self: &Rc<Self>, params: &BTreeMap<String, Quantity>) -> Rc<Self> {
        let mut def = self.def.clone();
        for (s, name) in &self.starts {
            def.stimuli[*s].default.value = params.get(name).map_or(def.stimuli[*s].default.value, |q| q.value);
        }
        if def == self.def { self.clone() } else { Rc::new(PartTemplate { def, ..PartTemplate::clone(self) }) }
    }

    /// The best row that satisfies every parameter: one still recommended by its
    /// maker, stocked on the assembly line, cheap by a column `usd`, the first - in this order. The table of prices has no say: with a new
    /// price in it a board would have another part than before. Before all that comes whether it
    /// bears `hot` around it, in °C. If none does, those that bear the most are left, and `check` judges it.
    fn pick(&self, env: &Row, hot: Option<f64>, at: &Span) -> Result<usize, Diag> {
        let at_least = |k: &str| self.params.iter().any(|p| p.name == k && p.at_least);
        let fits = |row: &Row| {
            env.iter().filter(|(k, _)| self.catalog.columns.contains(k)).all(|(k, wanted)| match (row.get(k), wanted) {
                (Some(ParamValue::Num(r)), ParamValue::Num(w)) if at_least(k) => r.value >= w.value * (1.0 - 1e-9),
                (Some(ParamValue::Num(r)), ParamValue::Num(w)) => same(r.value, w.value),
                (Some(ParamValue::Text(r)), ParamValue::Text(w)) => r == w,
                _ => false,
            })
        };
        let price = |r: &Row| match r.get("usd") {
            Some(ParamValue::Num(q)) => q.value,
            Some(ParamValue::Text(t)) => price_breaks(t).ok().and_then(|p| Some(p.first()?.1)).unwrap_or(f64::MAX),
            None => f64::MAX,
        };
        let aged = |r: &Row| matches!(r.get("lifecycle"), Some(ParamValue::Text(t)) if t != "active");
        let stocked = |r: &Row| matches!(r.get("basic"), Some(ParamValue::Num(q)) if q.value != 0.0);
        // How far it falls short.
        let too_hot = |i: usize| {
            let bears = self.variants.get(i).and_then(|def| def.ratings.ambient_c);
            hot.zip(bears).map_or(0.0, |(hot, bears)| (hot - bears.max).max(0.0))
        };
        let best = self.catalog.rows.iter().enumerate().filter(|(_, r)| fits(r)).min_by(|(i, a), (j, b)| {
            let class = |r: &Row| (aged(r), !stocked(r));
            too_hot(*i).total_cmp(&too_hot(*j)).then(class(a).cmp(&class(b))).then(price(a).total_cmp(&price(b)))
        });
        best.map(|(i, _)| i).ok_or_else(|| {
            let wanted: Vec<String> = env
                .iter()
                .filter(|(k, _)| self.catalog.columns.contains(k))
                .map(|(k, v)| if at_least(k) { format!("{k} at least {v}") } else { format!("{k} {v}") })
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

    /// How to order each row of the catalog, and its line.
    pub fn row_sources(&self) -> Vec<(usize, Sourcing)> {
        let of = |(row, line): (&Row, &usize)| {
            let mut s = self.source.clone();
            // `check_catalog` has complained about what cannot be read.
            let _ = row_source(row, &mut s);
            self.prices.fill(&mut s);
            (*line, s)
        };
        self.catalog.rows.iter().zip(&self.catalog.lines).map(of).collect()
    }

    /// What each row makes of the model, with parameters as they are if nobody sets them.
    pub fn circuits(&self) -> Vec<Vec<Element>> {
        let set = self.params.iter().filter_map(|p| Some((p.name.clone(), p.default.clone()?)));
        let set: Row = set.collect();
        // Where a complaint would be; nobody sees it.
        let at = Span { file: self.catalog.file.clone(), line: 1, col: 1, end_line: 1, end_col: 1 };
        let of = |row: &Row| {
            let mut env = set.clone();
            env.extend(row.iter().map(|(k, v)| (k.clone(), self.in_unit(k, v))));
            // A parameter without a default has no circuit yet; other mistakes have been told.
            self.elements(&env, &at).unwrap_or_default()
        };
        if self.catalog.rows.is_empty() { vec![of(&Row::new())] } else { self.catalog.rows.iter().map(of).collect() }
    }

    pub fn row_infos(&self) -> Vec<RowInfo> {
        let of = |row: &Row| {
            let mut info = RowInfo { footprint: row.get("footprint").map(ToString::to_string), ..RowInfo::default() };
            for (column, v) in row.iter().filter(|(c, _)| !ORDERING.contains(&c.as_str())) {
                match self.in_unit(column, v) {
                    ParamValue::Num(q) => info.numbers.push((column.clone(), q)),
                    ParamValue::Text(t) => info.texts.push(t),
                }
            }
            info
        };
        self.catalog.rows.iter().map(of).collect()
    }

    /// Each product of a family with the numbers by which it differs from the others.
    pub fn products(&self) -> Vec<String> {
        let one = |row: &Row| {
            let name = row.get("mpn").map_or(String::new(), |v| format!("{v}: "));
            let told = |c: &String| row.get(c).map(|v| format!("{c} {}", self.in_unit(c, v)));
            name + &self.catalog.columns.iter().filter(|c| self.differ_in.contains(*c)).filter_map(told).collect::<Vec<_>>().join(", ")
        };
        if self.differ_in.is_empty() { Vec::new() } else { self.catalog.rows.iter().map(one).collect() }
    }

    /// The row's own unit-less number inherits the parameter's unit.
    fn in_unit(&self, column: &str, v: &ParamValue) -> ParamValue {
        let unit = self.params.iter().find(|p| p.name == *column).and_then(|p| p.unit);
        match (v, unit) {
            (ParamValue::Num(q), Some(u)) => ParamValue::Num(Quantity::new(q.value, u)),
            (v, _) => v.clone(),
        }
    }

    /// Distinct catalog values of the principal parameter, ascending.
    pub fn values(&self) -> Vec<f64> {
        let Some(p) = self.params.first() else { return Vec::new() };
        let mut v: Vec<f64> = self
            .catalog
            .rows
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
            let mut params: BTreeMap<String, f64> = t.kind.params().iter().map(|(k, d)| (k.to_string(), d.unwrap_or(0.0))).collect();
            let mut bind = BTreeMap::new();
            for (key, expr, span) in &t.params {
                let v = match expr {
                    Expr::Number(v) => *v,
                    Expr::Name(name) => {
                        let stimulus = self.def.stimuli.iter().find(|s| s.name == *name);
                        match (stimulus, env.get(name)) {
                            (Some(s), _) => {
                                bind.insert(key.clone(), name.clone());
                                let from = self.starts.iter().find(|(i, _)| self.def.stimuli[*i].name == *name);
                                match from.and_then(|(_, param)| env.get(param)) {
                                    Some(ParamValue::Num(q)) => q.value,
                                    _ => s.default.value,
                                }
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
                if let Some(wanted) = t.kind.impossible(key, v) {
                    let text = format!("`{key}` of {} is {}, it has to be {wanted}", t.name, format_si(v, t.kind.param_unit(key)));
                    return Err(Diag::error("E021", text).at(span));
                }
                params.insert(key.clone(), v);
            }
            let mut element = Element { name: t.name.clone(), kind: t.kind, nodes: t.nodes.clone(), params, bind };
            if let Some((name, span)) = &t.only {
                match env.get(name) {
                    Some(ParamValue::Num(q)) if q.value != 0.0 => {}
                    Some(ParamValue::Num(_)) => element.leave_out(),
                    _ => return Err(Diag::error("E040", format!("`{name}` is no parameter with a number")).at(span)),
                }
            }
            out.push(element);
        }
        Ok(out)
    }
}

pub fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs())
}

/// `100:0.0012 1000:0.0009`.
pub fn price_breaks(text: &str) -> Result<Vec<(u32, f64)>, String> {
    let mut out = Vec::new();
    for item in text.split_whitespace() {
        let (q, p) = item.split_once(':').ok_or_else(|| format!("`{item}` is not `quantity:price`"))?;
        let bad = |_| format!("`{item}` is not `quantity:price`");
        out.push((q.parse().map_err(|_| bad(()))?, p.parse().map_err(|_| bad(()))?));
    }
    out.sort_by_key(|(q, _)| *q);
    is_price(&out)?;
    Ok(out)
}

/// Any limit of the cost holds with a price below zero, or with one that is no number.
fn is_price(breaks: &[(u32, f64)]) -> Result<(), String> {
    match breaks.iter().find(|(_, usd)| !(usd.is_finite() && *usd > 0.0)) {
        Some((_, usd)) => Err(format!("{usd} USD is no price")),
        None => Ok(()),
    }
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
    s.supplier = text("supplier").or(s.supplier.take());
    s.datasheet = text("datasheet").or(s.datasheet.take());
    s.as_of = text("as_of").or(s.as_of.take());
    match row.get("usd") {
        Some(ParamValue::Num(q)) => s.price_usd = vec![(1, q.value)],
        Some(ParamValue::Text(t)) => s.price_usd = price_breaks(t)?,
        None => {}
    }
    is_price(&s.price_usd)?;
    match row.get("basic") {
        Some(ParamValue::Num(q)) if q.value == 0.0 || q.value == 1.0 => s.basic = q.value == 1.0,
        Some(v) => return Err(format!("the column `basic` says 1 or 0, not `{v}`")),
        None => {}
    }
    match row.get("cpl") {
        Some(ParamValue::Num(q)) if matches!(q.unit, Unit::Degree | Unit::One) => {
            s.cpl = Some(CplFrame { rot_deg: q.value, ..Default::default() });
        }
        Some(v) => {
            // `90deg seen`
            let words = v.to_string();
            let read = words.split_once(' ').and_then(|(angle, proof)| {
                let proof = match proof.trim() {
                    "seen" => CplProof::Seen,
                    "alike" => CplProof::Alike,
                    "guessed" => CplProof::Guessed,
                    _ => return None,
                };
                let q = Quantity::parse(angle).ok().filter(|q| matches!(q.unit, Unit::Degree | Unit::One))?;
                Some(CplFrame { rot_deg: q.value, proof, ..Default::default() })
            });
            s.cpl = Some(read.ok_or_else(|| format!("`{v}` is no angle for the column `cpl`, such as `90deg` or `90deg seen`"))?);
        }
        None => {}
    }
    if let Some(v) = text("lifecycle") {
        s.lifecycle = lookup(LIFECYCLES, &v).ok_or_else(|| format!("unknown lifecycle `{v}`"))?;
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
        let t = part_template(
            &name,
            n.block.as_ref().unwrap(),
            &PackageFiles { own: &pkg, registry: &Registry::default(), uses: &[], footprints: &BTreeMap::new() },
            "1.0.0",
            &mut d,
        );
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
        source { cpl 0deg }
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

    /// The Raspberry Pi Camera Module 3, by its product brief of June 2024, pages 3 to 5.
    const EYE: &str = r#"part Eye {
        class sensor
        pin 1 GND ground
        source { cpl 0deg }
        footprint "E" { pad 1 rect 1mm x 1mm at 0mm 0mm }
        lens {
            at 0mm 2.47mm 6.98mm
            looks z up y
            view 66deg x 41deg
            pixels 4608 x 2592
            mode 1920 x 1080 at 50Hz
            mode 640 x 480 at 120Hz view 50deg x 38deg
            sharp 100mm..
            light 16lxs noise 0.98% gain ..16
        }
    }"#;

    #[test]
    fn a_camera_says_what_it_sees() {
        let (t, d) = template(EYE, &[]);
        assert!(d.0.is_empty(), "{:#?}", d.0);
        let l = t.def.lens.unwrap();
        assert_eq!((l.out, l.up, l.view_deg, l.pixels), ((0.0, 0.0, 1.0), (0.0, 1.0, 0.0), (66.0, 41.0), (4608, 2592)));
        assert_eq!((l.modes[0].pixels, l.modes[0].hertz, l.modes[0].view_deg), ((1920, 1080), 50.0, None));
        assert_eq!(l.modes[1].view_deg, Some((50.0, 38.0)));
        assert_eq!(l.sharp_mm.map(|(near, far)| (near.round(), far)), Some((100.0, None)));
        let light = l.light.unwrap();
        assert_eq!((light.white_lxs, (light.noise * 1e4).round(), light.gain_max), (16.0, 98.0, 16.0));
        let l = template(&EYE.replace("looks z up y", "looks back x up back z"), &[]).0.def.lens.unwrap();
        assert_eq!((l.out, l.up), ((-1.0, 0.0, 0.0), (0.0, 0.0, -1.0)));
        // A bought module on a cable, whose maker does not name the contacts.
        let bare = EYE.replace("pin 1 GND ground", "off-board").replace(r#"footprint "E" { pad 1 rect 1mm x 1mm at 0mm 0mm }"#, "");
        let bare = bare.replace("cpl 0deg", r#"supplier "Shop""#);
        assert_eq!(template(&bare, &[]).1.0.iter().map(|d| &d.message).collect::<Vec<_>>(), Vec::<&String>::new());
        let soldered = bare.replace("off-board", "");
        assert!(template(&soldered, &[]).1.0.iter().any(|d| d.message == "part Eye has no pins"));
    }

    #[test]
    fn a_display_says_how_many_pixels_it_has() {
        let glass = r#"part Glass {
            class display
            screen 122 x 250
            pin 1 GND ground
            source { cpl 0deg }
            footprint "E" { pad 1 rect 1mm x 1mm at 0mm 0mm }
        }"#;
        let (t, d) = template(glass, &[]);
        assert!(d.0.is_empty(), "{:#?}", d.0);
        assert_eq!(t.def.screen, Some((122, 250)));
        assert_eq!(template(&glass.replace("screen 122 x 250", ""), &[]).0.def.screen, None);
        for (old, new, code) in [
            ("122 x 250", "122", "E021"),
            ("122 x 250", "0 x 250", "E021"),
            ("122 x 250", "122 x 250 x 2", "E021"),
            ("122 x 250", "122 x 250\nscreen 1 x 1", "E041"),
            ("class display", "class sensor", "E022"),
        ] {
            let found = template(&glass.replace(old, new), &[]).1;
            assert!(found.0.iter().any(|d| d.code == code), "{new}: {:#?}", found.0);
        }
    }

    #[test]
    fn a_lens_without_a_way_to_look_is_none() {
        for (old, new, code) in [
            ("looks z up y", "", "E022"),
            ("gain ..16", "gain 2..16", "E021"),
            ("gain ..16", "gain 16", "E021"),
            ("16lxs", "16lx", "E021"),
            ("looks z up y", "looks z up back z", "E021"),
            ("view 66deg x 41deg", "", "E022"),
            ("view 66deg x 41deg", "view 41deg x 66deg", "E022"),
            ("view 66deg x 41deg", "view 66deg x 180deg", "E021"),
            ("pixels 4608 x 2592", "pixels 0 x 2592", "E021"),
            ("at 0mm 2.47mm 6.98mm", "", "E022"),
            ("mode 1920 x 1080 at 50Hz", "mode 1920 x 1080", "E021"),
            ("sharp 100mm..", "sharp 100mm..; sharp 50mm..", "E041"),
            ("sharp 100mm..", "zoom 2", "E020"),
        ] {
            let (_, d) = template(&EYE.replace(old, new), &[]);
            assert!(d.0.len() == 1 && d.0[0].code == code, "{old} -> {new}: {:#?}", d.0);
        }
    }

    #[test]
    fn a_price_is_more_than_nothing() {
        for usd in ["-1", "0", "100:nan", "100:0.002 1000:-1", "free"] {
            let (_, d) = template(RES, &[("c.csv", &CSV.replace("100:0.002 1000:0.001", usd))]);
            assert!(d.0.len() == 1 && d.0[0].code == "E023", "{usd}: {:#?}", d.0);
        }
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

    /// Whoever orders a sensor gives its number, not the share of light its window lets in.
    #[test]
    fn what_a_part_is_asked_for_by() {
        let source = RES.replace("param value resistance", "param value ratio 33%").replace("catalog \"c.csv\"", "");
        let (t, d) = template(&source.replace("model { resistor r A B ohms value }", ""), &[]);
        assert!(d.0.is_empty(), "{:#?}", d.0);
        let r = t.resolve(&args(""), &at(), &BTreeMap::new()).unwrap();
        assert_eq!((r.value, r.params["value"].to_string()), (None, "33%".into()));
        // A resistor is called by its value, a chip with a number of its own by that number.
        let own = RES.replace("catalog \"c.csv\"", "").replace("cpl 0deg", "cpl 0deg; mpn \"ONE\"");
        let value = |text: &str| {
            let (t, d) = template(text, &[]);
            assert!(d.0.is_empty(), "{:#?}", d.0);
            t.resolve(&args("1k"), &at(), &BTreeMap::new()).unwrap().value.map(|q| q.to_string())
        };
        assert_eq!(value(&own), Some("1kΩ".into()));
        assert_eq!(value(&own.replace("class resistor", "class other")), None);
    }

    /// Whether somebody has seen it in the preview belongs to one number, not to its family.
    #[test]
    fn a_row_says_who_has_seen_its_angle() {
        let csv = |cpl: [&str; 3]| {
            let mut lines = CSV.lines().zip(["cpl", cpl[0], cpl[1], cpl[2]]).map(|(l, c)| format!("{l},{c}\n"));
            lines.by_ref().collect::<String>()
        };
        let (t, d) = template(RES, &[("c.csv", &csv(["0deg seen", "90deg alike", "270deg"]))]);
        assert!(d.0.is_empty(), "{:#?}", d.0);
        let angle = |what: &str| t.resolve(&args(what), &at(), &BTreeMap::new()).unwrap().source.cpl.map(|c| (c.rot_deg, c.proof));
        assert_eq!(angle("1k"), Some((0.0, CplProof::Seen)));
        assert_eq!(angle("1k, watts: 120mW"), Some((90.0, CplProof::Alike)));
        assert_eq!(angle("4.7k"), Some((270.0, CplProof::Compared)));
        for wrong in ["seen", "0deg sene", "0deg seen alike", "1mm seen", "upright"] {
            let (_, d) = template(RES, &[("c.csv", &csv(["0deg", "0deg", wrong]))]);
            assert!(d.0.len() == 1 && d.0[0].code == "E023", "{wrong}: {:#?}", d.0);
        }
    }

    #[test]
    fn a_catalog_says_nothing_that_nobody_understands() {
        for (from, to, told) in [
            (",C1,0.002,1", ",C1,0.002,yes", "line 2: the column `basic` says 1 or 0, not `yes`"),
            (",C2,0.004,1", ",C2,cheap,1", "line 3: `cheap` is not `quantity:price`"),
            ("4.7k,100mW,0603", "4.7k,100mW,0402", "line 4 names the unknown footprint 0402"),
            ("4.7k,100mW", "4.7V,100mW", "line 4 needs a resistance in the column `value`"),
        ] {
            assert!(CSV.contains(from));
            let found = template(RES, &[("c.csv", &CSV.replace(from, to))]).1;
            assert_eq!(
                found.0.iter().map(|d| (d.code.as_str(), d.message.as_str())).collect::<Vec<_>>(),
                [("E023", &*format!("c.csv: {told}"))]
            );
        }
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

    /// What an adapter gives until somebody changes it is what it was bought for.
    #[test]
    fn a_stimulus_begins_with_a_parameter() {
        let part = |start: &str| {
            template(
                &format!(
                    r#"part Brick {{ class harness; pin 1 P power-out; pin 2 N ground
                       param volts voltage 12V
                       param name text
                       stimulus level {start} 0V..60V "its voltage"
                       model {{ supply s P N volts level ohms 1ohm }} }}"#
                ),
                &[],
            )
        };
        let (t, d) = part("volts");
        assert!(d.0.is_empty(), "{:#?}", d.0);
        let t = Rc::new(t);
        let of = |given: &str| t.resolve(&args(given), &at(), &BTreeMap::new());
        for (given, volts) in [("12V, name: \"a\"", 12.0), ("24V, name: \"a\"", 24.0)] {
            let r = of(given).unwrap();
            assert_eq!((r.elements[0].params["volts"], r.elements[0].bind["volts"].as_str()), (volts, "level"));
            assert_eq!(t.with_starts(&r.params).def.stimuli[0].default.value, volts);
        }
        let e = of("90V, name: \"a\"").unwrap_err();
        assert!(e.code == "E021" && e.message.contains("`level` begins with it"), "{e:?}");
        for wrong in ["amps", "name"] {
            assert_eq!(part(wrong).1.0[0].code, "E021", "{wrong}");
        }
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
    fn an_element_may_be_there_only_for_who_asks() {
        let of = |only: &str| {
            let model = format!("model {{ resistor r IN N ohms 1kohm only {only} switch s IN A closed 0 only {only} }}");
            let model = model.replace(" switch", "\n switch");
            template(&format!("part Amp {{ class harness; pin 1 A passive; pin 2 N ground\n param wired number 0\n {model} }}"), &[])
        };
        let (t, d) = of("wired");
        assert!(d.0.is_empty(), "{:#?}", d.0);
        let ends = |given: &str| {
            let r = t.resolve(&args(given), &at(), &BTreeMap::new()).unwrap();
            assert_eq!((r.elements.len(), r.elements[1].params["roff"]), (2, 1e9));
            assert_eq!(r.elements.iter().map(|e| e.is_left_out()).collect::<Vec<_>>(), [given == "wired: 0"; 2]);
            r.elements[1].nodes.clone()
        };
        let inside = |n: &str| Node::Internal(n.into());
        assert_eq!(ends("wired: 1"), [inside("IN"), Node::Pin(0)]);
        assert_eq!(ends("wired: 0"), [inside("s.open"), inside("s.open")]);
        let t = of("wird").0;
        assert_eq!(t.resolve(&args("wired: 1"), &at(), &BTreeMap::new()).err().map(|e| e.code), Some("E040".into()));
    }

    #[test]
    fn what_the_world_does_to_a_part() {
        let read = |stimulus: &str| {
            let (t, d) = template(&format!("part Eye {{ class sensor; pin 1 A passive\n stimulus {stimulus} }}"), &[]);
            t.def.stimuli.first().cloned().ok_or_else(|| d.0[0].clone())
        };
        let light = read(r#"lux 0 0..65535 bench 100..1000 "light on it""#).unwrap();
        assert_eq!((light.range, light.bench), (Some(Range::new(0.0, 65535.0)), Some(Range::new(100.0, 1000.0))));
        assert_eq!((light.default.value, &light.brief[..]), (0.0, "light on it"));
        assert_eq!(read(r#"lux 0 0..1 "light on it""#).unwrap().bench, None);
        for lacking in ["lux 0", "lux 0 0..1", "lux 0 bench", r#"lux 0 "light on it""#] {
            assert_eq!(read(lacking).unwrap_err().code, "E022", "{lacking}");
        }
        let asked = read(r#"lux 0 0..65535 "light on it" ask "light on the bench" "台面照度" within 50"#).unwrap().ask.unwrap();
        assert_eq!((&asked.what[..], &asked.what_zh[..], asked.within), ("light on the bench", "台面照度", 50.0));
        for wrong in [
            r#"ask "light""#,
            r#"ask "light" "光""#,
            r#"ask "light" "光" within"#,
            r#"ask "light" "光" within 1V"#,
            r#"ask "light" "光" within -1"#,
        ] {
            assert_eq!(read(&format!("lux 0 0..65535 \"light on it\" {wrong}")).unwrap_err().code, "E021", "{wrong}");
        }
        let held = read(r#"gap 60 5..100 "to the magnet" hand "Hold the magnet at {}." "把磁铁放在 {} 处。""#).unwrap().hand.unwrap();
        assert_eq!((&held.does[..], &held.does_zh[..]), ("Hold the magnet at {}.", "把磁铁放在 {} 处。"));
        assert_eq!(read(r#"gap 60 5..100 "to the magnet" hand "Hold it.""#).unwrap_err().code, "E021");
        assert!(!light.passing && !light.differs);
        assert!(read(r#"slots 1000 900..1100 bench 950..1050 differs "how wide they are""#).unwrap().differs);
        assert!(!light.aside && read(r#"ohms 1000 300..1500 aside "of this bar""#).unwrap().aside);
        assert_eq!(read(r#"lux 0 0..1 passing "a hand over it""#).unwrap_err().code, "E021");
        let (host, _) = template(r#"part Host { class harness; pin 1 A passive; stimulus open 1 0..1 passing "its program runs" }"#, &[]);
        assert!(host.def.stimuli[0].passing);
        assert_eq!(read(r#"lux 0 0..1 instrument "a lamp""#).unwrap_err().code, "E021");
        // Not for what sits on the board, whatever else it says; but a motor may be warm when a test begins.
        assert_eq!(read(r#"lux 0 0..1 instrument aside "a lamp""#).unwrap_err().code, "E021");
        let motor = r#"part Motor { class motor; off-board; pin 1 A passive; stimulus iron 0 0..9 instrument aside "how warm" }"#;
        assert!(template(motor, &[]).0.def.stimuli[0].instrument);
        assert_eq!(template(&motor.replace("aside ", ""), &[]).1.0[0].code, "E021");
        let both = r#"part Host { class harness; pin 1 A passive; stimulus open 1 0..1 passing differs "its program runs" }"#;
        assert_eq!(template(both, &[]).1.0[0].code, "E021");
        let (load, _) =
            template(r#"part Load { class harness; pin 1 A passive; stimulus amps 0A 0A..9A instrument "what it draws" }"#, &[]);
        assert!(load.def.stimuli[0].instrument && !load.def.stimuli[0].passing);
        let cell = |off: &str| {
            format!("part Cell {{ class battery; {off} pin 1 A passive; stimulus turned 0 0..1 passing \"the wrong way round\" }}")
        };
        assert!(template(&cell("off-board;"), &[]).0.def.stimuli[0].passing);
        assert_eq!(template(&cell(""), &[]).1.0[0].code, "E021");
        let both = r#"part Load { class harness; pin 1 A passive; stimulus shorted 0 0..1 passing instrument "a short" }"#;
        let both = &template(both, &[]).0.def.stimuli[0];
        assert!(both.instrument && both.passing);
        for wrong in ["lux 2 0..1", "lux 0 0..65535 bench 100..", "lux 0 0..65535 bench -5..1000", "lux 0 0..65535 bench 1V..2V"] {
            assert_eq!(read(wrong).unwrap_err().code, "E021", "{wrong}");
        }
    }

    /// Whoever looks for what feeds a device looks for pins that say so.
    #[test]
    fn a_battery_that_nobody_knows_of() {
        let cell = |kind: &str, plus: &str, more: &str| {
            let v = "v0 3V v20 3.5V v40 3.7V v60 3.8V v80 4V v100 4.2V ohms 0.1ohm coulombs 1800";
            template(
                &format!("part Cell {{ class battery; brief \"Cell\"; pin 1 P {kind}; pin 2 N passive; model {{ battery c {plus} N {v}; {more} }} }}"),
                &[],
            )
            .1
        };
        let wrong = |d: &Diags| d.0.iter().any(|d| d.code == "E021" && d.message.contains("battery `c`") && d.help.is_some());
        let through = "resistor r CELL P ohms 1mohm";
        for (plus, more) in [("P", ""), ("CELL", through)] {
            assert!(wrong(&cell("passive", plus, more)), "{plus}");
            let good = cell("power-out", plus, more);
            assert!(!wrong(&good), "{plus}: {good:?}");
        }
    }

    /// The first eight addresses and the last eight mean something else on every bus.
    #[test]
    fn addresses_of_devices() {
        for (address, right) in [("0x00", false), ("0x07", false), ("0x08", true), ("0x77", true), ("0x78", false), ("0x80", false)] {
            let source = format!("part P {{ class ic\npin 1 A bidir\npin 2 B bidir\nport i2c I2C {{ sda A; scl B; address {address} }} }}");
            let found = template(&source, &[]).1;
            assert_eq!(found.0.iter().any(|d| d.code == "E021" && d.message.contains(address)), !right, "{address}: {found:?}");
        }
    }

    #[test]
    fn what_whoever_orders_has_to_know() {
        let source = |words: &str| {
            let text = format!(
                r#"part U {{ class logic; pin 1 A passive; pin 2 B passive
                   footprint "f" {{ pad 1 rect 1mm x 1mm at -1mm 0mm; pad 2 rect 1mm x 1mm at 1mm 0mm }}
                   source {{ maker "M"; mpn "N"; lcsc "C1"; {words} }} }}"#
            );
            let (t, d) = template(&text, &[]);
            assert!(d.0.is_empty(), "{:#?}", d.0);
            t.resolve(&[], &at(), &BTreeMap::new()).unwrap().source
        };
        let s = source(r#"cpl 90deg at 1mm 2mm seen; look-for "its ear"; bake; fitting "Not too hot.""#);
        assert_eq!(s.cpl, Some(CplFrame { x_mm: 1.0, y_mm: 2.0, rot_deg: 90.0, proof: CplProof::Seen }));
        assert_eq!((s.look_for.as_deref(), s.bake, s.fitting.as_deref()), (Some("its ear"), true, Some("Not too hot.")));
        assert_eq!(source("cpl 0deg; handling once no-wash").handling, [Handling::Once, Handling::NoWash]);
        assert_eq!(source("cpl 90deg alike").cpl.unwrap().proof, CplProof::Alike);
        assert_eq!(source("cpl 90deg").cpl.unwrap().proof, CplProof::Compared);
    }

    #[test]
    fn dual_row_numbering_goes_round() {
        let (t, d) = template(
            r#"part U { class logic; pin 1 A passive; pin 2 B passive; pin 3 C passive; pin 4 D passive
               footprint "so4" { dual 4 pitch 1mm span 5mm pad 1mm x 0.5mm } }"#,
            &[],
        );
        assert!(d.0.is_empty(), "{:#?}", d.0);
        let p: Vec<(f64, f64)> = t.def.footprints[0].pads.iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(p, [(-2.5, 0.5), (-2.5, -0.5), (2.5, -0.5), (2.5, 0.5)]);
    }

    #[test]
    fn a_circle_has_one_diameter() {
        let pad = |size: &str| {
            let text = RES.replace(
                "pad 1 roundrect 1mm x 1.4mm at -0.9mm 0mm",
                &format!("body 2mm x 1.2mm x 1mm leads 3mm; pad 1 tht {size} at -0.9mm 0mm drill 0.6mm"),
            );
            assert_ne!(text, RES);
            let (t, d) = template(&text, &[("c.csv", CSV)]);
            let told: Vec<String> = d.0.iter().map(|d| d.message.clone()).collect();
            (told, t.def.footprints[1].pads.first().map(|p| (p.w, p.h, p.x)))
        };
        assert_eq!(pad("circle 1.2mm"), (vec![], Some((1.2, 1.2, -0.9))));
        assert_eq!(pad("circle 1.2mm x 1.2mm"), pad("circle 1.2mm"));
        assert!(!pad("rect 1.2mm").0.is_empty());
    }

    #[test]
    fn pads_and_pins_must_match() {
        let (_, d) = template(
            r#"part U { class logic; pin 1 A passive; pin 3 B passive supply VX
               footprint "f" { pad 1 rect 1mm x 1mm at 0mm 0mm; pad 2 rect 1mm x 1mm at 2mm 0mm } }"#,
            &[],
        );
        let m: Vec<&str> = d.0.iter().map(|d| d.message.as_str()).collect();
        assert!(m.iter().any(|m| m.contains("no pad 3 for pin B")), "{m:?}");
        assert!(m.iter().any(|m| m.contains("pad 2 of footprint f belongs to no pin")), "{m:?}");
        assert!(m.iter().any(|m| m.contains("unknown supply VX")), "{m:?}");
    }

    #[test]
    fn a_pin_counts_from_a_ground_of_the_part() {
        let told = |pins: &str| {
            let (t, d) = template(
                &format!(
                    r#"part U {{ class other; pin 1 GND1 ground; pin 2 GND2 ground; pin 3 V power-in {pins}
                   footprint "f" {{ pad 1 rect 1mm x 1mm at 0mm 0mm; pad 2 rect 1mm x 1mm at 2mm 0mm; pad 3 rect 1mm x 1mm at 4mm 0mm }} }}"#
                ),
                &[],
            );
            (d.0.iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("; "), t.def.pins.last().and_then(|p| p.against.clone()))
        };
        assert_eq!(told("against GND2"), (String::new(), Some("GND2".into())));
        assert_eq!(told(""), (String::new(), None));
        assert!(told("against V").0.contains("pin V counts from V, which is no ground pin of this part"));
        assert!(told("against GND3").0.contains("which is no ground pin"));
        assert!(told("; pin 4 GND3 ground against GND1").0.contains("`against` at a pin that is no ground"));
    }

    /// A motor on its bracket, a cell under its strap.
    #[test]
    fn a_part_may_stand_in_holes_only() {
        let part = |rest: &str| {
            let text = format!(r#"part U {{ class other; {rest} }}"#);
            template(&text, &[]).1.0.iter().map(|d| d.message.clone()).collect::<Vec<_>>()
        };
        assert_eq!(part(r#"footprint "f" { hole 3.2mm at -5mm 0mm; hole 3.2mm at 5mm 0mm }"#), Vec::<String>::new());
        // Between the holes there is room below a body that hangs.
        let room = |body: &str| {
            let text = format!(r#"part U {{ class other; footprint "f" {{ hole 3mm at -5mm 0mm; hole 3mm at 5mm 0mm }}; body {body} }}"#);
            template(&text, &[]).0.def.footprints[0].courtyard.width()
        };
        assert_eq!((room("20mm x 4mm x 5mm"), room("20mm x 4mm x 5mm at 0mm 0mm 3.5mm")), (20.5, 3.5));
        assert!(part(r#"footprint "f" { }"#).contains(&"part U has no pins".to_string()));
        assert!(
            part(r#"footprint "f" { hole 3.2mm at 0mm 0mm; pad 1 rect 1mm x 1mm at 4mm 0mm }"#).contains(&"part U has no pins".to_string())
        );
    }

    /// An encoder on a board sees a magnet that stands on the shaft of a motor.
    #[test]
    fn a_shaft_has_no_pad() {
        let part = |pads: &str| {
            let text = format!(
                r#"part U {{ class sensor; pin 1 A passive; pin 2 SHAFT analog; port shaft SHAFT {{ shaft SHAFT }}
                   footprint "f" {{ {pads} }} }}"#
            );
            template(&text, &[]).1.0.iter().map(|d| d.message.clone()).collect::<Vec<_>>()
        };
        let one = "pad 1 rect 1mm x 1mm at 0mm 0mm";
        assert_eq!(part(one), Vec::<String>::new());
        let both = part(&format!("{one}; pad 2 rect 1mm x 1mm at 2mm 0mm"));
        assert_eq!(both, ["pin SHAFT is a shaft, which has no pad; footprint f has one"]);
    }
}
