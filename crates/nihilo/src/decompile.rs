//! `nihilo decompile`

use crate::{Context, Done, Outcome};
use nihilo_ir::{Diag, Diags};
use serde_json::json;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Decompile {
    /// Gerber, drill, BOM and placement files, archives or directories with them
    #[arg(required = true)]
    files: Vec<PathBuf>,
    /// Directory for the new project; it must not hold one yet
    #[arg(long, short, value_name = "DIR")]
    out: PathBuf,
}

impl Decompile {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let out = ctx.dir.join(&self.out);
        if out.join(nihilo_lang::MANIFEST_FILE).exists() {
            let d = Diag::error("E001", format!("{} already holds a project", out.display())).help("choose another directory");
            return Err(d.into());
        }
        let mut files = Vec::new();
        for path in &self.files {
            read(&ctx.dir.join(path), &mut files)?;
        }
        // The packages of a project count when the command is given within one.
        let project = ctx.project().unwrap_or_else(|_| nihilo_lang::Project::detached());
        ctx.watch().say("reading the board");
        let found = nihilo_decompile::decompile(&files, &project.registry)?;
        for (name, bytes) in &found.project {
            let path = out.join(name);
            let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, bytes));
            made.map_err(|e| Diags::from(Diag::error("T001", format!("cannot write {}: {e}", path.display()))))?;
        }
        let names: Vec<&str> = found.project.iter().map(|(n, _)| n.as_str()).collect();
        let text = format!("{}: {}\n\nnext: answer the questions in the source, then `nihilo check`\n", out.display(), names.join(", "));
        let sources = found.project.iter().filter_map(|(n, b)| Some((n.clone(), String::from_utf8(b.clone()).ok()?))).collect();
        Ok(Outcome { diags: found.notes, sources, text, result: json!({ "root": out, "files": names }), ..Outcome::default() })
    }
}

/// Files with their names, those of directories included.
fn read(path: &Path, files: &mut Vec<(String, Vec<u8>)>) -> Result<(), Diags> {
    let failed = |e: std::io::Error| Diags::from(Diag::error("T001", format!("cannot read {}: {e}", path.display())));
    if path.is_dir() {
        let mut inside: Vec<PathBuf> = std::fs::read_dir(path).map_err(failed)?.flatten().map(|e| e.path()).collect();
        inside.sort();
        return inside.iter().try_for_each(|p| read(p, files));
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    files.push((name, std::fs::read(path).map_err(failed)?));
    Ok(())
}
