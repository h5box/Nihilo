//! `nihilo fab` and `nihilo deploy` for a machine: its devices, and what makes one of them.

use crate::check::checked_machine;
use crate::deploy::{compared, verified};
use crate::fab::Fab;
use crate::known::{Known, bodies, shown_by};
use crate::package::{DIR, MANIFEST, Package, Source, changed, files_below, sha256, source_state};
use crate::pieces::{self, Placed};
use crate::sim::{How, Moved, Seen, together};
use crate::stages::{Taken, currents_of, laid_out, sound};
use crate::verdict::{self, Boards};
use crate::view::IN_PACKAGE;
use crate::view::machine::page;
use crate::wiring::{self, Side};
use crate::words::Words;
use crate::{Context, Done, Outcome, beds, cables, frame, labels, prints, record, solids};
use nihilo_fab::{Bought, Job, MachineCost, machine_cost};
use nihilo_ir::machine::{Cable, Machine, MachineScenario, StopId, Wire};
use nihilo_ir::*;
use nihilo_lang::{BOARD_FILE, COPPER_FILE, CompiledMachine, MANIFEST_FILE, MachineProject, Project, Used, read_file};
use nihilo_mech::enclosure;
use nihilo_motion::machine::{Moving, rotor};
use nihilo_native::{build_firmware, final_word};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Where a part goes that is on no board.
const CABLES: &str = "cables";

pub fn fab(options: &Fab, project: &MachineProject, ctx: &mut Context) -> Done {
    // Before anything that takes minutes.
    let words = options.words.as_ref().map(|w| Words::read(&ctx.dir, w)).transpose()?;
    let words = words.as_ref();
    let english = Words::english();
    // The table is of the machine; its devices have packages of their own.
    let mut options = options.clone();
    options.words = None;
    let options = &options;
    let (c, mut diags) = checked_machine(project, false, ctx.progress)?;
    diags.0.retain(|x| x.severity > Severity::Note);
    let mut out = Outcome { diags, sources: c.sources.clone(), ..Outcome::default() };
    let doubts = doubts(&out.diags);
    let Some(m) = c.machine.as_ref().filter(|_| !out.diags.has_errors()) else {
        out.text = "nothing is built from a machine with errors\n".into();
        return Ok(out);
    };
    let frame = c.bodies.as_ref().map(|b| {
        let (f, wrong) = frame::made(b, Some(m));
        out.diags.extend(Diags(wrong.0.into_iter().chain(f.compared(m).0).filter(|x| x.severity > Severity::Note).collect()));
        f
    });
    out.diags.extend(Diags(crate::hits::ranges(m, c.bodies.as_ref()).0.0.into_iter().filter(|x| x.severity > Severity::Note).collect()));
    let whole = frame.as_ref().map(|f| f.step(m)).transpose()?.flatten();
    // What is manufactured is the state in which the command began.
    let source = state(project, &c)?;
    // All of them, so that everything that is wrong is known after one run.
    let mut complete = true;
    // It takes seconds where a package takes minutes.
    let pressed: BTreeSet<StopId> = m.scenarios.iter().flat_map(|sc| m.presses(sc)).map(|(stop, ..)| stop).collect();
    // Every button once: what is said of it is seen as well.
    let more: Vec<MachineScenario> = (0..m.stops.len()).filter(|s| !pressed.contains(s)).filter_map(|s| m.pressing(s)).collect();
    let scenarios: Vec<&MachineScenario> = m.scenarios.iter().chain(&more).filter(|_| !options.draft).collect();
    let mut played: Vec<Simulated> = Vec::new();
    let mut shown = None;
    let mut stops = Vec::new();
    if !options.draft {
        let ran = match together(&project.root, &c, m, &scenarios, Seen::Told, How { fidelity: None, loads: true, whole: false }, ctx)? {
            Ok(ran) => ran,
            Err(diags) => {
                out.diags.extend(diags);
                return Ok(out);
            }
        };
        for (r, more) in ran.runs.iter().zip(&ran.more) {
            complete &= r.passed;
            let verdict = match (r.passed, more.open.is_empty()) {
                (false, _) => "FAILED",
                (true, true) => "passed",
                (true, false) => "NOT JUDGED",
            };
            let _ = writeln!(out.text, "{:12} {verdict}", r.scenario);
            played.push((r.scenario.clone(), more.clone()));
        }
        complete &= ran.runs.len() == scenarios.len();
        out.text += &ran.dressed.told();
        out.diags.extend(ran.diags.clone());
        shown = Some(ran);
        if !m.stops.is_empty() {
            let found;
            (stops, found) = match crate::redteam::stops(&project.root, &c, m, ctx) {
                Ok(done) => done,
                Err(diags) => {
                    out.diags.extend(diags);
                    return Ok(out);
                }
            };
            complete &= !found.has_errors();
            stops.iter().for_each(|text| out.text.extend([text, "\n"]));
            out.diags.extend(found);
        }
    }
    for (design, used) in c.devices.iter().enumerate() {
        if is_bought(m, design, used) {
            continue;
        }
        complete &= device(options, used, ctx, &mut out)?;
        if ctx.cancelled() {
            return Ok(out);
        }
    }
    if options.draft {
        out.failed |= !complete;
        return Ok(out);
    }
    let boards = Boards::all(&c, m);
    out.text += "what was judged of each board alone, and counts here:\n";
    boards.iter().for_each(|b| out.text.extend(["  ", &b.line(), "\n"]));
    let now = state(project, &c)?;
    // The boards of its devices were finished meanwhile.
    let of_board = |f: &str| [BOARD_FILE, COPPER_FILE].iter().any(|own| f.ends_with(&format!("/{own}")));
    let touched: Vec<&str> = changed(&source, &now).into_iter().filter(|f| !of_board(f)).collect();
    if !touched.is_empty() {
        let text = format!("the source changed while the package was made: {}", touched.join(", "));
        out.diags.push(Diag::error("F040", text).help("run `nihilo fab` again, and leave the source alone until it is done"));
    }
    if !complete || out.diags.has_errors() {
        out.failed |= !complete;
        out.text +=
            "no package of the machine: its scenarios have to pass, its stops to stop, and each of its devices needs a package first\n";
        return Ok(out);
    }

    let mut p = Package::named(&m.name, &m.version, m.limits.quantity, &now);
    for (used, _) in c.devices.iter().zip(&boards).filter(|(_, b)| !b.bought) {
        copy(used, &mut p)?;
    }
    let images = programs(m, &c.devices, ctx)?;
    for image in &images {
        let what = match &image.units[..] {
            [unit] => format!("what is flashed into {}", m.units[*unit].name),
            all => format!("what is flashed into {} units", all.len()),
        };
        image.files.iter().for_each(|(name, bytes)| p.add(name, &what, bytes.clone()));
    }
    p.add("units.csv", "what stands where, and with which firmware", units(m, &images).into_bytes());
    p.add("cables.csv", "every wire of every cable, to cut and crimp", every_wire(m).into_bytes());
    let (mut cost, sides) = costs(options, m, &c.devices, ctx)?;
    cost.add(CABLES, cables::bought(m));
    for (name, bytes) in labels::files(m, &english, words) {
        p.add(&name, "a label for each unit: where it goes, what is set on it and what is plugged in", bytes);
    }
    for (name, bytes) in wiring::files(m, &sides, &english, words) {
        p.add(&name, "who is joined to whom, and the steps for boards and cables", bytes);
    }
    for (name, bytes) in record::files(m, &english, words) {
        p.add(&name, "an empty line for each unit, to be signed when it is tested and in its place", bytes);
    }
    if !m.cables.is_empty() {
        let kinds: String = cables::rows(m).into_iter().map(row).collect();
        p.add("cable-kinds.csv", "the cables that are alike, counted together", kinds.into_bytes());
    }
    p.add("purchase.csv", "all parts of all boards, once", cost.parts_csv().into_bytes());
    p.add("report/cost.json", "what all machines cost", serde_json::to_vec_pretty(&cost).unwrap_or_default());
    if !m.joints.is_empty() {
        // What nobody knows about a rotor stands in what `check` found.
        let (bodies, left) = Moving::new(m, |d| rotor(m, d)).0.alone(m);
        out.diags.extend(left);
        for (end, (xml, said)) in [("xml", nihilo_motion::mjcf::write(&bodies)), ("urdf", nihilo_motion::urdf::write(&bodies))] {
            let name = format!("motion/{}.{end}", m.name);
            out.diags.extend(Diags(said.0.into_iter().map(|d| d.about(&name)).collect()));
            p.add(&name, "links and joints, for programs that train and plan", xml.into_bytes());
        }
    }
    if let Some(f) = frame.as_ref().filter(|f| m.links.iter().any(|l| l.body.is_some()) || !f.beside(m).is_empty()) {
        for solid in &f.solids {
            for (name, bytes) in solids::files(solid)? {
                p.add(&format!("mechanics/{name}"), "one of the links' parts, to be made", bytes);
            }
        }
        for (name, bytes) in prints::files(&prints::all(&f.solids, &f.counts(m))?, beds::USUAL)? {
            p.add(&format!("mechanics/{name}"), "how the parts lie in the printer", bytes);
        }
        if let Some(step) = whole {
            p.add("mechanics/machine.step", "all solids at their places, the joints at 0", step.into_bytes());
        }
        for (name, bytes) in f.steps(m, &english, words) {
            p.add(&format!("mechanics/{name}"), "what to have at hand, and the order in which it goes together", bytes);
        }
    }
    p.add(
        "words.csv",
        "all that the pages for people say, to be translated: `nihilo fab --words`",
        words.unwrap_or(&english).csv().into_bytes(),
    );
    out.diags.extend(words.map(Words::missing).unwrap_or_default());
    p.add("order.md", "how to order and what is left to do", sheet(m, &cost, &images, &played, &doubts, &stops, &boards).into_bytes());
    p.add(
        "report/boards.json",
        "what was judged of each board alone, and from which package that is",
        serde_json::to_vec_pretty(&boards).unwrap_or_default(),
    );
    if let Some(ran) = &shown {
        // Behind the packages of its boards: it shows these as they were laid out and verified.
        match page(project, m, ran, &doubts, ctx)? {
            Ok(page) => p.add(IN_PACKAGE, "the machine in motion, for the person who decides", page.into_bytes()),
            Err(refused) => {
                out.diags.extend(refused.diags);
                return Ok(out);
            }
        }
    }
    let files = p.write_to(&project.root.join("build"))?;
    let _ = write!(
        out.text,
        "{} {}: {} devices, {} units\n{}\nbuild/fab: {} files; order.md says how to order, `nihilo deploy` checks it once more\nbuild/fab/report/view.html: the machine in motion\n",
        m.name,
        m.version,
        m.designs.len(),
        m.units.len(),
        total(&cost),
        files.len()
    );
    out.result = json!({ "machine": m.name, "files": files, "pieces": pieces(m), "cost": cost, "boards": boards });
    Ok(out)
}

/// What is flashed into one controller of these units.
struct Image {
    units: Vec<usize>,
    /// Below `firmware/`; the first is the one for a programmer.
    files: Vec<(String, Vec<u8>)>,
    /// It is the one of the package of the device.
    plain: bool,
}

/// The firmware of all units: those of one device that take the same bytes share a file.
fn programs(m: &Machine, devices: &[Used], ctx: &mut Context) -> Result<Vec<Image>, Diags> {
    type Files = Vec<(&'static str, Vec<u8>)>;
    // The controller, by its path where there are several, and what goes into it.
    type Built = Vec<(Option<String>, Files)>;
    // All that differs between two units of a device are their macros, so nothing is built twice.
    // The design, its macros, what is built, and the units that take it.
    type Kind<'a> = (usize, &'a BTreeMap<String, String>, Built, Vec<usize>);
    let mut kinds: Vec<Kind> = Vec::new();
    for (id, unit) in m.units.iter().enumerate() {
        if let Some(kind) = kinds.iter_mut().find(|k| (k.0, k.1) == (unit.design, &unit.defines)) {
            kind.3.push(id);
            continue;
        }
        (ctx.progress)(&format!("firmware of {}", unit.name));
        let design = m.device(id);
        let one = design.firmware.len() == 1;
        let built: Built = build_firmware(&devices[unit.design].project, &design)?
            .iter()
            .map(|f| ((!one).then(|| design.parts[f.chip].path.clone()), f.files()))
            .collect();
        // Macros that the program does not ask for change nothing in it.
        match kinds.iter_mut().find(|k| k.0 == unit.design && k.2 == built) {
            Some(kind) => kind.3.push(id),
            None => kinds.push((unit.design, &unit.defines, built, vec![id])),
        }
    }
    let mut taken = BTreeSet::new();
    let mut out = Vec::new();
    for (design, defines, built, units) in kinds {
        let plain = units.iter().any(|u| m.units[*u].defines.is_empty());
        let base = match &units[..] {
            [unit] => m.units[*unit].name.clone(),
            _ if plain => m.places[design].clone(),
            _ => format!("{}-{}", m.places[design], in_a_name(defines)),
        };
        // A unit may be called like a device.
        let name = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}-{n}"))).find(|n| !taken.contains(n)).unwrap_or(base);
        taken.insert(name.clone());
        for (chip, files) in built {
            let name = format!("firmware/{name}{}", chip.map(|c| format!("-{c}")).unwrap_or_default());
            let files = files.into_iter().map(|(end, bytes)| (format!("{name}.{end}"), bytes)).collect();
            out.push(Image { units: units.clone(), files, plain });
        }
    }
    Ok(out)
}

/// `NUMBER-7`, of what may hold anything.
fn in_a_name(defines: &BTreeMap<String, String>) -> String {
    let all = defines.iter().map(|(k, v)| format!("{k}-{v}")).collect::<Vec<_>>().join("-");
    all.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '.' { c } else { '-' }).take(40).collect()
}

/// Whether a device is nothing but what is bought: no pin of it has a net, nothing of it is soldered, drawn or programmed, no cable leads to
/// it, and its source promises nothing. Then there is nothing to make or to judge, and it goes on the list of what to buy.
pub fn is_bought(m: &Machine, design: usize, used: &Used) -> bool {
    let (d, c) = (&m.designs[design], &used.compiled);
    let loose = |(id, p): (PartId, &Part)| {
        let def = d.def(id);
        def.off_board && !def.is_virtual() && !d.is_bare(id) && p.pins.iter().all(Option::is_none)
    };
    let cabled = || m.cables.iter().flat_map(|c| [c.from.unit, c.to.unit]).any(|unit| m.units[unit].design == design);
    let drawn = d.enclosure.is_some() || !(c.solids.is_empty() && c.gears.is_empty() && c.assemblies.is_empty());
    let promised = !d.stated.is_empty() || d.safety.is_some() || d.stories().next().is_some();
    !d.parts.is_empty() && d.parts.iter().enumerate().all(loose) && d.firmware.is_empty() && !drawn && !promised && !cabled()
}

/// Whether a device has a package that belongs to its source. An earlier one is as good as a new
/// one: the same source makes the same.
fn device(options: &Fab, used: &Used, ctx: &mut Context, out: &mut Outcome) -> Result<bool, Diags> {
    // One of an earlier Nihilo does not say what nobody has judged.
    let whole = || verified(&used.project).is_ok_and(|(_, diags)| diags.0.is_empty()) && verdict::taken(&used.project).is_ok();
    let kept = !options.draft && options.usual() && whole();
    if kept {
        (ctx.progress)(&format!("{}: its package belongs to its source, and what it says of the board counts", used.place));
        return Ok(true);
    }
    let mut progress = |line: &str| (ctx.progress)(&format!("{}: {line}", used.place));
    let mut inner = Context { dir: used.project.root.clone(), progress: &mut progress, cancel: ctx.cancel.clone() };
    let made = options.run(&mut inner).unwrap_or_else(|diags| Outcome { refused: true, diags, ..Outcome::default() });
    let good = !made.refused && !made.failed && !made.diags.has_errors();
    let text = adopted(used, made, out);
    let _ = write!(out.text, "{}\n{text}\n", used.place);
    Ok(good)
}

/// Takes what was found out about a device into what is said of the machine, with the places as they are seen from there. Hands back its text.
pub fn adopted(used: &Used, made: Outcome, out: &mut Outcome) -> String {
    let there = |file: &str| used.project.root.join(file).exists();
    // What `check` said of it has been told already.
    let known = |d: &Diag| out.diags.0.iter().any(|x| x.code == d.code && x.message.ends_with(&d.message));
    let new: Vec<Diag> = made.diags.0.into_iter().filter(|d| !known(d)).collect();
    for mut d in new {
        match d.span.as_mut().filter(|s| there(&s.file)) {
            Some(s) => s.file = format!("{}/{}", used.place, s.file),
            None => d.message = format!("{}: {}", used.place, d.message),
        }
        out.diags.push(d);
    }
    let own = made.sources.into_iter().filter(|(file, _)| there(file));
    out.sources.extend(own.map(|(file, text)| (format!("{}/{file}", used.place), text)));
    made.text
}

/// The source of the machine and of all its devices, by path below its directory.
fn state(p: &MachineProject, c: &CompiledMachine) -> Result<Source, Diags> {
    let mut out = own_state(p)?;
    for i in &c.inner {
        out.extend(own_state(&i.project)?.into_iter().map(|(file, hash)| (format!("{}/{file}", i.place), hash)));
    }
    for used in &c.devices {
        let own = source_state(&used.project)?;
        out.extend(own.into_iter().map(|(file, hash)| (format!("{}/{file}", used.place), hash)));
    }
    Ok(out)
}

/// Of a machine without its devices.
fn own_state(p: &MachineProject) -> Result<Source, Diags> {
    let mut out = Source::new();
    for name in [MANIFEST_FILE, &p.manifest.hardware] {
        let bytes = read_file(&p.root.join(name)).map_err(|e| Diag::error("T001", format!("cannot read {name}: {e}")))?;
        out.insert(name.into(), sha256(&bytes));
    }
    let arranged = crate::arranged::file(&p.root);
    // Its own packages may hold the solids.
    for name in files_below(&p.root, vec!["packages".into()])?.into_iter().chain(arranged) {
        let bytes = read_file(&p.root.join(&name)).map_err(|e| Diag::error("T001", format!("cannot read {name}: {e}")))?;
        out.insert(name, sha256(&bytes));
    }
    Ok(out)
}

/// The package of a device, whole, so that it can be ordered from there.
fn copy(used: &Used, p: &mut Package) -> Result<(), Diags> {
    let dir = used.project.build_dir().join(DIR);
    let (manifest, wrong) = verified(&used.project)?;
    if wrong.has_errors() {
        return Err(used.told(&wrong));
    }
    let all = manifest.files.iter().map(|f| (f.path.as_str(), f.what.as_str()));
    for (name, what) in all.chain([(MANIFEST, "its files and their hashes")]) {
        let bytes =
            std::fs::read(dir.join(name)).map_err(|e| Diag::error("T001", format!("cannot read {}/build/fab/{name}: {e}", used.place)))?;
        p.add(&format!("devices/{}/{name}", used.place), what, bytes);
    }
    Ok(())
}

/// How many of each device all machines take.
fn pieces(m: &Machine) -> Vec<serde_json::Value> {
    let all = m.places.iter().enumerate();
    all.map(|(i, place)| json!({ "device": place, "each": each(m, i), "all": each(m, i).saturating_mul(m.limits.quantity) })).collect()
}

fn each(m: &Machine, design: usize) -> u32 {
    m.units.iter().filter(|u| u.design == design).count() as u32
}

/// One line of a table for spreadsheets.
fn row<S: AsRef<str>>(cells: impl IntoIterator<Item = S>) -> String {
    let cell = |c: S| {
        let c = c.as_ref();
        if c.contains([',', '"', '\n']) { format!("\"{}\"", c.replace('"', "\"\"")) } else { c.into() }
    };
    cells.into_iter().map(cell).collect::<Vec<_>>().join(",") + "\n"
}

/// Micrometres and square micrometres are finer than anybody cuts.
fn short(v: f64) -> String {
    ((v * 1e3).round() / 1e3 + 0.0).to_string()
}

fn macros(m: &Machine, unit: usize) -> String {
    m.units[unit].defines.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ")
}

fn units(m: &Machine, images: &[Image]) -> String {
    let settings: Vec<_> = (0..m.designs.len()).map(|d| labels::settings(m, d)).collect();
    let called = |design: usize, (part, x): &(PartId, &StimulusDef)| format!("{}.{}", m.designs[design].parts[*part].path, x.name);
    let mut set: Vec<String> = Vec::new();
    for (design, all) in settings.iter().enumerate() {
        for name in all.iter().map(|x| called(design, x)) {
            if !set.contains(&name) {
                set.push(name);
            }
        }
    }
    let mut out = row(["Unit", "Device", "On", "x mm", "y mm", "z mm", "Turned w", "x", "y", "z", "Firmware", "Macros"]
        .map(String::from)
        .into_iter()
        .chain(set.iter().map(|x| format!("Set {x}"))));
    for (id, u) in m.units.iter().enumerate() {
        let on = u.mount.as_ref().map(|(link, _)| m.links[*link].name.clone()).unwrap_or_default();
        let at = u.mount.as_ref().map_or([const { String::new() }; 7], |(_, p)| {
            let [x, y, z] = p.at_mm;
            let [a, b, c, d] = p.quat;
            [x, y, z, a, b, c, d].map(short)
        });
        let own: Vec<&str> = images.iter().filter(|x| x.units.contains(&id)).filter_map(|x| Some(x.files.first()?.0.as_str())).collect();
        let of = |name: &String| {
            let x = settings[u.design].iter().find(|x| called(u.design, x) == *name);
            x.map(|(part, x)| labels::value(u, *part, x)).unwrap_or_default()
        };
        let cells = [u.name.clone(), m.places[u.design].clone(), on].into_iter().chain(at).chain([own.join(" "), macros(m, id)]);
        let cells = cells.chain(set.iter().map(of));
        out += &row(cells);
    }
    out
}

/// `P1 CANH`: the contact, what the source calls it, and the words on the board: `J1 BUS CANH`.
fn end(m: &Machine, unit: usize, PinRef { part, pin }: PinRef) -> [String; 4] {
    let d = m.design(unit);
    let net = d.parts[part].pins[pin].map(|n| d.nets[n].name.clone()).unwrap_or_default();
    let near = |of: Option<usize>| {
        let here = move |t: &&BoardText| t.place == TextPlace::Near { part, pin: of };
        d.board.texts.iter().filter(here).map(|t| t.text.as_str())
    };
    let words: Vec<&str> = [d.parts[part].refdes.as_str()].into_iter().chain(near(None)).chain(near(Some(pin))).collect();
    [m.part_name(unit, part), d.def(part).pins[pin].name.clone(), net, words.join(" ")]
}

fn every_wire(m: &Machine) -> String {
    let mut out = row([
        "Cable",
        "Pieces",
        "Length mm",
        "Copper mm2",
        "From",
        "Contact",
        "Net",
        "Printed there",
        "Connector there",
        "To",
        "Contact",
        "Net",
        "Printed there",
        "Connector there",
        "Over",
    ]);
    let plug = |unit: usize, part: PartId| {
        let d = m.design(unit);
        if d.def(part).takes_wires() {
            return "none: soldered".to_string();
        }
        let p = &d.parts[part];
        format!("{} {}", p.source.maker, p.source.mpn).trim().to_string()
    };
    let one = |c: &Cable, w: &Wire| {
        let over: Vec<&str> = c.over.iter().map(|j| m.joints[*j].name.as_str()).collect();
        let head = [c.name.clone(), m.limits.quantity.to_string(), short(c.length_mm), short(w.section_mm2)];
        let from = end(m, c.from.unit, w.from).into_iter().chain([plug(c.from.unit, w.from.part)]);
        let to = end(m, c.to.unit, w.to).into_iter().chain([plug(c.to.unit, w.to.part), over.join(" ")]);
        row(head.into_iter().chain(from).chain(to))
    };
    m.cables.iter().flat_map(|c| c.wires.iter().map(move |w| (c, w))).for_each(|(c, w)| out += &one(c, w));
    out
}

/// What all machines cost: each kind of board is an order of its own, what a person buys is bought once.
fn costs(options: &Fab, m: &Machine, devices: &[Used], ctx: &mut Context) -> Result<(MachineCost, Vec<Vec<Side>>), Diags> {
    let mut boards = Vec::new();
    let mut bought = Vec::new();
    for (i, used) in devices.iter().enumerate() {
        let Some(d) = &used.compiled.design else {
            return Err(Diag::error("E010", format!("{} has errors", used.place)).into());
        };
        if is_bought(m, i, used) {
            let all = |l: BomLine| Bought { description: l.description, source: l.source, count: f64::from(l.count * each(m, i)) };
            bought.push((&used.place, d.bom(1).into_iter().map(all).collect()));
            continue;
        }
        // Its scenarios have run for its package and are kept: they say what the board was made for.
        let mut progress = |line: &str| (ctx.progress)(&format!("{}: {line}", used.place));
        let mut inner = Context { dir: used.project.root.clone(), progress: &mut progress, cancel: ctx.cancel.clone() };
        let shown = match currents_of(&used.project) {
            Some(shown) => shown,
            None => {
                let mut k = Known::default();
                if let Ok(s) = sound(&inner)? {
                    k.simulate(&s, final_word(&s.design), &mut inner.watch());
                }
                shown_by(d, &k.runs)
            }
        };
        let l = laid_out(&used.project, d, &shown, &options.layout(), &Taken::default(), &mut inner.watch())?;
        let (solids, _) = solids::made(&used.compiled.solids, &used.project);
        let case = enclosure(d, &l)?;
        let there = Placed { design: d, layout: &l, enclosure: case.as_ref() };
        let (together, _) = pieces::assembled(&used.compiled.assemblies, &solids, Some(d), Some(there));
        let plastic = bodies(case.as_ref(), &solids, &together);
        boards.push((i, used, d, l, plastic));
    }
    let jobs = boards.iter().map(|(i, used, d, l, plastic)| Job { name: &used.place, d, l, bodies: plastic.clone(), each: each(m, *i) });
    let mut cost = machine_cost(&jobs.collect::<Vec<_>>(), m.limits.quantity);
    for (place, all) in bought {
        cost.add(place, all);
    }
    // By the number of the device; what is only bought has no board and so no side.
    let mut sides: Vec<Vec<Side>> = devices.iter().map(|_| Vec::new()).collect();
    for (i, _, d, l, _) in &boards {
        sides[*i] = wiring::sides(m, *i, d, l);
    }
    Ok((cost, sides))
}

/// What to order, and what it costs.
fn bill(m: &Machine, c: &MachineCost) -> String {
    let mut s = String::from(
        "Each device has a package of its own that says how it is ordered. Its files count for the quantity in\n\
         its own source; what these machines take stands here.\n\n\
         | Device | In one machine | Needed | Boards to order | Of these with parts | Boards, work and plastic | Parts the factory fits | How |\n\
         |---|---|---|---|---|---|---|---|\n",
    );
    for o in &c.orders {
        let each = o.needed / c.quantity;
        let fitted = o.service.map_or("none".to_string(), |service| format!("{}, {service}", o.assembled));
        let _ = writeln!(
            s,
            "| {0} | {each} | {1} | {2} | {fitted} | {3:.2} USD | {4:.2} USD | `devices/{0}/order.md` |",
            o.name, o.needed, o.boards, o.work_usd, o.parts_usd
        );
    }
    let yours: Vec<_> = c.parts.iter().filter(|p| !p.by_assembler).collect();
    let _ = writeln!(
        s,
        "\n`purchase.csv` lists every part once for all boards and what the cables take, who fits it, how many to buy and what that costs. {}",
        match yours.len() {
            0 => "There is nothing in it that you have to buy yourself.".to_string(),
            n => format!("{n} of them you buy and fit yourself: {:.2} USD.", yours.iter().filter_map(|p| p.usd).sum::<f64>()),
        }
    );
    let _ = writeln!(s, "\n**{}.**", total(c));
    let without: Vec<String> = c.without_price().map(|p| p.description.clone()).collect();
    if !without.is_empty() {
        let _ = writeln!(s, "\nThat sum lacks parts without a price in their package: {}.", without.join(", "));
    }
    let unknown = cables::unknown(m);
    if !unknown.is_empty() {
        let _ = writeln!(s, "\nIt lacks as well what plugs into {}: their packages name no plug.", unknown.join(", "));
    }
    s += "\nNot in that sum: the links and what joins them";
    s + ", shipping, customs and taxes.\n"
}

fn total(c: &MachineCost) -> String {
    let what = if c.quantity == 1 { "one machine".to_string() } else { format!("{} machines", c.quantity) };
    let cables = if c.parts.iter().any(|p| p.on.iter().any(|(on, _)| on == CABLES)) { " with what the cables take" } else { "" };
    format!("The devices of {what} cost {:.2} USD{cables}, by prices of which the oldest is of {}", c.usd, c.as_of)
}

/// The name of a scenario, and what its run has to tell.
type Simulated = (String, Moved);

/// What is said of the stops of which nobody can tell whether they cut.
pub fn doubts(diags: &Diags) -> Vec<String> {
    diags.0.iter().filter(|d| ["J022", "J024"].contains(&d.code.as_str())).map(|d| d.message.clone()).collect()
}

/// `order.md`. `stops`: what firmware gone mad could not do.
fn sheet(
    m: &Machine,
    cost: &MachineCost,
    images: &[Image],
    played: &[Simulated],
    doubts: &[String],
    stops: &[String],
    boards: &[Boards],
) -> String {
    let n = m.limits.quantity;
    let mut s = format!("# {} {}\n\n", m.name, m.version);
    if !m.brief.is_empty() {
        let _ = writeln!(s, "{}\n", m.brief);
    }
    if !doubts.is_empty() {
        s += "**Nobody can tell whether a stop of this machine cuts.** Somebody who knows safety has to look at it before anybody stands beside it:\n\n";
        doubts.iter().for_each(|text| s.extend(["- ", text, "\n"]));
        s += "\n";
    }
    if !m.says.is_empty() {
        let _ = writeln!(s, "## {}\n", nihilo_fab::NOTES);
        m.says.iter().for_each(|text| s.extend(["- ", text, "\n"]));
        s += "\n";
    }
    let _ = writeln!(s, "For {n} machine{}.\n\n## 1. Order the boards\n", if n == 1 { "" } else { "s" });
    s += &bill(m, cost);

    s += "\n## 2. Make the cables\n\n";
    if m.cables.is_empty() {
        s += "This machine has none.\n";
    } else {
        s += &cables::table(m);
        s += "\nThe lengths are those of the source, without what is lost where they are cut. `cable-kinds.csv` says which cables are of a kind,\n\
              and `cables.csv` has a line for each wire of each: where it goes, and the connector that stands on the board there, or that it is soldered.\n";
    }

    s += "\n## 3. Flash each unit\n\n";
    if images.is_empty() {
        s += "No unit has firmware.\n";
    } else {
        s += "The jig of a device flashes the firmware of its package. After that each unit gets the file that stands here;\n\
              units in one line take the same.\n\n\
              | Unit | File | Macros of its own |\n|---|---|---|\n";
        for x in images {
            let Some((file, _)) = x.files.first() else { continue };
            let names: Vec<&str> = x.units.iter().map(|u| m.units[*u].name.as_str()).collect();
            let who = if let [one] = names[..] { one.to_string() } else { format!("{} units: {}", names.len(), names.join(", ")) };
            let mut own: Vec<String> = Vec::new();
            for text in x.units.iter().map(|u| macros(m, *u)) {
                if !own.contains(&text) {
                    own.push(text);
                }
            }
            let own = if x.plain { "none: the same file as in its package".to_string() } else { own.join(" or ") };
            let _ = writeln!(s, "| {who} | `{file}` | {own} |");
        }
    }

    let drawn = m.links.iter().any(|l| l.body.is_some());
    s += "\n## 4. Put it together\n\n";
    for l in &m.links {
        let _ = writeln!(s, "- `{}`, {} g by the source", l.name, short(l.mass_kg * 1e3));
    }
    for j in &m.joints {
        let _ = writeln!(s, "- `{}` joins `{}` to `{}`", j.name, m.links[j.child].name, m.links[j.parent].name);
    }
    if drawn {
        s += "\n`mechanics/machine.md` lists what to make and to buy for them, and the steps. Where there is a \
              `mechanics/machine.step`, it shows them at their places.\n";
    }
    s += "\n`units.csv` says on which link each unit stands, and where.\n";
    if labels::wanted(m) {
        s += "`labels.html` has a label for each, to be printed on A4 and cut: from outside two units of one device look alike.\n\
              `wiring.html` shows who is joined to whom, and has the steps for boards and cables.\n\
              `record.html` is an empty table with a line for each unit, to be printed for each machine and signed.\n";
    }
    for design in 0..m.designs.len() {
        let d = &m.designs[design];
        let units: Vec<_> = m.units.iter().filter(|u| u.design == design).collect();
        for (part, x) in labels::settings(m, design) {
            let what = format!("`{}` ({})", d.parts[part].path, d.parts[part].refdes);
            let _ = match &units[..] {
                [u] => writeln!(s, "- on `{}` set {what}: {} {} ({})", u.name, x.name, labels::value(u, part, x), x.brief),
                _ => {
                    let each: Vec<String> = units.iter().map(|u| format!("`{}` {}", u.name, labels::value(u, part, x))).collect();
                    writeln!(s, "- on each `{}` set {what}, {} ({}): {}", m.places[design], x.name, x.brief, each.join(", "))
                }
            };
        }
    }

    s += &verdict::boards(m, boards);

    if !played.is_empty() {
        s += "\n## What was simulated\n\nAll units together with their own firmware, their cables and what their motors move:\n\n";
        for (name, more) in played {
            let _ = writeln!(s, "- `{name}`{}", if more.open.is_empty() { " passed" } else { ", of which nobody judged:" });
            more.open.iter().for_each(|text| s.extend(["  - `", text, "`\n"]));
            more.cut.iter().for_each(|(_, text)| s.extend(["  - ", text, "\n"]));
        }
        let small: Vec<String> = played.iter().filter(|(_, more)| more.small).map(|(name, _)| format!("`{name}`")).collect();
        if !small.is_empty() {
            let _ = writeln!(
                s,
                "\nIn {} every board was in its small form, which had been compared with the board in full in all its own scenarios. There it was judged\n\
                 what the boards say to each other and show, not what flows in single parts, how warm they get and how far two grounds are apart.",
                small.join(", ")
            );
        }
    }

    if !stops.is_empty() {
        s += "\n## The stops\n\nEach was pressed in the simulation while firmware gone mad moved all pins of all controllers:\n\n";
        stops.iter().for_each(|text| s.extend(["- ", text, "\n"]));
    }

    s += "\n## What nobody has verified\n\n";
    s += match played.is_empty() {
        true => {
            "- Every device was simulated and attacked alone. The machine has no scenario, so together they were\n  checked (`nihilo check`), not run.\n"
        }
        false => "- Every device was attacked alone. Together they were only simulated as above.\n",
    };
    let bought: Vec<&str> = boards.iter().filter(|b| b.bought).map(|b| b.device.as_str()).collect();
    if !bought.is_empty() {
        let _ = writeln!(s, "- Nothing was simulated or attacked of what is only bought: {}.", bought.join(", "));
    }
    if played.is_empty() && m.units.iter().any(|u| !u.defines.is_empty()) {
        s += "- Firmware with macros of its own was compiled, not simulated.\n";
    }
    if !drawn {
        s += "- The links are bodies with a mass. No drawing of them is in this package.\n";
    }
    s
}

/// The page of a package that belongs to the present source.
pub fn packaged_page(project: &MachineProject) -> Result<Option<Vec<u8>>, Diags> {
    let c = crate::weighed::compile_machine(project);
    let build = project.root.join("build");
    // Without a package there is none of its pages, and `compared` says why.
    let good = compared(&build, || state(project, &c)).is_ok_and(|(_, diags)| diags.0.is_empty());
    let read = |_| {
        std::fs::read(build.join(DIR).join(IN_PACKAGE)).map_err(|e| Diag::error("T001", format!("cannot read {IN_PACKAGE}: {e}")).into())
    };
    good.then_some(()).map(read).transpose()
}

pub fn deploy(project: &MachineProject) -> Done {
    let c = crate::weighed::compile_machine(project);
    let (m, mut diags) = compared(&project.root.join("build"), || state(project, &c))?;
    let stale = |p: &Project, u: &Used| p.lock != u.compiled.lock;
    for used in c.devices.iter().filter(|u| stale(&u.project, u)) {
        let text = format!("the packages of parts of {} are not those in its nihilo.lock", used.place);
        diags.push(Diag::error("F040", text).help("run `nihilo fab` again, so that what is ordered is what was verified"));
    }
    if diags.has_errors() {
        return Ok(Outcome { diags, text: "not ready to be ordered\n".into(), ..Outcome::default() });
    }
    let text = format!(
        "{} {}, {} machine{}\n{} files in build/fab are as they were made, and the source has not changed since\n\n\
         Nothing has been ordered. This costs money, so a person decides: read build/fab/order.md.\n",
        m.device,
        m.version,
        m.quantity,
        if m.quantity == 1 { "" } else { "s" },
        m.files.len()
    );
    let result = json!({
        "machine": m.device, "version": m.version, "quantity": m.quantity, "package": "build/fab",
        "manifest_sha256": sha256(&std::fs::read(project.root.join("build").join(DIR).join(MANIFEST)).unwrap_or_default()),
        "state": "waiting for a person",
    });
    Ok(Outcome { diags, text, result, ..Outcome::default() })
}
