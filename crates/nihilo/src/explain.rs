//! `nihilo explain`: everything an agent has to look up, without a browser.

use crate::{Context, Done, Outcome, card, fail};
use nihilo_ir::Diag;
use nihilo_lang::{Project, brief, describe};
use serde_json::json;
use std::fmt::Write as _;

const DIAGNOSTICS: &str = include_str!("../../../docs/DIAGNOSTICS.md");

struct Topic {
    name: &'static str,
    /// Where the text stands in the repository of Nihilo, which its users do not have.
    file: &'static str,
    about: &'static str,
    text: &'static str,
}

const TOPICS: &[Topic] = &[
    Topic {
        name: "workflow",
        file: "crates/nihilo/templates/blank/AGENTS.md",
        about: "from a wish to a device, step by step",
        text: include_str!("../templates/blank/AGENTS.md"),
    },
    Topic { name: "language", file: "docs/LANGUAGE.md", about: "the source language", text: include_str!("../../../docs/LANGUAGE.md") },
    Topic {
        name: "hal",
        file: "crates/nihilo-native/fw/hal.h",
        about: "what firmware and drivers can call",
        text: include_str!("../../nihilo-native/fw/hal.h"),
    },
    Topic {
        name: "model",
        file: "crates/nihilo-native/rt/nh_model.h",
        about: "what the behaviour of a part of your own is written against",
        text: include_str!("../../nihilo-native/rt/nh_model.h"),
    },
    Topic {
        name: "circuit",
        file: "crates/nihilo-native/rt/analog.md",
        about: "the equations of every circuit element",
        text: include_str!("../../nihilo-native/rt/analog.md"),
    },
    Topic {
        name: "fab",
        file: "docs/FAB.md",
        about: "how board, enclosure and order files are made",
        text: include_str!("../../../docs/FAB.md"),
    },
    Topic {
        name: "physics",
        file: "docs/PHYSICS.md",
        about: "heat, copper, edges and emissions, and how far to trust them",
        text: include_str!("../../../docs/PHYSICS.md"),
    },
    Topic {
        name: "diagnostics",
        file: "docs/DIAGNOSTICS.md",
        about: "all codes in one line each; one letter or digit narrows them down: `nihilo explain F01`",
        text: DIAGNOSTICS,
    },
    Topic { name: "status", file: "docs/STATUS.md", about: "what a green run does not say", text: include_str!("../../../docs/STATUS.md") },
];

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Explain {
    /// A code (C013), the beginning of codes (C), a package (sensor/sht40), a type (Sht40), a word of the language or a function (expect, hal_pwm), or a topic (workflow, language, hal, model, circuit, fab, physics, diagnostics, status); nothing lists what there is
    #[serde(default)]
    what: Option<String>,
}

impl Explain {
    pub fn run(&self, ctx: &mut Context) -> Done {
        // Inside a project its own packages count too.
        let project = ctx.project().unwrap_or_else(|_| Project::detached());
        let Some(what) = &self.what else { return Ok(contents(&project)) };
        let text = TOPICS.iter().find(|t| t.is(what)).map(Topic::read).or_else(|| code(&what.to_uppercase()).map(readable));
        if let Some(text) = text.or_else(|| codes(&what.to_uppercase())) {
            return Ok(Outcome { result: json!({ "text": text }), text, ..Outcome::default() });
        }
        let path = match project.registry.get(what) {
            Some(p) => Some(p.path.clone()),
            None => package_of(&project, what),
        };
        let Some(path) = path else {
            let Some(text) = passages(what) else {
                let help = "run `nihilo explain` without arguments for a list";
                return fail(Diag::error("E010", format!("nothing is known about `{what}`")).help(help));
            };
            return Ok(Outcome { result: json!({ "text": text }), text, ..Outcome::default() });
        };
        let info = describe(&project, &path)?;
        let text = card::package(&info, &project.registry);
        Ok(Outcome { text, result: json!(info), ..Outcome::default() })
    }
}

impl Topic {
    /// People ask for `hal.h` as well.
    fn is(&self, what: &str) -> bool {
        self.name == what || self.file.rsplit('/').next() == Some(what)
    }

    fn read(&self) -> String {
        if self.text != DIAGNOSTICS {
            return readable(self.text);
        }
        let head = DIAGNOSTICS.split("\n## ").next().unwrap_or_default();
        format!("{}\n{}", readable(head), codes("").unwrap_or_default())
    }
}

/// A text with commands in place of files that only the repository of Nihilo has.
fn readable(text: &str) -> String {
    let mut text = text.to_string();
    for t in TOPICS.iter().filter(|t| t.name != "workflow") {
        let (file, command) = (t.file.rsplit('/').next().unwrap_or(t.file), format!("`nihilo explain {}`", t.name));
        for named in [format!("[{file}]({file})"), format!("`{}`", t.file), t.file.to_string()] {
            text = text.replace(&named, &command);
        }
    }
    text
}

/// What the references say about a word of the language, a function of the firmware's
/// library or one of the models: the paragraphs and examples that use it.
fn passages(what: &str) -> Option<String> {
    let mut text = String::new();
    for t in TOPICS.iter().filter(|t| ["language", "hal", "model"].contains(&t.name)) {
        let mut found = String::new();
        let mut heading = "";
        for block in blocks(t.text) {
            if block.starts_with('#') && t.file.ends_with(".md") {
                heading = block;
            } else if uses(block, what, t.file.ends_with(".h")) {
                let above = std::mem::take(&mut heading);
                let _ = write!(found, "{above}{}{block}\n\n", if above.is_empty() { "" } else { "\n\n" });
            }
        }
        if !found.is_empty() {
            let _ = write!(text, "from `nihilo explain {}`:\n\n{found}", t.name);
        }
    }
    (!text.is_empty()).then(|| readable(text.trim_end()) + "\n")
}

/// Paragraphs, headings and whole examples.
fn blocks(text: &str) -> Vec<&str> {
    let mut all = Vec::new();
    let (mut start, mut at, mut fenced) = (0, 0, false);
    for line in text.split_inclusive('\n') {
        fenced ^= line.starts_with("```");
        if line.trim().is_empty() && !fenced {
            all.push(text[start..at].trim_end());
            start = at + line.len();
        }
        at += line.len();
    }
    all.push(text[start..].trim_end());
    all.retain(|b| !b.is_empty());
    all
}

/// Whether all these words stand in the code of a block; the rest of a text is prose.
fn uses(block: &str, words: &str, is_code: bool) -> bool {
    let is_part = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    let code: Vec<&str> = if is_code || block.starts_with("```") { vec![block] } else { block.split('`').skip(1).step_by(2).collect() };
    let there = |w: &str| code.iter().any(|c| c.split(|c| !is_part(c)).any(|x| x == w));
    let mut words = words.split(|c| !is_part(c)).filter(|w| !w.is_empty()).peekable();
    words.peek().is_some() && words.all(there)
}

/// A line for every code that begins like this, under the headings of the reference.
fn codes(beginning: &str) -> Option<String> {
    let (letter, digits) = beginning.split_at_checked(1).unwrap_or_default();
    if beginning.len() > 3 || !letter.chars().chain(digits.chars()).zip([true, false, false]).all(|(c, first)| first != c.is_ascii_digit())
    {
        return None;
    }
    let mut text = String::new();
    let mut heading = "";
    for line in DIAGNOSTICS.lines() {
        if let Some(name) = line.strip_prefix("## ") {
            heading = name;
        } else if let Some((code, about)) = line.strip_prefix("### ").filter(|l| l.starts_with(beginning)).and_then(|l| l.split_once(" - "))
        {
            if !heading.is_empty() {
                let _ = writeln!(text, "{}{}", if text.is_empty() { "" } else { "\n" }, std::mem::take(&mut heading));
            }
            let _ = writeln!(text, "  {code}  {about}");
        }
    }
    (!text.is_empty()).then(|| text + "\n`nihilo explain <code>` tells what one means and what to do.\n")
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
    for t in TOPICS {
        let _ = writeln!(text, "  {:22} {}", t.name, t.about);
    }
    let (list, packages) = packages(project);
    text.push_str("\npackages\n");
    text.push_str(&list);
    text.push_str("\n`nihilo explain <name>` shows one of these, or a diagnostic code such as C013.\n");
    let topics: Vec<&str> = TOPICS.iter().map(|t| t.name).collect();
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

    /// Whoever installs the program has no documents beside it.
    #[test]
    fn no_text_points_to_a_file_that_users_do_not_have() {
        // In every project and package.
        let there = ["AGENTS.md", "order.md", "report.md", "jig.md"];
        let mut wrong = Vec::new();
        for t in TOPICS {
            let text = if t.text == DIAGNOSTICS { readable(t.text) } else { t.read() };
            for (i, _) in text.match_indices(".md") {
                let name: String = text[..i].chars().rev().take_while(|c| c.is_ascii_alphanumeric() || "/_-".contains(*c)).collect();
                let name = name.chars().rev().collect::<String>() + ".md";
                if !there.iter().any(|t| name.ends_with(t)) {
                    wrong.push(format!("{}: {name}", t.name));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn codes_are_listed_by_their_beginning() {
        let all = codes("").unwrap();
        let count = |text: &str| text.lines().filter(|l| l.starts_with("  ")).count();
        assert_eq!(count(&all), DIAGNOSTICS.matches("\n### ").count());
        let layout = codes("F0").unwrap();
        assert!(layout.starts_with("Layout, enclosure, physics\n  F001  "), "{layout}");
        assert!(count(&layout) > 5 && count(&layout) < count(&codes("F").unwrap()) + 1);
        assert!(!layout.contains("  M0") && layout.len() < 3000, "{layout}");
        for none in ["X", "C0131", "0", "CC", "\u{fc}"] {
            assert_eq!(codes(none), None, "{none}");
        }
    }

    #[test]
    fn words_are_explained_by_the_passages_that_use_them() {
        let found = |what: &str| passages(what).unwrap_or_else(|| panic!("nothing about {what}"));
        for (word, section) in [
            ("expect", "## Scenarios"),
            ("lit", "## Scenarios"),
            ("enclosure", "### Enclosure, limits, search"),
            ("opening", "## Packages"),
            ("place", "### Board"),
        ] {
            let text = found(word);
            assert!(text.starts_with("from `nihilo explain language`:\n\n") && text.contains(section), "{word}: {text}");
            assert!(text.len() < 12_000, "{word}: {} bytes", text.len());
        }
        assert!(found("expect lit").len() < found("expect").len());
        assert!(found("hal_millis").contains("from `nihilo explain hal`"));
        assert!(found("nh_wake_at").contains("from `nihilo explain model`"));
        for none in ["lorem", "", " ", "`"] {
            assert_eq!(passages(none), None, "{none:?}");
        }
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
