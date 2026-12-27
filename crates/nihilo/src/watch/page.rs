//! The page of `nihilo watch`: the same machine as WebAssembly, to be pulled at, sent along its plans and stopped. One file that
//! loads nothing.

use super::{EVERY, STEP, Set, Told, poses, unchanging};
use crate::demo::hashed;
use crate::dressed::Wardrobe;
use crate::sim::with_boards;
use crate::view::{escaped, fill};
use crate::words::Words;
use nihilo_ir::machine::Machine;
use nihilo_ir::{Diag, Diags, base64};
use nihilo_lang::{CompiledMachine, MachineProject};
use nihilo_motion::Bodies;
use nihilo_motion::film::{Film, PLAYER};
use nihilo_motion::machine::Moving;
use nihilo_motion::space::Pose;
use nihilo_motion::watch::{LIVE, Show};
use nihilo_native::Host;
use nihilo_native::cc::Cc;
use nihilo_native::host::NO_WEB;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const HTML: &str = include_str!("../../watch/page.html");
const STYLE: &str = include_str!("../../watch/style.css");
const ENGINE_JS: &str = concat!(include_str!("../../watch/engine.js"), include_str!("../../watch/worker.js"));
const SCRIPTS: [&str; 3] = [include_str!("../../watch/texts.js"), PLAYER, include_str!("../../watch/main.js")];

/// Compiles the machine for a page.
fn module(show: &Show, cache: &Path) -> Result<PathBuf, Diags> {
    let cc = Cc::new(cache)?;
    if let Err(what) = cc.wasm_linker()? {
        return Err(Diag::error("T010", format!("clang {what}, and so no page can be made")).help(NO_WEB).into());
    }
    super::built(show, LIVE, &cc, Host::Web)
}

/// Ten-thousandths of a radian or of a metre: nobody sees less, and a long way stays small.
fn short(x: f64) -> f64 {
    (x * 1e4).round() / 1e4
}

/// What the page tells the engine to do, by the numbers of the joints.
fn plans(set: &Set) -> Vec<Value> {
    let one = |(name, plan, start): &(String, nihilo_motion::watch::Plan, BTreeMap<usize, f64>)| {
        let begun: Vec<Option<f64>> = (0..set.show.joints.len()).map(|j| start.get(&j).copied()).collect();
        let way: Vec<Value> = plan.way.iter().map(|(at, to)| json!([at, to.iter().map(|x| short(*x)).collect::<Vec<_>>()])).collect();
        json!({ "name": name, "seconds": plan.seconds, "start": begun, "go": plan.goals, "stop": plan.stops, "way": way })
    };
    set.plans.iter().map(one).collect()
}

/// All that the page says out of the source. Many joints stand under the first word of their names, see `listed` of main.js.
fn names(m: &Machine, set: &Set) -> Vec<String> {
    let mut all = vec![m.name.clone()];
    let joints = || set.show.joints.iter().map(|j| j.name.clone());
    let groups = joints().filter_map(|n| n.split_once('_').map(|(word, _)| word.to_string()));
    for name in set.plans.iter().map(|p| p.0.clone()).chain(groups.filter(|_| set.show.joints.len() > 12)).chain(joints()) {
        if !all.contains(&name) {
            all.push(name);
        }
    }
    all
}

fn wasm(show: &Show, cache: &Path) -> Result<Vec<u8>, Diags> {
    let file = module(show, cache)?;
    Ok(std::fs::read(&file).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", file.display())))?)
}

/// What the engine has to know.
fn setup(m: &Machine, set: &Set) -> Value {
    let mut setup = unchanging(m, set);
    for (told, j) in setup["joints"].as_array_mut().into_iter().flatten().zip(&set.show.joints) {
        told["start"] = json!(j.start);
    }
    setup["plans"] = json!(plans(set));
    setup
}

/// One picture: how it stands before anything moves.
fn scene(m: &Machine, moving: &Moving, dressed: &Wardrobe, set: &Set) -> Film {
    let film = with_boards(m, moving, dressed, Film::new(&set.show.bodies, EVERY as f64 * STEP, &[stand(set)]));
    Film { shapes: dressed.shapes.clone(), ..film }
}

fn stand(set: &Set) -> Vec<Pose> {
    poses(&set.show.bodies, &starts(&set.show), set.show.bodies.links.first().map_or(Pose::NONE, |l| l.pose))
}

/// All that the page of `nihilo view` needs of a machine.
pub(crate) struct Ready {
    pub c: CompiledMachine,
    pub moving: Moving,
    /// The boards are not in it.
    pub film: Film,
    pub stand: Vec<Pose>,
    /// What moves it, and its module. None: there is no joints.toml, and nobody knows how its joints answer.
    pub moves: Option<(Value, Vec<u8>)>,
    pub names: Vec<String>,
    pub diags: Diags,
}

/// `Err` with the sources is what is wrong with these.
pub(crate) fn ready(project: &MachineProject, cache: &Path) -> Result<Result<Ready, super::Refused>, Diags> {
    let bare = |bodies: &Bodies, stand: &[Pose], dressed: &Wardrobe| {
        let mut film = Film::new(bodies, 1.0, &[stand.to_vec()]);
        dressed.dress(&mut film);
        Film { shapes: dressed.shapes.clone(), ..film }
    };
    // The name that the file had before is for `load` to complain of.
    if ![super::FILE, "watch.toml"].iter().any(|f| project.root.join(f).exists()) {
        let (c, moving, diags) = match super::compiled(project) {
            Ok(all) => all,
            Err(refused) => return Ok(Err(refused)),
        };
        let Some(m) = &c.machine else { return Ok(Err((diags, c.sources))) };
        let (bodies, _) = moving.alone(m);
        let root = bodies.links.first().map_or(Pose::NONE, |l| l.pose);
        let stand = if bodies.links.is_empty() { Vec::new() } else { poses(&bodies, &bodies.at_start(), root) };
        let film = bare(&bodies, &stand, &Wardrobe::new(m, &moving, c.bodies.as_ref()));
        let names = [m.name.clone()].into_iter().chain(m.joints.iter().map(|j| j.name.clone())).collect();
        return Ok(Ok(Ready { film, stand, moves: None, names, diags, moving, c }));
    }
    let told = Told::load(&project.root)?;
    let (loaded, diags) = match super::load(&project.root, project, &told, &[]) {
        Ok(all) => all,
        Err(refused) => return Ok(Err(refused)),
    };
    let (m, set) = (loaded.machine(), &loaded.set);
    let stand = stand(set);
    let film = bare(&set.show.bodies, &stand, &Wardrobe::new(m, &loaded.moving, loaded.c.bodies.as_ref()));
    let moves = Some((setup(m, set), wasm(&set.show, cache)?));
    let names = names(m, set);
    Ok(Ok(Ready { film, stand, moves, names, diags, moving: loaded.moving, c: loaded.c }))
}

/// The page.
pub(super) fn document(m: &Machine, moving: &Moving, dressed: &Wardrobe, set: &Set, words: &Words, cache: &Path) -> Result<String, Diags> {
    let wasm = wasm(&set.show, cache)?;
    let mut setup = setup(m, set);
    let table: BTreeMap<String, String> = names(m, set).into_iter().map(|n| (n.clone(), words.say(&n))).filter(|(a, b)| a != b).collect();
    setup["words"] = json!({ "lang": words.lang, "table": table });
    let film = scene(m, moving, dressed, set);
    let script = SCRIPTS.concat();
    // Nothing is fetched. `unsafe-eval` would be more than WebAssembly needs. The worker is a piece of this page.
    let policy = format!(
        "default-src 'none'; img-src data:; style-src {}; script-src {} 'wasm-unsafe-eval' blob:; worker-src blob:; base-uri 'none'; form-action 'none'",
        hashed(STYLE),
        hashed(&script)
    );
    // Inside a script element only `<` could end it.
    let safe = |text: String| text.replace('<', "\\u003c");
    Ok(fill(HTML, |name| match name {
        "policy" => policy.clone(),
        "title" => escaped(&m.name),
        "style" => STYLE.into(),
        "data" => safe(json!({ "film": film, "setup": setup }).to_string()),
        "engine" => safe(json!(ENGINE_JS).to_string()),
        "licence" => nihilo_native::page::LICENCE.replace('<', "&lt;"),
        "module" => base64::encode(&wasm),
        "script" => script.clone(),
        _ => String::new(),
    }))
}

fn starts(show: &Show) -> Vec<f64> {
    let mut all = show.bodies.at_start();
    show.joints.iter().for_each(|j| all[j.link] = j.start);
    all
}
