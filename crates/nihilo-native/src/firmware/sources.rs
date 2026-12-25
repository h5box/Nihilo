//! The user's part of the firmware: the files it consists of, and the macros
//! from `nihilo.toml`.

use super::packages::Packages;
use nihilo_ir::{Diag, Diags, Span};
use nihilo_lang::Project;
use std::collections::{BTreeMap, BTreeSet};

pub struct Sources {
    /// Text by path relative to the project: what is compiled, and everything
    /// that includes from the project.
    pub files: BTreeMap<String, String>,
    pub units: Vec<String>,
}

impl Sources {
    /// `packages` know the names that must not be used twice.
    pub fn of(p: &Project, listed: &[String], packages: Option<&Packages>) -> Result<Sources, Diags> {
        let found = Sources { files: BTreeMap::new(), units: Vec::new() };
        let mut c = Collector { p, packages, found, left: Vec::new(), wrong: Diags::default(), guessed: false };
        for path in listed {
            if let Err(d) = c.unit(path, listed) {
                c.wrong.push(d);
            }
        }
        while let Some(file) = c.left.pop() {
            c.read(&file);
        }
        if c.wrong.has_errors() { Err(c.wrong) } else { Ok(c.found) }
    }

    /// Last names of all that these files include and that is none of them.
    pub fn wanted(&self) -> BTreeSet<&str> {
        let lines = self.files.values().flat_map(|t| t.lines());
        let names = lines.filter_map(|l| if let Include::Quoted(name) = include(l) { Some(name) } else { None });
        let own = |name: &str| self.files.keys().any(|f| f.rsplit('/').next() == name.rsplit('/').next());
        names.filter(|n| !n.contains('/') && !own(n)).collect()
    }

    pub fn texts(&self) -> impl Iterator<Item = &str> {
        self.files.values().map(String::as_str)
    }
}

/// The bytes of a finished image, from the start of the flash on.
pub fn image(p: &Project, path: &str) -> Result<Vec<u8>, Diag> {
    let wrong = |why: &str| Diag::error("E002", format!("`firmware` in nihilo.toml: `{path}` {why}"));
    let file = inside("", path).ok_or_else(|| wrong("does not lie in the project").help("copy it into the project"))?;
    let bytes = nihilo_lang::read_file(&p.root.join(&file)).map_err(|e| Diag::error("T001", format!("cannot read {file}: {e}")))?;
    let is_hex = bytes.starts_with(b":") && bytes.iter().all(|b| b.is_ascii_hexdigit() || b":\r\n".contains(b));
    if bytes.starts_with(b"\x7fELF") || is_hex {
        let help = "it has to hold the bytes of the flash and nothing else; `objcopy -O binary` makes such a file";
        return Err(wrong("is not a plain image").help(help));
    }
    if bytes.is_empty() { Err(wrong("is empty")) } else { Ok(bytes) }
}

struct Collector<'a> {
    p: &'a Project,
    packages: Option<&'a Packages>,
    found: Sources,
    /// Found, but not yet searched for what they include.
    left: Vec<String>,
    wrong: Diags,
    guessed: bool,
}

impl Collector<'_> {
    /// Takes one entry of the list in the manifest.
    fn unit(&mut self, path: &str, listed: &[String]) -> Result<(), Diag> {
        let wrong = |why: &str| Diag::error("E002", format!("`firmware` in nihilo.toml: `{path}` {why}"));
        let unit = inside("", path).ok_or_else(|| wrong("does not lie in the project").help("copy it into the project"))?;
        if unit.ends_with(".h") {
            return Err(wrong("is a header").help("list the .c files only; headers are found by themselves"));
        }
        if unit.ends_with(".bin") {
            return Err(wrong("is a finished image").help("list nothing else, or the .c files it is made from"));
        }
        if !unit.ends_with(".c") {
            return Err(wrong("is not a C source").help("firmware consists of .c files, or of one finished image, a .bin file"));
        }
        if self.found.units.contains(&unit) {
            return Err(wrong("is there twice"));
        }
        let there = self.p.root.join(&unit).exists();
        self.take(&unit).map_err(|d| if there { d } else { d.help(self.forgotten(&unit, listed)) })?;
        self.found.units.push(unit);
        Ok(())
    }

    /// What may be meant instead of a source that is not there.
    fn forgotten(&self, unit: &str, listed: &[String]) -> String {
        let others = self.beside(directory_of(unit)).into_iter().filter(|f| f.ends_with(".c") && !listed.contains(f));
        let others: Vec<String> = others.collect();
        let known = "`firmware` in nihilo.toml lists the sources";
        if others.is_empty() { known.into() } else { format!("{known}; not listed so far: {}", others.join(", ")) }
    }

    fn take(&mut self, file: &str) -> Result<(), Diag> {
        if !self.found.files.contains_key(file) {
            let text = self.p.source(file).map_err(|d| match d.message.ends_with("valid UTF-8") {
                true => d.help("save it in the encoding UTF-8; most likely a comment has other letters"),
                false => d,
            })?;
            if let Some(d) = hidden_file(file, &text) {
                self.wrong.push(d);
            }
            self.found.files.insert(file.into(), text);
            self.left.push(file.into());
        }
        Ok(())
    }

    /// Files of a directory of the project, those in the overlay too.
    fn beside(&self, dir: &str) -> Vec<String> {
        let on_disk = std::fs::read_dir(self.p.root.join(dir)).into_iter().flatten().flatten();
        let on_disk = on_disk.filter(|e| e.path().is_file()).filter_map(|e| e.file_name().into_string().ok());
        let mut all: Vec<String> = on_disk.filter_map(|name| inside(dir, &name)).collect();
        all.extend(self.p.overlay.keys().filter(|k| directory_of(k) == dir).cloned());
        all.sort();
        all.dedup();
        all
    }

    fn read(&mut self, file: &str) {
        let text = self.found.files[file].clone();
        for (line, number) in text.lines().zip(1..) {
            match include(line) {
                Include::Quoted(name) => self.follow(file, number, name),
                Include::Computed => self.guess(),
                Include::None => {}
            }
        }
    }

    /// An include whose name a macro makes: most likely it stands beside one of the
    /// sources.
    fn guess(&mut self) {
        if std::mem::replace(&mut self.guessed, true) {
            return;
        }
        let near: Vec<String> = self.found.units.iter().flat_map(|u| self.beside(directory_of(u))).collect();
        for file in near {
            if [".h", ".inc", ".def", ".c"].iter().any(|kind| file.ends_with(kind)) {
                // Whoever needs one that cannot be read hears it from clang.
                let _ = self.take(&file);
            }
        }
    }

    /// Finds an included file where clang does: beside the one that includes it.
    /// All others come from elsewhere, or clang complains.
    fn follow(&mut self, file: &str, line: u32, name: &str) {
        let here = Span { file: file.into(), line, col: 1, end_line: line, end_col: 1 };
        let dir = directory_of(file);
        let Some(path) = inside(dir, name) else {
            if self.p.root.join(dir).join(name).is_file() {
                let message = format!("`{name}` does not lie in the project");
                self.wrong.push(Diag::error("S010", message).at(&here).help("copy it into the project"));
            }
            return;
        };
        if !self.p.overlay.contains_key(&path) && !self.p.root.join(&path).is_file() {
            return;
        }
        if let Some(owner) = self.packages.and_then(|k| k.owner(name)) {
            let message = format!("`{path}` hides the `{name}` that comes from {owner}");
            self.wrong.push(Diag::error("S010", message).at(&here).help("delete your copy, or give it another name"));
        }
        if let Err(d) = self.take(&path) {
            self.wrong.push(d.at(&here));
        }
    }
}

/// `.incbin` brings in a file that nobody here notices, nor when it changes.
pub fn hidden_file(file: &str, text: &str) -> Option<Diag> {
    let line = text.lines().position(|l| l.contains(".incbin"))? as u32 + 1;
    let here = Span { file: file.into(), line, col: 1, end_line: line, end_col: 1 };
    Some(not_supported(".incbin").at(&here))
}

pub fn not_supported(directive: &str) -> Diag {
    let help = match directive {
        ".incbin" => "write the bytes into an array: `const uint8_t font[] = { .. };`",
        _ => "write what the file holds into the source",
    };
    Diag::error("S010", format!("`{directive}` is not supported")).help(help)
}

/// The same in what clang makes of a source, where neither a macro of C nor a way to
/// write a string can hide it.
pub fn reads_a_file(listing: &str) -> Option<&'static str> {
    // Constants begin with @. They may talk about such things.
    let assembler = listing.lines().filter(|l| l.contains("asm ") && !l.starts_with('@'));
    let lines: Vec<String> = assembler.map(str::to_lowercase).collect();
    [".incbin", ".include"].into_iter().find(|d| lines.iter().any(|l| l.contains(d)))
}

/// A path relative to the project, from one relative to `dir`. None if it leads
/// out of the project.
fn inside(dir: &str, path: &str) -> Option<String> {
    if path.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for p in path.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

fn directory_of(file: &str) -> &str {
    file.rsplit_once('/').map_or("", |(dir, _)| dir)
}

#[derive(Debug, PartialEq)]
enum Include<'a> {
    None,
    Quoted(&'a str),
    /// The name comes from a macro, or stands in `__has_include`.
    Computed,
}

fn include(line: &str) -> Include<'_> {
    // In front of it may stand a mark for the byte order, or the end of a comment.
    let line = line.trim_start_matches('\u{feff}');
    let mut starts = std::iter::once(0).chain(line.match_indices("*/").map(|(at, end)| at + end.len()));
    let Some(directive) = starts.find_map(|at| line[at..].trim_start().strip_prefix('#')).map(str::trim_start) else {
        return Include::None;
    };
    if directive.contains("__has_include") {
        return Include::Computed;
    }
    let Some(what) = directive.strip_prefix("include").map(str::trim_start) else { return Include::None };
    match what.as_bytes().first() {
        Some(b'"') => what[1..].split_once('"').map_or(Include::None, |(name, _)| Include::Quoted(name)),
        Some(b'<') | None => Include::None,
        Some(_) => Include::Computed,
    }
}

/// The macros of the manifest as arguments for clang.
pub fn macros(defines: &BTreeMap<String, String>) -> Result<Vec<String>, Diags> {
    let mut wrong = Diags::default();
    for (name, value) in defines {
        let bad = |why: String| Diag::error("E002", format!("`defines` in nihilo.toml: {why}"));
        let starts = name.starts_with(|c: char| c.is_alphabetic() || c == '_');
        if !starts || !name.chars().all(|c| c.is_alphabetic() || c.is_ascii_digit() || c == '_') || name == "defined" {
            wrong.push(bad(format!("`{name}` cannot be the name of a macro")));
        }
        if name.starts_with("BOARD_") {
            wrong.push(bad(format!("`{name}` belongs to board.h")).help("names with BOARD_ come from the hardware source"));
        }
        if value.contains(['\n', '\r', '\0']) {
            wrong.push(bad(format!("the value of `{name}` is more than one line")));
        }
    }
    if wrong.has_errors() { Err(wrong) } else { Ok(defines.iter().map(|(name, value)| format!("-D{name}={value}")).collect()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        assert_eq!(inside("", "./fw//main.c").as_deref(), Some("fw/main.c"));
        assert_eq!(inside("fw/ui", "../text.h").as_deref(), Some("fw/text.h"));
        assert_eq!(inside("fw", "../../text.h"), None);
        assert_eq!(inside("fw", "/etc/passwd"), None);
    }

    #[test]
    fn includes() {
        assert_eq!(include("#include \"a.h\""), Include::Quoted("a.h"));
        assert_eq!(include("  #  include\"b/c.h\" // why"), Include::Quoted("b/c.h"));
        assert_eq!(include("\u{feff}#include \"a.h\""), Include::Quoted("a.h"));
        assert_eq!(include("/* #1 */ /* */ #include \"a.h\" /* why */"), Include::Quoted("a.h"));
        assert_eq!(include("#include CONFIG"), Include::Computed);
        assert_eq!(include("#if __has_include(\"x.h\")"), Include::Computed);
        for other in ["#include <stdint.h>", "int included;", "#include \"open", "#define include", "// #include \"x.h\"", "#"] {
            assert_eq!(include(other), Include::None, "{other}");
        }
    }
}
