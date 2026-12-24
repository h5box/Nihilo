//! The search as a whole: against spaces simulated completely by other means,
//! against pen and paper, and on odd questions.

use nihilo_ir::*;
use nihilo_lab::{Evolution, EvolveOptions, Watch, explore};
use nihilo_lang::{Project, compile};
use nihilo_native::{Image, RunOptions, Session, SessionOptions, findings, run_scenario};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const LED: &str = include_str!("evolve/led.nhl");
const DIVIDER: &str = include_str!("evolve/divider.nhl");
const FILTER: &str = include_str!("evolve/filter.nhl");
const PULLUP: &str = include_str!("evolve/pullup.nhl");
const LAMPS: &str = include_str!("evolve/lamps.nhl");
const REELS: &str = include_str!("evolve/reels.nhl");
const METER: &str = include_str!("evolve/meter.nhl");
const METER_C: &str = include_str!("evolve/meter.c");

fn project(name: &str, hardware: &str) -> Project {
    let mut p = Project::detached();
    p.root = concat!(env!("CARGO_TARGET_TMPDIR"), "/evolve").into();
    p.manifest.device.name = name.into();
    p.overlay.insert("hw/main.nhl".into(), of_our_own(hardware));
    p
}

/// Two resistors out of everything that the registry has are thousands of variants, and more with
/// every row: spaces of more than one are made of `RESISTORS`. The lamp has the catalog.
fn of_our_own(hardware: &str) -> String {
    let ohms = |low: f64, high: f64| {
        let all: Vec<String> = RESISTORS.iter().filter(|r| (low..=high).contains(*r)).map(|r| format!("{r}ohm")).collect();
        format!("in [{}]", all.join(", "))
    };
    [("in 100ohm..1M", 100.0, 1e6), ("in 1k..47k", 1e3, 47e3), ("in 330ohm..5.1k", 330.0, 5.1e3)]
        .iter()
        .fold(hardware.to_string(), |text, (range, low, high)| text.replace(range, &ohms(*low, *high)))
}

/// Every resistor of the registry.
fn stocked() -> Vec<f64> {
    let table = include_str!("../../../registry/passive/resistors.csv");
    let ohms = |text: &str| {
        let (number, factor) = match text.strip_suffix('k') {
            Some(n) => (n, 1e3),
            None => text.strip_suffix('M').map_or((text, 1.0), |n| (n, 1e6)),
        };
        number.parse::<f64>().unwrap() * factor
    };
    table.lines().skip(1).map(|l| ohms(l.split(',').next().unwrap())).collect()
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
fn lamp_volts(amps: f64, l: Lamp) -> f64 {
    let (is, n, rs, vt) = (2.935e-10, 6.0058, 14.682, 0.025693);
    n * vt * (amps / is + 1.0).ln() + l.more_volts + l.series * rs * amps
}

/// How a lamp differs from the usual one: in its forward voltage, and by a factor in what
/// it has in series.
#[derive(Clone, Copy)]
struct Lamp {
    more_volts: f64,
    series: f64,
}

const USUAL: Lamp = Lamp { more_volts: 0.0, series: 1.0 };
/// The ends of what makers sell under one number: 2.5 to 3.1 V instead of 2.8 V, and
/// some more for the ones with the highest.
const EAGER: Lamp = Lamp { more_volts: -0.3, series: 0.7 };
const LAZY: Lamp = Lamp { more_volts: 0.46, series: 1.3 };

/// Amperes through a lamp and a resistor at 5 V, by halving.
fn lamp_amps(ohms: f64, l: Lamp) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..100 {
        let mid = 0.5 * (low + high);
        if lamp_volts(mid, l) + mid * (ohms + 0.05) < 5.0 { low = mid } else { high = mid }
    }
    low
}

const RESISTORS: [f64; 19] =
    [22.0, 47.0, 100.0, 220.0, 330.0, 470.0, 680.0, 1e3, 1.5e3, 2.2e3, 3.3e3, 4.7e3, 5.1e3, 6.8e3, 10e3, 22e3, 47e3, 100e3, 1e6];

/// The least current that is still bright enough, for any idea of bright enough.
#[test]
fn a_lamp_as_dim_as_allowed() {
    for least in [0.1e-3, 0.3e-3, 0.5e-3, 1e-3, 2e-3, 4e-3, 6e-3] {
        // A resistor may have one percent more, and lamps differ.
        let enough = |r: &&f64| lamp_amps(**r * 1.01, LAZY) >= least && lamp_amps(**r * 0.99, EAGER) <= 20e-3;
        let paper = *stocked().iter().filter(|r| **r >= 22.0).filter(enough).max_by(|a, b| a.total_cmp(b)).unwrap();
        let text = LED.replace("1mA..20mA", &format!("{least:e}A..20mA"));
        let e = found(&project("led", &text), 1, 100);
        let [best] = &e.report.front[..] else { panic!("{least}: {:?}", e.report.front) };
        assert_eq!(values(best), [paper], "at least {least} A");
        assert!(
            (best.scores[0] / lamp_amps(paper, USUAL) - 1.0).abs() < 0.01,
            "{} A, on paper {}",
            best.scores[0],
            lamp_amps(paper, USUAL)
        );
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
    for longest in [2e-6, 5e-6, 20e-6, 45e-6] {
        // From 30 % to 70 % of the swing; 15 pF at the lamp and a few more of the
        // traces do not matter beside 1 nF.
        let rise = |r: f64| (0.7f64 / 0.3).ln() * r * 1.015e-9;
        // The capacitor is always the same type, but a piece of it may have 20 % more.
        let slowest = |r: f64| rise(r * 1.01) * 1.215 / 1.015;
        // And the button has to pull the line below 0.6 V against it.
        let enough = |r: &&f64| slowest(**r) <= longest && 5.0 * 101.1 / (**r * 0.99 + 101.1) <= 0.6;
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
    // Value and the voltage that leaves half of it: of each value the cheapest at a
    // hundred that bears 16 V and is still recommended.
    let stocked = [(1e-6, 11.25), (2.2e-6, 4.5), (4.7e-6, 7.55), (10e-6, 5.1), (22e-6, 4.5)];
    for most in [35e-3, 48e-3, 70e-3] {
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

/// A variant as this file sees it, without the search: its values written into the
/// source, and run.
struct Truth {
    values: Vec<f64>,
    /// By line of the `evolve` block.
    scores: Vec<f64>,
    /// How far each moves at the ends of the tolerance, and 0.05 % for the simulator.
    blur: Vec<f64>,
    holds: bool,
}

/// A device and what may be written into its source.
struct Space {
    p: Project,
    text: String,
    goals: Vec<Goal>,
    vars: Vec<(&'static str, Vec<Quantity>)>,
    /// `None` when each variant needs an image of its own.
    image: Option<Image>,
    fidelity: Fidelity,
}

impl Space {
    fn new(name: &str, text: &str, vars: &[(&'static str, &[f64], Unit)]) -> Space {
        let p = project(name, text);
        let d = design(&p);
        let image = nihilo_native::build(&p, &d).unwrap();
        let vars = vars.iter().map(|(n, all, u)| (*n, all.iter().map(|v| Quantity::new(*v, *u)).collect())).collect();
        Space { p, text: text.into(), goals: d.search.goals, vars, image: Some(image), fidelity: Fidelity::Exact }
    }

    fn size(&self) -> usize {
        self.vars.iter().map(|(_, all)| all.len()).product()
    }

    /// What holds, holds at every end of its tolerance.
    fn truths(&self) -> Vec<Option<Truth>> {
        self.some(&(0..self.size()).collect::<Vec<_>>(), true)
    }

    fn some(&self, which: &[usize], ends: bool) -> Vec<Option<Truth>> {
        let cancel = AtomicBool::new(false);
        let mut quiet = |_: &str| {};
        let mut w = Watch { progress: &mut quiet, cancel: &cancel };
        w.each(which, |i| self.truth(*i, ends), |_, _| None).unwrap()
    }

    /// All that hold with exact values, and of these the ones nobody beats by the
    /// slightest, which hold at every end of their tolerance.
    fn best(&self) -> (Vec<Truth>, Vec<Truth>) {
        let mut all: Vec<(usize, Truth)> =
            self.some(&(0..self.size()).collect::<Vec<_>>(), false).into_iter().enumerate().filter_map(|(i, t)| Some((i, t?))).collect();
        all.retain(|(_, t)| t.holds);
        let mut proven: BTreeMap<usize, bool> = BTreeMap::new();
        loop {
            let left: Vec<&(usize, Truth)> = all.iter().filter(|(i, _)| proven.get(i) != Some(&false)).collect();
            let front: Vec<usize> = left.iter().filter(|(_, t)| !left.iter().any(|(_, o)| self.beats(o, t))).map(|(i, _)| *i).collect();
            let new: Vec<usize> = front.iter().copied().filter(|i| !proven.contains_key(i)).collect();
            if new.is_empty() {
                let (best, others) = all.into_iter().partition(|(i, _)| front.contains(i));
                let plain = |all: Vec<(usize, Truth)>| all.into_iter().map(|(_, t)| t).collect();
                return (plain(others), plain(best));
            }
            let holds = self.some(&new, true).into_iter().map(|t| t.is_some_and(|t| t.holds));
            proven.extend(new.into_iter().zip(holds));
        }
    }

    /// One variant, or nothing if a law forbids it.
    fn truth(&self, mut i: usize, ends: bool) -> Option<Truth> {
        let (mut values, mut text) = (Vec::new(), self.text.clone());
        for (name, all) in &self.vars {
            let q = all[i % all.len()];
            i /= all.len();
            text = written(&text, name, q);
            values.push(q.value);
        }
        let mut p = self.p.clone();
        p.overlay.insert("hw/main.nhl".into(), text);
        let c = compile(&p);
        let d = c.design.filter(|_| !c.diags.has_errors())?;
        if nihilo_check::check(&d).has_errors() {
            return None;
        }
        let image = self.image.clone().unwrap_or_else(|| nihilo_native::build(&p, &d).unwrap());
        let (scores, mut holds) = self.run(&image, &d);
        let mut blur: Vec<f64> = vec![0.0; scores.len()];
        for corner in 0..1 << values.len() {
            // Of the other corners a variant that fails has nothing to say.
            if !holds || !ends {
                break;
            }
            let (there, still) = self.run(&image, &at_corner(&d, corner));
            holds &= still;
            blur.iter_mut().zip(there.iter().zip(&scores)).for_each(|(b, (x, y))| *b = b.max((x - y).abs()));
        }
        // The others do not vary from one line of the front to another, but from one
        // device to the next.
        let all = spreads(&d);
        for corner in 0..1usize << all.len() {
            if !holds || !ends {
                break;
            }
            let mut there = d.clone();
            for (k, (part, element, param, low, high)) in all.iter().enumerate() {
                let end = if corner >> k & 1 == 1 { *high } else { *low };
                there.parts[*part].elements[*element].params.insert(param.clone(), end);
            }
            holds &= self.run(&image, &there).1;
        }
        let measured = |g: &Goal| ends && !matches!(g.metric, Metric::Cost | Metric::BomLines);
        for (i, _) in self.goals.iter().enumerate().filter(|(_, g)| measured(g)) {
            blur[i] += 5e-4 * scores[i].abs();
        }
        Some(Truth { values, scores, blur, holds })
    }

    /// Scores, and whether limits and promises hold.
    fn run(&self, image: &Image, d: &Design) -> (Vec<f64>, bool) {
        let [story] = &d.scenarios[..] else { panic!("these devices have one scenario") };
        let options = SessionOptions { fidelity: self.fidelity, nodes: 1, chain: None };
        let mut s = Session::start(image, d, &options).unwrap();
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

    /// Lines that rank variants.
    fn ranks(&self) -> Vec<(usize, &Goal)> {
        self.goals.iter().enumerate().filter(|(_, g)| !matches!(g.sense, Sense::Within(_))).collect()
    }

    /// -1 for each goal in which `a` is better by more than what tolerances blur, 1
    /// where `b` is.
    fn compare(&self, a: &Truth, b: &Truth) -> Vec<i32> {
        let one = |(line, g): &(usize, &Goal)| {
            let turn = if g.sense == Sense::Maximize { -1.0 } else { 1.0 };
            let (gap, blur) = (turn * (a.scores[*line] - b.scores[*line]), a.blur[*line] + b.blur[*line]);
            if gap < -blur { -1 } else { (gap > blur) as i32 }
        };
        self.ranks().iter().map(one).collect()
    }

    fn beats(&self, a: &Truth, b: &Truth) -> bool {
        let c = self.compare(a, b);
        c.iter().all(|c| *c <= 0) && c.contains(&-1)
    }

    fn matches(&self, a: &Truth, b: &Truth) -> bool {
        self.compare(a, b).iter().all(|c| *c == 0)
    }
}

/// The parts that vary at the low or the high end of their tolerance, a bit for each.
fn at_corner(d: &Design, corner: usize) -> Design {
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
    e
}

/// Every value of every part that a piece may have at two ends: part, element, name, low
/// and high.
fn spreads(d: &Design) -> Vec<(PartId, usize, String, f64, f64)> {
    let mut out = Vec::new();
    for (part, p) in d.parts.iter().enumerate().filter(|(part, _)| !d.def(*part).is_virtual()) {
        for (i, e) in p.elements.iter().enumerate() {
            for (name, x) in &e.params {
                let (low, high) = match (e.kind, name.as_str()) {
                    (ElementKind::Resistor, "ohms") => (0.99 * x, 1.01 * x),
                    (ElementKind::Capacitor, "farads") => (0.8 * x, 1.2 * x),
                    (ElementKind::Diode, "is") => {
                        let less = |volts: f64| x * (-volts / (e.params["n"] * 0.0257)).exp();
                        (less(LAZY.more_volts), less(EAGER.more_volts))
                    }
                    (ElementKind::Diode, "rs") => (EAGER.series * x, LAZY.series * x),
                    _ => continue,
                };
                out.push((part, i, name.clone(), low, high));
            }
        }
    }
    out
}

fn some(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from}");
    text.replace(from, to)
}

const LOADS: [f64; 6] = [330.0, 470.0, 680.0, 1e3, 1.5e3, 2.2e3];
const LOWS: [f64; 4] = [22.0, 100.0, 470.0, 2.2e3];

fn reels() -> Space {
    use Unit::Ohm;
    let ends = [1e3, 2.2e3, 4.7e3, 10e3, 22e3, 47e3];
    let r = [470.0, 680.0, 1e3, 1.5e3, 2.2e3, 4.7e3];
    Space::new("reels", REELS, &[("top", &ends, Ohm), ("bottom", &ends, Ohm), ("r", &r, Ohm)])
}

/// Five spaces, each variant of which is simulated here with `Exact` and at every end
/// of its tolerance: nobody beats a line of the front, everybody else is beaten or
/// as good as a line, and each line says what the source with its values says.
#[test]
fn the_front_of_a_whole_space() {
    use Unit::{Farad, Ohm};
    let divider = some(DIVIDER, "in 100ohm..1M", "in 1k..47k");
    let filter = some(&some(FILTER, "c in 1nF..22uF", "c in 1uF..22uF"), "[330ohm, 470ohm, 680ohm, 1k, 1.5k, 2.2k]", "[330ohm, 1k, 2.2k]");
    let pullup = some(&some(PULLUP, "in 100ohm..1M", "in 1k..47k"), "[100pF, 1nF, 10nF, 100nF]", "[100pF, 1nF, 10nF]");
    let lamps = some(&some(LAMPS, "in 100ohm..1M", "in 330ohm..5.1k"), "left: Lamp\n", "left: Lamp(1k)\n");
    let within = |low: f64, high: f64| RESISTORS.into_iter().filter(|r| (low..=high).contains(r)).collect::<Vec<f64>>();
    let (kilo, dim) = (within(1e3, 47e3), within(330.0, 5.1e3));
    let spaces = [
        Space::new("divider", &divider, &[("top", &kilo, Ohm), ("bottom", &kilo, Ohm)]),
        Space::new(
            "filter",
            &filter,
            &[("c", &[1e-6, 2.2e-6, 4.7e-6, 10e-6, 22e-6], Farad), ("r", &[22.0, 47.0, 100.0], Ohm), ("load", &[330.0, 1e3, 2.2e3], Ohm)],
        ),
        Space::new("pullup", &pullup, &[("r", &kilo, Ohm), ("c", &[1e-10, 1e-9, 1e-8], Farad), ("low", &LOWS, Ohm)]),
        Space::new("lamps", &lamps, &[("left", &dim, Ohm), ("right", &dim, Ohm)]),
        reels(),
    ];
    for s in &spaces {
        let (name, start) = (&s.p.manifest.device.name, Instant::now());
        let truths = s.truths();
        let took = start.elapsed().as_secs_f64();
        let all: Vec<&Truth> = truths.iter().flatten().filter(|t| t.holds).collect();
        let e = found(&s.p, 1, s.size());
        let (hold, lines, theirs) = (all.len(), e.report.front.len(), e.report.host_seconds);
        println!("{name}: {} variants, {hold} hold, {lines} on the front; {took:.1} s here, {theirs:.1} s there", s.size());
        assert_eq!((e.space, e.unlawful, e.unseen), (s.size(), truths.iter().filter(|t| t.is_none()).count(), 0), "{name}");
        let line =
            |c: &Candidate| all.iter().find(|t| t.values == values(c)).unwrap_or_else(|| panic!("{name}: {} does not hold", show(c)));
        let front: Vec<&&Truth> = e.report.front.iter().map(line).collect();
        for (c, t) in e.report.front.iter().zip(&front) {
            assert!(c.feasible);
            for (a, b) in c.scores.iter().zip(&t.scores) {
                assert!((a - b).abs() <= 1e-9 * b.abs(), "{name}: {} has {:?}, in the source {:?}", show(c), c.scores, t.scores);
            }
            let better = all.iter().find(|o| s.beats(o, t)).map(|o| &o.values);
            assert_eq!(better, None, "{name}: {} is beaten", show(c));
        }
        for t in &all {
            let gone = all.iter().any(|o| s.beats(o, t)) || front.iter().any(|f| s.matches(f, t));
            assert!(gone, "{name}: {:?} is missing", t.values);
        }
    }
}

/// Volume of a front in units of the ranges that the variants which hold cover.
fn volume(s: &Space, all: &[&Truth], front: &[&[f64]]) -> f64 {
    let ranks = s.ranks();
    let end = |line: usize, f: fn(f64, f64) -> f64| all.iter().map(|t| t.scores[line]).reduce(f).unwrap();
    let unit = |scores: &&[f64]| -> Vec<f64> {
        let one = |(line, g): &(usize, &Goal)| {
            let (low, high) = (end(*line, f64::min), end(*line, f64::max));
            let share = (scores[*line] - low) / (high - low);
            if g.sense == Sense::Maximize { 1.0 - share } else { share }
        };
        ranks.iter().map(one).collect()
    };
    // Counted on a grid, which needs no cleverness: the share of cells somebody beats.
    let points: Vec<Vec<f64>> = front.iter().map(unit).collect();
    let steps = 400;
    let cell = |i: usize| 1.1 * (i as f64 + 0.5) / steps as f64;
    let covered = |x: f64, y: f64| points.iter().any(|p| p[0] <= x && p.get(1).is_none_or(|q| *q <= y));
    let cells = (0..steps * steps).filter(|k| covered(cell(k / steps), cell(k % steps)));
    cells.count() as f64
}

/// The campaign behind the claim that a tenth of the simulations is enough: five
/// devices, each variant simulated here, against ten seeds of the search.
#[test]
#[ignore = "takes a minute of processor time"]
fn a_tenth_of_the_simulations() {
    use Unit::{Farad, Ohm};
    let ohms: Vec<f64> = RESISTORS.into_iter().filter(|r| *r >= 100.0).collect();
    let farads = [1e-9, 1e-8, 1e-7, 1e-6, 2.2e-6, 4.7e-6, 1e-5, 2.2e-5];
    let lamps = some(LAMPS, "left: Lamp\n", "left: Lamp(1k)\n");
    let mut spaces = [
        Space::new("divider", DIVIDER, &[("top", &ohms, Ohm), ("bottom", &ohms, Ohm)]),
        Space::new("filter", FILTER, &[("c", &farads, Farad), ("r", &[22.0, 47.0, 100.0], Ohm), ("load", &LOADS, Ohm)]),
        Space::new("pullup", PULLUP, &[("r", &ohms, Ohm), ("c", &[1e-10, 1e-9, 1e-8, 1e-7], Farad), ("low", &LOWS, Ohm)]),
        Space::new("lamps", &lamps, &[("left", &ohms, Ohm), ("right", &ohms, Ohm)]),
        reels(),
    ];
    let mut enough = Vec::new();
    for s in &mut spaces {
        s.fidelity = Fidelity::Fast;
        let (name, budget) = (s.p.manifest.device.name.clone(), s.size() / 10);
        let (others, best) = s.best();
        let all: Vec<&Truth> = others.iter().chain(&best).collect();
        let whole = volume(s, &all, &best.iter().map(|t| &t.scores[..]).collect::<Vec<_>>());
        let mut shares: Vec<f64> = Vec::new();
        for seed in 1..=10 {
            // A search that finds nothing has found nothing of the volume.
            let front = search(&s.p, seed, budget).map(|e| e.report.front).unwrap_or_default();
            shares.push(volume(s, &all, &front.iter().map(|c| &c.scores[..]).collect::<Vec<_>>()) / whole);
        }
        println!("{name}: {} variants, {} hold, {} unbeaten; {budget} simulated: {shares:.3?}", s.size(), all.len(), best.len());
        enough.push((name, shares.iter().filter(|x| **x >= 0.95).count()));
    }
    assert!(enough.iter().all(|(_, n)| *n >= 9), "{enough:?}");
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

    // A weak pull-up lets the button pull the line down, a strong one holds it up
    // against what the lamp's input draws. Each promise alone can be kept.
    let d = refused(&project("pullup", &some(PULLUP, "0V..0.6V", "0V..0.0015V")), 1000);
    assert_eq!(d.code, "E081");
    let broken = d.data["broken"].as_object().unwrap();
    for promise in ["0V..0.0015V", "4.9V..5.1V"] {
        assert!(broken.iter().any(|(what, n)| what.contains(promise) && n.as_u64() > Some(0)), "{broken:?}");
    }
}

/// A value that is right to the last digit and nowhere else.
#[test]
fn exact_values_are_not_enough() {
    // 1k gives 2.501 mA, and 2.523 mA when it has one percent less.
    let text = LED.replace("vary r in 22ohm..1M", "vary r in [680ohm, 1k]").replace("1mA..20mA", "1mA..2.51mA");
    let d = refused(&project("led", &text), 100);
    assert_eq!(d.code, "E081");
    assert!(d.message.contains("ends of its tolerance") && d.message.contains("2.5"), "{}", d.message);
    // The resistor alone would do now, but lamps differ: with 0.3 V less it is 2.77 mA.
    let d = refused(&project("led", &text.replace("..2.51mA", "..2.7mA")), 100);
    assert!(d.message.contains("ends of its tolerance") && d.message.contains("2.76"), "{}", d.message);
    let e = found(&project("led", &text.replace("..2.51mA", "..2.9mA")), 1, 100);
    assert_eq!(values(&e.report.front[0]), [1e3]);
}

#[test]
fn laws_forbid_everything() {
    let text = FILTER.replace("vary r in [22ohm, 47ohm, 100ohm]", "vary r in [220ohm, 330ohm]").replace("r: Res(22ohm)", "r: Res(47ohm)");
    let text = text.replace("1nF..22uF", "[1nF, 10nF, 100nF, 1uF, 2.2uF, 4.7uF, 10uF, 22uF]");
    let d = refused(&project("filter", &text), 1000);
    assert_eq!(d.code, "E081");
    assert!(d.message.contains("C006") && d.message.contains("96 of 96"), "{}", d.message);
}

#[test]
fn questions_nobody_can_answer() {
    let cases = [
        ("E082", LED.replace("minimize supply-current", "minimize supply-current; minimize rise-time V")),
        ("E083", LED.split("scenario").next().unwrap().to_string()),
        // The line lies low until somebody presses, which nobody does.
        (
            "E082",
            some(&some(PULLUP, "V -- r: ", "GND -- r: "), "sw: Button -- GND", "sw: Button -- V")
                .split("    at 10ms")
                .next()
                .unwrap()
                .to_string()
                + "}\n",
        ),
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
    assert!((e.report.baseline.scores[0] / lamp_amps(47e3, USUAL) - 1.0).abs() < 0.02);
}

/// The space is larger than the budget, and the report says so.
#[test]
fn a_small_budget() {
    // Values of its own: the registry gets new ones, and the space grows with it.
    let few = "[100ohm, 220ohm, 330ohm, 470ohm, 680ohm, 1k, 1.5k, 2.2k, 3.3k, 4.7k, 5.1k, 6.8k, 10k, 22k, 47k, 100k, 1M]";
    let e = found(&project("divider", &DIVIDER.replace("100ohm..1M", few)), 1, 20);
    assert_eq!((e.space, e.report.evaluated, e.settled), (289, 20, false));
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
        let paper = lamp_amps(left, USUAL) + lamp_amps(2.2e3, USUAL);
        assert!((amps / paper - 1.0).abs() < 0.01, "{amps} A, on paper {paper}");
    }
}

fn meter(text: &str, firmware: &str) -> Project {
    let mut p = project("meter", text);
    p.manifest.device.firmware = vec!["fw/main.c".into()];
    p.overlay.insert("fw/main.c".into(), firmware.into());
    p
}

/// The firmware counts with the values of the divider: it is built again for each pair,
/// or it would say something wrong. And it has to be right with every real pair.
#[test]
fn values_the_firmware_reads() {
    let p = meter(METER, METER_C);
    let d = design(&p);
    let ohms = |all: &[f64]| all.iter().map(|v| Quantity::new(*v, Unit::Ohm)).collect();
    let vars = vec![("top", ohms(&[22e3, 100e3])), ("bottom", ohms(&[47e3, 100e3]))];
    let s = Space { p: p.clone(), text: METER.into(), goals: d.search.goals.clone(), vars, image: None, fidelity: Fidelity::Exact };
    let truths = s.truths();
    let holding: Vec<&Truth> = truths.iter().flatten().filter(|t| t.holds).collect();
    let paper = holding.iter().min_by(|a, b| a.scores[0].total_cmp(&b.scores[0])).unwrap();

    let e = found(&p, 1, 100);
    assert_eq!(e.report.evaluated, 4);
    let [best] = &e.report.front[..] else { panic!("{:?}", e.report.front) };
    assert_eq!(values(best), paper.values);
    let now = truths.iter().flatten().find(|t| t.values == [22e3, 47e3]).unwrap();
    assert_eq!(e.report.baseline.feasible, now.holds, "{:?}", e.faults);

    // The image of today, with other resistors on the board.
    let mut other = d.clone();
    for (v, ohms) in d.search.vars.iter().zip(&paper.values) {
        other.parts[v.part].elements[0].params.insert("ohms".into(), *ohms);
    }
    assert!(!s.run(&nihilo_native::build(&p, &d).unwrap(), &other).1, "it does not matter what the firmware knows");
}

/// Nobody has to wait for a second, whatever is going on.
#[test]
fn interrupted() {
    // Counting is work. A processor that waits costs nothing, however long it does.
    let p = meter(&some(METER, "on for 60ms", "on for 3000s"), &some(METER_C, "hal_idle();", "*(volatile uint32_t *)&start += 1;"));
    let d = design(&p);
    let cancel = AtomicBool::new(false);
    let mut last = String::new();
    let (after, took) = std::thread::scope(|s| {
        let (send, receive) = mpsc::channel();
        let waiting = s.spawn(|| {
            // Into the first run, which takes many times that.
            receive.into_iter().next().expect("nothing was run");
            std::thread::sleep(Duration::from_secs(1));
            cancel.store(true, Ordering::Relaxed);
            Instant::now()
        });
        let mut progress = |text: &str| {
            last = text.into();
            if text == "running the device as it is" {
                send.send(()).unwrap();
            }
        };
        let r = explore(&p, &d, &EvolveOptions::default(), &mut Watch { progress: &mut progress, cancel: &cancel });
        let end = Instant::now();
        (r, end.duration_since(waiting.join().unwrap()))
    });
    assert_eq!(after.unwrap_err().0[0].code, "T011");
    assert!(took < Duration::from_secs(1), "{took:?}");
    assert_eq!(last, "running the device as it is", "the run was over before anybody stopped it");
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

/// A second of too much heat does not hide in a long scenario: averaged over all of it the
/// resistor is as cool as can be.
#[test]
fn a_short_overload_in_a_long_scenario() {
    let text = some(DIVIDER, "    evolve {", "    V -- hot: Res(220ohm) -- sw: Button -- GND\n    evolve {");
    let text = some(&text, "bench-supply\n", "bench-supply switch/ts1187a\n");
    let press = |seconds: &str| some(&text, "on for 20ms {", &format!("on for 20s {{\n    at 5s press sw for {seconds}"));
    let d = refused(&project("divider", &press("1200ms")), 30);
    assert!(d.message.contains("S003: hot: heat"), "{}", d.message);
    // Averages of a second forgive a moment.
    found(&project("divider", &press("300ms")), 1, 30);
}
