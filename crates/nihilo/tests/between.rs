//! A large machine is played with its boards in their small form, and what comes of it is what the boards in full say.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const LEVER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/lever");

/// Two pairs of the boards of `examples/lever`: who touches the one is heard by its hub and by no other. 26 s of four programs are more than
/// anybody waits for in full.
const PAIRS: &str = "use hub, tip
machine Pairs {
    repeat n 1..2 {
        hub$n: Hub { without tip }
        tip$n: Tip(NUMBER: $n) { without bench term }
        cable lead$n from hub$n/out to tip$n/plug { length 350mm; section 0.14mm2; wire P1 to P1; wire P2 to P2; wire P4 to P4 }
    }
    limits { cable-drop 3% }
}
scenario touched for 26s {
    at 200ms press tip1/touch for 100ms
    at 25s press tip2/touch for 100ms
    expect hub1/term \"tip 1 touched\" by 500ms
    expect hub1/term never \"tip 2\"
    expect hub2/term never \"tip\" to 25s
    expect hub2/term \"tip 2 touched\" by 25.3s
}
";

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Dir {
    fn change(&self, file: &str, old: &str, new: &str) {
        let path = self.0.join(file);
        let before = std::fs::read_to_string(&path).unwrap();
        assert!(before.contains(old), "{old} in {file}");
        std::fs::write(&path, before.replacen(old, new, 1)).unwrap();
    }

    fn sim(&self, more: &[&str]) -> (Value, Vec<String>) {
        self.run(&[&["sim"], more].concat())
    }

    fn run(&self, words: &[&str]) -> (Value, Vec<String>) {
        let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).arg("-C").arg(&self.0).arg("--json").args(words).output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}{}", String::from_utf8_lossy(&out.stderr)));
        let codes = v["diagnostics"].as_array().unwrap().iter().map(|d| d["code"].as_str().unwrap().to_string()).collect();
        (v, codes)
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        match e.path() {
            dir if dir.is_dir() => copy(&dir, &to.join(e.file_name())),
            file => drop(std::fs::copy(file, to.join(e.file_name())).unwrap()),
        }
    }
}

fn pairs(name: &str) -> Dir {
    let dir = Dir(std::env::temp_dir().join(format!("nihilo-between-{name}-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    for part in ["hub/hw", "hub/fw", "tip/hw", "tip/fw"] {
        copy(&Path::new(LEVER).join(part), &dir.0.join(part));
    }
    for file in ["hub/nihilo.toml", "tip/nihilo.toml"] {
        std::fs::copy(Path::new(LEVER).join(file), dir.0.join(file)).unwrap();
    }
    std::fs::write(dir.0.join("nihilo.toml"), "[machine]\nname = \"pairs\"\n").unwrap();
    std::fs::create_dir_all(dir.0.join("hw")).unwrap();
    std::fs::write(dir.0.join("hw/main.nhl"), PAIRS).unwrap();
    dir
}

/// What was promised, and whether it was kept.
fn verdicts(v: &Value) -> Vec<(String, bool)> {
    let checks = v["result"]["runs"][0]["checks"].as_array().unwrap();
    checks.iter().map(|c| (c["text"].as_str().unwrap().to_string(), c["passed"].as_bool().unwrap())).collect()
}

fn said<'a>(v: &'a Value, code: &str) -> &'a str {
    v["diagnostics"].as_array().unwrap().iter().find(|d| d["code"] == code).unwrap_or_else(|| panic!("no {code}: {v:#}"))["message"]
        .as_str()
        .unwrap()
}

#[test]
fn what_boards_say_to_each_other_is_what_they_say_in_full() {
    let dir = pairs("same");
    let (small, codes) = dir.sim(&[]);
    let run = &small["result"]["runs"][0];
    assert_eq!((&small["ok"], &run["form"], codes), (&true.into(), &"small".into(), vec!["S055".to_string()]), "{small:#}");
    let told = said(&small, "S055");
    assert!(
        told.contains("all 4 boards")
            && told.contains("in all 2 scenarios of the boards and in 1 more with what they met")
            && told.contains("the program of tip1, tip2 has macros"),
        "{told}"
    );
    // What a small form does not know it does not tell.
    assert!(run["nodes"][0]["parts"].is_null() && run["nodes"][0]["supply"]["peak_amps"].is_null(), "{run:#}");
    let (full, codes) = dir.sim(&["--whole"]);
    assert!(codes.is_empty() && full["result"]["runs"][0]["form"].is_null(), "{full:#}");
    assert!(full["result"]["runs"][0]["nodes"][0]["supply"]["peak_amps"].as_f64().unwrap() > 0.0);
    assert_eq!(verdicts(&small), verdicts(&full));
    let heard = |v: &Value, at: &str| v["result"]["runs"][0]["nodes"][0]["consoles"][at].as_str().unwrap().to_string();
    for at in ["hub1/term", "hub2/term"] {
        assert_eq!(heard(&small, at), heard(&full, at));
    }
    assert_eq!(heard(&small, "hub2/term"), "tip 2 touched\n");

    // A wire that is cut is the business of the machine, and so is a promise that it breaks.
    dir.change("hw/main.nhl", "    at 25s press", "    at 10s cut lead2.P2\n    at 25s press");
    let (small, codes) = dir.sim(&[]);
    let (full, _) = dir.sim(&["--whole"]);
    assert_eq!((&small["ok"], codes), (&false.into(), vec!["S055".to_string(), "S001".to_string()]), "{small:#}");
    assert_eq!(verdicts(&small), verdicts(&full));
}

#[test]
fn what_the_small_form_was_not_tried_with_is_played_in_full() {
    let dir = pairs("left");
    // Each board alone has been at 25 C only, and the hub has fed no other: both is tried.
    dir.change("hw/main.nhl", "for 26s {", "for 26s {\n    ambient 35C");
    let (v, codes) = dir.sim(&[]);
    assert_eq!((&v["ok"], codes), (&true.into(), vec!["S055".to_string()]), "{v:#}");
    assert!(said(&v, "S055").contains("in 3 more"), "{v:#}");

    // A hub that is never plugged in has nothing to feed a tip with.
    let hub = std::fs::read_to_string(dir.0.join("hub/hw/main.nhl")).unwrap();
    let asleep = format!("{}scenario unplugged for 100ms {{\n    set host.connected 0\n}}\n", &hub[..hub.find("scenario ").unwrap()]);
    std::fs::write(dir.0.join("hub/hw/main.nhl"), asleep).unwrap();
    let (v, codes) = dir.sim(&[]);
    assert_eq!((&v["ok"], codes), (&true.into(), vec!["S045".to_string()]), "{v:#}");
    let told = said(&v, "S045");
    assert!(told.contains("taken from hub1/VBUS") && told.contains("no trial with that board alone came as far"), "{told}");
    assert!(v["result"]["runs"][0]["form"].is_null());
    std::fs::write(dir.0.join("hub/hw/main.nhl"), hub).unwrap();

    // Nobody has asked this board anything, so nobody knows what its small form is worth.
    dir.change("hw/main.nhl", "\n    ambient 35C", "");
    dir.change(
        "tip/hw/main.nhl",
        "scenario touched for 500ms {\n    at 100ms press touch for 100ms\n    expect term \"tip 0 touched\\n\" by 300ms\n}\n",
        "",
    );
    let (v, codes) = dir.sim(&[]);
    assert_eq!((&v["ok"], codes), (&true.into(), vec!["S056".to_string()]), "{v:#}");
    assert!(said(&v, "S056").contains("`tip` has no scenario") && v["result"]["runs"][0]["form"].is_null(), "{v:#}");
}

#[test]
fn a_comparison_holds_for_the_scenarios_as_they_are() {
    let dir = Dir(std::env::temp_dir().join(format!("nihilo-between-one-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    copy(&Path::new(LEVER).join("tip"), &dir.0);
    let _ = std::fs::remove_dir_all(dir.0.join("build"));
    let hw = "hw/main.nhl";
    dir.change(hw, "scenario touched", "scenario quiet for 100ms {\n    expect term never \"tip\"\n}\n\nscenario touched");
    let same = |words: &[&str]| {
        let (v, _) = dir.run(words);
        assert_eq!(v["ok"], true, "{v:#}");
        v["result"]["form"]["same"].clone()
    };
    assert_eq!(same(&["small", "touched"]), serde_json::json!(["touched"]));
    // For the same program what was found before still holds, wherever in the file it stands,
    dir.change(hw, "scenario quiet", "\n\nscenario quiet");
    assert_eq!(same(&["small", "quiet"]), serde_json::json!(["quiet", "touched"]));
    // but not for a scenario that says something else under its old name,
    dir.change(hw, "press touch for 100ms", "press touch for 50ms");
    assert_eq!(same(&["small", "quiet"]), serde_json::json!(["quiet"]));
    // nor for one that is gone.
    assert_eq!(same(&["small", "touched"]), serde_json::json!(["quiet", "touched"]));
    dir.change(hw, "scenario quiet for 100ms {\n    expect term never \"tip\"\n}\n", "");
    assert_eq!(same(&["small", "touched"]), serde_json::json!(["touched"]));
}
