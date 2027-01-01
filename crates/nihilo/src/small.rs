//! `nihilo small`

use crate::package::sha256;
use crate::stages::{Sound, building, built, by_name, played, running, torn_left_out};
use crate::{Context, Done, Outcome};
use nihilo_ir::{Design, Diag, Diags, Fidelity, Scenario, SimReport, Unit, format_si};
use nihilo_native::build::Image;
use nihilo_native::small::{self, Numbers, Quiet, Range, Runs};
use nihilo_native::{RunOptions, Session, SessionOptions, broken_promises, build_firmware, final_word, findings};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::PathBuf;

/// Times the clock. A comparison plays all scenarios some six times over, in full and in the small form; below this the wait is that of many
/// minutes, for a form with which the page cannot keep up with the clock on a processor half as fast that also draws.
const WORTH_IT: f64 = 5.0;

/// What a usual processor does in a second: work on circuits as `nh_circuit_work` counts it, and instructions of controllers. Measured on
/// 29 December 2026 with the small forms of 38 scenarios of the examples: the pace that follows is off by a factor of 1.7 in the mean.
const WORK_PER_SECOND: f64 = 1e7;
const INSTRUCTIONS_PER_SECOND: f64 = 2e8;

/// Runs without noise: in full and in the small form at each moment, those in full that measure, and the first in full with fine tolerances.
type Hushed = (Vec<(SimReport, SimReport)>, Vec<SimReport>, Option<SimReport>);

#[derive(Clone, Debug, Default, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Small {
    /// Scenarios to play; all of them when none is named
    #[serde(default)]
    scenarios: Vec<String>,
    /// Play them in the small form alone, which takes a fraction of the time. A scenario in which the board leaves what
    /// the form has been tried with is played in full instead, and that is told
    #[arg(long)]
    #[serde(default)]
    play: bool,
}

/// What stands in build/small/form.json: for which program the small form is, and with what it has been tried.
#[derive(serde::Serialize, serde::Deserialize)]
struct Form {
    image: String,
    /// In which it was the same as in full,
    same: Vec<String>,
    /// and in which it was not.
    differs: Vec<String>,
    range: Option<Range>,
    /// From what the others follow, by the name of the scenario. What an older version wrote has none, and nothing is known.
    #[serde(default)]
    each: BTreeMap<String, Compared>,
}

/// What a comparison in one scenario has shown.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Compared {
    /// The sum of what the scenario says: under the same name it may say something else by now.
    says: String,
    /// Where the small form has been, if it was the same as in full.
    range: Option<Range>,
}

/// The sum of what a scenario says, wherever it stands.
fn sum(sc: &Scenario) -> String {
    fn without_places(v: &mut Value) {
        match v {
            Value::Object(all) => {
                all.retain(|name, _| name != "origin" && name != "span");
                all.values_mut().for_each(without_places);
            }
            Value::Array(all) => all.iter_mut().for_each(without_places),
            _ => {}
        }
    }
    let mut v = json!(sc);
    without_places(&mut v);
    sha256(v.to_string().as_bytes())
}

impl Form {
    fn new(image: String, each: BTreeMap<String, Compared>) -> Form {
        let names = |same: bool| each.iter().filter(|(_, c)| c.range.is_some() == same).map(|(name, _)| name.clone()).collect();
        let range = each.values().filter_map(|c| c.range.clone()).reduce(Range::and);
        Form { image, same: names(true), differs: names(false), range, each }
    }

    fn file(s: &Sound) -> PathBuf {
        s.project.build_dir().join("small").join("form.json")
    }

    fn write(&self, s: &Sound) -> Result<(), Diag> {
        let file = Form::file(s);
        let text = serde_json::to_string_pretty(self).expect("names and numbers");
        let done =
            std::fs::create_dir_all(file.parent().expect("it lies in a directory")).and_then(|()| std::fs::write(&file, text + "\n"));
        done.map_err(|e| Diag::error("T001", format!("cannot write {}: {e}", file.display())))
    }

    /// What is there already for the same program still holds, but not for the scenarios that were played now.
    fn with_those_before(self, s: &Sound) -> Form {
        let Some(before) = Form::read(s).filter(|f| f.image == self.image) else { return self };
        Form::new(self.image, before.each.into_iter().chain(self.each).collect())
    }

    /// Without the scenarios that are gone or say something else by now: what is known does not hang on what was played once.
    fn read(s: &Sound) -> Option<Form> {
        let Form { image, each, .. } = serde_json::from_str(&std::fs::read_to_string(Form::file(s)).ok()?).ok()?;
        let holds = |name: &String, c: &Compared| s.design.scenarios.iter().any(|sc| sc.name == *name && sum(sc) == c.says);
        Some(Form::new(image, each.into_iter().filter(|(name, c)| holds(name, c)).collect()))
    }

    /// The range of the form of this very program, if it may be used.
    fn range(s: &Sound, image: &Image) -> Result<Range, Diag> {
        let not = |why: String| Diag::error("S044", why).help("play it in both forms first: `nihilo small`");
        let Some(form) = Form::read(s) else {
            return Err(not("nobody has compared the small form of this device with the device".into()));
        };
        if form.image != image.hash {
            return Err(not("the device, its firmware, a package or this program has changed since its small form was compared".into()));
        }
        match form.range {
            Some(range) if form.differs.is_empty() => Ok(range),
            _ if form.differs.is_empty() => {
                Err(not("nobody has compared the small form of this device in any of its scenarios as they are now".into()))
            }
            _ => Err(not(format!("the small form of this device is not the same as the device in {}", form.differs.join(", ")))),
        }
    }
}

/// What a comparison with the device in full has shown about its small form.
#[derive(Default)]
pub struct Tried {
    /// None: in no scenario it was the same, or there is none.
    pub range: Option<Range>,
    /// Scenarios in which it was not the same.
    pub differs: Vec<String>,
    /// Those that nobody has compared, for they are too long to wait for, see [`too_long`].
    pub open: Vec<String>,
}

/// A page is waited for: longer scenarios are played in it, not for it. Seconds of the device.
pub const LONGEST_S: f64 = 60.0;

/// Whether a page is made without having played this scenario.
pub fn too_long(sc: &Scenario) -> bool {
    sc.duration > LONGEST_S
}

/// What to tell of the scenarios that a page is made without.
pub fn left_out(d: &Design) -> Option<Diag> {
    let long: Vec<&Scenario> = d.stories().filter(|sc| too_long(sc)).collect();
    if long.is_empty() {
        return None;
    }
    let all: Vec<String> = long.iter().map(|sc| format!("`{}` ({} s)", sc.name, sc.duration)).collect();
    let last = if long.len() == 1 { "lasts" } else { "last" };
    let text =
        format!("{} {last} longer than {LONGEST_S} s: not played for the page, which plays it live when it is chosen", all.join(", "));
    Some(Diag::note("S050", text).help("`nihilo sim` and `nihilo fab` play all scenarios to their end and judge them"))
}

fn compared(f: &Form, sc: &Scenario) -> bool {
    f.same.contains(&sc.name) || f.differs.contains(&sc.name)
}

/// What is known about the small form of this very program without a wait. The second says whether that is all there is to know, but for
/// what is [`too_long`].
pub fn known(s: &Sound, image: &Image) -> (Tried, bool) {
    let all = &s.design.scenarios;
    let whole = |f: &Form| f.image == image.hash && all.iter().all(|sc| too_long(sc) || compared(f, sc));
    let form = Form::read(s).filter(whole);
    let done = form.is_some() || all.iter().all(too_long);
    let open = all.iter().filter(|sc| !form.as_ref().is_some_and(|f| compared(f, sc))).map(|sc| sc.name.clone()).collect();
    let (range, differs) = form.map(|f| (f.range, f.differs)).unwrap_or_default();
    (Tried { range, differs, open }, done)
}

/// What stands in build/small/pace.json.
#[derive(serde::Serialize, serde::Deserialize)]
struct Pace {
    image: String,
    times: f64,
}

/// About how many times the clock the small form reaches in the first scenario that is not [`too_long`]. Counted, not timed: two computers
/// make the same page.
fn pace(s: &Sound, image: &Image) -> Result<Option<f64>, Diag> {
    /// Seconds of the device to look at, for what is slow often begins only after the start, and those of a processor to spend.
    const LOOK: f64 = 3.0;
    const SPEND: f64 = 2.0;
    let file = s.project.build_dir().join("small").join("pace.json");
    let before = std::fs::read_to_string(&file).ok().and_then(|text| serde_json::from_str::<Pace>(&text).ok());
    if let Some(p) = before.filter(|p| p.image == image.hash) {
        return Ok(Some(p.times));
    }
    let d = &s.design;
    let Some(sc) = d.scenarios.iter().find(|sc| !too_long(sc)) else { return Ok(None) };
    let how = SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain };
    let mut session = Session::start(image, d, &how)?;
    session.begin(d, sc, &RunOptions::default())?;
    let (start, end) = (session.now(), sc.duration.min(LOOK));
    let (mut at, mut spent) = (0.0, 0.0);
    while at < end && spent < SPEND {
        at = (at + 0.1).min(end);
        session.run_until(start + at)?;
        let instructions: u64 = session.report()?.iter().flat_map(|n| &n.firmware).map(|f| f.instructions).sum();
        spent = session.worked()?.0 / WORK_PER_SECOND + instructions as f64 / INSTRUCTIONS_PER_SECOND;
    }
    let times = at / spent.max(1e-9);
    let text = serde_json::to_string_pretty(&Pace { image: image.hash.clone(), times }).expect("a name and a number");
    std::fs::create_dir_all(file.parent().expect("it lies in a directory"))
        .and_then(|()| std::fs::write(&file, text + "\n"))
        .map_err(|e| Diag::error("T001", format!("cannot write {}: {e}", file.display())))?;
    Ok(Some(times))
}

/// Why a page is made without a comparison, if its small form is too slow for one.
pub fn hardly_worth_it(s: &Sound, image: &Image) -> Result<Option<Diag>, Diag> {
    Ok(pace(s, image)?.filter(|times| *times < WORTH_IT).map(|times| {
        let text = format!(
            "the simplified circuit of the page has not been compared with the full one: it reaches about {times:.1} times the clock, and below \
             {WORTH_IT} the comparison takes too long to wait for"
        );
        Diag::note("S054", text).help("`nihilo small` compares them, and the next page uses what it finds; until then the page says that nobody has")
    }))
}

/// The same after what nobody has compared yet was compared.
pub fn tried(s: &Sound, image: &Image, ctx: &mut Context) -> Result<Tried, Diags> {
    if let (tried, true) = known(s, image) {
        return Ok(tried);
    }
    ctx.watch().say("holding the small form against the device in full, once for this program");
    let short = s.design.scenarios.iter().filter(|sc| !too_long(sc)).map(|sc| sc.name.clone()).collect();
    Small { scenarios: short, play: false }.run(ctx)?;
    Ok(known(s, image).0)
}

impl Small {
    /// Only the small form, and in full what leaves its range.
    fn play(s: Sound, small: &Image, names: &[String], ctx: &mut Context) -> Done {
        let d = &s.design;
        let scenarios: Vec<&Scenario> = d.scenarios.iter().filter(|sc| names.contains(&sc.name)).collect();
        let range = Form::range(&s, small)?;
        let mut found = Diags::default();
        let o = RunOptions { within: range.within(d), ..RunOptions::default() };
        let mut runs = played(&s, small, &scenarios, Fidelity::Fast, &o, &mut found, &mut ctx.watch()).runs;
        let of = |r: &SimReport| scenarios.iter().copied().find(|sc| sc.name == r.scenario);
        let left: Vec<(usize, &Scenario, String)> = (0..runs.len())
            .filter_map(|i| {
                let sc = of(&runs[i])?;
                let (at, words) = range.left(d, sc, &runs[i])?;
                Some((i, sc, format!("at {}: {words}", format_si(at, Unit::Second))))
            })
            .collect();
        found.extend(broken_promises(
            d,
            &runs.iter().enumerate().filter(|(i, _)| left.iter().all(|l| l.0 != *i)).map(|(_, r)| r.clone()).collect::<Vec<_>>(),
        ));
        if !left.is_empty() {
            let (_, full) = built(&s, &mut found, &mut ctx.watch())?;
            let open: Vec<&Scenario> = left.iter().map(|(_, sc, _)| *sc).collect();
            let whole = played(&s, &full, &open, Fidelity::Fast, &RunOptions::default(), &mut found, &mut ctx.watch()).runs;
            found.extend(findings(d, &whole));
            for (i, sc, words) in &left {
                let why = format!("`{}` leaves what the small form has been tried with, {words}", sc.name);
                found.push(Diag::note("S045", why).help("it was played in full instead, and what is said of it is what the full run says"));
                // Without it nothing may be said of the scenario.
                match whole.iter().find(|r| r.scenario == sc.name) {
                    Some(r) => runs[*i] = r.clone(),
                    None => runs[*i].scenario.clear(),
                }
            }
            runs.retain(|r| !r.scenario.is_empty());
        }
        let mut text = String::new();
        for r in &runs {
            let form = if left.iter().any(|(_, sc, _)| sc.name == r.scenario) { "in full" } else { "small" };
            let verdict = if r.passed { "passed" } else { "FAILED" };
            let pace = r.seconds / r.host_seconds.max(1e-9);
            let _ = writeln!(text, "{:12} {verdict}   {form}, {pace:.1} times real time", r.scenario);
            for c in &r.checks {
                let _ = writeln!(text, "  {}  {}  {}", if c.passed { "ok  " } else { "FAIL" }, c.text, c.measured);
            }
        }
        let all: Vec<_> = runs
            .iter()
            .map(|r| {
                let left = left.iter().find(|(_, sc, _)| sc.name == r.scenario).map(|l| &l.2);
                json!({ "scenario": r.scenario, "passed": r.passed, "checks": r.checks, "left": left })
            })
            .collect();
        Ok(Outcome { text, result: json!({ "scenarios": all }), ..s.outcome(found) })
    }

    pub fn run(&self, ctx: &mut Context) -> Done {
        let s = match running(ctx)? {
            Ok(s) => s,
            Err(outcome) => return Ok(outcome),
        };
        let d = &s.design;
        let there: Vec<&str> = d.scenarios.iter().map(|s| s.name.as_str()).collect();
        if there.is_empty() {
            let help = "write a `scenario`: what happens, and what has to be true; `nihilo explain language` shows how";
            return Err(Diag::error("E040", "the device has no scenario, so nothing tells whether its small form is right")
                .help(help)
                .into());
        }
        let chosen = if self.scenarios.is_empty() { (0..there.len()).collect() } else { by_name("scenario", &self.scenarios, &there)? };
        let scenarios: Vec<&Scenario> = chosen.iter().map(|&i| &d.scenarios[i]).collect();
        let mut found: Diags = torn_left_out(d).map(Diags::from).unwrap_or_default();
        let small = building("making the small form", &mut ctx.watch(), || small::build(&s.project, d, &build_firmware(&s.project, d)?))?;
        if self.play {
            let names: Vec<String> = scenarios.iter().map(|sc| sc.name.clone()).collect();
            return Small::play(s, &small, &names, ctx);
        }
        let (form, form_image) = (small.hash.clone(), small);
        let (_, full) = built(&s, &mut found, &mut ctx.watch())?;
        let options = |beside| RunOptions { frames_every: Some(small::LOOK), readings: true, beside, ..RunOptions::default() };
        // First, for it says whether the wait for the rest is worth it.
        let small = played(&s, &form_image, &scenarios, Fidelity::Fast, &options(0), &mut found, &mut ctx.watch()).runs;
        let (seconds, host): (f64, f64) = small.iter().fold((0.0, 1e-9), |(a, b), r| (a + r.seconds, b + r.host_seconds));
        let pace = seconds / host;
        ctx.watch().say(format!(
            "the small form of this board plays at about {} times the clock{}",
            if pace < 10.0 { format!("{pace:.1}") } else { format!("{pace:.0}") },
            if pace < WORTH_IT { ": that is hardly worth it, and the comparison with the device in full takes long" } else { "" }
        ));
        let mut play = |image, which: &[&Scenario], how, beside| {
            let o = options(beside);
            played(&s, image, which, how, &o, &mut found, &mut ctx.watch()).runs
        };
        let bridged = small::bridged(d);
        let whole = play(&full, &scenarios, Fidelity::Fast, 0);
        let of = |runs: &[SimReport], sc: &Scenario| runs.iter().find(|r| r.scenario == sc.name).cloned();
        // More full runs are asked only where the small form is not the same as this one.
        let open = |sc: &&Scenario, fine: &[SimReport], later: &[(SimReport, SimReport)], later_fine: &[SimReport]| {
            let (Some(a), Some(b)) = (of(&whole, sc), of(&small, sc)) else { return false };
            let later: Vec<_> = later.iter().filter(|(full, _)| full.scenario == sc.name).cloned().collect();
            let later_fine: Vec<_> = later_fine.iter().filter(|r| r.scenario == sc.name).cloned().collect();
            let fine = of(fine, sc);
            let runs = Runs { full: &a, small: &b, fine: fine.as_ref(), later: &later, later_fine: &later_fine, beside: &[], quiet: None };
            // The numbers of a board with a bridge are compared further down.
            !if bridged { small::words(d, &runs) } else { small::judged(d, &runs) }.wrong.is_empty()
        };
        let doubtful: Vec<&Scenario> = scenarios.iter().copied().filter(|sc| open(sc, &[], &[], &[])).collect();
        let fine = if doubtful.is_empty() { Vec::new() } else { play(&full, &doubtful, final_word(d), 0) };
        let later: Vec<Vec<Scenario>> = doubtful.iter().filter(|sc| open(sc, &fine, &[], &[])).map(|sc| small::later(sc)).collect();
        let mut moved: Vec<(SimReport, SimReport)> = Vec::new();
        for i in 0..later.iter().map(Vec::len).max().unwrap_or(0) {
            let which: Vec<&Scenario> = later.iter().filter_map(|all| all.get(i)).collect();
            let (a, b) = (play(&full, &which, Fidelity::Fast, 0), play(&form_image, &which, Fidelity::Fast, 0));
            moved.extend(which.iter().filter_map(|sc| of(&a, sc).zip(of(&b, sc))));
        }
        // The coarse runs may be off at one of these moments as well.
        let unlike: BTreeSet<&str> =
            scenarios.iter().filter(|sc| !bridged && open(sc, &fine, &moved, &[])).map(|sc| sc.name.as_str()).collect();
        let mut moved_fine: Vec<SimReport> = Vec::new();
        for i in 0..later.iter().map(Vec::len).max().unwrap_or(0) {
            let which: Vec<&Scenario> = later.iter().filter_map(|all| all.get(i)).filter(|sc| unlike.contains(sc.name.as_str())).collect();
            if !which.is_empty() {
                moved_fine.extend(play(&full, &which, final_word(d), 0));
            }
        }
        // By scenario the runs without noise, and those that measure.
        let mut quiet: Vec<Hushed> = scenarios.iter().map(|_| Default::default()).collect();
        if bridged {
            let hushed: Vec<Scenario> = scenarios.iter().map(|sc| small::quiet(d, sc)).collect();
            let mut pairs = |which: &[(usize, Scenario)], quiet: &mut Vec<Hushed>| {
                let all: Vec<&Scenario> = which.iter().map(|(_, sc)| sc).collect();
                let (a, b) = (play(&full, &all, Fidelity::Fast, 0), play(&form_image, &all, Fidelity::Fast, 0));
                for (i, sc) in which {
                    quiet[*i].0.extend(of(&a, sc).zip(of(&b, sc)));
                }
            };
            pairs(&hushed.iter().cloned().enumerate().collect::<Vec<_>>(), &mut quiet);
            let same = |(runs, measure, fine): &Hushed| small::numbers(d, &Quiet { runs, measure, fine: fine.as_ref() }).wrong.is_empty();
            let open: Vec<usize> = (0..scenarios.len()).filter(|i| !same(&quiet[*i])).collect();
            let later: Vec<(usize, Vec<Scenario>)> = open.iter().map(|&i| (i, small::later(&hushed[i]))).collect();
            for k in 0..later.iter().map(|(_, all)| all.len()).max().unwrap_or(0) {
                let which: Vec<(usize, Scenario)> = later.iter().filter_map(|(i, all)| Some((*i, all.get(k)?.clone()))).collect();
                pairs(&which, &mut quiet);
            }
            if !open.is_empty() {
                let runs = play(&full, &open.iter().map(|&i| &hushed[i]).collect::<Vec<_>>(), final_word(d), 0);
                open.iter().for_each(|&i| quiet[i].2 = of(&runs, &hushed[i]));
            }
            let measuring: Vec<(usize, Vec<Scenario>)> = open.iter().map(|&i| (i, small::measuring(&hushed[i]))).collect();
            for k in 0..measuring.iter().map(|(_, all)| all.len()).max().unwrap_or(0) {
                let which: Vec<(usize, &Scenario)> = measuring.iter().filter_map(|(i, all)| Some((*i, all.get(k)?))).collect();
                let runs = play(&full, &which.iter().map(|(_, sc)| *sc).collect::<Vec<_>>(), Fidelity::Fast, 0);
                which.iter().for_each(|(i, sc)| quiet[*i].1.extend(of(&runs, sc)));
            }
        }
        let still: Vec<&Scenario> = doubtful.iter().copied().filter(|sc| !bridged && open(sc, &fine, &moved, &moved_fine)).collect();
        let beside: Vec<SimReport> = if still.is_empty() {
            Vec::new()
        } else {
            [1, -1].into_iter().flat_map(|by| play(&full, &still, Fidelity::Fast, by)).collect()
        };
        let mut text = String::new();
        let mut all = Vec::new();
        let mut right = BTreeSet::new();
        for (sc, (runs, measure, hushed)) in scenarios.iter().zip(&quiet) {
            let (Some(a), Some(b)) = (of(&whole, sc), of(&small, sc)) else { continue };
            let later: Vec<_> = moved.iter().filter(|(full, _)| full.scenario == sc.name).cloned().collect();
            let later_fine: Vec<_> = moved_fine.iter().filter(|r| r.scenario == sc.name).cloned().collect();
            let beside: Vec<_> = beside.iter().filter(|r| r.scenario == sc.name).cloned().collect();
            let quiet = bridged.then_some(Quiet { runs, measure, fine: hushed.as_ref() });
            let apart = small::judged(
                d,
                &Runs { full: &a, small: &b, fine: of(&fine, sc).as_ref(), later: &later, later_fine: &later_fine, beside: &beside, quiet },
            );
            let pace = |r: &SimReport| r.seconds / r.host_seconds.max(1e-9);
            let verdict = if apart.wrong.is_empty() { "same" } else { "DIFFERS" };
            let _ = writeln!(
                text,
                "{:12} {verdict}   {:.1} times real time instead of {:.1}; at most {:.1} us apart; supply {:.4} A, in full {:.4} A",
                sc.name,
                pace(&b),
                pace(&a),
                apart.late * 1e6,
                apart.small_amps,
                apart.amps
            );
            let numbers = |what: &str, small: &Numbers, full: Option<&Numbers>| {
                let full = full.map_or(String::new(), |f| format!("; among the full runs {} by {:.3}", f.different, f.most));
                format!("  {what}: {} of {} differ, by {:.3} at most{full}\n", small.different, small.all, small.most)
            };
            if apart.readings.different > 0 {
                text += &numbers("steps of converters", &apart.readings, apart.readings_in_full.as_ref());
            }
            if apart.figures.different > 0 {
                text += &numbers("numbers in texts", &apart.figures, apart.figures_in_full.as_ref());
            }
            if let Some(m) = &apart.measured {
                for (what, [small, full]) in [("readings", m.readings), ("numbers in texts", m.figures)] {
                    let _ = writeln!(
                        text,
                        "  behind the first pulse {} of {} {what} lie beyond the full runs, by {:.0} steps at most; of other full runs {} of {}, by {:.0}",
                        small.beyond, small.all, small.farthest, full.beyond, full.all, full.farthest
                    );
                }
                let _ = writeln!(
                    text,
                    "  of {} averages of a pin over 10 ms there {} differ too much, the worst by {:.1} steps where {:.1} are allowed",
                    m.means.all, m.means.beyond, m.means.farthest, m.means.allowed
                );
            }
            if apart.by_a_step {
                text += "  its numbers in texts are those of the device only as far as one step of a converter moves them in full\n";
            }
            for promise in &apart.unsure {
                let _ = writeln!(
                    text,
                    "  the full run itself is not sure of `{promise}`: it hangs on the microsecond at which something happens"
                );
            }
            for w in &apart.wrong {
                let _ = writeln!(text, "  {w}");
                found.push(Diag::error("S043", format!("scenario `{}`: {w}", sc.name)));
            }
            if apart.wrong.is_empty() {
                right.insert(sc.name.clone());
            }
            all.push(json!({ "apart": apart, "pace": pace(&b), "pace_in_full": pace(&a) }));
        }
        let compared = |sc: &&Scenario| {
            let range = of(&small, sc).filter(|_| right.contains(&sc.name)).map(|r| Range::of_run(d, sc, &r));
            (sc.name.clone(), Compared { says: sum(sc), range })
        };
        let form = Form::new(form, scenarios.iter().map(compared).collect()).with_those_before(&s);
        form.write(&s)?;
        let by_a_step = all.iter().filter(|a| a["apart"]["by_a_step"] == true).count();
        if by_a_step > 0 {
            let _ =
                writeln!(text, "{by_a_step} of {} are the same only because a step of a converter may move a printed number", all.len());
        }
        if let (true, Some(range)) = (form.differs.is_empty(), &form.range) {
            text += &range.words();
        }
        Ok(Outcome { text, result: json!({ "scenarios": all, "form": form }), ..s.outcome(found) })
    }
}
