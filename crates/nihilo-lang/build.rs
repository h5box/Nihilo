//! Embeds `registry/` into the binary, so `nihilo` works without any files
//! next to it.

use std::{env, fs, path::Path, path::PathBuf};

fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../registry");
    println!("cargo::rerun-if-changed={}", root.display());
    let mut files = Vec::new();
    walk(&root, &mut files);
    // Sorted as text, because the lookup compares text: paths compare by
    // component, which puts `a/x` and `a-b/x` in a different order.
    let mut files: Vec<(String, PathBuf)> = files
        .into_iter()
        .map(|f| {
            let rel = f.strip_prefix(&root).unwrap().to_str().expect("registry paths are UTF-8");
            (rel.replace('\\', "/"), f.canonicalize().unwrap())
        })
        .collect();
    files.sort();
    let mut out = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for (rel, abs) in &files {
        out.push_str(&format!("    ({rel:?}, include_bytes!({:?})),\n", abs.to_str().unwrap()));
    }
    out.push_str("];\n");
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("registry.rs"), out).unwrap();
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    // Directories too: cargo only notices added files through their parent.
    println!("cargo::rerun-if-changed={}", dir.display());
    for e in entries.flatten() {
        let p = e.path();
        // The tests of a package are not part of it, see `Registry::add_dir`.
        let tests = e.file_name() == "test" && dir.join("package.nhl").is_file();
        if tests || e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if p.is_dir() { walk(&p, out) } else { out.push(p) }
    }
}
