//! The page of `nihilo watch`: the same machine as WebAssembly, to be pulled at, sent along its plans and stopped. One file that
//! loads nothing.

use super::{EVERY, STEP, Set, poses, unchanging};
use crate::demo::hashed;
use crate::dressed::Wardrobe;
use crate::sim::with_boards;
use crate::view::{escaped, fill};
use crate::words::Words;
use nihilo_ir::machine::Machine;
use nihilo_ir::{Diag, Diags, base64};
use nihilo_motion::film::{Film, PLAYER};
use nihilo_motion::machine::Moving;
use nihilo_motion::reduced::REDUCED;
use nihilo_motion::space::Pose;
use nihilo_motion::watch::{LIVE, Show, WATCH};
use nihilo_motion::watched::WATCHED;
use nihilo_motion::{ENGINE, MATH};
use nihilo_native::Host;
use nihilo_native::cc::{Cc, Key};
use nihilo_native::host::NO_WEB;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const HTML: &str = include_str!("../../watch/page.html");
const STYLE: &str = include_str!("../../watch/style.css");
const ENGINE_JS: &str = include_str!("../../watch/engine.js");
const SCRIPTS: [&str; 3] = [include_str!("../../watch/texts.js"), PLAYER, include_str!("../../watch/main.js")];

/// Compiles the machine for a page.
fn module(show: &Show, cache: &Path) -> Result<PathBuf, Diags> {
    let cc = Cc::new(cache)?;
    if let Err(what) = cc.wasm_linker()? {
        return Err(Diag::error("T010", format!("clang {what}, and so no page can be made")).help(NO_WEB).into());
    }
    let own = [("machine.c", show.bodies.table("machine")), ("watched.c", show.table("watched"))];
    let files =
        ENGINE.iter().chain(MATH).chain(REDUCED).chain(WATCHED).chain(WATCH).chain([&LIVE]).map(|(name, text)| (*name, text.to_string()));
    let at = cc.directory(files.chain(own))?;
    let mut flags = Host::Web.flags(&cc)?;
    flags.push(format!("-I{}", at.join("motion").display()));
    let units = [
        "nh_bodies.c",
        "nh_math.c",
        "nh_reduced.c",
        "nh_watched.c",
        "motion/motion.c",
        "foc/foc.c",
        "nh_watch.c",
        "live.c",
        "machine.c",
        "watched.c",
    ];
    let units = units.map(|f| (at.join(f), flags.clone()));
    let objects: Vec<PathBuf> = cc.objects(&units, Key::Path)?.into_iter().map(|b| b.path).collect();
    Host::Web.link(&cc, &objects)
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

/// The page.
pub fn document(m: &Machine, moving: &Moving, dressed: &Wardrobe, set: &Set, words: &Words, cache: &Path) -> Result<String, Diags> {
    let wasm = module(&set.show, cache)?;
    let wasm = std::fs::read(&wasm).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", wasm.display())))?;
    let mut setup = unchanging(m, set);
    for (told, j) in setup["joints"].as_array_mut().into_iter().flatten().zip(&set.show.joints) {
        told["start"] = json!(j.start);
    }
    setup["plans"] = json!(plans(set));
    let table: BTreeMap<String, String> = names(m, set).into_iter().map(|n| (n.clone(), words.say(&n))).filter(|(a, b)| a != b).collect();
    setup["words"] = json!({ "lang": words.lang, "table": table });
    let stand: Vec<Pose> = poses(&set.show.bodies, &starts(&set.show), set.show.bodies.links.first().map_or(Pose::NONE, |l| l.pose));
    let film = with_boards(m, moving, dressed, Film::new(&set.show.bodies, EVERY as f64 * STEP, &[stand]));
    let film = Film { shapes: dressed.shapes.clone(), ..film };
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
