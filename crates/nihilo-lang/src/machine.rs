//! `machine` blocks: devices on bodies, with joints, cables and stops.

use crate::parser::{Arg, Instance, Node as Syntax, StmtKind, Value, Word, parse};
use crate::project::{Found, MachineProject, Project};
use crate::read::{Args, Words, closest, each_node, once, quantity, range, said_once, unknown, with_beginnings, with_files, wrong};
use crate::scenario::{
    Frame, alone_at, device_expects, device_step, find_net, find_part, measured_net, moment, setting, source_text, stimulus, takes_text,
    window,
};
use crate::{Compiled, compile};
use nihilo_ir::machine::*;
use nihilo_ir::solid::{Form, Pose};
use nihilo_ir::{Action, Design, Diag, Diags, PartId, PinRef, Range, Span, Unit as Measure, format_si};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A device that a machine uses, compiled as if it were alone.
pub struct Used {
    /// Its directory in the project of the machine.
    pub place: String,
    /// Whether the machine names it itself, and not only one that stands in it.
    pub named: bool,
    pub project: Project,
    pub compiled: Compiled,
}

pub struct CompiledMachine {
    /// Present when neither it nor one of its devices has an error.
    pub machine: Option<Machine>,
    /// Of the machine alone; those of its devices are in [`Used::compiled`].
    pub diags: Diags,
    pub sources: BTreeMap<String, String>,
    /// In the order of [`Machine::designs`].
    pub devices: Vec<Used>,
    /// What its links are made of, if the source says it.
    pub bodies: Option<Bodies>,
    /// Every machine that stands in it, on all levels, once each. What they are made of stands in `machine` and `devices` as well.
    pub inner: Vec<Inner>,
    /// What it is called in its source.
    pub called: Option<String>,
}

/// A machine that is a part of another one.
pub struct Inner {
    /// As [`Machine::places`] names devices.
    pub place: String,
    pub project: MachineProject,
    /// As if it were alone.
    pub machine: Machine,
}

impl CompiledMachine {
    fn broken(diags: Diags, sources: BTreeMap<String, String>) -> CompiledMachine {
        CompiledMachine { machine: None, diags, sources, devices: Vec::new(), bodies: None, inner: Vec::new(), called: None }
    }
}

/// The solids of a machine and how they go together.
pub struct Bodies {
    /// Without a device: whose packages they are from and where the results are kept.
    pub project: Project,
    pub solids: Vec<nihilo_ir::solid::SolidSpec>,
    pub gears: Vec<nihilo_ir::gear::Cycloid>,
    pub assemblies: Vec<nihilo_ir::assembly::AssemblySpec>,
    /// Solids that nobody makes or buys: what something in the scene looks like.
    pub scenery: Vec<nihilo_ir::solid::SolidSpec>,
}

/// Compiles a machine and every device it uses.
pub fn compile_machine(project: &MachineProject) -> CompiledMachine {
    compile_at(project, "", &mut vec![real(&project.root)])
}

/// So that a directory with two names is one.
fn real(dir: &Path) -> PathBuf {
    crate::real_path(dir).unwrap_or_else(|_| dir.into())
}

/// `ahead` stands in front of the names of its files, for the machine around it has a `hw/main.nhl` too. `around` are the machines that
/// it is a part of, itself the last.
fn compile_at(project: &MachineProject, ahead: &str, around: &mut Vec<PathBuf>) -> CompiledMachine {
    let hardware = &project.manifest.hardware;
    let file = format!("{ahead}{hardware}");
    let mut diags = Diags::default();
    let mut sources = BTreeMap::new();
    let (mut devices, mut inner, mut parts) = (Vec::new(), Vec::new(), Vec::new());
    let text = match project.source(hardware) {
        Ok(t) => t,
        Err(d) => return CompiledMachine::broken(Diags(vec![d]), sources),
    };
    let stmts = parse(&file, &text, &mut diags);
    sources.insert(file.clone(), text);
    if diags.has_errors() {
        return CompiledMachine::broken(diags, sources);
    }
    let (mut machine, mut scenarios, mut beginnings) = (None, Vec::new(), Vec::new());
    let (mut packages, mut own) = (Vec::new(), Vec::new());
    let mut shelf: Option<Result<Project, Diags>> = None;
    for s in stmts {
        let StmtKind::Node(n) = s.kind else {
            diags.push(Diag::error("E020", "units belong inside `machine { .. }`").at(&s.span));
            continue;
        };
        match n.head.text.as_str() {
            "use" => {
                for (place, at) in n.package_paths(|a| diags.push(wrong(a, "the directory of a device, such as boards/joint"))) {
                    // What is no device below the machine may be a package with solids.
                    if !project.has_device(&place)
                        && shelf.get_or_insert_with(|| project.packages()).as_ref().is_ok_and(|p| p.registry.get(&place).is_some())
                    {
                        packages.push((place, at));
                    } else if let Some(m) = machine_in(project, &place) {
                        use_machine(
                            m,
                            &place,
                            &at,
                            around,
                            &mut Taken {
                                ahead,
                                devices: &mut devices,
                                inner: &mut inner,
                                parts: &mut parts,
                                sources: &mut sources,
                                diags: &mut diags,
                            },
                        );
                    } else {
                        use_device(project, &place, &at, &mut devices, &mut diags);
                    }
                }
            }
            "scenario" => scenarios.push(n),
            "before" => beginnings.push(n),
            "solid" | "gear" | "assembly" => own.push(n),
            "machine" if machine.is_some() => diags.push(Diag::error("E041", "a project has exactly one `machine`").at(&n.head.span)),
            "machine" => machine = Some(n),
            _ => diags.push(unknown(&n.head, &file, &["use", "machine", "scenario", "before", "solid", "gear", "assembly"])),
        }
    }
    let mut bodies = if packages.is_empty() && own.is_empty() {
        None
    } else {
        bodies(shelf.unwrap_or_else(|| project.packages()), &file, &packages, own, &mut sources, &mut diags)
    };
    let known: Vec<String> =
        (bodies.iter()).flat_map(|b| b.solids.iter().map(|s| &s.name).chain(b.assemblies.iter().map(|a| &a.name))).cloned().collect();
    let briefs = (bodies.iter())
        .flat_map(|b| b.solids.iter().map(|s| (&s.name, &s.brief)).chain(b.assemblies.iter().map(|a| (&a.name, &a.brief))))
        .filter(|(_, brief)| !brief.is_empty())
        .map(|(name, brief)| (name.clone(), brief.clone()))
        .collect();
    for of in parts.iter_mut().filter_map(|p: &mut Part| p.bodies.take()) {
        match &mut bodies {
            Some(b) => b.with(of),
            none => *none = Some(of),
        }
    }
    let broken = devices.iter().any(|u: &Used| u.compiled.design.is_none()) || parts.iter().any(|p| p.machine.is_none());
    let mut scenarios = with_beginnings(scenarios, beginnings, &mut diags);
    with_files(&mut scenarios, &|file| project.bytes(file), &mut diags);
    let called = machine.as_ref().and_then(|n| n.args.first()?.word()).map(String::from);
    let machine = match machine {
        None => {
            diags.push(Diag::error("E022", format!("{file} has no `machine {{ .. }}` block")));
            None
        }
        // Whatever is said of units without a device would be a false alarm.
        Some(_) if broken || diags.has_errors() => None,
        Some(n) => {
            let mut b = Builder {
                m: empty(project, &devices),
                devices: &devices,
                sources: &sources,
                types: types(&devices),
                bodies: known,
                briefs,
                told_within: Vec::new(),
                parts,
                airs: Vec::new(),
                prefixes: BTreeSet::new(),
                without_play: Vec::new(),
                moving: Vec::new(),
                measured: Vec::new(),
                diags: &mut diags,
            };
            b.machine(&n);
            for text in std::mem::take(&mut b.told_within) {
                // Two of a kind say it once.
                if !b.m.says.contains(&text) {
                    b.m.says.push(text);
                }
            }
            let silent = std::mem::take(&mut b.without_play);
            b.diags.0.extend(gears_without_play(&silent));
            // Names that do not exist because of an earlier mistake are no mistakes.
            if !b.diags.has_errors() {
                for n in &scenarios {
                    b.scenario(&joined(n, &b.prefixes), |s| source_text(&sources, s));
                }
            }
            Some(b.m)
        }
    };
    if let (Some(m), Some(b)) = (&machine, &mut bodies) {
        b.scenery(m, &mut diags);
    }
    said_once(&mut diags);
    let machine = machine.filter(|_| !diags.has_errors());
    CompiledMachine { machine, diags, sources, devices, bodies, inner, called }
}

/// Whoever writes numbers of a gear and not this one gets a joint that turns as no real one does.
fn gears_without_play(joints: &[(String, Span)]) -> Option<Diag> {
    let names: Vec<&str> = joints.iter().map(|(name, _)| name.as_str()).collect();
    let text = format!("nobody says how much play the gear has at {}, so it has none here; a real one has some", names.join(", "));
    let help = "write it behind `drive`, such as `backlash 0.5deg`, or `backlash 0mm` at a slide and `backlash 0deg` if none is meant";
    let note = Diag::note("J043", text).at(&joints.first()?.1).help(help);
    Some(names.into_iter().fold(note, Diag::about))
}

fn bodies(
    shelf: Result<Project, Diags>,
    file: &str,
    packages: &[(String, Span)],
    own: Vec<Syntax>,
    sources: &mut BTreeMap<String, String>,
    diags: &mut Diags,
) -> Option<Bodies> {
    let project = match shelf {
        Ok(p) => p,
        Err(e) => {
            diags.extend(e);
            return None;
        }
    };
    let mut e = crate::elab::Elab::new(&project);
    e.bodies(file, packages, own);
    let gears = e.gears();
    let solids = e.solids(&gears);
    let assemblies = e.assemblies(&solids);
    diags.extend(std::mem::take(&mut e.diags));
    sources.extend(std::mem::take(&mut e.sources));
    Some(Bodies { solids, gears, assemblies, scenery: Vec::new(), project })
}

/// What a machine is to the one that it stands in.
struct Part {
    /// Its name in its source, and where that is.
    called: String,
    place: String,
    /// With the devices of the machine around it. `None` if something is wrong with it, which has been said.
    machine: Option<Machine>,
    bodies: Option<Bodies>,
}

/// Where [`use_machine`] puts what it finds.
struct Taken<'a> {
    ahead: &'a str,
    devices: &'a mut Vec<Used>,
    inner: &'a mut Vec<Inner>,
    parts: &'a mut Vec<Part>,
    sources: &'a mut BTreeMap<String, String>,
    diags: &'a mut Diags,
}

/// The machine that a place holds, if it is one and no device.
fn machine_in(project: &MachineProject, place: &str) -> Option<MachineProject> {
    let dir = project.device_dir(place).filter(|dir| dir.join(crate::MANIFEST_FILE).is_file())?;
    // What is wrong with the manifest of a device is said where that is loaded.
    match Found::load(&dir) {
        Ok(Found::Machine(m)) => Some(MachineProject { any_package: project.any_package, ..m }),
        _ => None,
    }
}

fn use_machine(project: MachineProject, place: &str, at: &Span, around: &mut Vec<PathBuf>, to: &mut Taken) {
    if to.parts.iter().any(|p| p.place == place) {
        return to.diags.push(Diag::error("E041", format!("`use {place}` stands here twice")).at(at));
    }
    let root = real(&project.root);
    if around.contains(&root) {
        let text = format!("{place} stands in itself");
        return to.diags.push(Diag::error("E042", text).at(at).help("a machine is a part of larger ones only: take this `use` out"));
    }
    around.push(root);
    let ahead = format!("{}{place}/", to.ahead);
    let c = compile_at(&project, &ahead, around);
    around.pop();
    // Of its notes its own `check` tells.
    to.diags.0.extend(c.diags.0.into_iter().filter(|d| d.severity > nihilo_ir::Severity::Note));
    to.sources.extend(c.sources);
    let mut now = Vec::new();
    for u in c.devices {
        let dir = real(&u.project.root);
        now.push(to.devices.iter().position(|known| real(&known.project.root) == dir).unwrap_or(to.devices.len()));
        if now.last() == Some(&to.devices.len()) {
            to.devices.push(Used { place: format!("{place}/{}", u.place), named: false, ..u });
        }
    }
    for i in c.inner {
        to.inner.push(Inner { place: format!("{place}/{}", i.place), ..i });
    }
    let called = c.called.unwrap_or_default();
    let machine = c.machine.map(|mut m| {
        to.inner.push(Inner { place: place.into(), project, machine: m.clone() });
        m.units.iter_mut().for_each(|u| u.design = now[u.design]);
        let on_boards = m.units.iter_mut().flat_map(|u| u.stand_in.iter_mut().chain(u.held.iter_mut().map(|h| &mut h.by)));
        on_boards.chain(m.links.iter_mut().filter_map(|l| l.body.as_mut())).for_each(|b| *b = of_part(&called, b));
        m
    });
    let bodies = c.bodies.map(|b| b.of(&called));
    to.parts.push(Part { called, place: place.into(), machine, bodies });
}

/// How the solid of a machine is called in the one around it: `Cabinet-Door`. It is the name of files, too.
fn of_part(called: &str, name: &str) -> String {
    format!("{called}-{name}")
}

impl Bodies {
    /// Puts aside what only the scene has.
    fn scenery(&mut self, m: &Machine, diags: &mut Diags) {
        for l in m.loose_things() {
            let Some(body) = &l.body else { continue };
            if self.assemblies.iter().any(|a| a.name == *body) {
                let e = Diag::error("E031", format!("{body} is an assembly, and `{}` looks like one solid", l.name));
                diags.push(e.at_opt(l.origin.as_ref()).help("name a `solid`; nobody puts together what stands in a scene"));
            }
        }
        let put = |a: &nihilo_ir::assembly::AssemblySpec, name: &str| {
            a.steps.iter().any(|s| matches!(s, nihilo_ir::assembly::Step::Put(p) if p.what == name))
        };
        let units = m.units.iter().flat_map(|u| u.stand_in.iter().chain(u.held.iter().map(|h| &h.by)));
        let of_machine: BTreeSet<&String> = m.links.iter().filter_map(|l| l.body.as_ref()).chain(&m.body).chain(units).collect();
        let seen = |name: &String| m.loose_things().iter().any(|l| l.body.as_ref() == Some(name));
        let assemblies = &self.assemblies;
        let only_seen = |s: &mut nihilo_ir::solid::SolidSpec| {
            seen(&s.name) && !of_machine.contains(&s.name) && !assemblies.iter().any(|a| put(a, &s.name))
        };
        self.scenery.extend(self.solids.extract_if(.., only_seen));
    }

    fn of(mut self, called: &str) -> Bodies {
        let name = |n: &mut String| *n = of_part(called, n);
        self.gears.iter_mut().for_each(|g| name(&mut g.name));
        for s in &mut self.solids {
            name(&mut s.name);
            s.geared.iter_mut().for_each(|g| name(&mut g.gear));
        }
        for a in &mut self.assemblies {
            name(&mut a.name);
            for step in &mut a.steps {
                if let nihilo_ir::assembly::Step::Put(p) = step {
                    name(&mut p.what);
                }
            }
        }
        self
    }

    fn with(&mut self, more: Bodies) {
        self.solids.extend(more.solids);
        self.gears.extend(more.gears);
        self.assemblies.extend(more.assemblies);
    }
}

fn use_device(project: &MachineProject, place: &str, at: &Span, devices: &mut Vec<Used>, diags: &mut Diags) {
    if devices.iter().any(|u| u.place == place) {
        return diags.push(Diag::error("E041", format!("`use {place}` stands here twice")).at(at));
    }
    // A machine that stands in this one may have brought it.
    if let Some(dir) = project.device_dir(place).map(|dir| real(&dir))
        && let Some(u) = devices.iter_mut().find(|u| !u.named && real(&u.project.root) == dir)
    {
        u.named = true;
        return;
    }
    let Some(dir) = project.device_dir(place).filter(|dir| dir.join(crate::MANIFEST_FILE).is_file()) else {
        let e = Diag::error("E010", format!("there is no device in {place}")).at(at);
        let file = crate::MANIFEST_FILE;
        return diags.push(e.help(match project.manifest.devices.get(place) {
            Some(dir) => format!("`devices` in {file} says that it is in {dir}, and there is no {dir}/{file}"),
            None => format!("a machine uses projects below its own directory: {place}/{file}. `devices` in its {file} names others"),
        }));
    };
    match Project::load(&dir) {
        Ok(mut p) => {
            p.any_package = project.any_package;
            let compiled = compile(&p);
            devices.push(Used { place: place.into(), named: true, project: p, compiled });
        }
        Err(e) => e.0.into_iter().for_each(|mut d| {
            d.message = format!("{place}: {}", d.message);
            diags.push(d);
        }),
    }
}

impl Used {
    /// What is wrong with the device, told from the directory of the machine.
    pub fn told(&self, diags: &Diags) -> Diags {
        let one = |d: &Diag| {
            let mut d = d.clone();
            match d.span.as_mut().filter(|s| self.owns(&s.file)) {
                Some(s) => s.file = format!("{}/{}", self.place, s.file),
                None => d.message = format!("{}: {}", self.place, d.message),
            }
            d
        };
        Diags(diags.0.iter().map(one).collect())
    }

    /// Whether a place in this file is one of the device, not of a package that comes with the program.
    pub fn owns(&self, file: &str) -> bool {
        *file == self.project.manifest.device.hardware || self.project.owns(package(file))
    }

    /// The files that those places name. The machine has a `hw/main.nhl` too.
    pub fn sources(&self) -> impl Iterator<Item = (String, String)> {
        let own = self.compiled.sources.iter().filter(|(file, _)| self.owns(file));
        own.map(|(file, text)| (format!("{}/{file}", self.place), text.clone()))
    }
}

/// `sensor/x/package.nhl`: the path of the package a file belongs to.
fn package(file: &str) -> &str {
    file.rsplit_once('/').map_or(file, |(dir, _)| dir)
}

/// The name of each device in its own source.
fn types(devices: &[Used]) -> Vec<String> {
    devices.iter().map(|u| u.compiled.device.clone().filter(|_| u.named).unwrap_or_default()).collect()
}

fn empty(p: &MachineProject, devices: &[Used]) -> Machine {
    Machine {
        name: p.manifest.name.clone(),
        version: p.manifest.version.clone(),
        brief: String::new(),
        says: Vec::new(),
        designs: devices.iter().filter_map(|u| u.compiled.design.clone()).collect(),
        places: devices.iter().map(|u| u.place.clone()).collect(),
        units: Vec::new(),
        links: Vec::new(),
        joints: Vec::new(),
        cables: Vec::new(),
        rods: Vec::new(),
        stops: Vec::new(),
        buses: Vec::new(),
        fed: Vec::new(),
        drops: Vec::new(),
        commands: None,
        scenarios: Vec::new(),
        limits: MachineLimits::default(),
        body: None,
        loose: None,
        ground: None,
        scene: None,
    }
}

/// One action as a scenario of a machine writes it, such as `press hub/sw for 80ms`, for a machine that runs already.
pub fn machine_action(text: &str, m: &Machine) -> Result<MachineAction, Diag> {
    let one = crate::scenario::alone(text)?;
    let builder = Builder {
        m: m.clone(),
        devices: &[],
        sources: &BTreeMap::new(),
        types: Vec::new(),
        bodies: Vec::new(),
        briefs: BTreeMap::new(),
        told_within: Vec::new(),
        parts: Vec::new(),
        airs: Vec::new(),
        prefixes: m.parts().into_iter().map(String::from).collect(),
        without_play: Vec::new(),
        moving: Vec::new(),
        measured: Vec::new(),
        diags: &mut Diags::default(),
    };
    let step = builder.step(0.0, &joined(&one, &builder.prefixes))?;
    if let (MachineAction::Go { to }, Some(c)) = (&step.action, &m.commands)
        && let Some((_, j)) = c.words.iter().find(|(_, j)| to.iter().all(|(of, _)| of != j))
    {
        let e = Diag::error("E022", format!("where does {} have to go? The board is told of all in one line", m.joints[*j].name));
        return Err(e.help("name every joint"));
    }
    // What a board hears is what happens to a machine that runs.
    let all = builder.ordered(vec![step], &BTreeMap::new());
    let sent = all.iter().find(|s| matches!(s.action, MachineAction::Unit { .. })).or(all.first());
    Ok(sent.map(|s| s.action.clone()).unwrap_or(MachineAction::LetGo))
}

struct Builder<'a> {
    m: Machine,
    /// Parallel to the designs of the machine.
    devices: &'a [Used],
    sources: &'a BTreeMap<String, String>,
    types: Vec<String>,
    /// Names of solids and assemblies.
    bodies: Vec<String>,
    /// How those of them are called that have a `brief`.
    briefs: BTreeMap<String, String>,
    /// What the sources of the machines in this one tell those who build it.
    told_within: Vec<String>,
    /// Machines that may stand in this one.
    parts: Vec<Part>,
    /// The air that they were made for, by the names that they have here.
    airs: Vec<(String, Range, Span)>,
    /// `line/cabinet3` and whatever else stands before a `/` in the names of what they brought.
    prefixes: BTreeSet<String>,
    /// Joints with a gear of which the source does not say how much play it has.
    without_play: Vec<(String, Span)>,
    /// Names of all joints by their numbers, also of those whose turn has not come.
    moving: Vec<String>,
    /// Of each rod of this machine whether its stiffness and its mass are written, or follow from its length.
    measured: Vec<(bool, bool)>,
    diags: &'a mut Diags,
}

/// Of the time of a bus, unless the source says something else. A choice of ours: what is left is for
/// frames that have to be repeated and for those that wait for others to end.
const FULL: f64 = 0.8;

const WORDS: &[&str] =
    &["brief", "note", "body", "link", "joint", "rod", "cable", "stop", "bus", "fed", "commands", "limits", "loose", "ground", "scene"];

const AXES: &Words<[f64; 3]> = &[("x", [1.0, 0.0, 0.0]), ("y", [0.0, 1.0, 0.0]), ("z", [0.0, 0.0, 1.0])];

/// `z`, or `0 0.6 0.8` of any length.
fn direction(a: &mut Args) -> Result<[f64; 3], Diag> {
    const WANTED: &str = "a direction: x, y, z or three numbers";
    let first = a.next(WANTED)?;
    if first.num().is_none() {
        return crate::read::one_of(first, WANTED, AXES);
    }
    let v = [quantity(first, Measure::One)?, a.quantity(Measure::One)?, a.quantity(Measure::One)?];
    let length = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    if length == 0.0 || !length.is_finite() {
        return Err(wrong(first, WANTED).help("`0 0 0` points nowhere"));
    }
    Ok(v.map(|x| x / length))
}

fn point(a: &mut Args) -> Result<[f64; 3], Diag> {
    Ok([a.mm()?, a.mm()?, a.mm()?])
}

/// `at 0mm 0mm 80mm turn y 90deg turn z 45deg`, both only if they are there. One turn after the
/// other, about axes of what it stands on.
fn pose(a: &mut Args) -> Result<Pose, Diag> {
    let mut p = Pose::default();
    if a.eat("at") {
        p.at_mm = point(a)?;
    }
    while a.eat("turn") {
        let axis = direction(a)?;
        p = p.turned(axis, a.quantity(Measure::Degree)?);
    }
    Ok(p)
}

/// `box 20mm x 20mm x 100mm at 0mm 0mm 5mm` or `cylinder 30mm x 80mm`, behind the word. Both stand on their place: in the middle of x and y, and from
/// there up along z.
fn form(a: &mut Args, word: &str) -> Result<(Form, Pose), Diag> {
    let (w, d) = a.size2()?;
    if word == "cylinder" {
        return Ok((Form::Cylinder { radius: 0.5 * w, height: d }, pose(a)?));
    }
    a.eat("x");
    let h = a.size()?;
    Ok((Form::Box { low: [-0.5 * w, -0.5 * d, 0.0], high: [0.5 * w, 0.5 * d, h] }, pose(a)?))
}

/// What a link is made of, as its lines say it.
#[derive(Default)]
struct Made {
    forms: Vec<(Form, Pose)>,
    made_of: Option<Material>,
    kg: Option<f64>,
    centre: Option<[f64; 3]>,
    inertia: Option<[f64; 6]>,
}

/// s. What comes later than this nobody steers by.
const LATEST: f64 = 2.0;

impl Made {
    /// Whether the line is one of these.
    fn read(&mut self, x: &Syntax, a: &mut Args) -> Result<bool, Diag> {
        match x.head.text.as_str() {
            "box" | "cylinder" => self.forms.push(form(a, &x.head.text)?),
            "material" => {
                let arg = a.next("a material")?;
                self.made_of = Some(arg.called().and_then(material).ok_or_else(|| {
                    let known = METALS.iter().map(|m| m.0).chain(nihilo_ir::PLASTICS.iter().map(|p| p.name));
                    wrong(arg, "a material").help(format!("one of {}; or give the link its `mass`", known.collect::<Vec<_>>().join(", ")))
                })?);
            }
            "mass" => self.kg = Some(a.positive(Measure::Gram)? * 1e-3),
            "centre" => self.centre = Some(point(a)?),
            "inertia" => {
                let one = Measure::KilogramSquareMetre;
                let mut j = [a.positive(one)?, a.positive(one)?, a.positive(one)?, 0.0, 0.0, 0.0];
                if a.peek().is_some() {
                    for v in &mut j[3..] {
                        *v = a.quantity(one)?;
                    }
                }
                if !possible(&j) {
                    let e = Diag::error("E021", "no body has these moments of inertia").at(&x.head.span);
                    return Err(e.help("no moment about an axis exceeds the sum of the other two; xx yy zz, then xy xz yz"));
                }
                self.inertia = Some(j);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Its shapes, each with what it is filled with, and what all of it weighs.
    fn weighed(self) -> (Vec<Shape>, Mass) {
        // With a mass and no material the shapes are filled evenly.
        let stuff = self.made_of.unwrap_or(Material { name: String::new(), density: 1.0 });
        let mut shapes: Vec<Shape> = self.forms.into_iter().map(|(form, at)| Shape { form, at, material: stuff.clone() }).collect();
        let weigh = |shapes: &[Shape]| shapes.iter().filter_map(Shape::mass).fold(Mass::default(), |a, b| a.with(&b));
        let mut own = weigh(&shapes);
        if let Some(kg) = self.kg {
            if !shapes.is_empty() {
                let more = kg / own.kg;
                shapes.iter_mut().for_each(|s| s.material.density *= more);
                own = weigh(&shapes);
            }
            own.kg = kg;
        }
        let (centre_mm, inertia) = (self.centre.unwrap_or(own.centre_mm), self.inertia.unwrap_or(own.inertia));
        (shapes, Mass { centre_mm, inertia, ..own })
    }
}

/// `0.8 stiffness 20kN/m`, behind `friction`.
fn holds(a: &mut Args) -> Result<Ground, Diag> {
    let friction = not_negative(a, Measure::One)?;
    let stiffness = if a.eat("stiffness") { Some(a.positive(Measure::NewtonPerMetre)?) } else { None };
    Ok(Ground { friction, stiffness })
}

/// A name that something in a machine is given or called by.
fn place(all: &[&str], arg: &Arg, what: &str) -> Result<usize, Diag> {
    let name = arg.word().ok_or_else(|| wrong(arg, what))?;
    all.iter().position(|n| *n == name).ok_or_else(|| {
        let e = Diag::error("E040", format!("there is no {} `{name}`", what.split_once(' ').map_or(what, |(_, w)| w))).at(&arg.span);
        match closest(name, all.iter().copied()) {
            Some(c) => e.help(format!("did you mean `{c}`?")),
            None if all.is_empty() => e.help("the machine has none"),
            None => e.help(format!("it has {}", all.join(", "))),
        }
    })
}

/// `elbow/` in front of what is meant of it.
fn of_unit(units: &[&str], a: &mut Args, what: &str) -> Result<UnitId, Diag> {
    let arg = a.next(what)?;
    let unit = place(units, arg, "a unit")?;
    match a.peek().map(|x| &x.value) {
        Some(Value::Sym("/")) => {
            a.next("`/`")?;
            Ok(unit)
        }
        _ => Err(wrong(arg, what).help(format!("the unit comes first: `{}/..`", units[unit]))),
    }
}

/// `end.position 1`, from the position on.
fn set_to(arg: &Arg, a: &mut Args, d: &Design) -> Result<Setting, Diag> {
    let (part, def) = stimulus(arg, d)?;
    Ok(Setting { part, stimulus: def.name.clone(), value: setting(a, def)? })
}

fn of_harness(d: &Design, arg: &Arg) -> Result<PartId, Diag> {
    let part = find_part(d, arg)?;
    if !d.def(part).is_virtual() {
        return Err(wrong(arg, "a part of its `harness` block").help("what is soldered to the board is there in every machine"));
    }
    Ok(part)
}

/// `fan(inertia: 0)`: the part, and what it is given.
fn with_harness(d: &Design, arg: &Arg, word: &str) -> Result<(PartId, Option<Vec<Arg>>), Diag> {
    let mut alone = arg.clone();
    let call = match &mut alone.value {
        Value::Path(p) => p.segs.last_mut().and_then(|s| s.call.take()),
        _ => None,
    };
    let part = of_harness(d, &alone)?;
    let unnamed = call.iter().flatten().find(|a| a.name.is_none());
    if let Some(a) = unnamed {
        return Err(wrong(a, "a parameter with its value").help(format!("such as `{}(inertia: 0)`", d.parts[part].path)));
    }
    if let Some(a) = call.iter().flatten().next().filter(|_| word == "without") {
        return Err(Diag::error("E031", "what is not there takes no parameters").at(&a.span).help("take them out, or write `with`"));
    }
    Ok((part, call.filter(|c| !c.is_empty())))
}

fn ask(asked: &mut Vec<(PartId, Vec<Arg>)>, part: PartId, args: Vec<Arg>, at: &Arg) -> Result<(), Diag> {
    if asked.iter().any(|(p, _)| *p == part) {
        return Err(Diag::error("E041", "this part gets its parameters twice").at(&at.span).help("write all of them in one `with`"));
    }
    asked.push((part, args));
    Ok(())
}

/// The device compiled once more with these arguments for parts of its `harness`. A board is built once and for every use, so whatever
/// is not one of these parts has to stay as it is.
fn given(d: &Design, used: &Used, asked: &[(PartId, Vec<Arg>)], sources: &BTreeMap<String, String>) -> Result<Vec<Given>, Diags> {
    if asked.is_empty() {
        return Ok(Vec::new());
    }
    let by_path = asked.iter().map(|(part, args)| (d.parts[*part].path.clone(), args.clone())).collect();
    let c = crate::compile_with(&used.project, by_path);
    let Some(other) = c.design else {
        return Err(used.told(&Diags(c.diags.0.into_iter().filter(|d| d.severity == nihilo_ir::Severity::Error).collect())));
    };
    let mine = |p: PartId| asked.iter().any(|(part, _)| *part == p);
    let like = |p: PartId| {
        let (a, b) = (&d.parts[p], other.parts.get(p)?);
        let same = (&a.path, &a.pins) == (&b.path, &b.pins)
            && (mine(p) || (&a.value, &a.elements, &a.params, &a.source.mpn) == (&b.value, &b.elements, &b.params, &b.source.mpn));
        same.then_some(())
    };
    let changed = (0..d.parts.len()).find(|p| like(*p).is_none());
    if changed.is_some() || d.parts.len() != other.parts.len() {
        let what = changed.map_or("its parts".to_string(), |p| d.parts[p].path.clone());
        let at = &asked[0].1[0].span;
        let e = Diag::error("E031", format!("with this {} of {} would be another one", what, used.place)).at(at);
        return Err(Diags(vec![e.help("a board is made once for every machine: say it in its own source")]));
    }
    let one = |(part, args): &(PartId, Vec<Arg>)| {
        let args: Vec<String> = args.iter().map(|a| source_text(sources, &a.span)).collect();
        let said = format!("{}({})", d.parts[*part].path, args.join(", "));
        Given { part: *part, said, is: other.parts[*part].clone(), def: other.def(*part).clone() }
    };
    Ok(asked.iter().map(one).collect())
}

/// Milliseconds or none: `for 200ms`.
fn hold(a: &mut Args) -> Result<Option<f64>, Diag> {
    if a.eat("for") { a.positive(Measure::Second).map(Some) } else { Ok(None) }
}

fn not_negative(a: &mut Args, unit: Measure) -> Result<f64, Diag> {
    let arg = a.next(unit.noun())?;
    match quantity(arg, unit)? {
        v if v >= 0.0 => Ok(v),
        _ => Err(wrong(arg, &format!("{} that is not negative", unit.noun()))),
    }
}

fn not_zero(a: &mut Args, what: &str, unit: Measure) -> Result<f64, Diag> {
    let arg = a.next(what)?;
    match quantity(arg, unit)? {
        0.0 => Err(wrong(arg, &format!("{what} that is not 0"))),
        v => Ok(v),
    }
}

/// Of a slide whose shaft has no lead.
/// As many as the engine has room for.
const BELT_OVER: usize = 2;
const FAR: &str = "how far does one turn move this slide?";
const LEAD: &str = "`lead 8mm` after the shaft";

/// More than nothing and at most all.
fn share(a: &mut Args) -> Result<f64, Diag> {
    let arg = a.next(Measure::Percent.noun())?;
    match quantity(arg, Measure::Percent)? {
        v if v > 0.0 && v <= 1.0 => Ok(v),
        _ => Err(wrong(arg, "a percentage above 0% and up to 100%")),
    }
}

fn radians(r: Range) -> Range {
    Range::new(r.min.to_radians(), r.max.to_radians())
}

fn missing(at: &Span, text: String, help: &str) -> Diag {
    Diag::error("E022", text).at(at).help(help)
}

/// The same with `cabinet3/pump` as one name wherever `cabinet3` holds a machine, so that nobody behind this has to know of levels.
fn joined(n: &Syntax, prefixes: &BTreeSet<String>) -> Syntax {
    let mut args: Vec<Arg> = Vec::new();
    for a in &n.args {
        let level = match &args[..] {
            [.., before, slash] if slash.value == Value::Sym("/") => before.word().filter(|w| prefixes.contains(*w)).map(String::from),
            _ => None,
        };
        let (Some(level), Value::Path(p)) = (level, &a.value) else {
            args.push(a.clone());
            continue;
        };
        let mut p = p.clone();
        p.segs[0].name.text = format!("{level}/{}", p.segs[0].name.text);
        args.pop();
        let first = args.pop().map_or_else(|| a.span.clone(), |x| x.span);
        let span = Span { line: first.line, col: first.col, ..a.span.clone() };
        args.push(Arg { value: Value::Path(p), span, ..a.clone() });
    }
    let block = n.block.as_deref().map(|b| b.iter().map(|s| joined_in(s, prefixes)).collect());
    Syntax { head: n.head.clone(), args, block }
}

fn joined_in(s: &crate::parser::Stmt, prefixes: &BTreeSet<String>) -> crate::parser::Stmt {
    let kind = match &s.kind {
        StmtKind::Node(n) => StmtKind::Node(joined(n, prefixes)),
        StmtKind::Instance(i) => {
            let block = i.block.as_deref().map(|b| b.iter().map(|s| joined_in(s, prefixes)).collect());
            StmtKind::Instance(Instance { block, ..i.clone() })
        }
        other => other.clone(),
    };
    crate::parser::Stmt { kind, span: s.span.clone() }
}

impl Builder<'_> {
    fn machine(&mut self, n: &Syntax) {
        let devices = self.types.iter().zip(&self.m.places).filter(|(name, _)| !name.is_empty());
        let mut seen: Vec<(&String, &String)> = Vec::new();
        for (name, place) in devices.chain(self.parts.iter().map(|p| (&p.called, &p.place))) {
            if let Some((_, first)) = seen.iter().find(|(known, _)| *known == name) {
                let text = format!("{first} and {place} are both called {name} in their sources");
                self.diags.push(Diag::error("E041", text).help("rename one of them in its source"));
            }
            seen.push((name, place));
        }
        let mut a = Args::new(n);
        if let Err(e) = a.word("the name of the machine").map(|_| ()).and_then(|()| a.done()) {
            self.diags.push(e);
        }
        let block = n.block.as_deref().unwrap_or(&[]);
        once(block, &["brief", "body", "commands", "limits", "loose", "ground", "scene"], self.diags);
        // Things may be used before the line that brings them in.
        let mut whole = std::borrow::Cow::Borrowed(block);
        for word in ["link", "part", "unit", "joint", "rod", "cable", "stop", "bus", "fed", "commands", "rest"] {
            if word == "unit" && !self.prefixes.is_empty() {
                whole = whole.iter().map(|s| joined_in(s, &self.prefixes)).collect::<Vec<_>>().into();
            }
            if word == "joint" {
                let named = |s: &crate::parser::Stmt| match &s.kind {
                    StmtKind::Node(n) if n.head.text == "joint" => Args::new(n).word("a name").ok().map(String::from),
                    _ => None,
                };
                self.moving = self.m.joints.iter().map(|j| j.name.clone()).chain(whole.iter().filter_map(named)).collect();
            }
            for s in whole.iter() {
                let done = match &s.kind {
                    StmtKind::Instance(i) if word == "part" => self.within(i),
                    StmtKind::Instance(i) if word == "unit" => self.unit(i),
                    StmtKind::Node(n) if n.head.text == word => match word {
                        "link" => self.link(n),
                        "joint" => self.joint(n),
                        "rod" => self.rod(n),
                        "cable" => self.cable(n),
                        "stop" => self.stop(n),
                        "bus" => self.bus(n),
                        "fed" => self.fed(n),
                        "commands" => self.commands(n),
                        _ => Err(unknown(&n.head, "a machine", WORDS)),
                    },
                    StmtKind::Node(n) if word == "rest" => match n.head.text.as_str() {
                        "brief" => self.brief(n),
                        "note" => self.note(n),
                        "body" => self.body(&mut Args::new(n)).map(|name| self.m.body = Some(name)),
                        "limits" => self.limits(n),
                        "loose" => self.loose(n),
                        "ground" => self.ground(n),
                        "scene" => self.scene(n),
                        known if WORDS.contains(&known) => Ok(()),
                        _ => Err(unknown(&n.head, "a machine", WORDS)),
                    },
                    StmtKind::Chain(_) if word == "rest" => Err(Diag::error("E020", "units are not wired to each other pin by pin")
                        .at(&s.span)
                        .help("a cable joins two connectors: `cable bus from hub/j1 to elbow/j1 { length 300mm; section 0.25mm2 }`")),
                    _ => Ok(()),
                };
                if let Err(e) = done {
                    self.diags.push(e);
                }
            }
            // Without its links nobody can tell what is wrong with a joint.
            if self.diags.has_errors() {
                return;
            }
        }
        self.tree(n);
        if !self.diags.has_errors() {
            self.belts();
            self.chains();
        }
        self.air();
    }

    fn brief(&mut self, n: &Syntax) -> Result<(), Diag> {
        let mut a = Args::new(n);
        self.m.brief = a.string("a sentence in quotes")?.into();
        a.done()
    }

    fn note(&mut self, n: &Syntax) -> Result<(), Diag> {
        let mut a = Args::new(n);
        self.m.says.push(a.note()?);
        a.done()
    }

    fn limits(&mut self, n: &Syntax) -> Result<(), Diag> {
        const KNOWN: &[&str] = &["ambient", "cable-drop", "quantity", "mass"];
        let l = &mut self.m.limits;
        let block = n.block.as_deref().unwrap_or(&[]);
        once(block, KNOWN, self.diags);
        each_node(block, "the limits of a machine", KNOWN, self.diags, |x, _, _| {
            let mut a = Args::new(x);
            match x.head.text.as_str() {
                "ambient" => l.ambient = a.range(Measure::Celsius)?,
                "cable-drop" => {
                    l.cable_drop = share(&mut a)?;
                    self.m.drops.push((String::new(), l.cable_drop));
                }
                "quantity" => l.quantity = a.some("a number of machines")?,
                "mass" => l.mass_kg = Some(a.positive(Measure::Gram)? * 1e-3),
                _ => return Ok(false),
            }
            a.done().map(|()| true)
        });
        Args::new(n).done()
    }

    /// The name that a statement begins with, if nothing of its kind has it.
    fn name(&self, word: &Word, taken: impl Iterator<Item = (String, Option<Span>)>) -> Result<String, Diag> {
        for (name, _) in taken {
            if name == word.text {
                return Err(Diag::error("E041", format!("`{name}` is defined twice")).at(&word.span).help("rename one of them"));
            }
        }
        Ok(word.text.clone())
    }

    fn named(&self, a: &mut Args, what: &str, taken: Vec<String>) -> Result<String, Diag> {
        let arg = a.next(what)?;
        let text = arg.word().ok_or_else(|| wrong(arg, what))?;
        self.name(&Word { text: text.into(), span: arg.span.clone() }, taken.into_iter().map(|t| (t, None)))
    }

    fn links(&self) -> Vec<&str> {
        self.m.links.iter().map(|l| l.name.as_str()).collect()
    }
    fn joints(&self) -> Vec<&str> {
        self.m.joints.iter().map(|l| l.name.as_str()).collect()
    }
    fn cables(&self) -> Vec<&str> {
        self.m.cables.iter().map(|l| l.name.as_str()).collect()
    }
    fn stops(&self) -> Vec<&str> {
        self.m.stops.iter().map(|l| l.name.as_str()).collect()
    }
    fn units(&self) -> Vec<&str> {
        self.m.units.iter().map(|l| l.name.as_str()).collect()
    }

    /// `elbow/` of `elbow/motor.shaft`; what comes after it is the next argument.
    fn of_unit(&self, a: &mut Args, what: &str) -> Result<UnitId, Diag> {
        of_unit(&self.units(), a, what)
    }

    fn part(&self, a: &mut Args, what: &str) -> Result<(UnitId, PartId), Diag> {
        let unit = self.of_unit(a, what)?;
        Ok((unit, find_part(self.m.design(unit), a.next(what)?)?))
    }

    /// `commands hub/pc "go {turn} {shoulder}\n"`
    fn commands(&mut self, n: &Syntax) -> Result<(), Diag> {
        const WANTED: &str = "a line with the places of joints in it, such as \"go {elbow} {wrist}\\n\"";
        let mut a = Args::new(n);
        let (unit, part) = self.part(&mut a, "a terminal of a unit, such as hub/pc")?;
        takes_text(self.m.design(unit), part, &n.args[n.args.len().saturating_sub(2)])?;
        let arg = a.next(WANTED)?.clone();
        let Value::Str(text) = &arg.value else { return Err(wrong(&arg, WANTED)) };
        a.done()?;
        let (mut words, mut rest) = (Vec::new(), text.as_str());
        while let Some((word, more)) = rest.split_once('{') {
            let (name, behind) = more.split_once('}').ok_or_else(|| wrong(&arg, WANTED))?;
            let joint = self.m.joints.iter().position(|j| j.name == name && j.kind != JointKind::Fixed).ok_or_else(|| {
                let e = Diag::error("E040", format!("there is no joint `{name}` that moves")).at(&arg.span);
                e.help(format!("it has {}", self.joints().join(", ")))
            })?;
            if words.iter().any(|(_, j)| *j == joint) {
                return Err(Diag::error("E041", format!("`{name}` is there twice")).at(&arg.span));
            }
            words.push((word.to_string(), joint));
            rest = behind;
        }
        if words.is_empty() || words[1..].iter().any(|(w, _)| w.is_empty()) {
            return Err(wrong(&arg, WANTED));
        }
        self.m.commands = Some(Commands { unit, part, words, end: rest.to_string() });
        Ok(())
    }

    /// `80deg`, within the range of the joint.
    fn place_of(&self, joint: JointId, arg: &Arg) -> Result<f64, Diag> {
        let j = &self.m.joints[joint];
        let v = match j.kind {
            JointKind::Slide => quantity(arg, Measure::Metre)?,
            _ => quantity(arg, Measure::Degree)?.to_radians(),
        };
        if !j.range.contains(v) || j.kind == JointKind::Fixed {
            return Err(Diag::error("E070", format!("{} goes from {}", j.name, show_range(&j.range, j.kind))).at(&arg.span));
        }
        Ok(v)
    }

    /// Whoever writes `go` has the line for the board sent, and whoever sends that line has a `go`. `at`: where the joints are ordered to.
    fn ordered(&self, steps: Vec<MachineStep>, at: &BTreeMap<JointId, f64>) -> Vec<MachineStep> {
        let Some(c) = &self.m.commands else { return steps };
        let mut at: Vec<f64> = c.words.iter().map(|(_, j)| at.get(j).copied().unwrap_or(0.0)).collect();
        let mut out = Vec::new();
        for s in steps {
            let heard = match &s.action {
                MachineAction::Unit { unit, action: Action::Send { part, bytes } } if (*unit, *part) == (c.unit, c.part) => {
                    std::str::from_utf8(bytes).ok().and_then(|line| c.hear(&self.m.joints, line))
                }
                _ => None,
            };
            let to = if let MachineAction::Go { to } = &s.action { Some(to) } else { heard.as_ref() };
            for (j, x) in to.into_iter().flatten() {
                c.words.iter().zip(&mut at).filter(|((_, of), _)| of == j).for_each(|(_, at)| *at = *x);
            }
            if let Some(to) = heard {
                out.push(MachineStep { at: s.at, action: MachineAction::Go { to } });
            }
            let goes = matches!(s.action, MachineAction::Go { .. });
            let when = s.at;
            out.push(s);
            if goes {
                let action = Action::Send { part: c.part, bytes: c.say(&self.m.joints, &at).into_bytes() };
                out.push(MachineStep { at: when, action: MachineAction::Unit { unit: c.unit, action } });
            }
        }
        out
    }

    /// `cabinet3: Cabinet { on floor at 600mm 0mm 0mm; without feed/psu; set pump/address.number 3 }`: all that it consists of, with its name in front.
    fn within(&mut self, i: &Instance) -> Result<(), Diag> {
        let Some(part) = self.parts.iter().find(|p| p.called == i.ty.text) else { return Ok(()) };
        let Some(mut m) = part.machine.clone() else { return Ok(()) };
        let at = &i.name.span;
        let taken = self.prefixes.iter().chain(self.m.joints.iter().map(|j| &j.name)).map(|name| (name.clone(), None));
        let name = self.name(&i.name, taken)?;
        if let Some(a) = i.args.first() {
            let e = Diag::error("E031", format!("`{}` is a machine and has no firmware that macros could be for", i.ty.text)).at(&a.span);
            return Err(e.help("its own source gives them to its units"));
        }
        const KNOWN: &[&str] = &["on", "without", "with", "set"];
        let links = self.links();
        let deeper: BTreeSet<String> = m.parts().into_iter().map(String::from).collect();
        // It may stand on a link of another one, `on arm/hand`; all else in its block is of itself.
        let whose = |s: &crate::parser::Stmt| match &s.kind {
            StmtKind::Node(n) if n.head.text == "on" => &self.prefixes,
            _ => &deeper,
        };
        let block: Vec<_> = i.block.as_deref().unwrap_or(&[]).iter().map(|s| joined_in(s, whose(s))).collect();
        let mut found = Diags::default();
        let (mut on, mut set) = (None, BTreeSet::new());
        let mut asked: BTreeMap<usize, Vec<(PartId, Vec<Arg>)>> = BTreeMap::new();
        once(&block, &["on"], &mut found);
        each_node(&block, "a machine in a machine", KNOWN, &mut found, |x, _, _| {
            let mut a = Args::new(x);
            let units: Vec<String> = m.units.iter().map(|u| u.name.clone()).collect();
            let unit = |a: &mut Args, what: &str| {
                let known: Vec<&str> = units.iter().map(String::as_str).collect();
                of_unit(&known, a, what)
            };
            match x.head.text.as_str() {
                "on" => on = Some((place(&links, a.next("a link")?, "a link")?, pose(&mut a)?)),
                // It takes the place of what the inner machine says.
                "set" => {
                    let u = unit(&mut a, "a switch of a unit, such as pump/address.number")?;
                    let arg = a.next("a switch and its position")?;
                    let new = set_to(arg, &mut a, &self.m.designs[m.units[u].design])?;
                    if !set.insert((u, new.part, new.stimulus.clone())) {
                        return Err(Diag::error("E041", format!("`{}` is set twice", new.stimulus)).at(&arg.span));
                    }
                    let u = &mut m.units[u];
                    u.set.retain(|s| (s.part, &s.stimulus) != (new.part, &new.stimulus));
                    u.set.push(new);
                }
                word @ ("without" | "with") => {
                    while a.peek().is_some() {
                        let u = unit(&mut a, "a part of the harness of a unit, such as pump/bench")?;
                        let arg = a.next("a part of its harness")?;
                        let (part, args) = with_harness(&self.m.designs[m.units[u].design], arg, word)?;
                        if let Some(args) = args {
                            ask(asked.entry(u).or_default(), part, args, arg)?;
                        }
                        let u = &mut m.units[u];
                        let (these, others) = if word == "with" { (&mut u.kept, &mut u.replaced) } else { (&mut u.replaced, &mut u.kept) };
                        others.retain(|p| *p != part);
                        if !these.contains(&part) {
                            these.push(part);
                            these.sort_unstable();
                        }
                    }
                }
                _ => return Ok(false),
            }
            a.done().map(|()| true)
        });
        for (u, asked) in asked {
            let u = &mut m.units[u];
            match given(&self.m.designs[u.design], &self.devices[u.design], &asked, self.sources) {
                // It takes the place of what the inner machine says of the same part.
                Ok(all) => {
                    u.given.retain(|g| all.iter().all(|new| new.part != g.part));
                    u.given.extend(all);
                }
                Err(e) => found.extend(e),
            }
        }
        for u in &m.units {
            if let Some(s) = u.set.iter().find(|s| u.replaced.contains(&s.part)) {
                let text = format!("`set` and `without` both name {}/{}", u.name, self.m.designs[u.design].parts[s.part].path);
                found.push(Diag::error("E031", text).at(at).help("what is not there cannot be set: take one of them out"));
            }
        }
        let bad = found.has_errors();
        self.diags.extend(found);
        if bad {
            return Ok(());
        }

        self.told_within.append(&mut m.says);
        let own = |of: &mut String| *of = format!("{name}/{of}");
        let (units, links) = (self.m.units.len(), self.m.links.len());
        if let Some((link, stands)) = on {
            match m.base() {
                Some(base) => self.m.joints.push(Joint {
                    name: name.clone(),
                    parent: link,
                    child: links + base,
                    at: stands,
                    axis: [0.0, 0.0, 1.0],
                    kind: JointKind::Fixed,
                    range: Range::new(f64::NEG_INFINITY, f64::INFINITY),
                    max_speed: None,
                    max_torque: None,
                    friction: 0.0,
                    damping: 0.0,
                    drive: None,
                    turns: None,
                    safe: Safe::Coast,
                    origin: Some(at.clone()),
                }),
                // Boards without a body around them stand where their machine does.
                None => m.units.iter_mut().for_each(|u| u.mount = Some((link, stands))),
            }
        }
        let (hangs, joints) = (m.base().is_some(), self.m.joints.len());
        for mut u in m.units {
            own(&mut u.name);
            if hangs {
                u.mount.iter_mut().for_each(|(link, _)| *link += links);
            }
            self.m.units.push(u);
        }
        for mut l in m.links {
            own(&mut l.name);
            self.m.links.push(l);
        }
        for mut j in m.joints {
            own(&mut j.name);
            (j.parent, j.child) = (j.parent + links, j.child + links);
            if let Some(d) = &mut j.drive {
                d.unit += units;
                d.over.iter_mut().for_each(|o| o.joint += joints);
            }
            j.turns.iter_mut().for_each(|t| t.unit += units);
            self.m.joints.push(j);
        }
        for mut r in m.rods {
            own(&mut r.name);
            r.ends.iter_mut().for_each(|e| e.link += links);
            self.m.rods.push(r);
        }
        for mut c in m.cables {
            own(&mut c.name);
            (c.from.unit, c.to.unit) = (c.from.unit + units, c.to.unit + units);
            c.over.iter_mut().for_each(|j| *j += joints);
            self.m.cables.push(c);
        }
        for mut s in m.stops {
            own(&mut s.name);
            s.unit += units;
            s.cuts.iter_mut().for_each(|c| c.unit += units);
            self.m.stops.push(s);
        }
        for mut b in m.buses {
            own(&mut b.name);
            b.unit += units;
            self.m.buses.push(b);
        }
        for (of, share) in m.drops {
            self.m.drops.push((format!("{name}/{of}"), share));
        }
        self.prefixes.extend(deeper.iter().map(|p| format!("{name}/{p}")));
        self.airs.push((name.clone(), m.limits.ambient, at.clone()));
        self.prefixes.insert(name);
        Ok(())
    }

    /// Whether each machine that stands in this one was made for the air here (J044).
    fn air(&mut self) {
        let here = self.m.limits.ambient;
        for (name, made_for, at) in std::mem::take(&mut self.airs) {
            if made_for.min > here.min || made_for.max < here.max {
                let show = |r: &Range| format!("{} to {}", format_si(r.min, Measure::Celsius), format_si(r.max, Measure::Celsius));
                let text = format!("{name} is made for {}, and stands in air of {}", show(&made_for), show(&here));
                let help = "say `ambient` in the `limits` of the inner machine and check it alone, or keep the air here within what it is made for";
                self.diags.push(Diag::warning("J044", text).at(&at).help(help));
            }
        }
    }

    /// elbow: Joint24(NODE: 3) { on forearm at 0mm 0mm 20mm; mass 180g; without bench }
    fn unit(&mut self, i: &Instance) -> Result<(), Diag> {
        if self.parts.iter().any(|p| p.called == i.ty.text) {
            return Ok(());
        }
        let name = self.name(&i.name, self.m.units.iter().map(|u| &u.name).chain(&self.prefixes).map(|name| (name.clone(), None)))?;
        let Some(design) = self.types.iter().position(|t| *t == i.ty.text) else {
            let e = Diag::error("E030", format!("unknown device `{}`", i.ty.text)).at(&i.ty.span);
            let known: Vec<&str> =
                self.types.iter().chain(self.parts.iter().map(|p| &p.called)).map(String::as_str).filter(|t| !t.is_empty()).collect();
            return Err(match closest(&i.ty.text, known.iter().copied()) {
                Some(c) => e.help(format!("did you mean `{c}`?")),
                None if known.is_empty() => e.help("bring it in with `use boards/joint`, the directory of its project"),
                None => e.help(format!("the devices in use are {}", known.join(", "))),
            });
        };
        let mut defines = BTreeMap::new();
        for a in &i.args {
            let Some(name) = &a.name else {
                let e = wrong(a, "a macro with its value");
                return Err(e.help(format!("for the firmware of this unit alone: `{}(NODE: 3)`", i.ty.text)));
            };
            let value = match &a.value {
                Value::Num(q) if q.unit == Measure::One => a.digits.clone().unwrap_or_else(|| q.value.to_string()),
                Value::Str(s) => s.clone(),
                Value::Path(p) if p.word().is_some() => p.word().unwrap_or_default().into(),
                _ => return Err(wrong(a, "a plain number, a word or a text").help("the firmware has no units: write `SPEED_RPM: 300`")),
            };
            if name.text.contains('-') || defines.insert(name.text.clone(), value).is_some() {
                let e = Diag::error("E031", format!("`{}` cannot be a macro here", name.text)).at(&name.span);
                return Err(e.help("it is a name of C, and given once"));
            }
        }
        if let (Some(a), true) = (i.args.first(), self.m.designs[design].firmware.is_empty()) {
            let e = Diag::error("E031", format!("`{}` has no firmware that macros could be for", i.ty.text)).at(&a.span);
            return Err(e.help("take them out, or list its C files in its nihilo.toml"));
        }
        let mut u = Unit {
            name,
            design,
            defines,
            mount: None,
            mass_kg: None,
            stand_in: None,
            held: None,
            replaced: Vec::new(),
            kept: Vec::new(),
            given: Vec::new(),
            set: Vec::new(),
            late: None,
            origin: Some(i.name.span.clone()),
        };
        const KNOWN: &[&str] = &["on", "mass", "stand-in", "held", "late", "without", "with", "set"];
        let links = self.links();
        let d = &self.m.designs[design];
        let block = i.block.as_deref().unwrap_or(&[]);
        let mut found = Diags::default();
        let mut asked = Vec::new();
        once(block, &["on", "mass", "stand-in", "held", "late"], &mut found);
        each_node(block, "a unit", KNOWN, &mut found, |x, _, _| {
            let mut a = Args::new(x);
            match x.head.text.as_str() {
                "on" => u.mount = Some((place(&links, a.next("a link")?, "a link")?, pose(&mut a)?)),
                "mass" => u.mass_kg = Some(a.positive(Measure::Gram)? * 1e-3),
                "stand-in" => {
                    let names: Vec<&str> = self.bodies.iter().map(String::as_str).collect();
                    u.stand_in = Some(names[place(&names, a.next("a solid")?, "a solid")?].to_string());
                }
                // late 60ms
                "late" => {
                    if (0..d.parts.len()).all(|p| d.def(p).lens.is_none()) {
                        let e = Diag::error("E031", format!("`{}` has no camera whose pictures could be late", i.ty.text)).at(&x.head.span);
                        return Err(e.help("a camera is a part with a `lens`; say it at the device that has one"));
                    }
                    let arg = a.next(Measure::Second.noun())?;
                    u.late = match quantity(arg, Measure::Second)? {
                        s if s > 0.0 && s <= LATEST => Some(s),
                        s => {
                            let e = Diag::error("E021", format!("a picture that comes {s} s late")).at(&arg.span);
                            return Err(e.help(format!("more than 0 and up to {LATEST} s; without `late` it is there at once")));
                        }
                    };
                }
                // held by Cradle "Slide it into the two rails until it stops."
                "held" => {
                    a.expect("by")?;
                    let names: Vec<&str> = self.bodies.iter().map(String::as_str).collect();
                    let by = names[place(&names, a.next("a solid")?, "a solid")?].to_string();
                    let how = if a.peek().is_some() { a.string("what is done, in quotes")?.trim().to_string() } else { String::new() };
                    u.held = Some(Held { called: self.briefs.get(&by).unwrap_or(&by).clone(), by, how });
                }
                // set end.position 1
                "set" => {
                    let arg = a.next("a switch and its position, such as end.position")?;
                    let new = set_to(arg, &mut a, d)?;
                    if u.set.iter().any(|s| (s.part, &s.stimulus) == (new.part, &new.stimulus)) {
                        return Err(Diag::error("E041", format!("`{}` is set twice", new.stimulus)).at(&arg.span));
                    }
                    u.set.push(new);
                }
                // `with`: it has to be there in the machine, too.
                word @ ("without" | "with") => {
                    while a.peek().is_some() {
                        let arg = a.next("a part of its harness")?;
                        let (part, args) = with_harness(d, arg, word)?;
                        if let Some(args) = args {
                            ask(&mut asked, part, args, arg)?;
                        }
                        let (these, others) = if word == "with" { (&mut u.kept, &u.replaced) } else { (&mut u.replaced, &u.kept) };
                        if others.contains(&part) {
                            let e = Diag::error("E031", format!("`with` and `without` both name {}", d.parts[part].path)).at(&arg.span);
                            return Err(e.help("either it is there in the machine or it is not: take one of them out"));
                        }
                        if !these.contains(&part) {
                            these.push(part);
                        }
                    }
                }
                _ => return Ok(false),
            }
            a.done().map(|()| true)
        });
        if let Some(s) = u.set.iter().find(|s| u.replaced.contains(&s.part)) {
            let text = format!("`set` and `without` both name {}", self.m.designs[design].parts[s.part].path);
            found.push(Diag::error("E031", text).at(&i.name.span).help("what is not there cannot be set: take one of them out"));
        }
        u.replaced.sort_unstable();
        u.kept.sort_unstable();
        match given(d, &self.devices[design], &asked, self.sources) {
            Ok(all) => u.given = all,
            Err(e) => found.extend(e),
        }
        self.diags.extend(found);
        self.m.units.push(u);
        Ok(())
    }

    /// link upper { box 40mm x 30mm x 200mm; material aluminium }
    /// `body Base`
    fn body(&self, a: &mut Args) -> Result<String, Diag> {
        let names: Vec<&str> = self.bodies.iter().map(String::as_str).collect();
        let i = place(&names, a.next("a solid or an assembly")?, "a body")?;
        a.done()?;
        Ok(self.bodies[i].clone())
    }

    /// loose at 0mm 0mm 170mm
    fn loose(&mut self, n: &Syntax) -> Result<(), Diag> {
        let mut a = Args::new(n);
        self.m.loose = Some(pose(&mut a)?);
        finished(&a)
    }

    /// ground friction 0.8 stiffness 20kN/m
    fn ground(&mut self, n: &Syntax) -> Result<(), Diag> {
        let mut a = Args::new(n);
        if !a.eat("friction") {
            return Err(missing(&n.head.span, "how well does it hold what stands on it?".into(), "`ground friction 0.8`; ice has 0.05"));
        }
        self.m.ground = Some(holds(&mut a)?);
        finished(&a)
    }

    /// scene { friction 0.6; link table { box 600mm x 400mm x 20mm; at 300mm 0mm 190mm }; link cup { .. loose at .. } }
    fn scene(&mut self, n: &Syntax) -> Result<(), Diag> {
        const KNOWN: &[&str] = &["link", "friction", "light"];
        finished(&Args::new(n))?;
        let block = n.block.as_deref().unwrap_or(&[]);
        let mut found = Diags::default();
        once(block, &["light"], &mut found);
        let mut scene = Scene::default();
        let mut taken: Vec<String> = self.links().into_iter().map(String::from).collect();
        taken.push("ground".into());
        // Names stand behind `friction` of things that may come after it.
        let mut frictions = Vec::new();
        each_node(block, "a scene", KNOWN, &mut found, |x, _, diags| {
            match x.head.text.as_str() {
                "friction" => frictions.push(x.clone()),
                "light" => {
                    let mut a = Args::new(x);
                    scene.light_lx = Some(a.positive(Measure::Lux)?);
                    finished(&a)?;
                }
                "link" => {
                    let mut a = Args::new(x);
                    let name = self.named(&mut a, "a name for what stands there", taken.clone())?;
                    finished(&a)?;
                    taken.push(name.clone());
                    self.in_scene(x, name, &mut scene, diags)?;
                }
                _ => return Ok(false),
            }
            Ok(true)
        });
        self.m.scene = Some(scene);
        // Names of things that were not understood would be unknown.
        let whole = !found.has_errors();
        for x in frictions.iter().filter(|_| whole) {
            if let Err(e) = self.friction(x) {
                found.push(e);
            }
        }
        self.diags.extend(found);
        Ok(())
    }

    /// Something that stands still, or with `loose` something that can be moved.
    fn in_scene(&self, x: &Syntax, name: String, scene: &mut Scene, diags: &mut Diags) -> Result<(), Diag> {
        const WEIGHS: [&str; 4] = ["mass", "material", "centre", "inertia"];
        const KNOWN: &[&str] = &["box", "cylinder", "at", "loose", "color", "body", "mass", "material", "centre", "inertia"];
        let block = x.block.as_deref().unwrap_or(&[]);
        let mut own = Diags::default();
        once(block, &KNOWN[2..], &mut own);
        let (mut made, mut at, mut loose, mut weighs, mut color, mut body) = (Made::default(), None, None, None, None, None);
        each_node(block, "a link of a scene", KNOWN, &mut own, |y, _, _| {
            let mut a = Args::new(y);
            let word = y.head.text.as_str();
            match word {
                "at" => at = Some((Pose { at_mm: point(&mut a)?, ..pose(&mut a)? }, y.head.span.clone())),
                // loose at 250mm 100mm 210mm turn z 30deg
                "loose" => {
                    if !a.eat("at") {
                        let help = "`loose at 250mm 100mm 210mm`: its origin in the world; a `cylinder` or a `box` stands on that";
                        return Err(missing(&y.head.span, format!("where is `{name}` at the beginning?"), help));
                    }
                    loose = Some(Pose { at_mm: point(&mut a)?, ..pose(&mut a)? });
                }
                "color" => color = Some(a.colour()?),
                "body" => body = Some((self.body(&mut a)?, y.head.span.clone())),
                "pad" => {
                    let e = Diag::error("E020", "a link of a scene has no `pad`").at(&y.head.span);
                    return Err(e.help("it is touched as what it is, a `box` or a `cylinder`, or several of them"));
                }
                _ if made.read(y, &mut a)? => weighs = weighs.take().or(WEIGHS.contains(&word).then(|| y.head.clone())),
                _ => return Ok(false),
            }
            a.done().map(|()| true)
        });
        let bad = own.has_errors();
        diags.extend(own);
        if bad {
            return Ok(());
        }
        let span = &x.head.span;
        if made.forms.is_empty() {
            let text = format!("nobody knows what shape `{name}` has");
            return Err(missing(span, text, "give it a `box 600mm x 400mm x 20mm` or a `cylinder`"));
        }
        if let (None, Some((_, at))) = (&loose, &body) {
            let e = Diag::error("E031", format!("`{name}` stands still, and what stands still looks like its boxes and cylinders")).at(at);
            return Err(e.help("leave `body` out and give it as many of them as it takes, four legs of a table too"));
        }
        match (loose, at, weighs) {
            (Some(_), Some((_, at)), _) => {
                let e = Diag::error("E031", format!("`{name}` stands at two places")).at(&at);
                Err(e.help("one that is loose has its place behind `loose at`, and there alone"))
            }
            (Some(at), None, _) => {
                if made.kg.is_none() && made.made_of.is_none() {
                    return Err(missing(
                        span,
                        format!("nobody knows what `{name}` weighs"),
                        "say `mass 120g`, or `material PLA` if it is full",
                    ));
                }
                let (shapes, mass) = made.weighed();
                scene.loose.push(Loose { name, shapes, color, body: body.map(|b| b.0), mass, at, origin: Some(span.clone()) });
                Ok(())
            }
            (None, _, Some(word)) => {
                let e = Diag::error("E020", format!("`{}` says nothing about what no force moves", word.text)).at(&word.span);
                Err(e.help("leave it out, or say `loose at 250mm 100mm 210mm` instead of `at`: then it falls, slides and can be gripped"))
            }
            (None, at, None) => {
                let at = at.map_or_else(Pose::default, |a| a.0);
                let forms = made.forms.into_iter().map(|(f, own)| (f, own.then(&at))).collect();
                scene.stands.push(Still { name, forms, color, origin: Some(span.clone()) });
                Ok(())
            }
        }
    }

    /// `friction 0.6 stiffness 20kN/m` of everything here, `friction cup 0.3` of one thing with all others, `friction finger cup 0.9` of a pair.
    fn friction(&mut self, n: &Syntax) -> Result<(), Diag> {
        const MORE: &str = "what it touches, or a number";
        let mut a = Args::new(n);
        if a.peek().is_none_or(|x| x.word().is_none()) {
            let hold = holds(&mut a)?;
            a.done()?;
            if self.m.scene.as_ref().is_some_and(|s| s.hold.is_some()) {
                let e = Diag::error("E041", "the friction of everything is there twice").at(&n.head.span);
                return Err(e.help("that of one pair has names in front: `friction finger cup 0.9`"));
            }
            self.m.scene.get_or_insert_default().hold = Some(hold);
            return Ok(());
        }
        let of = self.object(a.next("a thing or a link")?)?;
        let on = if a.peek().is_some_and(|x| x.word().is_some()) { Some(self.object(a.next(MORE)?)?) } else { None };
        let friction = not_negative(&mut a, Measure::One)?;
        a.done()?;
        if let Some(on) = on {
            self.can_touch([of, on], &n.head.span)?;
        }
        let same = |f: &Friction| (f.of, f.on) == (of, on) || on.is_some() && (Some(f.of), f.on) == (on, Some(of));
        let scene = self.m.scene.get_or_insert_default();
        if scene.frictions.iter().any(same) {
            return Err(Diag::error("E041", "this friction is there twice").at(&n.head.span));
        }
        scene.frictions.push(Friction { of, on, friction });
        Ok(())
    }

    /// A link, something in the scene, or the ground.
    fn object(&self, arg: &Arg) -> Result<Object, Diag> {
        let (links, stands, loose) = (self.links(), self.m.stands(), self.m.loose_things());
        let ground = if self.m.ground.is_some() { &["ground"][..] } else { &[] };
        let scene = stands.iter().map(|s| s.name.as_str()).chain(loose.iter().map(|l| l.name.as_str()));
        let all: Vec<&str> = links.iter().copied().chain(scene).chain(ground.iter().copied()).collect();
        let i = place(&all, arg, "a link")?;
        Ok(match i.checked_sub(links.len()) {
            None => Object::Link(i),
            Some(i) if i < stands.len() => Object::Still(i),
            Some(i) if i < stands.len() + loose.len() => Object::Loose(i - stands.len()),
            Some(_) => Object::Ground,
        })
    }

    /// One that forces move.
    fn moving(&self, arg: &Arg) -> Result<Object, Diag> {
        let what = self.object(arg)?;
        if let Object::Still(_) | Object::Ground = what {
            let e = Diag::error("E070", format!("nothing moves `{}`", self.m.called(what))).at(&arg.span);
            return Err(e.help("name a link of the machine, or something `loose` in its scene"));
        }
        Ok(what)
    }

    /// Whether the simulator lets the two touch.
    fn can_touch(&self, [a, b]: [Object; 2], at: &Span) -> Result<(), Diag> {
        let stands = |o| matches!(o, Object::Still(_) | Object::Ground);
        let bare = |o| matches!(o, Object::Link(l) if self.m.links[l].pads.is_empty());
        let names = [a, b].map(|o| self.m.called(o));
        let (text, help) = if a == b {
            (format!("`{}` does not touch itself", names[0]), "name two".to_string())
        } else if stands(a) && stands(b) {
            (format!("nothing moves `{}` and `{}`", names[0], names[1]), "one of the two has to be a link or `loose`".into())
        } else if let (Object::Link(_), Object::Link(_)) = (a, b) {
            let text = format!("`{}` and `{}` are both of the machine, and pass through each other here", names[0], names[1]);
            (text, "`sim` says by itself when two links hit each other (J026)".into())
        } else if let Some(l) = [a, b].into_iter().position(bare) {
            let text = format!("`{}` has no `pad`, and nothing else of a link touches anything", names[l]);
            (text, format!("say where: `link {} {{ ..; pad 3mm at 0mm 12mm 40mm }}`", names[l]))
        } else {
            return Ok(());
        };
        Err(Diag::error("E070", text).at(at).help(help))
    }

    fn link(&mut self, n: &Syntax) -> Result<(), Diag> {
        const KNOWN: &[&str] = &["box", "cylinder", "pad", "material", "mass", "centre", "inertia", "body"];
        let mut a = Args::new(n);
        let name = self.named(&mut a, "a name for the link", self.links().into_iter().map(String::from).collect())?;
        finished(&a)?;
        let mut made = Made::default();
        let (mut body, mut pads, mut weighed) = (None, Vec::new(), None);
        let block = n.block.as_deref().unwrap_or(&[]);
        let mut found = Diags::default();
        once(block, &KNOWN[3..], &mut found);
        each_node(block, "a link", KNOWN, &mut found, |x, _, _| {
            let mut a = Args::new(x);
            match x.head.text.as_str() {
                // pad 5mm at 57mm 26mm -28mm: a ball by its radius and its middle
                "pad" => {
                    let radius_mm = a.size()?;
                    if !a.eat("at") {
                        return Err(missing(&x.head.span, "where on the link is this pad?".into(), "`pad 5mm at 57mm 26mm -28mm`"));
                    }
                    pads.push(Pad { at_mm: point(&mut a)?, radius_mm });
                }
                "body" => body = Some(self.body(&mut a)?),
                // mass from body and 12g at 0mm 0mm 30mm
                "mass" if a.eat("from") => {
                    if !a.eat("body") {
                        return Err(missing(&x.head.span, "from what is this mass?".into(), "`mass from body`, or a number: `mass 640g`"));
                    }
                    let mut more = Besides::default();
                    if a.eat("and") {
                        more.kg = a.positive(Measure::Gram)? * 1e-3;
                        more.at_mm = if a.eat("at") { Some(point(&mut a)?) } else { None };
                    }
                    weighed = Some(more);
                }
                _ if made.read(x, &mut a)? => {}
                _ => return Ok(false),
            }
            a.done().map(|()| true)
        });
        let (bad, at) = (found.has_errors(), &n.head.span);
        self.diags.extend(found);
        if bad {
            return Ok(());
        }
        if weighed.is_some() {
            if body.is_none() {
                return Err(missing(
                    at,
                    format!("`{name}` has no body that its mass could be from"),
                    "name its solid or assembly: `body Upper`",
                ));
            }
            let other = [("centre", made.centre.is_some()), ("inertia", made.inertia.is_some()), ("material", made.made_of.is_some())];
            let other = other.into_iter().chain([("box` or `cylinder", !made.forms.is_empty())]).find(|x| x.1);
            if let Some((what, _)) = other {
                let e = Diag::error("E031", format!("`mass from body` and `{what}` in one link")).at(at);
                return Err(e.help("centre, inertia and shape are those of the body as well: take one of the two out"));
            }
        } else if made.forms.is_empty() && (made.kg.is_none() || made.inertia.is_none()) {
            let text = format!("nobody knows what `{name}` weighs and how hard it is to turn");
            let help = match &body {
                Some(b) => format!(
                    "`mass from body` takes those of {b}; or `nihilo solids` tells `mass`, `centre` and `inertia` of it, to be written here"
                ),
                None => "give it a `box` or `cylinder` with a `material`, or its `mass`, `centre` and `inertia`".into(),
            };
            return Err(missing(at, text, &help));
        }
        if !made.forms.is_empty() && made.made_of.is_none() && made.kg.is_none() {
            return Err(missing(at, format!("nobody knows what `{name}` is made of"), "say `material aluminium`, or give its `mass`"));
        }
        let (shapes, own) = made.weighed();
        self.m.links.push(Link {
            name,
            shapes,
            mass_kg: own.kg,
            centre_mm: own.centre_mm,
            inertia: own.inertia,
            weighed,
            body,
            pads,
            origin: Some(at.clone()),
        });
        Ok(())
    }

    /// joint elbow from upper to forearm { hinge y; at 0mm 0mm 200mm; range 0deg..150deg }
    fn joint(&mut self, n: &Syntax) -> Result<(), Diag> {
        const KNOWN: &[&str] = &[
            "hinge", "slide", "fixed", "at", "range", "endless", "speed", "torque", "force", "friction", "damping", "drive", "turns",
            "safe",
        ];
        const SAFE: &Words<Safe> = &[("coast", Safe::Coast), ("damp", Safe::Damp), ("hold", Safe::Hold), ("brake", Safe::Brake)];
        let at = n.head.span.clone();
        let mut a = Args::new(n);
        let name = self.named(&mut a, "a name for the joint", self.joints().into_iter().map(String::from).collect())?;
        let links = self.links();
        let mut end = |word: &str| {
            if !a.eat(word) {
                return Err(missing(
                    &at,
                    format!("`joint {name}` does not say what it joins"),
                    "write `joint elbow from upper to forearm { .. }`",
                ));
            }
            place(&links, a.next("a link")?, "a link")
        };
        let (parent, child) = (end("from")?, end("to")?);
        finished(&a)?;
        let block = n.block.as_deref().unwrap_or(&[]);
        let mut found = Diags::default();
        once(block, KNOWN, &mut found);
        // What the numbers mean depends on the kind, wherever it stands.
        let kinds: Vec<(JointKind, &Word)> = (block.iter())
            .filter_map(|s| if let StmtKind::Node(n) = &s.kind { Some(&n.head) } else { None })
            .filter_map(|h| {
                let kind = match h.text.as_str() {
                    "hinge" => JointKind::Hinge,
                    "slide" => JointKind::Slide,
                    "fixed" => JointKind::Fixed,
                    _ => return None,
                };
                Some((kind, h))
            })
            .collect();
        let kind = match kinds[..] {
            [(kind, _)] => kind,
            [] => {
                self.diags.extend(found);
                return Err(missing(&at, format!("`joint {name}` does not say how it moves"), "`hinge z`, `slide z` or `fixed`"));
            }
            [_, (_, second), ..] => {
                self.diags.extend(found);
                return Err(Diag::error("E041", format!("`joint {name}` moves in two ways"))
                    .at(&second.span)
                    .help("keep one of them; two joints need a link between them"));
            }
        };
        let slides = kind == JointKind::Slide;
        // The same words, in units of a turn or of a way.
        let turn = |rotary: Measure, linear: Measure| if slides { linear } else { rotary };
        let mut j = Joint {
            name,
            parent,
            child,
            at: Pose::default(),
            axis: [0.0, 0.0, 1.0],
            kind,
            range: Range::new(f64::NEG_INFINITY, f64::INFINITY),
            max_speed: None,
            max_torque: None,
            friction: 0.0,
            damping: 0.0,
            drive: None,
            turns: None,
            safe: Safe::Coast,
            origin: Some(at.clone()),
        };
        let (mut limited, mut safe) = (false, None);
        each_node(block, "a joint", KNOWN, &mut found, |x, _, _| {
            let word = x.head.text.as_str();
            let mut a = Args::new(x);
            if kind == JointKind::Fixed && !["fixed", "at"].contains(&word) && KNOWN.contains(&word) {
                return Err(Diag::error("E020", format!("`{word}` means nothing in a joint that does not move")).at(&x.head.span));
            }
            match word {
                "hinge" | "slide" => j.axis = direction(&mut a)?,
                "fixed" => {}
                "at" => {
                    j.at.at_mm = point(&mut a)?;
                    let turned = pose(&mut a)?;
                    j.at.quat = turned.quat;
                }
                "range" => {
                    let arg = a.next("a range")?;
                    let r = range(arg, turn(Measure::Degree, Measure::Metre))?;
                    if !r.min.is_finite() || !r.max.is_finite() || r.min == r.max {
                        return Err(wrong(arg, "a range with two ends")
                            .help("a joint that turns on and on is `endless`; one that never moves is `fixed`"));
                    }
                    j.range = if slides { r } else { radians(r) };
                    limited = true;
                }
                "endless" if slides => {
                    return Err(Diag::error("E020", "a slide ends somewhere").at(&x.head.span).help("`range 0mm..200mm`"));
                }
                "endless" => limited = true,
                "speed" => j.max_speed = Some(a.positive(turn(Measure::RadianPerSecond, Measure::MetrePerSecond))?),
                "torque" if !slides => j.max_torque = Some(a.positive(Measure::NewtonMetre)?),
                "force" if slides => j.max_torque = Some(a.positive(Measure::Newton)?),
                "torque" => return Err(Diag::error("E020", "a slide has a force").at(&x.head.span).help("`force 200N`")),
                "force" => return Err(Diag::error("E020", "a hinge has a torque").at(&x.head.span).help("`torque 20Nm`")),
                "friction" => j.friction = not_negative(&mut a, turn(Measure::NewtonMetre, Measure::Newton))?,
                "damping" => j.damping = not_negative(&mut a, turn(Measure::NewtonMetreSecond, Measure::NewtonSecondPerMetre))?,
                "drive" => {
                    let (drive, silent) = self.drive(&mut a, slides)?;
                    j.drive = Some(drive);
                    if silent {
                        self.without_play.push((j.name.clone(), x.head.span.clone()));
                    }
                }
                "turns" => j.turns = Some(self.turned(&mut a, slides)?),
                "safe" => safe = Some(a.one_of("what it does without orders", SAFE)?),
                _ => return Ok(false),
            }
            a.done().map(|()| true)
        });
        let bad = found.has_errors();
        self.diags.extend(found);
        if bad {
            return Ok(());
        }
        if kind != JointKind::Fixed && !limited {
            let help = if slides { "`range 0mm..200mm`" } else { "`range -90deg..90deg`, or `endless` if nothing stops it" };
            return Err(missing(&at, format!("`joint {}` does not say how far it goes", j.name), help));
        }
        j.safe = match safe {
            Some(s) => s,
            None if j.drive.is_none() => Safe::Coast,
            None => {
                let text = format!("`joint {}` does not say what it does when its drive gets no orders or no supply", j.name);
                return Err(missing(
                    &at,
                    text,
                    "`safe coast` turns freely, `safe damp` shorts the motor, `safe hold` needs supply, `safe brake` a brake",
                ));
            }
        };
        self.m.joints.push(j);
        Ok(())
    }

    /// elbow/motor.shaft, and where that stands
    fn shaft<'a>(&self, a: &mut Args<'a>, wanted: &str) -> Result<(UnitId, PartId, usize, &'a Span), Diag> {
        let unit = self.of_unit(a, wanted)?;
        let arg = a.next(wanted)?;
        let design = self.m.design(unit);
        let there = || {
            let turning = |p: PartId| design.def(p).pins.iter().enumerate().filter(move |(i, _)| design.def(p).turns(*i));
            let all: Vec<String> = (0..design.parts.len())
                .flat_map(|p| turning(p).map(move |(_, x)| format!("{}.{}", design.parts[p].path, x.name)))
                .collect();
            let unit = &self.m.units[unit].name;
            match all.is_empty() {
                true => format!("nothing in {unit} turns: the package of a motor has `port shaft SHAFT {{ shaft .. }}`"),
                false => format!("in {unit} there turn {}", all.join(", ")),
            }
        };
        let (part, pin) = pin(design, arg, wanted).map_err(|d| if d.code == "E040" { d.help(there()) } else { d })?;
        if !design.def(part).turns(pin) {
            let text = format!("{}.{} is no shaft", self.m.part_name(unit, part), design.def(part).pins[pin].name);
            return Err(Diag::error("J015", text).at(&arg.span).help(there()));
        }
        Ok((unit, part, pin, &arg.span))
    }

    /// turns elbow/encoder.shaft ratio -1 zero 20deg
    fn turned(&self, a: &mut Args, slides: bool) -> Result<Turned, Diag> {
        let (unit, part, pin, at) = self.shaft(a, "the shaft that goes along, such as elbow/encoder.shaft")?;
        let (mut ratio, mut zero) = ((!slides).then_some(1.0), 0.0);
        while let Some(arg) = a.peek() {
            match a.word("how the shaft goes along")? {
                "ratio" if !slides => ratio = Some(not_zero(a, "a number", Measure::One)?),
                "lead" if slides => ratio = Some(std::f64::consts::TAU / not_zero(a, "a length", Measure::Metre)?),
                "zero" => zero = quantity(a.next("an angle of the shaft")?, Measure::Degree)?.to_radians(),
                word => {
                    let known = [if slides { "lead" } else { "ratio" }, "zero"];
                    return Err(unknown(&Word { text: word.into(), span: arg.span.clone() }, "a shaft that goes along", &known));
                }
            }
        }
        let ratio = ratio.ok_or_else(|| missing(at, FAR.into(), LEAD))?;
        Ok(Turned { unit, part, pin, ratio, zero })
    }

    /// drive elbow/motor.shaft ratio 15 zero -3deg efficiency 85% stiffness 500Nm/rad backlash 0.2deg over shoulder
    fn drive(&self, a: &mut Args, slides: bool) -> Result<(Drive, bool), Diag> {
        let (unit, part, pin, at) = self.shaft(a, "the shaft that drives it, such as elbow/motor.shaft")?;
        let mut d = Drive { unit, part, pin, ratio: 1.0, zero: 0.0, efficiency: 1.0, stiffness: None, backlash: 0.0, over: Vec::new() };
        let mut moves = false;
        let (mut gear, mut play) = (false, false);
        while let Some(arg) = a.peek() {
            let word = a.word("a property of the gear")?;
            gear |= ["ratio", "lead", "efficiency", "stiffness"].contains(&word);
            play |= word == "backlash";
            match word {
                "ratio" if !slides => {
                    d.ratio = not_zero(a, "a number", Measure::One)?;
                }
                "lead" if slides => {
                    d.ratio = std::f64::consts::TAU / not_zero(a, "a length", Measure::Metre)?;
                    moves = true;
                }
                "zero" => d.zero = quantity(a.next("an angle of the shaft")?, Measure::Degree)?.to_radians(),
                "efficiency" => d.efficiency = share(a)?,
                "stiffness" => {
                    d.stiffness = Some(a.positive(if slides { Measure::NewtonPerMetre } else { Measure::NewtonMetrePerRadian })?);
                }
                "over" if !slides => {
                    let names: Vec<&str> = self.moving.iter().map(String::as_str).collect();
                    let joint = place(&names, a.next("the joint that the belt runs over")?, "a joint")?;
                    if d.over.iter().any(|o| o.joint == joint) {
                        return Err(Diag::error("E041", format!("the belt runs twice over `{}`", names[joint]))
                            .at(&arg.span)
                            .help("name each joint once"));
                    }
                    if d.over.len() == BELT_OVER {
                        return Err(Diag::error("E020", format!("a belt runs over {BELT_OVER} joints at most")).at(&arg.span));
                    }
                    let by = if a.eat("by") { not_zero(a, "a number", Measure::One)? } else { 1.0 };
                    d.over.push(Over { joint, by });
                }
                "backlash" if slides => d.backlash = not_negative(a, Measure::Metre)?,
                "backlash" => d.backlash = not_negative(a, Measure::Degree)?.to_radians(),
                _ => {
                    let first = if slides { "lead" } else { "ratio" };
                    let known = [first, "zero", "efficiency", "stiffness", "backlash", "over"];
                    let known = &known[..known.len() - usize::from(slides)];
                    return Err(unknown(&Word { text: word.into(), span: arg.span.clone() }, "a drive", known));
                }
            }
        }
        if slides && !moves {
            return Err(missing(at, FAR.into(), LEAD));
        }
        if !d.over.is_empty() && d.stiffness.is_none() {
            return Err(missing(
                at,
                "how much does this belt give?".into(),
                "`stiffness 200Nm/rad` at the joint, from its maker's stiffness of the belt",
            ));
        }
        Ok((d, gear && !play))
    }

    /// Whether the joints that a belt runs over are on its way, and which way round each turns its shaft.
    fn belts(&mut self) {
        let zero = self.m.at_zero();
        for j in 0..self.m.joints.len() {
            // Those of a machine within this one have been looked at there.
            let Some(d) = self.m.joints[j].drive.as_ref().filter(|_| !self.m.joints[j].name.contains('/')) else { continue };
            let carrier = self.m.units[d.unit].mount.as_ref().map(|(link, _)| *link);
            let (mut between, mut link) = (Vec::new(), self.m.joints[j].parent);
            while let Some(k) = self.m.holds(link).filter(|_| Some(link) != carrier) {
                between.push(k);
                link = self.m.joints[k].parent;
            }
            let axis = |k: JointId| zero[self.m.joints[k].child].direction(self.m.joints[k].axis);
            let mut found = Vec::new();
            let over = d.over.iter().map(|o| {
                let (way, from) = (axis(o.joint), axis(j));
                let same: f64 = (0..3).map(|i| way[i] * from[i]).sum();
                let (this, that) = (&self.m.joints[j], &self.m.joints[o.joint]);
                let wrong = |why: String, help: &str| Diag::error("J051", why).at_opt(this.origin.as_ref()).help(help);
                if !between.contains(&o.joint) {
                    let why = format!("the belt of `{}` does not pass `{}`", this.name, that.name);
                    found.push(wrong(why, "`over` names a joint between the link that its motor is on and the one that it moves"));
                } else if that.kind != JointKind::Hinge || same.abs() < 1.0 - 1e-6 {
                    let why = format!("`{}` and `{}` do not turn about axes that go the same way", this.name, that.name);
                    found.push(wrong(why, "a belt runs between parallel axes; where it turns a corner give the joint a motor of its own"));
                }
                Over { by: o.by * same.signum(), ..*o }
            });
            let over: Vec<Over> = over.collect();
            self.diags.0.extend(found);
            if let Some(d) = &mut self.m.joints[j].drive {
                d.over = over;
            }
        }
    }

    /// rod left from crank at 40mm 0mm 0mm to foot at -40mm 30mm 10mm { round 5mm; material 7075; force 1.5kN }
    fn rod(&mut self, n: &Syntax) -> Result<(), Diag> {
        const KNOWN: &[&str] = &["round", "material", "stiffness", "mass", "force"];
        let at = n.head.span.clone();
        let mut a = Args::new(n);
        let name = self.named(&mut a, "a name for the rod", self.m.rods.iter().map(|r| r.name.clone()).collect())?;
        let links = self.links();
        let mut end = |word: &str| {
            if !a.eat(word) {
                let text = format!("`rod {name}` does not say what it joins");
                return Err(missing(&at, text, "`rod left from crank at 40mm 0mm 0mm to foot at -40mm 30mm 10mm { .. }`"));
            }
            let link = place(&links, a.next("a link")?, "a link")?;
            let at_mm = if a.eat("at") { point(&mut a)? } else { [0.0; 3] };
            Ok(RodEnd { link, at_mm })
        };
        let ends = [end("from")?, end("to")?];
        finished(&a)?;
        let (mut round_mm, mut made_of, mut stiffness, mut mass_kg, mut force) = (None, None, None, None, None);
        let block = n.block.as_deref().unwrap_or(&[]);
        let mut found = Diags::default();
        once(block, KNOWN, &mut found);
        each_node(block, "a rod", KNOWN, &mut found, |x, _, _| {
            let mut a = Args::new(x);
            match x.head.text.as_str() {
                "round" => round_mm = Some(a.size()?),
                "material" => {
                    let arg = a.next("a material")?;
                    let known = || nihilo_ir::solid::MATERIALS.map(|m| m.name).join(", ");
                    let named = arg.called().and_then(nihilo_ir::solid::Material::named);
                    made_of = Some(named.ok_or_else(|| wrong(arg, "a material").help(format!("one of {}", known())))?);
                }
                "stiffness" => stiffness = Some(a.positive(Measure::NewtonPerMetre)?),
                "mass" => mass_kg = Some(not_negative(&mut a, Measure::Gram)? * 1e-3),
                "force" => force = Some(a.positive(Measure::Newton)?),
                _ => return Ok(false),
            }
            a.done().map(|()| true)
        });
        let bad = found.has_errors();
        self.diags.extend(found);
        if bad {
            return Ok(());
        }
        if !(round_mm.is_some() && made_of.is_some() || stiffness.is_some() && mass_kg.is_some()) {
            let text = format!("nobody knows how much `rod {name}` gives and weighs");
            return Err(missing(&at, text, "`round 5mm; material 7075`, or `stiffness 2MN/m; mass 12g` with its ball ends"));
        }
        let material = made_of.as_ref().map(|m| m.name.to_string());
        // Its length is known once all joints are: until then both are for one metre.
        let area = round_mm.map(|d| std::f64::consts::FRAC_PI_4 * d * d);
        let each = |f: fn(&nihilo_ir::solid::Material) -> f64| area.zip(made_of.as_ref()).map(|(mm2, m)| mm2 * f(m));
        let given = (stiffness, mass_kg);
        let stiffness = given.0.or_else(|| each(|m| m.modulus_mpa)).unwrap_or_default();
        let mass_kg = given.1.or_else(|| each(|m| m.density * 1e-3)).unwrap_or_default();
        self.measured.push((given.0.is_some(), given.1.is_some()));
        self.m.rods.push(Rod { name, ends, length_mm: 0.0, stiffness, mass_kg, force, round_mm, material, origin: Some(at) });
        Ok(())
    }

    /// How long the rods are, and whether each has something to do.
    fn chains(&mut self) {
        let zero = self.m.at_zero();
        // The joints that carry a link, without those that do not move.
        let moving = |m: &Machine, mut link: LinkId| {
            let mut out = BTreeSet::new();
            while let Some(j) = m.holds(link) {
                out.extend((m.joints[j].kind != JointKind::Fixed).then_some(j));
                link = m.joints[j].parent;
            }
            out
        };
        let mut found = Vec::new();
        let first = self.m.rods.len() - self.measured.len();
        for (i, (stiff, weighed)) in std::mem::take(&mut self.measured).into_iter().enumerate() {
            let r = &self.m.rods[first + i];
            let [a, b] = r.ends.map(|e| zero[e.link].point(e.at_mm));
            let length = (0..3).map(|k| (a[k] - b[k]) * (a[k] - b[k])).sum::<f64>().sqrt();
            let wrong = |why: &str, help: &str| Diag::error("J050", format!("`rod {}` {why}", r.name)).at_opt(r.origin.as_ref()).help(help);
            let [one, other] = r.ends.map(|e| moving(&self.m, e.link));
            if one == other {
                let help = "no joint moves one of its ends against the other: put them on links that move";
                found.push(wrong("holds what does not move", help));
            } else if length < 1e-3 {
                let help =
                    "its length is the distance of its ends while all joints are at 0: give them other places, or the joints another 0";
                found.push(wrong("has no length", help));
            }
            let r = &mut self.m.rods[first + i];
            r.length_mm = length;
            if !stiff {
                r.stiffness /= length * 1e-3;
            }
            if !weighed {
                r.mass_kg *= length * 1e-3;
            }
        }
        self.diags.0.extend(found);
    }

    /// cable bus from hub/j_out to elbow/j_in { length 300mm; section 0.25mm2; over shoulder }
    fn cable(&mut self, n: &Syntax) -> Result<(), Diag> {
        const KNOWN: &[&str] = &["length", "section", "gauge", "wire", "over", "bought"];
        const EXAMPLE: &str = "write `cable bus from hub/j_out to elbow/j_in { length 300mm; section 0.25mm2 }`";
        let at = n.head.span.clone();
        let mut a = Args::new(n);
        let name = self.named(&mut a, "a name for the cable", self.cables().into_iter().map(String::from).collect())?;
        let mut end = |word: &str| {
            if !a.eat(word) {
                return Err(missing(&at, format!("`cable {name}` does not say what it joins"), EXAMPLE));
            }
            let (unit, part) = self.part(&mut a, "a connector of a unit, such as hub/j_out")?;
            let mut end = CableEnd { unit, parts: vec![part] };
            // Wires that are soldered in may end at several parts: to drive/bat_p drive/bat_m
            while let Some(more) = a.peek().filter(|x| x.word() != Some("to")) {
                let (u, p) = self.part(&mut a, "one more part of the same unit, such as drive/bat_m")?;
                if u != unit {
                    let text = format!("one end of `cable {name}` is on {} and on {}", self.m.units[unit].name, self.m.units[u].name);
                    let e = Diag::error("E042", text).at(&more.span);
                    return Err(e.help("write a cable for each board; at one end stand the parts of one board that its wires go to"));
                }
                if end.parts.contains(&p) {
                    let text = format!("`cable {name}` names {} twice", self.m.part_name(u, p));
                    return Err(Diag::error("E041", text).at(&more.span));
                }
                end.parts.push(p);
            }
            Ok(end)
        };
        let ends = [end("from")?, end("to")?];
        finished(&a)?;
        if let Some(p) = ends[0].parts.iter().find(|p| ends[1].has(ends[0].unit, **p)) {
            return Err(Diag::error("E042", format!("both ends of `cable {name}` are in {}", self.m.part_name(ends[0].unit, *p))).at(&at));
        }
        // Every contact of an end, by what it is called there. Tabs that hold a housing take no wire.
        let contacts = [0, 1].map(|i| {
            let (end, d) = (&ends[i], self.m.design(ends[i].unit));
            let all = end.parts.iter().flat_map(|&part| (0..d.def(part).pins.len()).map(move |pin| PinRef { part, pin }));
            all.map(|p| (p, self.m.contact(end, p))).collect::<Vec<_>>()
        });
        let contact = |a: &mut Args, end: usize| {
            let arg = a.next("a contact")?;
            let path = if let Value::Path(p) = &arg.value { p.dotted() } else { None };
            let name = path.or_else(|| arg.called().map(String::from)).ok_or_else(|| wrong(arg, "a contact"))?;
            let d = self.m.design(ends[end].unit);
            let whole = |p: PinRef| format!("{}.{}", d.parts[p.part].path, d.def(p.part).pins[p.pin].name);
            let found = contacts[end].iter().find(|(p, own)| *own == name || whole(*p) == name).map(|x| x.0);
            // By the number of its pad, or where only one of several parts has a contact of that name.
            let other = || match ends[end].parts[..] {
                [part] => d.def(part).pin(&name).map(|pin| PinRef { part, pin }),
                _ => {
                    let mut named = contacts[end].iter().map(|x| x.0).filter(|p| d.def(p.part).pins[p.pin].name == name);
                    named.next().filter(|_| named.next().is_none())
                }
            };
            found.or_else(other).ok_or_else(|| {
                let has = contacts[end].iter().map(|c| c.1.as_str()).collect::<Vec<_>>().join(", ");
                let of = ends[end].parts.iter().map(|p| d.parts[*p].path.as_str()).collect::<Vec<_>>().join(" and ");
                let (it, verb) = if ends[end].parts.len() == 1 { ("it", "has") } else { ("they", "have") };
                Diag::error("E040", format!("{of} {verb} no contact `{name}`")).at(&arg.span).help(format!("{it} {verb} {has}"))
            })
        };
        let joints = self.joints();
        let (mut length, mut usual, mut wires, mut over, mut bought) = (None, None, Vec::new(), Vec::new(), None);
        let block = n.block.as_deref().unwrap_or(&[]);
        let mut found = Diags::default();
        once(block, &["length", "section", "gauge", "bought"], &mut found);
        let copper = |a: &mut Args, word: &str| match word {
            "gauge" => a.count("a number, AWG").map(|n| awg_mm2(n.into())),
            _ => a.positive(Measure::SquareMetre).map(|m2| m2 * 1e6),
        };
        each_node(block, "a cable", KNOWN, &mut found, |x, _, _| {
            let mut a = Args::new(x);
            match x.head.text.as_str() {
                "length" => length = Some(a.size()?),
                word @ ("section" | "gauge") => usual = Some(copper(&mut a, word)?),
                "bought" => {
                    let what = a.string("in quotes, what the cable is cut from")?.to_string();
                    let usd_per_metre = a.peek().is_some().then(|| a.positive(Measure::Usd)).transpose()?;
                    bought = Some(CableStock { what, usd_per_metre });
                }
                // wire VIN to 1 section 2mm2
                "wire" => {
                    let from = contact(&mut a, 0)?;
                    a.eat("to");
                    let to = contact(&mut a, 1)?;
                    let own = ["section", "gauge"].into_iter().find(|w| a.eat(w)).map(|w| copper(&mut a, w)).transpose()?;
                    wires.push((from, to, own));
                }
                "over" => {
                    while a.peek().is_some() {
                        let j = place(&joints, a.next("a joint")?, "a joint")?;
                        if !over.contains(&j) {
                            over.push(j);
                        }
                    }
                }
                _ => return Ok(false),
            }
            a.done().map(|()| true)
        });
        let bad = found.has_errors();
        self.diags.extend(found);
        if bad {
            return Ok(());
        }
        let Some(length_mm) = length else {
            return Err(missing(
                &at,
                format!("`cable {name}` has no `length`"),
                "for example `length 300mm`: its resistance depends on it",
            ));
        };
        if wires.is_empty() {
            // Contact by contact, if both ends name them alike.
            let [a, b] = [0, 1].map(|i| {
                let d = self.m.design(ends[i].unit);
                // Tabs that hold the housing take no wire.
                let takes = |p: &PinRef| d.def(p.part).pins[p.pin].kind != nihilo_ir::PinKind::NoConnect;
                contacts[i].iter().filter(|(p, _)| takes(p)).map(|(p, n)| (*p, n.as_str())).collect::<Vec<_>>()
            });
            let names = |of: &[(PinRef, &str)]| of.iter().map(|(_, n)| *n).collect::<Vec<_>>().join(", ");
            let same = a.len() == b.len() && a.iter().all(|(_, n)| b.iter().any(|(_, m)| m == n));
            if !same {
                let text = format!("the ends of `cable {name}` do not have the same contacts");
                return Err(missing(
                    &at,
                    text,
                    &format!("one has {}, the other {}: say `wire A to B` for each wire", names(&a), names(&b)),
                ));
            }
            wires = a.iter().filter_map(|(i, n)| Some((*i, b.iter().find(|(_, m)| m == n)?.0, None))).collect();
        }
        for (i, (from, to, _)) in wires.iter().enumerate() {
            if wires[..i].iter().any(|(f, t, _)| (f, t) == (from, to)) {
                return Err(Diag::error("E041", format!("`cable {name}` has the same wire twice")).at(&at));
            }
        }
        let wires: Option<Vec<Wire>> =
            wires.into_iter().map(|(from, to, own)| Some(Wire { from, to, section_mm2: own.or(usual)? })).collect();
        let Some(wires) = wires else {
            return Err(missing(
                &at,
                format!("nobody knows how thick the wires of `cable {name}` are"),
                "`section 0.25mm2`, or `gauge 24` for AWG 24",
            ));
        };
        let [from, to] = ends;
        self.m.cables.push(Cable { name, from, to, wires, length_mm, over, bought, origin: Some(at) });
        Ok(())
    }

    /// bus joints on hub/CANH { rate 1MHz; fast 5MHz; frames 12 of 16 bytes every 2ms; load 70% }
    fn bus(&mut self, n: &Syntax) -> Result<(), Diag> {
        const KNOWN: &[&str] = &["rate", "fast", "frames", "load"];
        const EXAMPLE: &str = "write `bus joints on hub/CANH { rate 1MHz; frames 12 of 8 bytes every 5ms }`";
        let at = n.head.span.clone();
        let mut a = Args::new(n);
        let name = self.named(&mut a, "a name for the bus", self.m.buses.iter().map(|b| b.name.clone()).collect())?;
        if !a.eat("on") {
            return Err(missing(&at, format!("`bus {name}` does not say where it is"), EXAMPLE));
        }
        let what = "a net of a unit that is a wire of the bus, such as hub/CANH";
        let unit = self.of_unit(&mut a, what)?;
        let net = find_net(self.m.design(unit), a.next(what)?)?;
        finished(&a)?;
        let (mut rate, mut fast, mut most, mut frames) = (None, None, FULL, Vec::new());
        let block = n.block.as_deref().unwrap_or(&[]);
        let mut found = Diags::default();
        once(block, &["rate", "fast", "load"], &mut found);
        each_node(block, "a bus", KNOWN, &mut found, |x, _, _| {
            let mut a = Args::new(x);
            match x.head.text.as_str() {
                "rate" => rate = Some(a.positive(Measure::Hertz)?),
                "fast" => fast = Some(a.positive(Measure::Hertz)?),
                "load" => most = share(&mut a)?,
                "frames" => {
                    const WANTED: &str = "how many of how many bytes, such as `frames 12 of 16 bytes every 2ms`";
                    let count = a.count(WANTED)?;
                    a.eat("of");
                    let bytes = a.count(WANTED)?;
                    a.eat("bytes");
                    if !a.eat("every") {
                        return Err(missing(&x.head.span, "how often do these frames come?".into(), "`every 2ms` at the end"));
                    }
                    frames.push(Frames { count, bytes, every: a.positive(Measure::Second)? });
                }
                _ => return Ok(false),
            }
            a.done().map(|()| true)
        });
        let bad = found.has_errors();
        self.diags.extend(found);
        if bad {
            return Ok(());
        }
        let (Some(rate), false) = (rate, frames.is_empty()) else {
            return Err(missing(&at, format!("`bus {name}` needs its `rate` and its `frames`"), EXAMPLE));
        };
        self.m.buses.push(Traffic { name, unit, net, rate, fast, most, frames, origin: Some(at) });
        Ok(())
    }

    /// fed bar1/P24
    fn fed(&mut self, n: &Syntax) -> Result<(), Diag> {
        let mut a = Args::new(n);
        let what = "a net that gets its supply from outside, such as pump/V24";
        let unit = self.of_unit(&mut a, what)?;
        let arg = a.next(what)?;
        let net = find_net(self.m.design(unit), arg)?;
        if self.m.design(unit).nets[net].kind != nihilo_ir::NetKind::Power {
            return Err(wrong(arg, what).help("it is no supply: that has volts in the source of its device, `net V24 24V`"));
        }
        if self.m.fed.contains(&(unit, net)) {
            return Err(Diag::error("E041", format!("{} is `fed` twice", self.m.net_name(unit, net))).at(&arg.span));
        }
        self.m.fed.push((unit, net));
        a.done()
    }

    /// stop estop { press hub/estop; cuts power/VSERVO 0V..1V; within 50ms }
    fn stop(&mut self, n: &Syntax) -> Result<(), Diag> {
        const KNOWN: &[&str] = &["press", "cuts", "within"];
        let at = n.head.span.clone();
        let mut a = Args::new(n);
        let name = self.named(&mut a, "a name for the stop", self.stops().into_iter().map(String::from).collect())?;
        finished(&a)?;
        let (mut input, mut cuts, mut within) = (None, Vec::new(), None);
        let block = n.block.as_deref().unwrap_or(&[]);
        let mut found = Diags::default();
        once(block, &["press", "within"], &mut found);
        each_node(block, "a stop", KNOWN, &mut found, |x, _, _| {
            let mut a = Args::new(x);
            match x.head.text.as_str() {
                "press" => {
                    let what = "a switch of a unit, such as hub/estop";
                    let (unit, part) = self.part(&mut a, what)?;
                    if !self.m.design(unit).def(part).stimuli.iter().any(|s| s.name == "pressed") {
                        return Err(wrong(&x.args[x.args.len() - 1], "something that can be pressed"));
                    }
                    input = Some((unit, part));
                }
                "cuts" => {
                    let unit = self.of_unit(&mut a, "a net of a unit, such as power/VSERVO")?;
                    let net = measured_net(self.m.design(unit), a.next("a net")?)?;
                    let mut range = a.range(Measure::Volt)?;
                    // `..1V` allows as much below ground as above.
                    if range.min == f64::NEG_INFINITY && range.max >= 0.0 {
                        range.min = -range.max;
                    }
                    cuts.push(Cut { unit, net, range });
                }
                "within" => within = Some(a.positive(Measure::Second)?),
                _ => return Ok(false),
            }
            a.done().map(|()| true)
        });
        let bad = found.has_errors();
        self.diags.extend(found);
        if bad {
            return Ok(());
        }
        const EXAMPLE: &str = "`stop estop { press hub/estop; cuts power/VSERVO 0V..1V; within 50ms }`";
        let (Some((unit, part)), Some(within), false) = (input, within, cuts.is_empty()) else {
            return Err(missing(&at, format!("`stop {name}` needs what is pressed, what that cuts and within what time"), EXAMPLE));
        };
        self.m.stops.push(Stop { name, unit, part, cuts, within, origin: Some(at) });
        Ok(())
    }

    /// Every link hangs on one other, and all on one that stands still.
    fn tree(&mut self, n: &Syntax) {
        // What stood on its own feet and is held now needs no ground.
        if self.m.ground.is_none() && self.m.scene.is_none() {
            self.m.links.iter_mut().filter(|l| l.name.contains('/')).for_each(|l| l.pads.clear());
        }
        let m = &self.m;
        let mut wrong = Vec::new();
        for (i, j) in m.joints.iter().enumerate() {
            if m.joints[..i].iter().any(|k| k.child == j.child) {
                let text = format!("`{}` hangs on two joints", m.links[j.child].name);
                wrong.push(
                    Diag::error("E042", text).at_opt(j.origin.as_ref()).help("the links make a tree; a `rod` closes a chain of them"),
                );
            }
        }
        if wrong.is_empty() {
            for l in 0..m.links.len() {
                let mut seen = BTreeSet::from([l]);
                let mut at = l;
                while let Some(j) = m.holds(at) {
                    at = m.joints[j].parent;
                    if !seen.insert(at) {
                        break;
                    }
                }
                // Each ring once, at its first link.
                if m.holds(at).is_some() && seen.iter().min() == Some(&l) && at == l {
                    let text = format!("`{}` hangs on itself", m.links[l].name);
                    wrong.push(
                        Diag::error("E042", text)
                            .at_opt(m.links[l].origin.as_ref())
                            .help("one link has to stand still: no joint goes `to` it"),
                    );
                }
            }
        }
        let free: Vec<&Link> = (0..m.links.len()).filter(|l| m.holds(*l).is_none()).map(|l| &m.links[l]).collect();
        if let (true, [base, others @ ..]) = (wrong.is_empty(), &free[..]) {
            for l in others {
                let text = format!("nothing holds `{}`", l.name);
                let help = match l.name.rsplit_once('/') {
                    Some((of, _)) => format!("say where it stands: `on {} at 0mm 0mm 0mm` in the block of {of}", base.name),
                    None => format!("join it: `joint x from {} to {} {{ fixed; at 0mm 0mm 0mm }}`", base.name, l.name),
                };
                wrong.push(Diag::error("E042", text).at_opt(l.origin.as_ref()).help(help));
            }
        }
        let pads = m.links.iter().find(|l| !l.pads.is_empty());
        if m.loose.is_some() && (m.ground.is_none() || pads.is_none()) {
            let text = "the machine is `loose` and falls for ever: nothing of it meets a ground".into();
            wrong.push(missing(
                &n.head.span,
                text,
                "say `ground friction 0.8`, and `pad 5mm at 57mm 26mm -28mm` for each corner of a foot",
            ));
        } else if let (None, Some(l), Some(_)) = (&m.ground, pads, m.scene.as_ref().filter(|s| s.hold.is_none())) {
            let at = l.origin.as_ref().unwrap_or(&n.head.span);
            wrong.push(missing(
                at,
                format!("how well does the scene hold the pads of `{}`?", l.name),
                "say `friction 0.6` in the `scene`, or `ground friction 0.8` in the machine if there is a ground, too",
            ));
        } else if let (None, Some(l), None) = (&m.ground, pads, &m.scene) {
            let at = l.origin.as_ref().unwrap_or(&n.head.span);
            wrong.push(missing(
                at,
                format!("the pads of `{}` have nothing to stand on", l.name),
                "say `ground friction 0.8` in the machine",
            ));
        }
        let hold = m.ground.or(m.scene.as_ref().and_then(|s| s.hold));
        if let (None, None, Some(l)) = (hold, pads, m.loose_things().first()) {
            let text = format!("how well does what stands here hold `{}`?", l.name);
            wrong.push(missing(l.origin.as_ref().unwrap_or(&n.head.span), text, "say `friction 0.6` in the `scene`"));
        }
        if m.ground.is_some() && m.scene.as_ref().is_some_and(|s| s.hold.is_some()) {
            let e = Diag::error("E070", "`ground` and `scene` both say how well they hold a pad").at(&n.head.span);
            wrong.push(e.help("a pad has one friction, whatever it touches: leave the `friction` of the scene out"));
        }
        if m.units.is_empty() && m.links.is_empty() {
            wrong.push(missing(&n.head.span, "the machine is empty".into(), "it has units, such as `hub: Hub`, and links"));
        }
        wrong.into_iter().for_each(|d| self.diags.push(d));
    }

    fn scenario(&mut self, n: &Syntax, text: impl Fn(&Span) -> String) {
        const KNOWN: &[&str] = &["ambient", "pose", "place", "at", "expect", "before"];
        let mut a = Args::new(n);
        let head = (|| {
            let name = self.named(&mut a, "a name", self.m.scenarios.iter().map(|s| s.name.clone()).collect())?;
            a.eat("for");
            let duration = a.positive(Measure::Second)?;
            finished(&a)?;
            Ok((name, duration))
        })();
        let (name, duration) = match head {
            Ok(x) => x,
            Err(e) => return self.diags.push(e),
        };
        let mut s = MachineScenario {
            name,
            duration,
            ambient_c: 25.0,
            pose: BTreeMap::new(),
            places: BTreeMap::new(),
            steps: Vec::new(),
            expects: Vec::new(),
            origin: Some(n.head.span.clone()),
        };
        let block = n.block.as_deref().unwrap_or(&[]);
        let mut found = Diags::default();
        once(block, &["ambient"], &mut found);
        let known: Vec<&str> = KNOWN.iter().chain(ACTIONS).copied().filter(|w| *w != "ambient").chain(["ambient"]).collect();
        each_node(block, "a scenario of a machine", &known, &mut found, |x, span, _| {
            let mut a = Args::new(x);
            match x.head.text.as_str() {
                "air" => return Err(no_wind(&x.head.span)),
                "ambient" => {
                    s.ambient_c = a.quantity(Measure::Celsius)?;
                    a.done()?;
                }
                // pose elbow 90deg
                "pose" => {
                    let joint = place(&self.joints(), a.next("a joint")?, "a joint")?;
                    s.pose.insert(joint, self.place_of(joint, a.next("where it stands")?)?);
                    a.done()?;
                }
                // place cup at 260mm -80mm 210mm turn z 30deg
                "place" => {
                    let arg = a.next("a thing of the scene")?;
                    let Object::Loose(thing) = self.object(arg)? else {
                        let e = Diag::error("E070", "only what is `loose` in the scene can stand somewhere else").at(&arg.span);
                        return Err(e.help("joints are put somewhere by `pose`"));
                    };
                    if !a.eat("at") {
                        return Err(missing(&x.head.span, "where does it stand?".into(), "`place cup at 260mm -80mm 210mm`"));
                    }
                    if s.places.insert(thing, Pose { at_mm: point(&mut a)?, ..pose(&mut a)? }).is_some() {
                        return Err(Diag::error("E041", "it stands at two places").at(&arg.span));
                    }
                    a.done()?;
                }
                "at" => {
                    let at = moment(&mut a, Frame::whole(duration))?;
                    match &x.block {
                        Some(b) => {
                            a.done()?;
                            for stmt in b {
                                let StmtKind::Node(m) = &stmt.kind else {
                                    return Err(Diag::error("E020", "expected an action").at(&stmt.span));
                                };
                                if m.head.text == "expect" {
                                    let frame = Frame { start: at, end: duration };
                                    let (check, text) = (self.expect(m, frame)?, frame.told(text(&stmt.span)));
                                    s.expects.push(MachineExpect { check, text, origin: Some(stmt.span.clone()) });
                                    continue;
                                }
                                s.steps.push(self.step(at, m)?);
                            }
                        }
                        None => {
                            let word = a.next("an action")?;
                            let text = word.word().ok_or_else(|| wrong(word, "an action"))?.into();
                            let m = Syntax { head: Word { text, span: word.span.clone() }, args: x.args[2..].to_vec(), block: None };
                            if m.head.text == "expect" {
                                return Err(alone_at(&m.head.span));
                            }
                            s.steps.push(self.step(at, &m)?);
                        }
                    }
                }
                "expect" => {
                    let check = self.expect(x, Frame::whole(duration))?;
                    s.expects.push(MachineExpect { check, text: text(span), origin: Some(span.clone()) });
                }
                word if ACTIONS.contains(&word) => s.steps.push(self.step(0.0, x)?),
                _ => return Ok(false),
            }
            Ok(true)
        });
        for e in &s.expects {
            let (MachineExpectation::Motion { joint, what: Motion::Pinch, .. }
            | MachineExpectation::MotionBy { joint, what: Motion::Pinch, .. }) = &e.check
            else {
                continue;
            };
            if !s.steps.iter().any(|x| matches!(&x.action, MachineAction::Pinch { joint: j, .. } if j == joint)) {
                let name = &self.m.joints[*joint].name;
                let text = format!("nothing lies in the way of {name} in this scenario");
                let help = format!("say what it presses on: `at 1s pinch {name} 4mm before ..`");
                found.push(Diag::error("E070", text).at_opt(e.origin.as_ref()).help(help));
            }
        }
        self.diags.extend(found);
        s.steps.sort_by(|a, b| a.at.total_cmp(&b.at));
        s.steps = self.ordered(s.steps, &s.pose);
        self.m.scenarios.push(s);
    }

    /// Of what weighs of a link or of something loose, mm in its axes.
    fn centre(&self, of: Object) -> [f64; 3] {
        match of {
            Object::Link(l) => self.m.mass(l).centre_mm,
            Object::Loose(i) => self.m.loose_things()[i].mass.centre_mm,
            Object::Still(_) | Object::Ground => [0.0; 3],
        }
    }

    fn step(&self, at: f64, n: &Syntax) -> Result<MachineStep, Diag> {
        if let Some((unit, inner)) = self.inside(n)? {
            let action = device_step(at, &inner, self.m.design(unit))?;
            return Ok(MachineStep { at, action: MachineAction::Unit { unit, action } });
        }
        let mut a = Args::new(n);
        let joint = |a: &mut Args| {
            let arg = a.next("a joint")?;
            let j = place(&self.joints(), arg, "a joint")?;
            match self.m.joints[j].kind {
                JointKind::Fixed => Err(Diag::error("E070", format!("{} does not move", self.m.joints[j].name)).at(&arg.span)),
                kind => Ok((j, kind)),
            }
        };
        let action = match n.head.text.as_str() {
            "air" => return Err(no_wind(&n.head.span)),
            "block" => MachineAction::Block { joint: joint(&mut a)?.0, hold: hold(&mut a)? },
            "release" => MachineAction::Release { joint: joint(&mut a)?.0 },
            // load elbow -2Nm for 300ms
            "load" => {
                let (joint, kind) = joint(&mut a)?;
                let torque = a.quantity(Motion::Torque.measure(kind))?;
                MachineAction::Load { joint, torque, hold: hold(&mut a)? }
            }
            // push hand 0N 0N -20N at 0mm 0mm 50mm for 300ms
            "push" => {
                let of = self.moving(a.next("a link")?)?;
                let newtons = [a.quantity(Measure::Newton)?, a.quantity(Measure::Newton)?, a.quantity(Measure::Newton)?];
                let at_mm = if a.eat("at") { point(&mut a)? } else { self.centre(of) };
                MachineAction::Push { of, newtons, at_mm, hold: hold(&mut a)? }
            }
            // pinch win 4mm before 0deg at 0mm 380mm 0mm stiffness 10N/mm for 2s
            "pinch" => {
                let named = a.peek();
                let (joint, kind) = joint(&mut a)?;
                let thick = a.positive(Measure::Metre)?;
                if !a.eat("before") {
                    return Err(missing(&n.head.span, "where would the gap be closed?".into(), "`pinch window 4mm before 0deg ..`"));
                }
                let arg = a.next("where the gap would be closed")?;
                let j = &self.m.joints[joint];
                let closed =
                    if kind == JointKind::Slide { quantity(arg, Measure::Metre)? } else { quantity(arg, Measure::Degree)?.to_radians() };
                if !(j.range.min.is_finite() && j.range.max.is_finite()) {
                    let e = Diag::error("E070", format!("{} turns without an end: nothing can be caught at it", j.name));
                    return Err(e.at(&named.map_or(&n.head.span, |x| &x.span).clone()).help("give it a `range`"));
                }
                if !j.range.contains(closed) {
                    return Err(Diag::error("E070", format!("{} goes from {}", j.name, show_range(&j.range, j.kind))).at(&arg.span));
                }
                let mut lever = 0.0;
                if kind == JointKind::Hinge {
                    if !a.eat("at") {
                        let e = "at which point of the link does it lie?".into();
                        return Err(missing(&n.head.span, e, "`at 0mm 380mm 0mm`, in the frame of the link that the joint moves"));
                    }
                    let p = point(&mut a)?;
                    let along: f64 = p.iter().zip(j.axis).map(|(x, a)| x * a).sum();
                    lever = (p.iter().map(|x| x * x).sum::<f64>() - along * along).max(0.0).sqrt() * 1e-3;
                    if lever < thick {
                        let e = Diag::error(
                            "E070",
                            format!(
                                "that is {} from the axis of {}, nearer than the thing is thick",
                                format_si(lever, Measure::Metre),
                                j.name
                            ),
                        );
                        return Err(e
                            .at(&n.head.span)
                            .help("`at` is a point in the frame of the link that the joint moves, whose origin the axis goes through"));
                    }
                }
                if !a.eat("stiffness") {
                    let e = "how far does the thing give way? The blow depends on it".into();
                    return Err(missing(&n.head.span, e, "`stiffness 10N/mm`, as the instrument has that would measure the force"));
                }
                let thing = Thing { thick, closed, lever, stiffness: a.positive(Measure::NewtonPerMetre)? };
                if !j.range.contains(self.m.touches(joint, &thing).0) {
                    let e = Diag::error("E070", format!("{} never opens that far: it goes from {}", j.name, show_range(&j.range, j.kind)));
                    return Err(e.at(&n.head.span));
                }
                MachineAction::Pinch { joint, thing, hold: hold(&mut a)? }
            }
            // cut bus; cut bus.CANH for 20ms
            "cut" => {
                let (cable, wire) = self.wire(a.next("a cable, or one wire of it")?)?;
                MachineAction::Cut { cable, wire, hold: hold(&mut a)? }
            }
            // go left_knee 40deg right_knee 40deg
            "go" => {
                let mut to: Vec<(JointId, f64)> = Vec::new();
                while to.is_empty() || a.peek().is_some() {
                    let named = a.peek().map_or(n.head.span.clone(), |x| x.span.clone());
                    let (joint, _) = joint(&mut a)?;
                    let name = &self.m.joints[joint].name;
                    if to.iter().any(|(j, _)| *j == joint) {
                        return Err(Diag::error("E041", format!("`{name}` is there twice")).at(&named));
                    }
                    let hears = self.m.commands.as_ref().map(|c| c.words.iter().any(|(_, j)| *j == joint));
                    if hears == Some(false) || (hears.is_none() && self.m.joints[joint].drive.is_some()) {
                        let e = Diag::error("E070", format!("no board hears where {name} has to go")).at(&named);
                        return Err(e.help("say in the machine how one is told: `commands hub/pc \"go {elbow} {wrist}\\n\"`"));
                    }
                    to.push((joint, self.place_of(joint, a.next("where it goes")?)?));
                }
                MachineAction::Go { to }
            }
            "follow" => {
                const WANTED: &str = "a file with a way, such as \"gait.csv\"";
                let arg = a.next(WANTED)?.clone();
                let Value::Str(file) = &arg.value else { return Err(wrong(&arg, WANTED)) };
                if let Some(j) = self.m.joints.iter().find(|j| j.drive.is_some()) {
                    let e = Diag::error("E070", format!("no board follows a file, and one moves {}", j.name)).at(&arg.span);
                    return Err(e.help("order its places by `go`"));
                }
                MachineAction::Follow { file: file.to_string() }
            }
            "stop" if self.m.stops.is_empty() && a.peek().is_none() => {
                if let Some(j) = self.m.joints.iter().find(|j| j.drive.is_some()) {
                    let e = Diag::error("E070", format!("the machine has no `stop`, and a board moves {}", j.name)).at(&n.head.span);
                    return Err(e.help("`stop button on hub/estop cuts elbow/VBUS ..100mV within 50ms` declares one"));
                }
                MachineAction::LetGo
            }
            "stop" => MachineAction::Stop { stop: place(&self.stops(), a.next("a stop")?, "a stop")? },
            "ambient" => {
                let celsius = a.quantity(Measure::Celsius)?;
                MachineAction::Ambient { celsius, over: if a.eat("over") { a.positive(Measure::Second)? } else { 0.0 } }
            }
            "place" => {
                let e = Diag::error("E070", "things are put somewhere before a scenario begins, not in the midst of it").at(&n.head.span);
                return Err(e.help("write `place cup at ..` without `at 1s`"));
            }
            "set" | "pulse" | "press" | "send" | "fill" | "hang" => {
                let arg = a.next("a part of a unit")?;
                let e = wrong(arg, "a part of a unit");
                return Err(e.help(format!("the unit comes first: `{} hub/..`", n.head.text)));
            }
            _ => return Err(unknown(&n.head, "an action", ACTIONS)),
        };
        a.done()?;
        Ok(MachineStep { at, action })
    }

    /// `bus`, or `bus.CANH` by the contact at either end.
    fn wire(&self, arg: &Arg) -> Result<(CableId, Option<usize>), Diag> {
        let Value::Path(p) = &arg.value else { return Err(wrong(arg, "a cable")) };
        let (first, rest) = p.segs.split_first().ok_or_else(|| wrong(arg, "a cable"))?;
        let alone =
            Arg { value: Value::Path(crate::parser::Path { segs: vec![first.clone()], span: first.name.span.clone() }), ..arg.clone() };
        let cable = place(&self.cables(), &alone, "a cable")?;
        let c = &self.m.cables[cable];
        let pins = |w: &Wire| [self.m.contact(&c.from, w.from), self.m.contact(&c.to, w.to)];
        let names = rest.iter().map(|s| if s.call.is_none() { Some(s.name.text.as_str()) } else { None }).collect::<Option<Vec<_>>>();
        match names.map(|n| n.join(".")) {
            Some(name) if name.is_empty() => Ok((cable, None)),
            Some(name) => match c.wires.iter().position(|w| pins(w).contains(&name)) {
                Some(w) => Ok((cable, Some(w))),
                None => {
                    let has = c.wires.iter().map(|w| pins(w)[0].clone()).collect::<Vec<_>>().join(", ");
                    Err(Diag::error("E040", format!("{} has no wire `{name}`", c.name)).at(&arg.span).help(format!("it has {has}")))
                }
            },
            None => Err(wrong(arg, "a cable, or one wire of it")),
        }
    }

    /// `send hub/term "x"` is `send term "x"` of the unit `hub`.
    fn inside(&self, n: &Syntax) -> Result<Option<(UnitId, Syntax)>, Diag> {
        let Some(slash) = n.args.iter().position(|a| a.value == Value::Sym("/")) else { return Ok(None) };
        let Some(before) = slash.checked_sub(1) else { return Err(wrong(&n.args[slash], "a unit in front of `/`")) };
        let unit = place(&self.units(), &n.args[before], "a unit")?;
        let mut inner = n.clone();
        inner.args.drain(before..=slash);
        Ok(Some((unit, inner)))
    }

    fn expect(&self, n: &Syntax, frame: Frame) -> Result<MachineExpectation, Diag> {
        let mut a = Args::new(n);
        let first = a.next("what to expect")?;
        let window = |a: &mut Args| window(n, a, frame);
        // expect eye sees cup by 2s; expect head/eye sees cup from 1s
        let slash = n.args.get(1).is_some_and(|x| x.value == Value::Sym("/"));
        if n.args.get(if slash { 3 } else { 1 }).and_then(Arg::word) == Some("sees") {
            let mut a = Args::new(n);
            let help = "name a camera, such as a device with the `Camera3` of `sensor/camera-module-3`";
            let (unit, part) = if slash {
                self.part(&mut a, "a camera of a unit, such as head/eye")?
            } else {
                let arg = a.next("a unit with a camera")?;
                let unit = place(&self.units(), arg, "a unit")?;
                let d = self.m.design(unit);
                let cameras: Vec<PartId> = (0..d.parts.len()).filter(|p| d.def(*p).lens.is_some()).collect();
                let name = &self.m.units[unit].name;
                match cameras[..] {
                    [one] => (unit, one),
                    [] => {
                        return Err(Diag::error("E070", format!("{name} sees nothing: no part of it has a `lens`"))
                            .at(&arg.span)
                            .help(help));
                    }
                    [one, ..] => {
                        let text = format!("{name} has {} cameras", cameras.len());
                        let help = format!("say which one: `{name}/{} sees ..`", d.parts[one].path);
                        return Err(Diag::error("E070", text).at(&arg.span).help(help));
                    }
                }
            };
            let d = self.m.design(unit);
            if d.def(part).lens.is_none() {
                let text = format!("{}/{} sees nothing: its package has no `lens`", self.m.units[unit].name, d.parts[part].path);
                return Err(Diag::error("E070", text).at(&n.args[2].span).help(help));
            }
            a.eat("sees");
            let arg = a.next("a link that it sees")?;
            let what = self.object(arg)?;
            if what == Object::Ground {
                return Err(Diag::error("E070", "the ground has no middle that a camera could see").at(&arg.span));
            }
            let check = if a.eat("by") {
                MachineExpectation::SeesBy { unit, part, what, from: frame.start, by: moment(&mut a, frame)? }
            } else {
                let (from, to) = window(&mut a)?;
                MachineExpectation::Sees { unit, part, what, from, to }
            };
            a.done()?;
            return Ok(check);
        }
        // expect finger touches cup 2N..15N from 2s; expect cup never touches ground
        let never = n.args.get(1).and_then(Arg::word) == Some("never");
        if n.args.get(1 + usize::from(never)).and_then(Arg::word) == Some("touches") {
            a.eat("never");
            a.eat("touches");
            let other = a.next("what it touches")?;
            let of = [self.object(first)?, self.object(other)?];
            self.can_touch(of, &first.span)?;
            let timed = a.peek().is_none_or(|x| matches!(x.word(), Some("by" | "from" | "to")));
            let range = match (never, timed) {
                (true, true) => Some(Range::new(0.0, 0.0)),
                (true, false) => {
                    return Err(Diag::error("E070", "what never touches does not press either")
                        .at(&first.span)
                        .help("leave the range out"));
                }
                (false, true) => None,
                (false, false) => Some(a.range(Measure::Newton)?),
            };
            let check = if !never && a.eat("by") {
                MachineExpectation::TouchBy { of, range, from: frame.start, by: moment(&mut a, frame)? }
            } else {
                let (from, to) = window(&mut a)?;
                MachineExpectation::Touch { of, range, from, to }
            };
            a.done()?;
            return Ok(check);
        }
        let what = match first.word().unwrap_or("") {
            // expect temperature elbow/q3 ..90C
            "temperature" => {
                let (unit, part) = self.part(&mut a, "a part of a unit, such as elbow/q3")?;
                let range = a.range(Measure::Celsius)?;
                let (from, to) = window(&mut a)?;
                a.done()?;
                return Ok(MachineExpectation::Temperature { unit, part, range, from, to });
            }
            // expect rest by 1.2s; expect rest elbow by 1.2s
            "rest" => {
                let joint = match a.peek().filter(|x| !matches!(x.word(), Some("by" | "from"))) {
                    Some(arg) => {
                        a.next("a joint")?;
                        Some(place(&self.joints(), arg, "a joint")?)
                    }
                    None => None,
                };
                // Whoever has to rest by some moment has to rest from then on.
                if !a.eat("by") && !a.eat("from") {
                    return Err(missing(&first.span, "by when does it have to stand still?".into(), "`expect rest by 1.2s`"));
                }
                let by = moment(&mut a, frame)?;
                a.done()?;
                return Ok(MachineExpectation::Rest { joint, by });
            }
            // expect rod left -50N..200N from 1s
            "rod" => {
                let all: Vec<&str> = self.m.rods.iter().map(|r| r.name.as_str()).collect();
                let rod = place(&all, a.next("a rod")?, "a rod")?;
                let range = a.range(Measure::Newton)?;
                let check = if a.eat("by") {
                    MachineExpectation::BearsBy { rod, range, from: frame.start, by: moment(&mut a, frame)? }
                } else {
                    let (from, to) = window(&mut a)?;
                    MachineExpectation::Bears { rod, range, from, to }
                };
                a.done()?;
                return Ok(check);
            }
            // expect height trunk 150mm.. from 1s; expect ahead trunk 300mm.. by 8s
            "height" | "tilt" | "ahead" | "aside" => {
                let what = match first.word().unwrap_or("") {
                    "height" => Stance::Height,
                    "tilt" => Stance::Tilt,
                    "ahead" => Stance::Ahead,
                    _ => Stance::Aside,
                };
                let of = self.moving(a.next("a link")?)?;
                let range = if what == Stance::Tilt { radians(a.range(Measure::Degree)?) } else { a.range(Measure::Metre)? };
                let check = if a.eat("by") {
                    MachineExpectation::StandsBy { of, what, range, from: frame.start, by: moment(&mut a, frame)? }
                } else {
                    let (from, to) = window(&mut a)?;
                    MachineExpectation::Stands { of, what, range, from, to }
                };
                a.done()?;
                return Ok(check);
            }
            "angle" => Motion::Angle,
            "position" => Motion::Position,
            "speed" => Motion::Speed,
            "torque" | "force" => Motion::Torque,
            "pinch" => Motion::Pinch,
            _ => {
                let Some((unit, inner)) = self.inside(n)? else {
                    let known = [
                        "angle",
                        "position",
                        "speed",
                        "torque",
                        "force",
                        "pinch",
                        "height",
                        "tilt",
                        "ahead",
                        "aside",
                        "rod",
                        "temperature",
                        "rest",
                    ];
                    let e = wrong(first, "something that a machine shows");
                    let near = first.word().and_then(|w| closest(w, known));
                    return Err(e.help(near.map_or_else(
                        || {
                            format!(
                                "one of {}; or what a unit shows, with its name in front: `expect hub/term \"ready\" by 1s`",
                                known.join(", ")
                            )
                        },
                        |k| format!("did you mean `{k}`?"),
                    )));
                };
                return Ok(MachineExpectation::Unit { unit, check: device_expects(&inner, self.m.design(unit), frame)? });
            }
        };
        let arg = a.next("a joint")?;
        let joint = place(&self.joints(), arg, "a joint")?;
        let j = &self.m.joints[joint];
        let slides = j.kind == JointKind::Slide;
        let word = first.word().unwrap_or("");
        if j.kind == JointKind::Fixed || slides && ["angle", "torque"].contains(&word) || !slides && ["position", "force"].contains(&word) {
            let has = match j.kind {
                JointKind::Fixed => "does not move",
                JointKind::Slide => "is a slide: it has `position`, `speed` and `force`",
                JointKind::Hinge => "is a hinge: it has `angle`, `speed` and `torque`",
            };
            return Err(Diag::error("E070", format!("{} {has}", j.name)).at(&arg.span));
        }
        let read = a.range(what.measure(j.kind))?;
        let range = if what == Motion::Angle { radians(read) } else { read };
        let check = if a.eat("by") {
            MachineExpectation::MotionBy { joint, what, range, from: frame.start, by: moment(&mut a, frame)? }
        } else {
            let (from, to) = window(&mut a)?;
            MachineExpectation::Motion { joint, what, range, from, to }
        };
        a.done()?;
        Ok(check)
    }
}

const ACTIONS: &[&str] = &[
    "block", "release", "load", "push", "pinch", "cut", "stop", "ambient", "set", "pulse", "press", "send", "fill", "hang", "go", "follow",
];

/// `air 5m/s`, which only a scenario of a device may say.
fn no_wind(at: &Span) -> Diag {
    let e = Diag::error("E070", "in a machine the air does not go everywhere alike: the heat of its boards is judged in still air").at(at);
    e.help("write `air` into a scenario of the device whose board lies in the wind")
}

/// No further argument; the block is read by the caller.
fn finished(a: &Args) -> Result<(), Diag> {
    match a.peek() {
        Some(x) => Err(Diag::error("E021", "nothing more is expected here").at(&x.span).help("the rest belongs into its block `{ .. }`")),
        None => Ok(()),
    }
}

/// `motor.shaft`
fn pin(d: &Design, arg: &Arg, wanted: &str) -> Result<(PartId, usize), Diag> {
    let path = if let Value::Path(p) = &arg.value { p.dotted() } else { None }.ok_or_else(|| wrong(arg, wanted))?;
    let (part, pin) = path.rsplit_once('.').ok_or_else(|| wrong(arg, wanted))?;
    let id = d.part_by_path(part).ok_or_else(|| {
        let e = Diag::error("E040", format!("there is no part `{part}`")).at(&arg.span);
        match closest(part, d.parts.iter().map(|p| p.path.as_str())) {
            Some(c) => e.help(format!("did you mean `{c}`?")),
            None => e,
        }
    })?;
    let pins = &d.def(id).pins;
    let at = d.def(id).pin(pin).ok_or_else(|| {
        let has = pins.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ");
        Diag::error("E040", format!("{part} has no pin `{pin}`")).at(&arg.span).help(format!("it has {has}"))
    })?;
    Ok((id, at))
}

/// Whether a body can have these: half the sum of the moments, less the matrix, has no negative
/// direction, since that is the sum of m r r^T.
fn possible(j: &[f64; 6]) -> bool {
    let half = 0.5 * (j[0] + j[1] + j[2]);
    let (a, b, c) = (half - j[0], half - j[1], half - j[2]);
    let (d, e, f) = (-j[3], -j[4], -j[5]);
    let slack = 1e-9 * half;
    let two = |p: f64, q: f64, r: f64| p * q - r * r >= -slack * half;
    let all = a * (b * c - f * f) - d * (d * c - f * e) + e * (d * f - b * e);
    [a, b, c].iter().all(|v| *v >= -slack) && two(a, b, d) && two(a, c, e) && two(b, c, f) && all >= -slack * half * half
}
