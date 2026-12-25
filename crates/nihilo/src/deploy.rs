//! `nihilo deploy`: makes sure that what is about to be ordered is what was
//! verified, and tells a person what is left to do. It orders nothing.

use crate::package::{DIR, MANIFEST, Manifest, Source, changed, foreign, of_station, sha256, source_state};
use crate::{Context, Done, Outcome};
use nihilo_ir::*;
use nihilo_lang::{Found, Project};
use serde_json::json;
use std::fmt::Write as _;
use std::path::Path;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Deploy {}

impl Deploy {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let project = match Found::load(&ctx.dir)? {
            Found::Machine(m) => return crate::whole::deploy(&m),
            Found::Device(p) => *p,
        };
        let dir = project.build_dir().join(DIR);
        let (m, diags) = verified(&project)?;
        if diags.has_errors() {
            return Ok(Outcome { diags, text: "not ready to be ordered\n".into(), ..Outcome::default() });
        }

        let cost: Option<CostReport> = std::fs::read(dir.join("report/cost.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let each = cost.as_ref().map(|c| c.total_usd);
        let mut text = format!("{} {}, {} pieces", m.device, m.version, m.quantity);
        if let Some(each) = each {
            let _ = write!(
                text,
                ", {each:.2} USD each, about {:.0} USD together without shipping, customs and taxes",
                each * f64::from(m.quantity)
            );
        }
        let _ = write!(
            text,
            "\n{} files in build/fab are as they were made, and the source has not changed since\n\n\
             Nothing has been ordered. This costs money, so a person decides: read build/fab/order.md,\n\
             compare the previews of the factory with it, and order there.\n",
            m.files.len()
        );
        let result = json!({
            "device": m.device, "version": m.version, "quantity": m.quantity, "usd_each": each,
            "package": "build/fab", "manifest_sha256": sha256(&std::fs::read(dir.join(MANIFEST)).unwrap_or_default()),
            "state": "waiting for a person",
        });
        Ok(Outcome { diags, text, result, ..Outcome::default() })
    }
}

/// The package of a device, and what speaks against ordering it.
pub fn verified(project: &Project) -> Result<(Manifest, Diags), Diags> {
    let (m, mut diags) = compared(&project.build_dir(), || source_state(project))?;
    if nihilo_lang::compile(project).lock != project.lock {
        let text = "the packages of parts are not those in nihilo.lock, from which the package was made";
        diags.push(Diag::error("F040", text).help("run `nihilo fab` again, so that what is ordered is what was verified"));
    }
    if let Some(what) = &m.lacks {
        let help = "`nihilo fab` adds it. The board does not depend on it and can be ordered meanwhile";
        diags.push(Diag::warning("F040", format!("build/fab holds the board, {what}")).help(help));
    }
    Ok((m, diags))
}

/// The package below `build`, and whether it is whole and was made from this source.
pub fn compared(build: &Path, now: impl FnOnce() -> Result<Source, Diags>) -> Result<(Manifest, Diags), Diags> {
    let dir = build.join(DIR);
    let Some(m) = std::fs::read(dir.join(MANIFEST)).ok().and_then(|b| serde_json::from_slice::<Manifest>(&b).ok()) else {
        return Err(Diag::error("F040", "there is no package in build/fab").help("run `nihilo fab`").into());
    };
    let mut diags = damaged(&dir, &m);
    let now = now()?;
    let changed = changed(&m.source, &now);
    if !changed.is_empty() {
        let text = format!("the source changed after the package was made: {}", changed.join(", "));
        diags.push(Diag::error("F040", text).help("run `nihilo fab` again, so that what is ordered is what was verified"));
    }
    Ok((m, diags))
}

/// Files that are gone, not what the manifest says, or unknown to it.
pub fn damaged(dir: &Path, m: &Manifest) -> Diags {
    let mut out = Diags::default();
    if m.seal != m.sum() {
        let text = format!("{MANIFEST} was changed after it was made, or comes from an earlier Nihilo");
        out.push(Diag::error("F040", text).help("run `nihilo fab` again"));
    }
    let added = foreign(dir).unwrap_or_else(|unread| {
        out.push(unread);
        Vec::new()
    });
    for name in added.iter().filter(|name| !of_station(name)) {
        // Whoever uploads files by hand takes what lies there, but not what KiCad keeps
        // beside a board it has open.
        let ending = name.rsplit('.').next().unwrap_or_default().to_lowercase();
        let of_factory = ending.starts_with('g') || ["zip", "csv", "drl", "bin", "elf", "hex", "step", "stl"].contains(&&*ending);
        let goes_out = of_factory && ["electronics/", "firmware/", "mechanics/"].iter().any(|dir| name.starts_with(dir));
        let severity = if goes_out { Severity::Error } else { Severity::Warning };
        let text = format!("{name} does not come from Nihilo: nobody has verified it");
        out.push(Diag::new("F040", severity, text).help("move it out of build/fab"));
    }
    for f in &m.files {
        let problem = match std::fs::read(dir.join(&f.path)) {
            Ok(bytes) if sha256(&bytes) == f.sha256 => continue,
            Ok(_) => "was changed after it was made",
            Err(_) => "is missing",
        };
        out.push(Diag::error("F040", format!("{} {problem}", f.path)).help("run `nihilo fab` again"));
    }
    out
}
