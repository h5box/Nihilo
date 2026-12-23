//! Every behavioural model of the registry alone on the bench of `bench/`,
//! against what the datasheet of its part says. The programs are in `models/`.

use nihilo_ir::{BehaviorKind, Design, PartId};
use nihilo_lang::Project;
use nihilo_native::HEADERS;
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use nihilo_native::names::model_header;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BENCH: &[(&str, &str)] = &[("bench.h", include_str!("bench/bench.h")), ("bench.c", include_str!("bench/bench.c"))];

/// What a driver needs to run on the bench as if on a microcontroller.
const HAL: &[(&str, &str)] = &[
    ("hal.h", include_str!("../fw/hal.h")),
    ("hal_mcu.h", include_str!("models/hal_mcu.h")),
    ("bus.h", include_str!("models/bus.h")),
    ("bus.c", include_str!("models/bus.c")),
];

struct Rig {
    project: Project,
    design: Design,
    cc: Cc,
}

impl Rig {
    fn new() -> Rig {
        let mut project = Project::detached();
        project.overlay.insert(project.manifest.device.hardware.clone(), include_str!("models/parts.nhl").into());
        let compiled = nihilo_lang::compile(&project);
        let design = compiled.design.unwrap_or_else(|| panic!("the test device does not compile: {:?}", compiled.diags));
        let cc = Cc::new(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("models")).unwrap();
        Rig { project, design, cc }
    }

    fn part(&self, path: &str) -> PartId {
        self.design.part_by_path(path).unwrap()
    }

    /// The model of a part, the names in front of it, and the bench.
    fn sources(&self, part: PartId) -> Vec<(String, String)> {
        let def = self.design.def(part);
        let behavior = def.behavior.as_ref().unwrap();
        assert_eq!(behavior.kind, BehaviorKind::Device);
        let package = self.project.registry.get(&def.package).unwrap();
        let mut files = [owned(HEADERS), owned(BENCH)].concat();
        files.push((behavior.file.clone(), package.text(&behavior.file).unwrap().into()));
        files.push(("names.h".into(), model_header(&self.design, part)));
        files
    }

    /// Files of the package of a part, by name.
    fn driver(&self, part: PartId, names: &[&str]) -> Vec<(String, String)> {
        let package = self.project.registry.get(&self.design.def(part).package).unwrap();
        names.iter().map(|n| (n.to_string(), package.text(n).unwrap().into())).collect()
    }

    /// Compiles C files as Nihilo does and links them.
    fn build(&self, files: &[(String, String)], flags: &[&str]) -> PathBuf {
        let dir = self.cc.directory(files.iter().map(|(n, t)| (n, t))).unwrap();
        let all = flags_for(&dir, HOST_FLAGS, flags);
        let units: Vec<_> = sources_in(files).map(|f| (dir.join(f), all.clone())).collect();
        let built = self.cc.objects(&units, Key::Path).unwrap();
        for b in &built {
            assert!(b.warnings.0.is_empty(), "{:?}", b.warnings);
        }
        let objects: Vec<PathBuf> = built.into_iter().map(|b| b.path).collect();
        self.cc.link(&objects, &["-lm"], "exe").unwrap()
    }

    /// The same with the sanitizers of gcc; clang's need a runtime that not every
    /// machine has. `None` without gcc.
    fn build_checked(&self, files: &[(String, String)], flags: &[&str]) -> Option<PathBuf> {
        if Command::new("gcc").arg("--version").output().is_err() {
            println!("no gcc here: nothing was checked for undefined behaviour");
            return None;
        }
        let dir = self.cc.directory(files.iter().map(|(n, t)| (n, t))).unwrap();
        let sanitize = ["-std=c11", "-O1", "-g", "-Wall", "-Wextra", "-Werror", "-fno-sanitize-recover=all"];
        let mut all = flags_for(&dir, &sanitize, flags);
        all.push("-fsanitize=address,undefined,float-cast-overflow,float-divide-by-zero".into());
        let name = nihilo_native::cc::hash([dir.as_os_str().as_encoded_bytes(), all.concat().as_bytes()]);
        let exe = dir.with_file_name(format!("{name}.checked"));
        let units = sources_in(files).map(|f| dir.join(f));
        let out = Command::new("gcc").args(&all).args(units).arg("-o").arg(&exe).arg("-lm").output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        Some(exe)
    }
}

fn sources_in(files: &[(String, String)]) -> impl Iterator<Item = &String> {
    files.iter().map(|(n, _)| n).filter(|n| n.ends_with(".c"))
}
fn flags_for(dir: &Path, general: &[&str], own: &[&str]) -> Vec<String> {
    let mut all: Vec<String> = general.iter().chain(own).map(|s| s.to_string()).collect();
    all.extend([format!("-I{}", dir.display()), "-include".into(), format!("{}/names.h", dir.display())]);
    all
}

fn succeed(exe: &Path, args: &[&str]) -> Output {
    let out = Command::new(exe).args(args).output().unwrap();
    let said = [out.stdout.as_slice(), out.stderr.as_slice()].concat();
    assert!(out.status.success(), "{}: {}", out.status, String::from_utf8_lossy(&said));
    out
}

fn owned(files: &[(&str, &str)]) -> Vec<(String, String)> {
    files.iter().map(|(name, text)| (name.to_string(), text.to_string())).collect()
}

/// Runs a program that ends with 0 when every check in it holds.
fn check(part: &str, name: &str, program: &str) {
    check_with(part, name, program, |_, _| Vec::new());
}

fn check_with(part: &str, name: &str, program: &str, more: impl Fn(&Rig, PartId) -> Vec<(String, String)>) {
    let rig = Rig::new();
    let id = rig.part(part);
    let mut files = rig.sources(id);
    files.extend(more(&rig, id));
    files.push((format!("test_{name}"), program.into()));
    succeed(&rig.build(&files, &[]), &[]);
    if let Some(exe) = rig.build_checked(&files, &[]) {
        succeed(&exe, &[]);
    }
}

#[test]
fn terminal() {
    check("term", "terminal.c", include_str!("models/terminal.c"));
}

#[test]
fn button() {
    check("sw", "button.c", include_str!("models/button.c"));
}

#[test]
fn buffer() {
    check("shift", "buffer.c", include_str!("models/buffer.c"));
}

#[test]
fn ws2812b() {
    check("light", "ws2812b.c", include_str!("models/ws2812b.c"));
}

#[test]
fn usb_host() {
    check("host", "usb_host.c", include_str!("models/usb_host.c"));
}

#[test]
fn sht40() {
    check("env", "sht40.c", include_str!("models/sht40.c"));
}

#[test]
fn ssd1306() {
    let rows = ("ssd1315_rows.h", include_str!("models/ssd1315_rows.h"));
    check_with("oled", "ssd1306.c", include_str!("models/ssd1306.c"), |_, _| owned(&[rows]));
}

#[test]
fn sht40_driver() {
    let driver = ["sht40_drv.c", "sht40_drv.h"];
    check_with("env", "sht40_drv.c", include_str!("models/sht40_drv.c"), |rig, part| [owned(HAL), rig.driver(part, &driver)].concat());
}
