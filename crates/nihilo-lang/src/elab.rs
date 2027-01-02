//! Elaboration: loads packages, instantiates modules and parts, and records
//! which terminals are wired together. Produces the flat netlist that
//! `infer` completes and `build` turns into a [`Design`](nihilo_ir::Design).

use crate::api::package_is_later;
use crate::infer;
use crate::netlist::group;
use crate::parser::{Arg, Elem, Instance, Node as Syntax, Path, Seg, Stmt, StmtKind, Value, Word, parse};
use crate::partdef::{NEAR_MM, PackageFiles, Param, ParamValue, PartTemplate, Row, SIDES, drivers, no_arguments, part_template};
use crate::pins::{self, Failure, Request};
use crate::project::{FROM_PROJECT, LockedPackage, OWN_PACKAGES, Project};
use crate::read::{Args, closest, interface, no_block, once, quantity, unknown, wrong};
use nihilo_ir::*;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// Type names defined by packages or by the project itself.
#[derive(Clone)]
pub enum TypeDef {
    Part(Rc<PartTemplate>),
    Module(Rc<ModuleDef>),
}

pub struct ModuleDef {
    pub name: String,
    /// Empty for a module of the project's own source.
    pub package: String,
    pub params: Vec<Param>,
    pub block: Vec<Stmt>,
}

/// Anything a wire can end on.
#[derive(Clone, Debug)]
pub enum Terminal {
    Pin {
        part: usize,
        pin: usize,
    },
    Net(Box<DeclaredNet>),
    /// One role of an unassigned MCU function.
    Role {
        request: usize,
        role: usize,
    },
}

#[derive(Clone, Debug)]
pub struct DeclaredNet {
    /// Full path; plain name at device level.
    pub name: String,
    /// 0 for nets of the device itself.
    pub depth: usize,
    pub kind: NetKind,
    pub volts: Option<f64>,
    pub class: NetClass,
    pub over: Over,
    pub span: Span,
}

/// The ground that a net counts from.
#[derive(Clone, Debug)]
pub enum Over {
    /// The first of its module or of the device, by its terminal. A module without one leaves it open.
    First(Option<usize>),
    /// As it is written, until all names of the block are known.
    Named(Arg),
    Said(usize, Span),
}

pub struct PartBuild {
    pub path: String,
    pub template: Rc<PartTemplate>,
    pub given: Row,
    pub at: Option<Span>,
    /// The `value` statement that has changed what was given.
    pub changed_at: Option<Span>,
    /// Part indices in hints are positions in `Elab::parts`.
    pub hints: Vec<PlacementHint>,
    /// `{ owned }`: nobody has to buy it.
    pub owned: bool,
    pub inferred: Option<String>,
    /// What the circuit demands of parameters that a catalog fulfils by "at
    /// least", filled in when the design is built.
    pub minimums: BTreeMap<String, f64>,
    first_terminal: usize,
}

pub struct FunctionRequest {
    pub part: usize,
    pub interface: Interface,
    pub label: String,
    /// Pins the source insists on, and where it does.
    pub fixed: BTreeMap<String, (usize, Span)>,
    pub span: Span,
    pub first_terminal: usize,
    /// Set once pins are assigned: index into the function's maps, and the pin of each role.
    /// `None`: nothing hangs on that line, so it has no pin.
    pub choice: Option<(usize, Vec<Option<usize>>)>,
    /// Clock of an I2C bus, set by inference.
    pub hertz: Option<f64>,
}

/// `place usb.j edge left`, or a hint in the block of an instance: waits until
/// both the part and what it refers to exist.
struct Place {
    prefix: String,
    part: Path,
    hint: Syntax,
}

/// `value usb.cout 22uF`: waits until the part exists.
struct NewValue {
    prefix: String,
    part: Path,
    value: Arg,
}

/// What a source file can see besides its own definitions.
struct FileScope {
    /// The package it defines; empty for the project's own file.
    package: String,
    uses: Vec<String>,
}

#[derive(Clone, Debug)]
struct Bundle {
    interface: Interface,
    roles: Vec<(String, usize)>,
}

#[derive(Clone, Debug)]
enum Conn {
    Wire(usize),
    Bundle(Bundle),
    /// Of something whose definition was already reported as wrong.
    Broken,
}

enum Entity {
    Net(usize),
    Part(usize),
    Module(Box<Scope>),
    Bundle(Bundle),
    /// Its definition was reported. Whatever touches it stays silent.
    Broken,
}

#[derive(Default)]
struct Scope {
    prefix: String,
    depth: usize,
    /// Its nets, by their terminals.
    nets: Vec<usize>,
    names: BTreeMap<String, Entity>,
}

pub struct Elab<'p> {
    pub project: &'p Project,
    pub diags: Diags,
    pub sources: BTreeMap<String, String>,
    /// By package, then by name. The project itself is the package "".
    pub types: BTreeMap<String, BTreeMap<String, TypeDef>>,
    /// Footprints beside the parts, the same way.
    footprints: BTreeMap<String, BTreeMap<String, Footprint>>,
    files: BTreeMap<String, FileScope>,
    pub locked: BTreeMap<String, LockedPackage>,
    /// Packages that are not those of the lock file, and in what.
    pub strange: Vec<String>,
    /// Files for firmware that a package brings whatever the parts are.
    pub libraries: BTreeMap<String, Vec<String>>,
    /// What a machine says of parts of the `harness`, by their paths.
    pub given: BTreeMap<String, Vec<Arg>>,
    pub parts: Vec<PartBuild>,
    pub terminals: Vec<Terminal>,
    pub edges: Vec<(usize, usize, Span)>,
    /// Terminals of nets that are laid side by side, and the ohms between them.
    pub pairs: Vec<([usize; 2], [f64; 2], Span)>,
    /// Terminals of a pin and of the pin at which it takes its voltage.
    pub taps: Vec<([usize; 2], Span)>,
    pub requests: Vec<FunctionRequest>,
    /// By the select line of an SPI function: the one part that it selects.
    selected: BTreeMap<usize, usize>,
    /// Statements of the `device` block that need the finished netlist.
    pub deferred: Vec<Syntax>,
    pub scenarios: Vec<Syntax>,
    /// `before NAME { .. }`: what scenarios begin with.
    pub beginnings: Vec<Syntax>,
    /// Waits for the scenarios, which it names.
    pub safety: Option<Syntax>,
    solids: Vec<Syntax>,
    gears: Vec<Syntax>,
    assemblies: Vec<Syntax>,
    pub brief: String,
    pub says: Vec<String>,
    pub device_name: Option<Word>,
    /// Where `board` and `limits` say what they say, see [`Design::stated`].
    pub stated: BTreeMap<String, Span>,
    pub board: BoardSpec,
    loading: Vec<String>,
    /// A package is for a later Nihilo and was not read: whatever lacks it then is no mistake of its own.
    too_new: bool,
    /// Modules being expanded, outermost first.
    expanding: Vec<String>,
    /// Parts and modules so far.
    instances: usize,
    /// What the device says about itself, such as `board size`.
    settings: BTreeSet<String>,
    places: Vec<Place>,
    values: Vec<NewValue>,
    texts: Vec<(String, Syntax)>,
    magnets: Vec<(String, Syntax)>,
    vias: Vec<(String, Syntax)>,
}

/// Far more than fits on a board. Modules that hold each other many times over would fill
/// the memory otherwise.
const MOST_INSTANCES: usize = 10_000;

const DEVICE_WORDS: &[&str] =
    &["brief", "note", "net", "pair", "sense", "value", "harness", "board", "enclosure", "limits", "safety", "evolve"];
const MODULE_WORDS: &[&str] = &["brief", "param", "net", "port", "pair", "sense", "value", "harness", "layout"];

impl<'p> Elab<'p> {
    pub fn new(project: &'p Project) -> Self {
        Elab {
            project,
            diags: Diags::default(),
            sources: BTreeMap::new(),
            types: BTreeMap::new(),
            footprints: BTreeMap::new(),
            files: BTreeMap::new(),
            locked: BTreeMap::new(),
            strange: Vec::new(),
            libraries: BTreeMap::new(),
            given: BTreeMap::new(),
            parts: Vec::new(),
            terminals: Vec::new(),
            edges: Vec::new(),
            pairs: Vec::new(),
            taps: Vec::new(),
            requests: Vec::new(),
            selected: BTreeMap::new(),
            deferred: Vec::new(),
            scenarios: Vec::new(),
            beginnings: Vec::new(),
            safety: None,
            solids: Vec::new(),
            gears: Vec::new(),
            assemblies: Vec::new(),
            brief: String::new(),
            says: Vec::new(),
            device_name: None,
            stated: BTreeMap::new(),
            board: BoardSpec::default(),
            loading: Vec::new(),
            too_new: false,
            expanding: Vec::new(),
            instances: 0,
            settings: BTreeSet::new(),
            places: Vec::new(),
            values: Vec::new(),
            texts: Vec::new(),
            magnets: Vec::new(),
            vias: Vec::new(),
        }
    }

    // --------------------------------------------------------------- files

    /// Packages that the sources of the project itself name, each once.
    pub fn used(&self) -> Vec<String> {
        let own = self.files.values().filter(|f| f.package.is_empty()).flat_map(|f| f.uses.iter().cloned());
        own.collect::<BTreeSet<_>>().into_iter().collect()
    }

    /// Parses the project's hardware file and everything it uses, then
    /// elaborates its `device`.
    pub fn run(&mut self) {
        let file = self.project.manifest.device.hardware.clone();
        let text = match self.project.source(&file) {
            Ok(t) => t,
            Err(d) => return self.diags.push(d),
        };
        let stmts = parse(&file, &text, &mut self.diags);
        self.sources.insert(file.clone(), text);
        self.files.insert(file.clone(), FileScope { package: String::new(), uses: Vec::new() });
        // After a misplaced brace everything else would be a false alarm.
        if self.diags.has_errors() {
            return;
        }
        // Everybody may use passives, and inference does.
        self.load_package("passive", None);
        let mut device: Option<Syntax> = None;
        self.shared_footprints(&stmts, "");
        for s in stmts {
            let StmtKind::Node(n) = s.kind else {
                self.diags.push(Diag::error("E020", "parts and wires belong inside `device { .. }`").at(&s.span));
                continue;
            };
            match n.head.text.as_str() {
                "use" => self.use_statement(&n),
                "part" | "module" => self.define(&n, "", "0"),
                "footprint" => {}
                "scenario" => self.scenarios.push(n),
                "before" => self.beginnings.push(n),
                "solid" => self.solids.push(n),
                "gear" => self.gears.push(n),
                "assembly" => self.assemblies.push(n),
                "device" if device.is_some() => {
                    self.diags.push(Diag::error("E041", "a project has exactly one `device`").at(&n.head.span));
                }
                "device" => device = Some(n),
                _ => self.diags.push(unknown(
                    &n.head,
                    &file,
                    &["use", "device", "solid", "gear", "assembly", "scenario", "before", "part", "module", "footprint"],
                )),
            }
        }
        if self.too_new {
            return;
        }
        let Some(device) = device else {
            self.diags.push(Diag::error("E022", format!("{file} has no `device {{ .. }}` block")));
            return;
        };
        self.device_name = device.args.first().and_then(|a| Some(Word { text: a.word()?.to_string(), span: a.span.clone() }));
        if let (Some(arg), None) = (device.args.first(), &self.device_name) {
            let d = wrong(arg, "the name of the device").help("a device takes no parameters: `device Lamp { .. }`");
            self.diags.push(d);
        }
        self.only_a_name(&device);
        let mut scope = Scope::default();
        self.block(device.block.as_deref().unwrap_or(&[]), &mut scope, true);
        self.apply_values(false);
        self.apply_places(false);
        if !self.diags.has_errors() {
            self.assign_pins();
        }
    }

    /// What a machine has beside its devices: packages with solids and solids of its own.
    pub fn bodies(&mut self, file: &str, packages: &[(String, Span)], own: Vec<Syntax>) {
        self.files.insert(file.into(), FileScope { package: String::new(), uses: packages.iter().map(|p| p.0.clone()).collect() });
        for (path, at) in packages {
            self.load_package(path, Some(at));
        }
        for n in own {
            match n.head.text.as_str() {
                "solid" => self.solids.push(n),
                "gear" => self.gears.push(n),
                _ => self.assemblies.push(n),
            }
        }
    }

    fn use_statement(&mut self, n: &Syntax) {
        let paths = n.package_paths(|a| self.diags.push(wrong(a, "a package path such as sensor/sht40")));
        for (p, s) in paths {
            self.load_package(&p, Some(&s));
            if let Some(f) = self.files.get_mut(&s.file) {
                f.uses.push(p);
            }
        }
    }

    /// Loads a package on behalf of inference.
    pub fn require_package(&mut self, path: &str) {
        self.load_package(path, None);
    }

    fn load_package(&mut self, path: &str, at: Option<&Span>) {
        if self.locked.contains_key(path) || self.loading.iter().any(|p| p == path) {
            return;
        }
        let Some(pkg) = self.project.registry.get(path).cloned() else {
            let d = Diag::error("E010", format!("there is no package `{path}`")).at_opt(at);
            let hint = closest(path, self.project.registry.paths());
            self.diags.push(match hint {
                Some(c) => d.help(format!("did you mean `{c}`?")),
                None => d.help(format!(
                    "run `nihilo add` without arguments to list packages; one of the project's own would be the file {OWN_PACKAGES}/{path}/package.nhl"
                )),
            });
            return;
        };
        let file = format!("{path}/package.nhl");
        let Some(text) = pkg.text("package.nhl").map(str::to_string) else {
            self.diags.push(Diag::error("E010", format!("{file} is not UTF-8 text")).at_opt(at));
            return;
        };
        if let Some(d) = package_is_later(path, &file, &text) {
            self.sources.insert(file, text);
            self.diags.push(d);
            self.too_new = true;
            return;
        }
        self.loading.push(path.to_string());
        let stmts = parse(&file, &text, &mut self.diags);
        self.sources.insert(file.clone(), text);
        self.files.insert(file.clone(), FileScope { package: path.into(), uses: Vec::new() });
        let mut version = "0.0.0".to_string();
        if !stmts.iter().any(|s| matches!(&s.kind, StmtKind::Node(n) if n.head.text == "package")) {
            let start = Span { file: file.clone(), line: 1, col: 1, end_line: 1, end_col: 2 };
            let help = "begin the file with `package \"1.0.0\"`; raise it when something changes that users of the package notice";
            self.diags.push(Diag::error("E022", format!("the package {path} has no version")).at(&start).help(help));
        }
        once(&stmts, &["package", "brief", "needs"], &mut self.diags);
        self.shared_footprints(&stmts, path);
        for s in &stmts {
            let StmtKind::Node(n) = &s.kind else {
                self.diags.push(Diag::error("E020", "a package holds only definitions").at(&s.span));
                continue;
            };
            match n.head.text.as_str() {
                "package" => {
                    let mut a = Args::new(n);
                    match a.string("a version in quotes, such as \"1.0.0\"").and_then(|v| a.done().map(|()| v)) {
                        Ok(v) => version = v.to_string(),
                        Err(d) => self.diags.push(d),
                    }
                }
                "use" => self.use_statement(n),
                "part" | "module" => self.define(n, path, &version),
                "solid" => self.solids.push(n.clone()),
                "gear" => self.gears.push(n.clone()),
                "assembly" => self.assemblies.push(n.clone()),
                "driver" => {
                    let uses = self.files.get(&file).map_or(&[][..], |f| &f.uses);
                    match drivers(
                        &mut Args::new(n),
                        &PackageFiles { own: &pkg, registry: &self.project.registry, uses, footprints: &self.footprints },
                    ) {
                        Ok(files) => self.libraries.entry(path.into()).or_default().extend(files),
                        Err(d) => self.diags.push(d),
                    }
                }
                "needs" => {
                    let mut a = Args::new(n);
                    if let Err(d) = a.expect("nihilo").and_then(|()| a.some("a whole number, such as 1")).and_then(|_| a.done()) {
                        self.diags.push(d);
                    }
                }
                "brief" | "footprint" => {}
                _ => self.diags.push(unknown(
                    &n.head,
                    &file,
                    &["package", "needs", "brief", "use", "driver", "part", "module", "footprint", "solid", "gear", "assembly"],
                )),
            }
        }
        self.loading.pop();
        let sha256 = pkg.sha256();
        let owned = self.project.owns(path);
        let mut from = if owned { FROM_PROJECT.into() } else { concat!("nihilo ", env!("CARGO_PKG_VERSION")).to_string() };
        // Who edits a package of the project knows that it changed.
        if let Some(old) = self.project.lock.packages.get(path) {
            if old.sha256 == sha256 && !old.from.is_empty() && (old.from == FROM_PROJECT) == owned {
                from.clone_from(&old.from);
            }
            if old.sha256 != sha256 && !owned && !self.project.any_package {
                let came = if old.from.is_empty() { String::new() } else { format!(" of {}", old.from) };
                self.strange.push(if old.version == version {
                    format!("{path} ({version}{came}, now with another content)")
                } else {
                    format!("{path} ({}{came}, now {version})", old.version)
                });
            }
        }
        self.locked.insert(path.to_string(), LockedPackage { version, sha256, from });
    }

    /// Before the parts, so that they may stand in any order.
    fn shared_footprints(&mut self, stmts: &[Stmt], package: &str) {
        for s in stmts {
            let StmtKind::Node(n) = &s.kind else { continue };
            if n.head.text != "footprint" {
                continue;
            }
            let mut a = Args::new(n);
            let name = match a.string("a footprint name in quotes").and_then(|name| a.done().map(|()| name.to_string())) {
                Ok(name) => name,
                Err(d) => {
                    self.diags.push(d);
                    continue;
                }
            };
            let Some(block) = &n.block else {
                let help = "write `footprint \"SOT-23-5\" { .. }`; without a block it is the wish of a part, inside of that part";
                self.diags.push(Diag::error("E022", format!("footprint \"{name}\" is not drawn")).at(&n.head.span).help(help));
                continue;
            };
            let drawn = crate::partdef::footprint(name.clone(), block, &mut self.diags);
            if self.footprints.entry(package.into()).or_default().insert(name.clone(), drawn).is_some() {
                self.diags.push(Diag::error("E041", format!("footprint \"{name}\" is defined twice")).at(&n.head.span));
            }
        }
    }

    pub fn gears(&mut self) -> Vec<nihilo_ir::gear::Cycloid> {
        let mut out: Vec<nihilo_ir::gear::Cycloid> = Vec::new();
        for n in std::mem::take(&mut self.gears) {
            let Some(g) = crate::gear::gear(&n, &mut self.diags) else { continue };
            if out.iter().any(|x| x.name == g.name) {
                self.diags.push(Diag::error("E041", format!("gear {} is defined twice", g.name)).at(&n.head.span));
            }
            out.push(g);
        }
        out
    }

    /// The solids beside the device.
    pub fn solids(&mut self, gears: &[nihilo_ir::gear::Cycloid]) -> Vec<nihilo_ir::solid::SolidSpec> {
        let mut out: Vec<nihilo_ir::solid::SolidSpec> = Vec::new();
        for n in std::mem::take(&mut self.solids) {
            let mut diags = Diags::default();
            let find = |name: &Word| match self.find_type(name)? {
                TypeDef::Part(t) => Ok(t),
                TypeDef::Module(_) => {
                    Err(Diag::error("E021", format!("{} is a circuit, and no part to put into a solid", name.text)).at(&name.span))
                }
            };
            let read = |file: &str, at: &nihilo_ir::Span| self.file_beside(file, at);
            if let Some(s) = crate::solid::solid(&n, &find, &read, gears, &out, &mut diags) {
                if out.iter().any(|x| x.name == s.name) {
                    diags.push(Diag::error("E041", format!("solid {} is defined twice", s.name)).at(&n.head.span));
                }
                out.push(s);
            }
            self.diags.extend(diags);
        }
        out
    }

    /// What is in a file that a source names: one of its package, or of the project.
    fn file_beside(&self, file: &str, at: &nihilo_ir::Span) -> Result<Vec<u8>, Diag> {
        let package = self.files.get(&at.file).map_or("", |f| &f.package);
        if package.is_empty() {
            let help = "a file of the project, named from the directory that `nihilo.toml` is in";
            return self.project.bytes(file).map_err(|d| d.at(at).help(help));
        }
        let data = self.project.registry.get(package).and_then(|p| p.files.get(file));
        data.map(|d| d.to_vec()).ok_or_else(|| {
            Diag::error("E030", format!("the package {package} has no file {file}"))
                .at(at)
                .help("it is named from the directory of the package")
        })
    }

    /// How the solids go together.
    pub fn assemblies(&mut self, solids: &[nihilo_ir::solid::SolidSpec]) -> Vec<nihilo_ir::assembly::AssemblySpec> {
        let mut out = Vec::new();
        let device = self.device_name.as_ref().map(|w| w.text.clone());
        for n in std::mem::take(&mut self.assemblies) {
            // What a solid that cannot be read would leave unknown is no mistake of its own.
            if self.diags.has_errors() {
                break;
            }
            out.extend(crate::assembly::assembly(&n, solids, &out, device.as_deref(), &mut self.diags));
        }
        out
    }

    fn only_a_name(&mut self, n: &Syntax) {
        if let Some(more) = n.args.get(1) {
            let text = format!("`{}` takes a name and nothing else", n.head.text);
            self.diags.push(Diag::error("E021", text).at(&more.span).help("everything else stands in its block"));
        }
    }

    fn define(&mut self, n: &Syntax, package: &str, version: &str) {
        let Some(name) = n.args.first().and_then(|a| Some(Word { text: a.word()?.into(), span: a.span.clone() })) else {
            self.diags.push(Diag::error("E021", format!("`{}` needs a name", n.head.text)).at(&n.head.span));
            return;
        };
        self.only_a_name(n);
        if !name.text.starts_with(|c: char| c.is_ascii_uppercase()) {
            self.diags.push(Diag::error("E021", format!("type names start with a capital letter: `{}`", name.text)).at(&name.span));
        }
        if self.types.get(package).is_some_and(|t| t.contains_key(&name.text)) {
            self.diags.push(Diag::error("E041", format!("type {} is defined twice", name.text)).at(&name.span));
            return;
        }
        let block = n.block.as_deref().unwrap_or(&[]);
        let def = if n.head.text == "part" {
            let empty = crate::registry::Package { path: package.into(), files: BTreeMap::new() };
            let own = self.project.registry.get(package).unwrap_or(&empty);
            let uses = self.files.get(&name.span.file).map_or(&[][..], |f| &f.uses);
            let files = PackageFiles { own, registry: &self.project.registry, uses, footprints: &self.footprints };
            TypeDef::Part(Rc::new(part_template(&name, block, &files, version, &mut self.diags)))
        } else {
            let mut params = Vec::new();
            let mut rest = Vec::new();
            for s in block {
                match &s.kind {
                    StmtKind::Node(p) if p.head.text == "param" => match module_param(p) {
                        Ok(p) => params.push(p),
                        Err(d) => self.diags.push(d),
                    },
                    _ => rest.push(s.clone()),
                }
            }
            for (text, span) in declared(&rest) {
                if params.iter().any(|p| p.name == text) {
                    self.diags.push(
                        Diag::error("E041", format!("`{text}` is a parameter of {} and cannot also name something in it", name.text))
                            .at(&span)
                            .help("rename one of them"),
                    );
                }
            }
            TypeDef::Module(Rc::new(ModuleDef { name: name.text.clone(), package: package.into(), params, block: rest }))
        };
        self.types.entry(package.into()).or_default().insert(name.text, def);
    }

    /// A type as the file sees it in which its name stands.
    fn find_type(&self, name: &Word) -> Result<TypeDef, Diag> {
        let none = FileScope { package: String::new(), uses: Vec::new() };
        let file = self.files.get(&name.span.file).unwrap_or(&none);
        let mut seen: Vec<&str> = vec![&file.package];
        for p in file.uses.iter().map(String::as_str).chain(["passive"]) {
            if !seen.contains(&p) {
                seen.push(p);
            }
        }
        let has = |p: &&str| self.types.get(*p).is_some_and(|t| t.contains_key(&name.text));
        let found: Vec<&str> = seen.iter().copied().filter(has).collect();
        match found[..] {
            [one] => return Ok(self.types[one][&name.text].clone()),
            [a, b, ..] => {
                let place = |p: &str| if p.is_empty() { "this file".to_string() } else { p.to_string() };
                return Err(Diag::error("E041", format!("{} is defined in {} and in {}", name.text, place(a), place(b)))
                    .at(&name.span)
                    .help("a file can only use one of them"));
            }
            [] => {}
        }
        let d = Diag::error("E030", format!("unknown part or module `{}`", name.text)).at(&name.span);
        let elsewhere = self.project.registry.paths().find(|p| {
            let text = self.project.registry.get(p).and_then(|x| x.text("package.nhl")).unwrap_or("");
            ["part", "module"].iter().any(|k| {
                nihilo_ir::lines(text).any(|l| l.trim_start().strip_prefix(k).and_then(|r| r.split_whitespace().next()) == Some(&name.text))
            })
        });
        let names: Vec<&str> = seen.iter().filter_map(|p| self.types.get(*p)).flat_map(|t| t.keys().map(String::as_str)).collect();
        // `Tps7a0233` for `Tps7a0233pdbvr`: who leaves the letters of the case away means one of these.
        let longer: Vec<&str> = names.iter().copied().filter(|n| name.text.len() > 3 && n.starts_with(&name.text)).collect();
        Err(match (elsewhere, closest(&name.text, names)) {
            (Some(p), _) => d.help(format!("it is in the package {p}: add `use {p}`")),
            (None, _) if !longer.is_empty() => d.help(format!("did you mean `{}`?", longer.join("` or `"))),
            (None, Some(c)) => d.help(format!("did you mean `{c}`?")),
            (None, None) => match self.akin(&name.text)[..] {
                [] => d.help("run `nihilo add` without arguments to see what there is"),
                ref some => d.help(format!("the nearest are {}", some.join(", "))),
            },
        })
    }

    /// Types of all packages whose name begins the word or has it inside: `Res` for a `Resistor`, `Esp32c3` for an `ESP32`.
    fn akin(&self, word: &str) -> Vec<String> {
        const MOST: usize = 4;
        let small = word.to_lowercase();
        let mut found = Vec::new();
        for path in self.project.registry.paths() {
            let text = self.project.registry.get(path).and_then(|x| x.text("package.nhl")).unwrap_or("");
            for line in nihilo_ir::lines(text) {
                let Some(rest) = ["part ", "module "].iter().find_map(|k| line.strip_prefix(k)) else { continue };
                let Some(name) = rest.split(|c: char| !c.is_ascii_alphanumeric()).next().filter(|n| n.len() > 2) else { continue };
                let other = name.to_lowercase();
                if small.starts_with(&other) || small.len() > 3 && other.contains(&small) {
                    found.push((small.len().abs_diff(other.len()), format!("`{name}` of {path}")));
                }
            }
        }
        found.sort();
        found.into_iter().take(MOST).map(|(_, text)| text).collect()
    }

    // --------------------------------------------------------------- blocks

    /// Declarations first, wires second, so statements may come in any order.
    fn block(&mut self, block: &[Stmt], scope: &mut Scope, device: bool) {
        self.declare(block, scope, device, false);
        self.count_from_grounds(scope);
        self.wire(block, scope, device);
    }

    fn declare(&mut self, block: &[Stmt], scope: &mut Scope, device: bool, harness: bool) {
        for s in block {
            match &s.kind {
                StmtKind::Instance(i) => self.instance(i, scope, harness),
                StmtKind::Chain(elems) => {
                    for e in elems {
                        if let Elem::Instance(i) = e {
                            self.instance(i, scope, harness);
                        }
                    }
                }
                StmtKind::Node(n) => match n.head.text.as_str() {
                    "net" => {
                        if let Err(d) = self.declare_net(n, scope) {
                            self.diags.push(d);
                        }
                    }
                    "port" if !device && n.block.is_none() => {
                        if let Err(d) = self.declare_net(n, scope) {
                            self.diags.push(d);
                        }
                    }
                    "harness" => self.declare(n.block.as_deref().unwrap_or(&[]), scope, device, true),
                    _ => {}
                },
            }
        }
    }

    /// Which ground each net of a block counts from, now that every name in it is known.
    fn count_from_grounds(&mut self, scope: &Scope) {
        let is_ground = |e: &Elab, t: usize| matches!(&e.terminals[t], Terminal::Net(d) if d.kind == NetKind::Ground);
        let first = scope.nets.iter().copied().find(|t| is_ground(self, *t));
        for &t in &scope.nets {
            let Terminal::Net(d) = &self.terminals[t] else { continue };
            let over = match &d.over {
                Over::Named(arg) => match arg.word().and_then(|name| scope.names.get(name)) {
                    Some(Entity::Net(g)) if is_ground(self, *g) => Over::Said(*g, arg.span.clone()),
                    Some(Entity::Broken) => Over::First(first),
                    found => {
                        let what = if found.is_some() { "no ground" } else { "no net here" };
                        let (asked, name) = (arg.word().unwrap_or("this"), &d.name);
                        let e = Diag::error("E021", format!("{asked} is {what}, so {name} cannot count from it")).at(&arg.span);
                        self.diags.push(e.help("declare the ground of the other side beside the first one: `net FGND ground`"));
                        Over::First(first)
                    }
                },
                _ => Over::First(first),
            };
            if let Terminal::Net(d) = &mut self.terminals[t] {
                d.over = over;
            }
        }
    }

    /// `net V3V3 3.3V`, `net GND ground`, `net SENSE`, `net F24 24V over FGND`; `port` reads the same.
    fn declare_net(&mut self, n: &Syntax, scope: &mut Scope) -> Result<(), Diag> {
        let mut a = Args::new(n);
        let arg = a.next("a name")?;
        let name = arg.word().ok_or_else(|| wrong(arg, "a name"))?;
        let mut class = NetClass::default();
        let (kind, volts) = if a.eat("ground") {
            (NetKind::Ground, Some(0.0))
        } else if let Some(at) = a.peek().filter(|x| matches!(x.value, Value::Range(..))) {
            let r = a.range(Unit::Volt)?;
            if !(r.min * r.max > 0.0 && r.min.is_finite() && r.max.is_finite() && r.min < r.max) {
                return Err(
                    wrong(at, "two voltages on the same side of ground").help(format!("for example `{} {name} 8V..25V`", n.head.text))
                );
            }
            let (near, far) = if r.min > 0.0 { (r.min, r.max) } else { (r.max, r.min) };
            class.varies_to_volts = Some(far);
            (NetKind::Power, Some(near))
        } else if a.peek().is_some_and(|x| !matches!(x.word(), Some("amps" | "volts" | "over"))) {
            let volts = a.quantity(Unit::Volt)?;
            if volts == 0.0 {
                let d = Diag::error("E021", format!("{name} is ground, not a supply of 0V"));
                self.diags.push(d.at(&arg.span).help(format!("write `{} {name} ground`", n.head.text)));
            }
            (if volts == 0.0 { NetKind::Ground } else { NetKind::Power }, Some(volts))
        } else {
            (NetKind::Signal, None)
        };
        let volts_at_most = class.varies_to_volts.or(volts);
        let mut over = Over::First(None);
        if kind != NetKind::Ground && a.eat("over") {
            over = Over::Named(a.next("a ground")?.clone());
        }
        if a.eat("amps") {
            class.amps = Some(a.positive(Unit::Ampere)?);
        }
        if kind != NetKind::Ground && a.eat("volts") {
            let at = a.next("a voltage")?;
            let peak = quantity(at, Unit::Volt)?;
            // On the same side of ground, and not less than what it has anyway.
            if peak == 0.0 || volts_at_most.is_some_and(|v| peak * v < 0.0 || peak.abs() < v.abs()) {
                let least = volts_at_most.map_or("other than 0V".into(), |v| format!("of {} or beyond", format_si(v, Unit::Volt)));
                return Err(wrong(at, &format!("the highest voltage it reaches, {least}")));
            }
            class.peak_volts = Some(peak);
        }
        if kind != NetKind::Ground && matches!(over, Over::First(_)) && a.eat("over") {
            over = Over::Named(a.next("a ground")?.clone());
        }
        a.done()?;
        let net =
            DeclaredNet { name: format!("{}{name}", scope.prefix), depth: scope.depth, kind, volts, class, over, span: arg.span.clone() };
        let t = self.terminal(Terminal::Net(Box::new(net)));
        scope.nets.push(t);
        self.enter(scope, name, Entity::Net(t), &arg.span);
        Ok(())
    }

    fn enter(&mut self, scope: &mut Scope, name: &str, e: Entity, span: &Span) {
        match scope.names.get(name) {
            None | Some(Entity::Broken) => {
                scope.names.insert(name.to_string(), e);
            }
            Some(_) => self.diags.push(Diag::error("E041", format!("`{name}` is already defined here")).at(span)),
        }
    }

    fn terminal(&mut self, t: Terminal) -> usize {
        self.terminals.push(t);
        self.terminals.len() - 1
    }

    fn instance(&mut self, i: &Instance, scope: &mut Scope, harness: bool) {
        let before = self.instances;
        self.instances += 1;
        let made = match before.cmp(&MOST_INSTANCES) {
            Ordering::Less => self.instantiate(i, scope, harness),
            Ordering::Equal => Err(Diag::error("E045", format!("the device has more than {MOST_INSTANCES} parts and modules"))
                .at(&i.name.span)
                .help("look for modules that hold each other many times over")),
            Ordering::Greater => Ok(Entity::Broken),
        };
        let e = made.unwrap_or_else(|d| {
            self.diags.push(d);
            Entity::Broken
        });
        self.enter(scope, &i.name.text, e, &i.name.span);
    }

    fn instantiate(&mut self, i: &Instance, scope: &Scope, harness: bool) -> Result<Entity, Diag> {
        let path = format!("{}{}", scope.prefix, i.name.text);
        match self.find_type(&i.ty)? {
            TypeDef::Part(t) if t.broken => Ok(Entity::Broken),
            TypeDef::Part(t) => {
                let given = match self.given.get(&path) {
                    Some(more) => t.bind_args(&t.with_args(&i.args, more), &i.ty.span)?,
                    None => t.bind_args(&i.args, &i.ty.span)?,
                };
                if harness != t.def.is_virtual() {
                    self.diags.push(if harness {
                        Diag::error("E044", format!("{} is a real part, so it cannot sit in `harness`", t.def.name)).at(&i.ty.span)
                    } else {
                        Diag::error("E044", format!("{} only exists in simulation", t.def.name))
                            .at(&i.ty.span)
                            .help("put it inside a `harness { .. }` block")
                    });
                }
                Ok(Entity::Part(self.add_part(path, t, given, Some(i.name.span.clone()), None)))
            }
            TypeDef::Module(m) => {
                if let Some(b) = i.block.as_ref().and_then(|b| b.first()) {
                    self.diags.push(
                        Diag::error("E020", "a module instance takes no block")
                            .at(&b.span)
                            .help("place its parts with `place name.part ..` in `board`"),
                    );
                }
                let params = bind_module(&m, &i.args, &i.ty.span)?;
                let id = format!("{}/{}", m.package, m.name);
                if self.expanding.contains(&id) {
                    return Err(Diag::error("E041", format!("module {} contains itself", m.name)).at(&i.ty.span));
                }
                self.expanding.push(id);
                let mut inner = Scope { prefix: format!("{path}."), depth: scope.depth + 1, nets: Vec::new(), names: BTreeMap::new() };
                self.block(&substitute_block(&m.block, &params), &mut inner, false);
                self.expanding.pop();
                Ok(Entity::Module(Box::new(inner)))
            }
        }
    }

    /// Adds a part and one terminal per pin.
    pub fn add_part(&mut self, path: String, template: Rc<PartTemplate>, given: Row, at: Option<Span>, inferred: Option<&str>) -> usize {
        // Until the voltages are known this is the row; if there is none, that is said later.
        let anywhere = at.clone().unwrap_or(Span { file: String::new(), line: 1, col: 1, end_line: 1, end_col: 1 });
        let template = match template.variants.is_empty() {
            true => template,
            false => template.as_row(template.resolve_values(given.clone(), &anywhere, &BTreeMap::new()).ok().and_then(|r| r.row)),
        };
        let part = self.parts.len();
        let first_terminal = self.terminals.len();
        for pin in 0..template.def.pins.len() {
            self.terminals.push(Terminal::Pin { part, pin });
        }
        self.parts.push(PartBuild {
            path,
            template,
            given,
            at,
            changed_at: None,
            hints: Vec::new(),
            owned: false,
            inferred: inferred.map(str::to_string),
            minimums: BTreeMap::new(),
            first_terminal,
        });
        part
    }

    pub fn pin_terminal(&self, part: usize, pin: usize) -> usize {
        self.parts[part].first_terminal + pin
    }

    pub fn connect(&mut self, a: usize, b: usize, span: &Span) {
        self.edges.push((a, b, span.clone()));
    }

    fn wire(&mut self, block: &[Stmt], scope: &mut Scope, device: bool) {
        for s in block.iter().filter(|_| !device) {
            if let StmtKind::Node(n) = &s.kind
                && n.head.text == "port"
                && n.block.is_some()
                && let Err(d) = self.interface_port(n, scope)
            {
                self.diags.push(d);
            }
        }
        for s in block {
            match &s.kind {
                StmtKind::Instance(i) => self.instance_hints(i, scope),
                StmtKind::Chain(elems) => {
                    for e in elems {
                        if let Elem::Instance(i) = e {
                            self.instance_hints(i, scope);
                        }
                    }
                    if let Err(d) = self.chain(elems, scope) {
                        self.diags.push(d);
                    }
                }
                StmtKind::Node(n) => {
                    if let Err(d) = self.node(n, scope, device) {
                        self.diags.push(d);
                    }
                }
            }
        }
    }

    /// A second size or price would replace the first without a word.
    fn once(&mut self, n: &Syntax) {
        for s in n.block.iter().flatten() {
            let StmtKind::Node(x) = &s.kind else { continue };
            let word = x.head.text.as_str();
            let many = matches!(
                word,
                "place" | "text" | "hole" | "heatsink" | "screws" | "cutout" | "rules" | "magnet" | "body" | "door" | "vias" | "opens"
            );
            if !many && !self.settings.insert(format!("{} {word}", n.head.text)) {
                let text = format!("`{word}` is given twice in `{}`", n.head.text);
                self.diags.push(Diag::error("E041", text).at(&x.head.span).help("keep one of them"));
            }
        }
    }

    fn node(&mut self, n: &Syntax, scope: &mut Scope, device: bool) -> Result<(), Diag> {
        let block = n.block.as_deref().unwrap_or(&[]);
        if device && matches!(n.head.text.as_str(), "board" | "enclosure" | "limits") {
            self.once(n);
        }
        match n.head.text.as_str() {
            "net" => {}
            "harness" => self.wire(block, scope, device),
            "brief" => {
                let mut a = Args::new(n);
                let text = a.string("a description")?;
                a.done()?;
                if device {
                    self.brief = text.into();
                }
            }
            "note" if device => {
                let mut a = Args::new(n);
                let text = a.note()?;
                a.done()?;
                self.says.push(text);
            }
            "port" if !device => {}
            "pair" => {
                let mut a = Args::new(n);
                let (mut ends, mut broken) = ([0; 2], false);
                for end in &mut ends {
                    let arg = a.next("two nets")?;
                    let Value::Path(path) = &arg.value else { return Err(wrong(arg, "a net")) };
                    match self.conn(path, scope)? {
                        (Conn::Wire(x), Conn::Wire(y)) if x == y => *end = x,
                        (Conn::Broken, _) => broken = true,
                        _ => return Err(wrong(arg, "one net")),
                    }
                }
                let ohms = a.positive(Unit::Ohm)?;
                let skew = if a.eat("within") { a.size()? } else { NetPair::SKEW_MM };
                a.done()?;
                if !broken {
                    self.pairs.push((ends, [ohms, skew], n.head.span.clone()));
                }
            }
            "sense" => {
                let mut a = Args::new(n);
                let pin = self.sensing(&mut a, scope)?;
                a.expect("at")?;
                let at = self.sensing(&mut a, scope)?;
                a.done()?;
                if let (Some(pin), Some(at)) = (pin, at) {
                    self.taps.push(([pin, at], n.head.span.clone()));
                }
            }
            "value" => {
                let mut a = Args::new(n);
                let arg = a.next("a part")?;
                let Value::Path(part) = &arg.value else { return Err(wrong(arg, "a part")) };
                let value = a.next("its new value")?.clone();
                a.done()?;
                self.values.push(NewValue { prefix: scope.prefix.clone(), part: part.clone(), value });
            }
            "layout" if !device => {
                for s in block {
                    match &s.kind {
                        StmtKind::Node(p) if p.head.text == "place" => self.place(p, &scope.prefix)?,
                        _ => return Err(Diag::error("E020", "`layout` holds only `place` statements").at(&s.span)),
                    }
                }
            }
            "board" if device => {
                self.stated.insert("board".into(), n.head.span.clone());
                // Circles of screws and cut-outs are counted from the middle, so the size is first.
                let is_size =
                    |s: &&Stmt| matches!(&s.kind, StmtKind::Node(b) if matches!(b.head.text.as_str(), "size" | "circle" | "outline"));
                let (size, rest): (Vec<&Stmt>, Vec<&Stmt>) = block.iter().partition(is_size);
                for s in size.into_iter().chain(rest) {
                    let StmtKind::Node(b) = &s.kind else {
                        self.diags.push(Diag::error("E020", "unexpected statement in `board`").at(&s.span));
                        continue;
                    };
                    let r = match b.head.text.as_str() {
                        "place" => self.place(b, &scope.prefix),
                        "text" => {
                            self.texts.push((scope.prefix.clone(), b.clone()));
                            Ok(())
                        }
                        "magnet" => {
                            self.magnets.push((scope.prefix.clone(), b.clone()));
                            Ok(())
                        }
                        "vias" => {
                            self.vias.push((scope.prefix.clone(), b.clone()));
                            Ok(())
                        }
                        "test-points" => test_points(b).map(|side| self.board.spots = side),
                        _ => crate::device::board_statement(b, &s.span, &mut self.board, &mut self.stated, &mut self.diags),
                    };
                    if let Err(d) = r {
                        self.diags.push(d);
                    }
                }
            }
            "safety" if device && self.safety.is_some() => {
                let e = Diag::error("E041", "a device has one `safety` block").at(&n.head.span);
                return Err(e.help("write everything into the first one"));
            }
            "safety" if device => self.safety = Some(n.clone()),
            "enclosure" | "limits" | "evolve" if device => {
                if n.head.text == "enclosure" {
                    self.stated.insert("enclosure".into(), n.head.span.clone());
                }
                self.deferred.push(n.clone());
            }
            _ => {
                let (place, words) = if device { ("a device", DEVICE_WORDS) } else { ("a module", MODULE_WORDS) };
                return Err(unknown(&n.head, place, words));
            }
        }
        Ok(())
    }

    /// `port i2c I2C { sda u.SDA; scl u.SCL }` inside a module.
    fn interface_port(&mut self, n: &Syntax, scope: &mut Scope) -> Result<(), Diag> {
        let mut a = Args::new(n);
        let name = a.word("a port name")?.to_string();
        let interface = interface(a.next("an interface")?, "an interface")?;
        a.done()?;
        let mut roles = Vec::new();
        for s in n.block.iter().flatten() {
            let StmtKind::Node(r) = &s.kind else {
                return Err(Diag::error("E020", "expected `role pin`").at(&s.span));
            };
            crate::partdef::known_role(interface, &r.head)?;
            let mut a = Args::new(r);
            let arg = a.next("a pin")?;
            let Value::Path(p) = &arg.value else { return Err(wrong(arg, "a pin")) };
            match self.conn(p, scope)? {
                (Conn::Wire(t), _) => roles.push((r.head.text.clone(), t)),
                (Conn::Broken, _) => {}
                (Conn::Bundle(_), _) => return Err(wrong(arg, "a single pin")),
            }
            a.done()?;
        }
        self.enter(scope, &name, Entity::Bundle(Bundle { interface, roles }), &n.head.span);
        Ok(())
    }

    // --------------------------------------------------------------- wires

    fn chain(&mut self, elems: &[Elem], scope: &Scope) -> Result<(), Diag> {
        let mut previous: Option<(Conn, Span)> = None;
        for e in elems {
            let (span, (left, right)) = match e {
                Elem::Path(p) => (p.span.clone(), self.conn(p, scope)?),
                Elem::Instance(i) => {
                    let ends = match scope.names.get(&i.name.text) {
                        Some(Entity::Part(p)) => self.through(*p, &i.name.span)?,
                        Some(Entity::Module(_)) => {
                            return Err(
                                Diag::error("E043", format!("module {} has no through path; wire its ports", i.ty.text)).at(&i.name.span)
                            );
                        }
                        // A failed declaration was already reported.
                        _ => (Conn::Broken, Conn::Broken),
                    };
                    (i.name.span.clone(), ends)
                }
            };
            if let Some((prev, _)) = previous {
                self.join(&prev, &left, &span)?;
            }
            previous = Some((right, span));
        }
        Ok(())
    }

    fn join(&mut self, a: &Conn, b: &Conn, span: &Span) -> Result<(), Diag> {
        match (a, b) {
            (Conn::Wire(a), Conn::Wire(b)) => self.connect(*a, *b, span),
            (Conn::Bundle(a), Conn::Bundle(b)) => {
                if a.interface != b.interface {
                    return Err(Diag::error("E042", format!("cannot connect {} to {}", a.interface.name(), b.interface.name())).at(span));
                }
                let has = |x: &Bundle, role: &str| x.roles.iter().find(|(r, _)| r == role).map(|(_, t)| *t);
                for role in a.interface.roles().iter().filter(|r| r.needed).map(|r| r.name) {
                    if has(a, role).is_none() || has(b, role).is_none() {
                        let side = if has(a, role).is_none() { "left" } else { "right" };
                        return Err(Diag::error("E042", format!("the {side} side has no `{role}`")).at(span));
                    }
                }
                // What one side does not offer stays open.
                // Two controllers call the wire they send on `tx`, both of them.
                let crossed = a.interface == Interface::Uart && self.of_two_chips(a, b);
                let there = |role: &str| match role {
                    "tx" if crossed => has(b, "rx"),
                    "rx" if crossed => has(b, "tx"),
                    role => has(b, role),
                };
                let common: Vec<(&str, usize, usize)> = a.roles.iter().filter_map(|(r, t)| Some((r.as_str(), *t, there(r)?))).collect();
                if common.is_empty() {
                    let names = |x: &Bundle| x.roles.iter().map(|(r, _)| r.as_str()).collect::<Vec<_>>().join(", ");
                    return Err(
                        Diag::error("E042", format!("the two sides have nothing in common: {} and {}", names(a), names(b))).at(span)
                    );
                }
                for (role, t, u) in common {
                    if (a.interface, role) == (Interface::Spi, "cs") && self.selects_another(t, u) {
                        continue;
                    }
                    self.connect(t, u, span);
                }
            }
            (Conn::Broken, _) | (_, Conn::Broken) => {}
            // An interface of one role is a wire, but not for every function.
            (Conn::Bundle(x), Conn::Wire(w)) | (Conn::Wire(w), Conn::Bundle(x)) if x.roles.len() == 1 => {
                if let Terminal::Role { request, .. } = self.terminals[*w]
                    && self.requests[request].interface != x.interface
                {
                    let (function, port) = (self.requests[request].interface.name(), x.interface.name());
                    return Err(Diag::error("E042", format!("cannot connect {function} to {port}"))
                        .at(span)
                        .help(format!("take `{port}` of the microcontroller, or name the pin behind the port")));
                }
                self.connect(x.roles[0].1, *w, span);
            }
            _ => {
                return Err(Diag::error("E042", "one side is a single wire, the other a whole interface")
                    .at(span)
                    .help("name one signal of the interface, for example `.sda`"));
            }
        }
        Ok(())
    }

    /// Whether this joins a part to the select line of a function that selects another part already.
    /// Two with one line would answer at once, so that of a further part stays open for an `out`.
    fn selects_another(&mut self, t: usize, u: usize) -> bool {
        let (line, part) = match (&self.terminals[t], &self.terminals[u]) {
            (Terminal::Role { .. }, Terminal::Pin { part, .. }) => (t, *part),
            (Terminal::Pin { part, .. }, Terminal::Role { .. }) => (u, *part),
            _ => return false,
        };
        *self.selected.entry(line).or_insert(part) != part
    }

    /// Whether these are functions of two different controllers.
    fn of_two_chips(&self, a: &Bundle, b: &Bundle) -> bool {
        let chip = |x: &Bundle| match self.terminals[x.roles.first()?.1] {
            Terminal::Role { request, .. } => Some(self.requests[request].part),
            _ => None,
        };
        matches!((chip(a), chip(b)), (Some(x), Some(y)) if x != y)
    }

    /// Left and right ends of a part inside a chain. One with a single pin is like a net.
    fn through(&self, part: usize, span: &Span) -> Result<(Conn, Conn), Diag> {
        let def = &self.parts[part].template.def;
        match def.through.or((def.pins.len() == 1).then_some((0, 0))) {
            Some((l, r)) => Ok((Conn::Wire(self.pin_terminal(part, l)), Conn::Wire(self.pin_terminal(part, r)))),
            None => {
                let two = if let [a, b] = &def.pins[..] {
                    format!("; or write `through {} {}` in its package", a.name, b.name)
                } else {
                    String::new()
                };
                Err(Diag::error("E043", format!("{} has no obvious way through; name a pin", def.name))
                    .at(span)
                    .help(format!("its pins: {}{two}", pin_names(def))))
            }
        }
    }

    /// Resolves a path in a chain to its two ends (equal unless it is a part).
    /// The terminal of one pin, or none where something is wrong with it that is told elsewhere.
    fn sensing(&mut self, a: &mut Args, scope: &Scope) -> Result<Option<usize>, Diag> {
        let arg = a.next("a pin")?;
        let Value::Path(path) = &arg.value else { return Err(wrong(arg, "a pin, such as `u.SN`")) };
        match self.conn(path, scope)? {
            (Conn::Broken, _) => Ok(None),
            (Conn::Wire(x), Conn::Wire(y)) if x == y && matches!(self.terminals[x], Terminal::Pin { .. }) => Ok(Some(x)),
            _ => Err(wrong(arg, "one pin of a part, such as `u.SN`")),
        }
    }

    fn conn(&mut self, path: &Path, scope: &Scope) -> Result<(Conn, Conn), Diag> {
        let first = &path.segs[0];
        if first.call.is_some() {
            let d = Diag::error("E040", format!("`{}(..)` cannot start a path", first.name.text)).at(&path.span);
            return Err(if self.find_type(&first.name).is_ok() {
                d.help(format!("give the part a name: `x: {}(..)`", first.name.text))
            } else {
                d
            });
        }
        let mut scope = scope;
        let mut segs = path.segs.iter();
        let mut seg = segs.next().unwrap();
        loop {
            let name = &seg.name;
            let Some(entity) = scope.names.get(&name.text) else {
                let what = if scope.depth == 0 { "here".to_string() } else { format!("in {}", scope.prefix.trim_end_matches('.')) };
                let d = Diag::error("E040", format!("there is no `{}` {what}", name.text)).at(&name.span);
                return Err(match closest(&name.text, scope.names.keys().map(String::as_str)) {
                    Some(c) => d.help(format!("did you mean `{c}`?")),
                    None if scope.depth > 0 => {
                        d.help(format!("it has {}", scope.names.keys().map(String::as_str).collect::<Vec<_>>().join(", ")))
                    }
                    None => d.help("declare it with `net NAME` or `name: Type`"),
                });
            };
            if let (Some(_), true) = (&seg.call, !matches!(entity, Entity::Broken)) {
                return Err(Diag::error("E040", format!("`{0}` takes no arguments; write `{0}` alone", name.text)).at(&name.span));
            }
            match entity {
                Entity::Broken => return Ok((Conn::Broken, Conn::Broken)),
                Entity::Net(t) => {
                    self.nothing_after(segs.next())?;
                    return Ok((Conn::Wire(*t), Conn::Wire(*t)));
                }
                Entity::Bundle(b) => {
                    let c = self.bundle_role(b.clone(), segs.next())?;
                    self.nothing_after(segs.next())?;
                    return Ok((c.clone(), c));
                }
                Entity::Module(inner) => {
                    scope = inner;
                    seg = segs.next().ok_or_else(|| {
                        let ports: Vec<&str> = inner.names.keys().map(String::as_str).collect();
                        Diag::error("E043", format!("`{}` is a module; name one of its ports", name.text))
                            .at(&path.span)
                            .help(ports.join(", "))
                    })?;
                }
                Entity::Part(p) => {
                    let part = *p;
                    let Some(next) = segs.next() else { return self.through(part, &path.span) };
                    let c = self.part_member(part, next, segs.next())?;
                    self.nothing_after(segs.next())?;
                    return Ok((c.clone(), c));
                }
            }
        }
    }

    fn nothing_after(&self, seg: Option<&Seg>) -> Result<(), Diag> {
        match seg {
            None => Ok(()),
            Some(s) => Err(Diag::error("E040", format!("nothing called `{}` inside this", s.name.text)).at(&s.name.span)),
        }
    }

    fn bundle_role(&self, b: Bundle, seg: Option<&Seg>) -> Result<Conn, Diag> {
        let Some(s) = seg else { return Ok(Conn::Bundle(b)) };
        match b.roles.iter().find(|(r, _)| *r == s.name.text) {
            Some((_, t)) => Ok(Conn::Wire(*t)),
            None => {
                let names: Vec<&str> = b.roles.iter().map(|(r, _)| r.as_str()).collect();
                Err(Diag::error("E040", format!("{} has no `{}`", b.interface.name(), s.name.text)).at(&s.name.span).help(names.join(", ")))
            }
        }
    }

    /// `part.PIN`, `part.port[.role]` or `mcu.function(label)[.role]`.
    fn part_member(&mut self, part: usize, seg: &Seg, role: Option<&Seg>) -> Result<Conn, Diag> {
        let template = self.parts[part].template.clone();
        let def = &template.def;
        let name = &seg.name;
        if let Some(args) = &seg.call {
            let function = Interface::parse(&name.text).and_then(|i| def.functions.iter().find(|f| f.interface == i));
            let Some(f) = function else {
                let have: Vec<&str> = def.functions.iter().map(|f| f.interface.name()).collect();
                return Err(Diag::error("E040", format!("{} has no function `{}`", def.name, name.text))
                    .at(&name.span)
                    .help(if have.is_empty() { "it has none at all".into() } else { format!("it has {}", have.join(", ")) }));
            };
            let r = self.request(part, f, args, &name.span)?;
            let roles: Vec<(String, usize)> =
                f.roles.iter().enumerate().map(|(i, r2)| (r2.clone(), self.requests[r].first_terminal + i)).collect();
            let bundle = Bundle { interface: f.interface, roles };
            if bundle.roles.len() == 1 && role.is_none() {
                return Ok(Conn::Wire(bundle.roles[0].1));
            }
            return self.bundle_role(bundle, role);
        }
        if let Some(pin) = def.pin(&name.text) {
            self.nothing_after(role)?;
            return Ok(Conn::Wire(self.pin_terminal(part, pin)));
        }
        if let Some(p) = def.ports.iter().find(|p| p.name == name.text) {
            let roles = p.roles.iter().map(|(r, pin)| (r.clone(), self.pin_terminal(part, *pin))).collect();
            return self.bundle_role(Bundle { interface: p.interface, roles }, role);
        }
        let d = Diag::error("E040", format!("{} has no pin or port `{}`", def.name, name.text)).at(&name.span);
        let names = def.pins.iter().map(|p| p.name.as_str()).chain(def.ports.iter().map(|p| p.name.as_str()));
        Err(match closest(&name.text, names) {
            Some(c) => d.help(format!("did you mean `{c}`?")),
            None => d.help(format!("its pins: {}", pin_names(def))),
        })
    }

    /// Finds or creates the request behind `mcu.pwm(buzz, out: PD2)`.
    fn request(&mut self, part: usize, f: &FunctionDef, args: &[Arg], span: &Span) -> Result<usize, Diag> {
        // A module may get the label as a text parameter.
        let word = |a: &Arg| -> Option<String> {
            let s = a.word().or(a.str())?;
            let plain = s.starts_with(char::is_alphabetic) && s.chars().all(|c| c.is_alphanumeric() || "_-".contains(c));
            plain.then(|| s.to_string())
        };
        let Some(label) = args.first().filter(|a| a.name.is_none()).and_then(word) else {
            return Err(Diag::error("E021", format!("name what this is for: `{}(name)`", f.interface.name())).at(span));
        };
        let mut fixed = BTreeMap::new();
        for a in &args[1..] {
            let role = a.name.as_ref().ok_or_else(|| wrong(a, "`role: PIN`"))?;
            if !f.roles.contains(&role.text) {
                return Err(Diag::error("E021", format!("{} has no role `{}`", f.interface.name(), role.text))
                    .at(&role.span)
                    .help(f.roles.join(", ")));
            }
            let pin = crate::partdef::pin_arg(a, &self.parts[part].template.def.pins)?;
            fixed.insert(role.text.clone(), (pin, a.span.clone()));
        }
        if let Some(i) = self.requests.iter().position(|r| r.part == part && r.label == label) {
            if self.requests[i].interface != f.interface {
                return Err(Diag::error("E041", format!("`{label}` is already used for {}", self.requests[i].interface.name())).at(span));
            }
            for (role, (pin, at)) in fixed {
                if let Some((old, there)) = self.requests[i].fixed.get(&role)
                    && *old != pin
                {
                    let name = &self.parts[part].template.def.pins[*old].name;
                    return Err(Diag::error("E041", format!("`{label}` was given the pin {name} in line {}", there.line)).at(&at));
                }
                self.requests[i].fixed.insert(role, (pin, at));
            }
            return Ok(i);
        }
        let first_terminal = self.terminals.len();
        let request = self.requests.len();
        for role in 0..f.roles.len() {
            self.terminals.push(Terminal::Role { request, role });
        }
        self.requests.push(FunctionRequest {
            part,
            interface: f.interface,
            label,
            fixed,
            span: span.clone(),
            first_terminal,
            choice: None,
            hertz: None,
        });
        Ok(request)
    }

    // --------------------------------------------------------------- placement hints

    /// `rs: Res(10k) { near mcu.PD2 within 2mm }`, `lamp: Ws2812b { owned }`
    fn instance_hints(&mut self, i: &Instance, scope: &Scope) {
        let Some(Entity::Part(own)) = scope.names.get(&i.name.text) else { return };
        let own = *own;
        for s in i.block.iter().flatten() {
            let StmtKind::Node(n) = &s.kind else {
                self.diags.push(Diag::error("E020", "expected a placement hint").at(&s.span));
                continue;
            };
            if n.head.text == "owned" {
                match Args::new(n).done() {
                    Ok(()) if self.parts[own].template.def.is_virtual() => self
                        .diags
                        .push(Diag::error("E044", format!("{} stands in `harness`, nobody buys it", self.parts[own].path)).at(&s.span)),
                    Ok(()) => self.parts[own].owned = true,
                    Err(d) => self.diags.push(d),
                }
                continue;
            }
            let part = Path { segs: vec![Seg { name: i.name.clone(), call: None }], span: i.name.span.clone() };
            self.places.push(Place { prefix: scope.prefix.clone(), part, hint: n.clone() });
        }
    }

    /// `place usb.j edge left at 17mm`
    fn place(&mut self, n: &Syntax, prefix: &str) -> Result<(), Diag> {
        no_block(n)?;
        let mut a = Args::new(n);
        let arg = a.next("a part")?;
        let Value::Path(part) = &arg.value else { return Err(wrong(arg, "a part")) };
        let how = a.next("where to place it")?;
        let head = Word { text: how.word().ok_or_else(|| wrong(how, HINTS))?.into(), span: how.span.clone() };
        let hint = Syntax { head, args: n.args[2..].to_vec(), block: None };
        self.places.push(Place { prefix: prefix.into(), part: part.clone(), hint });
        Ok(())
    }

    /// Gives parts their new values. Those of parts that only inference adds are kept
    /// until the `last` call, which complains about what is left.
    pub fn apply_values(&mut self, last: bool) {
        let mut done: BTreeSet<(usize, String)> = BTreeSet::new();
        // Statements of an outer block come later and have the last word.
        for v in std::mem::take(&mut self.values) {
            let (part, new) = match self.new_value(&v) {
                Ok(x) => x,
                Err(d) if last || d.code != "E040" => {
                    self.diags.push(d);
                    continue;
                }
                Err(_) => {
                    self.values.push(v);
                    continue;
                }
            };
            let p = &mut self.parts[part];
            if !done.insert((part, v.prefix)) {
                self.diags.push(Diag::error("E041", format!("the value of {} is given twice", p.path)).at(&v.part.span));
                continue;
            }
            p.given.extend([new]);
            if let Ok(r) = p.template.resolve_values(p.given.clone(), &v.value.span, &BTreeMap::new()) {
                p.template = p.template.as_row(r.row);
            }
            p.changed_at = Some(v.value.span);
        }
    }

    /// Adds to the notes about added parts what a `value` has made of them.
    pub fn say_changes(&self, notes: &mut [Diag]) {
        for p in self.parts.iter().filter(|p| p.changed_at.is_some()) {
            let Some(value) = p.template.params.first().and_then(|first| p.given.get(&first.name)) else { continue };
            for n in notes.iter_mut().filter(|n| n.subject.contains(&p.path)) {
                n.message += &format!("; the source makes it {value}");
            }
        }
    }

    fn new_value(&self, v: &NewValue) -> Result<(usize, (String, ParamValue)), Diag> {
        let at = &v.part.span;
        let (part, pin) = self.find_part(&v.part, &v.prefix)?;
        let p = &self.parts[part];
        if pin.is_some() {
            return Err(Diag::error("E021", "expected a part, not a pin").at(at));
        }
        if p.inferred.is_none() && v.part.segs.len() == 1 {
            return Err(Diag::error("E041", format!("`{}` has its value where it is declared", v.part.segs[0].name.text))
                .at(at)
                .help("change it there; `value` is for parts inside a module and for those that the compiler adds"));
        }
        Ok((part, p.template.bind_value(&v.value)?))
    }

    /// Attaches hints to their parts. Those about parts that only inference adds
    /// are kept until the `last` call, which complains about what is left.
    pub fn apply_places(&mut self, last: bool) {
        // Places that lead from another part wait until that one has its own, over any number of steps.
        let mut places = std::mem::take(&mut self.places);
        places.sort_by_key(|p| p.hint.args.iter().any(|a| a.word() == Some("from")));
        loop {
            let before = places.len();
            self.apply_each(places, false);
            places = std::mem::take(&mut self.places);
            if places.len() == before {
                break;
            }
        }
        self.apply_each(places, last);
        if last {
            for (prefix, n) in std::mem::take(&mut self.texts) {
                match self.text(&n, &prefix) {
                    Ok(t) => self.board.texts.push(t),
                    Err(d) => self.diags.push(d),
                }
            }
            for (prefix, n) in std::mem::take(&mut self.vias) {
                match self.more_vias(&n, &prefix) {
                    Ok(v) => self.board.vias.push(v),
                    Err(d) => self.diags.push(d),
                }
            }
            for (prefix, n) in std::mem::take(&mut self.magnets) {
                match self.shaft_magnet(&n, &prefix) {
                    Ok(m) => self.board.shaft_magnets.push(m),
                    Err(d) => self.diags.push(d),
                }
            }
        }
    }

    fn apply_each(&mut self, places: Vec<Place>, last: bool) {
        for p in places {
            let hint = self.find_part(&p.part, &p.prefix).and_then(|(part, pin)| match pin {
                _ if !self.parts[part].template.def.on_board() => Err(self.off_the_board(part, &p.part.span)),
                None => match self.hint(&p.hint, &p.prefix)? {
                    PlacementHint::Near { part: other, .. } | PlacementHint::Away { part: other, .. } if other == part => {
                        Err(Diag::error("E021", format!("{} cannot be placed by itself", self.parts[part].path)).at(&p.hint.head.span))
                    }
                    PlacementHint::Feels { part: other }
                        if other == part || self.parts[part].template.def.stimuli.iter().all(|s| s.default.unit != Unit::Celsius) =>
                    {
                        let path = &self.parts[part].path;
                        let what = if other == part { "cannot be there for its own heat" } else { "does not measure a temperature" };
                        Err(Diag::error("E021", format!("{path} {what}"))
                            .at(&p.hint.head.span)
                            .help("`place SENSOR feels PART` names a thermometer first, and then what it watches"))
                    }
                    hint => Ok((part, hint)),
                },
                Some(_) => Err(Diag::error("E021", "expected a part, not a pin").at(&p.part.span)),
            });
            match hint {
                Ok((part, h)) => {
                    let position = |x: &PlacementHint| matches!(x, PlacementHint::At { .. } | PlacementHint::Edge { .. });
                    if position(&h) && self.parts[part].hints.iter().any(position) {
                        self.diags
                            .push(Diag::error("E041", format!("{} already has its place", self.parts[part].path)).at(&p.hint.head.span));
                    } else {
                        self.parts[part].hints.push(h);
                    }
                }
                Err(d) if last => self.diags.push(d),
                Err(_) => self.places.push(p),
            }
        }
    }

    /// `at X Y rot R from PART`: seen from the middle of that part, turned as it is.
    fn from(&self, a: &mut Args, prefix: &str, (x, y): (f64, f64), rot: f64) -> Result<PlacementHint, Diag> {
        let span = a.peek().map(|t| t.span.clone());
        let (part, _) = self.target(a, prefix)?;
        let other = &self.parts[part];
        let refuse = |what: String, help: &str| Err(Diag::error("E021", what).at_opt(span.as_ref()).help(help));
        if other.hints.contains(&PlacementHint::Bottom) {
            return refuse(format!("{} is on the solder side", other.path), "`from` is for two parts on the component side");
        }
        let found = other
            .hints
            .iter()
            .find_map(|h| if let PlacementHint::At { x_mm, y_mm, rot_deg } = h { Some((*x_mm, *y_mm, *rot_deg)) } else { None });
        let Some((x_mm, y_mm, rot_deg)) = found else {
            return refuse(format!("{} has no place yet", other.path), "say where it is with `at X Y`");
        };
        let there = Placement { part: PartId::default(), x_mm, y_mm, rot_deg, face: Face::Top };
        let (x_mm, y_mm) = there.apply((x, y));
        Ok(PlacementHint::At { x_mm, y_mm, rot_deg: (rot_deg + rot).rem_euclid(360.0) })
    }

    fn hint(&self, n: &Syntax, prefix: &str) -> Result<PlacementHint, Diag> {
        let mut a = Args::new(n);
        let hint = match n.head.text.as_str() {
            "at" => {
                let (x_mm, y_mm) = (a.mm()?, a.mm()?);
                let rot_deg = if a.eat("rot") { a.quantity(Unit::Degree)? } else { 0.0 };
                if a.eat("from") { self.from(&mut a, prefix, (x_mm, y_mm), rot_deg)? } else { PlacementHint::At { x_mm, y_mm, rot_deg } }
            }
            "edge" => {
                let side = a.one_of("a side of the board", SIDES)?;
                let at_mm = if a.eat("at") { Some(a.mm()?) } else { None };
                PlacementHint::Edge { side, at_mm }
            }
            "near" => {
                let (part, pin) = self.target(&mut a, prefix)?;
                let within_mm = if a.eat("within") { a.size()? } else { NEAR_MM };
                PlacementHint::Near { part, pin, within_mm }
            }
            "away" => {
                let (part, _) = self.target(&mut a, prefix)?;
                PlacementHint::Away { part, at_least_mm: a.size()? }
            }
            "feels" => PlacementHint::Feels { part: self.target(&mut a, prefix)?.0 },
            "bottom" => PlacementHint::Bottom,
            _ => return Err(Diag::error("E021", format!("expected {HINTS}, found `{}`", n.head.text)).at(&n.head.span)),
        };
        // Mostly `place x at 1mm 2mm bottom`.
        if let Some(more) = a.peek()
            && let Some(word) = more.word().filter(|w| ["at", "edge", "near", "away", "bottom"].contains(w))
        {
            let text = format!("`{}` and `{word}` do not go into one statement", n.head.text);
            return Err(Diag::error("E021", text)
                .at(&more.span)
                .help(format!("each of them is a `place` of its own: `place x {} ..; place x {word}`", n.head.text)));
        }
        a.done()?;
        Ok(hint)
    }

    /// `text "TX" near link.P2`, `text "v2" at 10mm 4mm rot 90deg`
    fn text(&self, n: &Syntax, prefix: &str) -> Result<BoardText, Diag> {
        let mut a = Args::new(n);
        let text = a.string("the text")?.to_string();
        let how = a.next("`near PART` or `at X Y`")?;
        let place = match how.word() {
            Some("near") => {
                let (part, pin) = self.target(&mut a, prefix)?;
                TextPlace::Near { part, pin }
            }
            Some("at") => {
                let (x_mm, y_mm) = (a.mm()?, a.mm()?);
                let rot_deg = if a.eat("rot") { a.quantity(Unit::Degree)? } else { 0.0 };
                TextPlace::At { x_mm, y_mm, rot_deg }
            }
            _ => return Err(wrong(how, "`near PART` or `at X Y`")),
        };
        a.done()?;
        Ok(BoardText { text, place })
    }

    /// `magnet 6mm x 2.5mm N35 over enc gap 0.5mm..2mm outside`, a block with three lengths
    fn shaft_magnet(&self, n: &Syntax, prefix: &str) -> Result<ShaftMagnet, Diag> {
        let mut a = Args::new(n);
        let (across_mm, second) = a.size2()?;
        let (wide_mm, thick_mm) = if a.eat("x") { (Some(second), a.size()?) } else { (None, second) };
        let grades: Vec<(&str, &str)> = GRADES.iter().map(|g| (g.0, g.0)).collect();
        let grade = a.one_of("a grade", &grades)?.to_string();
        a.expect("over")?;
        let at = a.peek().map(|x| x.span.clone());
        let (over, _) = self.target(&mut a, prefix)?;
        let need = |n: &Need| matches!(n, Need::Magnet(_));
        if !self.parts[over].template.def.needs.iter().any(need) {
            let name = &self.parts[over].template.def.name;
            let e = Diag::error("E021", format!("the package of {name} does not say which field it needs"));
            let e = e.help("if its datasheet does, add `need magnet 30..90 deep 0.459mm circle 1mm` to it");
            return Err(at.iter().fold(e, |e, at| e.at(at)));
        }
        a.expect("gap")?;
        let at = a.peek().map(|x| x.span.clone());
        let gap_mm = if let Some(Value::Num(_)) = a.peek().map(|x| &x.value) {
            let gap = a.gap()?;
            Range::new(gap, gap)
        } else {
            let m = a.range(Unit::Metre)?;
            Range::new(m.min * 1e3, m.max * 1e3)
        };
        if !(gap_mm.min >= 0.0 && gap_mm.max.is_finite()) {
            let e = Diag::error("E021", "the gap below a magnet lies between two lengths").help("for example `gap 0.5mm..2mm`");
            return Err(at.iter().fold(e, |e, at| e.at(at)));
        }
        let outside = a.eat("outside");
        a.done()?;
        Ok(ShaftMagnet { across_mm, wide_mm, thick_mm, grade, over, gap_mm, outside })
    }

    /// `vias 4 near r1.2`
    fn more_vias(&self, n: &Syntax, prefix: &str) -> Result<MoreVias, Diag> {
        let mut a = Args::new(n);
        let count: u32 = a.some("a number of vias")?;
        a.expect("near")?;
        let at = a.peek().map(|x| x.span.clone());
        let (part, pin) = self.target(&mut a, prefix)?;
        a.done()?;
        let Some(pin) = pin else {
            let e = Diag::error("E021", format!("which pin of {} gets the vias?", self.parts[part].path))
                .help("for example `vias 4 near r1.2`");
            return Err(at.iter().fold(e, |e, at| e.at(at)));
        };
        Ok(MoreVias { pin: PinRef { part, pin }, count: count as usize, span: Some(n.head.span.clone()) })
    }

    fn target(&self, a: &mut Args, prefix: &str) -> Result<(usize, Option<usize>), Diag> {
        let t = a.next("a part or pin")?;
        let Value::Path(p) = &t.value else { return Err(wrong(t, "a part or pin")) };
        let (part, pin) = self.find_part(p, prefix)?;
        if !self.parts[part].template.def.on_board() {
            return Err(self.off_the_board(part, &t.span));
        }
        Ok((part, pin))
    }

    fn off_the_board(&self, part: usize, at: &Span) -> Diag {
        let why = if self.parts[part].template.def.off_board { "is an off-board part" } else { "stands in `harness`" };
        Diag::error("E044", format!("{} {why}, it is not on the board", self.parts[part].path))
            .at(at)
            .help("name a part of the device, such as the connector that it is plugged into")
    }

    /// A part, or a pin of one, by the path that a statement within `prefix`
    /// knows it under.
    fn find_part(&self, path: &Path, prefix: &str) -> Result<(usize, Option<usize>), Diag> {
        let wanted = path.dotted().ok_or_else(|| Diag::error("E021", "expected a part, found a call").at(&path.span))?;
        let known = || self.parts.iter().filter_map(|x| x.path.strip_prefix(prefix));
        let by_path = |p: &str| self.parts.iter().position(|x| x.path.strip_prefix(prefix) == Some(p));
        if let Some(p) = by_path(&wanted) {
            return Ok((p, None));
        }
        if let Some((part, pin)) = wanted.rsplit_once('.')
            && let Some(p) = by_path(part)
        {
            let def = &self.parts[p].template.def;
            return def.pin(pin).map(|k| (p, Some(k))).ok_or_else(|| {
                let d = Diag::error("E040", format!("{} has no pin `{pin}`", def.name)).at(&path.span);
                let pins = def.pins.iter().map(|x| format!("{part}.{}", x.name));
                let all: Vec<String> = known().map(str::to_string).chain(pins).collect();
                match closest(&wanted, all.iter().map(String::as_str)) {
                    Some(c) => d.help(format!("did you mean `{c}`?")),
                    None => d,
                }
            });
        }
        let known: Vec<&str> = known().collect();
        let inner: Vec<&str> = known.iter().copied().filter(|k| k.starts_with(&format!("{wanted}."))).collect();
        if !inner.is_empty() {
            return Err(Diag::error("E040", format!("`{wanted}` is a module, not a part"))
                .at(&path.span)
                .help(format!("its parts: {}", inner.join(", "))));
        }
        let d = Diag::error("E040", format!("there is no part `{wanted}` here")).at(&path.span);
        Err(match closest(&wanted, known) {
            Some(c) => d.help(format!("did you mean `{c}`?")),
            None => d,
        })
    }

    // --------------------------------------------------------------- pins

    fn assign_pins(&mut self) {
        let g = group(self, None);
        let resolved = infer::resolved(self, &g);
        let owners: BTreeSet<usize> = self.requests.iter().map(|r| r.part).collect();
        for part in owners {
            let ids: Vec<usize> = (0..self.requests.len()).filter(|&i| self.requests[i].part == part).collect();
            let template = self.parts[part].template.clone();
            let def = &template.def;
            let mut wired: BTreeMap<usize, &Span> = BTreeMap::new();
            for (a, b, span) in &self.edges {
                for t in [*a, *b] {
                    if let Terminal::Pin { part: p, pin } = self.terminals[t]
                        && p == part
                    {
                        wired.entry(pin).or_insert(span);
                    }
                }
            }
            // Lines of a bus that lead nowhere in the whole device. A pin that the source names is meant.
            let open = |r: &FunctionRequest| -> Vec<usize> {
                let roles = &pins::function(def, r.interface).unwrap().roles;
                let may = |k: &usize| r.interface == Interface::Spi && matches!(roles[*k].as_str(), "miso" | "mosi");
                (0..roles.len()).filter(may).filter(|k| g.of[r.first_terminal + k].is_none() && !r.fixed.contains_key(&roles[*k])).collect()
            };
            // What could not be wired was said already.
            if !self.diags.has_errors() {
                let silent = ids.iter().map(|&i| &self.requests[i]).filter(|r| open(r).len() == 2);
                let silent: Vec<Diag> = silent
                    .map(|r| {
                        Diag::error("E042", format!("neither `miso` nor `mosi` of spi({}) is wired, so nothing can be said on it", r.label))
                            .at(&r.span)
                            .help("wire at least one of them; the other may stay open and then takes no pin")
                    })
                    .collect();
                silent.into_iter().for_each(|d| self.diags.push(d));
            }
            let path = self.parts[part].path.clone();
            let requests: Vec<Request> = ids
                .iter()
                .map(|&i| {
                    let r = &self.requests[i];
                    let locked = self.project.lock.pins.get(&format!("{path}.{}", r.label));
                    let f = pins::function(def, r.interface).unwrap();
                    // The highest level that reaches this function from outside.
                    let volts = (0..f.roles.len())
                        .filter(|&k| infer::feels(r.interface, &f.roles[k]))
                        .filter_map(|k| Some(infer::level(self, &g, &resolved, g.of[r.first_terminal + k]?)?.0))
                        .fold(0.0, f64::max);
                    let weak = |p: &usize| infer::survives(self, &g, part, *p) < volts;
                    Request {
                        interface: r.interface,
                        label: r.label.clone(),
                        fixed: r.fixed.iter().map(|(role, (pin, _))| (role.clone(), *pin)).collect(),
                        locked: locked
                            .and_then(|names| names.iter().map(|n| if n == NO_PIN { Some(None) } else { def.pin(n).map(Some) }).collect()),
                        open: open(r),
                        unfit: (0..def.pins.len()).filter(weak).collect(),
                    }
                })
                .collect();
            let mut away: BTreeMap<usize, String> = wired.iter().map(|(p, at)| (*p, format!("is wired in line {}", at.line))).collect();
            // A crystal keeps its pins, also where the source has forgotten it: the check says so then.
            for need in &def.needs {
                let Need::Crystal { pins: (a, b), param } = *need else { continue };
                let param = &template.params[param];
                if let Some(ParamValue::Num(hertz)) = self.parts[part].given.get(&param.name).or(param.default.as_ref())
                    && hertz.value > 0.0
                {
                    for pin in [a, b] {
                        away.entry(pin).or_insert_with(|| format!("is for the crystal of `{}`", param.name));
                    }
                }
            }
            let taken: Vec<usize> = away.keys().copied().collect();
            let show = |i: usize| format!("{}({})", requests[i].interface.name(), requests[i].label);
            match pins::assign(def, &requests, &taken) {
                Ok(a) => {
                    let mut notes = Vec::new();
                    let names =
                        |pins: &[Option<usize>]| pins.iter().flatten().map(|p| def.pins[*p].name.as_str()).collect::<Vec<_>>().join("+");
                    for &i in &a.moved {
                        let new = &a.pins[i];
                        let old = requests[i].locked.as_deref().unwrap_or(&[]);
                        notes.push(
                            Diag::warning("E062", format!("{} moves from {} to {}", show(i), names(old), names(new)))
                                .at(&self.requests[ids[i]].span)
                                .help("boards made before need the firmware they were made for; to keep the pins, free what took them"),
                        );
                    }
                    for &(i, j) in &a.shared {
                        let timer = &pins::function(def, Interface::Pwm).unwrap().maps[a.choices[i]].peripheral;
                        notes.push(
                            Diag::note("E063", format!("{} and {} share {timer}, so they have the same frequency", show(i), show(j)))
                                .at(&self.requests[ids[j]].span)
                                .help(
                                    "the last call of hal_pwm_set() decides for both, which is fine for two lamps, not for a lamp and a servo; \
                                     hal_pulses() on one keeps the other silent while it sends",
                                ),
                        );
                    }
                    for n in notes {
                        self.diags.push(n);
                    }
                    for (&i, routed) in ids.iter().zip(a.choices.into_iter().zip(a.pins)) {
                        let r = &mut self.requests[i];
                        let (first, span) = (r.first_terminal, r.span.clone());
                        let (_, pins) = r.choice.insert(routed).clone();
                        for (role, pin) in pins.into_iter().enumerate() {
                            if let Some(pin) = pin {
                                let t = self.pin_terminal(part, pin);
                                self.connect(first + role, t, &span);
                            }
                        }
                    }
                }
                Err(f) => self.diags.push(self.pin_failure(def, &requests, &ids, &away, f)),
            }
        }
    }

    fn pin_failure(&self, def: &PartDef, requests: &[Request], ids: &[usize], away: &BTreeMap<usize, String>, f: Failure) -> Diag {
        let show = |i: usize| format!("{}({})", requests[i].interface.name(), requests[i].label);
        let at = |i: usize| &self.requests[ids[i]].span;
        match f {
            Failure::NoFunction { request } => {
                Diag::error("E060", format!("{} has no {}", def.name, requests[request].interface.name())).at(at(request))
            }
            Failure::BadPins { request } => {
                let r = &requests[request];
                let f = pins::function(def, r.interface).unwrap();
                let names = |m: &FunctionMap| m.show_pins(def, "+");
                let mut ways: Vec<String> = Vec::new();
                let mut blocked: BTreeMap<usize, &str> = BTreeMap::new();
                for m in f.maps.iter().filter(|m| pins::obeys(f, m, &r.fixed)) {
                    if !ways.contains(&names(m)) {
                        ways.push(names(m));
                    }
                    blocked.extend(m.pins.iter().flatten().filter_map(|p| Some((*p, away.get(p)?.as_str()))));
                }
                if ways.is_empty() {
                    let mut all: Vec<String> = f.maps.iter().map(names).collect();
                    all.dedup();
                    return Diag::error("E060", format!("{} cannot use the requested pins", show(request))).at(at(request)).help(format!(
                        "{} exists on {}",
                        r.interface.name(),
                        all.join(", ")
                    ));
                }
                let in_the_way: Vec<String> = blocked.iter().map(|(p, why)| format!("{} {why}", def.pins[*p].name)).collect();
                Diag::error("E060", format!("{} needs {}, but {}", show(request), ways.join(" or "), in_the_way.join(" and ")))
                    .at(at(request))
                    .help("free one of these pins, or ask for all functions by name and let the compiler choose")
            }
            Failure::TooMany { needed, free } => {
                Diag::error("E060", format!("{} is too small: {needed} pins needed, {free} are free", def.name))
                    .at(at(requests.len() - 1))
                    .help("drop a function, share a bus, or choose a bigger chip")
            }
            Failure::Conflict { requests: who } => {
                let names: Vec<String> = who.iter().map(|&i| show(i)).collect();
                Diag::error("E060", format!("{} cannot serve these at the same time: {}", def.name, names.join(", ")))
                    .at(at(*who.last().unwrap()))
                    .help("drop a fixed pin, use another peripheral, or choose a bigger chip")
            }
        }
    }
}

const HINTS: &str = "at, edge, near, away, feels or bottom";
const TEST_POINTS: &str = "auto, top or none";

/// In nihilo.lock, for a line of a bus that has no pin.
pub const NO_PIN: &str = "-";

/// The side of the board that a jig touches, if there is to be one.
fn test_points(n: &Syntax) -> Result<Option<Face>, Diag> {
    let mut a = Args::new(n);
    let arg = a.next(TEST_POINTS)?;
    a.done()?;
    match arg.word() {
        Some("auto") => Ok(Some(Face::Bottom)),
        Some("top") => Ok(Some(Face::Top)),
        Some("none") => Ok(None),
        _ => Err(wrong(arg, TEST_POINTS)),
    }
}

fn pin_names(def: &PartDef) -> String {
    def.pins.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")
}

fn module_param(n: &Syntax) -> Result<Param, Diag> {
    // Same syntax as a part parameter; reuse its reader through a tiny part.
    let mut a = Args::new(n);
    let p = crate::partdef::param(&mut a)?;
    a.done()?;
    Ok(p)
}

fn bind_module(m: &ModuleDef, args: &[Arg], at: &Span) -> Result<Row, Diag> {
    let mut row = Row::new();
    for (i, a) in args.iter().enumerate() {
        let p = match &a.name {
            Some(n) => m.params.iter().find(|p| p.name == n.text),
            None => m.params.get(i),
        }
        .ok_or_else(|| {
            if m.params.is_empty() {
                return no_arguments(&format!("module {}", m.name), &m.name).at(&a.span);
            }
            let names: Vec<&str> = m.params.iter().map(|p| p.name.as_str()).collect();
            Diag::error("E031", format!("module {} takes no such argument", m.name))
                .at(&a.span)
                .help(format!("its parameters: {}", names.join(", ")))
        })?;
        let v = match p.unit {
            Some(u) => ParamValue::Num(Quantity::new(quantity(a, u)?, u)),
            None => ParamValue::Text(a.word().or(a.str()).ok_or_else(|| wrong(a, "a word or a string"))?.to_string()),
        };
        if row.insert(p.name.clone(), v).is_some() {
            return Err(Diag::error("E031", format!("`{}` is given twice", p.name)).at(&a.span));
        }
    }
    for p in &m.params {
        if !row.contains_key(&p.name) {
            let v = p.default.clone().ok_or_else(|| Diag::error("E031", format!("module {} needs `{}`", m.name, p.name)).at(at))?;
            row.insert(p.name.clone(), v);
        }
    }
    Ok(row)
}

/// Names the body of a module gives to its ports, nets and parts.
fn declared(block: &[Stmt]) -> Vec<(String, Span)> {
    let instance = |i: &Instance| (i.name.text.clone(), i.name.span.clone());
    let mut out = Vec::new();
    for s in block {
        match &s.kind {
            StmtKind::Node(n) if matches!(n.head.text.as_str(), "port" | "net") => {
                out.extend(n.args.first().and_then(|a| Some((a.word()?.to_string(), a.span.clone()))));
            }
            StmtKind::Node(_) => {}
            StmtKind::Instance(i) => out.push(instance(i)),
            StmtKind::Chain(elems) => out.extend(elems.iter().filter_map(|e| match e {
                Elem::Instance(i) => Some(instance(i)),
                Elem::Path(_) => None,
            })),
        }
    }
    out
}

/// The body of a module with its arguments filled in: wherever a parameter
/// stands as an argument, its value takes its place.
fn substitute_block(block: &[Stmt], params: &Row) -> Vec<Stmt> {
    if params.is_empty() {
        return block.to_vec();
    }
    let args = |a: &[Arg]| substitute(a, params);
    let inner = |b: &Option<Vec<Stmt>>| b.as_ref().map(|b| substitute_block(b, params));
    let instance = |i: &Instance| Instance { args: args(&i.args), block: inner(&i.block), ..i.clone() };
    block
        .iter()
        .map(|s| Stmt {
            span: s.span.clone(),
            kind: match &s.kind {
                StmtKind::Node(n) => StmtKind::Node(Syntax { head: n.head.clone(), args: args(&n.args), block: inner(&n.block) }),
                StmtKind::Instance(i) => StmtKind::Instance(instance(i)),
                StmtKind::Chain(elems) => StmtKind::Chain(
                    elems
                        .iter()
                        .map(|e| match e {
                            Elem::Instance(i) => Elem::Instance(instance(i)),
                            Elem::Path(p) => Elem::Path(substitute_calls(p, params)),
                        })
                        .collect(),
                ),
            },
        })
        .collect()
}

fn substitute(args: &[Arg], params: &Row) -> Vec<Arg> {
    args.iter()
        .map(|a| {
            let value = match (&a.value, a.word().and_then(|w| params.get(w))) {
                (_, Some(ParamValue::Num(q))) => Value::Num(*q),
                (_, Some(ParamValue::Text(t))) => Value::Str(t.clone()),
                (Value::Path(p), None) => Value::Path(substitute_calls(p, params)),
                (Value::List(items), None) => Value::List(substitute(items, params)),
                (v, None) => v.clone(),
            };
            Arg { value, digits: None, ..a.clone() }
        })
        .collect()
}

fn substitute_calls(p: &Path, params: &Row) -> Path {
    let seg = |s: &Seg| Seg { name: s.name.clone(), call: s.call.as_ref().map(|c| substitute(c, params)) };
    Path { segs: p.segs.iter().map(seg).collect(), span: p.span.clone() }
}
