//! Machines made of sources that stand in a test.

use nihilo_ir::Fidelity;
use nihilo_ir::machine::{Machine, MachineAction, MachineScenario, MachineStep};
use nihilo_lang::{Found, Project, compile_machine};
use nihilo_native::{Played, RunOptions, Stand};
use std::path::{Path, PathBuf};

pub struct Made {
    pub machine: Machine,
    pub stand: Stand,
}

pub fn made(root: &Path) -> Made {
    let Ok(Found::Machine(p)) = Found::load(root) else { panic!("{} is no machine", root.display()) };
    let c = compile_machine(&p);
    let said = || {
        c.diags
            .0
            .iter()
            .chain(c.devices.iter().flat_map(|u| &u.compiled.diags.0))
            .filter(|d| d.severity == nihilo_ir::Severity::Error)
            .collect::<Vec<_>>()
    };
    let machine = c.machine.clone().unwrap_or_else(|| panic!("{:#?}", said()));
    let projects: Vec<&Project> = c.devices.iter().map(|u| &u.project).collect();
    let stand = Stand::build(&machine, &p.root, &projects).unwrap_or_else(|e| panic!("{:#?}", e.0));
    Made { machine, stand }
}

/// Files of a project, by their path.
#[allow(dead_code)]
pub fn written(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    for (path, text) in files {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    root
}

impl Made {
    pub fn play(&self, sc: &MachineScenario, f: Fidelity, waves: &[&str]) -> Played {
        let waves = waves.iter().map(|n| self.stand.whole.design.net_by_name(n).unwrap()).collect();
        let mut s = self.stand.start(f).unwrap();
        self.stand.play(&mut s, sc, &RunOptions { waves, ..RunOptions::default() }).unwrap()
    }

    /// A scenario in which something else happens too.
    #[allow(dead_code)]
    pub fn with(&self, name: &str, more: &[(f64, MachineAction)]) -> MachineScenario {
        let mut sc = self.machine.scenarios.iter().find(|s| s.name == name).unwrap().clone();
        sc.steps.extend(more.iter().map(|(at, action)| MachineStep { at: *at, action: action.clone() }));
        sc.steps.sort_by(|a, b| a.at.total_cmp(&b.at));
        sc
    }
}

#[allow(dead_code)]
pub fn cut(cable: usize, wire: Option<usize>, hold: Option<f64>) -> MachineAction {
    MachineAction::Cut { cable, wire, hold }
}
