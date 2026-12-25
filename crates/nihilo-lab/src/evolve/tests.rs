//! The search on circuits that a formula describes, so that many seeds cost nothing
//! and the whole truth is known.

use super::*;
use front::hypervolume;
use search::nth;

/// From the values of the parts to the scores of the goals and the promised numbers.
type Formula = fn(&[f64]) -> (Vec<f64>, Vec<f64>);

struct Circuit {
    name: &'static str,
    /// Values of each variable, ascending, and its tolerance.
    vars: Vec<(Vec<f64>, f64)>,
    goals: Vec<Goal>,
    pledges: Vec<Range>,
    formula: Formula,
    asked: usize,
}

const OHMS: [f64; 17] = [100.0, 220.0, 330.0, 470.0, 680.0, 1e3, 1.5e3, 2.2e3, 3.3e3, 4.7e3, 5.1e3, 6.8e3, 10e3, 22e3, 47e3, 100e3, 1e6];
/// Capacitors, the voltage that leaves half of each, and prices.
const FARADS: [f64; 8] = [1e-9, 1e-8, 1e-7, 1e-6, 2.2e-6, 4.7e-6, 1e-5, 2.2e-5];
const HALVES: [f64; 8] = [99.0, 99.0, 99.0, 11.25, 4.5, 7.55, 5.1, 4.5];
const PRICES: [f64; 8] = [28e-4, 29e-4, 27e-4, 31e-4, 31e-4, 42e-4, 45e-4, 67e-4];

/// Nearest entry of a list, also from the ends of a tolerance.
fn nearest(all: &[f64], x: f64) -> usize {
    (0..all.len()).min_by(|&a, &b| (all[a] / x).ln_().abs().total_cmp(&(all[b] / x).ln_().abs())).unwrap()
}

/// Resistors cost what sells well, not what they are.
fn price(ohms: f64) -> f64 {
    [11., 12., 11., 13., 11., 8., 12., 9., 10., 8., 12., 13., 7., 9., 10., 8., 14.][nearest(&OHMS, ohms)] * 1e-4
}

/// Through a green lamp and a resistor.
fn lamp(volts: f64, ohms: f64) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..50 {
        let i: f64 = 0.5 * (low + high);
        if 0.1543 * (i / 2.935e-10 + 1.0).ln_() + (14.7 + ohms) * i < volts { low = i } else { high = i }
    }
    low
}

fn circuits() -> Vec<Circuit> {
    let goal = |metric, sense| Goal { metric, sense };
    let part = |part| Metric::PartCurrent { part };
    let (least, most) = (Sense::Minimize, Sense::Maximize);
    let up_to = |max| Sense::Within(Range::new(f64::NEG_INFINITY, max));
    let ohms = |from: usize, to: usize| (OHMS[from..to].to_vec(), 0.01);
    let farads = |from: usize, to: usize| (FARADS[from..to].to_vec(), 0.2);
    let circuit = |name, vars, goals, pledges, formula| Circuit { name, vars, goals, pledges, formula, asked: 0 };
    vec![
        circuit(
            "a divider with a load of 100k that has to give 2.3 V to 2.6 V",
            vec![ohms(0, 17), ohms(0, 17)],
            vec![goal(Metric::SupplyCurrent, least), goal(Metric::Cost, least)],
            vec![Range::new(2.3, 2.6)],
            |v| {
                let low = 1.0 / (1.0 / v[1] + 1e-5);
                (vec![5.0 / (v[0] + low), price(v[0]) + price(v[1])], vec![5.0 * low / (v[0] + low)])
            },
        ),
        circuit(
            "a filter for a load that comes for 50 us",
            vec![farads(0, 8), (vec![22.0, 47.0, 100.0], 0.01), (vec![330.0, 470.0, 680.0, 1e3, 1.5e3, 2.2e3], 0.01)],
            vec![goal(Metric::Cost, least), goal(part(0), most), goal(Metric::Ripple { net: 0 }, up_to(0.06))],
            vec![],
            |v| {
                let k = nearest(&FARADS, v[0]);
                let farads = v[0] / (1.0 + (5.0 / HALVES[k]).powi_(2));
                let ohms = v[1] * v[2] / (v[1] + v[2]);
                let dip = 5.0 * v[1] / (v[1] + v[2]) * (1.0 - (-50e-6 / (ohms * farads)).exp_());
                (vec![PRICES[k] + 1e-5 * v[1].ln_(), 5.0 / v[2], dip], vec![])
            },
        ),
        circuit(
            "two lamps of which the dimmer one counts",
            vec![ohms(0, 17), ohms(0, 17)],
            vec![goal(Metric::SupplyCurrent, least), goal(part(0), most)],
            vec![Range::new(2e-4, f64::INFINITY)],
            |v| {
                let (a, b) = (lamp(5.0, v[0]), lamp(5.0, v[1]));
                (vec![a + b, a.min(b)], vec![a.min(b)])
            },
        ),
        circuit(
            "a relay driver: two promises about switching, and laws alone rank",
            vec![(OHMS[5..15].to_vec(), 0.01), (OHMS[5..15].to_vec(), 0.01), (OHMS[3..10].to_vec(), 0.01)],
            vec![goal(Metric::BomLines, least), goal(Metric::Cost, least)],
            vec![Range::new(3.3, 3.5), Range::new(1e-3, 3e-3)],
            |v| {
                let kinds: BTreeMap<usize, ()> = v.iter().map(|r| (nearest(&OHMS, *r), ())).collect();
                (vec![kinds.len() as f64, v.iter().map(|r| price(*r)).sum()], vec![5.0 * v[1] / (v[0] + v[1]), lamp(5.0, v[2])])
            },
        ),
        circuit(
            "a gate driver: three goals, and a voltage that must arrive",
            vec![ohms(0, 9), ohms(6, 15), farads(0, 3)],
            vec![
                goal(part(0), least),
                goal(Metric::SupplyCurrent, least),
                goal(Metric::Cost, Sense::Minimize),
                goal(Metric::RiseTime { net: 0 }, up_to(3e-6)),
            ],
            vec![Range::new(4.2, f64::INFINITY)],
            |v| {
                let (sum, gate) = (v[0] + v[1], v[2] + 1e-9);
                let scores = vec![
                    5.0 / (v[0] + 10.0),
                    5.0 / sum + 5e4 * gate,
                    price(v[0]) + price(v[1]) + PRICES[nearest(&FARADS, v[2])],
                    0.85 * v[0] * v[1] / sum * gate,
                ];
                (scores, vec![5.0 * v[1] / sum])
            },
        ),
    ]
}

impl Circuit {
    fn size(&self) -> usize {
        self.vars.iter().map(|(all, _)| all.len()).product()
    }

    fn values(&self, pick: &[usize], ends: &[i8]) -> Vec<f64> {
        let value = |((all, tolerance), (k, end)): (&(Vec<f64>, f64), (&usize, &i8))| all[*k] * (1.0 + tolerance * f64::from(*end));
        self.vars.iter().zip(pick.iter().zip(ends)).map(value).collect()
    }

    /// As runs would show it: who breaks something is stopped there, and the rest
    /// stays unknown.
    fn verdict(&self, pick: &[usize], ends: &[i8]) -> Verdict {
        let (scores, pledged) = (self.formula)(&self.values(pick, ends));
        let limits = self.goals.iter().zip(&scores).enumerate();
        let mut broken = limits.filter_map(|(i, (g, s))| match &g.sense {
            Sense::Within(r) if !r.contains(*s) => Some((i, beyond(r, *s))),
            _ => None,
        });
        let known = |v: &f64| Some((*v, *v));
        if let Some((line, by)) = broken.next() {
            let scores = scores.iter().enumerate().map(|(i, s)| (i == line).then_some(*s)).collect();
            return Verdict { scores, broken: vec![(line, by)], pledged: vec![None; pledged.len()], cut: true, ..Verdict::default() };
        }
        let missed = self.pledges.iter().zip(&pledged).find(|(r, v)| !r.contains(**v));
        Verdict {
            scores: scores.iter().map(|s| missed.is_none().then_some(*s)).collect(),
            findings: missed.iter().map(|_| Diag::error("S001", "")).collect(),
            pledged: pledged.iter().map(known).collect(),
            cut: missed.is_some(),
            ..Verdict::default()
        }
    }

    fn corners(&self) -> Vec<Ends> {
        (0..self.vars.len()).fold(vec![vec![]], |all, _| all.iter().flat_map(|e| [-1, 1].map(|end| [&e[..], &[end]].concat())).collect())
    }

    /// Every variant that holds at every end of its tolerance.
    fn truth(&self) -> Vec<Rated> {
        let sizes = Field::sizes(self);
        let ranks: Vec<usize> = (0..self.goals.len()).filter(|&g| !matches!(self.goals[g].sense, Sense::Within(_))).collect();
        let rated = |i: usize| {
            let pick = nth(&sizes, i);
            let there: Vec<Verdict> = self.corners().iter().map(|e| self.verdict(&pick, e)).collect();
            let here = self.verdict(&pick, &vec![0; sizes.len()]);
            let score = |g: &usize| front::turned(&self.goals[*g].sense, here.scores[*g].unwrap());
            // Prices do not depend on the piece.
            let blur = |g: &usize| {
                let shift = |v: &Verdict| (v.scores[*g].unwrap() - here.scores[*g].unwrap()).abs();
                if is_static(&self.goals[*g].metric) { 0.0 } else { there.iter().map(shift).fold(0.0, f64::max) }
            };
            let holds = here.holds() && there.iter().all(Verdict::holds);
            holds.then(|| Rated { scores: ranks.iter().map(score).collect(), blur: ranks.iter().map(blur).collect(), changes: 1 })
        };
        (0..self.size()).filter_map(rated).collect()
    }

    /// Scores of the front that a search ends with, and whether it thinks that there is
    /// nothing better.
    fn searched(&mut self, budget: usize, seed: u64) -> (Vec<Vec<f64>>, bool) {
        self.asked = 0;
        let mut s = Search::new(&self.goals.clone(), self, budget, seed).unwrap();
        let front = s.best(self).unwrap();
        assert!(self.asked <= budget, "{}: {} of {budget}", self.name, self.asked);
        for pick in front.iter().map(|&i| &s.t.rows[i].pick) {
            let lost = self.corners().into_iter().find(|e| !self.verdict(pick, e).holds());
            assert_eq!(lost, None, "{}: {pick:?} does not hold there", self.name);
        }
        let models = s.t.models();
        let scores = |i: usize| s.t.rated(&models, i, s.t.rows[i].verdict.as_ref().unwrap()).unwrap().scores;
        (front.into_iter().map(scores).collect(), s.settled)
    }
}

impl Field for Circuit {
    fn sizes(&self) -> Vec<usize> {
        self.vars.iter().map(|(all, _)| all.len()).collect()
    }
    fn log(&self, var: usize, choice: usize) -> f64 {
        self.vars[var].0[choice].ln_()
    }
    fn tolerance(&self, var: usize) -> f64 {
        self.vars[var].1
    }
    fn now(&self) -> Option<Pick> {
        None
    }
    fn pledges(&self) -> Vec<Range> {
        self.pledges.clone()
    }
    fn changes(&self, _: &[usize]) -> usize {
        1
    }
    fn laws(&mut self, picks: &[Pick]) -> Result<Vec<Option<Vec<Option<f64>>>>, Diags> {
        let scores = |pick: &Pick| (self.formula)(&self.values(pick, &vec![0; pick.len()])).0;
        let known = |(g, s): (&Goal, f64)| is_static(&g.metric).then_some(s);
        Ok(picks.iter().map(|p| Some(self.goals.iter().zip(scores(p)).map(known).collect())).collect())
    }
    fn measure(&mut self, picks: &[Pick]) -> Result<Vec<Verdict>, Diags> {
        self.asked += picks.len();
        Ok(picks.iter().map(|p| self.verdict(p, &vec![0; p.len()])).collect())
    }
    fn stretch(&mut self, picks: &[(Pick, Ends)]) -> Result<Vec<Verdict>, Diags> {
        Ok(picks.iter().map(|(p, ends)| self.verdict(p, ends)).collect())
    }
}

/// Volume that a front has of what is there, from the worst variant that holds.
fn share(all: &[Rated], found: &[Vec<f64>]) -> f64 {
    let goals = all[0].scores.len();
    let end = |g: usize, f: fn(f64, f64) -> f64| all.iter().map(|r| r.scores[g]).reduce(f).unwrap();
    let ends: Vec<(f64, f64)> = (0..goals).map(|g| (end(g, f64::min), end(g, f64::max))).collect();
    let unit = |s: &Vec<f64>| s.iter().zip(&ends).map(|(x, (low, high))| (x - low) / (high - low).max(1e-12)).collect::<Vec<f64>>();
    let volume = |front: Vec<Vec<f64>>| hypervolume(&front, &vec![1.1; goals]);
    let best = front(all).into_iter().map(|i| unit(&all[i].scores)).collect();
    volume(found.iter().map(unit).collect()) / volume(best)
}

/// With a tenth of the simulations the front has 95 % of its volume, for nine seeds of
/// ten.
#[test]
fn a_tenth_is_enough() {
    for mut c in circuits() {
        let all = c.truth();
        let budget = c.size() / 10;
        let shares: Vec<f64> = (1..=10).map(|seed| share(&all, &c.searched(budget, seed).0)).collect();
        println!("{} of {} hold, {}: {shares:.3?} with {budget}", all.len(), c.size(), c.name);
        assert!(shares.iter().filter(|s| **s >= 0.95).count() >= 9, "{}: {shares:?}", c.name);
    }
}

/// Without a budget to speak of the search ends by itself, and has the whole front.
#[test]
fn it_ends_when_nothing_is_left() {
    for mut c in circuits() {
        let all = c.truth();
        for seed in 1..=3 {
            let (found, settled) = c.searched(c.size() - 1, seed);
            println!("{} of {} asked, {}", c.asked, c.size(), c.name);
            assert!(settled && c.asked < c.size() * 2 / 3, "{}: {} asked", c.name, c.asked);
            assert!(share(&all, &found) >= 0.99, "{}: {}", c.name, share(&all, &found));
        }
    }
}

/// `Fast` is not trusted with the last percent.
#[test]
fn close_to_a_limit() {
    let goals = [Goal { metric: Metric::Ripple { net: 0 }, sense: Sense::Within(Range::new(1.0, 5.0)) }];
    let limit = |x: f64| near(&goals, &[], &Verdict { scores: vec![Some(x)], ..Verdict::default() });
    assert_eq!([1.005, 1.02, 3.0, 4.94, 4.96].map(limit), [true, false, false, false, true]);
    let pledges = [Range::new(1.0, 5.0)];
    let promise = |low: f64, high: f64| near(&[], &pledges, &Verdict { pledged: vec![Some((low, high))], ..Verdict::default() });
    assert_eq!([promise(1.005, 3.0), promise(2.0, 4.0), promise(2.0, 4.96)], [true, false, true]);
}

/// The same seed gives the same front, another one may not.
#[test]
fn seeds_repeat() {
    let mut c = circuits().remove(1);
    assert_eq!(c.searched(14, 5), c.searched(14, 5));
    let different = (1..=10).map(|seed| c.searched(8, seed).0).collect::<Vec<_>>();
    assert!(different.windows(2).any(|w| w[0] != w[1]));
}

/// 17 to the power of 5 variants: a sample, and from there step by step.
#[test]
fn a_space_too_large_to_list() {
    let mut c = Circuit {
        name: "five resistors in a row",
        vars: vec![(OHMS.to_vec(), 0.01); 5],
        goals: vec![Goal { metric: Metric::SupplyCurrent, sense: Sense::Minimize }],
        pledges: vec![Range::new(f64::NEG_INFINITY, 0.1)],
        formula: |v| (vec![5.0 / v.iter().sum::<f64>()], vec![v[4] / v.iter().sum::<f64>()]),
        asked: 0,
    };
    // The best has 1 MΩ four times and at most a ninth of their sum in the last place.
    let (found, _) = c.searched(200, 1);
    assert!(found[0][0] <= 5.0 / 4.0e6, "{found:?}");
}

/// A fault that no value changes ends the search, unless somebody got past it.
#[test]
fn hopeless() {
    struct Broken(Circuit, f64);
    impl Field for Broken {
        fn sizes(&self) -> Vec<usize> {
            self.0.sizes()
        }
        fn log(&self, var: usize, choice: usize) -> f64 {
            self.0.log(var, choice)
        }
        fn tolerance(&self, var: usize) -> f64 {
            self.0.tolerance(var)
        }
        fn now(&self) -> Option<Pick> {
            None
        }
        fn pledges(&self) -> Vec<Range> {
            self.0.pledges()
        }
        fn changes(&self, pick: &[usize]) -> usize {
            self.0.changes(pick)
        }
        fn laws(&mut self, picks: &[Pick]) -> Result<Vec<Option<Vec<Option<f64>>>>, Diags> {
            self.0.laws(picks)
        }
        fn measure(&mut self, picks: &[Pick]) -> Result<Vec<Verdict>, Diags> {
            let mut all = self.0.measure(picks)?;
            for (v, pick) in all.iter_mut().zip(picks).filter(|(v, _)| v.holds()) {
                let value = 4.061e-3 * (1.0 + self.1 * pick[0] as f64);
                v.findings.push(Diag::error("S003", "too much").about("mcu.PD6").data(json!({ "value": value })));
                v.cut = true;
            }
            Ok(all)
        }
        fn stretch(&mut self, picks: &[(Pick, Ends)]) -> Result<Vec<Verdict>, Diags> {
            self.0.stretch(picks)
        }
    }
    for (slope, ends_early) in [(0.0, true), (0.01, false)] {
        let mut f = Broken(circuits().remove(2), slope);
        let goals = f.0.goals.clone();
        let mut s = Search::new(&goals, &mut f, 200, 1).unwrap();
        assert!(s.best(&mut f).unwrap().is_empty());
        assert_eq!(s.t.hopeless().is_some(), ends_early);
        assert_eq!(f.0.asked < 100, ends_early, "{} asked", f.0.asked);
    }
}
