//! Files that cannot be written, and files that others have written in their way.

mod cli;

use cli::{Dir, codes, nihilo};
use serde_json::Value;
#[cfg(unix)]
use std::path::Path;

/// The program under a limit for the size of a file, in units of 1024 bytes, as a shell sets it.
#[cfg(unix)]
fn limited(dir: &Path, kilobytes: u32, args: &str) -> (Option<i32>, Value) {
    let line = format!("ulimit -f {kilobytes}; exec \"$0\" --json {args}");
    let out = std::process::Command::new("bash").current_dir(dir).args(["-c", &line, env!("CARGO_BIN_EXE_nihilo")]).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    (out.status.code(), serde_json::from_str(&text).unwrap_or_else(|e| panic!("{args}: {e}: {:?} {text}", out.status)))
}

/// A project is there completely or not at all.
#[cfg(unix)]
#[test]
fn half_a_project() {
    let dir = Dir::new("half");
    let (code, v) = limited(&dir.0, 4, "init new/one --from sentinel");
    assert_eq!((code, codes(&v)), (Some(1), vec!["T001"]), "{v:#}");
    assert!(!dir.0.join("new").exists(), "it has made that directory");

    // What was there before stays, and is all that stays.
    let mine = dir.0.join("mine");
    std::fs::create_dir_all(mine.join("fw")).unwrap();
    std::fs::write(mine.join("notes.txt"), "mine").unwrap();
    let (code, v) = limited(&dir.0, 4, "init mine --from sentinel");
    assert_eq!((code, codes(&v)), (Some(1), vec!["T001"]), "{v:#}");
    let left = |d: &Path| {
        let mut names: Vec<_> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name()).collect();
        names.sort();
        names
    };
    assert_eq!((left(&mine), left(&mine.join("fw"))), (vec!["fw".into(), "notes.txt".into()], vec![]));
    assert_eq!(nihilo(&dir.0, &["init", "mine", "--from", "sentinel"])["ok"], true);
}

/// Every command that writes says so when it cannot, and leaves no half a file with the name of a whole one.
#[cfg(unix)]
#[test]
fn a_limit_for_files() {
    let dir = Dir::new("limit");
    assert_eq!(nihilo(&dir.0, &["init", "--name", "gadget"])["ok"], true);
    assert_eq!(nihilo(&dir.0, &["firmware"])["ok"], true);
    assert_eq!(nihilo(&dir.0, &["view"])["ok"], true);
    for (args, file) in [("view", "build/view.html"), ("firmware", "build/firmware"), ("sim --wave V3V3", "build/sim")] {
        let there = std::fs::read(dir.0.join(file)).ok();
        let (code, v) = limited(&dir.0, 0, args);
        assert_eq!((code, codes(&v).last()), (Some(1), Some(&"T001")), "{args}: {v:#}");
        assert_eq!(std::fs::read(dir.0.join(file)).ok(), there, "{file}");
        let left: Vec<_> =
            std::fs::read_dir(dir.0.join(file)).into_iter().flatten().map(|e| e.unwrap().path()).filter(|p| !p.is_dir()).collect();
        assert_eq!(left, [""; 0].map(std::path::PathBuf::from), "{args}");
    }
    let source = dir.0.join("hw/main.nhl");
    let before = std::fs::read(&source).unwrap();
    let (code, v) = limited(&dir.0, 0, "add sensor/sht40");
    assert_eq!((code, codes(&v)), (Some(1), vec!["T001"]), "{v:#}");
    assert_eq!(std::fs::read(&source).unwrap(), before);
    // The compiler of the firmware is stopped by the system: also a sentence and not the end.
    let (code, v) = limited(&dir.0, 0, "check");
    assert!(code.is_some() && v["diagnostics"].is_array(), "{v:#}");
}

/// Text from old Macs, and from programs that still write like them: a line ends with CR alone.
#[test]
fn lines_that_end_with_a_return() {
    let dir = Dir::new("return");
    assert_eq!(nihilo(&dir.0, &["init", "--name", "gadget"])["ok"], true);
    let source = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&source).unwrap();
    assert!(text.contains("//"));
    let netlist = || nihilo(&dir.0, &["check", "--netlist"]);
    netlist(); // The first one chooses the pins, says so, and writes them into nihilo.lock.
    let usual = netlist();
    for end in ["\r", "\r\n"] {
        std::fs::write(&source, text.replace('\n', end)).unwrap();
        let v = netlist();
        assert_eq!(
            (v["ok"].as_bool(), &v["result"], &v["diagnostics"]),
            (Some(true), &usual["result"], &usual["diagnostics"]),
            "{end:?}: {v:#}"
        );
        // A mistake stands in its line, and that line is shown.
        std::fs::write(&source, format!("{text}wrong here // too\nand here\n").replace('\n', end)).unwrap();
        let line = text.lines().count() + 1;
        assert_eq!(netlist()["diagnostics"][0]["span"]["line"], line, "{end:?}");
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(&dir.0).arg("check").output().unwrap();
        let shown = String::from_utf8(out.stdout).unwrap();
        assert!(shown.contains(&format!(" {line} | wrong here // too\n")), "{end:?}: {shown}");
        // What `add` puts in ends like the rest.
        std::fs::write(&source, text.replace('\n', end)).unwrap();
        assert_eq!(nihilo(&dir.0, &["add", "sensor/sht40"])["ok"], true);
        let now = std::fs::read_to_string(&source).unwrap();
        assert!(now.contains("sensor/sht40") && now.replace(end, "").find(['\r', '\n']).is_none(), "{end:?}: {now:?}");
        assert_eq!(nihilo(&dir.0, &["check"])["ok"], true, "{end:?}");
    }
}

/// What goes into a file or to another program has few lines on how far it is: of each piece of work the first and the last one, and one in ten seconds
/// in between. An agent pays for each of them. What the command has found out is all there.
#[test]
fn few_lines_where_nobody_watches() {
    let dir = Dir::new("few-lines");
    assert_eq!(nihilo(&dir.0, &["init", "thing"])["ok"], true);
    let begin = std::time::Instant::now();
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo"))
        .current_dir(dir.0.join("thing"))
        .env("NIHILO_CACHE", dir.0.join("cache"))
        .args(["fab", "--draft"])
        .output()
        .unwrap();
    let (seconds, said) = (begin.elapsed().as_secs(), String::from_utf8(run.stderr).unwrap());
    assert!(run.status.success(), "{said}");
    // `test plan: 20 of 73 faulty boards`: what it is about, how many are done, and of what.
    let far = |line: &str| {
        let (before, after) = line.split_once(" of ")?;
        let (what, done) = before.rsplit_once(' ')?;
        Some((what.to_string(), done.parse::<usize>().ok()?, after.split(',').next()?.to_string()))
    };
    let mut pieces: Vec<(String, String, Vec<usize>)> = Vec::new();
    for (what, done, of) in said.lines().filter_map(far) {
        match pieces.last_mut() {
            Some((a, b, all)) if (&*a, &*b) == (&what, &of) && all.last() < Some(&done) => all.push(done),
            _ => pieces.push((what, of, vec![done])),
        }
    }
    assert!(pieces.iter().any(|(_, of, _)| of.ends_with(" faulty boards")), "{said}");
    for (what, of, all) in &pieces {
        assert!(all.len() as u64 <= 2 + seconds / 10, "{what} .. of {of}: {all:?} in {seconds} s");
    }
    // Where a piece of work ends it is told that all are done.
    let (.., last) = pieces.iter().find(|(_, of, _)| of.ends_with(" faulty boards")).unwrap();
    assert!(said.contains(&format!("{} of {} faulty boards", last.last().unwrap(), last.last().unwrap())), "{said}");
    for found in ["weight ", "cost ", "a good board in the jig"] {
        assert!(said.contains(found), "{found}: {said}");
    }
}
