//! The page of plan/view.md: one face for a device and for a machine. It is made of blocks, each of which can be exchanged while the
//! page is open:
//!
//! | | |
//! |---|---|
//! | `about` | name, sentence, kind |
//! | `words` | the names of the source in another language |
//! | `arranged` | what `view.toml` says about sheets, panels, looks and colours, or null |
//! | `scene` | links, their shapes, boards and the models of these: millimetres in shapes, metres in poses |
//! | `what` | the description of what there is, out of which the panel is made, see [`what_device`] |
//! | `own` | what moves in the page: its `kind`, which is `own` for a simulation and `pose` for joints that only stand somewhere, `can`, what it hears, and `setup`, which only it understands |
//! | `found` | what is wrong with the source |
//! | `report` | what the stages have found out about each board of the scene, or null |
//! | `played` | what the full simulation has recorded, see src/view/runs.rs, or null |
//!
//! The module of the simulation is no block of the data, for it is megabytes: `module` with its `blank`.

use crate::arranged;
use crate::bundle::{File, bundle};
use crate::hits::solids_and_skins;
use crate::known::Known;
use crate::setup::{self, Setup};
use crate::sim::{has_board, simply};
use crate::small;
use crate::stages::{Seen, Sound, building, keep_report, report_by, report_of, running};
use crate::things::{self, How, Meter, control, lamps, meters, thing};
use crate::verdict::{self, Boards};
use crate::view::{self, Scene, escaped, fill};
use crate::watch::page as machine_page;
use crate::words::Words;
use crate::{Context, Done, Outcome};
use nihilo_fab::LayoutOptions;
use nihilo_ir::machine::{JointKind, Machine, Unit};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use nihilo_lang::{Found, MachineProject};
use nihilo_motion::Turn;
use nihilo_motion::model::Solid;
use nihilo_motion::space::Pose;
use nihilo_native::{Image, build_firmware, page};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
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
    ("page/wire.js", include_str!("../page/wire.js")),
    ("page/poses.js", include_str!("../page/poses.js")),
    ("page/texts.js", include_str!("../page/texts.js")),
    ("page/names.js", include_str!("../page/names.js")),
    ("page/notes.js", include_str!("../page/notes.js")),
    ("page/faults.js", include_str!("../page/faults.js")),
    ("page/arrangement.js", include_str!("../page/arrangement.js")),
    ("page/panels/own.js", include_str!("../page/panels/own.js")),
    ("page/panels/arrange.js", include_str!("../page/panels/arrange.js")),
    ("page/pieces.js", include_str!("../page/pieces.js")),
    ("page/stage.js", include_str!("../page/stage.js")),
    ("page/scene.js", include_str!("../page/scene.js")),
    ("page/recording.js", include_str!("../page/recording.js")),
    ("page/recorded.js", include_str!("../page/recorded.js")),
    ("page/curves.js", include_str!("../page/curves.js")),
    ("page/follow.js", include_str!("../page/follow.js")),
    ("page/renew.js", include_str!("../page/renew.js")),
    ("page/panels/run.js", include_str!("../page/panels/run.js")),
    ("page/panels/cable.js", include_str!("../page/panels/cable.js")),
    ("page/panels/plots.js", include_str!("../page/panels/plots.js")),
    ("page/panels/explode.js", include_str!("../page/panels/explode.js")),
    ("page/panels/parts.js", include_str!("../page/panels/parts.js")),
    ("page/panels/board.js", include_str!("../page/panels/board.js")),
    ("page/panels/heat.js", include_str!("../page/panels/heat.js")),
    ("page/panels/judged.js", include_str!("../page/panels/judged.js")),
    ("page/panels/checks.js", include_str!("../page/panels/checks.js")),
    ("page/panels/played.js", include_str!("../page/panels/played.js")),
    ("page/panels/signals.js", include_str!("../page/panels/signals.js")),
    ("page/sheet.js", include_str!("../page/sheet.js")),
    ("page/report-texts.js", include_str!("../page/report-texts.js")),
    ("page/kit/core.js", include_str!("../page/kit/core.js")),
    ("page/kit/widgets.js", include_str!("../page/kit/widgets.js")),
    ("page/kit/words.js", include_str!("../page/kit/words.js")),
    ("page/kit/numbers.js", include_str!("../page/kit/numbers.js")),
    ("page/kit/style.js", include_str!("../page/kit/style.js")),
    ("page/kit/pack.js", include_str!("../page/kit/pack.js")),
    ("page/bodies.js", include_str!("../page/bodies.js")),
    ("page/solids.js", include_str!("../page/solids.js")),
    ("page/sound.js", include_str!("../page/sound.js")),
];
/// Where a page may look for the program that serves it: on this computer alone. Whoever serves it to others takes another one.
pub(crate) const LINK: &str = "ws://127.0.0.1:* ws://localhost:* http://127.0.0.1:* http://localhost:*";
/// What runs beside the page: the simulation, its face, and what keeps it at the pace of the clock.
const DEVICE: &str = concat!(include_str!("../page/simulator.js"), include_str!("../page/device.js"), include_str!("../page/host.js"));
const MACHINE: &str = concat!(include_str!("../page/engine.js"), include_str!("../page/machine.js"), include_str!("../page/host.js"));
const FILE: &str = "page.html";
/// Beside a page that is written more than once: a picture as wide as the number of the draft that is there. The last page has none, and there it is twice as high.
const STANDS: &str = "page-stand.svg";
/// No draft has this number.
const LAST: usize = 1000;
pub(crate) const NO_SCRIPTS: &str = "JavaScript is required. 需要启用 JavaScript。";

/// What is known of a machine beside its shape.
#[derive(Default)]
pub(crate) struct Ran {
    /// What the full simulation has recorded.
    pub played: Option<Value>,
    /// Stops of which nobody can tell whether they cut.
    pub doubts: Vec<String>,
    /// The page belongs to a package.
    pub package: bool,
    pub still: String,
}

/// Everything that is on a page.
pub(crate) struct Page {
    pub name: String,
    /// The blocks, see above.
    pub data: Value,
    pub worker: &'static str,
    /// The module of the simulation; empty where there is none.
    pub wasm: Vec<u8>,
    /// What stands there for whoever runs no scripts.
    pub still: String,
    /// What is wrong with the way in which somebody wants it arranged.
    pub wrong: Diags,
}

/// The simulation of a device for its page, and what that has been tried with.
pub type Moves = (Vec<u8>, small::Tried);

/// How far the board is that a page shows.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Stand {
    /// Its parts stand in rows.
    Rows,
    /// The best so far: others are still tried.
    Early,
    Done,
}

impl Stand {
    fn tell(self, model: &mut Value) {
        model["routed"] = json!(self != Stand::Rows);
        if self == Stand::Early {
            model["early"] = json!(true);
        }
    }
}

/// What a page shows of a device beside its shape.
pub(crate) struct Shown<'a> {
    /// The project, whose `view.toml` arranges the page.
    pub root: Option<&'a Path>,
    pub report: Value,
    /// What its package says, and what nobody has judged.
    pub judged: Value,
    pub stand: Stand,
    /// All that the full simulation has recorded, to be played again.
    pub runs: bool,
}

pub fn run(words: &Words, ctx: &mut Context) -> Done {
    let (root, page, mut out) = match Found::load(&ctx.dir)? {
        Found::Machine(m) => match machine(&m, words, true, Ran::default(), ctx)? {
            Ok((page, out)) => (m.root.clone(), page, out),
            Err(out) => return Ok(out),
        },
        Found::Device(p) => match device(words, &p.root, ctx)? {
            Ok((page, out)) => (p.root.clone(), page, out),
            Err(out) => return Ok(out),
        },
    };
    let bytes = write(&root, &page, words)?;
    // For the drafts that somebody has opened, of this run or of one that was ended.
    if root.join("build").join(STANDS).is_file() {
        write_stand(&root, LAST, 2)?;
    }
    out.diags.extend(words.missing());
    let size = bytes as f64 / 1e6;
    out.text = format!("build/{FILE}: open it in a browser; it is one file of {size:.1} MB and fetches nothing\n") + &out.text;
    out.result = json!({ "page": format!("build/{FILE}"), "bytes": bytes, "what": page.data["what"] });
    Ok(out)
}

/// A page before the last one. It looks for the next by itself.
fn write_draft(root: &Path, mut page: Page, words: &Words, number: usize) -> Result<(), Diag> {
    page.data["draft"] = json!(number);
    write(root, &page, words)?;
    write_stand(root, number, 1)
}

fn write_stand(root: &Path, number: usize, height: usize) -> Result<(), Diag> {
    let file = root.join("build").join(STANDS);
    let picture = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{number}\" height=\"{height}\"/>\n");
    nihilo_lang::replace_file(&file, picture.as_bytes()).map_err(|e| Diag::error("T001", format!("cannot write {}: {e}", file.display())))
}

/// Returns how many bytes the page has.
fn write(root: &Path, page: &Page, words: &Words) -> Result<usize, Diag> {
    let html = document(page, LINK);
    let (dir, file) = (root.join("build"), root.join("build").join(FILE));
    let failed = |e| Diag::error("T001", format!("cannot write {}: {e}", file.display()));
    std::fs::create_dir_all(&dir).map_err(failed)?;
    nihilo_lang::replace_file(&file, html.as_bytes()).map_err(failed)?;
    nihilo_lang::replace_file(&dir.join("words.csv"), words.csv().as_bytes()).map_err(failed)?;
    Ok(html.len())
}

/// The page as one file that needs nothing else. `link`: where it may look for the program that serves it, usually [`LINK`].
pub(crate) fn document(p: &Page, link: &str) -> String {
    let script = bundle(FILES, "page/main.js");
    let (kept, blank) = without_blank(&p.wasm);
    // Nothing is fetched. `unsafe-eval` would be more than WebAssembly needs. The worker is a piece of this page.
    let beside = if p.data["draft"].is_number() { " file:" } else { "" };
    let policy = format!(
        "default-src 'none'; img-src data: blob:{beside}; style-src {}; script-src {} 'wasm-unsafe-eval' blob:; worker-src blob:; connect-src {link}; base-uri 'none'; form-action 'none'",
        hashed(STYLE),
        hashed(&script)
    );
    // Inside a script element only `<` could end it.
    let safe = |text: String| text.replace('<', "\\u003c");
    fill(HTML, |name| match name {
        "policy" => policy.clone(),
        "title" => escaped(&p.name),
        "style" => STYLE.into(),
        "still" => p.still.clone(),
        "data" => safe(p.data.to_string()),
        "worker" => safe(json!(p.worker).to_string()),
        "licence" => page::LICENCE.replace('<', "&lt;"),
        "module" => base64::encode(&kept),
        "blank" => blank.iter().map(|(at, length)| format!("{at} {length}")).collect::<Vec<_>>().join(" "),
        "script" => script.clone(),
        _ => String::new(),
    })
}

/// What a policy calls a piece of the page that it allows.
pub(crate) fn hashed(text: &str) -> String {
    format!("'sha256-{}'", base64::encode(&Sha256::digest(text)))
}

/// Without the empty flash of a chip, which is megabytes of 0xFF: what is left, and where how many bytes are missing.
pub(crate) fn without_blank(wasm: &[u8]) -> (Vec<u8>, Vec<(usize, usize)>) {
    const SHORTEST: usize = 256;
    let (mut kept, mut blank, mut at) = (Vec::new(), Vec::new(), 0);
    for run in wasm.chunk_by(|a, b| (*a == 0xff) == (*b == 0xff)) {
        if run[0] == 0xff && run.len() >= SHORTEST {
            blank.push((at, run.len()))
        } else {
            kept.extend_from_slice(run)
        }
        at += run.len();
    }
    (kept, blank)
}

fn spoken(words: &Words, said: &[String]) -> Value {
    let table: BTreeMap<&String, String> = said.iter().map(|s| (s, words.say(s))).filter(|(a, b)| *a != b).collect();
    json!({ "lang": words.lang, "table": table })
}

// ---------------------------------------------------------------- a device

/// Laying out a board takes minutes, and comparing the small form with the device in full takes many times as long as everything else. So
/// the page is written into `root` before each of them already: first with the parts in rows, then with the board, and each time it says
/// what is still missing. A form that is too slow is not compared for a page, and the page goes on saying so.
fn device(words: &Words, root: &Path, ctx: &mut Context) -> Result<Result<(Page, Outcome), Outcome>, Diags> {
    let mut s = match running(ctx)? {
        Ok(s) => s,
        Err(outcome) => return Ok(Err(outcome)),
    };
    let mut found = Diags::default();
    let made = playable(&s, &mut found, ctx)?;
    let mut first = Known::new(&s.design);
    let moves = made.as_ref().map(|(wasm, image)| (wasm.clone(), small::known(&s, image).0));
    let mut drafts = 0;
    if first.in_rows(&s, &LayoutOptions::default()) {
        drafts += 1;
        write_draft(root, quick(words, &s, &first, Stand::Rows, moves.as_ref())?, words, drafts)?;
        ctx.watch().say(format!("build/{FILE} can be opened already; it shows the parts in rows until the board is laid out"));
    }
    let mut k = Known::new(&s.design);
    k.simulate_draft(&s, &mut ctx.watch());
    let mut failed = None;
    k.lay_out_early(&s, &LayoutOptions::default(), &mut ctx.watch(), &mut |k, w| {
        let page = quick(words, &s, k, Stand::Early, moves.as_ref());
        drafts += 1;
        match page.and_then(|page| write_draft(root, page, words, drafts)) {
            Ok(_) => w.say(format!("build/{FILE} shows the best board so far; others are still tried")),
            Err(e) => failed = Some(e),
        }
    });
    if let Some(e) = failed {
        return Err(e.into());
    }
    s.answered(&k.runs, k.physics.is_some());
    if k.layout.is_none() {
        return Ok(Err(s.outcome(k.found)));
    }
    let moves = match made {
        Some((wasm, image)) => {
            let (first, done) = small::known(&s, &image);
            let moves = (wasm, first);
            let slow = if done { None } else { small::hardly_worth_it(&s, &image)? };
            if done || slow.is_some() {
                found.0.extend(slow);
                Some(moves)
            } else {
                write_draft(root, quick(words, &s, &k, Stand::Done, Some(&moves))?, words, drafts + 1)?;
                ctx.watch().say(format!("build/{FILE} can be opened already; it is written again once the small form has been compared"));
                Some((moves.0, small::tried(&s, &image, ctx)?))
            }
        }
        None => None,
    };
    let page = quick(words, &s, &k, Stand::Done, moves.as_ref())?;
    // What the board still lacks for the factory is no matter of the page.
    k.found.0.retain(|x| x.is_error() || x.code == "S050");
    for x in k.found.0.iter_mut().filter(|x| x.is_error()) {
        x.severity = Severity::Warning;
    }
    found.extend(k.found);
    found.extend(page.wrong.clone());
    Ok(Ok((page, s.outcome(found))))
}

/// What moves in the page of a device. None where that cannot be made, with the reason among what was found: one can look at a device whose
/// firmware does not run yet.
pub(crate) fn moving(s: &Sound, found: &mut Diags, ctx: &mut Context) -> Result<Option<Moves>, Diags> {
    let Some((wasm, image)) = playable(s, found, ctx)? else { return Ok(None) };
    let (known, done) = small::known(s, &image);
    if !done && let Some(slow) = small::hardly_worth_it(s, &image)? {
        found.0.push(slow);
        return Ok(Some((wasm, known)));
    }
    Ok(Some((wasm, small::tried(s, &image, ctx)?)))
}

/// [`compiled`], or what is wrong with it among what was found.
fn playable(s: &Sound, found: &mut Diags, ctx: &mut Context) -> Result<Option<(Vec<u8>, Image)>, Diags> {
    match compiled(s, ctx) {
        Ok(made) => Ok(Some(made)),
        Err(e) if e.0.iter().any(|d| d.code == "T011") => Err(e),
        Err(e) => {
            found.extend(Diags(e.0.into_iter().map(|d| Diag { severity: Severity::Warning, ..d }).collect()));
            Ok(None)
        }
    }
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

/// The page while somebody works on the device: with what is known at the moment, and with no runs but those in the page itself.
pub(crate) fn quick(words: &Words, s: &Sound, k: &Known, stand: Stand, moves: Option<&Moves>) -> Result<Page, Diag> {
    let (d, found) = (&s.design, s.remarks(&k.found));
    let scene = k.scene(d, &found, false);
    let mut report = view::told(&scene);
    if k.runs.is_empty() {
        report = report_of(&s.project).unwrap_or(report);
    } else if let Some(whole) = report_by(&s.project, Seen::Whole) {
        // `fab` has looked at more of the same source than a page does.
        report = whole;
    } else if stand == Stand::Done {
        keep_report(&s.project, Seen::Draft, &report);
    }
    let judged = verdict::of_device(&s.project);
    of_device(words, &scene, Shown { root: Some(&s.project.root), report, judged, stand, runs: false }, moves)
}

/// A device without a board has only its parts and what they do.
pub(crate) fn of_device(words: &Words, s: &Scene, shown: Shown, moves: Option<&Moves>) -> Result<Page, Diag> {
    let d = s.design;
    let setup = moves.map_or_else(|| Ok(Setup::seen(d, &small::Tried::default())), |m| Setup::of(d, &m.1))?;
    let mut said = setup::sentences(d, &setup);
    // The parts and the modules on the first level of the tree.
    let named: BTreeSet<&str> = d.parts.iter().filter_map(|p| p.path.split('.').next()).collect();
    said.extend(named.into_iter().filter(|n| words.knows(n)).map(String::from));
    // Those that the page cannot play itself stand among what was verified.
    said.extend(d.scenarios.iter().map(|x| x.name.clone()).filter(|n| !setup.stories.iter().any(|s| s.name == *n)));
    let meters = meters(d);
    let model = s.layout.map(|l| {
        let mut model = json!(view::bodies(d, l, s.enclosure, s.around));
        shown.stand.tell(&mut model);
        model
    });
    // Whoever runs no scripts sees at least the board.
    let sides = |m: &Value| {
        ["top", "bottom"].map(|side| format!("<img alt=\"{side}\" src=\"{}\">", m["board"][side].as_str().unwrap_or_default())).concat()
    };
    let still = view::still(s) + &model.as_ref().filter(|_| shown.runs).map(sides).unwrap_or_default();
    let own = moves
        .is_some()
        .then(|| json!({ "kind": "own", "can": ["begin", "set", "say", "run", "rate"], "setup": told_by_name(d, &setup, &meters) }));
    let boards: Vec<Value> = model.iter().map(|_| json!({ "link": 0, "parts": d.parts.len(), "model": 0 })).collect();
    let mut what = what_device(d, &setup, &meters);
    if boards.is_empty() {
        // Nothing stands anywhere.
        for thing in what["things"].as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
            thing.remove("place");
        }
    }
    let (arranged, wrong) = shown.root.map_or_else(Default::default, |root| arranged::read(root, &what, &[]));
    let data = json!({
        "arranged": arranged,
        "about": {
            "kind": "device", "name": d.name, "brief": d.brief, "version": d.version, "package": s.package,
            "from": { "board": from(d.said(&["board"]), ""), "case": from(d.said(&["enclosure"]), "") },
        },
        "words": spoken(words, &said),
        "scene": {
            "links": [{ "name": d.name, "parent": null, "moves": "Not", "pose": Pose::NONE, "stands": standing(d) }],
            "shapes": [],
            "models": model.into_iter().collect::<Vec<_>>(),
            "boards": boards,
        },
        "what": what,
        "own": own,
        "found": [],
        "report": [shown.report],
        "judged": shown.judged,
        "played": (shown.runs && !s.runs.is_empty()).then(|| view::runs::played(s)),
    });
    let wasm = moves.map(|m| m.0.clone()).unwrap_or_default();
    Ok(Page { name: d.name.clone(), data, worker: DEVICE, wasm, still, wrong })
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

/// The description of what there is, as docs/STEP.md has it: `things`, a flat list of whatever somebody can touch, see or measure, and
/// `scenarios`. Curves stand in the order of the numbers in each row. For a page alone there is `tree` besides: the parts and links, each
/// `at` bodies of the scene. What `of` names stands there, or is another thing.
fn what_device(d: &Design, s: &Setup, meters: &[Meter]) -> Value {
    let does: BTreeSet<PartId> = s.knobs.iter().filter(|k| k.main).map(|k| k.part).collect();
    json!({
        "things": things::of_device(d, s, &|_| false).into_iter().chain(meters.iter().map(|m| m.thing(d))).collect::<Vec<_>>(),
        "scenarios": s.stories.iter().map(|x| json!({ "name": x.name, "seconds": x.seconds })).collect::<Vec<_>>(),
        "tree": parts(d, &does, 0, "", ""),
    })
}

/// Where something stands in the source: `hub/hw/main.nhl:12` from the directory of the project. `dir`: that of a device in it, or nothing.
/// What a package has brought is named by the package.
fn from(at: Option<&Span>, dir: &str) -> Option<String> {
    at.map(|s| {
        if dir.is_empty() || !s.file.starts_with("hw/") { format!("{}:{}", s.file, s.line) } else { format!("{dir}/{}:{}", s.file, s.line) }
    })
}

/// The parts, those of a module of the source below its name.
///
/// `does`: parts with which somebody does something. `board`: its number in the scene. `before`: stands before every name, `hub/`. `dir`: where
/// its source is, from the directory of the project.
fn parts(d: &Design, does: &BTreeSet<PartId>, board: usize, before: &str, dir: &str) -> Vec<Value> {
    use PartClass::*;
    let one = |id: PartId, name: &str| {
        let (p, def) = (&d.parts[id], d.def(id));
        let nets: BTreeSet<&str> = p.pins.iter().flatten().map(|&n| d.nets[n].name.as_str()).collect();
        let small = matches!(def.class, Resistor | Capacitor | Inductor | Diode) || def.name == "TestPoint" || p.path.contains('.');
        json!({
            "id": format!("{before}{}", p.path), "name": name, "kind": def.name, "brief": def.brief, "refdes": p.refdes, "nets": nets,
            "value": p.value.map(|v| format_si(v.value, v.unit)), "minor": small && !does.contains(&id),
            "at": if def.on_board() { json!({ "board": board, "part": id }) } else { Value::Null },
            "from": from(p.origin.as_ref(), dir),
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

/// How a device stands in the picture: on the side that its case stands on, with the lid to whoever looks, or else flat.
fn standing(d: &Design) -> Pose {
    let half = std::f64::consts::FRAC_1_SQRT_2;
    // About the upright axis until the side is in front, then that side goes down.
    let (c, s) = match d.enclosure.as_ref().and_then(|e| e.stands_on) {
        None => return Pose::NONE,
        Some(Side::Bottom) => (1.0, 0.0),
        Some(Side::Left) => (half, half),
        Some(Side::Top) => (0.0, 1.0),
        Some(Side::Right) => (half, -half),
    };
    Pose { turn: Turn([half * c, half * c, -half * s, half * s]), ..Pose::NONE }
}

// ---------------------------------------------------------------- a machine

/// `own`: with a simulation in the page, if there is a joints.toml for it.
pub(crate) fn machine(
    project: &MachineProject,
    words: &Words,
    own: bool,
    ran: Ran,
    ctx: &mut Context,
) -> Result<Result<(Page, Outcome), Outcome>, Diags> {
    let cache = std::env::var_os("NIHILO_CACHE").map_or_else(|| project.root.join("build/cache"), PathBuf::from);
    let mut ready = match machine_page::ready(project, own.then_some(Path::new(&cache)))? {
        Ok(ready) => ready,
        Err((diags, sources)) => return Ok(Err(Outcome { refused: true, diags, sources, ..Outcome::default() })),
    };
    let m = ready.c.machine.clone().expect("`ready` gives only what has a machine");
    let (known, without) = models(&ready, &m, ctx);
    let (models, reports): (Vec<_>, Vec<_>) = known.into_iter().map(Option::unzip).unzip();
    let (mut boards, plain) = boards(&m, &ready, &models);
    real_for_stand_ins(&m, &mut ready, &mut boards);
    ready.diags.extend(without);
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
    let used: Vec<&Value> = models.iter().flatten().collect();
    let units: Vec<&str> = m.units.iter().map(|u| u.name.as_str()).collect();
    let (arranged, wrong) = arranged::read(&project.root, &what, &units);
    let data = json!({
        "arranged": arranged,
        "about": { "kind": "machine", "name": m.name, "brief": m.brief, "version": m.version, "package": ran.package, "doubts": ran.doubts },
        "words": spoken(words, &said),
        "scene": { "links": links, "whole": film.whole, "rods": film.rods, "around": film.around, "shapes": film.shapes, "models": used, "boards": boards },
        "what": what,
        "own": own,
        "found": [],
        "played": ran.played,
        "judged": verdict::of_machine(&m, &Boards::all(&ready.c, &m)),
        "report": boards.iter().map(|b| b["unit"].as_u64().and_then(|u| reports[m.units[u as usize].design].clone())).collect::<Vec<_>>(),
    });
    let still = if ran.still.is_empty() { format!("<h1>{}</h1><p>{NO_SCRIPTS}</p>", escaped(&m.name)) } else { ran.still };
    ready.diags.extend(wrong.clone());
    let out = Outcome { diags: ready.diags, sources: ready.c.sources.clone(), text: ready.told, ..Outcome::default() };
    Ok(Ok((Page { name: m.name.clone(), data, worker, wasm, still, wrong }, out)))
}

/// The board of each design as it is laid out, and why some are missing. One that stands by itself has its case, one in a machine has
/// that among the bodies of its link. With each comes what is known of it: what `fab` or a page of the board itself has found out, or else what
/// the source says without a run. Whoever looks at a machine does not wait for more.
fn models(ready: &machine_page::Ready, m: &Machine, ctx: &mut Context) -> (Vec<Option<(Value, Value)>>, Diags) {
    let mut found = Diags::default();
    let mut one = |(i, used): (usize, &nihilo_lang::Used)| {
        let mut units = m.units.iter().filter(|u| u.design == i && has_board(&m.designs[i])).peekable();
        units.peek()?;
        let (alone, none) = (units.all(|u| u.mount.is_none()), view::Beside::default());
        let mut progress = |line: &str| (ctx.progress)(&format!("{}: {line}", used.place));
        let mut inner = Context { dir: used.project.root.clone(), progress: &mut progress, cancel: ctx.cancel.clone() };
        let s = running(&inner).ok()?.ok();
        let (mut k, mut stand) = (s.as_ref().map(|s| Known::new(&s.design)).unwrap_or_default(), Stand::Rows);
        if let Some(s) = &s
            && k.glance(s, &LayoutOptions::default(), &mut inner.watch())
        {
            stand = Stand::Done;
        }
        let Some((s, layout)) = s.as_ref().zip(k.layout.as_ref()) else {
            let text = format!("the board of {} could not be laid out: the page shows it as a plain plate", used.place);
            found.push(Diag::warning("E011", text).help(format!("`nihilo fab -C {}` says why", used.place)));
            return None;
        };
        let mut model =
            json!(view::bodies(&s.design, layout, k.enclosure.as_ref().filter(|_| alone), if alone { &k.around } else { &none }));
        stand.tell(&mut model);
        let report = report_of(&used.project).unwrap_or_else(|| view::told(&k.scene(&s.design, &s.remarks(&k.found), false)));
        Some((model, report))
    };
    let all = ready.c.devices.iter().enumerate().map(&mut one).collect();
    (all, found)
}

/// Where the boards are, and as simple solids on their links those of which nobody knows more than their size and those that have none. `unit` is the index of the unit.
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
            plain.extend(simply(d, &u.name, at).into_iter().map(|s| (link, s)));
        }
    }
    (out, plain)
}

/// A solid that only stands for a board is not there where the board itself is drawn, and the board comes apart as it would have.
fn real_for_stand_ins(m: &Machine, ready: &mut machine_page::Ready, boards: &mut [Value]) {
    let Some(bodies) = &ready.c.bodies else { return };
    let mut gone: Vec<(usize, usize)> = Vec::new();
    for board in boards.iter_mut() {
        let Some(u) = board["unit"].as_u64().map(|u| &m.units[u as usize]) else { continue };
        let (Some(name), Some((link, at))) = (&u.stand_in, &u.mount) else { continue };
        let Some(body) = &m.links[*link].body else { continue };
        let (link, pieces) = (ready.moving.links[*link], solids_and_skins(body, &bodies.assemblies));
        let worn = &ready.film.links[link].skins;
        // A link that is drawn as something else wears none of them.
        if worn.len() != pieces.len() {
            continue;
        }
        let far = |i: usize| (0..3).map(|k| (pieces[i].pose.at_mm[k] - at.at_mm[k]).powi_(2)).sum::<f64>();
        let own = (0..pieces.len()).filter(|i| pieces[*i].name == *name && !gone.contains(&(link, *i)));
        if let Some(i) = own.min_by(|a, b| far(*a).total_cmp(&far(*b))) {
            board["out"] = json!(worn[i].out);
            gone.push((link, i));
        }
    }
    gone.sort_unstable();
    for (link, i) in gone.into_iter().rev() {
        ready.film.links[link].skins.remove(i);
    }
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
        let more = known.iter().find(|k| k["name"] == json!(j.name));
        let within = more.map(|k| &k["within"]);
        let most = |what: &str| within.and_then(|w| w[what].as_f64());
        let start = more.map_or(Some(0.0), |k| k["start"].as_f64());
        let how = How { driven: more.is_some(), start, max_speed: most("speed"), max_torque: most("torque") };
        things.push(things::joint(j, &of(link), &how));
        let all = things::curves(j, &how);
        // One that nobody moves has only a place.
        curves.extend(all.into_iter().take(if more.is_some() { 3 } else { 1 }));
        let Some(within) = within else { continue };
        // These three only this simulation knows.
        let mut one = |quantity: &str, unit: Option<&str>, limits: Value| {
            let id = format!("{quantity} {}", j.name);
            curves.push(thing(
                json!({ "id": id, "kind": "curve", "unit": unit, "share": unit.is_none().then_some(true), "limits": limits, "of": j.name }),
            ));
        };
        one("load", None, json!([0.0, 1.0]));
        one("warming", Some("K"), Value::Null);
        one("supply", Some("V"), within["volts"].clone());
    }
    let holds = |i: usize| film.links[i].parent.map(of);
    things.extend((0..film.links.len()).map(|i| thing(json!({ "id": of(i), "kind": "link", "of": holds(i) }))));
    let on = |u: &Unit| u.mount.map(|(l, _)| ready.moving.links[l]);
    things.extend(m.units.iter().map(|u| things::unit_of(m, u, on(u).map(of))));
    if known.iter().any(|j| j["stops"] == json!(true)) {
        things.push(m.stops.first().map_or_else(|| json!({ "id": "stop stop", "kind": "stop", "main": true }), |s| things::stop(m, s)));
    }
    things.extend(curves);
    let unit = |(i, u): (usize, &Unit)| {
        let d = &m.designs[u.design];
        let board = boards.iter().position(|b| b["unit"] == json!(i));
        let children =
            board.map(|b| parts(d, &BTreeSet::new(), b, &format!("{}/", u.name), &ready.c.devices[u.design].place)).unwrap_or_default();
        let at = board.map(|b| json!({ "board": b })).or(on(u).map(|l| json!({ "link": l, "name": u.name })));
        json!({ "id": format!("unit {}", u.name), "name": u.name, "kind": d.name, "brief": d.brief, "folded": true, "at": at, "from": from(u.origin.as_ref(), ""), "children": children })
    };
    let units = |link: Option<usize>| -> Vec<Value> { m.units.iter().enumerate().filter(|(_, u)| on(u) == link).map(unit).collect() };
    let moves =
        |i: usize| m.joints.iter().zip(&ready.moving.joints).find(|(j, l)| **l == i && j.kind != JointKind::Fixed).map(|(j, _)| &j.name);
    // The joint that moves it, or else the link itself: whoever wants something else there changes one of these lines.
    let born = |i: usize| {
        let joint = m.joints.iter().zip(&ready.moving.joints).find(|(j, l)| **l == i && j.kind != JointKind::Fixed);
        let body = m.links.iter().zip(&ready.moving.links).find(|(l, at)| **at == i && l.name == film.links[i].name);
        body.and_then(|(l, _)| l.origin.as_ref()).or(joint.and_then(|(j, _)| j.origin.as_ref()))
    };
    let link = |(i, l): (usize, &nihilo_motion::film::Shown)| json!({ "id": of(i), "name": l.name, "kind": "link", "joint": moves(i), "at": { "link": i }, "from": from(born(i), ""), "children": units(Some(i)) });
    let plans = list(setup.map(|s| &s["plans"]));
    json!({
        "things": things,
        "scenarios": plans.iter().map(|p| json!({ "name": p["name"], "seconds": p["seconds"] })).collect::<Vec<_>>(),
        "tree": film.links.iter().enumerate().map(link).chain(units(None)).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The side that is meant goes down, and the lid looks at whoever sees the page, who stands where y is least.
    #[test]
    fn a_device_stands_as_it_is_used() {
        let mut d = Design::default();
        let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-12);
        d.enclosure = Some(EnclosureSpec::default());
        assert!(near(standing(&d).apply([0.0, 0.0, 1.0]), [0.0, 0.0, 1.0]));
        for (side, out) in
            [(Side::Left, [-1.0, 0.0, 0.0]), (Side::Right, [1.0, 0.0, 0.0]), (Side::Top, [0.0, 1.0, 0.0]), (Side::Bottom, [0.0, -1.0, 0.0])]
        {
            d.enclosure = Some(EnclosureSpec { stands_on: Some(side), ..EnclosureSpec::default() });
            let stands = standing(&d);
            assert!(near(stands.apply(out), [0.0, 0.0, -1.0]) && near(stands.apply([0.0, 0.0, 1.0]), [0.0, -1.0, 0.0]), "{side:?}");
        }
    }

    #[test]
    fn empty_flash_is_left_out() {
        let wasm = [&[1, 255, 2][..], &[255; 300], &[3], &[255; 255], &[4], &[255; 256]].concat();
        let (kept, blank) = without_blank(&wasm);
        assert_eq!((kept.len(), &blank[..]), (3 + 1 + 255 + 1, &[(3, 300), (560, 256)][..]));
        assert_eq!(wasm.len(), kept.len() + 556);
    }
}
