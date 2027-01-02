//! What a board is judged by, found out once: the rules of the factory, and what the runs mean for its heat and its copper.

use crate::made_by::JUDGED;
use nihilo_fab::Shown;
use nihilo_ir::*;
use nihilo_lab::Watch;
use nihilo_lab::kept::{self, Kept};
use nihilo_lang::Project;
use nihilo_native::session::keeping;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::hash::{BuildHasher, RandomState};

/// Whether what is kept under this name is found again all the same: a share of all that is kept, where `NIHILO_ANSWERS` asks for that.
pub(super) fn drawn(name: &str) -> bool {
    // What is wrong with the variable has been told when the scenarios were played.
    let share = keeping(Default::default()).ok().flatten().and_then(|k| k.check);
    share.is_some_and(|n| RandomState::new().hash_one(name).is_multiple_of(n))
}

/// Something else came out than what was kept.
pub(super) fn another(what: &str, name: &str) -> Diag {
    let text = format!("{what} was kept from an earlier command, and now something else comes out ({})", name.get(..12).unwrap_or(name));
    Diag::error("T024", text).help("this is a fault of nihilo and not of the device: please report it")
}

/// What is kept under this name, or else what `make` finds.
fn once<T: Serialize + DeserializeOwned + PartialEq>(store: &Kept, name: &str, what: &str, make: impl FnOnce() -> T) -> Result<T, Diag> {
    once_or_again(store, name, what, drawn(name), make)
}

fn once_or_again<T: Serialize + DeserializeOwned + PartialEq>(
    store: &Kept,
    name: &str,
    what: &str,
    again: bool,
    make: impl FnOnce() -> T,
) -> Result<T, Diag> {
    let before = match store.get::<T>(name) {
        Some(kept) if !again => return Ok(kept),
        before => before,
    };
    let now = make();
    let same = before.as_ref().is_none_or(|b| *b == now);
    if before.is_none() || !same {
        // A number that no text holds would come back as another one.
        let whole = serde_json::to_vec(&now).ok().and_then(|text| serde_json::from_slice::<T>(&text).ok());
        if whole.is_some_and(|w| w == now) {
            store.put(name, &now);
        }
    }
    if same { Ok(now) } else { Err(another(what, name)) }
}

/// Without what the program does and the scenarios ask: nobody who looks at a board gets to see that.
fn of_the_board(d: &Design) -> Design {
    let bare = |sc: &Scenario| Scenario { steps: Vec::new(), expects: Vec::new(), cuts: Vec::new(), origin: None, ..sc.clone() };
    let mut seen = Design { firmware: Vec::new(), libraries: Vec::new(), notes: Vec::new(), ..d.clone() };
    seen.scenarios = d.scenarios.iter().map(bare).collect();
    seen.torn = d.torn.iter().map(bare).collect();
    seen
}

/// What the rules find on the board, and what may surprise whoever wrote the source.
pub fn checked_board(p: &Project, d: &Design, shown: &Shown, l: &Layout) -> Diags {
    let store = Kept::made_by(p.build_dir(), "rules", JUDGED);
    let mut seen = of_the_board(d);
    (seen.scenarios, seen.torn) = Default::default();
    // With the places in the source, to which the findings point.
    let text = |what: serde_json::Result<String>| what.expect("plain data");
    let name = kept::name(&[&text(serde_json::to_string(&seen)), &format!("{shown:?}"), &text(serde_json::to_string(l))]);
    let find = || {
        let (rules, remarks) = nihilo_geom::share::both(|| nihilo_fab::drc(&shown.stated(&seen), l), || nihilo_fab::remarks(&seen, l));
        let mut found = Diags::default();
        found.extend(rules);
        found.extend(remarks);
        found.0
    };
    once(&store, &name, "what the rules find on the board", find).map_or_else(Diags::from, Diags)
}

/// A run without what no board feels: what it has shown, printed and measured, and how long it took here.
fn of_the_run(r: &SimReport) -> SimReport {
    let of_node = |n: &NodeReport| {
        let mut n = n.clone();
        (n.consoles, n.lines, n.log, n.frames, n.waves) = Default::default();
        (n.readings, n.events, n.unread, n.firmware, n.worn) = Default::default();
        n
    };
    SimReport {
        scenario: r.scenario.clone(),
        fidelity: r.fidelity,
        passed: r.passed,
        seconds: r.seconds,
        host_seconds: 0.0,
        checks: Vec::new(),
        nodes: r.nodes.iter().map(of_node).collect(),
    }
}

/// [`crate::known::physics`] of what these runs do to the board, whatever the program printed meanwhile.
pub fn felt(p: &Project, d: &Design, l: Option<&Layout>, runs: &[SimReport], w: &mut Watch) -> Result<PhysicsReport, Diag> {
    let store = Kept::made_by(p.build_dir(), "physics", JUDGED);
    let (d, runs) = (of_the_board(&kept::unpriced(d)), runs.iter().map(of_the_run).collect::<Vec<_>>());
    let text = |what: serde_json::Result<String>| what.expect("plain data");
    let name = kept::name(&[&kept::beside_firmware(&d), &text(serde_json::to_string(&l)), &text(serde_json::to_string(&runs))]);
    once(&store, &name, "what the scenarios do to the board", || {
        w.say("computing how warm the board gets");
        crate::known::physics(&d, l, &runs)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_fab::LayoutOptions;

    fn store(what: &str) -> (std::path::PathBuf, Kept) {
        let dir = std::env::temp_dir().join(format!("nihilo-judged-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (dir.clone(), Kept::at(&dir))
    }

    #[test]
    fn what_no_text_holds_is_not_kept() {
        let (dir, store) = store("infinite");
        assert_eq!(once(&store, "a", "", || Some(f64::INFINITY)).unwrap(), Some(f64::INFINITY));
        assert_eq!(once(&store, "a", "", || Some(2.0)).unwrap(), Some(2.0), "nothing was there");
        assert_eq!(once(&store, "a", "", || Some(3.0)).unwrap(), Some(2.0));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn another_result_than_the_one_that_was_kept_is_told() {
        let (dir, store) = store("another");
        assert_eq!(once_or_again(&store, "a", "a number", true, || 1).unwrap(), 1);
        assert_eq!(once_or_again(&store, "a", "a number", true, || 1).unwrap(), 1);
        let told = once_or_again(&store, "a", "a number", true, || 2).unwrap_err();
        assert!(told.code == "T024" && told.message.starts_with("a number was kept"), "{told:?}");
        assert_eq!(once_or_again(&store, "a", "a number", false, || 1).unwrap(), 2, "the new one is kept");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The second time nothing is computed, and the same is told with the same places.
    #[test]
    fn a_board_is_judged_once_and_told_twice() {
        let dir = std::env::temp_dir().join(format!("nihilo-judged-twice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut p = Project::detached();
        p.root = dir.clone();
        let text = "use passive\ndevice X {\n net VCC 5V\n net GND ground\n VCC -- r: Res(1k) -- GND\n VCC -- c: Cap(22uF) -- GND\n \
                    board { size 24mm x 20mm; layers 2 }\n}\n";
        p.overlay.insert("hw/main.nhl".into(), text.into());
        let c = nihilo_lang::compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let shown = Shown::default();
        let mut l = nihilo_fab::layout_for(&d, &shown, &LayoutOptions { effort: 1, ..Default::default() }, &mut |_| ()).unwrap();
        // One part on top of the other, and no copper between them.
        l.tracks.clear();
        (l.placements[1].x_mm, l.placements[1].y_mm) = (l.placements[0].x_mm, l.placements[0].y_mm);
        let first = checked_board(&p, &d, &shown, &l).0;
        assert!(first.len() > 1, "{first:?}");
        let mut plain = nihilo_fab::drc(&shown.stated(&d), &l);
        plain.extend(nihilo_fab::remarks(&d, &l));
        assert_eq!(first, plain.0);
        let kept: Vec<_> = std::fs::read_dir(p.build_dir().join("cache/rules")).into_iter().flatten().flatten().collect();
        assert!(kept.len() == 1 || std::env::var_os("NIHILO_CACHE").is_some(), "{kept:?}");
        assert_eq!(checked_board(&p, &d, &shown, &l).0, first);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
