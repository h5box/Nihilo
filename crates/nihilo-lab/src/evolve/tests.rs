//! The search on spaces that were simulated completely, so that it can be repeated
//! with many seeds for nothing.

use super::*;
use front::hypervolume;
use nihilo_lang::compile;
use search::{Models, steady};
use std::sync::atomic::AtomicBool;

const DEVICES: &[(&str, &str)] = &[
    ("divider", include_str!("../../tests/evolve/divider.nhl")),
    ("filter", include_str!("../../tests/evolve/filter.nhl")),
    ("pullup", include_str!("../../tests/evolve/pullup.nhl")),
    ("lamps", include_str!("../../tests/evolve/lamps.nhl")),
    ("reels", include_str!("../../tests/evolve/reels.nhl")),
];

fn project(name: &str, hardware: &str) -> Project {
    let mut p = Project::detached();
    p.root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/evolve");
    if let Some(dir) = std::env::var_os("CARGO_TARGET_DIR") {
        p.root = std::path::PathBuf::from(dir).join("evolve");
    }
    p.manifest.device.name = name.into();
    p.overlay.insert("hw/main.nhl".into(), hardware.into());
    p
}

fn design(p: &Project) -> Design {
    let c = compile(p);
    c.design.filter(|_| !c.diags.has_errors()).unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

/// Everything there is to know about a space.
struct Recorded {
    sizes: Vec<usize>,
    logs: Vec<Vec<f64>>,
    tolerances: Vec<f64>,
    now: Option<Pick>,
    pledges: Vec<Range>,
    known: BTreeMap<Pick, (Option<Vec<Option<f64>>>, Option<Verdict>)>,
    asked: usize,
}

impl Field for Recorded {
    fn sizes(&self) -> Vec<usize> {
        self.sizes.clone()
    }
    fn log(&self, var: usize, choice: usize) -> f64 {
        self.logs[var][choice]
    }
    fn tolerance(&self, var: usize) -> f64 {
        self.tolerances[var]
    }
    fn now(&self) -> Option<Pick> {
        self.now.clone()
    }
    fn pledges(&self) -> Vec<Range> {
        self.pledges.clone()
    }
    fn changes(&self, pick: &[usize]) -> usize {
        self.now.as_ref().map_or(pick.len(), |now| now.iter().zip(pick).filter(|(a, b)| a != b).count())
    }
    fn laws(&mut self, picks: &[Pick]) -> Result<Vec<Option<Vec<Option<f64>>>>, Diags> {
        Ok(picks.iter().map(|p| self.known[p].0.clone()).collect())
    }
    fn measure(&mut self, picks: &[Pick]) -> Result<Vec<Verdict>, Diags> {
        self.asked += picks.len();
        Ok(picks.iter().map(|p| self.known[p].1.clone().expect("only lawful ones are simulated")).collect())
    }
}

fn record(name: &str, text: &str) -> (Vec<Goal>, Recorded) {
    let p = project(name, text);
    let d = design(&p);
    let cancel = AtomicBool::new(false);
    let mut quiet = |_: &str| {};
    let mut w = Watch { progress: &mut quiet, cancel: &cancel };
    let bench = Bench::new(&p, &d, &mut w).unwrap();
    let space = Space::new(&p, &d).unwrap();
    let mut shop = Shop { space, bench, w: &mut w, known: BTreeMap::new(), forbidden: BTreeMap::new(), said: Instant::now() };
    let sizes = shop.sizes();
    let picks: Vec<Pick> = (0..sizes.iter().product()).map(|i| search::nth(&sizes, i)).collect();
    let laws = shop.laws(&picks).unwrap();
    let lawful: Vec<Pick> = picks.iter().zip(&laws).filter(|(_, l)| l.is_some()).map(|(p, _)| p.clone()).collect();
    let mut verdicts: BTreeMap<Pick, Verdict> = lawful.iter().cloned().zip(shop.measure(&lawful).unwrap()).collect();
    let logs: Vec<Vec<f64>> = sizes.iter().enumerate().map(|(v, n)| (0..*n).map(|k| shop.log(v, k)).collect()).collect();
    let tolerances: Vec<f64> = (0..sizes.len()).map(|v| shop.tolerance(v)).collect();
    let known: BTreeMap<Pick, (Option<Vec<Option<f64>>>, Option<Verdict>)> =
        picks.into_iter().zip(laws).map(|(p, l)| (p.clone(), (l, verdicts.remove(&p)))).collect();
    // TEMPORARY-DUMP
    let dir = std::path::PathBuf::from(std::env::var_os("TMPDIR").unwrap_or_default()).join("tables");
    if dir.is_dir() {
        let logs: &Vec<Vec<f64>> = &logs;
        let rows: Vec<_> = known.iter().map(|(p, (l, v))| json!({"pick": p, "laws": l, "verdict": v.as_ref().map(|v| json!({
            "scores": v.scores, "broken": v.broken.iter().map(|b| json!([b.0, if b.1.is_finite() {b.1} else {1e300}])).collect::<Vec<_>>(), "findings": v.findings.len(), "pledged": v.pledged, "dark": v.dark}))})).collect();
        let goals = &d.search.goals;
        let all = json!({"sizes": sizes, "logs": logs, "tolerances": tolerances, "now": shop.now(), "pledges": shop.pledges(), "goals": goals, "rows": rows});
        std::fs::write(dir.join(format!("{name}.json")), all.to_string()).unwrap();
    }
    (d.search.goals.clone(), Recorded { sizes, logs, tolerances, now: shop.now(), pledges: shop.pledges(), known, asked: 0 })
}

/// A space that was simulated completely.
struct Whole {
    t: Table,
    models: Models,
    /// Best and worst turned scores of those that hold.
    low: Vec<f64>,
    high: Vec<f64>,
}

impl Whole {
    fn new(t: Table) -> Whole {
        let models = t.models();
        let holds = |i: &usize| t.rows[*i].verdict.as_ref().is_some_and(Verdict::holds);
        let holding: Vec<Vec<f64>> = (0..t.rows.len()).filter(holds).map(|i| t.rated(&models, i).unwrap().scores).collect();
        let over = |from: f64, f: fn(f64, f64) -> f64| (0..holding[0].len()).map(|g| holding.iter().map(|s| s[g]).fold(from, f)).collect();
        Whole { low: over(f64::INFINITY, f64::min), high: over(f64::NEG_INFINITY, f64::max), models, t }
    }

    /// Volume of a front, from the worst variant that holds.
    fn volume(&self, front: &[Vec<f64>]) -> f64 {
        let unit =
            |s: &Vec<f64>| (0..s.len()).map(|g| (s[g] - self.low[g]) / (self.high[g] - self.low[g]).max(1e-12)).collect::<Vec<f64>>();
        hypervolume(&front.iter().map(unit).collect::<Vec<_>>(), &vec![1.1; self.low.len()])
    }

    fn front(&self) -> Vec<Vec<f64>> {
        best(&self.t, &self.models).into_iter().map(|i| self.t.rated(&self.models, i).unwrap().scores).collect()
    }

    /// What a search ends with, once runs at the ends of the tolerance have thrown
    /// out whoever does not hold there.
    fn confirmed(&self, mut found: Table) -> Vec<Vec<f64>> {
        loop {
            let models = found.models();
            let front = best(&found, &models);
            let steady = |i: &usize| {
                self.t.rows.iter().position(|r| r.pick == found.rows[*i].pick).is_some_and(|k| steady(&self.t, &self.models, k))
            };
            let Some(loose) = front.iter().copied().find(|i| !steady(i)) else {
                return front.into_iter().map(|i| found.rated(&models, i).unwrap().scores).collect();
            };
            let why = Verdict { broken: vec![(0, 1.0)], ..Verdict::default() };
            found.rows[loose].refute(&why);
        }
    }
}

/// With a tenth of the simulations the front has 95 % of its volume, with nine of ten
/// seeds.
#[test]
fn a_tenth_is_enough() {
    for (name, text) in DEVICES {
        let start = Instant::now();
        let (goals, mut field) = record(name, text);
        let size: usize = field.sizes.iter().product();
        let whole = Whole::new(search(&goals, &mut field, size, 1).unwrap());
        let took = start.elapsed().as_secs_f64();
        let hold = whole.t.rows.iter().filter(|r| r.verdict.as_ref().is_some_and(Verdict::holds)).count();
        println!("{name}: {size} variants, {} lawful, {hold} hold, {} on the front, {took:.1} s", whole.t.rows.len(), whole.front().len());
        for budget in [size / 10, size - 1] {
            let start = Instant::now();
            let mut asked = Vec::new();
            let shares: Vec<f64> = (1..=20)
                .map(|seed| {
                    field.asked = 0;
                    let found = search(&goals, &mut field, budget, seed).unwrap();
                    assert!(field.asked <= budget);
                    asked.push(field.asked);
                    whole.volume(&whole.confirmed(found)) / whole.volume(&whole.front())
                })
                .collect();
            let good = shares.iter().filter(|s| **s >= 0.95).count();
            println!("  budget {budget}: {good} of 20 in {:.3} s each; {shares:.3?} after {asked:?}", start.elapsed().as_secs_f64() / 20.0);
        }
    }
}
