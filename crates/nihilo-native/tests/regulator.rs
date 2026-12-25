//! How a regulator leads Newton's method over its straight pieces.

use std::process::Command;

#[test]
fn goes_on_with_the_first_piece() {
    let exe = format!("{}/regulator", env!("CARGO_TARGET_TMPDIR"));
    let clang = std::env::var("NIHILO_CLANG").unwrap_or("clang".into());
    let root = env!("CARGO_MANIFEST_DIR");
    let (include, own, math) = (format!("-I{root}/rt"), format!("{root}/tests/regulator.c"), format!("{root}/rt/nh_math.c"));
    let flags = ["-O2", "-ffp-contract=off", "-Wall", "-Wextra", "-Werror", "-Wno-unused-function", &include, &own, &math];
    assert!(Command::new(clang).args(flags).args(["-o", &exe, "-lm"]).status().expect("clang runs").success());
    let out = Command::new(exe).output().expect("the test program runs");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{}", text.lines().rev().take(8).collect::<Vec<_>>().join("\n"));
}
