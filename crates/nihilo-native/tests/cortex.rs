//! The core of Arm microcontrollers without its instructions, `rt/nh_cortex.c`, against what
//! Arm's manuals say. The tests are C programs in cortex/; rig.h there says how they work.

use std::path::Path;
use std::process::Command;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// Builds the program as `name` with this compiler and runs it. It says `ok` or what is wrong.
fn run(name: &str, compiler: &str, more: &[&str]) {
    let exe = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cortex-{name}"));
    let mut build = Command::new(compiler);
    build.current_dir(ROOT).args(["-std=c11", "-O1", "-g", "-Wall", "-Wextra", "-Werror", "-Irt", "-Itests/cortex"]).args(more);
    build.args(["rt/nh_cortex.c", "tests/cortex/core.c", "tests/cortex/rig.c", "-o"]).arg(&exe);
    let built = build.output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let out = Command::new(exe).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), "ok", "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn does_what_the_manuals_say() {
    run("plain", &std::env::var("NIHILO_CLANG").unwrap_or_else(|_| "clang".into()), &[]);
}

/// clang's sanitizers need a runtime that not every installation has.
#[test]
fn does_so_under_sanitizers() {
    if Command::new("gcc").arg("--version").output().is_err() {
        println!("skipped: gcc is not installed");
        return;
    }
    run("sanitized", "gcc", &["-fsanitize=address,undefined", "-fno-sanitize-recover=all"]);
}
