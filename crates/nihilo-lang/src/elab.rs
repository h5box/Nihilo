//! Elaboration: loads packages, instantiates modules and parts, and records
//! which terminals are wired together. Produces the flat netlist that
//! `infer` completes and `build` turns into a [`Design`](nihilo_ir::Design).

use crate::parser::{Arg, Elem, Instance, Node as Syntax, Path, Stmt, StmtKind, Value, Word, parse};
use crate::partdef::{Param, ParamValue, PartTemplate, Row, part_template, side};
use crate::pins::{self, Failure, Request};
use crate::project::{LockedPackage, Project};
use crate::read::{Args, closest, quantity, unknown, wrong};
use nihilo_ir::*;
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
    pub params: Vec<Param>,
    pub block: Vec<Stmt>,
}

/// Anything a wire can end on.
#[derive(Clone, Debug)]
pub enum Terminal {
    Pin { part: usize, pin: usize },
    Net(DeclaredNet),
    /// One role of an unassigned MCU function.
    Role { request: usize, role: usize },
}

#[derive(Clone, Debug)]
pub struct DeclaredNet {
    /// Full path; plain name at device level.
    pub name: String,
    /// 0 for nets of the device itself.
    pub depth: usize,
    pub kind: NetKind,
    pub volts: Option<f64>,
    pub span: Span,
}

pub struct PartBuild {
    pub path: String,
    pub template: Rc<PartTemplate>,
    pub given: Row,
    pub at: Option<Span>,
    /// Part indices in hints are positions in `Elab::parts`.
    pub hints: Vec<PlacementHint>,
    pub inferred: Option<String>,
    first_terminal: usize,
}

pub struct FunctionRequest {
    pub part: usize,
    pub interface: Interface,
    pub label: String,
    pub fixed: BTreeMap<String, usize>,
    pub span: Span,
    pub first_terminal: usize,
    /// Set once pins are assigned: index into the function's maps.
    pub choice: Option<usize>,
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
}

enum Entity {
    Net(usize),
    Part(usize),
    Module(Box<Scope>),
    Bundle(Bundle),
}

#[derive(Default)]
struct Scope {
    prefix: String,
    depth: usize,
    names: BTreeMap<String, Entity>,
    /// Arguments of the enclosing module, substituted into inner ones.
    params: Row,
}

pub struct Elab<'p> {
    pub project: &'p Project,
    pub diags: Diags,
    pub sources: BTreeMap<String, String>,
    pub types: BTreeMap<String, TypeDef>,
    pub locked: BTreeMap<String, LockedPackage>,
    pub parts: Vec<PartBuild>,
    pub terminals: Vec<Terminal>,
    pub edges: Vec<(usize, usize, Span)>,
    pub requests: Vec<FunctionRequest>,
    /// Statements of the `device` block that need the finished netlist.
    pub deferred: Vec<Syntax>,
    pub scenarios: Vec<Syntax>,
    pub brief: String,
    pub device_name: Option<Word>,
    pub board: BoardSpec,
    /// Cleared by `test-points none` in `board`.
    pub wants_test_points: bool,
    loading: Vec<String>,
}

const DEVICE_WORDS: &[&str] = &["brief", "net", "harness", "board", "enclosure", "limits", "evolve"];
const MODULE_WORDS: &[&str] = &["brief", "param", "net", "port", "harness", "layout"];

impl<'p> Elab<'p> {
    pub fn new(project: &'p Project) -> Self {
        Elab {
            project,
            diags: Diags::default(),
            sources: BTreeMap::new(),
            types: BTreeMap::new(),
            locked: BTreeMap::new(),
            parts: Vec::new(),
            terminals: Vec::new(),
            edges: Vec::new(),
            requests: Vec::new(),
            deferred: Vec::new(),
            scenarios: Vec::new(),
            brief: String::new(),
            device_name: None,
            board: BoardSpec::default(),
            wants_test_points: true,
            loading: Vec::new(),
        }
    }

    // --------------------------------------------------------------- files

    /// Parses the project's hardware file and everything it uses, then
    /// elaborates its `device`.
    pub fn run(&mut self) {
        let file = self.project.manifest.device.hardware.clone();
        let text = match std::fs::read_to_string(self.project.root.join(&file)) {
            Ok(t) => t,
            Err(e) => {
                self.diags.push(Diag::error("T001", format!("cannot read {file}: {e}")));
                return;
            }
        };
        let stmts = parse(&file, &text, &mut self.diags);
        self.sources.insert(file.clone(), text);
        // Inference needs passives whether or not the source mentions them.
        self.load_package("passive", None);
        let mut device: Option<Syntax> = None;
        for s in stmts {
            let StmtKind::Node(n) = s.kind else {
                self.diags.push(
                    Diag::error("E020", "parts and wires belong inside `device { .. }`").at(&s.span),
                );
                continue;
            };
            match n.head.text.as_str() {
                "use" => self.use_statement(&n),
                "part" | "module" => self.define(&n, "", "0"),
                "scenario" => self.scenarios.push(n),
                "device" if device.is_some() => {
                    self.diags.push(Diag::error("E041", "a project has exactly one `device`").at(&n.head.span));
                }
                "device" => device = Some(n),
                _ => self.diags.push(unknown(&n.head, &file, &["use", "device", "scenario", "part", "module"])),
            }
        }
        let Some(device) = device else {
            self.diags.push(Diag::error("E022", format!("{file} has no `device {{ .. }}` block")));
            return;
        };
        self.device_name = device.args.first().and_then(|a| {
            Some(Word { text: a.word()?.to_string(), span: a.span.clone() })
        });
        let mut scope = Scope::default();
        self.block(device.block.as_deref().unwrap_or(&[]), &mut scope, true);
        self.assign_pins();
    }

    fn use_statement(&mut self, n: &Syntax) {
        let mut path = String::new();
        let mut start: Option<Span> = None;
        let mut paths: Vec<(String, Span)> = Vec::new();
        let mut joined = false;
        for a in &n.args {
            match (&a.value, a.word()) {
                (Value::Sym("/"), _) => joined = true,
                (_, Some(w)) => {
                    if joined {
                        path = format!("{path}/{w}");
                    } else {
                        if let Some(s) = start.take() {
                            paths.push((std::mem::take(&mut path), s));
                        }
                        path = w.to_string();
                        start = Some(a.span.clone());
                    }
                    joined = false;
                }
                _ => self.diags.push(wrong(a, "a package path such as sensor/sht40")),
            }
        }
        if let Some(s) = start {
            paths.push((path, s));
        }
        for (p, s) in paths {
            self.load_package(&p, Some(&s));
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
                None => d.help("run `nihilo add` without arguments to list packages"),
            });
            return;
        };
        let file = format!("{path}/package.nhl");
        let Some(text) = pkg.text("package.nhl").map(str::to_string) else {
            self.diags.push(Diag::error("E010", format!("{file} is not UTF-8 text")).at_opt(at));
            return;
        };
        self.loading.push(path.to_string());
        let stmts = parse(&file, &text, &mut self.diags);
        self.sources.insert(file.clone(), text);
        let mut version = "0.0.0".to_string();
        for s in &stmts {
            let StmtKind::Node(n) = &s.kind else {
                self.diags.push(Diag::error("E020", "a package holds only definitions").at(&s.span));
                continue;
            };
            match n.head.text.as_str() {
                "package" => {
                    if let Some(v) = n.args.first().and_then(Arg::str) {
                        version = v.to_string();
                    }
                }
                "use" => self.use_statement(n),
                "part" | "module" => self.define(n, path, &version),
                "brief" => {}
                _ => self.diags.push(unknown(&n.head, &file, &["package", "brief", "use", "part", "module"])),
            }
        }
        self.loading.pop();
        let sha256 = pkg.sha256();
        if let Some(old) = self.project.lock.packages.get(path)
            && old.sha256 != sha256
        {
            self.diags.push(
                Diag::note("E012", format!("package {path} changed since the lock file was written ({} -> {version})", old.version))
                    .help("rerun check, sim and redteam before trusting earlier results"),
            );
        }
        self.locked.insert(path.to_string(), LockedPackage { version, sha256 });
    }

    fn define(&mut self, n: &Syntax, package: &str, version: &str) {
        let Some(name) = n.args.first().and_then(|a| Some(Word { text: a.word()?.into(), span: a.span.clone() })) else {
            self.diags.push(Diag::error("E021", format!("`{}` needs a name", n.head.text)).at(&n.head.span));
            return;
        };
        if !name.text.starts_with(|c: char| c.is_ascii_uppercase()) {
            self.diags.push(
                Diag::error("E021", format!("type names start with a capital letter: `{}`", name.text)).at(&name.span),
            );
        }
        if self.types.contains_key(&name.text) {
            self.diags.push(Diag::error("E041", format!("type {} is defined twice", name.text)).at(&name.span));
            return;
        }
        let block = n.block.as_deref().unwrap_or(&[]);
        let def = if n.head.text == "part" {
            let empty = crate::registry::Package { path: package.into(), files: BTreeMap::new() };
            let pkg = self.project.registry.get(package).cloned().unwrap_or(empty);
            TypeDef::Part(Rc::new(part_template(&name, block, &pkg, version, &mut self.diags)))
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
            TypeDef::Module(Rc::new(ModuleDef { name: name.text.clone(), params, block: rest }))
        };
        self.types.insert(name.text, def);
    }

    // --------------------------------------------------------------- blocks

    /// Declarations first, wires second, so statements may come in any order.
    fn block(&mut self, block: &[Stmt], scope: &mut Scope, device: bool) {
        self.declare(block, scope, device, false);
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

    /// `net V3V3 3.3V`, `net GND ground`, `net SENSE`; `port` reads the same.
    fn declare_net(&mut self, n: &Syntax, scope: &mut Scope) -> Result<(), Diag> {
        let mut a = Args::new(n);
        let arg = a.next("a name")?;
        let name = arg.word().ok_or_else(|| wrong(arg, "a name"))?;
        let (kind, volts) = if a.eat("ground") {
            (NetKind::Ground, Some(0.0))
        } else if a.peek().is_some() {
            (NetKind::Power, Some(a.quantity(Unit::Volt)?))
        } else {
            (NetKind::Signal, None)
        };
        a.done()?;
        let net = DeclaredNet {
            name: format!("{}{name}", scope.prefix),
            depth: scope.depth,
            kind,
            volts,
            span: arg.span.clone(),
        };
        let t = self.terminal(Terminal::Net(net));
        self.enter(scope, name, Entity::Net(t), &arg.span);
        Ok(())
    }

    fn enter(&mut self, scope: &mut Scope, name: &str, e: Entity, span: &Span) {
        if scope.names.contains_key(name) {
            self.diags.push(Diag::error("E041", format!("`{name}` is already defined here")).at(span));
        } else {
            scope.names.insert(name.to_string(), e);
        }
    }

    fn terminal(&mut self, t: Terminal) -> usize {
        self.terminals.push(t);
        self.terminals.len() - 1
    }

    fn instance(&mut self, i: &Instance, scope: &mut Scope, harness: bool) {
        let Some(ty) = self.types.get(&i.ty.text).cloned() else {
            let d = Diag::error("E030", format!("unknown part or module `{}`", i.ty.text)).at(&i.ty.span);
            let hint = closest(&i.ty.text, self.types.keys().map(String::as_str));
            self.diags.push(match hint {
                Some(c) => d.help(format!("did you mean `{c}`?")),
                None => d.help("add a `use` line for the package that defines it"),
            });
            return;
        };
        let args = substitute(&i.args, &scope.params);
        let path = format!("{}{}", scope.prefix, i.name.text);
        match ty {
            TypeDef::Part(t) => {
                let given = match t.bind_args(&args, &i.ty.span) {
                    Ok(g) => g,
                    Err(d) => return self.diags.push(d),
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
                let p = self.add_part(path, t, given, Some(i.name.span.clone()), None);
                self.enter(scope, &i.name.text, Entity::Part(p), &i.name.span);
                for s in i.block.iter().flatten() {
                    // Hints may name parts declared later, so they wait for `wire`.
                    if !matches!(&s.kind, StmtKind::Node(_)) {
                        self.diags.push(Diag::error("E020", "expected a placement hint").at(&s.span));
                    }
                }
            }
            TypeDef::Module(m) => {
                if let Some(b) = i.block.as_ref().and_then(|b| b.first()) {
                    self.diags.push(
                        Diag::error("E020", "a module instance takes no block").at(&b.span)
                            .help("place its parts with `place name.part ..` in `board`"),
                    );
                }
                let params = match bind_module(&m, &args, &i.ty.span) {
                    Ok(p) => p,
                    Err(d) => return self.diags.push(d),
                };
                if scope.depth > 16 {
                    self.diags.push(Diag::error("E041", format!("module {} contains itself", m.name)).at(&i.ty.span));
                    return;
                }
                let mut inner =
                    Scope { prefix: format!("{path}."), depth: scope.depth + 1, names: BTreeMap::new(), params };
                self.block(&m.block, &mut inner, false);
                self.enter(scope, &i.name.text, Entity::Module(Box::new(inner)), &i.name.span);
            }
        }
    }

    /// Adds a part and one terminal per pin.
    pub fn add_part(
        &mut self,
        path: String,
        template: Rc<PartTemplate>,
        given: Row,
        at: Option<Span>,
        inferred: Option<&str>,
    ) -> usize {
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
            hints: Vec::new(),
            inferred: inferred.map(str::to_string),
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

    fn node(&mut self, n: &Syntax, scope: &mut Scope, device: bool) -> Result<(), Diag> {
        let block = n.block.as_deref().unwrap_or(&[]);
        match n.head.text.as_str() {
            "net" => {}
            "harness" => self.wire(block, scope, device),
            "brief" => {
                let mut a = Args::new(n);
                let text = a.string("a description")?;
                if device {
                    self.brief = text.into();
                }
            }
            "port" if !device => {
                if n.block.is_some() {
                    self.interface_port(n, scope)?;
                }
            }
            "layout" if !device => {
                for s in block {
                    match &s.kind {
                        StmtKind::Node(p) if p.head.text == "place" => self.place(p, scope)?,
                        _ => return Err(Diag::error("E020", "`layout` holds only `place` statements").at(&s.span)),
                    }
                }
            }
            "board" if device => {
                for s in block {
                    let StmtKind::Node(b) = &s.kind else {
                        self.diags.push(Diag::error("E020", "unexpected statement in `board`").at(&s.span));
                        continue;
                    };
                    let r = if b.head.text == "place" {
                        self.place(b, scope)
                    } else if b.head.text == "test-points" {
                        test_points(b).map(|on| self.wants_test_points = on)
                    } else {
                        crate::device::board_statement(b, &mut self.board, &mut self.diags)
                    };
                    if let Err(d) = r {
                        self.diags.push(d);
                    }
                }
            }
            "enclosure" | "limits" | "evolve" if device => self.deferred.push(n.clone()),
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
        let arg = a.next("an interface")?;
        let interface = arg.word().and_then(Interface::parse).ok_or_else(|| wrong(arg, "an interface such as I2C"))?;
        a.done()?;
        let mut roles = Vec::new();
        for s in n.block.iter().flatten() {
            let StmtKind::Node(r) = &s.kind else {
                return Err(Diag::error("E020", "expected `role pin`").at(&s.span));
            };
            let mut a = Args::new(r);
            let arg = a.next("a pin")?;
            let Value::Path(p) = &arg.value else { return Err(wrong(arg, "a pin")) };
            match self.conn(p, scope)? {
                (Conn::Wire(t), _) => roles.push((r.head.text.clone(), t)),
                _ => return Err(wrong(arg, "a single pin")),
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
                    // A failed declaration was already reported.
                    let Some(Entity::Part(p)) = scope.names.get(&i.name.text) else {
                        if matches!(scope.names.get(&i.name.text), Some(Entity::Module(_))) {
                            return Err(Diag::error("E043", format!("module {} has no through path; wire its ports", i.ty.text))
                                .at(&i.name.span));
                        }
                        return Ok(());
                    };
                    (i.name.span.clone(), self.through(*p, &i.name.span)?)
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
                    return Err(Diag::error(
                        "E042",
                        format!("cannot connect {} to {}", a.interface.name(), b.interface.name()),
                    )
                    .at(span));
                }
                for (role, t) in &a.roles {
                    match b.roles.iter().find(|(r, _)| r == role) {
                        Some((_, u)) => self.connect(*t, *u, span),
                        None => {
                            return Err(Diag::error("E042", format!("the other side has no `{role}`")).at(span));
                        }
                    }
                }
            }
            _ => {
                return Err(Diag::error("E042", "one side is a single wire, the other a whole interface")
                    .at(span)
                    .help("name one signal of the interface, for example `.sda`"));
            }
        }
        Ok(())
    }

    /// Left and right ends of a two-terminal part inside a chain.
    fn through(&self, part: usize, span: &Span) -> Result<(Conn, Conn), Diag> {
        let def = &self.parts[part].template.def;
        match def.through {
            Some((l, r)) => Ok((Conn::Wire(self.pin_terminal(part, l)), Conn::Wire(self.pin_terminal(part, r)))),
            None => Err(Diag::error("E043", format!("{} has no obvious way through; name a pin", def.name))
                .at(span)
                .help(format!("its pins: {}", pin_names(def)))),
        }
    }

    /// Resolves a path in a chain to its two ends (equal unless it is a part).
    fn conn(&mut self, path: &Path, scope: &Scope) -> Result<(Conn, Conn), Diag> {
        let first = &path.segs[0];
        if first.call.is_some() {
            let d = Diag::error("E040", format!("`{}(..)` cannot start a path", first.name.text)).at(&path.span);
            return Err(if self.types.contains_key(&first.name.text) {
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
                    None => d.help("declare it with `net NAME` or `name: Type`"),
                });
            };
            match entity {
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
                    let c = self.part_member(part, next, segs.next(), scope)?;
                    self.nothing_after(segs.next())?;
                    return Ok((c.clone(), c));
                }
            }
        }
    }

    fn nothing_after(&self, seg: Option<&crate::parser::Seg>) -> Result<(), Diag> {
        match seg {
            None => Ok(()),
            Some(s) => Err(Diag::error("E040", format!("nothing called `{}` inside this", s.name.text)).at(&s.name.span)),
        }
    }

    fn bundle_role(&self, b: Bundle, seg: Option<&crate::parser::Seg>) -> Result<Conn, Diag> {
        let Some(s) = seg else { return Ok(Conn::Bundle(b)) };
        match b.roles.iter().find(|(r, _)| *r == s.name.text) {
            Some((_, t)) => Ok(Conn::Wire(*t)),
            None => {
                let names: Vec<&str> = b.roles.iter().map(|(r, _)| r.as_str()).collect();
                Err(Diag::error("E040", format!("{} has no `{}`", b.interface.name(), s.name.text))
                    .at(&s.name.span)
                    .help(names.join(", ")))
            }
        }
    }

    /// `part.PIN`, `part.port[.role]` or `mcu.function(label)[.role]`.
    fn part_member(
        &mut self,
        part: usize,
        seg: &crate::parser::Seg,
        role: Option<&crate::parser::Seg>,
        scope: &Scope,
    ) -> Result<Conn, Diag> {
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
            let args = substitute(args, &scope.params);
            let r = self.request(part, f, &args, &name.span)?;
            let roles: Vec<(String, usize)> = f
                .roles
                .iter()
                .enumerate()
                .map(|(i, r2)| (r2.clone(), self.requests[r].first_terminal + i))
                .collect();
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
        let Some(label) = args.first().filter(|a| a.name.is_none()).and_then(Arg::word) else {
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
            fixed.insert(role.text.clone(), pin);
        }
        if let Some(i) = self.requests.iter().position(|r| r.part == part && r.label == label) {
            if self.requests[i].interface != f.interface {
                return Err(Diag::error(
                    "E041",
                    format!("`{label}` is already used for {}", self.requests[i].interface.name()),
                )
                .at(span));
            }
            self.requests[i].fixed.extend(fixed);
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
            label: label.to_string(),
            fixed,
            span: span.clone(),
            first_terminal,
            choice: None,
        });
        Ok(request)
    }

    // --------------------------------------------------------------- placement hints

    fn instance_hints(&mut self, i: &Instance, scope: &Scope) {
        let Some(Entity::Part(p)) = scope.names.get(&i.name.text) else { return };
        for s in i.block.iter().flatten() {
            if let StmtKind::Node(n) = &s.kind {
                let mut args = vec![Arg {
                    name: None,
                    value: Value::Path(Path {
                        segs: vec![crate::parser::Seg { name: n.head.clone(), call: None }],
                        span: n.head.span.clone(),
                    }),
                    span: n.head.span.clone(),
                }];
                args.extend(n.args.iter().cloned());
                let as_place = Syntax { head: n.head.clone(), args, block: None };
                match self.hint(&mut Args::new(&as_place), scope) {
                    Ok(h) => self.parts[*p].hints.push(h),
                    Err(d) => self.diags.push(d),
                }
            }
        }
    }

    /// `place usb.j edge left at 17mm`
    fn place(&mut self, n: &Syntax, scope: &Scope) -> Result<(), Diag> {
        let mut a = Args::new(n);
        let arg = a.next("a part")?;
        let Value::Path(p) = &arg.value else { return Err(wrong(arg, "a part")) };
        let (part, pin) = self.find_part(p, scope)?;
        if pin.is_some() {
            return Err(wrong(arg, "a part, not a pin"));
        }
        let hint = self.hint(&mut a, scope)?;
        a.done()?;
        self.parts[part].hints.push(hint);
        Ok(())
    }

    fn hint(&mut self, a: &mut Args, scope: &Scope) -> Result<PlacementHint, Diag> {
        let arg = a.next("where to place it")?;
        match arg.word().unwrap_or("") {
            "at" => {
                let (x_mm, y_mm) = (a.mm()?, a.mm()?);
                let rot_deg = if a.eat("rot") { a.quantity(Unit::Degree)? } else { 0.0 };
                Ok(PlacementHint::At { x_mm, y_mm, rot_deg })
            }
            "edge" => {
                let s = a.next("a side of the board")?;
                let side = s.word().and_then(side).ok_or_else(|| wrong(s, "left, right, top or bottom"))?;
                let at_mm = if a.eat("at") { Some(a.mm()?) } else { None };
                Ok(PlacementHint::Edge { side, at_mm })
            }
            "near" => {
                let t = a.next("a part or pin")?;
                let Value::Path(p) = &t.value else { return Err(wrong(t, "a part or pin")) };
                let (part, pin) = self.find_part(p, scope)?;
                let within_mm = if a.eat("within") { a.mm()? } else { 3.0 };
                Ok(PlacementHint::Near { part, pin, within_mm })
            }
            "away" => {
                let t = a.next("a part")?;
                let Value::Path(p) = &t.value else { return Err(wrong(t, "a part")) };
                let (part, _) = self.find_part(p, scope)?;
                Ok(PlacementHint::Away { part, at_least_mm: a.mm()? })
            }
            "bottom" => Ok(PlacementHint::Bottom),
            _ => Err(wrong(arg, "at, edge, near, away or bottom")),
        }
    }

    fn find_part(&self, path: &Path, scope: &Scope) -> Result<(usize, Option<usize>), Diag> {
        let mut scope = scope;
        let mut segs = path.segs.iter();
        while let Some(seg) = segs.next() {
            match scope.names.get(&seg.name.text) {
                Some(Entity::Module(m)) => scope = m,
                Some(Entity::Part(p)) => {
                    let pin = match segs.next() {
                        None => None,
                        Some(s) => {
                            let def = &self.parts[*p].template.def;
                            Some(def.pin(&s.name.text).ok_or_else(|| {
                                Diag::error("E040", format!("{} has no pin `{}`", def.name, s.name.text)).at(&s.name.span)
                            })?)
                        }
                    };
                    return Ok((*p, pin));
                }
                _ => {
                    let d = Diag::error("E040", format!("there is no part `{}` here", seg.name.text)).at(&seg.name.span);
                    return Err(match closest(&seg.name.text, scope.names.keys().map(String::as_str)) {
                        Some(c) => d.help(format!("did you mean `{c}`?")),
                        None => d,
                    });
                }
            }
        }
        let inner: Vec<&str> = scope
            .names
            .iter()
            .filter(|(_, e)| matches!(e, Entity::Part(_)))
            .map(|(n, _)| n.as_str())
            .collect();
        Err(Diag::error("E040", "this is a module, not a part").at(&path.span).help(format!("its parts: {}", inner.join(", "))))
    }

    // --------------------------------------------------------------- pins

    fn assign_pins(&mut self) {
        let owners: BTreeSet<usize> = self.requests.iter().map(|r| r.part).collect();
        for part in owners {
            let ids: Vec<usize> = (0..self.requests.len()).filter(|&i| self.requests[i].part == part).collect();
            let template = self.parts[part].template.clone();
            let def = &template.def;
            let wired: BTreeSet<usize> = self
                .edges
                .iter()
                .flat_map(|(a, b, _)| [*a, *b])
                .filter_map(|t| match self.terminals[t] {
                    Terminal::Pin { part: p, pin } if p == part => Some(pin),
                    _ => None,
                })
                .collect();
            let path = self.parts[part].path.clone();
            let requests: Vec<Request> = ids
                .iter()
                .map(|&i| {
                    let r = &self.requests[i];
                    let locked = self.project.lock.pins.get(&format!("{path}.{}", r.label));
                    Request {
                        interface: r.interface,
                        label: r.label.clone(),
                        fixed: r.fixed.clone(),
                        preferred: locked.and_then(|names| names.iter().map(|n| def.pin(n)).collect()),
                    }
                })
                .collect();
            match pins::assign(def, &requests, &wired.into_iter().collect::<Vec<_>>()) {
                Ok(choices) => {
                    for (&i, c) in ids.iter().zip(choices) {
                        let r = &mut self.requests[i];
                        r.choice = Some(c);
                        let f = def.functions.iter().find(|f| f.interface == r.interface).unwrap();
                        let (first, span) = (r.first_terminal, r.span.clone());
                        for (role, &pin) in f.maps[c].pins.iter().enumerate() {
                            let t = self.pin_terminal(part, pin);
                            self.connect(first + role, t, &span);
                        }
                    }
                }
                Err(f) => self.diags.push(self.pin_failure(def, &requests, &ids, f)),
            }
        }
    }

    fn pin_failure(&self, def: &PartDef, requests: &[Request], ids: &[usize], f: Failure) -> Diag {
        let show = |i: usize| format!("{}({})", requests[i].interface.name(), requests[i].label);
        match f {
            Failure::NoFunction { request } => {
                Diag::error("E060", format!("{} has no {}", def.name, requests[request].interface.name()))
                    .at(&self.requests[ids[request]].span)
            }
            Failure::BadPins { request } => {
                let r = &requests[request];
                let pins: Vec<String> = def
                    .functions
                    .iter()
                    .filter(|f| f.interface == r.interface)
                    .flat_map(|f| &f.maps)
                    .map(|m| m.pins.iter().map(|p| def.pins[*p].name.as_str()).collect::<Vec<_>>().join("+"))
                    .collect();
                Diag::error("E060", format!("{} cannot use the requested pins", show(request)))
                    .at(&self.requests[ids[request]].span)
                    .help(format!("{} exists on {}", r.interface.name(), pins.join(", ")))
            }
            Failure::Conflict { requests: who } => {
                let names: Vec<String> = who.iter().map(|&i| show(i)).collect();
                Diag::error("E060", format!("{} cannot serve these at the same time: {}", def.name, names.join(", ")))
                    .at(&self.requests[ids[*who.last().unwrap()]].span)
                    .help("drop a fixed pin, use another peripheral, or choose a bigger chip")
            }
        }
    }
}

fn test_points(n: &Syntax) -> Result<bool, Diag> {
    let mut a = Args::new(n);
    let arg = a.next("auto or none")?;
    a.done()?;
    match arg.word() {
        Some("auto") => Ok(true),
        Some("none") => Ok(false),
        _ => Err(wrong(arg, "auto or none")),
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
            let names: Vec<&str> = m.params.iter().map(|p| p.name.as_str()).collect();
            let d = Diag::error("E031", format!("module {} takes no such argument", m.name)).at(&a.span);
            if names.is_empty() { d } else { d.help(format!("its parameters: {}", names.join(", "))) }
        })?;
        let v = match p.unit {
            Some(u) => ParamValue::Num(Quantity::new(quantity(a, u)?, u)),
            None => ParamValue::Text(
                a.word().or(a.str()).ok_or_else(|| wrong(a, "a word or a string"))?.to_string(),
            ),
        };
        row.insert(p.name.clone(), v);
    }
    for p in &m.params {
        if !row.contains_key(&p.name) {
            let v = p.default.clone().ok_or_else(|| {
                Diag::error("E031", format!("module {} needs `{}`", m.name, p.name)).at(at)
            })?;
            row.insert(p.name.clone(), v);
        }
    }
    Ok(row)
}

/// Replaces words that name a module parameter by its value.
fn substitute(args: &[Arg], params: &Row) -> Vec<Arg> {
    args.iter()
        .map(|a| match a.word().and_then(|w| params.get(w)) {
            Some(ParamValue::Num(q)) => Arg { value: Value::Num(*q), ..a.clone() },
            Some(ParamValue::Text(t)) => Arg { value: Value::Str(t.clone()), ..a.clone() },
            None => a.clone(),
        })
        .collect()
}
