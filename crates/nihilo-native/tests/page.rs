//! The simulator as a module for a page: it does what the native one does, to the last bit.

// The bridge between the two is a program that a system without a shell does not start.
#![cfg(unix)]

mod fake;

use nihilo_ir::{Design, SimReport};
use nihilo_lang::Project;
use nihilo_native::build::Image;
use nihilo_native::{RunOptions, build_firmware, page, run_scenario, small};
use std::path::PathBuf;
use std::process::Command;

/// The module as a program that speaks like the native one. None without Node.
fn as_a_program(p: &Project, d: &Design, name: &str) -> Option<Image> {
    if Command::new("node").arg("--version").output().is_err() {
        println!("no Node here: the module for a page is compiled and not run");
        return None;
    }
    let module = page::build(p, d, &build_firmware(p, d).unwrap()).unwrap_or_else(|e| panic!("{e:#?}"));
    let exe = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("page-{name}.mjs"));
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/page/bridge.mjs"), &exe).unwrap();
    std::fs::set_permissions(&exe, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    std::fs::copy(&module, format!("{}.wasm", exe.display())).unwrap();
    Some(Image { exe, hash: name.into(), answers: None, programs: Vec::new() })
}

/// Without what is another number in every run.
fn told(mut r: SimReport) -> SimReport {
    r.host_seconds = 0.0;
    r
}

#[test]
fn a_page_says_and_shows_the_same() {
    let Some((d, _)) = fake::example() else { return };
    let p = fake::example_project();
    let native = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let Some(module) = as_a_program(&p, &d, "sentinel") else { return };
    let o = RunOptions { waves: Vec::new(), frames_every: Some(0.02), readings: true, ..RunOptions::default() };
    for sc in &d.scenarios {
        let run = |image: &Image| run_scenario(&mut fake::start(image, &d, sc), &d, sc, &o).unwrap_or_else(|e| panic!("{e:?}"));
        let (a, b) = (run(&native), run(&module));
        println!("{}: {:.0} times the clock, native {:.0}", sc.name, b.seconds / b.host_seconds, a.seconds / a.host_seconds);
        assert_eq!(told(a), told(b), "{}", sc.name);
    }
}
