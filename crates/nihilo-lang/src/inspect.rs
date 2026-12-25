//! What a package offers, without using it: for `nihilo explain` and
//! `nihilo add`, and for agents choosing between packages.

use crate::elab::{Elab, TypeDef};
use crate::parser::{Arg, Node as Syntax, StmtKind, parse};
use crate::partdef::{Param, ParamValue};
use crate::project::Project;
use nihilo_ir::{Diags, Element, NetKind, PartClass, PartDef, Quantity, Sourcing, Span, Unit, format_si};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PackageInfo {
    pub path: String,
    pub version: String,
    pub brief: String,
    pub parts: Vec<PartInfo>,
    pub modules: Vec<ModuleInfo>,
    /// What firmware gets from the package whatever the parts are.
    pub drivers: Vec<String>,
    /// Models, drivers, catalogs.
    pub files: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PartInfo {
    pub def: PartDef,
    /// What of it no scenario shows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsimulated: Option<&'static str>,
    pub params: Vec<ParamInfo>,
    /// Values on stock, when the part has a catalog.
    pub values: Vec<String>,
    /// How to order it; for a part with a catalog see `values`.
    pub source: Sourcing,
    /// The same for every row of the catalog, with its line in the file.
    #[serde(skip)]
    pub rows: Vec<(usize, Sourcing)>,
    /// The products of a family, each with the numbers that are its own; `def` is the first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub products: Vec<String>,
    /// The parts of a family in the order of `rows`; empty if they differ in nothing.
    #[serde(skip)]
    pub variants: Vec<PartDef>,
    /// What else the rows say, in the order of `rows`.
    #[serde(skip)]
    pub numbers: Vec<RowInfo>,
    /// The circuit inside: that of every row, or the only one.
    #[serde(skip)]
    pub elements: Vec<Vec<Element>>,
}

/// A row of a catalog without what says how to order it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowInfo {
    pub footprint: Option<String>,
    pub numbers: Vec<(String, Quantity)>,
    /// `X7R`, ..
    pub texts: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ParamInfo {
    pub name: String,
    /// `resistance`, `voltage`, .. or `text`.
    pub kind: String,
    pub default: Option<String>,
    /// The catalog supplies at least this much.
    pub at_least: bool,
    /// What it does, if the package says so.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub brief: String,
}

/// Several parts wired together, used like one.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ModuleInfo {
    pub name: String,
    pub brief: String,
    pub params: Vec<ParamInfo>,
    pub ports: Vec<ModulePort>,
    /// Names and types of the parts inside.
    pub parts: Vec<(String, String)>,
    /// What it asks of the layout, as the package writes it: `cin near ldo.VIN within 3mm`.
    pub places: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ModulePort {
    pub name: String,
    /// `None` for a bundle of wires.
    pub net: Option<NetKind>,
    /// Nominal voltage of a supply.
    pub volts: Option<f64>,
    /// `usb`, `i2c`, .. for a bundle, with its wires in `roles`.
    pub interface: Option<String>,
    pub roles: Vec<String>,
}

impl PackageInfo {
    /// The headers that firmware includes.
    pub fn headers(&self) -> impl Iterator<Item = &String> {
        self.drivers.iter().chain(self.parts.iter().flat_map(|p| &p.def.drivers)).filter(|f| f.ends_with(".h"))
    }
    /// Every type the package defines.
    pub fn types(&self) -> impl Iterator<Item = &str> {
        self.modules.iter().map(|m| m.name.as_str()).chain(self.parts.iter().map(|p| p.def.name.as_str()))
    }
}

/// Reads one package of the project's registry.
pub fn describe(project: &Project, path: &str) -> Result<PackageInfo, Diags> {
    let mut e = Elab::new(project);
    e.require_package(path);
    if e.diags.has_errors() { Err(e.diags) } else { Ok(info(project, &e, path)) }
}

/// [`describe`] for every package of the project's registry, in the order of their paths. A package that many others use is
/// read once.
pub fn describe_all(project: &Project) -> impl Iterator<Item = (&str, Result<PackageInfo, Diags>)> {
    let mut e = Elab::new(project);
    project.registry.paths().map(move |path| {
        e.require_package(path);
        if e.diags.has_errors() {
            // What was found wrong may lie in a package that this one uses. The next ones begin without it.
            e = Elab::new(project);
            return (path, describe(project, path));
        }
        (path, Ok(info(project, &e, path)))
    })
}

/// What a package says that has been read without an error.
fn info(project: &Project, e: &Elab, path: &str) -> PackageInfo {
    let package = project.registry.get(path).expect("it was just loaded");
    let mut info = PackageInfo {
        path: path.to_string(),
        version: e.locked[path].version.clone(),
        brief: brief(package.text("package.nhl").unwrap_or_default()),
        parts: Vec::new(),
        modules: Vec::new(),
        drivers: e.libraries.get(path).cloned().unwrap_or_default(),
        files: package.files.keys().filter(|f| *f != "package.nhl").cloned().collect(),
    };
    for ty in e.types.get(path).into_iter().flat_map(|t| t.values()) {
        match ty {
            TypeDef::Part(t) => {
                let unit = t.params.first().and_then(|p| p.unit).unwrap_or(Unit::One);
                info.parts.push(PartInfo {
                    def: t.def.clone(),
                    unsimulated: (t.def.class == PartClass::Mcu && t.def.behavior.is_none()).then_some("firmware not simulated"),
                    params: t.params.iter().map(param).collect(),
                    values: t.values().iter().map(|v| format_si(*v, unit)).collect(),
                    source: t.source.clone(),
                    rows: t.row_sources(),
                    products: t.products(),
                    variants: t.variants.to_vec(),
                    numbers: t.row_infos(),
                    elements: t.circuits(),
                });
            }
            TypeDef::Module(m) => {
                let mut module = ModuleInfo {
                    name: m.name.clone(),
                    brief: String::new(),
                    params: m.params.iter().map(param).collect(),
                    ports: Vec::new(),
                    parts: Vec::new(),
                    places: Vec::new(),
                };
                for s in &m.block {
                    match &s.kind {
                        StmtKind::Node(n) if n.head.text == "brief" => module.brief = first_text(n),
                        StmtKind::Node(n) if n.head.text == "port" => module.ports.extend(port(n)),
                        StmtKind::Node(n) if n.head.text == "layout" => {
                            let source = package.text("package.nhl").unwrap_or_default();
                            let places =
                                n.block.iter().flatten().filter(|p| matches!(&p.kind, StmtKind::Node(p) if p.head.text == "place"));
                            module.places.extend(places.map(|p| written(source, &p.span).trim_start_matches("place").trim().to_string()));
                        }
                        StmtKind::Instance(i) => module.parts.push((i.name.text.clone(), i.ty.text.clone())),
                        StmtKind::Chain(elems) => module.parts.extend(elems.iter().filter_map(|e| match e {
                            crate::parser::Elem::Instance(i) => Some((i.name.text.clone(), i.ty.text.clone())),
                            _ => None,
                        })),
                        _ => {}
                    }
                }
                info.modules.push(module);
            }
        }
    }
    info
}

/// The one line that says what a package is for.
pub fn brief(text: &str) -> String {
    let nodes = parse("", text, &mut Diags::default());
    let found = nodes.iter().find_map(|s| match &s.kind {
        StmtKind::Node(n) if n.head.text == "brief" => Some(first_text(n)),
        _ => None,
    });
    found.unwrap_or_default()
}

/// What stands at a place that does not go over several lines.
fn written(text: &str, at: &Span) -> String {
    let line = nihilo_ir::lines(text.trim_start_matches('\u{feff}')).nth(at.line as usize - 1).unwrap_or_default();
    let from = at.col as usize - 1;
    let to = if at.end_line == at.line { at.end_col as usize - 1 } else { usize::MAX };
    line.chars().take(to).skip(from).collect()
}

fn first_text(n: &Syntax) -> String {
    n.args.first().and_then(Arg::str).unwrap_or_default().to_string()
}

fn param(p: &Param) -> ParamInfo {
    ParamInfo {
        name: p.name.clone(),
        kind: p.unit.map_or("text", Unit::noun).to_string(),
        default: p.default.as_ref().map(|d| match d {
            ParamValue::Num(q) => format_si(q.value, q.unit),
            ParamValue::Text(t) => t.clone(),
        }),
        at_least: p.at_least,
        brief: p.brief.clone(),
    }
}

/// `port v3v3 3.3V`, `port gnd ground`, `port drive`, `port cable USB { .. }`.
fn port(n: &Syntax) -> Option<ModulePort> {
    let name = n.args.first()?.word()?.to_string();
    let second = n.args.get(1);
    let mut p = ModulePort { name, net: None, volts: None, interface: None, roles: Vec::new() };
    if let Some(block) = &n.block {
        p.interface = second?.word().map(str::to_ascii_lowercase);
        p.roles = block
            .iter()
            .filter_map(|s| match &s.kind {
                StmtKind::Node(r) => Some(r.head.text.clone()),
                _ => None,
            })
            .collect();
    } else {
        p.volts = second.and_then(Arg::num).map(|q| q.value);
        p.net = Some(match second.and_then(Arg::word) {
            Some("ground") => NetKind::Ground,
            _ if p.volts.is_some() => NetKind::Power,
            _ => NetKind::Signal,
        });
    }
    Some(p)
}
