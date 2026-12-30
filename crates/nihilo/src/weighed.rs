//! `mass from body`: a link weighs what its solids weigh, and nobody writes it down a second time.

use crate::made_by::SOLIDS;
use crate::solids::mass_of;
use nihilo_ir::assembly::{AssemblySpec, Step};
use nihilo_ir::machine::{Machine, Mass};
use nihilo_ir::solid::{Material, SolidSpec};
use nihilo_ir::{Diag, Diags};
use nihilo_lab::kept::{self, Kept};
use nihilo_lang::{Bodies, CompiledMachine, MachineProject};
use nihilo_solid::Solid;
use std::collections::BTreeMap;

/// A machine whose links all have a mass.
pub fn compile_machine(project: &MachineProject) -> CompiledMachine {
    let mut c = nihilo_lang::compile_machine(project);
    let waits = |m: &Machine| m.links.iter().any(|l| l.weighed.is_some());
    let Some(m) = c.machine.as_mut().filter(|m| waits(m)) else { return c };
    let wrong = c.bodies.as_ref().map(|b| weigh(m, b)).unwrap_or_default();
    if wrong.has_errors() {
        c.diags.extend(wrong);
        c.machine = None;
        return c;
    }
    // Their solids have other names in the machine around them. What is wrong with them has been said there.
    for i in c.inner.iter_mut().filter(|i| waits(&i.machine)) {
        if let Some(m) = compile_machine(&i.project).machine {
            i.machine = m;
        }
    }
    c
}

fn weigh(m: &mut Machine, b: &Bodies) -> Diags {
    let kept = Kept::made_by(b.project.build_dir(), "mass", SOLIDS);
    let mut known: BTreeMap<String, Option<Mass>> = BTreeMap::new();
    let mut out = Diags::default();
    for l in &mut m.links {
        let (Some(more), Some(body)) = (&l.weighed, &l.body) else { continue };
        let mass = known.entry(body.clone()).or_insert_with(|| match of_body(body, b, &kept) {
            Ok(mass) => Some(mass),
            Err(d) => {
                out.push(d.at_opt(l.origin.as_ref()).about(&l.name));
                None
            }
        });
        let Some(mass) = mass else { continue };
        let all = mass.and(more);
        if all.kg <= 0.0 {
            let text = format!("link {} weighs nothing, for nothing in {body} does", l.name);
            let help = "say with `and 90g at 0mm 0mm 10mm` what is there besides, or give what is bought its mass";
            out.push(Diag::error("E022", text).at_opt(l.origin.as_ref()).about(&l.name).help(help));
        }
        (l.mass_kg, l.centre_mm, l.inertia) = (all.kg, all.centre_mm, all.inertia);
    }
    out
}

/// The assemblies that a body is made of, itself the last, and all solids in them.
fn made_of<'a>(body: &str, b: &'a Bodies) -> (Vec<&'a AssemblySpec>, Vec<&'a SolidSpec>) {
    let mut names = vec![body];
    let mut together: Vec<&AssemblySpec> = Vec::new();
    // Each stands behind those that it is made of.
    for a in b.assemblies.iter().rev().filter(|a| !a.name.is_empty()) {
        if names.contains(&a.name.as_str()) {
            names.extend(a.steps.iter().filter_map(|s| if let Step::Put(p) = s { Some(p.what.as_str()) } else { None }));
            together.insert(0, a);
        }
    }
    (together, b.solids.iter().filter(|s| names.contains(&s.name.as_str())).collect())
}

fn of_body(body: &str, b: &Bodies, kept: &Kept) -> Result<Mass, Diag> {
    let (together, solids) = made_of(body, b);
    let name = kept::name(&[body, &kept::without_places(&together), &kept::without_places(&solids)]);
    if let Some(mass) = kept.get(&name) {
        return Ok(mass);
    }
    let built = solids.iter().map(|s| Ok((*s, nihilo_solid::build(s)?))).collect::<Result<Vec<(&SolidSpec, Solid)>, Diag>>()?;
    let mass = if together.is_empty() {
        built.first().and_then(|(spec, solid)| mass_of(spec, solid))
    } else {
        // What its skin covers does not change what it weighs.
        let bare: Vec<AssemblySpec> = together.iter().map(|a| AssemblySpec { skin: None, ..(*a).clone() }).collect();
        let parts: Vec<(&SolidSpec, &Solid)> = built.iter().map(|(a, b)| (*a, b)).collect();
        let (done, wrong) = nihilo_solid::assemble(&bare, &parts, Vec::new());
        match done.iter().find(|a| a.name == body) {
            Some(a) => a.mass,
            None => return Err(wrong.0.into_iter().find(Diag::is_error).unwrap_or_else(|| nobody_knows(body, &solids))),
        }
    };
    let mass = mass.ok_or_else(|| nobody_knows(body, &solids))?;
    let mass = Mass { kg: mass.kg, centre_mm: mass.centre_mm, inertia: mass.inertia };
    kept.put(&name, &mass);
    Ok(mass)
}

fn nobody_knows(body: &str, solids: &[&SolidSpec]) -> Diag {
    let quiet = solids.iter().filter(|s| s.stock.is_none() && Material::named(&s.material).is_none());
    let names: Vec<&str> = quiet.map(|s| s.name.as_str()).collect();
    let of = if names.is_empty() { String::new() } else { format!(": {} has no material", names.join(", ")) };
    Diag::error("E022", format!("nobody knows what {body} weighs{of}")).help("give each solid its `material`, or `bought` with a mass")
}
