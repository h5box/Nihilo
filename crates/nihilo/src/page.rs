//! The page of plan/view.md: one face for a device and for a machine. It is made of blocks, each of which can be exchanged while the
//! page is open:
//!
//! | | |
//! |---|---|
//! | `about` | name, sentence, kind |
//! | `words` | the names of the source in another language |
//! | `scene` | links, their shapes, boards and the models of these: millimetres in shapes, metres in poses |
//! | `what` | the description of what there is, out of which the panel is made, see [`what_device`] |
//! | `own` | what moves in the page: its `kind`, which is `own` for a simulation and `pose` for joints that only stand somewhere, `can`, what it hears, and `setup`, which only it understands |
//! | `found` | what is wrong with the source |
//! | `report` | what the stages have found out about each board of the scene, or null |
//!
//! The module of the simulation is no block of the data, for it is megabytes: `module` with its `blank`.

use crate::bundle::{File, bundle};
use crate::demo::{self, How, Knob, Setup, hashed, without_blank};
use crate::known::Known;
use crate::small;
use crate::stages::{Sound, building, running};
use crate::view::{self, escaped, fill};
use crate::watch::page as machine_page;
use crate::words::{Table, Words};
use crate::{Context, Done, Outcome};
use nihilo_fab::LayoutOptions;
use nihilo_ir::machine::{JointKind, Machine, Unit};
use nihilo_ir::*;
use nihilo_lang::{Found, MachineProject};
use nihilo_motion::model::{Shape, Solid};
use nihilo_motion::space::Pose;
use nihilo_native::{Image, build_firmware, page};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const HTML: &str = include_str!("../page/page.html");
const STYLE: &str = include_str!("../page/style.css");
/// The modules of the page by their place in the repository below `crates/nihilo`. Some of them still belong to the pages before this
/// one, which have no modules: what they give is said here.
const FILES: &[File] = &[
    ("page/main.js", include_str!("../page/main.js")),
    ("page/store.js", include_str!("../page/store.js")),
    ("page/sources.js", include_str!("../page/sources.js")),
    ("page/poses.js", include_str!("../page/poses.js")),
    ("page/texts.js", include_str!("../page/texts.js")),
    ("page/names.js", include_str!("../page/names.js")),
    ("page/pieces.js", include_str!("../page/pieces.js")),
    ("page/stage.js", include_str!("../page/stage.js")),
    ("page/scene.js", include_str!("../page/scene.js")),
    ("page/curves.js", include_str!("../page/curves.js")),
    ("page/follow.js", include_str!("../page/follow.js")),
    ("page/panels/run.js", include_str!("../page/panels/run.js")),
    ("page/panels/plots.js", include_str!("../page/panels/plots.js")),
    ("page/panels/explode.js", include_str!("../page/panels/explode.js")),
    ("page/panels/parts.js", include_str!("../page/panels/parts.js")),
    ("page/panels/board.js", include_str!("../page/panels/board.js")),
    ("page/panels/heat.js", include_str!("../page/panels/heat.js")),
    ("page/panels/checks.js", include_str!("../page/panels/checks.js")),
    ("page/sheet.js", include_str!("../page/sheet.js")),
    ("page/report-texts.js", include_str!("../page/report-texts.js")),
    ("page/kit/core.js", include_str!("../page/kit/core.js")),
    ("page/kit/widgets.js", include_str!("../page/kit/widgets.js")),
    ("page/kit/words.js", include_str!("../page/kit/words.js")),
    ("page/kit/numbers.js", include_str!("../page/kit/numbers.js")),
    ("page/kit/style.js", include_str!("../page/kit/style.js")),
    ("page/kit/pack.js", include_str!("../page/kit/pack.js")),
    (
        "view/bodies.js",
        concat!(
            "import { Numbers, once, unpack } from \"../page/kit/pack.js\";\n",
            include_str!("../view/bodies.js"),
            "\nexport { BYTES, build, channels, faced, linear, mix, smooth, v3 };\n"
        ),
    ),
    ("solids.js", concat!(include_str!("../../nihilo-motion/page/solids.js"), "\nexport { filmMath, filmSolid };\n")),
    ("demo/sound.js", concat!(include_str!("../demo/sound.js"), "\nexport { Sound };\n")),
];
/// Where a page may look for the program that serves it: on this computer alone. Whoever serves it to others takes another one.
pub(crate) const LINK: &str = "ws://127.0.0.1:* ws://localhost:* http://127.0.0.1:* http://localhost:*";
/// What runs beside the page: the simulation, its face, and what keeps it at the pace of the clock.
const DEVICE: &str = concat!(include_str!("../demo/simulator.js"), include_str!("../page/device.js"), include_str!("../page/host.js"));
const MACHINE: &str = concat!(include_str!("../watch/engine.js"), include_str!("../page/machine.js"), include_str!("../page/host.js"));
const FILE: &str = "page.html";

/// Everything that is on a page.
pub(crate) struct Page {
    pub name: String,
    /// The blocks, see above.
    pub data: Value,
    pub worker: &'static str,
    /// The module of the simulation; empty where there is none.
    pub wasm: Vec<u8>,
}

pub fn run(words: Option<&Table>, ctx: &mut Context) -> Done {
    let words = words.map_or(Ok(Words::english()), |w| Words::read(&ctx.dir, w))?;
    let (root, page, mut out) = match Found::load(&ctx.dir)? {
        Found::Machine(m) => match machine(&m, &words, ctx)? {
            Ok((page, out)) => (m.root.clone(), page, out),
            Err(out) => return Ok(out),
        },
        Found::Device(p) => match device(&words, ctx)? {
            Ok((page, out)) => (p.root.clone(), page, out),
            Err(out) => return Ok(out),
        },
    };
    let html = document(&page, LINK);
    let (dir, file) = (root.join("build"), root.join("build").join(FILE));
    let failed = |e| Diag::error("T001", format!("cannot write {}: {e}", file.display()));
    std::fs::create_dir_all(&dir).map_err(failed)?;
    nihilo_lang::replace_file(&file, html.as_bytes()).map_err(failed)?;
    nihilo_lang::replace_file(&dir.join("words.csv"), words.csv().as_bytes()).map_err(failed)?;
    out.diags.extend(words.missing());
    let size = html.len() as f64 / 1e6;
    out.text = format!("build/{FILE}: open it in a browser; it is one file of {size:.1} MB and fetches nothing\n");
    out.result = json!({ "page": format!("build/{FILE}"), "bytes": html.len(), "what": page.data["what"] });
    Ok(out)
}

/// The page as one file that needs nothing else. `link`: where it may look for the program that serves it, usually [`LINK`].
pub(crate) fn document(p: &Page, link: &str) -> String {
    let script = bundle(FILES, "page/main.js");
    let (kept, blank) = without_blank(&p.wasm);
    // Nothing is fetched. `unsafe-eval` would be more than WebAssembly needs. The worker is a piece of this page.
    let policy = format!(
        "default-src 'none'; img-src data: blob:; style-src {}; script-src {} 'wasm-unsafe-eval' blob:; worker-src blob:; connect-src {link}; base-uri 'none'; form-action 'none'",
        hashed(STYLE),
        hashed(&script)
    );
    // Inside a script element only `<` could end it.
    let safe = |text: String| text.replace('<', "\\u003c");
    fill(HTML, |name| match name {
        "policy" => policy.clone(),
        "title" => escaped(&p.name),
        "style" => STYLE.into(),
        "data" => safe(p.data.to_string()),
        "worker" => safe(json!(p.worker).to_string()),
        "licence" => page::LICENCE.replace('<', "&lt;"),
        "module" => base64::encode(&kept),
        "blank" => blank.iter().map(|(at, length)| format!("{at} {length}")).collect::<Vec<_>>().join(" "),
        "script" => script.clone(),
        _ => String::new(),
    })
}

fn spoken(words: &Words, said: &[String]) -> Value {
    let table: BTreeMap<&String, String> = said.iter().map(|s| (s, words.say(s))).filter(|(a, b)| *a != b).collect();
    json!({ "lang": words.lang, "table": table })
}

// ---------------------------------------------------------------- a device

pub(crate) fn device(words: &Words, ctx: &mut Context) -> Result<Result<(Page, Outcome), Outcome>, Diags> {
    let mut s = match running(ctx)? {
        Ok(s) => s,
        Err(outcome) => return Ok(Err(outcome)),
    };
    let mut found = Diags::default();
    let moves = match compiled(&s, ctx) {
        Ok((wasm, image)) => Some((wasm, small::tried(&s, &image, ctx)?)),
        Err(e) if e.0.iter().any(|d| d.code == "T011") => return Err(e),
        // One can look at a device whose firmware does not run yet.
        Err(e) => {
            found.extend(Diags(e.0.into_iter().map(|d| Diag { severity: Severity::Warning, ..d }).collect()));
            None
        }
    };
    let mut k = Known::new(&s.design);
    k.simulate(&s, Fidelity::Fast, &mut ctx.watch());
    k.lay_out(&s, &LayoutOptions::default(), &mut ctx.watch());
    s.answered(&k.runs, k.physics.is_some());
    let Some(page) = of_device(words, &s, &k, true, moves.as_ref())? else { return Ok(Err(s.outcome(k.found))) };
    // What the board still lacks for the factory is no matter of the page.
    k.found.0.retain(Diag::is_error);
    for x in &mut k.found.0 {
        x.severity = Severity::Warning;
    }
    found.extend(k.found);
    Ok(Ok((page, s.outcome(found))))
}

/// The simulation of a device for its page, and the same small form for this computer.
pub(crate) fn compiled(s: &Sound, ctx: &mut Context) -> Result<(Vec<u8>, Image), Diags> {
    let (file, image) = building("compiling the device for a page", &mut ctx.watch(), || {
        let firmware = build_firmware(&s.project, &s.design)?;
        let small = nihilo_native::small::build(&s.project, &s.design, &firmware)?;
        Ok((page::build(&s.project, &s.design, &firmware)?, small))
    })?;
    let wasm = std::fs::read(&file).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", file.display())))?;
    Ok((wasm, image))
}

/// From as much as is known: nothing without a board, whose parts at least have to stand somewhere. `routed`: it has its tracks.
/// `moves`: its simulation, and what that has been tried with.
pub(crate) fn of_device(
    words: &Words,
    s: &Sound,
    k: &Known,
    routed: bool,
    moves: Option<&(Vec<u8>, small::Tried)>,
) -> Result<Option<Page>, Diag> {
    let (d, Some(layout)) = (&s.design, &k.layout) else { return Ok(None) };
    let setup = Setup::of(d, moves.map_or(&small::Tried::default(), |m| &m.1))?;
    let mut said = demo::sentences(d, &setup);
    // The parts and the modules on the first level of the tree.
    let named: BTreeSet<&str> = d.parts.iter().filter_map(|p| p.path.split('.').next()).collect();
    said.extend(named.into_iter().filter(|n| words.knows(n)).map(String::from));
    // Those of several devices are played by `sim` alone, and stand among what was verified.
    said.extend(d.scenarios.iter().filter(|x| x.nodes > 1).map(|x| x.name.clone()));
    let meters = meters(d);
    let mut model = json!(view::bodies(d, layout, k.enclosure.as_ref(), &k.around));
    model["routed"] = json!(routed);
    let own = moves
        .is_some()
        .then(|| json!({ "kind": "own", "can": ["begin", "set", "say", "run", "rate"], "setup": told_by_name(d, &setup, &meters) }));
    let data = json!({
        "about": { "kind": "device", "name": d.name, "brief": d.brief },
        "words": spoken(words, &said),
        "scene": {
            "links": [{ "name": d.name, "parent": null, "moves": "Not", "pose": Pose::NONE, "stands": Pose::NONE }],
            "shapes": [],
            "models": [model],
            "boards": [{ "link": 0, "parts": d.parts.len(), "model": 0 }],
        },
        "what": what_device(d, &setup, &meters),
        "own": own,
        "found": [],
        "report": [view::told(&k.scene(d, &s.remarks(&k.found), false))],
    });
    Ok(Some(Page { name: d.name.clone(), data, worker: DEVICE, wasm: moves.map(|m| m.0.clone()).unwrap_or_default() }))
}

/// Something that can be read while it runs.
struct Meter {
    id: String,
    /// Volts of this net, or the current through what this parameter belongs to.
    net: Option<NetId>,
    param: Option<usize>,
    /// A source counts what flows into it.
    minus: bool,
    main: bool,
    /// If it is of one.
    part: Option<PartId>,
}

/// The nets with a name, supplies first, then what sources give and what lamps take.
fn meters(d: &Design) -> Vec<Meter> {
    let supply = |n: &Net| (n.kind == NetKind::Power || n.volts.is_some()) && !n.name.contains('.');
    let mut nets: Vec<NetId> = (0..d.nets.len()).filter(|&n| d.nets[n].kind != NetKind::Ground && d.nets[n].pins.len() > 1).collect();
    nets.sort_by_key(|&n| (!supply(&d.nets[n]), n));
    let volts = |n: NetId| Meter {
        id: format!("volts {}", d.nets[n].name),
        net: Some(n),
        param: None,
        minus: false,
        main: supply(&d.nets[n]),
        part: None,
    };
    let mut out: Vec<Meter> = Vec::new();
    for (part, p) in d.parts.iter().enumerate() {
        for (i, e) in p.elements.iter().enumerate() {
            let source = matches!(e.kind, ElementKind::Supply | ElementKind::Battery);
            let lamp = e.kind == ElementKind::Diode && d.def(part).class == PartClass::Led;
            let Some(param) = page::param(d, part, i).filter(|_| source || lamp) else { continue };
            let id = if p.elements.len() == 1 { format!("current {}", p.path) } else { format!("current {}.{}", p.path, e.name) };
            // The first source of a part is the one that it is there for.
            let first = !p.elements[..i].iter().any(|o| o.kind == e.kind);
            out.push(Meter {
                id,
                net: None,
                param: Some(param),
                minus: source,
                main: source && first && !p.path.contains('.'),
                part: Some(part),
            });
        }
    }
    let mut all: Vec<Meter> = nets.into_iter().map(volts).collect();
    all.extend(out);
    all.sort_by_key(|m| !m.main);
    all
}

fn control(d: &Design, k: &Knob) -> String {
    format!("{}.{}", d.parts[k.part].path, k.name)
}

/// One name for each lamp of a part.
fn lamps(d: &Design, s: &Setup) -> Vec<String> {
    let of = |i: usize| s.lamps[..i].iter().filter(|l| l.part == s.lamps[i].part).count();
    let one = |i: usize| match of(i) {
        0 => d.parts[s.lamps[i].part].path.clone(),
        n => format!("{}#{}", d.parts[s.lamps[i].part].path, n + 1),
    };
    (0..s.lamps.len()).map(one).collect()
}

/// What [`Setup`] has by numbers, with the names of the description beside them.
fn told_by_name(d: &Design, s: &Setup, meters: &[Meter]) -> Value {
    let mut out = json!(s);
    let mut name = |list: &str, ids: Vec<String>| {
        for (x, id) in out[list].as_array_mut().into_iter().flatten().zip(ids) {
            x["id"] = json!(id);
        }
    };
    let path = |p: PartId| d.parts[p].path.clone();
    name("knobs", s.knobs.iter().map(|k| control(d, k)).collect());
    name("lamps", lamps(d, s));
    name("screens", s.screens.iter().map(|x| path(x.part)).collect());
    name("sounders", s.sounders.iter().map(|x| path(x.part)).collect());
    out["meters"] = meters.iter().map(|m| json!({ "net": m.net, "param": m.param, "minus": m.minus })).collect();
    out
}

/// The description of what there is, as plan/things.md has it: `things`, a flat list of whatever somebody can touch, see or measure, and
/// `scenarios`. Curves stand in the order of the numbers in each row. For a page alone there is `tree` besides: the parts and links, each
/// `at` bodies of the scene. What `of` names stands there, or is another thing.
fn what_device(d: &Design, s: &Setup, meters: &[Meter]) -> Value {
    let path = |p: PartId| d.parts[p].path.clone();
    let place = |part: PartId, at: (f64, f64, f64)| json!({ "board": 0, "part": part, "at": at });
    let controls = s.knobs.iter().map(|k| {
        let kind = match k.how {
            How::Press => "button",
            How::Plug => "plug",
            How::Switch => "switch",
            How::Slide => "slider",
        };
        thing(json!({
            "id": control(d, k), "kind": kind, "unit": unit(&k.unit), "share": (k.unit == "%").then_some(true), "range": [k.low, k.high], "value": k.now, "of": path(k.part),
            "tried": s.tried.is_some().then_some([k.tried.0, k.tried.1]), "about": k.brief, "main": k.main,
            "place": k.place.as_ref().map(|p| place(p.part, p.at)),
        }))
    });
    let curves = meters.iter().map(|m| {
        let unit = if m.net.is_some() { "V" } else { "A" };
        let of = m.net.map(|n| d.nets[n].name.clone()).or(m.part.map(path));
        thing(json!({ "id": m.id, "kind": "curve", "unit": unit, "of": of, "main": m.main }))
    });
    let ids = lamps(d, s);
    let lamp = s.lamps.iter().zip(&ids).map(|(l, id)| {
        thing(json!({ "id": id, "kind": "lamp", "of": path(l.part), "main": true, "place": place(l.part, l.at), "size": l.size, "colour": l.colour }))
    });
    let screen = s.screens.iter().map(|x| {
        thing(json!({ "id": path(x.part), "kind": "display", "of": path(x.part), "main": true, "place": place(x.part, x.at), "size": x.size }))
    });
    let sound = s.sounders.iter().map(|x| thing(json!({ "id": path(x.part), "kind": "sound", "of": path(x.part), "main": true })));
    let terminals = s
        .terminals
        .iter()
        .map(|t| thing(json!({ "id": path(t.part), "kind": "terminal", "of": path(t.part), "main": true, "words": t.words })));
    let does: BTreeSet<PartId> = s.knobs.iter().filter(|k| k.main).map(|k| k.part).collect();
    json!({
        "things": controls.chain(lamp).chain(screen).chain(sound).chain(terminals).chain(curves).collect::<Vec<_>>(),
        "scenarios": s.stories.iter().map(|x| json!({ "name": x.name, "seconds": x.seconds })).collect::<Vec<_>>(),
        "tree": parts(d, &does, 0, ""),
    })
}

/// What nobody knows is left out.
fn thing(mut all: Value) -> Value {
    all.as_object_mut().into_iter().for_each(|o| o.retain(|key, v| !(v.is_null() || (key == "main" && *v == json!(false)))));
    all
}

/// As a description says it; a share, which is marked as one, and a bare number have none.
fn unit(symbol: &str) -> Option<&str> {
    match symbol {
        "" | "%" => None,
        "C" => Some("degC"),
        other => Some(other),
    }
}

/// The parts, those of a module of the source below its name.
///
/// `does`: parts with which somebody does something. `board`: its number in the scene. `before`: stands before every name, `hub/`.
fn parts(d: &Design, does: &BTreeSet<PartId>, board: usize, before: &str) -> Vec<Value> {
    use PartClass::*;
    let one = |id: PartId, name: &str| {
        let (p, def) = (&d.parts[id], d.def(id));
        let nets: BTreeSet<&str> = p.pins.iter().flatten().map(|&n| d.nets[n].name.as_str()).collect();
        let small = matches!(def.class, Resistor | Capacitor | Inductor | Diode) || def.name == "TestPoint" || p.path.contains('.');
        json!({
            "id": format!("{before}{}", p.path), "name": name, "kind": def.name, "brief": def.brief, "refdes": p.refdes, "nets": nets,
            "value": p.value.map(|v| format_si(v.value, v.unit)), "minor": small && !does.contains(&id),
            "at": if def.on_board() { json!({ "board": board, "part": id }) } else { Value::Null },
        })
    };
    // Where a module has the name of a part, as the capacitors that belong to a chip, they are below that.
    let mut out: Vec<Value> = Vec::new();
    let mut place: BTreeMap<&str, usize> = BTreeMap::new();
    for (id, p) in d.parts.iter().enumerate() {
        let path = &p.path;
        let (group, rest) = path.split_once('.').map_or((path.as_str(), None), |(g, r)| (g, Some(r)));
        let i = *place.entry(group).or_insert_with(|| {
            out.push(json!({ "id": format!("{before}{group}"), "name": group, "kind": "", "children": [] }));
            out.len() - 1
        });
        match rest {
            Some(rest) => out[i]["children"].as_array_mut().into_iter().for_each(|all| all.push(one(id, rest))),
            None => {
                let children = out[i]["children"].take();
                out[i] = one(id, group);
                out[i]["children"] = children;
            }
        }
    }
    out
}

// ---------------------------------------------------------------- a machine

pub(crate) fn machine(project: &MachineProject, words: &Words, ctx: &mut Context) -> Result<Result<(Page, Outcome), Outcome>, Diags> {
    let cache = std::env::var_os("NIHILO_CACHE").map_or_else(|| project.root.join("build/cache"), PathBuf::from);
    let mut ready = match machine_page::ready(project, Path::new(&cache))? {
        Ok(ready) => ready,
        Err((diags, sources)) => return Ok(Err(Outcome { refused: true, diags, sources, ..Outcome::default() })),
    };
    let m = ready.c.machine.clone().expect("`ready` gives only what has a machine");
    let models = models(&ready, &m, ctx);
    let (boards, plain) = boards(&m, &ready, &models.0);
    ready.diags.extend(models.1);
    for (link, solid) in plain {
        ready.film.links[link].solids.push(solid);
    }
    let film = &ready.film;
    let with = |(l, stands): (&nihilo_motion::film::Shown, &Pose)| {
        let mut link = json!(l);
        link["stands"] = json!(stands);
        link
    };
    let links: Vec<Value> = film.links.iter().zip(&ready.stand).map(with).collect();
    let mut said = ready.names.clone();
    let more = m.units.iter().map(|u| u.name.clone()).chain(film.links.iter().map(|l| l.name.clone())).chain([m.brief.clone()]);
    said.extend(more.filter(|s| words.knows(s)).collect::<Vec<_>>());
    let what = what_machine(&m, &ready, &boards);
    let (own, worker, wasm) = match ready.moves.take() {
        Some((setup, wasm)) => {
            (json!({ "kind": "own", "can": ["begin", "joint", "stop", "hold", "run", "rate"], "setup": setup }), MACHINE, wasm)
        }
        // Its joints can be put anywhere, without any force: nothing computes them.
        None if m.joints.iter().any(|j| j.kind != JointKind::Fixed) => (json!({ "kind": "pose", "can": ["joint"] }), "", Vec::new()),
        None => (Value::Null, "", Vec::new()),
    };
    let used: Vec<&Value> = models.0.iter().flatten().collect();
    let data = json!({
        "about": { "kind": "machine", "name": m.name, "brief": m.brief },
        "words": spoken(words, &said),
        "scene": { "links": links, "shapes": film.shapes, "models": used, "boards": boards },
        "what": what,
        "own": own,
        "found": [],
        "report": boards.iter().map(|_| Value::Null).collect::<Vec<_>>(),
    });
    let out = Outcome { diags: ready.diags, sources: ready.c.sources.clone(), ..Outcome::default() };
    Ok(Ok((Page { name: m.name.clone(), data, worker, wasm }, out)))
}

/// The board of each design as it is laid out, and why some are missing. One that stands by itself has its case, one in a machine has
/// that among the bodies of its link.
fn models(ready: &machine_page::Ready, m: &Machine, ctx: &mut Context) -> (Vec<Option<Value>>, Diags) {
    let mut found = Diags::default();
    let mut one = |(i, used): (usize, &nihilo_lang::Used)| {
        let mut units = m.units.iter().filter(|u| u.design == i).peekable();
        units.peek()?;
        let alone = units.all(|u| u.mount.is_none());
        let mut progress = |line: &str| (ctx.progress)(&format!("{}: {line}", used.place));
        let mut inner = Context { dir: used.project.root.clone(), progress: &mut progress, cancel: ctx.cancel.clone() };
        let (mut k, mut routed) = (Known::default(), false);
        let s = running(&inner).ok()?.ok();
        if let Some(s) = &s {
            routed = k.glance(s, &LayoutOptions::default(), &mut inner.watch());
        }
        let Some((s, layout)) = s.as_ref().zip(k.layout.as_ref()) else {
            let text = format!("the board of {} could not be laid out: the page shows it as a plain plate", used.place);
            found.push(Diag::warning("E011", text).help(format!("`nihilo fab -C {}` says why", used.place)));
            return None;
        };
        let mut model = json!(view::bodies(&s.design, layout, k.enclosure.as_ref().filter(|_| alone), if alone { &k.around } else { &[] }));
        model["routed"] = json!(routed);
        Some(model)
    };
    let all = ready.c.devices.iter().enumerate().map(&mut one).collect();
    (all, found)
}

/// Where the boards are, and those of which nobody knows more than their size as plates on their links. `unit` is the index of the unit.
fn boards(m: &Machine, ready: &machine_page::Ready, models: &[Option<Value>]) -> (Vec<Value>, Vec<(usize, Solid)>) {
    let (mut out, mut plain) = (Vec::new(), Vec::new());
    for (i, u) in m.units.iter().enumerate() {
        let (d, there) = (&m.designs[u.design], models[u.design].is_some());
        let size = [d.board.width_mm, d.board.height_mm, d.board.thickness_mm].map(|x| x * 1e-3);
        let place = u.mount.map(|(link, at)| (ready.moving.links[link], Pose::from(at)));
        if there {
            // Its own origin is a corner of its upper side; a mount says where the middle of the lower one is.
            let pose = place.map(|(_, at)| at.carry(Pose::NONE.moved([-size[0] / 2.0, -size[1] / 2.0, size[2]])));
            let model = models[..u.design].iter().flatten().count();
            out.push(json!({ "unit": i, "link": place.map(|p| p.0), "pose": pose, "parts": d.parts.len(), "model": model }));
        } else if let Some((link, at)) = place {
            let half = size.map(|x| x / 2.0);
            let pose = at.carry(Pose::NONE.moved([0.0, 0.0, half[2]]));
            plain.push((link, Solid { name: u.name.clone(), pose, shape: Shape::Box { half }, hard: false }));
        }
    }
    (out, plain)
}

/// As [`what_device`], for a machine whose joints are a few numbers each, or nothing but places. A link and its joint often have one name,
/// so the link is called `link NAME`, and a device in the machine `unit NAME`.
fn what_machine(m: &Machine, ready: &machine_page::Ready, boards: &[Value]) -> Value {
    let (film, setup) = (&ready.film, ready.moves.as_ref().map(|m| &m.0));
    let list = |v: Option<&Value>| v.and_then(Value::as_array).cloned().unwrap_or_default();
    let of = |i: usize| format!("link {}", film.links[i].name);
    let known = list(setup.map(|s| &s["joints"]));
    let supply = |q: &str, unit: &str| json!({ "id": format!("{q} supply"), "kind": "curve", "unit": unit, "of": "supply", "main": true });
    let mut curves = if setup.is_some() { vec![supply("volts", "V"), supply("current", "A")] } else { Vec::new() };
    let mut things = Vec::new();
    for (j, &link) in m.joints.iter().zip(&ready.moving.joints).filter(|(j, _)| j.kind != JointKind::Fixed) {
        let (name, slides) = (&j.name, j.kind == JointKind::Slide);
        let more = known.iter().find(|k| k["name"] == json!(name));
        let within = more.map(|k| &k["within"]);
        let range = json!([j.range.min, j.range.max]);
        things.push(thing(json!({
            "id": name, "kind": "joint", "unit": if slides { "m" } else { "rad" }, "range": range, "value": more.map_or(json!(0.0), |k| k["start"].clone()),
            "of": of(link), "main": true, "slides": slides, "driven": more.is_some(),
            "max_speed": within.map(|w| w["speed"].clone()), "max_torque": within.map(|w| w["torque"].clone()),
        })));
        let mut one = |quantity: &str, unit: Option<&str>, main: bool, limits: Value| {
            let id = format!("{quantity} {name}");
            let share = unit.is_none().then_some(true);
            curves.push(thing(
                json!({ "id": id, "kind": "curve", "unit": unit, "share": share, "limits": limits, "of": name, "main": main }),
            ));
        };
        one(if slides { "position" } else { "angle" }, Some(if slides { "m" } else { "rad" }), true, range);
        let Some(within) = within else { continue };
        let both = |x: &Value| json!(x.as_f64().map(|x| [-x, x]));
        one("speed", Some(if slides { "m/s" } else { "rad/s" }), false, both(&within["speed"]));
        let force = if slides { ("force", "N") } else { ("torque", "Nm") };
        one(force.0, Some(force.1), true, both(&within["torque"]));
        // These three only this simulation knows.
        one("load", None, false, json!([0.0, 1.0]));
        one("warming", Some("K"), false, Value::Null);
        one("supply", Some("V"), false, within["volts"].clone());
    }
    let holds = |i: usize| film.links[i].parent.map(of);
    things.extend((0..film.links.len()).map(|i| thing(json!({ "id": of(i), "kind": "link", "of": holds(i) }))));
    let on = |u: &Unit| u.mount.map(|(l, _)| ready.moving.links[l]);
    things.extend(m.units.iter().map(|u| {
        let d = &m.designs[u.design];
        thing(json!({ "id": format!("unit {}", u.name), "kind": "unit", "of": on(u).map(of), "about": d.brief }))
    }));
    if known.iter().any(|j| j["stops"] == json!(true)) {
        let first = m.stops.first();
        let presses = first.map(|s| format!("{}/{}.pressed", m.units[s.unit].name, m.designs[m.units[s.unit].design].parts[s.part].path));
        let name = first.map_or("stop".to_string(), |s| s.name.clone());
        things.push(thing(
            json!({ "id": format!("stop {name}"), "kind": "stop", "main": true, "presses": presses, "within": first.map(|s| s.within) }),
        ));
    }
    things.extend(curves);
    let unit = |(i, u): (usize, &Unit)| {
        let d = &m.designs[u.design];
        let board = boards.iter().position(|b| b["unit"] == json!(i));
        let children = board.map(|b| parts(d, &BTreeSet::new(), b, &format!("{}/", u.name))).unwrap_or_default();
        let at = board.map(|b| json!({ "board": b })).or(on(u).map(|l| json!({ "link": l, "name": u.name })));
        json!({ "id": format!("unit {}", u.name), "name": u.name, "kind": d.name, "brief": d.brief, "folded": true, "at": at, "children": children })
    };
    let units = |link: Option<usize>| -> Vec<Value> { m.units.iter().enumerate().filter(|(_, u)| on(u) == link).map(unit).collect() };
    let moves =
        |i: usize| m.joints.iter().zip(&ready.moving.joints).find(|(j, l)| **l == i && j.kind != JointKind::Fixed).map(|(j, _)| &j.name);
    let link = |(i, l): (usize, &nihilo_motion::film::Shown)| json!({ "id": of(i), "name": l.name, "kind": "link", "joint": moves(i), "at": { "link": i }, "children": units(Some(i)) });
    let plans = list(setup.map(|s| &s["plans"]));
    json!({
        "things": things,
        "scenarios": plans.iter().map(|p| json!({ "name": p["name"], "seconds": p["seconds"] })).collect::<Vec<_>>(),
        "tree": film.links.iter().enumerate().map(link).chain(units(None)).collect::<Vec<_>>(),
    })
}
