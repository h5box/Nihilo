//! What runs say about the goals and limits of an `evolve` block.

use nihilo_ir::*;
use nihilo_native::findings;

/// The unit a metric is counted in.
pub fn metric_unit(m: &Metric) -> Unit {
    match m {
        Metric::Cost => Unit::Usd,
        Metric::BomLines => Unit::One,
        Metric::SupplyCurrent | Metric::PartCurrent { .. } | Metric::PartPeakCurrent { .. } => Unit::Ampere,
        Metric::RiseTime { .. } => Unit::Second,
        Metric::Ripple { .. } => Unit::Volt,
    }
}

/// A metric in the words of the source: `peak-current dled`.
pub fn name(d: &Design, m: &Metric) -> String {
    let part = |p: &PartId| &d.parts[*p].path;
    match m {
        Metric::Cost => "cost".into(),
        Metric::BomLines => "bom-lines".into(),
        Metric::SupplyCurrent => "supply-current".into(),
        Metric::PartCurrent { part: p } => format!("current {}", part(p)),
        Metric::PartPeakCurrent { part: p } => format!("peak-current {}", part(p)),
        Metric::RiseTime { net } => format!("rise-time {}", net_name(d, *net)),
        Metric::Ripple { net } => format!("ripple {}", net_name(d, *net)),
    }
}

/// `bus.sda` rather than `BUS_SDA` for a net that only a function names.
fn net_name(d: &Design, net: NetId) -> String {
    let named = &d.nets[net].name;
    let labels = d.functions.iter().flat_map(|f| {
        let label = move |role: &String| if f.pins.len() == 1 { f.label.clone() } else { format!("{}.{role}", f.label) };
        f.pins.iter().filter(move |(_, pin)| d.parts[f.part].pins[*pin] == Some(net)).map(move |(role, _)| label(role))
    });
    labels.into_iter().find(|l| macro_name(l) == *named).unwrap_or_else(|| named.clone())
}

/// Needs no simulation.
pub fn is_static(m: &Metric) -> bool {
    matches!(m, Metric::Cost | Metric::BomLines)
}

/// What is known without a simulation.
pub fn known(d: &Design, m: &Metric) -> Option<f64> {
    match m {
        Metric::Cost => d.parts_usd(d.limits.quantity),
        Metric::BomLines => Some(d.bom(d.limits.quantity).len() as f64),
        _ => None,
    }
}

/// Why nothing can ever be measured here, if so.
pub fn unmeasurable(d: &Design, m: &Metric) -> Option<String> {
    match m {
        Metric::Cost if d.parts_usd(d.limits.quantity).is_none() => {
            let bom = d.bom(d.limits.quantity);
            let unknown: Vec<&str> = bom.iter().filter(|l| l.usd.is_none()).flat_map(|l| &l.refdes).map(String::as_str).collect();
            Some(format!("no price is known for {}", unknown.join(", ")))
        }
        Metric::PartCurrent { part } | Metric::PartPeakCurrent { part } => {
            let fed = d.def(*part).pins.iter().any(|p| p.kind == PinKind::PowerIn);
            let silent = !fed && d.parts[*part].elements.is_empty();
            silent.then(|| format!("{} has neither a supply nor an electrical model", d.parts[*part].path))
        }
        Metric::RiseTime { net } if !d.pins_on(*net).any(|(_, p)| p.kind.has_input()) => {
            Some(format!("no input is on {}, so nobody sees its edges", net_name(d, *net)))
        }
        Metric::Ripple { net } if d.nets[*net].volts.is_none() || !d.nets[*net].is_supply() => {
            Some(format!("{} is no supply with a nominal voltage", net_name(d, *net)))
        }
        Metric::Ripple { .. } if d.scenarios.iter().all(|s| shakes_supply(d, s)) => {
            Some("every scenario changes the voltage of the supply itself".into())
        }
        _ => None,
    }
}

/// The scenario turns a knob of whatever feeds the device.
fn shakes_supply(d: &Design, s: &Scenario) -> bool {
    s.steps.iter().any(|step| match &step.action {
        Action::Set { part, .. } | Action::Pulse { part, .. } => {
            let def = d.def(*part);
            def.is_virtual() && def.pins.iter().any(|p| p.kind == PinKind::PowerOut)
        }
        Action::Send { .. } | Action::Ambient { .. } => false,
    })
}

/// Value of a metric in every device of every run that has something to say about
/// it, and the simulated seconds behind it. A supply that never settles has
/// infinite ripple.
fn samples(d: &Design, m: &Metric, runs: &[SimReport]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for r in runs {
        let story = d.scenarios.iter().find(|s| s.name == r.scenario);
        for n in &r.nodes {
            let value = match m {
                Metric::Cost | Metric::BomLines => known(d, m),
                Metric::SupplyCurrent => Some(n.supply.avg_amps),
                Metric::PartCurrent { part } => Some(n.parts[*part].avg_amps),
                Metric::PartPeakCurrent { part } => Some(n.parts[*part].peak_amps),
                Metric::RiseTime { net } => Some(n.nets[*net].rise_seconds).filter(|t| *t > 0.0),
                Metric::Ripple { net } => {
                    let s = &n.nets[*net];
                    let swing = s.settled_at.map_or(f64::INFINITY, |_| s.settled_max_volts - s.settled_min_volts);
                    Some(swing).filter(|_| !story.is_some_and(|s| shakes_supply(d, s)))
                }
            };
            out.extend(value.map(|v| (v, r.seconds)));
        }
    }
    out
}

/// How far a value lies beyond the nearer end of a limit, as a share of that end; less
/// than 0 when it holds.
pub fn beyond(r: &Range, v: f64) -> f64 {
    let share = |over: f64, end: f64| if end.is_finite() { over / end.abs().max(1e-12) } else { f64::NEG_INFINITY };
    share(v - r.max, r.max).max(share(r.min - v, r.min))
}

/// What runs say about one line of the `evolve` block: for a limit the value in the
/// worst scenario and device, for a goal the mean over simulated time. `None`: they
/// have nothing to say.
pub fn score(d: &Design, g: &Goal, runs: &[SimReport]) -> Option<f64> {
    if is_static(&g.metric) {
        return known(d, &g.metric);
    }
    let seen = samples(d, &g.metric, runs);
    match &g.sense {
        Sense::Within(r) => seen.into_iter().map(|(v, _)| v).max_by(|a, b| beyond(r, *a).total_cmp(&beyond(r, *b))),
        Sense::Minimize | Sense::Maximize => {
            let seconds: f64 = seen.iter().map(|(_, t)| t).sum();
            (seconds > 0.0).then(|| seen.iter().map(|(v, t)| v * t).sum::<f64>() / seconds)
        }
    }
}

/// What runs of one variant came to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Verdict {
    /// Parallel to the lines of the `evolve` block. `None`: not seen, because the
    /// runs were cut short or nothing happened there.
    pub scores: Vec<Option<f64>>,
    /// Limits that do not hold: line, and how far [`beyond`].
    pub broken: Vec<(usize, f64)>,
    /// Promises, ratings and budgets that do not hold.
    pub findings: Vec<Diag>,
    /// Parallel to [`pledges`]: the least and the most that was measured.
    pub pledged: Vec<Option<(f64, f64)>>,
    /// Something does not hold of which no number says by how much.
    pub dark: bool,
    /// The runs were stopped before their end.
    pub cut: bool,
}

impl Verdict {
    pub fn holds(&self) -> bool {
        self.broken.is_empty() && self.findings.is_empty()
    }

    /// The simulator itself gave up.
    pub fn failed(d: &Design, why: Diag) -> Verdict {
        let scores = vec![None; d.search.goals.len()];
        Verdict { scores, broken: Vec::new(), findings: vec![why], pledged: vec![None; pledges(d).len()], dark: true, cut: true }
    }
}

fn pledge(e: &Expect) -> Option<Range> {
    match &e.check {
        Expectation::Volts { range, .. }
        | Expectation::Amps { range, .. }
        | Expectation::Frequency { range, .. }
        | Expectation::Pulses { range, .. }
        | Expectation::Lit { range, .. }
        | Expectation::LitThroughout { range, .. } => Some(*range),
        Expectation::Received { .. } | Expectation::NotReceived { .. } => None,
    }
}

/// Promises of the scenarios that are about a number, in the order of the source:
/// where it has to lie.
pub fn pledges(d: &Design) -> Vec<Range> {
    d.scenarios.iter().flat_map(|s| &s.expects).filter_map(pledge).collect()
}

/// The least and the most that was measured for each of them, in any device.
fn pledged(d: &Design, runs: &[SimReport]) -> Vec<Option<(f64, f64)>> {
    let of = |s: &Scenario, e: &Expect| {
        let checks = runs.iter().filter(|r| r.scenario == s.name).flat_map(|r| &r.checks);
        let mine = checks.filter(|c| c.text == e.text && c.span == e.origin);
        mine.filter_map(|c| numbers(&c.measured)).reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
    };
    let expects = d.scenarios.iter().flat_map(|s| s.expects.iter().map(move |e| (s, e)));
    expects.filter(|(_, e)| pledge(e).is_some()).map(|(s, e)| of(s, e)).collect()
}

/// `3.2V..3.4V`, `2.7kHz`, `12..14 pixels by 1s`.
fn numbers(measured: &str) -> Option<(f64, f64)> {
    let number = |t: &str| Some(Quantity::parse(t.split(' ').next()?).ok()?.value);
    match measured.split_once("..") {
        Some((low, high)) => Some((number(low)?, number(high)?)),
        None => number(measured).map(|v| (v, v)),
    }
}

/// Adds up what the runs say about promises.
fn promises(d: &Design, runs: &[SimReport], v: &mut Verdict) {
    v.findings = findings(d, runs).0.into_iter().filter(Diag::is_error).collect();
    v.pledged = pledged(d, runs);
    let missed = pledges(d).iter().zip(&v.pledged).filter(|(r, seen)| seen.is_some_and(|(a, b)| !r.contains(a) || !r.contains(b))).count();
    v.dark = v.findings.iter().filter(|f| f.code != "S001").count() > 0 || v.findings.len() > missed;
}

/// Judges complete runs of all scenarios.
pub fn judge(d: &Design, runs: &[SimReport]) -> Verdict {
    let goals = &d.search.goals;
    let scores: Vec<Option<f64>> = goals.iter().map(|g| score(d, g, runs)).collect();
    let limits = goals.iter().zip(&scores).enumerate();
    let broken = limits.filter_map(|(i, (g, s))| match (&g.sense, s) {
        (Sense::Within(r), Some(v)) if !r.contains(*v) => Some((i, beyond(r, *v))),
        // What was never seen is not proven.
        (Sense::Within(_), None) => Some((i, f64::INFINITY)),
        _ => None,
    });
    let mut v = Verdict { broken: broken.collect(), scores, ..Verdict::default() };
    promises(d, runs, &mut v);
    v
}

/// Whether some of the scenarios already show that a variant cannot hold: `whole`
/// ones, and one on its way. Of the latter only what no later moment makes good
/// counts: decided expectations, faults, and extremes, which never shrink.
pub fn lost(d: &Design, whole: &[SimReport], underway: Option<&SimReport>) -> Option<Verdict> {
    let mut v = Verdict { scores: vec![None; d.search.goals.len()], cut: true, ..Verdict::default() };
    for (i, g) in d.search.goals.iter().enumerate() {
        let Sense::Within(limit) = &g.sense else { continue };
        let done = samples(d, &g.metric, whole).into_iter().filter(|(v, _)| !limit.contains(*v));
        let extreme = matches!(g.metric, Metric::PartPeakCurrent { .. } | Metric::RiseTime { .. } | Metric::Ripple { .. });
        let so_far = underway.filter(|_| extreme).map(|r| samples(d, &g.metric, std::slice::from_ref(r))).unwrap_or_default();
        // A supply that has not settled yet may still do so.
        let grown = so_far.into_iter().filter(|(v, _)| v.is_finite() && *v > limit.max);
        let worst = done.chain(grown).map(|(v, _)| v).max_by(|a, b| beyond(limit, *a).total_cmp(&beyond(limit, *b)));
        if let Some(worst) = worst {
            v.scores[i] = Some(worst);
            v.broken.push((i, beyond(limit, worst)));
        }
    }
    let decided = underway.map(|r| {
        let mut r = r.clone();
        r.checks.retain(|c| c.at.is_some());
        for n in &mut r.nodes {
            // Averages may still go down.
            n.supply.avg_amps = 0.0;
            n.parts.iter_mut().for_each(|p| (p.avg_amps, p.avg_watts) = (0.0, 0.0));
        }
        r
    });
    let runs: Vec<SimReport> = whole.iter().cloned().chain(decided).collect();
    promises(d, &runs, &mut v);
    (!v.holds()).then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEVICE: &str = "use world/bench-supply led/indicator
device D {
    net V 5V; net GND ground
    harness { b: BenchSupply; b.P -- V; b.N -- GND }
    V -- r: Res(1k) -- d: Led(green) -- GND
    limits { supply-current 10mA }
    evolve {
        vary r in [1k, 2.2k]
        minimize supply-current
        require peak-current d 1mA..5mA
        require ripple V ..100mV
        require supply-current ..4mA
        minimize bom-lines
    }
}
scenario brief for 10ms { expect volts V 4.9V..5.1V from 1ms }
scenario long for 30ms { expect volts V 4.9V..5.1V from 1ms }
";

    fn device() -> Design {
        let mut p = nihilo_lang::Project::detached();
        p.overlay.insert("hw/main.nhl".into(), DEVICE.into());
        nihilo_lang::compile(&p).design.expect("a sound device")
    }

    /// A scenario as if it had been run, with a device for each pair: mean current of
    /// the supply, peak current of the lamp.
    fn ran(d: &Design, scenario: usize, devices: &[(f64, f64)]) -> SimReport {
        let s = &d.scenarios[scenario];
        let nodes = devices.iter().map(|(mean, peak)| {
            let mut n = NodeReport {
                parts: vec![PartStress::default(); d.parts.len()],
                nets: vec![
                    NetStress { settled_at: Some(1e-3), settled_min_volts: 4.99, settled_max_volts: 5.0, ..Default::default() };
                    d.nets.len()
                ],
                ..Default::default()
            };
            n.supply.avg_amps = *mean;
            n.parts[d.part_by_path("d").unwrap()].peak_amps = *peak;
            n
        });
        let e = &s.expects[0];
        let check = CheckResult {
            text: e.text.clone(),
            node: 0,
            passed: true,
            measured: "4.98V..5.01V".into(),
            at: Some(s.duration),
            span: e.origin.clone(),
        };
        SimReport {
            scenario: s.name.clone(),
            fidelity: Fidelity::Fast,
            passed: true,
            seconds: s.duration,
            host_seconds: 0.0,
            checks: vec![check],
            nodes: nodes.collect(),
        }
    }

    /// Goals are means over time, limits hold in the worst scenario and device.
    #[test]
    fn means_and_worst_cases() {
        let d = device();
        let v = judge(&d, &[ran(&d, 0, &[(3e-3, 2e-3)]), ran(&d, 1, &[(1e-3, 3e-3)])]);
        let close = |line: usize, x: f64| assert!((v.scores[line].unwrap() / x - 1.0).abs() < 1e-9, "{line}: {:?}", v.scores);
        close(0, (3e-3 * 10.0 + 1e-3 * 30.0) / 40.0);
        // 3 mA are as far from the limits as can be; 2 mA are closer to them in
        // shares of the nearer one.
        close(1, 3e-3);
        close(2, 0.01);
        close(3, 3e-3);
        close(4, 2.0);
        assert!(v.holds(), "{v:?}");
        assert_eq!(v.pledged, [Some((4.98, 5.01)); 2]);

        // Of two devices side by side one draws too much in one scenario.
        let v = judge(&d, &[ran(&d, 0, &[(3e-3, 2e-3), (3e-3, 6e-3)]), ran(&d, 1, &[(1e-3, 3e-3)])]);
        assert_eq!((v.scores[1], v.broken.len(), v.broken[0].0), (Some(6e-3), 1, 1));
        assert!((v.broken[0].1 - 0.2).abs() < 1e-9);
    }

    /// What was never seen is not proven.
    #[test]
    fn never_settled() {
        let d = device();
        let mut r = ran(&d, 0, &[(1e-3, 2e-3)]);
        r.nodes[0].nets.iter_mut().for_each(|n| n.settled_at = None);
        assert_eq!(judge(&d, &[r]).broken, [(2, f64::INFINITY)]);
    }

    /// Runs are stopped for what no later moment makes good, and for nothing else.
    #[test]
    fn lost_for_good() {
        let d = device();
        // Too much on average so far, and too dim so far: both may still change.
        let mut early = ran(&d, 1, &[(12e-3, 0.5e-3)]);
        early.checks[0].at = None;
        early.nodes[0].nets.iter_mut().for_each(|n| n.settled_at = None);
        assert_eq!(lost(&d, &[], Some(&early)), None);
        // At the end of a scenario they do not.
        let v = lost(&d, std::slice::from_ref(&early), None).unwrap();
        assert_eq!(v.broken.iter().map(|(line, _)| *line).collect::<Vec<_>>(), [1, 2, 3]);
        assert!(v.cut);
        // A peak stays, and so does what a check has decided.
        early.nodes[0].parts[d.part_by_path("d").unwrap()].peak_amps = 6e-3;
        assert_eq!(lost(&d, &[], Some(&early)).unwrap().broken.len(), 1);
        let mut missed = ran(&d, 1, &[(1e-3, 2e-3)]);
        assert_eq!(lost(&d, &[], Some(&missed)), None);
        (missed.checks[0].passed, missed.checks[0].measured) = (false, "4.2V..5V".into());
        let v = lost(&d, &[], Some(&missed)).unwrap();
        assert_eq!((v.findings.len(), v.pledged[1], v.dark), (1, Some((4.2, 5.0)), false));
    }

    #[test]
    fn what_checks_measured() {
        assert_eq!(numbers("3.2V..3.4V"), Some((3.2, 3.4)));
        assert_eq!(numbers("2.7kHz"), Some((2700.0, 2700.0)));
        assert_eq!(numbers("12..14 pixels by 1s"), Some((12.0, 14.0)));
        assert_eq!(numbers("210 pixels"), Some((210.0, 210.0)));
        assert_eq!(numbers("not reached"), None);
    }

    #[test]
    fn beyond_is_a_share_of_the_limit() {
        let r = Range::new(1e-3, 5e-3);
        let close = |v: f64, share: f64| assert!((beyond(&r, v) - share).abs() < 1e-12, "{v}: {}", beyond(&r, v));
        for (v, share) in [(1e-3, 0.0), (5e-3, 0.0), (6e-3, 0.2), (0.5e-3, 0.5), (4e-3, -0.2), (1.1e-3, -0.1)] {
            close(v, share);
        }
        assert_eq!(beyond(&Range::new(f64::NEG_INFINITY, 0.1), f64::INFINITY), f64::INFINITY);
        assert_eq!(beyond(&Range::new(1e-3, f64::INFINITY), 0.0), 1.0);
        assert_eq!(beyond(&Range::new(f64::NEG_INFINITY, f64::INFINITY), 0.0), f64::NEG_INFINITY);
    }
}
