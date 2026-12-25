//! `nihilo init`: an empty directory becomes a project whose device already
//! works, so that every later change starts from green.

use crate::{Context, Done, Outcome, fail};
use nihilo_ir::Diag;
use serde_json::json;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Init {
    /// Directory to start in, created if missing; the current one by default
    #[serde(default)]
    path: Option<PathBuf>,
    /// Name of the device; that of the directory by default
    #[arg(long)]
    #[serde(default)]
    name: Option<String>,
    /// What to start from
    #[arg(long, value_enum, default_value_t)]
    #[serde(default)]
    from: Template,
}

#[derive(Clone, Copy, Debug, Default, clap::ValueEnum, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Template {
    /// USB-C supply, microcontroller, one light that blinks
    #[default]
    Blank,
    /// Thermometer and hygrometer with a display, from a lithium cell that it charges over USB-C
    Battery,
    /// Lamp that a server switches over WLAN; an ESP32-C3 with Espressif's own firmware is the radio
    Wifi,
    /// The climate monitor from the documentation, complete
    Sentinel,
    /// A machine: two boards, a cable and a lever on a hinge
    Lever,
}

impl Template {
    fn files(self) -> Files {
        match self {
            Template::Blank => BLANK,
            Template::Battery => BATTERY,
            Template::Wifi => WIFI,
            Template::Sentinel => SENTINEL,
            Template::Lever => LEVER,
        }
    }

    /// An example goes by a name of its own, in its manifest and in what it says when it starts, and its device by a second one.
    fn names(self) -> Option<(&'static str, &'static str)> {
        match self {
            Template::Wifi => Some(("wifi-lamp", "WifiLamp")),
            Template::Sentinel => Some(("sentinel", "Sentinel")),
            Template::Lever => Some(("lever", "Lever")),
            _ => None,
        }
    }
}

type Files = &'static [(&'static str, &'static str)];

/// What every project gets.
const COMMON: Files = &[
    ("AGENTS.md", include_str!("../templates/blank/AGENTS.md")),
    ("CLAUDE.md", "@AGENTS.md\n"),
    (".mcp.json", include_str!("../templates/blank/mcp.json")),
    (".gitignore", "build/\n"),
];
const BLANK: Files = &[
    ("nihilo.toml", include_str!("../templates/blank/nihilo.toml")),
    ("hw/main.nhl", include_str!("../templates/blank/hw/main.nhl")),
    ("fw/main.c", include_str!("../templates/blank/fw/main.c")),
];
const BATTERY: Files = &[
    ("nihilo.toml", include_str!("../templates/battery/nihilo.toml")),
    ("hw/main.nhl", include_str!("../templates/battery/hw/main.nhl")),
    ("fw/main.c", include_str!("../templates/battery/fw/main.c")),
    ("fw/screen.c", include_str!("../templates/battery/fw/screen.c")),
    ("fw/screen.h", include_str!("../templates/battery/fw/screen.h")),
];
const WIFI: Files = &[
    ("nihilo.toml", include_str!("../../../examples/wifi-lamp/nihilo.toml")),
    ("hw/main.nhl", include_str!("../../../examples/wifi-lamp/hw/main.nhl")),
    ("fw/main.c", include_str!("../../../examples/wifi-lamp/fw/main.c")),
];
const SENTINEL: Files = &[
    ("nihilo.toml", include_str!("../../../examples/sentinel/nihilo.toml")),
    ("hw/main.nhl", include_str!("../../../examples/sentinel/hw/main.nhl")),
    ("fw/main.c", include_str!("../../../examples/sentinel/fw/main.c")),
    ("fw/screen.c", include_str!("../../../examples/sentinel/fw/screen.c")),
    ("fw/screen.h", include_str!("../../../examples/sentinel/fw/screen.h")),
    ("fw/text.c", include_str!("../../../examples/sentinel/fw/text.c")),
    ("fw/text.h", include_str!("../../../examples/sentinel/fw/text.h")),
];
const LEVER: Files = &[
    ("nihilo.toml", include_str!("../../../examples/lever/nihilo.toml")),
    ("hw/main.nhl", include_str!("../../../examples/lever/hw/main.nhl")),
    ("hub/nihilo.toml", include_str!("../../../examples/lever/hub/nihilo.toml")),
    ("hub/hw/main.nhl", include_str!("../../../examples/lever/hub/hw/main.nhl")),
    ("hub/fw/main.c", include_str!("../../../examples/lever/hub/fw/main.c")),
    ("tip/nihilo.toml", include_str!("../../../examples/lever/tip/nihilo.toml")),
    ("tip/hw/main.nhl", include_str!("../../../examples/lever/tip/hw/main.nhl")),
    ("tip/fw/main.c", include_str!("../../../examples/lever/tip/fw/main.c")),
];

impl Init {
    pub fn run(&self, ctx: &mut Context) -> Done {
        // Joined, `.` and `.` would be shown as `./.`.
        let root = ctx.dir.join(self.path.as_deref().unwrap_or(Path::new(".")));
        let root: PathBuf = root.components().filter(|c| *c != Component::CurDir).collect();
        let root = if root.as_os_str().is_empty() { PathBuf::from(".") } else { root };
        let io = |what: &Path, e: std::io::Error| Diag::error("T001", format!("cannot write {}: {e}", what.display()));
        let mut made_dirs = Vec::new();
        let mut made_files = Vec::new();
        if let Err(e) = ensure_dir(&root, &mut made_dirs) {
            cleanup(&made_files, &made_dirs);
            return fail(io(&root, e));
        }
        let folder = std::fs::canonicalize(&root).ok().and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()));
        let name = slug(self.name.as_deref().or(folder.as_deref()).unwrap_or_default());
        if name.is_empty() {
            cleanup(&made_files, &made_dirs);
            return fail(Diag::error("E002", "the device needs a name with at least one letter").help("give one with --name"));
        }
        let project = self.from.files();
        let shown = if root == Path::new(".") { "this directory".into() } else { root.display().to_string() };
        if let Some((taken, _)) = project.iter().find(|(f, _)| root.join(f).exists()) {
            cleanup(&made_files, &made_dirs);
            return fail(Diag::error("E001", format!("{shown} already holds a project: {taken} exists")).help("choose an empty directory"));
        }
        let mut written = Vec::new();
        for (file, text) in project.iter().chain(COMMON) {
            let path = root.join(file);
            if path.exists() {
                continue; // Such as a .gitignore the repository already has.
            }
            let mut text = text.replace("{{name}}", &name).replace("{{Name}}", &type_name(&name));
            if let Some((slug, device)) = self.from.names() {
                text = text.replace(&format!("\"{slug}"), &format!("\"{name}"));
                for kind in ["device", "machine"] {
                    text = text.replace(&format!("{kind} {device} "), &format!("{kind} {} ", type_name(&name)));
                }
            }
            let made = path.parent().map_or(Ok(()), |p| ensure_dir(p, &mut made_dirs)).and_then(|()| {
                if path.symlink_metadata().is_err() {
                    made_files.push(path.clone());
                }
                std::fs::write(&path, text)
            });
            if let Err(e) = made {
                cleanup(&made_files, &made_dirs);
                return fail(io(&path, e));
            }
            written.push(*file);
        }
        let enter = if root == Path::new(".") {
            String::new()
        } else {
            let dir = root.display().to_string();
            if dir.chars().any(char::is_whitespace) { format!("`cd \"{dir}\"`, ") } else { format!("`cd {dir}`, ") }
        };
        let text = format!(
            "{name}: {}\n\nnext: {enter}`nihilo check`, `nihilo sim`, then make it yours; AGENTS.md says how\n",
            written.join(", ")
        );
        Ok(Outcome { text, result: json!({ "name": name, "root": root, "files": written }), ..Outcome::default() })
    }
}

/// Creates `dir` and any missing parents, recording only the directories this call created.
fn ensure_dir(dir: &Path, made: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if dir.as_os_str().is_empty() || dir.is_dir() {
        return Ok(());
    }
    if let Some(parent) = dir.parent() {
        ensure_dir(parent, made)?;
    }
    if dir.is_dir() {
        return Ok(());
    }
    std::fs::create_dir(dir)?;
    made.push(dir.to_path_buf());
    Ok(())
}

/// Removes only what this `init` created, leaving pre-existing files untouched.
fn cleanup(files: &[PathBuf], dirs: &[PathBuf]) {
    for f in files.iter().rev() {
        let _ = std::fs::remove_file(f);
    }
    for d in dirs.iter().rev() {
        let _ = std::fs::remove_dir(d);
    }
}

/// `My Thing 2` to `my-thing-2`. Letters of all scripts are letters.
fn slug(name: &str) -> String {
    let words = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    let s = words.map(str::to_lowercase).collect::<Vec<_>>().join("-");
    s.trim_start_matches(|c: char| !c.is_alphabetic()).to_string()
}

/// `my-thing-2` to `MyThing2`.
fn type_name(slug: &str) -> String {
    let capital = |w: &str| {
        let mut letters = w.chars();
        letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect::<String>()
    };
    slug.split('-').map(capital).collect()
}
