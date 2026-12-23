//! `nihilo deploy`: makes sure that what is about to be ordered is what was
//! verified, and tells a person what is left to do. It orders nothing.

use crate::package::{DIR, MANIFEST, Manifest, sha256, source_state};
use crate::{Context, Done, Outcome};
use nihilo_ir::*;
use serde_json::json;
use std::fmt::Write as _;
use std::path::Path;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Deploy {}

impl Deploy {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let project = ctx.project()?;
        let dir = project.build_dir().join(DIR);
        let Some(m) = std::fs::read(dir.join(MANIFEST)).ok().and_then(|b| serde_json::from_slice::<Manifest>(&b).ok()) else {
            return Err(Diag::error("F040", "there is no package in build/fab").help("run `nihilo fab`").into());
        };
        let mut diags = damaged(&dir, &m);
        let now = source_state(&project)?;
        let names = now.keys().chain(m.source.keys());
        let mut changed: Vec<&str> = names.filter(|n| now.get(*n) != m.source.get(*n)).map(String::as_str).collect();
        changed.sort_unstable();
        changed.dedup();
        if !changed.is_empty() {
            let text = format!("the source changed after the package was made: {}", changed.join(", "));
            diags.push(Diag::error("F040", text).help("run `nihilo fab` again, so that what is ordered is what was verified"));
        }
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

/// Files that are gone or not what the manifest says.
fn damaged(dir: &Path, m: &Manifest) -> Diags {
    let mut out = Diags::default();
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
