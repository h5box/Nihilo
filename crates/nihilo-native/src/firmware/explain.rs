//! Says what to do about the usual mistakes, which clang and the linker only
//! describe.

use super::{Job, Unit, place, too_large};
use crate::elf::Elf;
use nihilo_ir::{Diag, Diags, McuInfo, Span};
use nihilo_lang::Project;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Headers and functions of a C library that people miss first.
const HEADERS: &[&str] =
    &["assert.h", "ctype.h", "errno.h", "inttypes.h", "math.h", "signal.h", "stdio.h", "stdlib.h", "string.h", "time.h", "unistd.h"];
const FUNCTIONS: &[&str] = &[
    "abort", "abs", "assert", "atoi", "calloc", "cos", "exit", "floor", "fabs", "free", "malloc", "pow", "printf", "putchar", "puts",
    "rand", "realloc", "round", "sin", "snprintf", "sprintf", "sqrt", "sqrtf", "strcat", "strchr", "strcmp", "strcpy", "strlen", "strncmp",
    "strncpy", "strtol",
];
const NO_LIBRARY: &str = "there is no C library; memcpy, memmove, memset and memcmp exist and need a declaration";

/// Adds advice to what clang says about a source.
pub fn compiling(found: Diags, job: &Job) -> Diags {
    let one = |d: Diag| match advice(&d.message, job) {
        Some(help) => d.help(help),
        None => d,
    };
    Diags(found.0.into_iter().map(one).collect())
}

fn advice(message: &str, job: &Job) -> Option<String> {
    let name = message.split('\'').nth(1)?;
    if message.ends_with("file not found") {
        return Some(missing_header(name, job));
    }
    let unknown = message.starts_with("use of undeclared identifier") || message.starts_with("call to undeclared function");
    if !unknown || message.contains("; did you mean") {
        return None;
    }
    if name.starts_with("BOARD_") {
        let all: Vec<&str> = job.header.names().collect();
        let near = similar(name, &all);
        return Some(format!("board.h has {}", if near.is_empty() { all } else { near }.join(", ")));
    }
    if name.starts_with("HAL_") || name.starts_with("hal_") {
        let all = job.packages.hal_names();
        if all.contains(name) {
            return Some("include \"hal.h\"".into());
        }
        let near = similar(name, &all.into_iter().collect::<Vec<_>>());
        return Some(if near.is_empty() { "hal.h has no such thing".into() } else { format!("hal.h has {}", near.join(", ")) });
    }
    FUNCTIONS.contains(&name).then(|| NO_LIBRARY.into())
}

fn missing_header(name: &str, job: &Job) -> String {
    if HEADERS.contains(&name) {
        return NO_LIBRARY.into();
    }
    if let Some(package) = package_with(job.p, name) {
        return if job.packages.contain(package) {
            format!("package `{package}` has it for its own use")
        } else {
            format!("it belongs to package `{package}`, of which the device has no part")
        };
    }
    let there: Vec<&str> = ["board.h", "hal.h"].into_iter().chain(job.packages.driver_headers()).collect();
    format!("there are {}, and your own files relative to the one that includes them", there.join(", "))
}

/// A package that has such a header.
fn package_with<'a>(p: &'a Project, header: &str) -> Option<&'a str> {
    let has = |path: &&str| p.registry.get(path).is_some_and(|k| k.files.keys().any(|f| f.rsplit('/').next() == Some(header)));
    p.registry.paths().find(has)
}

/// Names someone may have meant who wrote this one. All of them have the same
/// first word, which does not count.
fn similar<'a>(name: &str, all: &[&'a str]) -> Vec<&'a str> {
    let rest = |n: &str| n.split_once('_').map_or(n, |(_, rest)| rest).to_lowercase();
    let near = |other: &str| {
        let (a, b) = (rest(name), rest(other));
        let begun = b.strip_prefix(&a).is_some_and(|more| more.starts_with('_'));
        if begun || shortened(&a, &b) || shortened(&b, &a) { Some(a.len().abs_diff(b.len())) } else { misspelt(&a, &b) }
    };
    let mut found: Vec<(usize, &str)> = all.iter().filter_map(|n| Some((near(n)?, *n))).collect();
    found.sort();
    if !found.is_empty() {
        return found.into_iter().take(3).map(|(_, n)| n).collect();
    }
    // hal_pin_ for hal_pin_set
    let Some(family) = name.match_indices('_').nth(1).map(|(at, _)| &name[..=at]) else { return Vec::new() };
    all.iter().filter(|n| n.starts_with(family)).copied().collect()
}

/// How many letters differ, if each word can still be recognized.
fn misspelt(a: &str, b: &str) -> Option<usize> {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.split('_').collect(), b.split('_').collect());
    let changes: Vec<usize> = a.iter().zip(&b).map(|(a, b)| distance(a, b)).collect();
    let few = changes.iter().zip(&a).all(|(changes, word)| *changes <= 1 + word.len() / 5);
    (a.len() == b.len() && few).then(|| changes.iter().sum())
}

/// Whether `short` is `long` with letters left out, but not most of them.
fn shortened(short: &str, long: &str) -> bool {
    let mut left = long.chars();
    2 * short.len() >= long.len() && short.chars().all(|c| left.any(|l| l == c))
}

/// How many letters have to change, to go, to come or to swap with the next one
/// to get from one word to the other.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut least = vec![vec![0; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            least[i][j] = if i == 0 || j == 0 {
                i + j
            } else {
                let changed = least[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
                let swapped = i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1];
                let swapped = if swapped { least[i - 2][j - 2] + 1 } else { usize::MAX };
                changed.min(swapped).min(least[i - 1][j] + 1).min(least[i][j - 1] + 1)
            };
        }
    }
    least[a.len()][b.len()]
}

/// Turns the words of the linker into something that names a place and a way
/// out.
pub fn linking(found: Diags, job: &Job, units: &[Unit], objects: &[PathBuf]) -> Diags {
    let mut said = Diags::default();
    let mut over: BTreeMap<&str, u64> = BTreeMap::new();
    let script = job.packages.text(&job.packages.script_file).unwrap_or_default();
    for d in found.0 {
        if let Some((region, bytes)) = overflow(&d.message) {
            let most = over.entry(memory(script, region, job.mcu)).or_default();
            *most = bytes.max(*most);
        } else if let Some(name) = d.message.strip_prefix("undefined symbol: ") {
            said.push(undefined(name, job, units, objects));
        } else if let Some(name) = d.message.strip_prefix("duplicate symbol: ") {
            said.push(twice(name, job, units, objects));
        } else if !d.message.contains("command failed with exit code") {
            said.push(in_script(d, job));
        }
    }
    for (memory, bytes) in over {
        let available = if memory == "RAM" { job.mcu.ram_bytes } else { job.mcu.flash_bytes };
        said.push(too_large(memory, u64::from(available) + bytes, available));
    }
    if said.0.is_empty() {
        said.push(Diag::error("S010", "the linker fails without saying why"));
    }
    // The linker works on several files at a time, so its order is not always the
    // same.
    said.0.sort_by_key(|d| (d.span.as_ref().map(|s| (s.file.clone(), s.line)), d.message.clone()));
    said
}

/// `section '.text' will not fit in region 'FLASH': overflowed by 3634 bytes`
fn overflow(message: &str) -> Option<(&str, u64)> {
    let (section, bytes) = message.rsplit_once("': overflowed by ")?;
    Some((section.rsplit_once('\'')?.1, bytes.strip_suffix(" bytes")?.parse().ok()?))
}

/// Which memory a region of the linker script is, by its address or else by its
/// name.
fn memory(script: &str, region: &str, mcu: &McuInfo) -> &'static str {
    // RAM (rwx) : ORIGIN = 0x20000000, LENGTH = 2K
    let origin = |line: &str| {
        let rest = line.trim_start().strip_prefix(region)?.split_once("ORIGIN")?.1;
        let number = rest.trim_start().strip_prefix('=')?.trim_start();
        let (digits, base) = number.strip_prefix("0x").map_or((number, 10), |hex| (hex, 16));
        u32::from_str_radix(digits.split(|c: char| !c.is_digit(base)).next()?, base).ok()
    };
    let is_ram = match script.lines().find_map(origin) {
        Some(at) => at >= mcu.ram_base && at - mcu.ram_base < mcu.ram_bytes,
        None => region.to_uppercase().contains("RAM"),
    };
    if is_ram { "RAM" } else { "flash" }
}

/// Files whose objects define a symbol, or else only refer to it.
fn with_symbol<'a>(name: &str, defined: bool, units: &'a [Unit], objects: &[PathBuf]) -> Vec<&'a Unit> {
    let has = |object: &PathBuf| {
        let symbols = std::fs::read(object).ok().and_then(|bytes| Elf::parse_object(&bytes).ok()).map_or(Vec::new(), |e| e.symbols);
        symbols.iter().any(|s| s.name == name && s.global && s.defined == defined)
    };
    units.iter().zip(objects).filter(|(_, o)| has(o)).map(|(u, _)| u).collect()
}

/// A place in one of the user's files. Those of packages are named only.
fn locate(unit: &Unit, job: &Job, name: &str, find: fn(&str, &str) -> Option<place::Place>) -> Option<Span> {
    let text = job.sources.files.get(&unit.name).filter(|_| unit.of_user)?;
    let (line, col) = find(text, name)?;
    Some(Span { file: unit.name.clone(), line, col, end_line: line, end_col: col + name.len() as u32 })
}

fn undefined(name: &str, job: &Job, units: &[Unit], objects: &[PathBuf]) -> Diag {
    let users = with_symbol(name, false, units, objects);
    let known = job.sources.texts().any(|t| place::definition(t, name).is_some());
    let help = match name {
        "main" => "one of the sources has to define `int main(void)`".to_string(),
        _ if FUNCTIONS.contains(&name) => NO_LIBRARY.into(),
        _ if name.starts_with("hal_") => format!("hal.h declares it, but package `{}` does not have it", job.packages.chip),
        _ if name.starts_with("__") => "clang calls it for something the processor cannot do; there is no long double, half \
                                        precision, complex or atomic type"
            .into(),
        _ if known => format!("`{name}` is there, but static or under a condition"),
        _ => "a source that defines it may be missing in `firmware` in nihilo.toml".into(),
    };
    let d = Diag::error("S010", format!("nothing defines `{name}`"));
    if let Some(at) = users.iter().find_map(|u| locate(u, job, name, place::usage)) {
        return d.at(&at).help(help);
    }
    let files: Vec<&str> = users.iter().map(|u| u.name.as_str()).collect();
    if files.is_empty() { d.help(help) } else { d.help(format!("{help}; {} uses it", files.join(", "))) }
}

fn twice(name: &str, job: &Job, units: &[Unit], objects: &[PathBuf]) -> Diag {
    let files = with_symbol(name, true, units, objects);
    let mut places: Vec<(String, Option<Span>)> = Vec::new();
    for u in files {
        let at = locate(u, job, name, place::definition);
        places.push((at.as_ref().map_or(u.name.clone(), |s| format!("{}:{}", s.file, s.line)), at));
    }
    let all: Vec<&str> = places.iter().map(|(name, _)| name.as_str()).collect();
    let d = Diag::error("S010", format!("`{name}` is defined more than once: {}", all.join(", ")));
    // The later one is most likely the one that is new.
    let d = d.at_opt(places.iter().rev().find_map(|(_, at)| at.as_ref()));
    d.help("rename one of them, or make it static if only its own file uses it")
}

/// `/cache/3f../mcu/x/link.ld:12: unknown directive: FOO`
fn in_script(d: Diag, job: &Job) -> Diag {
    let script = &job.packages.script_file;
    let place = |message: &str| {
        let (line, rest) = message.split_once(&format!("{script}:"))?.1.split_once(": ")?;
        Some((line.parse().ok()?, rest.to_string()))
    };
    let Some((line, message)) = place(&d.message) else { return d };
    Diag { message, ..d }.at(&Span { file: script.clone(), line, col: 1, end_line: line, end_col: 1 })
}

#[cfg(test)]
mod tests {
    use super::similar;

    #[test]
    fn names_someone_may_have_meant() {
        let board = ["BOARD_BUS", "BOARD_BUTTON", "BOARD_RBOT_OHMS", "BOARD_RTOP_OHMS", "BOARD_SERIAL"];
        for (wrong, right) in [
            ("BOARD_BTN", vec!["BOARD_BUTTON"]),
            ("BOARD_RTOP_OHM", vec!["BOARD_RTOP_OHMS"]),
            ("BOARD_RTOP", vec!["BOARD_RTOP_OHMS"]),
            ("BOARD_Serial", vec!["BOARD_SERIAL"]),
            ("BOARD_BUZ", vec!["BOARD_BUS"]),
            ("BOARD_LAMP", vec![]),
            ("BOARD_", vec![]),
        ] {
            assert_eq!(similar(wrong, &board), right, "{wrong}");
        }
        let hal = ["hal_delay_us", "hal_pin", "hal_pin_mode", "hal_pin_read", "hal_pin_write", "hal_pwm_set", "hal_sleep_ms"];
        for (wrong, right) in [
            ("hal_pin_get", vec!["hal_pin_mode", "hal_pin_read", "hal_pin_write"]),
            ("hal_delay_ms", vec!["hal_delay_us"]),
            ("hal_pin_raed", vec!["hal_pin_read"]),
            ("hal_pin_set", vec!["hal_pin_mode", "hal_pin_read", "hal_pin_write"]),
            ("hal_sleep", vec!["hal_sleep_ms"]),
            ("hal_spi", vec![]),
            ("hal_spi_write", vec![]),
        ] {
            assert_eq!(similar(wrong, &hal), right, "{wrong}");
        }
    }
}
