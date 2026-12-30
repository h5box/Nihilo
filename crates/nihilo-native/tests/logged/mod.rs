//! A clang that writes down what it is asked for.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const LOG: &str = "NIHILO_TEST_LOG";

pub struct Logged {
    log: PathBuf,
    read: usize,
}

impl Logged {
    fn asked(&self) -> Vec<String> {
        std::fs::read_to_string(&self.log).unwrap_or_default().lines().map(String::from).collect()
    }

    /// Sorted: files that were compiled by name, `? file` for those that were only
    /// preprocessed, `link`.
    pub fn news(&mut self) -> Vec<String> {
        let asked = self.asked();
        let file = |rest: &str| Path::new(rest.split(' ').next().unwrap()).file_name().unwrap().to_string_lossy().into_owned();
        let name = |line: &String| match (line.split_once(" -c "), line.split_once(" -E -P ")) {
            (Some((_, rest)), _) => file(rest),
            (_, Some((_, rest))) => format!("? {}", file(rest)),
            _ => "link".to_string(),
        };
        let mut news: Vec<String> = asked[self.read..].iter().filter(|l| *l != "--version").map(name).collect();
        self.read = asked.len();
        news.sort();
        news
    }

    /// How often somebody wanted to know the version so far.
    pub fn versions(&self) -> usize {
        self.asked().iter().filter(|l| *l == "--version").count()
    }
}

/// Starts the test of this name once more, with such a compiler and a cache of its
/// own in the empty directory that `dir` makes.
pub fn with_logged_clang(test: &str, dir: impl FnOnce() -> PathBuf, body: impl Fn(Logged)) {
    if let Some(log) = std::env::var_os(LOG) {
        return body(Logged { log: log.into(), read: 0 });
    }
    let dir = dir();
    let clang = dir.join("clang");
    std::fs::write(&clang, format!("#!/bin/sh\necho \"$*\" >> \"${LOG}\"\nexec clang \"$@\"\n")).unwrap();
    std::fs::set_permissions(&clang, PermissionsExt::from_mode(0o755)).unwrap();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(["--exact", test, "--nocapture"]).env("NIHILO_CLANG", &clang);
    let status = command.env("NIHILO_CACHE", dir.join("cache")).env_remove("NIHILO_COMPILED").env(LOG, dir.join("log")).status().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(status.success());
}
