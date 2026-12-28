//! Ways for joints, `registry/firmware/motion`, against the fastest there are: those of Ruckig.

use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use std::path::{Path, PathBuf};
use std::process::Command;

const FILES: &[(&str, &str)] = &[
    ("firmware/foc/foc.h", include_str!("../../../registry/firmware/foc/foc.h")),
    ("firmware/foc/foc.c", include_str!("../../../registry/firmware/foc/foc.c")),
    ("firmware/motion/motion.h", include_str!("../../../registry/firmware/motion/motion.h")),
    ("firmware/motion/motion.c", include_str!("../../../registry/firmware/motion/motion.c")),
    ("motion_case.c", include_str!("motion/motion_case.c")),
    ("motion_stop.c", include_str!("motion/motion_stop.c")),
];

fn cc() -> Cc {
    Cc::shared(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("motion")).unwrap()
}

fn program(main: &str) -> PathBuf {
    let cc = cc();
    let dir = cc.directory(FILES.iter().copied()).unwrap();
    let include = format!("-I{}", dir.join("firmware/motion").display());
    let flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).chain([include]).collect();
    let units = ["firmware/foc/foc.c", "firmware/motion/motion.c", main].map(|f| (dir.join(f), flags.clone()));
    let built = cc.objects(&units, Key::Path).unwrap();
    for b in &built {
        assert!(b.warnings.0.is_empty(), "{:?}", b.warnings);
    }
    let objects: Vec<PathBuf> = built.into_iter().map(|b| b.path).collect();
    cc.link(&objects, &["-lm"], "exe").unwrap()
}

/// 7000 ways of one joint and of six. The limits hold, nothing jumps, the end is met; from rest none
/// takes longer than the fastest, from a motion few do.
#[test]
fn as_fast_as_ruckig() {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    let there = Command::new(&python).args(["-c", "import numpy, ruckig"]).output();
    if !there.is_ok_and(|o| o.status.success()) {
        println!("skipped: no Python with ruckig (set NIHILO_PYTHON)");
        return;
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/motion/ruckig_referee.py");
    let out = Command::new(&python).arg(script).arg(program("motion_case.c")).output().unwrap();
    println!("{}", String::from_utf8_lossy(&out.stdout));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

/// Against the formulas of a ramp with rounded corners.
#[test]
fn stops_where_the_formula_says() {
    let out = Command::new(program("motion_stop.c")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
}
