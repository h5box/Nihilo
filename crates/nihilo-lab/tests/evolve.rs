//! The search as a whole: against spaces simulated completely by other means,
//! against pen and paper, and on odd questions.

use nihilo_ir::*;
use nihilo_lab::{Evolution, EvolveOptions, Watch, explore};
use nihilo_lang::{Project, compile};
use nihilo_native::{Image, RunOptions, Session, SessionOptions, findings, run_scenario};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const LED: &str = include_str!("evolve/led.nhl");
const DIVIDER: &str = include_str!("evolve/divider.nhl");
const FILTER: &str = include_str!("evolve/filter.nhl");
const PULLUP: &str = include_str!("evolve/pullup.nhl");
const LAMPS: &str = include_str!("evolve/lamps.nhl");
const REELS: &str = include_str!("evolve/reels.nhl");

fn project(name: &str, hardware: &str) -> Project {
    let mut p = Project::detached();
    p.root = concat!(env!("CARGO_TARGET_TMPDIR"), "/evolve").into();
    p.manifest.device.name = name.into();
    p.overlay.insert("hw/main.nhl".into(), hardware.into());
    p
}

fn design(p: &Project) -> Design {
    let c = compile(p);
    match c.design {
        Some(d) if !c.diags.has_errors() => d,
        _ => panic!("{}", c.diags.render(&c.sources)),
    }
}

fn search(p: &Project, seed: u64, budget: usize) -> Result<Evolution, Diags> {
    let cancel = AtomicBool::new(false);
    let mut quiet = |_: &str| {};
    explore(p, &design(p), &EvolveOptions { seed, budget }, &mut Watch { progress: &mut quiet, cancel: &cancel })
}

fn found(p: &Project, seed: u64, budget: usize) -> Evolution {
    search(p, seed, budget).unwrap_or_else(|d| panic!("{}", d.render(&BTreeMap::new())))
}

/// `r 1kΩ, c 10uF`
fn show(c: &Candidate) -> String {
    let all: Vec<String> = c.choices.iter().map(|(p, v)| format!("{p} {v}")).collect();
    all.join(", ")
}

fn values(c: &Candidate) -> Vec<f64> {
    c.choices.iter().map(|(_, q)| q.value).collect()
}

/// The source with another number between the brackets after `name: Type(`.
fn written(text: &str, name: &str, value: Quantity) -> String {
    let start = text.find(&format!(" {name}: ")).unwrap_or_else(|| panic!("no {name}")) + 1;
    let open = start + text[start..].find('(').unwrap() + 1;
    let end = open + text[open..].find([',', ')']).unwrap();
    format!("{}{:e}{}{}", &text[..open], value.value, value.unit.symbol(), &text[end..])
}

// ----------------------------------------------------------- pen and paper

/// Volts across a green lamp at some amperes; 25 C.
fn lamp_volts(amps: f64) -> f64 {
    let (is, n, rs, vt) = (2.935e-10, 6.0058, 14.682, 0.025693);
    n * vt * (amps / is + 1.0).ln() + rs * amps
}

/// Amperes through a lamp and a resistor at 5 V, by halving.
fn lamp_amps(ohms: f64) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..100 {
        let mid = 0.5 * (low + high);
        if lamp_volts(mid) + mid * (ohms + 0.05) < 5.0 { low = mid } else { high = mid }
    }
    low
}

const RESISTORS: [f64; 19] =
    [22.0, 47.0, 100.0, 220.0, 330.0, 470.0, 680.0, 1e3, 1.5e3, 2.2e3, 3.3e3, 4.7e3, 5.1e3, 6.8e3, 10e3, 22e3, 47e3, 100e3, 1e6];

/// The least current that is still bright enough, for any idea of bright enough.
#[test]
fn a_lamp_as_dim_as_allowed() {
    for least in [0.1e-3, 0.3e-3, 0.5e-3, 1e-3, 2e-3, 4e-3, 8e-3] {
        // A resistor may have one percent more.
        let enough = |r: &&f64| lamp_amps(**r * 1.01) >= least && lamp_amps(**r * 0.99) <= 20e-3;
        let paper = *RESISTORS.iter().filter(enough).max_by(|a, b| a.total_cmp(b)).unwrap();
        let text = LED.replace("1mA..20mA", &format!("{least:e}A..20mA"));
        let e = found(&project("led", &text), 1, 100);
        let [best] = &e.report.front[..] else { panic!("{least}: {:?}", e.report.front) };
        assert_eq!(values(best), [paper], "at least {least} A");
        assert!((best.scores[0] / lamp_amps(paper) - 1.0).abs() < 0.01, "{} A, on paper {}", best.scores[0], lamp_amps(paper));
    }
}

/// The weakest pull-up whose edges are steep enough, with all that hangs on the
/// line.
#[test]
fn a_pull_up_as_weak_as_allowed() {
    let text = PULLUP
        .replace("vary c in [100pF, 1nF, 10nF, 100nF]\n", "\n")
        .replace("vary low in [22ohm, 100ohm, 470ohm, 2.2k]\n", "\n")
        .replace("maximize peak-current low\n", "\n");
    for longest in [2e-6, 5e-6, 20e-6, 100e-6] {
        // From 30 % to 70 % of the swing; 15 pF at the lamp and a few more of the
        // traces do not matter beside 1 nF.
        let rise = |r: f64| (0.7f64 / 0.3).ln() * r * 1.015e-9;
        // And the button has to pull the line below 0.6 V against it.
        let enough = |r: &&f64| rise(**r * 1.01) <= longest && 5.0 * 100.1 / (**r * 0.99 + 100.1) <= 0.6;
        let paper = *RESISTORS.iter().filter(enough).max_by(|a, b| a.total_cmp(b)).unwrap();
        let e = found(&project("pullup", &text.replace("..10us", &format!("..{longest:e}s"))), 1, 100);
        let [best] = &e.report.front[..] else { panic!("{longest}: {:?}", e.report.front) };
        assert_eq!(values(best), [paper], "at most {longest} s");
        assert!((best.scores[1] / rise(paper) - 1.0).abs() < 0.03, "{} s, on paper {}", best.scores[1], rise(paper));
    }
}

/// Every pair of resistors, with the formula instead of the simulator.
#[test]
fn a_divider_under_load() {
    let e = found(&project("divider", DIVIDER), 1, 1000);
    let volts = |t: f64, b: f64| {
        let low = 1.0 / (1.0 / b + 1e-5);
        5.0 * low / (t + low + 0.05)
    };
    let amps = |t: f64, b: f64| 5.0 / (t + 1.0 / (1.0 / b + 1e-5));
    let stocked: Vec<f64> = RESISTORS.into_iter().filter(|r| *r >= 100.0).collect();
    let mut holds = Vec::new();
    for &t in &stocked {
        for &b in &stocked {
            let ends = [(0.99, 0.99), (0.99, 1.01), (1.01, 0.99), (1.01, 1.01)];
            if ends.iter().all(|(x, y)| (2.3..=2.6).contains(&volts(t * x, b * y))) {
                holds.push((amps(t, b), t, b));
            }
        }
    }
    holds.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The first is the best in its first goal, and the paper knows its current.
    let best = &e.report.front[0];
    assert_eq!(values(best), [holds[0].1, holds[0].2]);
    assert!((best.scores[0] / holds[0].0 - 1.0).abs() < 1e-3);
    // What costs more current costs less money, down the list.
    for w in e.report.front.windows(2) {
        assert!(w[0].scores[0] < w[1].scores[0] && w[0].scores[1] > w[1].scores[1], "{:?}", e.report.front);
    }
    for c in &e.report.front {
        assert!(holds.iter().any(|(_, t, b)| values(c) == [*t, *b]), "{} does not hold on paper", show(c));
    }
}

/// How far a voltage dips while a load is on, step by step.
fn dip(ohms: f64, load: f64, farads: f64, half: f64) -> f64 {
    let (dt, mut v) = (1e-9, 5.0f64);
    for _ in 0..50_000 {
        let c = farads / (1.0 + (v / half).powi(2));
        v += dt * ((5.0 - v) / (ohms + 0.05) - v / (load + 0.1)) / c;
    }
    5.0 - v
}

/// The cheapest capacitor that keeps the ripple small, though it may have a fifth
/// less than is printed on it.
#[test]
fn a_filter_as_small_as_allowed() {
    let text = FILTER
        .replace("vary r in [22ohm, 47ohm, 100ohm]\n", "\n")
        .replace("vary load in [330ohm, 470ohm, 680ohm, 1k, 1.5k, 2.2k]\n", "\n")
        .replace("maximize current load\n", "\n");
    // Value, voltage that leaves half of it, price at a hundred: the cheapest of
    // each value for 16 V.
    let stocked = [(1e-6, 11.25), (2.2e-6, 4.5), (4.7e-6, 7.55), (10e-6, 5.1), (22e-6, 3.85)];
    for most in [30e-3, 45e-3, 60e-3, 80e-3] {
        let enough = |c: &&(f64, f64)| dip(22.0, 1000.0, c.0 * 0.8, c.1) <= most;
        let paper = stocked.iter().find(enough).unwrap();
        let e = found(&project("filter", &text.replace("..60mV", &format!("..{most:e}V"))), 1, 100);
        let [best] = &e.report.front[..] else { panic!("{most}: {:?}", e.report.front) };
        assert_eq!(values(best), [paper.0], "at most {most} V");
        let on_paper = dip(22.0, 1000.0, paper.0, paper.1);
        assert!((best.scores[1] / on_paper - 1.0).abs() < 0.02, "{} V, on paper {on_paper}", best.scores[1]);
    }
}

// ------------------------------------------------- spaces simulated completely

/// A variant as this file sees it, without the search: the values written into the
/// source, run with `Exact`.
struct Truth {
    values: Vec<f64>,
    /// By line of the `evolve` block.
    scores: Vec<f64>,
    /// How far each moves at the ends of the tolerance.
    blur: Vec<f64>,
    holds: bool,
}

/// A device, the edits that give each variable its value, and how to try them.
struct Space {
    name: &'static str,
    text: String,
    /// What to write into the source for each value of a variable.
    vars: Vec<(&'static str, Vec<Quantity>)>,
    image: Image,
}

impl Space {
    fn new(name: &'static str, text: String, vars: &[(&'static str, &[f64], Unit)]) -> Space {
        let p = project(name, &text);
        let image = nihilo_native::build(&p, &design(&p)).unwrap();
        let vars = vars.iter().map(|(n, all, u)| (*n, all.iter().map(|v| Quantity::new(*v, *u)).collect())).collect();
        Space { name, text, vars, image }
    }

    fn size(&self) -> usize {
        self.vars.iter().map(|(_, all)| all.len()).product()
    }

    fn source(&self, mut i: usize) -> (Vec<f64>, String) {
        let (mut values, mut text) = (Vec::new(), self.text.clone());
        for (name, all) in &self.vars {
            let q = all[i % all.len()];
            i /= all.len();
            text = written(&text, name, q);
            values.push(q.value);
        }
        (values, text)
    }

    /// One variant, or nothing if a law forbids it.
    fn truth(&self, i: usize) -> Option<Truth> {
        let (values, text) = self.source(i);
        let c = compile(&project(self.name, &text));
        let d = c.design.filter(|_| !c.diags.has_errors())?;
        if nihilo_check::check(&d).has_errors() {
            return None;
        }
        let (scores, mut holds) = self.run(&d);
        let mut blur: Vec<f64> = vec![0.0; scores.len()];
        for corner in 0..1 << values.len() {
            // Of the other corners a variant that fails has nothing to say.
            if !holds {
                break;
            }
            let mut e = d.clone();
            for (k, v) in d.search.vars.iter().enumerate() {
                let up = if corner >> k & 1 == 1 { 1.0 } else { -1.0 };
                let model = &mut e.parts[v.part].elements[0].params;
                for (name, share) in [("ohms", 0.01), ("farads", 0.2)] {
                    if let Some(x) = model.get_mut(name) {
                        *x *= 1.0 + up * share;
                    }
                }
            }
            let (there, still) = self.run(&e);
            holds &= still;
            blur.iter_mut().zip(there.iter().zip(&scores)).for_each(|(b, (x, y))| *b = b.max((x - y).abs()));
        }
        Some(Truth { values, scores, blur, holds })
    }

    /// Scores, and whether limits and promises hold.
    fn run(&self, d: &Design) -> (Vec<f64>, bool) {
        let [story] = &d.scenarios[..] else { panic!("these devices have one scenario") };
        let options = SessionOptions { fidelity: Fidelity::Exact, nodes: 1, chain: None };
        let mut s = Session::start(&self.image, d, &options).unwrap();
        let r = run_scenario(&mut s, d, story, &RunOptions::default()).unwrap();
        let n = &r.nodes[0];
        let score = |g: &Goal| match &g.metric {
            Metric::Cost => d.parts_usd(100).unwrap(),
            Metric::BomLines => d.bom(100).len() as f64,
            Metric::SupplyCurrent => n.supply.avg_amps,
            Metric::PartCurrent { part } => n.parts[*part].avg_amps,
            Metric::PartPeakCurrent { part } => n.parts[*part].peak_amps,
            Metric::RiseTime { net } => n.nets[*net].rise_seconds,
            Metric::Ripple { net } => n.nets[*net].settled_max_volts - n.nets[*net].settled_min_volts,
        };
        let scores: Vec<f64> = d.search.goals.iter().map(score).collect();
        let limits = d.search.goals.iter().zip(&scores).all(|(g, v)| match &g.sense {
            Sense::Within(r) => r.contains(*v),
            _ => true,
        });
        let holds = limits && !findings(d, std::slice::from_ref(&r)).has_errors();
        (scores, holds)
    }
}

/// -1 when `a` is better in a goal by more than what tolerances blur, 1 when `b` is.
fn compare(g: &Goal, line: usize, a: &Truth, b: &Truth) -> i32 {
    let turn = if g.sense == Sense::Maximize { -1.0 } else { 1.0 };
    let (gap, blur) = (turn * (a.scores[line] - b.scores[line]), a.blur[line] + b.blur[line]);
    if gap < -blur { -1 } else { (gap > blur) as i32 }
}

fn resistors(low: f64, high: f64) -> Vec<f64> {
    RESISTORS.into_iter().filter(|r| (low..=high).contains(r)).collect()
}

/// Five spaces, each variant of which is simulated here with `Exact` at both ends of
/// its tolerance: nobody beats a line of the front, everybody else is beaten or
/// matched by one, and each line says what the source with its values says.
#[test]
fn the_front_of_a_whole_space() {
    use Unit::{Farad, Ohm};
    let some = |text: &str, from: &str, to: &str| {
        assert!(text.contains(from));
        text.replace(from, to)
    };
    let divider = some(DIVIDER, "in 100ohm..1M", "in 1k..47k");
    let filter = some(FILTER, "c in 1nF..22uF", "c in 1uF..22uF");
    let pullup = some(PULLUP, "in 100ohm..1M", "in 1k..47k").replace("[100pF, 1nF, 10nF, 100nF]", "[100pF, 1nF, 10nF]");
    let lamps = some(LAMPS, "in 100ohm..1M", "in 330ohm..5.1k");
    let kilo = resistors(1e3, 47e3);
    let spaces = [
        Space::new("divider", divider, &[("top", &kilo, Ohm), ("bottom", &kilo, Ohm)]),
        Space::new(
            "filter",
            filter,
            &[
                ("c", &[1e-6, 2.2e-6, 4.7e-6, 10e-6, 22e-6], Farad),
                ("r", &[22.0, 47.0, 100.0], Ohm),
                ("load", &[330.0, 470.0, 680.0, 1e3, 1.5e3, 2.2e3], Ohm),
            ],
        ),
        Space::new("pullup", pullup, &[("r", &kilo, Ohm), ("c", &[1e-10, 1e-9, 1e-8], Farad), ("low", &[22.0, 100.0, 470.0, 2.2e3], Ohm)]),
        Space::new(
            "lamps",
            lamps.replace("left: Lamp\n", "left: Lamp(1k)\n"),
            &[("left", &resistors(330.0, 5.1e3), Ohm), ("right", &resistors(330.0, 5.1e3), Ohm)],
        ),
        Space::new(
            "reels",
            REELS.to_string(),
            &[
                ("top", &[1e3, 2.2e3, 4.7e3, 10e3, 22e3, 47e3], Ohm),
                ("bottom", &[1e3, 2.2e3, 4.7e3, 10e3, 22e3, 47e3], Ohm),
                ("r", &[470.0, 680.0, 1e3, 1.5e3, 2.2e3, 4.7e3], Ohm),
            ],
        ),
    ];
    for s in &spaces {
        let start = Instant::now();
        let truths = side_by_side(s.size(), |i| s.truth(i));
        let all: Vec<&Truth> = truths.iter().flatten().filter(|t| t.holds).collect();
        let p = project(s.name, &s.text);
        let goals = design(&p).search.goals;
        let took = start.elapsed();
        let e = found(&p, 1, s.size());
        println!(
            "{}: {} variants, {} hold, {} on the front; {:.1} s here, {:.1} s there",
            s.name,
            s.size(),
            all.len(),
            e.report.front.len(),
            took.as_secs_f64(),
            e.report.host_seconds
        );
        assert_eq!((e.space, e.unlawful, e.unseen), (s.size(), truths.iter().filter(|t| t.is_none()).count(), 0), "{}", s.name);
        let ranks: Vec<(usize, &Goal)> = goals.iter().enumerate().filter(|(_, g)| !matches!(g.sense, Sense::Within(_))).collect();
        let beats = |a: &Truth, b: &Truth| {
            let c: Vec<i32> = ranks.iter().map(|(line, g)| compare(g, *line, a, b)).collect();
            c.iter().all(|c| *c <= 0) && c.contains(&-1)
        };
        let ties = |a: &Truth, b: &Truth| ranks.iter().all(|(line, g)| compare(g, *line, a, b) == 0);
        let mut front: Vec<&Truth> = Vec::new();
        for c in &e.report.front {
            let t = all.iter().find(|t| t.values == values(c)).unwrap_or_else(|| panic!("{}: {} does not hold", s.name, show(c)));
            assert!(c.feasible);
            for (a, b) in c.scores.iter().zip(&t.scores) {
                assert!((a - b).abs() <= 1e-9 * b.abs(), "{}: {} has {:?}, in the source {:?}", s.name, show(c), c.scores, t.scores);
            }
            if let Some(better) = all.iter().find(|o| beats(o, t)) {
                // Only somebody who is beaten in turn by the front.
                assert!(
                    e.report.front.iter().any(|f| all.iter().any(|t| t.values == values(f) && (beats(t, better) || ties(t, better)))),
                    "{}: {} is beaten by {:?}",
                    s.name,
                    show(c),
                    better.values
                );
            }
            front.push(t);
        }
        for t in &all {
            assert!(front.iter().any(|f| f.values == t.values || beats(f, t) || ties(f, t)), "{}: {:?} is missing", s.name, t.values);
        }
    }
}

/// As many threads as processors; results in order.
fn side_by_side<R: Send>(count: usize, f: impl Fn(usize) -> R + Sync) -> Vec<R> {
    let cancel = AtomicBool::new(false);
    let mut quiet = |_: &str| {};
    let mut w = Watch { progress: &mut quiet, cancel: &cancel };
    w.each(&(0..count).collect::<Vec<_>>(), |i| f(*i), |_, _| None).unwrap()
}

// ----------------------------------------------------------- odd questions

/// `text` between these two, for messages that must say something.
fn refused(p: &Project, budget: usize) -> Diag {
    let mut d = search(p, 1, budget).unwrap_err();
    assert_eq!(d.0.len(), 1, "{d:?}");
    d.0.remove(0)
}

#[test]
fn nothing_keeps_the_limits() {
    // At 1 mA more than the brightest resistor gives.
    let text = LED.replace("vary r in 22ohm..1M", "vary r in [1k, 2.2k, 4.7k]").replace("1mA..20mA", "2.6mA..20mA");
    let d = refused(&project("led", &text), 100);
    assert_eq!(d.code, "E081");
    assert!(
        d.message.contains("r 1kΩ") && d.message.contains("`peak-current d` is 2.501mA") && d.message.contains("2.6mA..20mA"),
        "{}",
        d.message
    );
    assert_eq!(d.data["closest"]["r"], "1kΩ");
    assert!((d.data["misses"][0]["value"].as_f64().unwrap() - 2.501e-3).abs() < 1e-6);
    assert_eq!(d.data["broken"]["peak-current d"], 3);

    // Each limit alone can be kept, both together cannot.
    let text = PULLUP.replace("0V..0.6V", "0V..0.003V");
    let d = refused(&project("pullup", &text), 1000);
    assert_eq!(d.code, "E081");
    assert!(d.message.contains("S001") || d.message.contains("rise-time"), "{}", d.message);
    assert!(d.data["broken"].as_object().unwrap().len() >= 2, "{}", d.data);
}

/// A value that is right to the last digit and nowhere else.
#[test]
fn exact_values_are_not_enough() {
    // 1k gives 2.501 mA, and 2.523 mA when it has one percent less.
    let text = LED.replace("vary r in 22ohm..1M", "vary r in [680ohm, 1k]").replace("1mA..20mA", "1mA..2.51mA");
    let d = refused(&project("led", &text), 100);
    assert_eq!(d.code, "E081");
    assert!(d.message.contains("ends of its tolerance") && d.message.contains("2.5"), "{}", d.message);
    let e = found(&project("led", &text.replace("..2.51mA", "..2.53mA")), 1, 100);
    assert_eq!(values(&e.report.front[0]), [1e3]);
}

#[test]
fn laws_forbid_everything() {
    let text = FILTER.replace("vary r in [22ohm, 47ohm, 100ohm]", "vary r in [220ohm, 330ohm]").replace("r: Res(22ohm)", "r: Res(47ohm)");
    let d = refused(&project("filter", &text), 1000);
    assert_eq!(d.code, "E081");
    assert!(d.message.contains("C006") && d.message.contains("96 of 96"), "{}", d.message);
}

#[test]
fn questions_nobody_can_answer() {
    let cases = [
        ("E082", LED.replace("minimize supply-current", "minimize supply-current; minimize rise-time V")),
        ("E083", LED.split("scenario").next().unwrap().to_string()),
        ("E082", PULLUP.replace("    at 10ms press sw for 20ms\n    expect volts LINE 0V..0.6V from 15ms to 29ms\n", "")),
    ];
    for (code, text) in cases {
        let d = refused(&project("odd", &text), 50);
        assert_eq!(d.code, code, "{}", d.message);
    }
    assert_eq!(refused(&project("led", LED), 0).code, "E084");
}

/// A value outside of the choices may stay what it is, but nobody proposes it.
#[test]
fn what_the_source_says_now() {
    let text = LED.replace("vary r in 22ohm..1M", "vary r in [100ohm, 470ohm]").replace("Res(1k)", "Res(1.5k)");
    let e = found(&project("led", &text), 1, 100);
    assert_eq!((values(&e.report.baseline), e.report.baseline.feasible), (vec![1.5e3], true));
    assert_eq!(values(&e.report.front[0]), [470.0]);
    // A lamp that is too dim now.
    let e = found(&project("led", &LED.replace("Res(1k)", "Res(47k)")), 1, 100);
    assert!(!e.report.baseline.feasible && e.report.front[0].feasible);
    assert!((e.report.baseline.scores[0] / lamp_amps(47e3) - 1.0).abs() < 0.02);
}

/// The space is larger than the budget, and the report says so.
#[test]
fn a_small_budget() {
    let e = found(&project("divider", DIVIDER), 1, 20);
    assert_eq!((e.space, e.report.evaluated), (289, 20));
    assert_eq!(e.unseen + e.unlawful + 20, 289);
    // Whatever it found holds.
    assert!(!e.report.front.is_empty());
}

/// Other values for a part inside a module leave its twin alone.
#[test]
fn inside_modules() {
    let text = LAMPS.replace("vary right.r in 100ohm..1M\n", "\n").replace("vary left.r in 100ohm..1M", "vary left.r in [470ohm, 1k]");
    let e = found(&project("lamps", &text), 1, 100);
    let ends: Vec<f64> = e.report.front.iter().map(|c| c.scores[0]).collect();
    // The right one keeps its 2.2k.
    for (amps, left) in ends.iter().zip([1e3, 470.0]) {
        let paper = lamp_amps(left) + lamp_amps(2.2e3);
        assert!((amps / paper - 1.0).abs() < 0.01, "{amps} A, on paper {paper}");
    }
}

/// The firmware counts with the values of the divider: it is built again for each
/// pair, or it would say something wrong.
#[test]
fn values_the_firmware_reads() {
    let mut p = project("meter", include_str!("evolve/meter.nhl"));
    p.manifest.device.firmware = vec!["fw/main.c".into()];
    p.overlay.insert("fw/main.c".into(), include_str!("evolve/meter.c").into());
    let e = found(&p, 1, 100);
    assert_eq!(e.report.evaluated, 4);
    let [best] = &e.report.front[..] else { panic!("{:?}", e.report.front) };
    assert_eq!(values(best), [100e3, 100e3]);
    assert!(e.report.baseline.feasible);
}

/// Nobody has to wait for a second, whatever is going on.
#[test]
fn interrupted() {
    let mut p = project("meter", &include_str!("evolve/meter.nhl").replace("on for 60ms", "on for 300s"));
    p.manifest.device.firmware = vec!["fw/main.c".into()];
    p.overlay.insert("fw/main.c".into(), include_str!("evolve/meter.c").replace("hal_idle();", "").into());
    let d = design(&p);
    let cancel = AtomicBool::new(false);
    let mut quiet = |_: &str| {};
    let (after, took) = std::thread::scope(|s| {
        let waiting = s.spawn(|| {
            // In the middle of the first run, which takes a minute.
            std::thread::sleep(Duration::from_secs(4));
            cancel.store(true, Ordering::Relaxed);
            Instant::now()
        });
        let r = explore(&p, &d, &EvolveOptions::default(), &mut Watch { progress: &mut quiet, cancel: &cancel });
        let end = Instant::now();
        (r, end.duration_since(waiting.join().unwrap()))
    });
    assert_eq!(after.unwrap_err().0[0].code, "T011");
    assert!(took < Duration::from_secs(1), "{took:?}");
}

/// Everything but the time it took.
fn fingerprint() -> String {
    let mut all = String::new();
    for (name, text, budget) in [("divider", DIVIDER, 30), ("filter", FILTER, 200), ("lamps", LAMPS, 25)] {
        let mut e = found(&project(name, text), 7, budget);
        e.report.host_seconds = 0.0;
        all += &format!("{e:?}\n");
    }
    all
}

/// Run by the next test on a single processor.
#[test]
#[ignore = "only to be compared with"]
fn alone() {
    println!("<<{}>>", fingerprint());
}

#[test]
fn as_many_processors_as_you_like() {
    // With a cache of its own, or it would only repeat what this process found.
    let cache = concat!(env!("CARGO_TARGET_TMPDIR"), "/evolve-alone");
    let _ = std::fs::remove_dir_all(cache);
    let me = std::env::current_exe().unwrap();
    let mut alone = std::process::Command::new("taskset");
    alone.args(["-c", "0"]).arg(me).args(["--exact", "alone", "--ignored", "--nocapture"]).env("NIHILO_CACHE", cache);
    let alone = alone.output();
    let Ok(alone) = alone else { return println!("taskset is not installed: nothing was compared") };
    let text = String::from_utf8(alone.stdout).unwrap();
    let theirs = text.split_once("<<").and_then(|(_, t)| t.split_once(">>")).unwrap_or_else(|| panic!("{text}")).0.to_string();
    assert_eq!(fingerprint(), theirs);
}
