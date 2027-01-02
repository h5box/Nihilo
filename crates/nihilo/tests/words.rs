//! What documents, templates and messages tell people to type is there.

mod cli;

use cli::{Dir, nihilo};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn texts(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "build") {
                texts(&path, out);
            }
        } else if path.extension().and_then(|x| x.to_str()).is_some_and(|x| ["md", "rs", "nhl", "c", "h", "js", "py"].contains(&x)) {
            out.push(path);
        }
    }
}

/// The word at the beginning, without what cannot be typed.
fn word(text: &str) -> &str {
    &text[..text.find(|c: char| !c.is_ascii_alphanumeric() && !"-_".contains(c)).unwrap_or(text.len())]
}

/// The first page leads to the one in English, also for whoever has unpacked an archive.
#[test]
fn an_archive_has_every_first_page() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let workflow = std::fs::read_to_string(root.join(".github/workflows/platform.yml")).unwrap();
    let packed = workflow.lines().find(|l| l.trim().starts_with("for readme in ")).expect("a line that names the first pages");
    let there = std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap());
    let left: Vec<String> = there.filter(|name| name.starts_with("README.") && !packed.split([' ', ';']).any(|p| p == name)).collect();
    assert!(left.is_empty(), "{left:?} stay behind: {packed}");
}

#[test]
fn commands_that_are_named_exist() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = vec![root.join("README.md"), root.join("README.en.md")];
    for dir in ["docs", "registry", "examples", "crates"] {
        texts(&root.join(dir), &mut files);
    }
    let commands: Vec<&str> = nihilo::Command::all().into_iter().map(|c| c.0).chain(["mcp", "step", "dev"]).collect();
    let mut topics = BTreeMap::new();
    let mut named = 0;
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for (at, before) in text.match_indices("nihilo ") {
            // Between backticks, or a line of its own in a block of commands.
            if !text[..at].ends_with('`') && !text[..at].ends_with("```bash\n") {
                continue;
            }
            let rest = &text[at + before.len()..];
            let command = word(rest);
            if command.is_empty() || command.starts_with('-') {
                continue;
            }
            assert!(commands.contains(&command), "{}: `nihilo {command}` is no command", file.display());
            named += 1;
            if let Some(topic) = rest.strip_prefix("explain ").map(word).filter(|t| !t.is_empty()) {
                topics.insert(topic.to_string(), file.clone());
            }
        }
    }
    assert!(named > 100, "only {named} mentions found");
    let dir = Dir::new("words");
    for (topic, file) in topics {
        let v = nihilo(&dir.0, &["explain", &topic]);
        assert_eq!(v["ok"], true, "{}: `nihilo explain {topic}`: {v:#}", file.display());
    }
}
