//! The model of the CH32V003 against its reference manual. The tests are C
//! programs in ch32v003/; rig.h there says how they work.

use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use nihilo_native::{HEADERS, names};
use std::path::{Path, PathBuf};
use std::process::Command;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Files under `dir` with their paths behind `prefix`, in order.
fn files(dir: &Path, prefix: &str, list: &mut Vec<(String, Vec<u8>)>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        let name = format!("{prefix}{}", path.file_name().unwrap().to_str().unwrap());
        if path.is_dir() {
            files(&path, &format!("{name}/"), list);
        } else {
            list.push((name, std::fs::read(&path).unwrap()));
        }
    }
}

/// The names of the chip's pins, as every build of the model gets them.
fn names_of_the_chip() -> String {
    let sample = nihilo_lang::Project::load(&Path::new(ROOT).join("examples/sentinel")).unwrap();
    let design = nihilo_lang::compile(&sample).design.expect("the sample compiles");
    names::model_header(&design, design.part_by_path("mcu").unwrap())
}

/// Builds the test program `name` and runs it. It says `ok` or what is wrong.
fn run(name: &str) {
    let cc = Cc::new(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("ch32v003")).unwrap();
    let mut list: Vec<(String, Vec<u8>)> = HEADERS.iter().map(|(n, text)| (n.to_string(), text.as_bytes().to_vec())).collect();
    list.push(("names.h".into(), names_of_the_chip().into_bytes()));
    files(&Path::new(ROOT).join("registry/mcu/ch32v003"), "chip/", &mut list);
    files(&Path::new(ROOT).join("crates/nihilo-native/tests/bench"), "bench/", &mut list);
    files(&Path::new(ROOT).join("crates/nihilo-native/tests/ch32v003"), "ch32v003/", &mut list);
    let dir = cc.directory(list).unwrap();
    let include = |sub: &str| format!("-I{}", dir.join(sub).display());
    let names = dir.join("names.h").display().to_string();
    let mut flags: Vec<String> = HOST_FLAGS.iter().map(|s| s.to_string()).collect();
    flags.extend(["-Werror".into(), "-include".into(), names, include(""), include("bench")]);
    let units = ["chip/soc.c", "ch32v003/rig.c", "ch32v003/bus.c", &format!("ch32v003/{name}.c")].map(|f| (dir.join(f), flags.clone()));
    let objects: Vec<PathBuf> = cc.objects(&units, Key::Text).unwrap().into_iter().map(|b| b.path).collect();
    let exe = cc.link(&objects, &["-lm"], "exe").unwrap();
    let out = Command::new(exe).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), "ok");
    assert!(out.status.success(), "{:?}", out.status);
}

macro_rules! tests {
    ($($name:ident)*) => {
        $(#[test]
        fn $name() {
            run(stringify!($name));
        })*
    };
}
tests!(registers core clock pins power watchdog timer counting usart i2c adc dma);
