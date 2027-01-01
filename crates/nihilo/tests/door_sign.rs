//! `examples/door-sign`: every scenario is played again, and the program that its signs ask for their pages still passes its own tests. The
//! device lives longer than the packages and drivers that it is made of, which move on below it.

mod cli;

use cli::nihilo;
use std::path::{Path, PathBuf};
use std::process::Command;

fn sign() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/door-sign")
}

#[test]
fn it_does_what_its_source_says() {
    let v = nihilo(&sign(), &["sim"]);
    let runs = v["result"]["runs"].as_array().unwrap_or_else(|| panic!("{v:#}"));
    let wrong: Vec<_> = runs.iter().filter(|r| r["passed"] != true).map(|r| &r["scenario"]).collect();
    assert!(v["ok"] == true && wrong.is_empty(), "{wrong:?}: {:#}", v["diagnostics"]);
    // The one by which `limits` holds half a year, what it does without a network, and the first day.
    for needed in ["hour", "no-network", "first-day"] {
        assert!(runs.iter().any(|r| r["scenario"] == needed), "no `{needed}` in {runs:#?}");
    }
}

#[test]
fn its_server_passes_its_own_tests() {
    let out = Command::new("python3").args(["-B", "-m", "unittest"]).current_dir(sign().join("server")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}
