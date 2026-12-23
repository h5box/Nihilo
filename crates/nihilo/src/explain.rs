//! `nihilo explain`: everything an agent has to look up, without a browser.

use crate::{Context, Done, Outcome, card, fail};
use nihilo_ir::Diag;
use nihilo_lang::{Project, brief, describe};
use serde_json::json;
use std::fmt::Write as _;

const DIAGNOSTICS: &str = include_str!("../../../docs/DIAGNOSTICS.md");
const TOPICS: &[(&str, &str, &str)] = &[
    ("workflow", "from a wish to a device, step by step", include_str!("../templates/blank/AGENTS.md")),
    ("language", "the source language", include_str!("../../../docs/LANGUAGE.md")),
    ("diagnostics", "every message with its meaning and remedy", DIAGNOSTICS),
    ("status", "what a green run does not say", include_str!("../../../docs/STATUS.md")),
];

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Explain {
    /// A code (C013), a package (sensor/sht40), a type (Sht40) or a topic (workflow, language, diagnostics, status); nothing lists what there is
    #[serde(default)]
    what: Option<String>,
}

impl Explain {
    pub fn run(&self, ctx: &mut Context) -> Done {
        // Inside a project its own packages count too.
        let project = ctx.project().unwrap_or_else(|_| Project::detached());
        let Some(what) = &self.what else { return Ok(contents(&project)) };
        if let Some((_, _, text)) = TOPICS.iter().find(|(name, _, _)| name == what) {
            return Ok(Outcome { text: text.to_string(), result: json!({ "text": text }), ..Outcome::default() });
        }
        if let Some(text) = code(&what.to_uppercase()) {
            return Ok(Outcome { text: format!("{text}\n"), result: json!({ "text": text }), ..Outcome::default() });
        }
        let path = match project.registry.get(what) {
            Some(p) => Some(p.path.clone()),
            None => package_of(&project, what),
        };
        let Some(path) = path else {
            return fail(
                Diag::error("E010", format!("nothing is known about `{what}`")).help("run `nihilo explain` without arguments for a list"),
            );
        };
        let info = describe(&project, &path)?;
        let text = card::package(&info, &project.registry);
        Ok(Outcome { text, result: json!(info), ..Outcome::default() })
    }
}

/// The section of the diagnostics reference about one code.
fn code(code: &str) -> Option<&'static str> {
    let start = DIAGNOSTICS.find(&format!("\n### {code} "))? + 1;
    let rest = &DIAGNOSTICS[start..];
    let end = rest[4..].find("\n#").map_or(rest.len(), |e| e + 4);
    Some(rest[..end].trim_end())
}

/// The package that defines a type.
fn package_of(project: &Project, ty: &str) -> Option<String> {
    let mut paths = project.registry.paths();
    paths.find(|p| describe(project, p).is_ok_and(|i| i.types().any(|t| t == ty))).map(str::to_string)
}

fn contents(project: &Project) -> Outcome {
    let mut text = String::from("topics\n");
    for (name, about, _) in TOPICS {
        let _ = writeln!(text, "  {name:22} {about}");
    }
    let (list, packages) = packages(project);
    text.push_str("\npackages\n");
    text.push_str(&list);
    text.push_str("\n`nihilo explain <name>` shows one of these, or a diagnostic code such as C013.\n");
    let topics: Vec<&str> = TOPICS.iter().map(|t| t.0).collect();
    Outcome { text, result: json!({ "topics": topics, "packages": packages }), ..Outcome::default() }
}

/// Every package with one line about it.
pub fn packages(project: &Project) -> (String, serde_json::Value) {
    let mut text = String::new();
    let mut all = serde_json::Map::new();
    for path in project.registry.paths() {
        let about = project.registry.get(path).and_then(|p| p.text("package.nhl")).map(brief).unwrap_or_default();
        let _ = writeln!(text, "  {path:22} {about}");
        all.insert(path.into(), about.into());
    }
    (text, all.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    /// Path and text of the files below a directory of the repository that are
    /// neither tests nor built.
    fn files(dir: &str, extensions: &[&str]) -> Vec<(PathBuf, String)> {
        let mut dirs = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(dir)];
        let mut all = Vec::new();
        while let Some(dir) = dirs.pop() {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let path = e.path();
                if path.is_dir() {
                    if !path.ends_with("tests") && !path.ends_with("target") && !path.ends_with("build") {
                        dirs.push(path);
                    }
                } else if path.extension().is_some_and(|x| extensions.iter().any(|e| x == *e)) {
                    let text = std::fs::read_to_string(&path).unwrap();
                    let text = text.split("#[cfg(test)]\nmod tests {").next().unwrap().to_string();
                    all.push((path, text));
                }
            }
        }
        all
    }

    /// Whatever a text tells somebody to run can be run.
    #[test]
    fn every_command_that_is_named_exists() {
        // `mcp` serves the others.
        let commands: Vec<&str> = crate::Command::all().iter().map(|c| c.0).chain(["mcp"]).collect();
        let mut wrong = Vec::new();
        let mut seen = 0;
        let everything =
            [("docs", &["md"][..]), ("crates", &["rs", "md", "py", "nhl"]), ("registry", &["nhl", "md"]), ("examples", &["nhl", "md"])];
        for (path, text) in everything.iter().flat_map(|(dir, ext)| files(dir, ext)) {
            for (i, _) in text.match_indices("`nihilo ") {
                let word: String = text[i + 8..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
                seen += 1;
                if !word.is_empty() && !word.starts_with('-') && !commands.contains(&&word[..]) {
                    wrong.push(format!("{}: nihilo {word}", path.display()));
                }
            }
        }
        assert!(seen > 30 && wrong.is_empty(), "{seen} seen, {wrong:#?}");
    }

    /// Every code the sources can emit has a section, and no section is stale.
    #[test]
    fn every_code_is_documented() {
        let mut used = std::collections::BTreeSet::new();
        for (_, text) in files("crates", &["rs"]) {
            for (i, _) in text.match_indices('"') {
                let Some(c) = text.get(i + 1..i + 6) else { continue };
                let b = c.as_bytes();
                if b[0].is_ascii_uppercase() && b[1..4].iter().all(u8::is_ascii_digit) && b[4] == b'"' {
                    used.insert(c[..4].to_string());
                }
            }
        }
        let documented: std::collections::BTreeSet<String> =
            DIAGNOSTICS.lines().filter_map(|l| Some(l.strip_prefix("### ")?.split(' ').next()?.to_string())).collect();
        let missing: Vec<_> = used.difference(&documented).collect();
        let stale: Vec<_> = documented.difference(&used).collect();
        assert!(missing.is_empty() && stale.is_empty(), "undocumented: {missing:?}, stale: {stale:?}");
        for c in &used {
            assert!(code(c).is_some(), "{c}");
        }
    }
}
