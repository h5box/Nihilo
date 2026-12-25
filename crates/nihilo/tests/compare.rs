//! `nihilo compare`: a record against the simulated device.

mod cli;

use cli::{Dir, codes, nihilo};
use serde_json::Value;
use std::path::Path;

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let to = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy(&e.path(), &to);
        } else {
            std::fs::copy(e.path(), to).unwrap();
        }
    }
}

/// A device that measures its own chip, whose package says this of the cycles.
fn device(name: &str, cycles: &str) -> Dir {
    let dir = Dir::new(name);
    let chip = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/mcu/ch32v003");
    let own = dir.0.join("packages/own/chip");
    copy(&chip, &own);
    let _ = std::fs::remove_dir_all(own.join("test"));
    let text = std::fs::read_to_string(own.join("package.nhl")).unwrap();
    let ram = "ram 2KiB at 0x20000000\n";
    assert_eq!(text.matches(ram).count(), 1);
    std::fs::write(own.join("package.nhl"), text.replace(ram, &format!("{ram}{cycles}\n"))).unwrap();
    std::fs::write(dir.0.join("main.nhl"), include_str!("compare/main.nhl").replace("mcu/ch32v003", "own/chip")).unwrap();
    std::fs::write(dir.0.join("main.c"), include_str!("compare/main.c")).unwrap();
    let manifest = "[device]\nname = \"measured\"\nversion = \"0.1.0\"\nhardware = \"main.nhl\"\nfirmware = [\"main.c\"]\n";
    std::fs::write(dir.0.join("nihilo.toml"), manifest).unwrap();
    dir
}

/// What it says to its terminal.
fn said(dir: &Dir) -> String {
    let v = nihilo(&dir.0, &["sim"]);
    assert_eq!(v["ok"], true, "{v:#}");
    v["result"]["runs"][0]["nodes"][0]["consoles"]["term"].as_str().unwrap().to_string()
}

fn differ(v: &Value) -> Vec<&str> {
    let all = v["result"]["values"].as_array().unwrap_or_else(|| panic!("{v:#}"));
    all.iter().filter(|x| x["agrees"] == false).map(|x| x["name"].as_str().unwrap()).collect()
}

/// The record comes from chips whose tables were bent on purpose: the comparison names each bend
/// and nothing else.
#[test]
fn it_finds_what_was_bent() {
    let ours = device("compare-ours", "");
    let record = ours.0.join("record.txt");
    let compared = |args: &[&str]| nihilo(&ours.0, &[&["compare", "record.txt"], args].concat());
    std::fs::write(&record, said(&ours)).unwrap();
    // The core wakes up between two edges of the clock that SysTick counts, so a number of cycles is
    // one more or less from time to time; a bend makes it sixteen more or less.
    std::fs::write(ours.0.join("tolerances.txt"), "* 1 # when the counter is read\n").unwrap();
    let same = compared(&[]);
    assert_eq!((same["ok"].as_bool(), differ(&same).len()), (Some(true), 0), "{same:#}");
    assert_eq!(same["result"]["values"].as_array().unwrap().len(), 11, "{same:#}");
    // Its greeting and its farewell.
    assert_eq!(same["result"]["lines_not_read"], 2);

    for (cycles, bent) in [
        ("cycles load 3 unit-load 3", &["load", "load_use", "unit_load"][..]),
        ("cycles load-use 1", &["load_use"]),
        ("cycles unit-store 7 branch 4", &["unit_store", "branch_taken"]),
        ("cycles jump 2 store 1", &["store", "jump"]),
        ("cycles csr 3", &["csr"]),
    ] {
        let theirs = device("compare-theirs", cycles);
        std::fs::write(&record, said(&theirs)).unwrap();
        let v = compared(&[]);
        assert_eq!((v["ok"].as_bool(), differ(&v)), (Some(false), bent.to_vec()), "{cycles}: {v:#}");
    }

    // The last record is the one of the CSR; what is allowed stands beside the program or is named.
    std::fs::write(ours.0.join("tolerances.txt"), "* 1\ncsr 100% # nobody has a use for it\n").unwrap();
    assert_eq!(differ(&compared(&[])), [""; 0]);
    std::fs::write(ours.0.join("others.txt"), "* 1\n*csr 30\n").unwrap();
    assert_eq!(differ(&compared(&["--tolerances", "others.txt"])), ["csr"]);
    std::fs::write(ours.0.join("others.txt"), "* 1\n*csr 33\nnothing 5\n").unwrap();
    let v = compared(&["--tolerances", "others.txt"]);
    assert_eq!((v["ok"].as_bool(), codes(&v)), (Some(true), vec!["T014"]), "{v:#}");
    std::fs::write(ours.0.join("others.txt"), "*csr much\n").unwrap();
    assert_eq!(codes(&compared(&["--tolerances", "others.txt"])), ["T014"]);

    // A record may have lost what stood in front of its lines. One that the simulation does not have is one
    // that differs; one more in there is told.
    let text = std::fs::read_to_string(&record).unwrap();
    std::fs::write(&record, format!("{}  heat 5\r\n", text.replace("done\r\n", "").replace("  ", "").replace("jump ", "leap "))).unwrap();
    let v = compared(&[]);
    assert_eq!((differ(&v), v["result"]["only_simulated"][0].as_str()), (vec!["leap", "heat"], Some("jump")), "{v:#}");
    std::fs::write(&record, "nothing of use\n").unwrap();
    assert_eq!(codes(&compared(&[])), ["T014"]);
}
