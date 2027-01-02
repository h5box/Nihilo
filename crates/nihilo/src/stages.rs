//! What many commands begin with: a device without errors.

#[cfg(test)]
mod boards;
mod judged;
mod laid;

use crate::check::{checked, save_lock};
use crate::package::{Source, sha256, source_state};
use crate::solids::{self, Made};
use crate::{Context, Outcome, pieces};
pub use judged::{checked_board, felt};
pub use laid::{keep_board, laid_before, laid_out, laid_out_early, said_of_the_file};
use nihilo_fab::Shown;
use nihilo_ir::assembly::AssemblySpec;
use nihilo_ir::*;
use nihilo_lab::faults::{self, FaultsOptions, FaultsReport};
use nihilo_lab::kept::order::{self, Order};
use nihilo_lab::kept::{self, Keep, Kept};
use nihilo_lab::plan::good::Starts;
use nihilo_lab::{RedteamOptions, Watch, coverage_kept, play, redteam_kept, shelf, test_plan_kept, text_of_jig};
use nihilo_lang::{BOARD_FILE, COPPER_FILE, Project, closest};
use nihilo_native::session::{Tally, tally};
use nihilo_native::{Firmware, Image, Overload, RunOptions, Window, build_firmware, build_with, cc, final_word, name_places, windows};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// How many results of each kind did not have to be found again, and of how many.
#[derive(Default)]
pub struct Taken(Mutex<BTreeMap<&'static str, (usize, usize)>>);

impl Taken {
    pub fn add(&self, what: &'static str, (known, of): (usize, usize)) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let sum = all.entry(what).or_default();
        *sum = (sum.0 + known, sum.1 + of);
    }

    /// `taken over from earlier runs: 3 of 8 scenarios, 12 of 40 attacks`, a line, or nothing.
    pub fn told(&self) -> String {
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut some: Vec<String> =
            all.iter().filter(|(_, (known, _))| *known > 0).map(|(what, (known, of))| format!("{known} of {of} {what}")).collect();
        // Of a whole number of commands in one program, such as those of an agent, the sum.
        let Tally { asked, known, started } = tally();
        if known > 0 {
            some.push(format!("{known} of {asked} answers of simulations ({started} had to start)"));
        }
        if some.is_empty() { String::new() } else { format!("taken over from earlier runs: {}\n", some.join(", ")) }
    }
}

/// A cache of so many megabytes is worth a line.
const LARGE_MB: u64 = 100;

/// What the commands on this device leave on the disk, a line, or nothing where it is little.
pub fn left_behind(p: &Project) -> String {
    let (root, bytes) = kept::holds(&p.build_dir());
    let (mb, most) = (bytes >> 20, kept::room().map_or(0, |bytes| bytes >> 20));
    if mb < LARGE_MB {
        return String::new();
    }
    let whose = if std::env::var_os("NIHILO_CACHE").is_some() { root.display().to_string() } else { "build/cache".into() };
    format!(
        "{whose} holds {mb} MB, so that the next run is short, and may be deleted: results take up to {most} MB (NIHILO_CACHE_MB), what was compiled goes 30 days after its last use\n"
    )
}

/// A device that `check` has nothing against.
pub struct Sound {
    pub project: Project,
    pub design: Design,
    pub solids: Vec<Made>,
    pub assemblies: Vec<AssemblySpec>,
    /// Warnings.
    pub diags: Diags,
    /// What earlier commands had found out already.
    pub taken: Taken,
    sources: BTreeMap<String, String>,
}

/// Compiles, checks and brings the lock file up to date. The inner `Err` is what
/// a command answers when the device has errors.
pub fn sound(ctx: &Context) -> Result<Result<Sound, Outcome>, Diags> {
    looked_at(ctx, false)
}

/// The same for whoever only wants to see the circuit run: what is wrong with a printed part does not touch that. It is
/// told all the same, and stops the package.
pub fn running(ctx: &Context) -> Result<Result<Sound, Outcome>, Diags> {
    looked_at(ctx, true)
}

fn looked_at(ctx: &Context, circuit_only: bool) -> Result<Result<Sound, Outcome>, Diags> {
    kept::room()?;
    nihilo_native::session::keeping(PathBuf::new())?;
    let mut project = ctx.project()?;
    let (compiled, found) = checked(&project);
    let (mut diags, sources) = (compiled.diags, compiled.sources);
    diags.extend(found);
    let (solids, mut wrong) = solids::made(&compiled.solids, &project);
    wrong.extend(solids::gears(&compiled.gears, &compiled.solids).2);
    let (_, apart) = pieces::assembled(&compiled.assemblies, &solids, compiled.design.as_ref(), None);
    wrong.extend(apart);
    if circuit_only {
        for x in wrong.0.iter_mut().filter(|x| x.is_error()) {
            let help = x.help.take().map_or_else(String::new, |h| h + "; ");
            x.help = Some(help + "the circuit runs without it, `nihilo fab` does not");
            x.severity = Severity::Warning;
        }
    }
    diags.extend(wrong);
    // Notes are for `check`.
    diags.0.retain(|x| x.severity > Severity::Note);
    let design = match compiled.design {
        Some(d) if !diags.has_errors() => d,
        _ => return Ok(Err(Outcome { diags, sources, text: "nothing is built from a device with errors\n".into(), ..Outcome::default() })),
    };
    if project.lock != compiled.lock {
        project.lock = compiled.lock;
        save_lock(&project)?;
    }
    Ok(Ok(Sound { project, design, solids, assemblies: compiled.assemblies, diags, taken: Taken::default(), sources }))
}

impl Sound {
    /// `check` can only say what would happen if all that the device may take went through a
    /// regulator. Once every scenario has passed it is known what does, and with a board how
    /// warm that makes it.
    pub fn answered(&mut self, runs: &[SimReport], on_board: bool) {
        if runs.is_empty() || runs.len() < self.design.stories().count() || runs.iter().any(|r| !r.passed) {
            return;
        }
        let answered = |x: &Diag| x.code == "C024" || (on_board && x.code == "C025");
        self.diags.0.retain(|x| x.severity > Severity::Warning || !answered(x));
    }

    /// The warnings of `check`, and what was found later.
    pub fn remarks(&self, found: &Diags) -> Diags {
        let mut all = self.diags.clone();
        all.extend(found.clone());
        all
    }

    /// Everything found, with the lines of source it points to.
    pub fn outcome(self, found: Diags) -> Outcome {
        let Sound { project, mut diags, mut sources, .. } = self;
        diags.extend(found);
        for file in diags.0.iter().filter_map(|d| d.span.as_ref()).map(|s| &s.file) {
            if !sources.contains_key(file)
                && let Ok(text) = std::fs::read_to_string(project.root.join(file))
            {
                sources.insert(file.clone(), text);
            }
        }
        Outcome { diags, sources, ..Outcome::default() }
    }

    /// The text of every file it was compiled from.
    pub fn sources(&self) -> &BTreeMap<String, String> {
        &self.sources
    }

    /// Files that say something else by now than what this device was compiled from.
    pub fn outdated<'a>(&self, now: &'a Source) -> Vec<&'a str> {
        // The compiler names the files of a package without the directory `packages`.
        let read = |file: &str| self.sources.get(file.strip_prefix("packages/").unwrap_or(file));
        let differs = |file: &str, hash: &str| read(file).is_some_and(|text| sha256(text.as_bytes()) != hash);
        now.iter().filter(|(file, hash)| differs(file, hash)).map(|(file, _)| file.as_str()).collect()
    }
}

/// Firmware and simulator. What the compiler warns of goes to `found`.
pub fn built(s: &Sound, found: &mut Diags, w: &mut Watch) -> Result<(Vec<Firmware>, Image), Diags> {
    let (firmware, image) = building("building the simulator", w, || {
        let firmware = build_firmware(&s.project, &s.design)?;
        let image = build_with(&s.project, &s.design, &firmware);
        Ok((firmware, image))
    })?;
    for f in &firmware {
        found.extend(f.warnings.clone());
    }
    Ok((firmware, image?))
}

/// Something that clang works on for a while the first time.
pub fn building<R: Send>(what: &str, w: &mut Watch, f: impl Fn() -> Result<R, Diags> + Sync) -> Result<R, Diags> {
    let before = cc::finished();
    let far = || match cc::finished() - before {
        0 => String::new(),
        1 => ", 1 file compiled".into(),
        n => format!(", {n} files compiled"),
    };
    w.during(what, f, far)?
}

/// What scenarios showed, and which of them did not have to run again.
pub struct Played {
    pub runs: Vec<SimReport>,
    pub kept: Vec<String>,
}

/// Plays scenarios side by side, unless nothing they depend on has changed since they were
/// played. A simulation that breaks down does not take away what the others have shown.
pub fn played(
    s: &Sound,
    image: &Image,
    scenarios: &[&Scenario],
    fidelity: Fidelity,
    o: &RunOptions,
    found: &mut Diags,
    w: &mut Watch,
) -> Played {
    if scenarios.iter().all(|sc| sc.cuts.is_empty()) {
        return played_on(s, &s.design, image, scenarios, fidelity, o, found, w);
    }
    let (whole, torn): (Vec<&Scenario>, Vec<&Scenario>) = scenarios.iter().partition(|sc| sc.cuts.is_empty());
    let mut all = played_on(s, &s.design, image, &whole, fidelity, o, found, w);
    let d = s.design.torn_apart().expect("a scenario cuts a pin");
    let made = building("building the simulator with pins that come off", w, || {
        build_with(&s.project, &d, &build_firmware(&s.project, &s.design)?)
    });
    match made {
        Ok(image) => {
            let torn: Vec<&Scenario> = torn.iter().filter_map(|sc| d.scenarios.iter().find(|x| x.name == sc.name)).collect();
            let mut more = played_on(s, &d, &image, &torn, fidelity, o, found, w);
            more.runs.iter_mut().for_each(|r| r.without_what_was_added(s.design.parts.len(), s.design.nets.len()));
            all.runs.extend(more.runs);
            all.kept.extend(more.kept);
        }
        Err(why) => found.extend(why),
    }
    all
}

/// `d`: the device, or [`Design::torn_apart`] of it.
#[expect(clippy::too_many_arguments)]
fn played_on(
    s: &Sound,
    d: &Design,
    image: &Image,
    scenarios: &[&Scenario],
    fidelity: Fidelity,
    o: &RunOptions,
    found: &mut Diags,
    w: &mut Watch,
) -> Played {
    let store = Kept::new(&s.project, "runs");
    let name = |sc: &&Scenario| kept::name(&[&image.hash, &kept::beside_firmware(&circuit(d, sc)), &format!("{fidelity:?} {o:?}")]);
    let names: Vec<String> = scenarios.iter().map(name).collect();
    let mut all: Vec<Option<SimReport>> = names.iter().map(|n| store.get_run(n)).collect();
    let mut kept = Vec::new();
    for (sc, r) in scenarios.iter().zip(&mut all).filter_map(|(sc, r)| Some((sc, r.as_mut()?))) {
        kept.push(sc.name.clone());
        // Its lines may stand elsewhere by now.
        for c in &mut r.checks {
            c.span = sc.expects.iter().find(|e| e.text == c.text).and_then(|e| e.origin.clone());
        }
    }
    let new: Vec<usize> = (0..scenarios.len()).filter(|&i| all[i].is_none()).collect();
    s.taken.add("scenarios", (kept.len(), scenarios.len()));
    // At once: whoever is interrupted goes on there.
    let keep = |i: usize, r: &SimReport| store.put_run(&names[new[i]], r);
    let _order = Order::of(&s.project.build_dir(), &["scenarios", &d.name]);
    let fresh = if new.is_empty() {
        Vec::new()
    } else {
        match play(image, d, &new.iter().map(|&i| scenarios[i]).collect::<Vec<_>>(), fidelity, o, keep, w) {
            Ok(fresh) => fresh,
            Err(diags) => {
                found.extend(diags);
                return Played { runs: Vec::new(), kept: Vec::new() };
            }
        }
    };
    for (&i, r) in new.iter().zip(fresh) {
        match r {
            Ok(r) => {
                order::judged(&r.scenario, !r.passed, 0.0);
                all[i] = Some(r);
            }
            Err(e) => found.push(Diag { message: format!("scenario `{}`: {}", scenarios[i].name, e.message), ..e }),
        }
    }
    let mut runs: Vec<SimReport> = all.into_iter().flatten().collect();
    // Not kept with them: the same program may come from sources whose lines stand elsewhere.
    name_places(&s.project, d, "", &mut runs);
    Played { runs, kept }
}

/// What to tell of the scenarios in which a pin comes off, wherever somebody goes by all scenarios and leaves these out.
pub fn torn_left_out(d: &Design) -> Option<Diag> {
    let all: Vec<String> = d.torn.iter().map(|sc| format!("`{}`", sc.name)).collect();
    let (first, are) = (all.first()?, if all.len() == 1 { "comes" } else { "come" });
    let text = format!("a pin {are} off in {}: not played here", all.join(", ")).replace("a pin come off", "pins come off");
    Some(Diag::note("S052", text).about(first).help("`nihilo sim` and `nihilo fab` play them and judge them"))
}

/// By how much of its nominal voltage a supply may differ between pulses and their mean without a warning.
const ALIKE: f64 = 0.10;

/// What the mean of the bridges left out of these runs: the scenario that takes most from the supply is
/// looked at pulse by pulse where it matters.
pub fn means(s: &Sound, image: &Image, runs: &[SimReport], w: &mut Watch) -> Result<Diags, Diags> {
    let taken = |r: &SimReport| r.nodes.iter().map(|n| n.supply.second_amps.max(n.supply.avg_amps)).sum::<f64>();
    // The program with switches at its pins is another one.
    let whole = |r: &&SimReport| s.design.torn.iter().all(|sc| sc.name != r.scenario);
    let busiest = runs.iter().filter(whole).max_by(|a, b| taken(a).total_cmp(&taken(b)));
    let of = |r: &SimReport| s.design.scenarios.iter().find(|sc| sc.name == r.scenario);
    let Some((run, sc)) = busiest.and_then(|r| Some((r, of(r)?))) else { return Ok(Diags::default()) };
    let store = Kept::new(&s.project, "means");
    let name = kept::name(&[&image.hash, &kept::beside_firmware(&circuit(&s.design, sc))]);
    let found: Vec<Window> = match store.get(&name) {
        Some(found) => found,
        None => {
            w.say(format!("comparing the mean of the bridges with their pulses in `{}`", sc.name));
            let cancel = w.cancel;
            let stop = |_| if cancel.load(Ordering::Relaxed) { Err(Diag::error("T011", "interrupted")) } else { Ok(()) };
            let found = windows(image, &s.design, sc, &stop)?;
            store.put(&name, &found);
            found
        }
    };
    let mut out = Diags(found.iter().filter_map(|w| compared(&s.design, w)).collect());
    out.extend(burnt(&s.design, &found, run));
    Ok(out)
}

/// What pulses do to parts that their mean does not show, each once, where it was worst.
fn burnt(d: &Design, found: &[Window], run: &SimReport) -> Diags {
    let mut worst: Vec<(&Window, Overload)> = Vec::new();
    for w in found {
        for o in w.beyond(d, run) {
            match worst.iter_mut().find(|(_, x)| x.subject == o.subject && x.what == o.what) {
                Some(x) if x.1.value.abs() >= o.value.abs() => {}
                Some(x) => *x = (w, o),
                None => worst.push((w, o)),
            }
        }
    }
    let said = |(w, o): (&Window, Overload)| {
        let from = format_si(w.at, Unit::Second);
        let text = format!(
            "{} (in `{}` from {from} on, computed pulse by pulse; the mean of the pulses does not show it)",
            o.message(),
            w.scenario
        );
        Diag::error("S003", text)
            .at_opt(d.parts[o.part].origin.as_ref())
            .help(format!("`nihilo sim {} --exact` computes every pulse of the whole scenario; choose a part that bears more", w.scenario))
            .about(o.subject)
            .data(json!({ "what": o.what, "value": o.value, "limit": o.limit, "scenario": w.scenario, "at": w.at }))
    };
    Diags(worst.into_iter().map(said).collect())
}

fn compared(d: &Design, w: &Window) -> Option<Diag> {
    let (net, share) = w.worst(d)?;
    let i = w.nets.iter().position(|(n, _)| *n == net)?;
    let ([mean, pulses], [still, swing]) = (w.nets[i].1, w.swing[i]);
    let mut text = format!(
        "bridges went by the mean of their pulses; every pulse of `{}` from {} for {} gives {} at {} where the mean gives {} ({:.1} % of the nominal voltage, no other supply differs more), a swing of {} there, not {}, and {} from the supply, not {}",
        w.scenario,
        format_si(w.at, Unit::Second),
        format_si(w.seconds, Unit::Second),
        format_si(pulses, Unit::Volt),
        d.nets[net].name,
        format_si(mean, Unit::Volt),
        100.0 * share,
        format_si(swing, Unit::Volt),
        format_si(still, Unit::Volt),
        format_si(w.amps[1], Unit::Ampere),
        format_si(w.amps[0], Unit::Ampere),
    );
    let mut data = json!({ "scenario": w.scenario, "at": w.at, "seconds": w.seconds, "share": share, "volts": [mean, pulses], "swing": [still, swing], "amps": w.amps });
    if let Some((part, watts)) = w.heat {
        let part = &d.parts[part].path;
        text += &format!(
            "; the heat of `{part}` is {}, not {}, that of no other part differs more",
            format_si(watts[1], Unit::Watt),
            format_si(watts[0], Unit::Watt)
        );
        data["part"] = json!(part);
        data["watts"] = json!(watts);
    }
    let diag = if share > ALIKE {
        let help = format!("`nihilo sim {} --exact` computes every pulse of the whole scenario, which takes long", w.scenario);
        Diag::warning("S026", text).help(help)
    } else {
        Diag::note("S026", text)
    };
    Some(diag.about(&d.nets[net].name).data(data))
}

/// All that a run of one scenario reads of a design.
fn circuit(d: &Design, sc: &Scenario) -> Design {
    let d = Design { scenarios: vec![sc.clone()], limits: Limits::default(), ..d.clone() };
    kept::circuit(&d)
}

/// What the attacks did, unless they were made before.
pub fn attacked(s: &Sound, image: &Image, o: &RedteamOptions, w: &mut Watch) -> Result<RedteamReport, Diags> {
    // They see no more of the device than stands in the name of what comes of it.
    let (store, d) = (Kept::new(&s.project, "redteam"), &kept::circuit(&s.design));
    let name = kept::name(&[&image.hash, &kept::beside_firmware(d), &format!("{o:?}"), &shelf(&s.project, d)]);
    if let Some((mut r, whose)) = store.get::<(RedteamReport, Vec<Vec<Option<PartId>>>)>(&name) {
        r.attacks.iter_mut().zip(whose).for_each(|(a, whose)| kept::put_back(d, &mut a.findings, &whose));
        s.taken.add("attacks", (r.attacks.len(), r.attacks.len()));
        return Ok(r);
    }
    let each = Kept::new(&s.project, "attacks");
    let keep = Keep::new(&each, String::new());
    let order = Order::of(&s.project.build_dir(), &["attacks", &d.name]);
    let r = redteam_kept(&s.project, d, o, &keep, w)?;
    r.attacks.iter().for_each(|a| order::judged(&a.name, !a.survived(), share(&a.findings)));
    drop(order);
    s.taken.add("attacks", keep.taken());
    let whose: Vec<_> = r.attacks.iter().map(|a| kept::whose(d, &a.findings)).collect();
    store.put(&name, &(&r, whose));
    Ok(r)
}

/// What broken parts do to the device: all that `nihilo faults` has found out before, or else what comes of
/// each at its first moment. None when the device promises nothing for that.
pub fn broken(s: &Sound, w: &mut Watch) -> Result<Option<FaultsReport>, Diags> {
    let (store, d) = (Kept::new(&s.project, "faults"), &s.design);
    if d.safety.is_none() {
        return Ok(None);
    }
    if let Some(r) = faults::known(&s.project, d, &FaultsOptions::default(), &store)? {
        return Ok(Some(r));
    }
    let first = FaultsOptions { rounds: 1, ..FaultsOptions::default() };
    fallen(&s.project, d, &first, &store, w).map(Some)
}

/// [`faults::faults`], in the order that the last time tells.
pub fn fallen(p: &Project, d: &Design, o: &FaultsOptions, store: &Kept, w: &mut Watch) -> Result<FaultsReport, Diags> {
    let _order = Order::of(&p.build_dir(), &["faults", &d.name]);
    let r = faults::faults(p, d, o, store, w)?;
    for x in &r.rows {
        let near = x.seen.zip(x.limit).map_or(0.0, |(seen, limit)| (seen / limit).abs());
        let failed = x.verdict == faults::report::Verdict::Dangerous;
        std::iter::once(&x.name).chain(&x.same).for_each(|name| order::judged(name, failed, near));
    }
    Ok(r)
}

/// How near to a limit the nearest of what was found came, as a share of that; 0 if it says nothing of limits.
pub fn share(found: &[Diag]) -> f64 {
    let of = |x: &Diag| Some((x.data.get("value")?.as_f64()? / x.data.get("limit")?.as_f64()?).abs());
    found.iter().filter_map(of).filter(|share| share.is_finite()).fold(0.0, f64::max)
}

/// The state of the whole source and of its board.
fn of_source(p: &Project) -> Option<String> {
    let source = source_state(p).ok()?;
    Some(kept::name(&source.iter().flat_map(|(file, hash)| [&file[..], &hash[..]]).collect::<Vec<_>>()))
}

/// Currents by the state of the source: what flows is up to the firmware as well, and not to where the parts stand.
fn of_currents(p: &Project) -> Option<String> {
    let mut source = source_state(p).ok()?;
    [BOARD_FILE, COPPER_FILE].iter().for_each(|f| drop(source.remove(*f)));
    Some(kept::name(&source.iter().flat_map(|(file, hash)| [&file[..], &hash[..]]).collect::<Vec<_>>()))
}

/// For whoever lays out the same source without playing its scenarios. Only what `fab` itself would find: all scenarios,
/// with the tolerances that it plays them with. Anything else would give another board.
pub fn keep_currents(s: &Sound, fidelity: Fidelity, runs: &[SimReport]) {
    let as_fab = fidelity == final_word(&s.design) && runs.len() == s.design.stories().count();
    if let Some(name) = of_currents(&s.project).filter(|_| as_fab && !runs.is_empty()) {
        Kept::of_this_program(&s.project, "currents").put(&name, &Shown::by(&s.design, runs));
    }
}

/// How much of a device somebody has looked at, the most first.
#[derive(Clone, Copy, Debug)]
pub enum Seen {
    /// By `fab`, with everything it takes to order it.
    Whole,
    /// With its scenarios played fast, for a page.
    Draft,
}

/// For a page of the same source that does not compute all of it again, such as that of a machine with several boards.
pub fn keep_report(p: &Project, seen: Seen, report: &serde_json::Value) {
    if let Some(source) = of_source(p) {
        Kept::of_this_program(p, "report").put(&kept::name(&[&source, &format!("{seen:?}")]), report);
    }
}

/// What has been found out about this very source, by whoever looked at most of it.
pub fn report_of(p: &Project) -> Option<serde_json::Value> {
    [Seen::Whole, Seen::Draft].into_iter().find_map(|seen| report_by(p, seen))
}

pub fn report_by(p: &Project, seen: Seen) -> Option<serde_json::Value> {
    let source = of_source(p)?;
    Kept::of_this_program(p, "report").get(&kept::name(&[&source, &format!("{seen:?}")]))
}

/// What to do about currents that are not known. None if there are none to be found, or they are.
pub fn unplayed(p: &Project, d: &Design) -> Option<String> {
    if d.stories().next().is_none() || currents_of(p).is_some() {
        return None;
    }
    let how = if final_word(d) == Fidelity::Fine { "--fine" } else { "--exact" };
    Some(format!("not all scenarios of this source have run as `nihilo fab` plays them, which `nihilo sim {how}` does as well"))
}

pub fn currents_of(p: &Project) -> Option<Shown> {
    Kept::of_this_program(p, "currents").get(&of_currents(p)?)
}

/// The test of finished boards, unless it was planned before for this circuit on this board.
pub fn planned(s: &Sound, image: &Image, l: &Layout, f: &[Firmware], w: &mut Watch) -> Result<TestPlan, Diags> {
    // Whoever plans sees no more than stands in the name of the plan.
    let (store, d) = (Kept::new(&s.project, "plan"), &kept::unpriced(&s.design));
    let name = tested(s, image, l, f, &TestPlan::default());
    if let Some((mut plan, whose)) = store.get::<(TestPlan, Vec<Option<PartId>>)>(&name) {
        kept::put_back(d, &mut plan.notes, &whose);
        s.taken.add("test plans", (1, 1));
        return Ok(plan);
    }
    let each = Kept::new(&s.project, "boards");
    let keep = Keep::new(&each, name.clone());
    let plan = test_plan_kept(&s.project, d, l, f, &keep, w)?;
    s.taken.add("boards in the test", keep.taken());
    store.put(&name, &(&plan, kept::whose(d, &plan.notes)));
    Ok(plan)
}

/// Whether the test of these boards was planned before, and what it finds.
pub fn tested_before(s: &Sound, image: &Image, l: &Layout, f: &[Firmware]) -> bool {
    let plan = Kept::new(&s.project, "plan").get::<(TestPlan, Vec<Option<PartId>>)>(&tested(s, image, l, f, &TestPlan::default()));
    plan.is_some_and(|(plan, _)| Kept::new(&s.project, "coverage").get::<Coverage>(&tested(s, image, l, f, &plan)).is_some())
}

/// What a test finds of all that can be wrong with a board, unless that is known.
pub fn covered(s: &Sound, image: &Image, l: &Layout, plan: &TestPlan, f: &[Firmware], w: &mut Watch) -> Result<Coverage, Diags> {
    let store = Kept::new(&s.project, "coverage");
    let name = tested(s, image, l, f, plan);
    if let Some(c) = store.get(&name) {
        return Ok(c);
    }
    let each = Kept::new(&s.project, "boards");
    let keep = Keep::new(&each, name.clone());
    let c = coverage_kept(&s.project, &kept::unpriced(&s.design), l, plan, f, &keep, w)?;
    s.taken.add("boards in the test", keep.taken());
    store.put(&name, &c);
    Ok(c)
}

/// All that a test of boards follows from.
fn tested(s: &Sound, image: &Image, l: &Layout, f: &[Firmware], plan: &TestPlan) -> String {
    let text = |x: serde_json::Result<String>| x.expect("plain data");
    let plan = text(serde_json::to_string(&TestPlan { notes: Vec::new(), ..plan.clone() }));
    let firmware: Vec<&str> = f.iter().map(|f| &f.sha256[..]).collect();
    let boards = match Starts::asked() {
        Starts::Every => "",
        Starts::Few => "few boards",
        Starts::Compared => "every board",
    };
    kept::name(&[
        &image.hash,
        &kept::beside_firmware(&kept::unpriced(&s.design)),
        &text(serde_json::to_string(l)),
        &firmware.join(" "),
        &plan,
        &text_of_jig(&s.project),
        boards,
    ])
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Finds things by name, complaining about all that do not exist.
pub fn by_name(what: &str, wanted: &[String], there: &[&str]) -> Result<Vec<usize>, Diags> {
    let mut diags = Diags::default();
    let mut found = Vec::new();
    for w in wanted {
        match there.iter().position(|t| t == w) {
            Some(i) if found.contains(&i) => {}
            Some(i) => found.push(i),
            None => {
                let d = Diag::error("E040", format!("the device has no {what} `{w}`"));
                diags.push(match closest(w, there.iter().copied()) {
                    Some(c) => d.help(format!("did you mean `{c}`?")),
                    None if there.len() < 40 => d.help(format!("it has {}", there.join(", "))),
                    None => d,
                });
            }
        }
    }
    if diags.0.is_empty() { Ok(found) } else { Err(diags) }
}

/// Commands that replace a directory take turns: the MCP server runs them side by side,
/// and nothing keeps people from starting two. It ends with the value.
pub fn turn(build: &Path) -> (MutexGuard<'static, ()>, Option<File>) {
    static TURN: Mutex<()> = Mutex::new(());
    let ours = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    // Where files cannot be locked there is no turn among programs.
    let open = || {
        std::fs::create_dir_all(build).ok()?;
        let file = File::create(build.join("turn")).ok()?;
        file.lock().ok().map(|()| file)
    };
    (ours, open())
}

/// Writes generated files below `dir`, which is emptied first so that nothing
/// old is taken for new. Returns their paths relative to the project.
pub fn write_all(build: &Path, dir: &str, files: &[(String, Vec<u8>)]) -> Result<Vec<PathBuf>, Diags> {
    let _turn = turn(build);
    let root = build.join(dir);
    let failed = |path: &Path, e: std::io::Error| Diags::from(Diag::error("T001", format!("cannot write {}: {e}", path.display())));
    if root.exists() {
        std::fs::remove_dir_all(&root).map_err(|e| failed(&root, e))?;
    }
    let mut out = Vec::new();
    for (name, bytes) in files {
        let path = root.join(name);
        let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| nihilo_lang::replace_file(&path, bytes));
        made.map_err(|e| failed(&path, e))?;
        out.push(path.strip_prefix(build.parent().unwrap_or(build)).unwrap_or(&path).to_path_buf());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_take_turns() {
        let root = std::env::temp_dir().join(format!("nihilo-turn-{}", std::process::id()));
        for (name, text) in [("nihilo.toml", "[device]\nname = \"x\"\n"), ("hw/main.nhl", "device X { net GND ground }")] {
            std::fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
            std::fs::write(root.join(name), text).unwrap();
        }
        let p = Project::load(&root).unwrap();
        let ours = turn(&p.build_dir());
        let another = File::open(p.build_dir().join("turn")).unwrap();
        assert!(another.try_lock().is_err());
        drop(ours);
        assert!(another.try_lock().is_ok());
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A doubt that only a simulation can settle does not outlive it, an error does.
    #[test]
    fn doubts_end_with_the_runs() {
        let mut project = Project::detached();
        let text = "device X { net GND ground }\nscenario a for 1s {}\nscenario b for 1s {}\n";
        project.overlay.insert("hw/main.nhl".into(), text.into());
        let c = nihilo_lang::compile(&project);
        let design = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let run = |scenario: &str, passed| SimReport {
            scenario: scenario.into(),
            fidelity: Fidelity::Fast,
            passed,
            seconds: 1.0,
            host_seconds: 0.0,
            checks: Vec::new(),
            nodes: Vec::new(),
        };
        let left = |runs: &[SimReport], on_board| {
            let said = [Diag::warning("C024", ""), Diag::warning("C025", ""), Diag::warning("C031", ""), Diag::error("C024", "")];
            let mut s = Sound {
                project: project.clone(),
                design: design.clone(),
                solids: Vec::new(),
                assemblies: Vec::new(),
                diags: Diags(said.into()),
                taken: Taken::default(),
                sources: BTreeMap::new(),
            };
            s.answered(runs, on_board);
            s.diags.0.iter().map(|x| format!("{}{}", x.code, if x.is_error() { "!" } else { "" })).collect::<Vec<_>>().join(" ")
        };
        let all = [run("a", true), run("b", true)];
        assert_eq!(left(&all, true), "C031 C024!");
        assert_eq!(left(&all, false), "C025 C031 C024!");
        for unsure in [&all[..1], &[], &[run("a", true), run("b", false)]] {
            assert_eq!(left(unsure, true), "C024 C025 C031 C024!");
        }
    }

    #[test]
    fn names() {
        let there = ["V3V3", "GND", "bus.sda"];
        let ask = |names: &[&str]| by_name("net", &names.iter().map(|n| n.to_string()).collect::<Vec<_>>(), &there);
        assert_eq!(ask(&["bus.sda", "V3V3", "bus.sda"]).unwrap(), [2, 0]);
        let wrong = ask(&["V3V", "x", "GND"]).unwrap_err();
        let help: Vec<_> = wrong.0.iter().map(|d| d.help.clone().unwrap()).collect();
        assert_eq!(help, ["did you mean `V3V3`?", "it has V3V3, GND, bus.sda"]);
    }
}
