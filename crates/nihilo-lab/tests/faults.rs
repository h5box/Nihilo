//! `nihilo faults`, by devices whose answer is known: plan/faults.md, section 6.

use nihilo_ir::{Design, Diag};
use nihilo_lab::faults::list;
use nihilo_lang::{Project, compile};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

fn root(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/faults").join(name)
}

fn device(name: &str) -> (Project, Design) {
    let p = Project::load(&root(name)).unwrap_or_else(|e| panic!("{e:?}"));
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    (p, d)
}

/// Names and merging as `plan/faults/count.py --list` prints them, which reads netlist and packages by
/// itself. The order is another one, so what is the same as what is compared, not which name comes first.
#[test]
fn every_fault_by_its_name() {
    for name in ["heater-one-switch", "stop-two-channels", "feedback-opens"] {
        let (_, d) = device(name);
        let text = std::fs::read_to_string(root(&format!("names/{name}.txt"))).unwrap();
        let mut theirs: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for line in text.lines() {
            let (fault, first) = line.split_once(" = ").unwrap_or((line, line));
            theirs.entry(first).or_default().insert(fault);
        }
        let all = list::faults(&d);
        let cases = list::cases(&d, &all);
        let ours: BTreeSet<BTreeSet<&str>> = cases.iter().map(|c| c.faults.iter().map(|f| all[*f].name.as_str()).collect()).collect();
        assert_eq!(ours, theirs.into_values().collect(), "{name}");
    }
}

/// A device whose servos and cells stand beside the board, so that no pads lie side by side.
#[test]
fn a_whole_robot_arm() {
    let p = Project::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/arm-driver")).unwrap();
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let all = list::faults(&d);
    // Three that a review of this board found by hand, plan/reviews/arm-driver.md, 5.
    for name in ["qswitch always-on", "both.Y to V3V3", "stop.P1 to stop.P2"] {
        assert_eq!(list::named(&d, &all, name).unwrap().len(), 1, "{name}");
    }
    let cases = list::cases(&d, &all);
    assert!(cases.len() < all.len() && cases.iter().map(|c| c.faults.len()).sum::<usize>() == all.len());
}

/// Both ways round, a whole part, and what is no fault.
#[test]
fn a_fault_is_found_by_its_name() {
    let (_, d) = device("heater-one-switch");
    let all = list::faults(&d);
    let named = |wanted: &str| -> Result<Vec<&str>, Diag> {
        list::named(&d, &all, wanted).map(|found| found.iter().map(|f| all[*f].name.as_str()).collect())
    };
    assert_eq!(named("q always-on").unwrap(), ["q always-on"]);
    assert_eq!(named("mat.P2 to mat.P1").unwrap(), ["mat.P1 to mat.P2"]);
    assert_eq!(named("rtop").unwrap(), ["rtop double", "rtop half", "rtop open", "rtop short"]);
    let e = named("q always-off").unwrap_err();
    assert_eq!((e.code.as_str(), e.help.as_deref()), ("H005", Some("did you mean `q always-on`?")));
    let e = named("supply").unwrap_err();
    assert_eq!((e.code.as_str(), e.message.as_str()), ("H005", "nothing at `supply` breaks by itself"));
}
