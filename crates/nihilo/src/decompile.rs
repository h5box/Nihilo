//! `nihilo decompile`

use crate::{Context, Done, Outcome};
use nihilo_decompile::{MAX_FILE, MAX_FILES, Recovered};
use nihilo_ir::{Diag, Diags};
use serde_json::{Value, json};
use std::fmt::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Decompile {
    /// What a factory got: Gerber and drill files, parts and placement lists, firmware; archives and directories too
    #[arg(required = true)]
    files: Vec<PathBuf>,
    /// Directory for the new project; it must not hold one yet
    #[arg(long, short, value_name = "DIR")]
    out: PathBuf,
}

/// Words that the new source marks its doubts with.
const QUESTION: &str = "QUESTION";
const ASSUMED: &str = "ASSUMED";

impl Decompile {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let out = ctx.dir.join(&self.out);
        if out.join(nihilo_lang::MANIFEST_FILE).exists() {
            let d = Diag::error("E001", format!("{} already holds a project", out.display())).help("choose another directory");
            return Err(d.into());
        }
        let mut given = Given::default();
        for path in &self.files {
            let path = ctx.dir.join(path);
            let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
            given.read(&path, name)?;
        }
        // The packages of a project count when the command is given within one.
        let project = ctx.project().unwrap_or_else(|_| nihilo_lang::Project::detached());
        ctx.watch().say("reading the board");
        let read = nihilo_decompile::decompile(&given.files, &project.registry);
        let found = read.map_err(|mut errors| {
            errors.extend(given.refused.clone());
            errors
        })?;
        for (name, bytes) in &found.project {
            let path = out.join(name);
            let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, bytes));
            made.map_err(|e| Diags::from(Diag::error("T001", format!("cannot write {}: {e}", path.display()))))?;
        }
        let names: Vec<&str> = found.project.iter().map(|(n, _)| n.as_str()).collect();
        let (questions, assumed) = (marked(&found, QUESTION), marked(&found, ASSUMED));
        let result = json!({ "root": out, "files": names, "questions": questions, "assumed": assumed });
        let text = summary(&out, &names, &questions, assumed.len());
        let sources = found.project.iter().filter_map(|(n, b)| Some((n.clone(), String::from_utf8(b.clone()).ok()?))).collect();
        let mut diags = given.refused;
        diags.extend(found.notes);
        Ok(Outcome { diags, sources, text, result, ..Outcome::default() })
    }
}

/// Lines of the new source that hold a mark, with file and number.
fn marked(found: &Recovered, mark: &str) -> Vec<Value> {
    let mut out = Vec::new();
    for (file, data) in &found.project {
        let Ok(text) = std::str::from_utf8(data) else { continue };
        for (i, line) in text.lines().enumerate() {
            if let Some((_, what)) = line.split_once(&format!("// {mark}")) {
                out.push(json!({ "file": file, "line": i + 1, "text": what.trim_start_matches(':').trim() }));
            }
        }
    }
    out
}

fn summary(out: &Path, names: &[&str], questions: &[Value], assumed: usize) -> String {
    let mut text = format!("{}:\n", out.display());
    for n in names {
        let _ = writeln!(text, "  {n}");
    }
    let count = |n: usize, what: &str| if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") };
    let _ = writeln!(text, "\n{} and {} marked in the source", count(questions.len(), "question"), count(assumed, "assumption"));
    for q in questions.iter().take(10) {
        let _ = writeln!(text, "  {}:{}: {}", q["file"].as_str().unwrap_or(""), q["line"], q["text"].as_str().unwrap_or(""));
    }
    if questions.len() > 10 {
        let _ = writeln!(text, "  ... search for {QUESTION}");
    }
    let next = if questions.is_empty() { "compare the source with the old board" } else { "answer the questions in the source" };
    let _ = writeln!(text, "\nnext: {next}, then `nihilo check`");
    text
}

/// Files with their paths, those of directories included.
#[derive(Default)]
struct Given {
    files: Vec<(String, Vec<u8>)>,
    /// What is far too large is not even read.
    refused: Diags,
}

impl Given {
    fn read(&mut self, path: &Path, name: String) -> Result<(), Diags> {
        let failed = |e: std::io::Error| Diags::from(Diag::error("T001", format!("cannot read {}: {e}", path.display())));
        let about = std::fs::metadata(path).map_err(failed)?;
        if about.is_dir() {
            let mut inside: Vec<PathBuf> = std::fs::read_dir(path).map_err(failed)?.flatten().map(|e| e.path()).collect();
            inside.sort();
            for p in inside {
                let file = p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
                // Links may lead in circles, and an earlier result is no factory file.
                let skip = file.starts_with('.') || p.is_symlink() && p.is_dir() || p.join(nihilo_lang::MANIFEST_FILE).exists();
                if !skip && self.files.len() <= MAX_FILES {
                    self.read(&p, format!("{name}/{file}"))?;
                }
            }
            return Ok(());
        }
        if about.len() > MAX_FILE as u64 {
            let text = format!("`{name}` has {} MB, too much for a file of a board", about.len() >> 20);
            self.refused.push(Diag::warning("D002", text).help("leave it out if it does not belong to the board"));
            return Ok(());
        }
        self.files.push((name, std::fs::read(path).map_err(failed)?));
        Ok(())
    }
}
