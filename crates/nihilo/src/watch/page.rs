//! The same machine as WebAssembly for a page, to be pulled at, sent along its plans and stopped.

use super::{Set, Told, poses, unchanging};
use crate::dressed::Wardrobe;
use nihilo_ir::machine::Machine;
use nihilo_ir::{Diag, Diags, Severity};
use nihilo_lang::{CompiledMachine, MachineProject};
use nihilo_motion::Bodies;
use nihilo_motion::film::Film;
use nihilo_motion::machine::Moving;
use nihilo_motion::space::Pose;
use nihilo_motion::watch::{LIVE, Show};
use nihilo_native::Host;
use nihilo_native::cc::Cc;
use nihilo_native::host::NO_WEB;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Compiles the machine for a page.
fn module(show: &Show, cache: &Path) -> Result<PathBuf, Diags> {
    let cc = Cc::shared(cache)?;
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

/// All that the page says out of the source, with the first words of the names of many joints, under which they stand.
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

fn stand(set: &Set) -> Vec<Pose> {
    poses(&set.show.bodies, &starts(&set.show), set.show.bodies.links.first().map_or(Pose::NONE, |l| l.pose))
}

/// All that the page of `nihilo view` needs of a machine.
pub(crate) struct Ready {
    pub c: CompiledMachine,
    pub moving: Moving,
    /// The boards are not in it.
    pub film: Film,
    /// What the pictures show as less than it is.
    pub told: String,
    pub stand: Vec<Pose>,
    /// What moves it, and its module. None: there is no joints.toml, and nobody knows how its joints answer.
    pub moves: Option<(Value, Vec<u8>)>,
    pub names: Vec<String>,
    pub diags: Diags,
}

/// `Err` with the sources is what is wrong with these. `cache`: where the module is kept that moves the machine; without it nothing does.
pub(crate) fn ready(project: &MachineProject, cache: Option<&Path>) -> Result<Result<Ready, super::Refused>, Diags> {
    let bare = |bodies: &Bodies, stand: &[Pose], dressed: &Wardrobe| {
        let mut film = Film::new(bodies, 1.0, &[stand.to_vec()]);
        dressed.dress(&mut film);
        (Film { shapes: dressed.shapes.clone(), ..film }, dressed.told())
    };
    // The name that the file had before is for `load` to complain of.
    let Some(cache) = cache.filter(|_| [super::FILE, "watch.toml"].iter().any(|f| project.root.join(f).exists())) else {
        let (c, moving, diags) = match super::compiled(project) {
            Ok(all) => all,
            Err(refused) => return Ok(Err(refused)),
        };
        let Some(m) = &c.machine else { return Ok(Err((diags, c.sources))) };
        let (bodies, _) = moving.alone(m);
        let root = bodies.links.first().map_or(Pose::NONE, |l| l.pose);
        let stand = if bodies.links.is_empty() { Vec::new() } else { poses(&bodies, &bodies.at_start(), root) };
        let (film, drawn) = bare(&bodies, &stand, &Wardrobe::new(m, &moving, c.bodies.as_ref()));
        let names = [m.name.clone()].into_iter().chain(m.joints.iter().map(|j| j.name.clone())).collect();
        return Ok(Ok(Ready { film, told: drawn, stand, moves: None, names, diags, moving, c }));
    };
    let told = Told::load(&project.root)?;
    let (loaded, mut diags) = match super::load(&project.root, project, &told, &[]) {
        Ok(all) => all,
        Err(refused) => return Ok(Err(refused)),
    };
    let (m, set) = (loaded.machine(), &loaded.set);
    let stand = stand(set);
    let (film, drawn) = bare(&set.show.bodies, &stand, &Wardrobe::new(m, &loaded.moving, loaded.c.bodies.as_ref()));
    let moves = match wasm(&set.show, cache) {
        Ok(module) => Some((setup(m, set), module)),
        // Without a clang for it one can still look at the machine, and put its joints somewhere.
        Err(e) if e.0.iter().all(|d| d.code == "T010") => {
            diags.extend(Diags(e.0.into_iter().map(|d| Diag { severity: Severity::Warning, ..d }).collect()));
            None
        }
        Err(e) => return Err(e),
    };
    let names = names(m, set);
    Ok(Ok(Ready { film, told: drawn, stand, moves, names, diags, moving: loaded.moving, c: loaded.c }))
}

fn starts(show: &Show) -> Vec<f64> {
    let mut all = show.bodies.at_start();
    show.joints.iter().for_each(|j| all[j.link] = j.start);
    all
}
