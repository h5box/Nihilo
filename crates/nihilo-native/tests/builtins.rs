//! The routines behind `*`, `/` and `float` on small chips, against the host.

use std::process::Command;

#[test]
fn builtins_agree_with_the_host() {
    let dir = env!("CARGO_TARGET_TMPDIR");
    let exe = format!("{dir}/builtins");
    let clang = std::env::var("NIHILO_CLANG").unwrap_or("clang".into());
    let source = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/builtins.c");
    let flags = ["-O2", "-fno-builtin", "-Wall", "-Wextra", "-Werror", source, "-o", &exe, "-lm"];
    assert!(Command::new(clang).args(flags).status().expect("clang runs").success());
    let out = Command::new(exe).arg("1000000").output().expect("the test program runs");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "ok");
}
