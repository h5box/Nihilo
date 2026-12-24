//! `nihilo solids`: the parts of the source that carry load.

use crate::check::checked;
use crate::{Context, Done, Outcome};
use nihilo_ir::solid::{Made as Way, Material, SolidSpec};
use nihilo_ir::{Diag, Diags};
use nihilo_solid::Solid;
use serde_json::{Value, json};
use std::fmt::Write as _;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Solids {}

pub struct Made {
    pub spec: SolidSpec,
    pub solid: Solid,
}

/// How far the triangles for a printer lie from the solid: a tenth of what the finest one resolves.
const ERROR_MM: f64 = 0.01;

/// All solids that can be made, and what is wrong with the others.
pub fn made(specs: &[SolidSpec]) -> (Vec<Made>, Diags) {
    let mut diags = Diags::default();
    let mut out = Vec::new();
    for spec in specs {
        match nihilo_solid::build(spec) {
            Ok(solid) => out.push(Made { spec: spec.clone(), solid }),
            Err(d) => diags.push(d),
        }
    }
    (out, diags)
}

/// Its files by name.
pub fn files(m: &Made) -> Result<[(String, Vec<u8>); 2], Diags> {
    let name = &m.solid.name;
    let step = m.solid.step()?.into_bytes();
    let stl = m.solid.mesh(ERROR_MM)?.stl(name);
    Ok([(format!("{name}.step"), step), (format!("{name}.stl"), stl)])
}

/// `printed, PLA`
pub fn how(m: &Made) -> String {
    let way = match m.spec.made {
        Way::Printed => "printed",
        Way::Milled => "milled",
    };
    if m.spec.material.is_empty() { way.into() } else { format!("{way}, {}", m.spec.material) }
}

fn size(m: &Made) -> [f64; 3] {
    let (low, high) = m.solid.bounds().unwrap_or_default();
    [0, 1, 2].map(|i| ((high[i] - low[i]) * 1000.0).round() / 1000.0)
}

/// A line for each: `Bracket  60 x 40 x 60 mm, 34.10 cm3, 92.1 g, milled, 6061`
pub fn list(all: &[Made]) -> String {
    let mut out = String::new();
    for m in all {
        let [x, y, z] = size(m);
        let _ = write!(out, "  {}  {x} x {y} x {z} mm, {:.2} cm3", m.solid.name, m.solid.volume() / 1000.0);
        if let Some(of) = Material::named(&m.spec.material) {
            let _ = write!(out, ", {:.1} g", m.solid.mass(of.density).kg * 1000.0);
        }
        let _ = writeln!(out, ", {}", how(m));
    }
    out
}

pub fn numbers(all: &[Made]) -> Value {
    let one = |m: &Made| {
        let mass = Material::named(&m.spec.material).map(|of| m.solid.mass(of.density));
        json!({
            "name": m.solid.name, "size_mm": size(m), "volume_mm3": m.solid.volume(), "area_mm2": m.solid.area(),
            "centre_mm": m.solid.centre(), "material": m.spec.material, "made": m.spec.made,
            "kg": mass.map(|x| x.kg), "inertia_kgm2": mass.map(|x| x.inertia), "bought": m.spec.bought,
        })
    };
    all.iter().map(one).collect()
}

impl Solids {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let project = ctx.project()?;
        let (compiled, _) = checked(&project);
        let mut diags = compiled.diags;
        diags.0.retain(Diag::is_error);
        let (all, unmade) = made(&compiled.solids);
        diags.extend(unmade);
        let dir = project.build_dir().join("solids");
        let failed = |e: std::io::Error| Diag::error("T001", format!("cannot write {}: {e}", dir.display()));
        // What the source no longer has must not lie there as if it had.
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(failed)?;
        }
        std::fs::create_dir_all(&dir).map_err(failed)?;
        let mut written = Vec::new();
        for m in &all {
            for (name, bytes) in files(m)? {
                std::fs::write(dir.join(&name), bytes).map_err(failed)?;
                written.push(format!("build/solids/{name}"));
            }
        }
        let mut text = list(&all);
        if compiled.solids.is_empty() && !diags.has_errors() {
            text = "the source has no `solid`; `nihilo explain language` says how to write one\n".into();
        }
        for name in &written {
            let _ = writeln!(text, "wrote {name}");
        }
        Ok(Outcome {
            diags,
            sources: compiled.sources,
            text,
            result: json!({ "solids": numbers(&all), "files": written }),
            ..Outcome::default()
        })
    }
}
