//! `nihilo add`: brings a package into the device and wires what its electrical
//! types decide - ground, a supply it can live on, the bus it speaks. Whatever
//! needs an intention, such as which signal lights the lamp, is left open and
//! listed.

use crate::check::{checked, save_lock};
use crate::explain::packages;
use crate::{Context, Done, Outcome, card, fail};
use nihilo_ir::*;
use nihilo_lang::parser::{Elem, Node as Syntax, Stmt, StmtKind, parse};
use nihilo_lang::{ModuleInfo, PackageInfo, PartInfo, Project, describe, replace_file};
use serde_json::json;
use std::collections::BTreeSet;
use std::fmt::Write as _;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Add {
    /// Packages, such as sensor/sht40; without any, all there are get listed
    #[serde(default)]
    packages: Vec<String>,
    /// Name for the new part; made up from its type otherwise
    #[arg(long)]
    #[serde(default)]
    name: Option<String>,
    /// Which of its types, for a package that defines several
    #[arg(long = "type", value_name = "TYPE")]
    #[serde(default, rename = "type")]
    ty: Option<String>,
    /// Write the `use` line and nothing else
    #[arg(long)]
    #[serde(default)]
    use_only: bool,
}

/// What was done for one package.
#[derive(Default, serde::Serialize)]
struct Added {
    package: String,
    /// Name in the device, unless only the `use` line was written.
    name: Option<String>,
    r#type: Option<String>,
    /// Statements written into the source.
    wrote: Vec<String>,
    /// What the user has to decide, as statements to complete.
    open: Vec<String>,
    /// Headers for the firmware to include.
    headers: Vec<String>,
}

impl Add {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let project = match ctx.project() {
            Err(_) if self.packages.is_empty() => Project::detached(),
            p => p?,
        };
        if self.packages.is_empty() {
            let (text, result) = packages(&project);
            return Ok(Outcome { text, result: json!({ "packages": result }), ..Outcome::default() });
        }
        if self.packages.len() > 1 && (self.name.is_some() || self.ty.is_some()) {
            return fail(Diag::error("E031", "--name and --type go with a single package"));
        }
        if let Some(name) = self.name.as_ref().filter(|n| !is_name(n)) {
            let help = "a letter, then letters, digits and `_`, such as `climate`";
            return fail(Diag::error("E021", format!("`{name}` cannot name a part")).help(help));
        }

        // Two concurrent `nihilo add` processes must not race on the hardware source or lock file.
        let _turn = crate::stages::turn(&project.build_dir());
        let mut project = ctx.project()?;
        let file = project.manifest.device.hardware.clone();
        let (compiled, found) = checked(&project);
        let mut before = compiled.diags;
        before.extend(found);

        let mut all = Vec::new();
        for path in &self.packages {
            let mut source = Source::read(&project)?;
            let info = describe(&project, path)?;
            all.push(self.one(&project, &info, &mut source)?);
            project.overlay.insert(file.clone(), source.text);
        }

        let (compiled, found) = checked(&project);
        let mut diags = compiled.diags;
        diags.extend(found);
        let same = |a: &Diag, b: &Diag| a.code == b.code && a.message == b.message;
        diags.0.retain(|d| !before.0.iter().any(|b| same(b, d)));

        let path = project.root.join(&file);
        if let Err(e) = replace_file(&path, &project.overlay[&file]) {
            return fail(Diag::error("T001", format!("cannot write {file}: {e}")));
        }
        if compiled.design.is_some() {
            project.lock = compiled.lock;
            save_lock(&project)?;
        }

        let mut text = String::new();
        for a in &all {
            let _ = match (&a.name, &a.r#type) {
                (Some(n), Some(t)) => writeln!(text, "added {n}: {t} from {}", a.package),
                _ => writeln!(text, "added `use {}`", a.package),
            };
            for w in &a.wrote {
                let _ = writeln!(text, "    {w}");
            }
            for w in &a.open {
                let _ = writeln!(text, "  open: {w}");
            }
            for h in &a.headers {
                let _ = writeln!(text, "  firmware: #include \"{h}\"");
            }
        }
        // The findings are news, not a reason to call the command failed: some
        // are there because of what was left open.
        let new = diags.count(Severity::Error);
        if new > 0 {
            let _ = writeln!(text, "{new} new error{} to resolve", if new == 1 { "" } else { "s" });
        }
        let result = json!({ "added": all, "findings": diags.0 });
        let text = format!("{text}{}", diags.render(&compiled.sources));
        Ok(Outcome { text, result, ..Outcome::default() })
    }

    fn one(&self, project: &Project, info: &PackageInfo, source: &mut Source) -> Result<Added, Diags> {
        let mut added = Added { package: info.path.clone(), ..Added::default() };
        source.use_package(&info.path);
        added.headers = info.headers().map(|h| h.rsplit('/').next().unwrap_or(h).to_string()).collect();
        if self.use_only {
            return Ok(added);
        }

        // Something in the package that can stand in a device on its own.
        let chosen = match &self.ty {
            Some(t) => info.types().find(|x| x == t).ok_or_else(|| {
                let all: Vec<&str> = info.types().collect();
                one(Diag::error("E030", format!("{} has no type `{t}`", info.path)).help(format!("it has {}", all.join(", "))))
            })?,
            // A module is the package author's ready-made use of the parts.
            None => match (&info.modules[..], &info.parts[..]) {
                ([m], _) => &m.name,
                ([], [p]) => &p.def.name,
                _ => {
                    let all: Vec<&str> = info.types().collect();
                    added.open.push(format!("name one with --type, or wire it yourself: {}", all.join(", ")));
                    return Ok(added);
                }
            },
        };
        let what = match info.modules.iter().find(|m| m.name == chosen) {
            Some(m) => What::Module(m),
            None => What::Part(info.parts.iter().find(|p| p.def.name == chosen).expect("types() lists both")),
        };
        if let What::Part(p) = what
            && let Some((a, b)) = p.def.through
        {
            // A link in a chain has no place of its own.
            let name = self.name.as_deref().unwrap_or("x");
            let args = if p.params.iter().any(|x| x.default.is_none()) { "(..)" } else { "" };
            added.open.push(format!(
                "a chain through it, from {} to {}: .. -- {name}: {chosen}{args} -- ..",
                p.def.pins[a].name, p.def.pins[b].name
            ));
            return Ok(added);
        }

        let compiled = nihilo_lang::compile(project);
        let Some(d) = compiled.design else {
            let mut diags = compiled.diags;
            diags.push(
                Diag::note("E043", "a part can only be wired into a device that compiles")
                    .help("fix the errors above, or add just the `use` line with --use-only"),
            );
            return Err(diags);
        };
        let name = source.free_name(self.name.as_deref(), &default_name(&what));
        let mut plan = Plan { d: &d, project, source, name: &name, nets: Vec::new(), lines: Vec::new(), open: Vec::new() };
        match what {
            What::Part(p) => plan.part(p, info)?,
            What::Module(m) => plan.module(m),
        }
        let Plan { nets, lines, open, .. } = plan;
        source.nets(&nets);
        let harness = matches!(what, What::Part(p) if p.def.is_virtual());
        let mut wrote = vec![format!("{name}: {chosen}")];
        wrote.extend(lines);
        if harness {
            source.harness(&wrote)
        } else {
            source.statements(&wrote)
        }
        added.wrote = nets.into_iter().chain(wrote).collect();
        added.open = open;
        added.name = Some(name);
        added.r#type = Some(chosen.to_string());
        Ok(added)
    }
}

fn one(d: Diag) -> Diags {
    Diags(vec![d])
}

#[derive(Clone, Copy)]
enum What<'a> {
    Part(&'a PartInfo),
    Module(&'a ModuleInfo),
}

fn default_name(what: &What) -> String {
    match what {
        What::Part(p) if p.def.class == PartClass::Mcu => "mcu".into(),
        What::Part(p) => p.def.name.to_lowercase(),
        What::Module(m) => m.name.to_lowercase(),
    }
}

// ---------------------------------------------------------------------------

/// The wires a new part needs, found by comparing types.
struct Plan<'a> {
    d: &'a Design,
    project: &'a Project,
    source: &'a Source,
    name: &'a str,
    /// Declarations of nets the device does not have yet.
    nets: Vec<String>,
    lines: Vec<String>,
    open: Vec<String>,
}

impl<'a> Plan<'a> {
    fn part(&mut self, p: &PartInfo, info: &PackageInfo) -> Result<(), Diags> {
        let def = &p.def;
        let in_port: BTreeSet<usize> = def.ports.iter().flat_map(|x| x.roles.iter().map(|r| r.1)).collect();
        let own_out: Vec<&str> = def.pins.iter().filter(|x| x.kind == PinKind::PowerOut).map(|x| x.name.as_str()).collect();
        let main_pin = def.behavior.as_ref().and_then(|b| b.supply);
        let main_volts = main_pin
            .and_then(|idx| self.supply(def.pins[idx].operating, def.pins[idx].absolute))
            .and_then(|net| self.d.nets.iter().find(|n| n.name == net).and_then(|n| n.volts));
        let mut self_powered = false;
        for (i, pin) in def.pins.iter().enumerate() {
            let (at, label) = (format!("{}.{}", self.name, written(&pin.name)), label(&pin.name));
            match pin.kind {
                PinKind::Ground => {
                    let ground = self.ground();
                    self.lines.push(format!("{ground} -- {at}"));
                }
                PinKind::PowerIn => {
                    let net = if def.class == PartClass::Regulator {
                        self.highest(pin.operating, pin.absolute)
                    } else {
                        self.supply(pin.operating, pin.absolute)
                    };
                    match net {
                        Some(net) => self.lines.push(format!("{net} -- {at}")),
                        None if !own_out.is_empty()
                            && main_pin != Some(i)
                            && pin.operating.is_some_and(|r| main_volts.is_some_and(|v| r.max < v)) =>
                        {
                            let needs = pin.operating.map(|r| r.show(Unit::Volt)).unwrap_or_else(|| "a supply".into());
                            self.open.push(format!(".. -- {at}  ({needs}, from {}.{})", self.name, written(own_out[0])));
                            self_powered = true;
                        }
                        None => return Err(one(self.no_supply(&p.def.name, pin, info))),
                    }
                }
                PinKind::NoConnect => {}
                _ if in_port.contains(&i) => {}
                // Microcontroller pins are handed out by function.
                _ if def.class == PartClass::Mcu => {}
                PinKind::Input => {
                    let mcu = self.sole_mcu().map_or("mcu", |(_, p)| p);
                    self.open.push(format!("{mcu}.out({label}) -- {at}"));
                }
                PinKind::Output | PinKind::OpenDrain => {
                    let mcu = self.sole_mcu().map_or("mcu", |(_, p)| p);
                    self.open.push(format!("{mcu}.in({label}) -- {at}  (an output, may stay open)"));
                }
                PinKind::Analog => {
                    let mcu = self.sole_mcu().map_or("mcu", |(_, p)| p);
                    self.open.push(format!("{mcu}.adc({label}) -- {at}"));
                }
                k => self.open.push(format!(".. -- {at}  ({})", card::kind(k))),
            }
        }
        if self_powered && let Some(m) = wrapper_module(info, &p.def.name) {
            self.open.push(format!("or use {}: `nihilo add {} --type {}` wires it complete", m.name, info.path, m.name));
        }
        for port in &def.ports {
            self.port(&port.name, port.interface);
            self.select(port, def);
        }
        Ok(())
    }

    fn module(&mut self, m: &ModuleInfo) {
        for p in &m.ports {
            let at = format!("{}.{}", self.name, p.name);
            match (p.net, p.volts) {
                (Some(NetKind::Ground), _) => {
                    let ground = self.ground();
                    self.lines.push(format!("{at} -- {ground}"));
                }
                (Some(NetKind::Power), Some(v)) => {
                    let net = self.supply(Some(Range::new(v * 0.98, v * 1.02)), None).unwrap_or_else(|| {
                        let name = self.source.free_name(None, &p.name.to_uppercase());
                        self.nets.push(format!("net {name} {}", format_si(v, Unit::Volt)));
                        name
                    });
                    self.lines.push(format!("{at} -- {net}"));
                }
                (Some(_), _) => self.open.push(format!(".. -- {at}  (signal)")),
                (None, _) => {
                    if let Some(i) = p.interface.as_deref().and_then(Interface::parse) {
                        self.port(&p.name, i);
                    }
                }
            }
        }
    }

    /// The sole microcontroller and its path, including one inside a module such as `Rp2354aCore`.
    /// With several controllers, whoever adds a part has to say which it belongs to.
    fn sole_mcu(&self) -> Option<(PartId, &'a str)> {
        let only = self.d.mcus().next().filter(|_| self.d.mcus().count() == 1)?;
        Some((only, self.d.parts[only].path.as_str()))
    }

    fn port(&mut self, port: &str, interface: Interface) {
        let at = format!("{}.{port}", self.name);
        let sole = self.sole_mcu();
        let mcu = sole.map(|(_, p)| p);
        let able = sole.is_some_and(|(m, _)| self.d.def(m).functions.iter().any(|f| f.interface == interface));
        match (interface, mcu) {
            (i, _) if i.is_between_parts() => match self.source.peer(self.project, i) {
                Some(p) => self.lines.push(format!("{at} -- {p}")),
                None => self.open.push(format!("{at} -- ..  ({})", i.name())),
            },
            (_, Some(mcu)) if able => {
                let shared = self.d.functions.iter().find(|f| f.interface == interface && interface.is_shared());
                let label = match (shared, interface) {
                    (Some(f), _) => f.label.clone(),
                    (None, Interface::I2c) => self.free_label("bus"),
                    (None, i) if i.is_shared() => self.free_label(i.name()),
                    (None, _) => self.free_label(self.name),
                };
                self.lines.push(format!("{mcu}.{}({label}) -- {at}", interface.name()));
            }
            _ => self.open.push(format!("{at} -- ..  ({})", interface.name())),
        }
    }

    /// The line that selects a part on a bus of several is an output of its own.
    fn select(&mut self, port: &PortDef, def: &PartDef) {
        let Some((_, pin)) = port.roles.iter().find(|(role, _)| port.interface == Interface::Spi && role == "cs") else { return };
        let already_has_cs = self.d.functions.iter().any(|f| f.interface == Interface::Spi && f.pins.iter().any(|(role, _)| role == "cs"));
        let mcu_spi_has_cs = self.sole_mcu().is_some_and(|(m, _)| {
            self.d.def(m).functions.iter().any(|f| f.interface == Interface::Spi && f.roles.iter().any(|r| r == "cs"))
        });
        if already_has_cs || !mcu_spi_has_cs {
            let mcu = self.sole_mcu().map_or("mcu", |(_, p)| p);
            let line =
                format!("{mcu}.out({}) -- {}.{}", self.free_label(&format!("{}_cs", self.name)), self.name, written(&def.pins[*pin].name));
            let spi = format!("{mcu}.spi(");
            let to = if self.lines.iter().any(|l| l.starts_with(&spi)) { &mut self.lines } else { &mut self.open };
            to.push(line);
        }
    }

    fn free_label(&self, wish: &str) -> String {
        free(wish, |l| self.d.functions.iter().any(|f| f.label == l))
    }

    fn ground(&self) -> String {
        self.d.nets[self.d.ground].name.clone()
    }

    /// The supplies for something that takes `range`.
    fn fitting(&self, range: Option<Range>) -> impl Iterator<Item = &Net> {
        let nets = self.d.nets.iter().filter(|n| n.kind == NetKind::Power && !n.name.contains('.'));
        nets.filter(move |n| n.volts.is_some_and(|v| range.is_none_or(|r| r.contains(v))))
    }

    /// The one with the most to spare, for a part that makes a lower one of it.
    fn highest(&self, range: Option<Range>, absolute: Option<Range>) -> Option<String> {
        let rank = |a: &&Net, b: &&Net| {
            self.fits_limits(a, range, absolute)
                .cmp(&self.fits_limits(b, range, absolute))
                .then_with(|| a.volts.unwrap_or(0.0).total_cmp(&b.volts.unwrap_or(0.0)))
        };
        self.fitting(range).max_by(rank).map(|n| n.name.clone())
    }

    /// Whether a real regulator/power-out pin feeds this net (as against an unregulated connector).
    fn is_regulated(&self, n: &Net) -> bool {
        let bridged = |r: &PinRef| n.pins.iter().any(|x| x.part == r.part && self.d.def(x.part).pins[x.pin].kind == PinKind::PowerIn);
        n.pins.iter().any(|r| self.d.def(r.part).pins[r.pin].kind == PinKind::PowerOut && !self.d.def(r.part).is_virtual() && !bridged(r))
    }

    fn works_at(&self, r: PinRef) -> Option<Range> {
        let (p, pin) = (&self.d.parts[r.part], &self.d.def(r.part).pins[r.pin]);
        let times = pin.per.as_ref().and_then(|name| p.params.get(name)).map_or(1.0, |q| q.value);
        pin.operating.map(|range| Range::new(range.min * times, range.max * times))
    }

    /// The voltage range a power net's source promises, if any (regulator or socket).
    fn made_range(&self, n: &Net) -> Option<Range> {
        let volts = n.volts?;
        let bridged = |r: &PinRef| n.pins.iter().any(|x| x.part == r.part && self.d.def(x.part).pins[x.pin].kind == PinKind::PowerIn);
        let makes = |r: &&PinRef| self.d.def(r.part).pins[r.pin].kind == PinKind::PowerOut && !bridged(r);
        let mut own = n.pins.iter().filter(makes).filter(|r| !self.d.def(r.part).is_virtual());
        if let (Some(one), None) = (own.next(), own.next()) {
            return self.works_at(*one).filter(|m| m.min > 0.0);
        }
        let mut seen = BTreeSet::new();
        let mut next = std::collections::VecDeque::new();
        if let Some(id) = self.d.nets.iter().position(|x| std::ptr::eq(x, n)) {
            seen.insert(id);
            next.push_back(id);
        }
        while let Some(net) = next.pop_front() {
            for r in &self.d.nets[net].pins {
                let (p, def) = (&self.d.parts[r.part], self.d.def(r.part));
                match def.class {
                    PartClass::Connector => {
                        if let Some(range) = def.pins[r.pin].operating.filter(|r| r.contains(volts)) {
                            return Some(range);
                        }
                    }
                    PartClass::Fuse | PartClass::Inductor if def.pins.len() == 2 => {
                        next.extend(p.pins.iter().flatten().filter(|id| seen.insert(**id)));
                    }
                    _ => {}
                }
            }
        }
        let mut makers = n.pins.iter().filter(makes);
        let one = *makers.next().filter(|_| makers.next().is_none())?;
        self.works_at(one).filter(|m| m.min > 0.0)
    }

    /// `(survives_absolute, within_operating)` for the net's source range (avoiding C004 and C003).
    fn fits_limits(&self, n: &Net, range: Option<Range>, absolute: Option<Range>) -> (bool, bool) {
        let made = self.made_range(n);
        let safe = made.is_none_or(|m| absolute.is_none_or(|a| a.contains(m.min) && a.contains(m.max)));
        let clean = made.is_none_or(|m| range.is_none_or(|r| r.contains(m.min) && r.contains(m.max)));
        (safe, clean)
    }

    /// The supply to use for something that takes `range`: one whose source range fits
    /// without C004/C003, preferring the microcontroller's rail or a regulated lower rail.
    fn supply(&self, range: Option<Range>, absolute: Option<Range>) -> Option<String> {
        let powers_mcu = |n: &Net| {
            let is_supply = |r: &PinRef| self.d.is_mcu(r.part) && self.d.def(r.part).pins[r.pin].kind == PinKind::PowerIn;
            n.pins.iter().any(is_supply)
        };
        let rank = |a: &&Net, b: &&Net| {
            self.fits_limits(a, range, absolute)
                .cmp(&self.fits_limits(b, range, absolute))
                .then_with(|| powers_mcu(a).cmp(&powers_mcu(b)))
                .then_with(|| self.is_regulated(a).cmp(&self.is_regulated(b)))
                .then_with(|| b.volts.unwrap_or(f64::INFINITY).total_cmp(&a.volts.unwrap_or(f64::INFINITY)))
        };
        self.fitting(range).max_by(rank).map(|n| n.name.clone())
    }

    fn no_supply(&self, ty: &str, pin: &PinDef, info: &PackageInfo) -> Diag {
        let needs = pin.operating.map(|r| r.show(Unit::Volt)).unwrap_or_else(|| "a supply".into());
        let have: Vec<String> = (self.d.nets.iter())
            .filter(|n| n.kind == NetKind::Power)
            .map(|n| format!("{} ({})", n.name, n.volts.map_or("?".into(), |v| format_si(v, Unit::Volt))))
            .collect();
        let have = if have.is_empty() { "none".to_string() } else { have.join(", ") };
        let help = match wrapper_module(info, ty) {
            Some(m) => format!("add a package that makes this voltage, or use {} (`nihilo add {} --type {}`)", m.name, info.path, m.name),
            None => "add a package that makes this voltage, or choose another part".into(),
        };
        Diag::error("E061", format!("nothing in the device can power {ty}: {} takes {needs}, the supplies are {have}", pin.name)).help(help)
    }
}

/// A ready-made module in the same package that wraps `ty` with its supporting circuit.
fn wrapper_module<'a>(info: &'a PackageInfo, ty: &str) -> Option<&'a ModuleInfo> {
    info.modules.iter().find(|m| m.parts.iter().any(|(_, t)| t == ty))
}

/// The name of a pin as it stands behind a dot.
fn written(pin: &str) -> String {
    let mut diags = Diags::default();
    let stmts = parse("", &format!("x.{pin} -- y"), &mut diags);
    let read = match &stmts[..] {
        [Stmt { kind: StmtKind::Chain(elems), .. }] => match &elems[0] {
            Elem::Path(p) => p.dotted(),
            Elem::Instance(_) => None,
        },
        _ => None,
    };
    let plain = diags.0.is_empty() && read.is_some_and(|r| r.strip_prefix("x.") == Some(pin));
    if plain { pin.into() } else { format!("\"{pin}\"") }
}

/// What to call the function of the microcontroller that a pin is wired to.
fn label(pin: &str) -> String {
    let plain: String = pin.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == '_').collect();
    if plain.starts_with(char::is_alphabetic) { plain } else { format!("p{plain}") }
}

/// Whether the language reads this as one name.
fn is_name(text: &str) -> bool {
    let mut diags = Diags::default();
    let stmts = parse("", &format!("{text}: Part"), &mut diags);
    diags.0.is_empty() && matches!(&stmts[..], [Stmt { kind: StmtKind::Instance(i), .. }] if i.name.text == text)
}

fn free(wish: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(wish) {
        return wish.to_string();
    }
    (2..).map(|i| format!("{wish}{i}")).find(|n| !taken(n)).unwrap()
}

// ---------------------------------------------------------------------------

/// The hardware source, edited by inserting lines and touching nothing else.
struct Source {
    text: String,
    file: String,
}

impl Source {
    fn read(project: &Project) -> Result<Source, Diags> {
        let file = project.manifest.device.hardware.clone();
        let text = project.source(&file).map_err(one)?;
        let s = Source { text, file };
        let mut diags = Diags::default();
        let stmts = parse(&s.file, &s.text, &mut diags);
        let device = find(&stmts, "device");
        match device.and_then(|(d, span)| Some((d.block.as_ref()?, span))) {
            _ if diags.has_errors() => return Err(diags),
            None => return Err(one(Diag::error("E022", format!("{} has no `device {{ .. }}` block", s.file)))),
            Some((block, span)) if last_line(block, span) == span.end_line => {
                return Err(one(Diag::error("E020", "write the closing brace of `device` on a line of its own").at(span)));
            }
            _ => {}
        }
        Ok(s)
    }

    fn stmts(&self) -> Vec<Stmt> {
        parse(&self.file, &self.text, &mut Diags::default())
    }

    /// Splits `text` into lines, keeping each line's own ending (`\r\n`, `\n`, or `\r`).
    fn split_lines(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let bytes = text.as_bytes();
        let (mut start, mut i) = (0, 0);
        while i < bytes.len() {
            match bytes[i] {
                b'\r' => {
                    i += if bytes.get(i + 1) == Some(&b'\n') { 2 } else { 1 };
                    out.push(text[start..i].to_string());
                    start = i;
                }
                b'\n' => {
                    i += 1;
                    out.push(text[start..i].to_string());
                    start = i;
                }
                _ => i += 1,
            }
        }
        if start < bytes.len() {
            out.push(text[start..].to_string());
        }
        out
    }

    /// Inserts lines behind line `after` (1-based; 0 is the top). They end the way
    /// those of the file do.
    fn insert(&mut self, after: u32, lines: &[String], indent: &str) {
        let end = if self.text.contains("\r\n") {
            "\r\n"
        } else if self.text.contains('\n') {
            "\n"
        } else if self.text.contains('\r') {
            "\r"
        } else {
            "\n"
        };
        if !self.text.ends_with('\n') && !self.text.ends_with('\r') {
            self.text += end;
        }
        let mut out = Self::split_lines(&self.text);
        let at = (after as usize).min(out.len());
        out.splice(at..at, lines.iter().map(|l| if l.is_empty() { end.to_string() } else { format!("{indent}{l}{end}") }));
        self.text = out.concat();
    }

    fn use_package(&mut self, path: &str) {
        let stmts = self.stmts();
        let uses: Vec<(&Syntax, &Span)> = nodes(&stmts).filter(|(n, _)| n.head.text == "use").collect();
        if uses.iter().any(|(n, _)| n.package_paths(|_| ()).iter().any(|(p, _)| p == path)) {
            return;
        }
        let first = nodes(&stmts).find(|(n, _)| n.head.text == "device");
        let line = [format!("use {path}")];
        match (uses.last(), first) {
            (Some((_, s)), _) => self.insert(s.end_line, &line, ""),
            (None, Some((_, s))) => self.insert(s.line - 1, &[line[0].clone(), String::new()], ""),
            _ => unreachable!("read() found a device"),
        }
    }

    fn device<T>(&self, f: impl Fn(&[Stmt], &Span) -> T) -> T {
        let stmts = self.stmts();
        let (d, span) = find(&stmts, "device").expect("read() found one");
        f(d.block.as_deref().unwrap_or(&[]), span)
    }

    /// Behind the last part, wire or net of the device.
    fn statements(&mut self, lines: &[String]) {
        let after = self.device(last_line);
        let mut lines = lines.to_vec();
        lines.insert(0, String::new());
        self.insert(after, &lines, "    ");
    }

    fn nets(&mut self, lines: &[String]) {
        if lines.is_empty() {
            return;
        }
        let after = self.device(|block, span| {
            let nets = block.iter().filter(|s| matches!(&s.kind, StmtKind::Node(n) if matches!(n.head.text.as_str(), "net" | "brief")));
            nets.map(|s| s.span.end_line).max().unwrap_or(span.line)
        });
        self.insert(after, lines, "    ");
    }

    fn harness(&mut self, lines: &[String]) {
        let block = self.device(|block, span| {
            let old = block.iter().find(|s| matches!(&s.kind, StmtKind::Node(n) if n.head.text == "harness"));
            match old {
                Some(s) if s.span.line < s.span.end_line => (Some(s.span.end_line - 1), span.end_line),
                _ => (None, span.end_line),
            }
        });
        match block {
            (Some(end), _) => self.insert(end, lines, "        "),
            (None, end) => {
                let mut all = vec![String::new(), "harness {".into()];
                all.extend(lines.iter().map(|l| format!("    {l}")));
                all.push("}".into());
                self.insert(end - 1, &all, "    ");
            }
        }
    }

    /// Names in use in the device block, wherever they are declared.
    fn free_name(&self, wish: Option<&str>, default: &str) -> String {
        let names = self.device(|block, _| {
            let mut names = BTreeSet::new();
            collect(block, &mut |name, _| {
                names.insert(name.to_string());
            });
            names
        });
        free(wish.unwrap_or(default), |n| names.contains(n))
    }

    /// A port of another part or module that speaks `interface`.
    fn peer(&self, project: &Project, interface: Interface) -> Option<String> {
        let stmts = self.stmts();
        let used = nodes(&stmts).filter(|(n, _)| n.head.text == "use").flat_map(|(n, _)| n.package_paths(|_| ()));
        let known: Vec<PackageInfo> = used.filter_map(|(p, _)| describe(project, &p).ok()).collect();
        self.device(|block, _| {
            let mut found = None;
            collect(block, &mut |name, ty| {
                let Some(ty) = ty else { return };
                for info in &known {
                    let of_part = info.parts.iter().filter(|p| p.def.name == ty).flat_map(|p| &p.def.ports);
                    let of_module = info.modules.iter().filter(|m| m.name == ty).flat_map(|m| &m.ports);
                    let port = (of_part.filter(|p| p.interface == interface).map(|p| &p.name))
                        .chain(of_module.filter(|p| p.interface.as_deref() == Some(interface.name())).map(|p| &p.name))
                        .next();
                    if let Some(p) = port {
                        found.get_or_insert(format!("{name}.{p}"));
                    }
                }
            });
            found
        })
    }
}

fn nodes(stmts: &[Stmt]) -> impl Iterator<Item = (&Syntax, &Span)> {
    stmts.iter().filter_map(|s| match &s.kind {
        StmtKind::Node(n) => Some((n, &s.span)),
        _ => None,
    })
}

/// Where the last part, wire or net of a block ends.
fn last_line(block: &[Stmt], span: &Span) -> u32 {
    let mine = |s: &&Stmt| match &s.kind {
        StmtKind::Node(n) => matches!(n.head.text.as_str(), "net" | "brief"),
        _ => true,
    };
    block.iter().filter(mine).map(|s| s.span.end_line).max().unwrap_or(span.line)
}

fn find<'a>(stmts: &'a [Stmt], head: &str) -> Option<(&'a Syntax, &'a Span)> {
    nodes(stmts).find(|(n, _)| n.head.text == head)
}

/// Every declared name, with its type if it is a part or module.
fn collect(block: &[Stmt], f: &mut impl FnMut(&str, Option<&str>)) {
    for s in block {
        match &s.kind {
            StmtKind::Instance(i) => f(&i.name.text, Some(&i.ty.text)),
            StmtKind::Chain(elems) => {
                for e in elems {
                    if let Elem::Instance(i) = e {
                        f(&i.name.text, Some(&i.ty.text));
                    }
                }
            }
            StmtKind::Node(n) if n.head.text == "net" => {
                if let Some(name) = n.args.first().and_then(|a| a.word()) {
                    f(name, None);
                }
            }
            StmtKind::Node(n) if n.head.text == "harness" => collect(n.block.as_deref().unwrap_or(&[]), f),
            _ => {}
        }
    }
}
