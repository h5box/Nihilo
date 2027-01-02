//! Front end of the Nihilo compiler: project directory in, [`Design`] out.
//!
//! ```no_run
//! let project = nihilo_lang::Project::load(std::path::Path::new(".")).unwrap();
//! let result = nihilo_lang::compile(&project);
//! if let Some(design) = &result.design {
//!     println!("{} parts, {} nets", design.parts.len(), design.nets.len());
//! }
//! ```
#![deny(clippy::disallowed_methods)]

mod api;
mod assembly;
mod device;
mod elab;
mod family;
mod gear;
mod infer;
mod inspect;
mod lands;
mod lens;
mod machine;
mod netlist;
pub mod parser;
mod partdef;
pub mod pins;
mod prices;
mod project;
mod read;
mod registry;
mod safety;
mod scenario;
mod sides;
mod solid;

pub use api::API;
pub use inspect::{ModuleInfo, ModulePort, PackageInfo, ParamInfo, PartInfo, RowInfo, brief, describe, describe_all};
pub use machine::{Bodies, CompiledMachine, Used, compile_machine, machine_action};
pub use prices::{PRICES_FILE, Prices};
pub use project::{
    BOARD_FILE, COPPER_FILE, DeviceSection, FROM_PROJECT, FirmwareMemory, FirmwareSection, Found, LOCK_FILE, LOCK_FORMAT, Lock,
    LockedPackage, MANIFEST_FILE, MachineProject, MachineSection, Manifest, Project, real_path, replace_file, touch,
};
pub use read::{closest, distance};
pub use registry::{Package, Registry, TESTS, read_file};
pub use scenario::action;

use nihilo_ir::{Design, Diag, Diags};
use std::collections::BTreeMap;

pub struct Compiled {
    /// Present when nothing is wrong but the assignment of firmware (C050).
    pub design: Option<Design>,
    /// The parts that carry load, as the source describes them. `nihilo-solid` makes them.
    pub solids: Vec<nihilo_ir::solid::SolidSpec>,
    pub gears: Vec<nihilo_ir::gear::Cycloid>,
    /// How the solids go together; each comes after those that are put into it.
    pub assemblies: Vec<nihilo_ir::assembly::AssemblySpec>,
    /// What the device is called in its source.
    pub device: Option<String>,
    pub diags: Diags,
    /// Text of every source file read, by the name used in spans.
    pub sources: BTreeMap<String, String>,
    /// What the lock file should say after this build. Write it with
    /// [`Project::save_lock`] once the design is accepted.
    pub lock: Lock,
}

/// Packages that are not those with which the device was judged, all in one message: after a new program they may be many.
fn strangers(all: &[String]) -> Option<Diag> {
    const NAMED: usize = 10;
    let mut text =
        format!("{} that {LOCK_FILE} names:", if all.len() == 1 { "a package is not the one" } else { "packages are not those" });
    for one in all.iter().take(NAMED) {
        text += &format!("\n    {one}");
    }
    if all.len() > NAMED {
        text += &format!("\n    and {} more", all.len() - NAMED);
    }
    let help = "after a new version of nihilo this is usual, and nothing is broken; but what was judged before does not hold for these.\n    \
                1. `nihilo update --show` lists what is different and writes nothing\n    \
                2. `nihilo update` takes it; the pins stay\n    \
                3. judge anew: check, sim, redteam, fab\n  \
                To keep the old content, install the version of nihilo that the lock file names under `from` again: \
                NIHILO_VERSION tells install.sh and install.ps1 which";
    (!all.is_empty()).then(|| Diag::error("E012", text).help(help))
}

/// Compiles a project's hardware source.
pub fn compile(project: &Project) -> Compiled {
    compile_with(project, BTreeMap::new())
}

/// With other arguments for parts of the `harness`, by their paths.
pub(crate) fn compile_with(project: &Project, given: BTreeMap<String, Vec<parser::Arg>>) -> Compiled {
    let mut e = elab::Elab::new(project);
    e.given = given;
    e.run();
    let gears = e.gears();
    let solids = e.solids(&gears);
    let assemblies = e.assemblies(&solids);
    device::finish_board(&mut e.board, &e.stated, &mut e.diags);

    let mut design = None;
    if !e.diags.has_errors() {
        // Report shorts on what the user wrote, before inference adds to it.
        let mut shorts = Diags::default();
        let g = netlist::group(&e, Some(&mut shorts));
        if g.ground().is_none() {
            shorts.push(
                Diag::error("E022", "the device has no ground net")
                    .help("declare it with `net GND ground` and wire every ground pin to it"),
            );
        }
        netlist::name_clashes(&e, &g, &mut shorts);
        let ok = !shorts.has_errors();
        e.diags.extend(shorts);
        if ok {
            let mut inferred = infer::infer(&mut e);
            e.apply_values(true);
            e.say_changes(&mut inferred.notes);
            e.apply_places(true);
            let g = netlist::group(&e, None);
            if let Some(mut d) = netlist::build(&mut e, g) {
                device::deferred(&mut e, &mut d);
                let sources = std::mem::take(&mut e.sources);
                let (all, beginnings) = (std::mem::take(&mut e.scenarios), std::mem::take(&mut e.beginnings));
                let mut all = read::with_beginnings(all, beginnings, &mut e.diags);
                read::with_files(&mut all, &|file| project.bytes(file), &mut e.diags);
                for n in all {
                    let text = |s: &nihilo_ir::Span| scenario::source_text(&sources, s);
                    if let Some(s) = scenario::scenario(&n, &d, text, &mut e.diags) {
                        if d.stories().any(|x| x.name == s.name) {
                            e.diags.push(Diag::error("E041", format!("scenario {} is defined twice", s.name)).at_opt(s.origin.as_ref()));
                        }
                        if s.cuts.is_empty() { &mut d.scenarios } else { &mut d.torn }.push(s);
                    }
                }
                device::lasting(&d, &mut e.diags);
                read::said_once(&mut e.diags);
                if let Some(n) = e.safety.take() {
                    d.safety = Some(safety::safety(&n, &d, |s| scenario::source_text(&sources, s), &mut e.diags));
                }
                e.sources = sources;
                inferred.notes.extend(device::finer_rules(&mut d, &e.stated));
                d.notes = inferred.notes.clone();
                design = Some(d);
            }
            for n in inferred.notes {
                e.diags.push(n);
            }
        }
    }
    if let Some(d) = strangers(&e.strange) {
        e.diags.0.insert(0, d);
    }
    if e.diags.has_errors() {
        design = None;
    }
    if let Some(d) = &mut design {
        d.firmware = netlist::firmware(&project.manifest, d, &mut e.diags);
    }
    let mut lock = Lock { packages: e.locked.clone(), ..Lock::default() };
    if let Some(d) = &design {
        for f in &d.functions {
            let def = d.def(f.part);
            let pin = |role: &String| f.pins.iter().find(|(r, _)| r == role).map_or(elab::NO_PIN, |(_, p)| &def.pins[*p].name);
            let roles = def.functions.iter().find(|x| x.interface == f.interface).map_or(&[][..], |x| &x.roles);
            let names = roles.iter().map(|role| pin(role).to_string()).collect();
            lock.pins.insert(format!("{}.{}", d.parts[f.part].path, f.label), names);
        }
    }
    let device = e.device_name.map(|w| w.text);
    Compiled { design, solids, gears, assemblies, device, diags: e.diags, sources: e.sources, lock }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new program brings dozens of other packages, and that is one thing to know and to do.
    #[test]
    fn one_message_names_all_packages_that_are_others() {
        let all: Vec<String> = (0..17).map(|i| format!("sensor/s{i} (1.0.0 of nihilo 0.1.0, now 1.1.0)")).collect();
        assert!(strangers(&[]).is_none());
        for (many, lines, last) in [(1, 2, "    sensor/s0 ("), (10, 11, "    sensor/s9 ("), (17, 12, "    and 7 more")] {
            let told = strangers(&all[..many]).unwrap();
            let text: Vec<&str> = told.message.lines().collect();
            assert!(text.len() == lines && text[lines - 1].starts_with(last), "{}", told.message);
        }
    }
}
