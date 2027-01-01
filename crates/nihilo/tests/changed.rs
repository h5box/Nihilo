//! What a small change costs, and that it changes no byte of what comes of it whether the old answers are there or not.

mod cli;

use cli::{Dir, copy, nihilo_with};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// A copy of a project in `examples`, and of the registry that it takes its parts from.
struct Changed {
    dir: Dir,
    project: PathBuf,
}

impl Changed {
    fn new(name: &str) -> Changed {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = Dir::new(&format!("changed-{}", name.replace('/', "-")));
        // A machine may take solids and programs from the directories beside it.
        let top = name.split('/').next().unwrap();
        copy(&root.join("examples").join(top), &dir.0.join(top));
        copy(&root.join("registry"), &dir.0.join("registry"));
        let project = dir.0.join(name);
        Changed { dir, project }
    }

    /// A tenth of a cent more for the first piece of everything.
    fn prices_rise(&self) {
        let file = self.dir.0.join("registry/prices.csv");
        let more = |line: &str| {
            let Some((before, rest)) = line.split_once(':').filter(|_| line.starts_with('C')) else { return line.to_string() };
            let (usd, after) = rest.split_at(rest.find([' ', ',']).unwrap_or(rest.len()));
            usd.parse::<f64>().map_or(line.to_string(), |usd| format!("{before}:{:.4}{after}", usd + 0.001))
        };
        let (old, mut new) = (std::fs::read_to_string(&file).unwrap(), String::new());
        old.lines().for_each(|line| new += &(more(line) + "\n"));
        assert!(old.lines().zip(new.lines()).filter(|(a, b)| a != b).count() > 100);
        std::fs::write(&file, new).unwrap();
    }

    /// Judges it with what is known in this cache, and says how long that took.
    fn judged(&self, cache: &str) -> f64 {
        let (begun, cache, registry) = (Instant::now(), self.dir.0.join(cache), self.dir.0.join("registry"));
        let env = [("NIHILO_CACHE", cache.to_str().unwrap()), ("NIHILO_REGISTRY", registry.to_str().unwrap())];
        let said = nihilo_with(&self.project, &["fab"], &env);
        assert_eq!(said["ok"], true, "{:#}", said["diagnostics"]);
        begun.elapsed().as_secs_f64()
    }

    fn package(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        fn read(dir: &Path, into: &mut BTreeMap<PathBuf, Vec<u8>>) {
            for at in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
                if at.is_dir() { read(&at, into) } else { drop(into.insert(at.clone(), std::fs::read(&at).unwrap())) }
            }
        }
        let mut all = BTreeMap::new();
        read(&self.project.join("build/fab"), &mut all);
        all
    }
}

#[test]
fn a_price_asks_no_simulation_again() {
    let it = Changed::new("lever/tip");
    let first = it.judged("known");
    let before = it.package();
    it.prices_rise();
    let again = it.judged("known");
    let known = it.package();
    let from_nothing = it.judged("nothing");
    let same: Vec<&PathBuf> = known.iter().filter(|(at, bytes)| it.package().get(*at) == Some(*bytes)).map(|(at, _)| at).collect();
    let other: Vec<&PathBuf> = known.keys().filter(|at| !same.contains(at)).collect();
    assert!(other.is_empty() && known.len() == it.package().len(), "{other:?}");
    assert_ne!(before, known, "the package says what the parts cost");
    println!("from nothing {first:.0} s, after the prices {again:.0} s, from nothing with these {from_nothing:.0} s");
    assert!(again < first / 2.0, "{again} s of {first}");
}

/// For plan/fast.md: `cargo test --release -p nihilo --test changed -- --ignored --nocapture grip`. Hours.
fn what_a_price_costs(name: &str) {
    let it = Changed::new(name);
    let first = it.judged("known");
    let same = it.judged("known");
    it.prices_rise();
    let again = it.judged("known");
    println!("{name}: from nothing {first:.0} s, nothing changed {same:.0} s, after the prices {again:.0} s");
}

#[test]
#[ignore = "hours"]
fn grip() {
    what_a_price_costs("blower/grip");
}

#[test]
#[ignore = "hours"]
fn arm_driver() {
    what_a_price_costs("arm-driver");
}

#[test]
#[ignore = "hours"]
fn joint24() {
    what_a_price_costs("joint24");
}
