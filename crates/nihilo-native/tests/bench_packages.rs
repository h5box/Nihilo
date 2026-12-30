//! Models of the registry alone on the bench of `bench/`: `registry/<package>/test/bench/<Part>.c`
//! is a program that ends with 0 when every check in it holds. `<Part>` is the type of a part in the
//! test device beside it, from which the names of its pins, knobs and parameters come, and the
//! numbers of its catalog.
//!
//! This is the place for what a scenario cannot expect: a fault, or a time of a few nanoseconds.
//! `NIHILO_PACKAGES=logic/,power/ap2112k` takes only this package and those whose path begins with `logic/`.

use nihilo_ir::{Design, PartId};
use nihilo_lang::Project;
use nihilo_native::HEADERS;
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use nihilo_native::names::model_header;
use std::path::{Path, PathBuf};
use std::process::Command;

const BENCH: &[(&str, &str)] = &[("bench.h", include_str!("bench/bench.h")), ("bench.c", include_str!("bench/bench.c"))];

/// Functions that models take from the runtime.
const MATH: &[(&str, &str)] = &[("nh_math.h", include_str!("../rt/nh_math.h")), ("nh_math.c", include_str!("../rt/nh_math.c"))];

/// Every program with the test device that it belongs to.
fn programs(dir: &Path, found: &mut Vec<(PathBuf, PathBuf)>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries.iter().filter(|p| p.is_dir()) {
        if path.ends_with("test/bench") {
            let mut all: Vec<PathBuf> = std::fs::read_dir(path).unwrap().map(|e| e.unwrap().path()).collect();
            all.retain(|p| p.extension().is_some_and(|e| e == "c"));
            all.sort();
            found.extend(all.into_iter().map(|p| (dir.to_path_buf(), p)));
        } else {
            programs(path, found);
        }
    }
}

/// `BENCH_DEFAULTS(b)` gives a part on the bench the numbers of its catalog and the start values of its knobs.
fn defaults(d: &Design, part: PartId) -> String {
    let (def, part) = (d.def(part), &d.parts[part]);
    let params = part.params.values().enumerate().map(|(i, q)| format!("bench_param(b, {i}, {:?});", q.value));
    let stimuli = def.stimuli.iter().enumerate().map(|(i, s)| format!("bench_stimulus(b, {i}, {:?});", s.default.value));
    format!(
        "#define BENCH_PINS {}\n#define BENCH_DEFAULTS(b) do {{ {} }} while (0)\n",
        def.pins.len(),
        params.chain(stimuli).collect::<String>()
    )
}

fn run(cc: &Cc, device: &Path, program: &Path) -> Result<(), String> {
    let project = Project::load(device).map_err(|e| format!("{e:?}"))?;
    let compiled = nihilo_lang::compile(&project);
    let d = compiled.design.ok_or_else(|| format!("the test device does not compile: {:?}", compiled.diags))?;
    let wanted = program.file_stem().unwrap().to_str().unwrap();
    let part = (0..d.parts.len()).find(|p| d.def(*p).name == wanted).ok_or_else(|| format!("no part of the type {wanted}"))?;
    let behavior = d.def(part).behavior.as_ref().ok_or("it has no model")?;
    let (package, model) = project.registry.file(&d.def(part).package, &behavior.file).ok_or("its model is missing")?;

    let mut files: Vec<(String, String)> = HEADERS.iter().chain(MATH).chain(BENCH).map(|(n, t)| (n.to_string(), t.to_string())).collect();
    // Its package, and what it includes of others by the names under which it does.
    let beside = package.files.keys().filter(|n| *n != "package.nhl" && !n.starts_with("test/"));
    files.extend(beside.map(|n| (n.clone(), package.text(n).unwrap().to_string())));
    let of_others = project.registry.with_includes(package, model).into_iter().filter(|(of, _)| of.path != package.path);
    files.extend(of_others.map(|(of, n)| (format!("{}/{n}", of.path), of.text(&n).unwrap().to_string())));
    files.push(("model.c".into(), package.text(model).unwrap().to_string()));
    files.push(("names.h".into(), model_header(&d, part) + &defaults(&d, part)));
    files.push(("program.c".into(), std::fs::read_to_string(program).unwrap()));

    let dir = cc.directory(files.iter().map(|(n, t)| (n, t))).map_err(|e| format!("{e:?}"))?;
    let own = [format!("-I{}", dir.display()), "-include".into(), format!("{}/names.h", dir.display())];
    let units = ["bench.c", "nh_math.c", "model.c", "program.c"];
    let flags: Vec<String> = HOST_FLAGS.iter().map(|s| s.to_string()).chain(own.clone()).collect();
    let built = cc.objects(&units.map(|f| (dir.join(f), flags.clone())), Key::Path).map_err(|e| format!("{e:?}"))?;
    if let Some(b) = built.iter().find(|b| !b.warnings.0.is_empty()) {
        return Err(format!("{:?}", b.warnings));
    }
    let objects: Vec<PathBuf> = built.into_iter().map(|b| b.path).collect();
    let exe = cc.link(&objects, &["-lm"], "exe").map_err(|e| format!("{e:?}"))?;
    succeed(&exe)?;

    // Once more with the sanitizers of gcc; clang's need a runtime that not every machine has.
    if Command::new("gcc").arg("--version").output().is_err() {
        println!("no gcc here: nothing was checked for undefined behaviour");
        return Ok(());
    }
    let checked = dir.with_extension("checked");
    let sanitize = ["-std=c11", "-O1", "-g", "-Wall", "-Wextra", "-Werror", "-fno-sanitize-recover=all"];
    let out = Command::new("gcc")
        .args(sanitize)
        .arg("-fsanitize=address,undefined,float-cast-overflow,float-divide-by-zero")
        .args(&own)
        .args(units.map(|f| dir.join(f)))
        .arg("-o")
        .arg(&checked)
        .arg("-lm")
        .output()
        .unwrap();
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into());
    }
    succeed(&checked)
}

fn succeed(exe: &Path) -> Result<(), String> {
    let out = Command::new(exe).output().unwrap();
    let said = [out.stdout.as_slice(), out.stderr.as_slice()].concat();
    if out.status.success() { Ok(()) } else { Err(format!("{}: {}", out.status, String::from_utf8_lossy(&said))) }
}

/// Whether a list with commas means a package: by its whole path, or by how the path begins. All are meant if the list is empty.
fn is_meant(list: &str, package: &str, exists: impl Fn(&str) -> bool) -> bool {
    let mut words = list.split(',').map(str::trim).filter(|w| !w.is_empty()).peekable();
    words.peek().is_none() || words.any(|w| if exists(w) { package == w } else { package.starts_with(w) })
}

#[test]
fn a_list_means_each_of_its_packages() {
    let exists = |w: &str| ["power/a1", "power/a12", "logic/b"].contains(&w);
    let meant = |list: &str| ["power/a1", "power/a12", "logic/b"].map(|p| is_meant(list, p, exists));
    assert_eq!(meant(""), [true, true, true]);
    assert_eq!(meant("power/"), [true, true, false]);
    assert_eq!(meant("logic/,power/a1"), [true, false, true]);
    assert_eq!(meant("power/a12, logic/"), [false, true, true]);
}

#[test]
fn every_model_does_what_its_bench_expects() {
    let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry");
    let only = std::env::var("NIHILO_PACKAGES").unwrap_or_default();
    let exists = |w: &str| registry.join(w).join("package.nhl").is_file();
    let mut all = Vec::new();
    programs(&registry, &mut all);
    all.retain(|(device, _)| is_meant(&only, device.strip_prefix(&registry).unwrap().to_str().unwrap(), exists));
    // A list that means nothing would be green without having tried anything.
    assert!(!all.is_empty(), "no package that NIHILO_PACKAGES={only} names has a program in test/bench");
    let cc = Cc::shared(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("bench-packages")).unwrap();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failed = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get()) {
            s.spawn(|| {
                while let Some((device, program)) = all.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    if let Err(why) = run(&cc, device, program) {
                        failed.lock().unwrap().push(format!("{}: {why}", program.strip_prefix(&registry).unwrap().display()));
                    }
                }
            });
        }
    });
    let mut failed = failed.into_inner().unwrap();
    failed.sort();
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
