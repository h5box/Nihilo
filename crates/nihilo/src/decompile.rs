//! `nihilo decompile`

use crate::{Context, Done, Outcome};
use nihilo_decompile::{MAX_FILE, MAX_FILES, MAX_TOTAL, Recovered};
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
        if let Some((name, _)) = found.project.iter().find(|(name, _)| out.join(name).exists()) {
            return Err(Diag::error("E001", format!("{} already holds {name}", out.display())).help("choose an empty directory").into());
        }
        for (name, bytes) in &found.project {
            let path = out.join(name);
            let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, bytes));
            made.map_err(|e| Diags::from(Diag::error("T001", format!("cannot write {}: {e}", path.display()))))?;
        }
        let names: Vec<&str> = found.project.iter().map(|(n, _)| n.as_str()).collect();
        let (questions, assumed) = (marked(&found, QUESTION), marked(&found, ASSUMED));
        let result = json!({ "root": crate::answered(&out), "files": names, "questions": questions, "assumed": assumed });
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
    bytes: usize,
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
        // The one that is too much is still handed over, so that its reader says so.
        if self.bytes <= MAX_TOTAL {
            self.files.push((name, nihilo_lang::read_file(path).map_err(failed)?));
            self.bytes += about.len() as usize;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, atomic::AtomicBool};

    /// A new directory that is removed in the end.
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Temp {
            let dir = std::env::temp_dir().join(format!("nihilo-decompile-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("the temporary directory is writable");
            Temp(dir)
        }
        fn write(&self, name: &str, text: &str) {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Four pads of an unknown part, two of them with holes, on a board of 20 x 10 mm.
    fn board(dir: &Temp, folder: &str) {
        let layer = |flashes: &[(i32, i32)]| {
            let at: String = flashes.iter().map(|(x, y)| format!("X{x}000000Y{y}000000D03*\n")).collect();
            format!("%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,1.5*%\nD10*\n{at}M02*\n")
        };
        let (top, plated) = (layer(&[(5, 5), (8, 5), (11, 5), (14, 5)]), layer(&[(5, 5), (8, 5)]));
        for (name, text) in [("GTL", &top), ("GTS", &top), ("GBL", &plated), ("GBS", &plated)] {
            dir.write(&format!("{folder}/old.{name}"), text);
        }
        let outline = "X0Y0D02*\nX20000000Y0D01*\nX20000000Y10000000D01*\nX0Y10000000D01*\nX0Y0D01*\n";
        dir.write(&format!("{folder}/old.GKO"), &format!("%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.1*%\nD10*\n{outline}M02*\n"));
        dir.write(&format!("{folder}/old.DRL"), "M48\nMETRIC\nT1C0.8\n%\nT1\nX5.0Y5.0\nX8.0Y5.0\nM30\n");
    }

    fn run(dir: &Temp, files: &[&str]) -> Done {
        let command = Decompile { files: files.iter().map(PathBuf::from).collect(), out: "new".into() };
        let mut ctx = Context { dir: dir.0.clone(), progress: &mut |_| {}, cancel: Arc::new(AtomicBool::new(false)) };
        command.run(&mut ctx)
    }

    #[test]
    fn a_directory_becomes_a_project() {
        let dir = Temp::new("project");
        board(&dir, "order/gerber");
        dir.write("order/.hidden", "%FSLAX46Y46*%");
        dir.write("order/letter.txt", "Please make five of these.\n");
        // An earlier result beside the files is none of them.
        dir.write("order/other/nihilo.toml", "[device]\nname = \"other\"\n");
        dir.write("order/other/old.GTL", "%FSLAX46Y46*%");
        let done = run(&dir, &["order"]).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
        assert!(done.ok(), "{}", done.render());
        assert!(done.text.contains("next: answer the questions"), "{}", done.text);
        let note = done.diags.0.iter().find(|d| d.code == "D003").expect("the letter is of no use");
        assert!(note.message.contains("letter.txt") && !note.message.contains("hidden"), "{}", note.message);
        for f in done.result["files"].as_array().unwrap() {
            assert!(dir.0.join("new").join(f.as_str().unwrap()).is_file(), "{f}");
        }
        for (mark, key) in [(QUESTION, "questions"), (ASSUMED, "assumed")] {
            for q in done.result[key].as_array().unwrap() {
                let text = std::fs::read_to_string(dir.0.join("new").join(q["file"].as_str().unwrap())).unwrap();
                let line = text.lines().nth(q["line"].as_u64().unwrap() as usize - 1).unwrap();
                assert!(line.contains(mark) && line.contains(q["text"].as_str().unwrap()), "{q}: {line}");
            }
        }
        let project = nihilo_lang::Project::load(&dir.0.join("new")).expect("the result is a project");
        let compiled = nihilo_lang::compile(&project);
        assert!(!compiled.diags.has_errors(), "{}", compiled.diags.render(&compiled.sources));
        // It is not written over, and neither is what somebody wrote there without a manifest.
        assert_eq!(run(&dir, &["order"]).unwrap_err().0[0].code, "E001");
        std::fs::remove_file(dir.0.join("new/nihilo.toml")).unwrap();
        dir.write("new/hw/main.nhl", "by hand");
        assert_eq!(run(&dir, &["order"]).unwrap_err().0[0].code, "E001");
        assert_eq!(std::fs::read_to_string(dir.0.join("new/hw/main.nhl")).unwrap(), "by hand");
        assert!(!dir.0.join("new/nihilo.toml").exists());
    }

    #[test]
    fn what_cannot_be_read_leaves_nothing_behind() {
        let dir = Temp::new("nothing");
        dir.write("empty/readme.txt", "nothing here\n");
        assert!(run(&dir, &["empty"]).unwrap_err().0.iter().any(|d| d.code == "D001"));
        assert_eq!(run(&dir, &["missing.zip"]).unwrap_err().0[0].code, "T001");
        assert!(!dir.0.join("new").exists());
    }
}
