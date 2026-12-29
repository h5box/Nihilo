//! The C library of each system has its own sine and exponential, which differ in the last digits. What a simulation
//! computes comes from `rt/nh_math.h`, so that Linux, macOS and Windows find the same.

use std::path::{Path, PathBuf};

const OF_THE_SYSTEM: &[&str] = &[
    "sin", "cos", "tan", "sincos", "asin", "acos", "atan", "atan2", "sinh", "cosh", "tanh", "asinh", "acosh", "atanh", "exp", "exp2",
    "exp10", "expm1", "log", "log2", "log10", "log1p", "pow", "cbrt", "hypot", "erf", "erfc", "tgamma", "lgamma",
];

/// The names of functions that are called, without comments and texts.
fn calls(text: &str) -> Vec<String> {
    let (mut out, mut word, mut rest) = (Vec::new(), String::new(), text);
    while let Some(c) = rest.chars().next() {
        let skip = |end: &str, from: usize| rest[from..].find(end).map_or(rest.len(), |i| from + i + end.len());
        let mut step = c.len_utf8();
        if rest.starts_with("/*") {
            step = skip("*/", 2);
        } else if rest.starts_with("//") {
            step = skip("\n", 2);
        } else if c == '"' {
            let mut escaped = false;
            let end = rest[1..].find(|x| {
                let end = x == '"' && !escaped;
                escaped = x == '\\' && !escaped;
                end
            });
            step = end.map_or(rest.len(), |i| i + 2);
        } else if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
            rest = &rest[step..];
            continue;
        } else if c == '(' && !word.is_empty() {
            out.push(word.clone());
        }
        word.clear();
        rest = &rest[step..];
    }
    out
}

fn sources(at: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(at).unwrap().map(|e| e.unwrap().path()) {
        let name = e.file_name().unwrap().to_string_lossy().into_owned();
        // Firmware is translated from the code of its own processor, and takes nothing from the system. `musl` is the library that a
        // page brings with it: there it is the system, and the same in every browser. `web/floats.c` belongs to it and is never
        // linked without it, see host.rs: its sine is that of `musl`.
        if e.is_dir() {
            if !["build", "test", "firmware", "windows", "musl"].contains(&name.as_str()) {
                sources(&e, out);
            }
        } else if (name.ends_with(".c") || name.ends_with(".h")) && !name.contains("_drv.") && !e.ends_with("rt/web/floats.c") {
            out.push(e);
        }
    }
}

#[test]
fn no_model_asks_the_system() {
    assert_eq!(calls("a = sin(b) /* cos(x) */ + nh_exp(\"pow(\\\"\" , log2 (3)); // tan(\n"), ["sin", "nh_exp"]);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut all = Vec::new();
    for dir in ["rt", "../../registry"] {
        sources(&root.join(dir), &mut all);
    }
    assert!(all.len() > 300, "{}", all.len());
    let mut wrong = Vec::new();
    for file in all {
        let text = std::fs::read_to_string(&file).unwrap();
        for name in calls(&text) {
            let plain = name.strip_suffix(['f', 'l']).filter(|n| OF_THE_SYSTEM.contains(n)).unwrap_or(&name);
            if OF_THE_SYSTEM.contains(&plain) {
                wrong.push(format!("{}: {name}() of the system; nh_math.h has nh_{plain}()", file.display()));
            }
        }
    }
    wrong.sort();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
