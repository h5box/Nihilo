//! `nihilo explain`: everything an agent has to look up, without a browser.

use crate::{Context, Done, Outcome, card, check, fail};
use nihilo_ir::{Diag, Diags};
use nihilo_lang::{Found, Project, brief, describe};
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

/// Generated from the project at hand, so it is no fixed text.
const BOARD: &str = "board.h";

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
        text: concat!(
            include_str!("../../nihilo-native/fw/hal.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_spi.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_half.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_can.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_usb.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_motor.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_encoder.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_timer.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_store.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_sleep.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_dac.h"),
        ),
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
        name: "step",
        file: "docs/STEP.md",
        about: "how a program of yours moves the simulation on and does things to it: JSON, with an example",
        text: include_str!("../../../docs/STEP.md"),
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
    Topic {
        name: "truth",
        file: "docs/TRUTH.md",
        about: "what a real chip said to the simulation",
        text: include_str!("../../../docs/TRUTH.md"),
    },
];

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Explain {
    /// A code (C013), the beginning of codes (C), a package (sensor/sht40), a type (Sht40), a word of the language or a function (expect, hal_pwm, button_held), a command (deploy), a header firmware includes (board.h as this project generates it, hal_mcu.h, button.h), or a topic (workflow, language, hal, model, circuit, step, fab, physics, diagnostics, status, truth); nothing lists what there is
    #[serde(default)]
    what: Option<String>,
}

impl Explain {
    /// The first device of the machine here that knows this, or the standard packages. `board.h` belongs to one device.
    fn of_a_machine(&self, ctx: &Context) -> Option<Project> {
        let Ok(Found::Machine(m)) = Found::load(&ctx.dir) else { return None };
        let what = self.what.as_deref().unwrap_or_default();
        if what == BOARD {
            return None;
        }
        let devices = Found::Machine(m.clone()).devices().into_iter().filter_map(|place| Project::load(&m.root.join(place)).ok());
        let knows = |p: &Project| p.registry.get(what).is_some() || package_of(p, what).is_some() || header(p, what).is_some();
        Some(devices.into_iter().find(knows).unwrap_or_else(Project::detached))
    }

    pub fn run(&self, ctx: &mut Context) -> Done {
        // Inside a project its own packages count too.
        let (project, missing) = match ctx.project() {
            Ok(p) => (p, None),
            Err(why) => match self.of_a_machine(ctx) {
                Some(p) => (p, None),
                None => (Project::detached(), Some(why)),
            },
        };
        let Some(what) = &self.what else { return Ok(contents(&project)) };
        if what == BOARD {
            return match missing {
                None => board(&project),
                Some(why) if is_outside(&why) => fail(
                    Diag::error("E001", "board.h is made from the hardware source of a device, and here is none")
                        .help("run this in the directory of a project"),
                ),
                Some(why) => Err(why),
            };
        }
        let text = TOPICS.iter().find(|t| t.is(what)).map(Topic::read).or_else(|| code(&what.to_uppercase()).map(readable));
        if let Some(text) = text.or_else(|| codes(&what.to_uppercase())).or_else(|| header(&project, what)) {
            return Ok(Outcome { result: json!({ "text": text }), text, ..Outcome::default() });
        }
        let path = match project.registry.get(what) {
            Some(p) => Some(p.path.clone()),
            None => package_of(&project, what),
        };
        let Some(path) = path else {
            // With a slash it is the name of a package.
            if let Some(text) = passages(&project, what).filter(|_| !what.contains('/')) {
                return Ok(Outcome { result: json!({ "text": text }), text, ..Outcome::default() });
            }
            // It may well be known to the project that cannot be read.
            if let Some(why) = missing.filter(|why| !is_outside(why)) {
                return Err(why);
            }
            if let Some(text) = command(what) {
                return Ok(Outcome { result: json!({ "text": text }), text, ..Outcome::default() });
            }
            let help = "run `nihilo explain` without arguments for a list";
            return fail(Diag::error("E010", format!("nothing is known about `{what}`")).help(help));
        };
        let info = describe(&project, &path)?;
        let text = card::package(&info, &project.registry);
        Ok(Outcome { text, result: json!(info), ..Outcome::default() })
    }
}

/// What `--help` says of a command.
fn command(name: &str) -> Option<String> {
    let mut all = <crate::Command as clap::Subcommand>::augment_subcommands(clap::Command::new("nihilo"));
    all.build();
    all.find_subcommand_mut(name).filter(|_| name != "help").map(|c| c.render_long_help().to_string())
}

/// Whether there is no project at all, as against one with a mistake.
fn is_outside(why: &Diags) -> bool {
    why.0.iter().any(|d| d.code == "E001")
}

/// What the firmware of this project gets as `board.h`, or why there is none.
fn board(project: &Project) -> Done {
    let (compiled, found) = check::checked(project);
    let mut diags = compiled.diags;
    diags.extend(found);
    let text = match &compiled.design {
        None => String::new(),
        // One without firmware may get some.
        Some(d) => {
            let chips: Vec<_> = d.mcus().collect();
            let one = |chip: &usize| {
                let whose =
                    if chips.len() > 1 { format!("/* ---- for the firmware of {} ---- */\n", d.parts[*chip].path) } else { String::new() };
                whose + &nihilo_native::board_header(d, *chip)
            };
            chips.iter().map(one).collect::<Vec<_>>().join("\n")
        }
    };
    // Everything else about a device that has a `board.h` is for `check` to say.
    diags.0.retain(|d| d.is_error());
    Ok(Outcome { result: json!({ "text": text }), text, diags, sources: compiled.sources, ..Outcome::default() })
}

/// A header that comes with a part or a package.
struct Header {
    /// As firmware includes it.
    name: String,
    package: String,
    is_own: bool,
    text: String,
}

/// Those of the project's own packages first.
fn headers(project: &Project) -> Vec<Header> {
    let mut all: Vec<Header> = Vec::new();
    for path in project.registry.paths() {
        let Ok(info) = describe(project, path) else { continue };
        // What it brings without a part.
        for file in info.drivers.iter().filter(|f| f.ends_with(".h")) {
            if let Some((of, text)) = project.registry.file(path, file).and_then(|(of, name)| Some((of, of.text(name)?))) {
                let name = file.rsplit('/').next().unwrap_or(file).to_string();
                all.push(Header { is_own: project.owns(&of.path), name, text: text.into(), package: of.path.clone() });
            }
        }
        for h in info.parts.iter().flat_map(|p| nihilo_native::headers(project, &p.def)) {
            // Several packages may use the driver of one.
            if all.iter().any(|x| x.package == h.package && x.name == h.name) {
                continue;
            }
            if let Some(text) = project.registry.get(&h.package).and_then(|p| p.text(&h.file)) {
                all.push(Header { is_own: project.owns(&h.package), name: h.name, text: text.into(), package: h.package });
            }
        }
    }
    all.sort_by_key(|h| !h.is_own);
    all
}

fn header(project: &Project, name: &str) -> Option<String> {
    if !name.ends_with(".h") {
        return None;
    }
    let mut found: Vec<Header> = headers(project).into_iter().filter(|h| h.name == name).collect();
    if found.iter().any(|h| h.is_own) {
        found.retain(|h| h.is_own);
    }
    let texts: Vec<String> = found.iter().map(|h| format!("`{name}` of package {}:\n\n{}", h.package, h.text)).collect();
    (!texts.is_empty()).then(|| texts.join("\n"))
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
    // Of a link into the source only the words lead anywhere.
    while let Some(at) = text.find("](../") {
        let end = text[at..].find(')').map_or(text.len(), |n| at + n + 1);
        text.replace_range(at..end, "");
        let from = text[..at].rfind('[').unwrap_or(at);
        text.replace_range(from..(from + 1).min(at), "");
    }
    text
}

/// What the references say about a word of the language, a function of the firmware's
/// library or one of the models, and the headers that come with parts: the paragraphs and
/// examples that use it.
fn passages(project: &Project, what: &str) -> Option<String> {
    let topics = TOPICS.iter().filter(|t| ["language", "hal", "model"].contains(&t.name));
    let mut sources: Vec<(String, String, bool)> =
        topics.map(|t| (format!("`nihilo explain {}`", t.name), t.text.into(), t.file.ends_with(".h"))).collect();
    let of_parts = headers(project).into_iter();
    sources.extend(of_parts.map(|h| (format!("`nihilo explain {}`, package {}", h.name, h.package), h.text, true)));
    let mut text = String::new();
    for (origin, whole, is_code) in &sources {
        let mut found = String::new();
        let mut heading = "";
        for block in blocks(whole) {
            if block.starts_with('#') && !is_code {
                heading = block;
            } else if uses(block, what, *is_code) {
                let above = std::mem::take(&mut heading);
                let _ = write!(found, "{above}{}{block}\n\n", if above.is_empty() { "" } else { "\n\n" });
            }
        }
        if !found.is_empty() {
            let _ = write!(text, "from {origin}:\n\n{found}");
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
    let quoted = |prose: &str| prose.split('`').skip(1).step_by(2).map(String::from).collect::<Vec<_>>();
    let code: Vec<String> = if is_code {
        // The comments of a header are prose as well.
        let pieces = block.split("/*").enumerate().flat_map(|(i, piece)| {
            let (comment, rest) = if i == 0 { ("", piece) } else { piece.split_once("*/").unwrap_or((piece, "")) };
            quoted(comment).into_iter().chain([rest.to_string()])
        });
        pieces.collect()
    } else if block.starts_with("```") {
        vec![block.to_string()]
    } else {
        quoted(block)
    };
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
    Some(&rest[..end])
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
    let _ = writeln!(text, "  {BOARD:22} what the hardware source of the project at hand tells its firmware");
    text.push_str("\nheaders that firmware can include\n");
    let headers = headers(project);
    for h in &headers {
        let _ = writeln!(text, "  {:22} of {}", h.name, h.package);
    }
    let (list, packages) = packages(project);
    text.push_str("\npackages\n");
    text.push_str(&list);
    text.push_str("\n`nihilo explain <name>` shows one of these, or a diagnostic code such as C013, or what is\nwritten about a word, such as `expect` or `hal_pwm`.\n");
    let topics: Vec<&str> = TOPICS.iter().map(|t| t.name).chain([BOARD]).collect();
    let headers: Vec<&str> = headers.iter().map(|h| h.name.as_str()).collect();
    Outcome { text, result: json!({ "topics": topics, "headers": headers, "packages": packages }), ..Outcome::default() }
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
        let there = ["AGENTS.md", "order.md", "report.md", "jig.md", "machine.md"];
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
        let project = Project::detached();
        let found = |what: &str| passages(&project, what).unwrap_or_else(|| panic!("nothing about {what}"));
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
        assert!(!found("place").contains("hal_can.h"), "a word of the prose in a comment");
        assert!(found("hal_millis").contains("from `nihilo explain hal`"));
        assert!(found("nh_wake_at").contains("from `nihilo explain model`"));
        for none in ["lorem", "", " ", "`"] {
            assert_eq!((passages(&project, none), command(none)), (None, None), "{none:?}");
        }
        assert!(command("deploy").is_some_and(|text| text.contains("Usage: nihilo deploy")));
        assert_eq!(command("help"), None);
    }

    /// Whatever a text tells somebody to run can be run.
    #[test]
    fn every_command_that_is_named_exists() {
        // `mcp` serves the others.
        let commands: Vec<&str> = crate::Command::all().iter().map(|c| c.0).chain(["mcp", "step"]).collect();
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
        let sections: Vec<String> =
            DIAGNOSTICS.lines().filter_map(|l| Some(l.strip_prefix("### ")?.split(' ').next()?.to_string())).collect();
        let documented: std::collections::BTreeSet<String> = sections.iter().cloned().collect();
        // Two branches may take the same number, and a merge joins them without a word.
        let twice: Vec<_> = documented.iter().filter(|c| sections.iter().filter(|s| s == c).count() > 1).collect();
        assert!(twice.is_empty(), "two meanings: {twice:?}");
        let missing: Vec<_> = used.difference(&documented).collect();
        let stale: Vec<_> = documented.difference(&used).collect();
        assert!(missing.is_empty() && stale.is_empty(), "undocumented: {missing:?}, stale: {stale:?}");
        for c in &used {
            assert!(code(c).is_some(), "{c}");
        }
    }
}
