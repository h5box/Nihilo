//! Breaks every part of a device once and looks at what became of the promises of its `safety`
//! block, and whether anybody was told.

pub mod image;
pub mod list;
mod moments;
mod play;
pub mod report;
mod told;
pub(crate) mod watch;

use crate::Watch;
use crate::crew::{Clock, News, UnderWay};
use crate::kept::{self, Kept};
use crate::redteam::bench::Bench;
use crate::redteam::device::Surface;
use image::{Prepared, apart, deal, is_slow};
use list::{Case, Fault};
use moments::{Moment, moments};
use nihilo_ir::*;
use nihilo_lang::Project;
use nihilo_native::{Firmware, Image, Snapshot, build_firmware, build_with, text_of_models};
use play::{Beyond, Creeps, NOT_NOW, NOT_PLAYED, Player, Script, Seen, Sound, Story};
pub use report::{FaultsReport, Row, Verdict};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use told::Senses;
use watch::lines;

/// Parts that break one after the other because the one before did, the first included, and runs
/// for it.
const LINKS: usize = 3;
const CHAIN_RUNS: usize = 32;
/// Second faults that are tried with one of which nobody was told.
const PARTNERS: usize = 16;
/// Beside ten times the pace of the device by itself, in the unit of [`Session::pace`](nihilo_native::Session::pace).
const ALONE: f64 = 3e11;
const BESIDE: f64 = 2e10;
/// The last round: before it one moment each, the other moments, second faults; then what cannot
/// happen here.
pub const ROUNDS: usize = 4;

#[derive(Clone, Debug)]
pub struct FaultsOptions {
    /// By their places in the list of cases; all when empty.
    pub only: BTreeSet<usize>,
    pub rounds: usize,
    /// How much work the sound device may take at once with the switches of faults by themselves, and of those that come after or beside
    /// another one: some twenty minutes of a processor, and a minute or two.
    pub work: [f64; 2],
}

impl Default for FaultsOptions {
    fn default() -> Self {
        FaultsOptions { only: BTreeSet::new(), rounds: ROUNDS, work: [ALONE, BESIDE] }
    }
}

/// A device with switches for some faults, sound, and its state at the moments.
struct Rig<'a> {
    prepared: Prepared,
    bench: Bench<'a>,
    sounds: BTreeMap<usize, Sound>,
    states: BTreeMap<usize, Snapshot>,
}

struct Crew<'a> {
    p: &'a Project,
    d: &'a Design,
    firmware: Vec<Firmware>,
    faults: &'a [Fault],
    cases: &'a [Case],
    player: Player<'a>,
    stories: &'a [Story],
    moments: Vec<Moment>,
    /// The highest voltage of every net in all stories.
    highest: Vec<f64>,
    /// How much work a second of the sound device is where it is busiest.
    pace: f64,
    /// How the device without any switch comes to rest behind each story, once somebody has asked.
    creeps: Vec<OnceLock<Result<Creeps, Vec<Diag>>>>,
    work: [f64; 2],
    cancel: &'a std::sync::atomic::AtomicBool,
    store: &'a Kept,
    /// Hash of everything that a run follows from, up to which one it is.
    base: String,
}

/// The cases of an image that were asked for, and the device for them once it has been played sound.
struct Place<'a> {
    cases: Vec<usize>,
    /// Until it is needed.
    waits: Option<Prepared>,
    rig: Option<Rig<'a>>,
}

/// A part that breaks because of what broke before it, and in which of its ways.
#[derive(Clone, Copy, Debug)]
struct Link {
    part: PartId,
    case: usize,
    way: usize,
}

/// What is known of a case so far.
#[derive(Clone, Debug, Default)]
struct Known {
    /// What was seen, at which moment, and what broke after it by itself.
    runs: Vec<(usize, Vec<String>, Seen)>,
    /// How somebody hears of it, but only when the device is started the next time.
    later: Option<told::Told>,
    /// The second fault with which it is dangerous, and what was seen then.
    second: Option<(String, Seen)>,
    /// Faults after it or beside it whose circuit is too slow to be played, or breaks a promise by its switches alone.
    slow: BTreeSet<String>,
    count: usize,
    simulated: f64,
}

/// What comes of the second faults of a case.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Seconds {
    later: Option<told::Told>,
    second: Option<(String, Seen)>,
    slow: BTreeSet<String>,
    count: usize,
    simulated: f64,
}

impl Known {
    fn add(&mut self, moment: usize, then: Vec<String>, seen: Seen) {
        if seen.failed.as_ref().is_some_and(|f| f.code == NOT_NOW) {
            return;
        }
        self.count += 1;
        self.simulated += seen.simulated;
        self.runs.push((moment, then, seen));
    }

    fn dangerous(&self) -> bool {
        self.runs.iter().any(|r| r.2.breach.is_some())
    }

    fn told(&self) -> bool {
        self.later.is_some() || self.runs.iter().any(|r| r.2.told.is_some())
    }

    fn undecided(&self) -> bool {
        self.runs.iter().any(|r| r.2.open.is_some() || r.2.failed.is_some())
    }
}

/// The report of an earlier run about the same source, if there is one.
pub fn known(p: &Project, d: &Design, o: &FaultsOptions, store: &Kept) -> Result<Option<FaultsReport>, Diags> {
    let safety = d.safety.clone().unwrap_or_default();
    Ok(FaultsReport::kept(store, &whole(p, d, &build_firmware(p, d)?, o), &safety))
}

/// Of a whole report: with the places in the source, to which its findings point.
fn whole(p: &Project, d: &Design, firmware: &[Firmware], o: &FaultsOptions) -> String {
    let source = serde_json::to_string(d).expect("a design is plain data");
    kept::name(&[&source, &base(p, d, firmware), &o.rounds.to_string(), &format!("{:?}", o.only)])
}

/// Not which faults were asked for: what is found of one by itself is good for all of them, on another machine as well.
fn base(p: &Project, d: &Design, firmware: &[Firmware]) -> String {
    let flashed: Vec<&str> = firmware.iter().map(|f| f.sha256.as_str()).collect();
    kept::name(&[&kept::beside_firmware(&kept::circuit(d)), &text_of_models(p, d), &flashed.join(" ")])
}

/// Plays the faults of a device. Its promises are those of its `safety` block, which it has.
pub fn faults(p: &Project, d: &Design, o: &FaultsOptions, store: &Kept, w: &mut Watch) -> Result<FaultsReport, Diags> {
    if let Some(unable) = d.one_ground_only("`faults`") {
        return Err(unable.into());
    }
    let none = Safety::default();
    let safety = d.safety.as_ref().unwrap_or(&none);
    let all = list::faults(d);
    let cases = list::cases(d, &all);
    let excluded = list::excluded(safety, d, &all)?;
    let lines = lines(safety);
    let single = (0..d.scenarios.len()).filter(|i| d.scenarios[*i].nodes == 1);
    let stories: Vec<Story> = single.map(|i| Story::new(d, safety, i)).collect();
    let (surface, senses) = (Surface::of(d), Senses::of(d, &safety.told_by));
    let player = Player { d, safety, lines: &lines, step: watch::step(&lines), senses: &senses };
    w.say("building the device");
    let firmware = build_firmware(p, d)?;
    let name = whole(p, d, &firmware, o);
    if let Some(r) = FaultsReport::kept(store, &name, safety) {
        w.say("nothing has changed since an earlier run, so it was not repeated");
        return Ok(r);
    }
    let base = base(p, d, &firmware);
    let mut crew = Crew {
        p,
        d,
        firmware,
        faults: &all,
        cases: &cases,
        player,
        stories: &stories,
        moments: Vec::new(),
        highest: vec![0.0; d.nets.len()],
        pace: 0.0,
        creeps: stories.iter().map(|_| OnceLock::new()).collect(),
        work: o.work,
        cancel: w.cancel,
        store,
        base,
    };
    crew.watch_sound(w, &surface)?;
    let wanted: Vec<usize> = (0..cases.len()).filter(|c| o.only.is_empty() || o.only.contains(c)).collect();
    let cannot = |c: &usize| cases[*c].faults.iter().any(|f| excluded.contains_key(f));
    let (last, first): (Vec<usize>, Vec<usize>) = (0..cases.len()).partition(cannot);
    let mut known: BTreeMap<usize, Known> = wanted.iter().map(|c| (*c, Known::default())).collect();
    crew.rounds(&first, &first, o.rounds, &excluded, &mut known, w)?;
    if o.rounds >= ROUNDS {
        crew.rounds(&last, &first, o.rounds, &excluded, &mut known, w)?;
    }
    let report = crew.report(o, &known, &excluded);
    report.keep(store, &name);
    Ok(report)
}

impl<'a> Crew<'a> {
    /// What came of it when it was played before, or what comes of it now. After an interruption only the rest is played.
    fn once<T: serde::Serialize + serde::de::DeserializeOwned>(&self, what: &str, play: impl FnOnce() -> T) -> T {
        let name = kept::name(&[&self.base, what]);
        self.store.get(&name).unwrap_or_else(|| {
            let found = play();
            // What was stopped half way through says nothing.
            if !self.cancel.load(std::sync::atomic::Ordering::Relaxed) {
                self.store.put(&name, &found);
            }
            found
        })
    }

    fn bench(&self, design: Design) -> Result<Bench<'a>, Diags> {
        // Every look at a fault is a whole report, a thousand times for each second of a device: what is kept is what comes of a fault.
        let image = Image { answers: None, ..build_with(self.p, &design, &self.firmware)? };
        Ok(Bench::new(design, image, 1, None, self.cancel))
    }

    /// What the sound device does, which moments there are, and whether it keeps its promises.
    fn watch_sound(&mut self, w: &mut Watch, surface: &Surface) -> Result<(), Diags> {
        let bench = self.bench(self.d.clone())?;
        let outputs = moments::outputs(self.d);
        let (this, stories) = (&*self, self.stories);
        w.say(format!("watching the sound device in {} stories", stories.len()));
        let runs = w.each_named(
            "the sound device",
            stories,
            |story| story.sc.name.clone(),
            |story| {
                let (sound, _) = this.player.sound(&bench, story, &[], None)?;
                Ok::<_, Diag>((sound, moments::waves(&bench, story, &outputs, surface)?))
            },
            |_, _, _| None,
        )?;
        let runs = runs.into_iter().collect::<Result<Vec<_>, Diag>>().map_err(|e| Diags(vec![e]))?;
        let mut diags = Diags::default();
        for (story, (sound, _)) in stories.iter().zip(&runs) {
            for b in &sound.broken {
                diags.push(self.broken_when_sound(story, b));
            }
        }
        for (i, demand) in self.player.safety.demands.iter().enumerate() {
            let of = |l: &usize| self.player.lines[*l].demand == Some(i);
            if !runs.iter().any(|(s, _)| s.before.iter().any(&of)) {
                let text = format!("`when {} {{ .. }}` proves nothing: in no story was it broken before the act", demand.text);
                diags.push(Diag::error("H012", text).at_opt(demand.origin.as_ref()).help("promise what the act changes"));
            }
        }
        if diags.has_errors() {
            return Err(diags);
        }
        let mut highest = vec![0.0; self.d.nets.len()];
        for nets in runs.iter().flat_map(|(s, _)| s.phases.values()).flat_map(|(t, _)| &t.nets) {
            highest.iter_mut().zip(nets).for_each(|(h, v): (&mut f64, _)| *h = h.max(v[1]));
        }
        let moments = moments(self.d, self.player.safety, stories, &runs, &outputs, surface, &highest);
        (self.highest, self.moments, self.pace) = (highest, moments, bench.pace().unwrap_or(0.0));
        Ok(())
    }

    fn broken_when_sound(&self, story: &Story, b: &watch::Breach) -> Diag {
        let p = self.player.lines[b.line].promise;
        let part = b.part.map_or(String::new(), |p| format!("{} ", self.d.parts[p].path));
        let (seen, at) = (format_si(b.seen, report::unit(p)), format_si(b.at, Unit::Second));
        Diag::error("H002", format!("the sound device breaks `{}`: {part}{seen} at {at} of `{}`", p.text, story.sc.name))
            .at_opt(p.origin.as_ref())
            .help("first the device or the promise, then its faults")
    }

    /// The sound device in all stories to which the moments belong, and in `more`. Or why no fault is judged by it: its switches make it
    /// slow, and it has done as much `at_once` as it may, or with them it does not keep its promises.
    fn rig(&self, prepared: Prepared, moments: &[usize], more: &[usize], at_once: f64) -> Result<Result<Rig<'a>, Diag>, Diags> {
        let name = kept::name(&[&self.base, &format!("slow {:?} {moments:?} {more:?} {at_once}", prepared.switches)]);
        if let Some(why) = self.store.get::<Diag>(&name) {
            return Ok(Err(why));
        }
        match self.rig_within(prepared, moments, more, at_once) {
            Ok(rig) => match self.broken_by_switches(&rig) {
                Some(why) => {
                    self.store.put(&name, &why);
                    Ok(Err(why))
                }
                None => Ok(Ok(rig)),
            },
            Err(e) if e.0.iter().any(|d| d.code == TOO_LONG) => {
                let why = e.0.into_iter().find(|d| d.code == TOO_LONG).map(|d| {
                    let text = format!("with a switch where the fault is even the sound device cannot be played: {}", d.message);
                    Diag { message: text, ..d }
                });
                let why = why.unwrap_or_else(|| Diag::error(TOO_LONG, ""));
                self.store.put(&name, &why);
                Ok(Err(why))
            }
            Err(e) => Err(e),
        }
    }

    /// The sound device keeps every promise by itself. Where it does not with the switches of an image, no fault there is to blame.
    fn broken_by_switches(&self, rig: &Rig) -> Option<Diag> {
        let (story, b) = rig.sounds.iter().find_map(|(story, s)| Some((*story, s.broken.first()?)))?;
        let d = self.broken_when_sound(&self.stories[story], b);
        Some(Diag { message: format!("with a switch where the fault is even {}", d.message), ..d })
    }

    fn rig_within(&self, prepared: Prepared, moments: &[usize], more: &[usize], at_once: f64) -> Result<Rig<'a>, Diags> {
        let bench = self.bench(prepared.design.clone())?;
        let (mut sounds, mut states) = (BTreeMap::new(), BTreeMap::new());
        let stories: BTreeSet<usize> = moments.iter().map(|m| self.moments[*m].story).chain(more.iter().copied()).collect();
        for i in stories {
            let mut here: Vec<usize> = moments.iter().copied().filter(|m| self.moments[*m].story == i).collect();
            here.sort_by(|a, b| self.moments[*a].at.total_cmp(&self.moments[*b].at));
            let times: Vec<f64> = here.iter().map(|m| self.moments[*m].at).collect();
            let (mut sound, kept) =
                self.player.sound(&bench, &self.stories[i], &times, Some((self.pace, at_once))).map_err(|e| Diags(vec![e]))?;
            sound.creeps = self.creeps(i)?.into_iter().collect();
            sound.ends = prepared.ends();
            sounds.insert(i, sound);
            states.extend(here.into_iter().zip(kept));
        }
        Ok(Rig { prepared, bench, sounds, states })
    }

    fn creeps(&self, story: usize) -> Result<Creeps, Diags> {
        let play = || {
            let bench = self.bench(self.d.clone()).map_err(|e| e.0)?;
            self.player.creeps(&bench, &self.stories[story]).map_err(|e| vec![e])
        };
        self.creeps[story].get_or_init(|| self.once(&format!("creeps {story}"), play)).clone().map_err(Diags)
    }

    /// The moments at which a case is played. Some are only there for a controller that stands still.
    fn moments_of(&self, case: usize) -> Vec<usize> {
        let still = |e: &list::Effect| matches!(e, list::Effect::Chip(_, list::Chip::StandsStill));
        let stands = self.cases[case].ways.iter().flatten().any(still);
        (0..self.moments.len()).filter(|m| stands || !self.moments[*m].still).collect()
    }

    /// Every way of a case at one moment.
    fn try_at(&self, rig: &Rig<'a>, case: usize, moment: usize) -> Vec<Seen> {
        let story = &self.stories[self.moments[moment].story];
        let one = |(way, effects): (usize, &Vec<list::Effect>)| {
            let acts = rig.prepared.acts(effects, &self.highest);
            let script = Script { story, acts: &acts, then: &[] };
            let seen = self.player.play(&rig.bench, &script, &rig.states[&moment], &rig.sounds[&self.moments[moment].story]);
            Seen { way, ..seen }
        };
        self.cases[case].ways.iter().enumerate().map(one).collect()
    }

    /// The images of all these cases, whichever of them somebody asked for: with other switches beside it a fault would come out
    /// otherwise in the last digits, and what one machine has found would be of no use to another.
    fn dealt(&self, cases: &[usize]) -> Vec<Prepared> {
        let mine: Vec<Case> = cases.iter().map(|c| self.cases[*c].clone()).collect();
        let mut images = deal(self.d, &mine);
        // From places in `mine` to places in the whole list.
        images.iter_mut().flat_map(|i| &mut i.cases).for_each(|c| *c = cases[*c]);
        images
    }

    /// An image played sound. Where its switches break a promise of the sound device it is dealt out again by halves, until none suffers from the
    /// switch of another. With each part goes why nothing can be judged with it, if so.
    #[allow(clippy::type_complexity)]
    fn raise(
        &self,
        prepared: Prepared,
        used: &[usize],
        wanted: &BTreeSet<usize>,
    ) -> Result<Vec<(Vec<usize>, Result<Rig<'a>, Diag>)>, Diags> {
        let (cases, switches) = (prepared.cases.clone(), prepared.switches.len());
        let asked: Vec<usize> = cases.iter().copied().filter(|c| wanted.contains(c)).collect();
        if asked.is_empty() {
            return Ok(Vec::new());
        }
        let rig = self.rig(prepared, used, &[], self.work[0])?;
        if switches > 0 && cases.len() > 1 && rig.as_ref().is_err_and(|why| why.code != TOO_LONG) {
            let (some, others) = cases.split_at(cases.len() / 2);
            let mut out = Vec::new();
            for part in self.dealt(some).into_iter().chain(self.dealt(others)) {
                out.extend(self.raise(part, used, wanted)?);
            }
            return Ok(out);
        }
        Ok(vec![(asked, rig)])
    }

    /// The first two rounds for those cases of `all` that are in `known`.
    fn moments(&self, all: &[usize], rounds: usize, known: &mut BTreeMap<usize, Known>, w: &mut Watch) -> Result<(), Diags> {
        let wanted: BTreeSet<usize> = all.iter().copied().filter(|c| known.contains_key(c)).collect();
        if wanted.is_empty() || self.moments.is_empty() {
            return Ok(());
        }
        let asked = |i: &Prepared| i.cases.iter().copied().filter(|c| wanted.contains(c)).collect::<Vec<_>>();
        let places = self.dealt(all).into_iter().map(|i| Place { cases: asked(&i), waits: Some(i), rig: None });
        let mut places: Vec<Place> = places.filter(|p| !p.cases.is_empty()).collect();
        w.say(format!("{} circuits in {} images", wanted.len(), places.len()));
        let every: Vec<usize> = (0..self.moments.len()).collect();
        let used = if rounds == 1 { &every[..1] } else { &every[..] };
        let mut lost: BTreeSet<usize> = BTreeSet::new();
        for round in 1..=rounds.min(2) {
            let now = |case: usize| {
                let of = self.moments_of(case);
                if round == 1 { of[..1].to_vec() } else { of[1..].to_vec() }
            };
            let open = wanted.iter().filter(|c| !lost.contains(c) && !known[c].dangerous());
            let mut jobs: Vec<(usize, usize)> = open.flat_map(|c| now(*c).into_iter().map(|m| (m, *c))).collect();
            jobs.sort();
            let name = |(m, case): &(usize, usize)| format!("one {case} {m}");
            let mut found: BTreeMap<(usize, usize), Vec<Seen>> = BTreeMap::new();
            for job in &jobs {
                found.extend(self.store.get(&kept::name(&[&self.base, &name(job)])).map(|seen| (*job, seen)));
            }
            jobs.retain(|j| !found.contains_key(j));
            // Only for what nobody has played yet does the sound device have to be played in its image.
            let missing: BTreeSet<usize> = jobs.iter().map(|j| j.1).collect();
            let (needed, idle): (Vec<Place>, Vec<Place>) =
                places.into_iter().partition(|p| p.rig.is_none() && p.cases.iter().any(|c| missing.contains(c)));
            places = idle;
            let needed: Vec<std::sync::Mutex<Option<Prepared>>> = needed.into_iter().map(|p| std::sync::Mutex::new(p.waits)).collect();
            let build = |i: &std::sync::Mutex<Option<Prepared>>| {
                let prepared = i.lock().unwrap_or_else(|e| e.into_inner()).take().expect("each image is built once");
                self.raise(prepared, used, &wanted)
            };
            for made in w.each(&needed, build, |_, _| None)?.into_iter().collect::<Result<Vec<_>, Diags>>()?.into_iter().flatten() {
                match made {
                    (cases, Ok(rig)) => places.push(Place { cases, waits: None, rig: Some(rig) }),
                    (cases, Err(why)) => {
                        for case in cases {
                            let seen = Seen { failed: Some(why.clone()), ..Seen::default() };
                            let k = known.get_mut(&case).expect("it was asked for");
                            *k = Known::default();
                            k.add(self.moments_of(case)[0], Vec::new(), seen);
                            lost.insert(case);
                        }
                    }
                }
            }
            found.retain(|(_, case), _| !lost.contains(case));
            let rigs: BTreeMap<usize, &Rig> = places
                .iter()
                .filter_map(|p| Some((p, p.rig.as_ref()?)))
                .flat_map(|(p, rig)| p.cases.iter().map(move |c| (*c, rig)))
                .collect();
            jobs.retain(|(_, case)| !lost.contains(case));
            let broken = |seen: &Vec<Seen>| seen.iter().find_map(|s| Some(s.breach.as_ref()?.line));
            let play = |job: &(usize, usize)| self.once(&name(job), || self.try_at(rigs[&job.1], job.1, job.0));
            let done = self.each(w, round, &jobs, |job| job.1, play, broken)?;
            found.extend(jobs.into_iter().zip(done));
            for ((m, case), seen) in found {
                let k = known.get_mut(&case).expect("it was asked for");
                for s in seen {
                    k.add(m, Vec::new(), s);
                }
            }
            let hot: Vec<usize> = wanted.iter().copied().filter(|c| self.goes_on(&known[c])).collect();
            let chains = self.each(
                w,
                round,
                &hot,
                |c| *c,
                |c| self.once(&format!("chain {round} {c}"), || self.chain(*c, &known[c]).map_err(|e| e.0)).map_err(Diags),
                |chain| chain.as_ref().ok()?.0.iter().find_map(|(.., seen)| Some(seen.breach.as_ref()?.line)),
            )?;
            for (case, chain) in hot.iter().zip(chains) {
                let (runs, slow) = chain?;
                let k = known.get_mut(case).expect("it was asked for");
                runs.into_iter().for_each(|(m, then, seen)| k.add(m, then, seen));
                k.slow.extend(slow);
            }
        }
        Ok(())
    }

    /// All rounds for those cases of `all` that are in `known`. `usual` are the ones that nobody excludes.
    fn rounds(
        &self,
        all: &[usize],
        usual: &[usize],
        rounds: usize,
        excluded: &BTreeMap<usize, &Exclusion>,
        known: &mut BTreeMap<usize, Known>,
        w: &mut Watch,
    ) -> Result<(), Diags> {
        self.moments(all, rounds, known, w)?;
        if rounds < 3 {
            return Ok(());
        }
        let quiet: Vec<usize> = all.iter().copied().filter(|c| known.get(c).is_some_and(|k| self.unnoticed(k))).collect();
        // Which second fault is tried depends on what each of its neighbours does alone, whether somebody asked for that one or not.
        let near: BTreeSet<usize> = quiet.iter().flat_map(|c| self.near(*c, excluded)).map(|(c, _)| c).collect();
        let mut others: BTreeMap<usize, Known> =
            near.into_iter().filter(|c| !known.contains_key(c)).map(|c| (c, Known::default())).collect();
        self.moments(usual, rounds, &mut others, w)?;
        let both: BTreeMap<usize, &Known> = known.iter().chain(&others).map(|(c, k)| (*c, k)).collect();
        let seconds = self.each(
            w,
            3,
            &quiet,
            |c| *c,
            |c| self.once(&format!("second {c}"), || self.second(*c, &both, excluded).map_err(|e| e.0)).map_err(Diags),
            |_| None,
        )?;
        for (case, found) in quiet.iter().zip(seconds) {
            let found = found?;
            let k = known.get_mut(case).expect("it was asked for");
            (k.later, k.second) = (found.later, found.second);
            k.slow.extend(found.slow);
            k.count += found.count;
            k.simulated += found.simulated;
        }
        Ok(())
    }

    /// `case` is what a job is about, `broken` the line of a promise that it broke.
    fn each<J: Sync, R: Send>(
        &self,
        w: &mut Watch,
        round: usize,
        jobs: &[J],
        case: impl Fn(&J) -> usize + Sync,
        f: impl Fn(&J) -> R + Sync,
        broken: impl Fn(&R) -> Option<usize>,
    ) -> Result<Vec<R>, Diags> {
        let mut clock = Clock::new(jobs.len());
        let total = jobs.len();
        let name = |j: &J| self.faults[self.cases[case(j)].faults[0]].name.clone();
        let mut heard: BTreeSet<String> = BTreeSet::new();
        let news = |done: usize, (who, r): &(String, R), under: &UnderWay| {
            // Whoever has to repair it need not wait for the end.
            if let Some(line) = broken(r).filter(|_| heard.insert(who.clone())) {
                let promise = &self.player.lines[line].promise.text;
                return Some(News::Heard(format!("round {round}: {done}/{total}{}, `{who}` breaks `{promise}`", clock.left(done, under))));
            }
            clock.strikes(done, 50).then(|| News::Far(format!("round {round}: {done}/{total}{}", clock.left(done, under))))
        };
        let done = w.each_named(&format!("round {round}"), jobs, name, |j| (name(j), f(j)), news)?;
        Ok(done.into_iter().map(|(_, r)| r).collect())
    }

    /// Whether something may break next because of what broke.
    fn goes_on(&self, k: &Known) -> bool {
        !k.dangerous() && k.runs.iter().any(|(_, then, s)| then.is_empty() && s.overload.is_some())
    }

    fn unnoticed(&self, k: &Known) -> bool {
        !k.runs.is_empty() && !k.dangerous() && !k.told() && !k.undecided()
    }

    /// The device with a case and others in it that come after.
    fn joint(&self, case: usize, others: &[usize], moment: usize, more: &[usize]) -> Result<Result<Rig<'a>, Diag>, Diags> {
        let ways = std::iter::once(&case).chain(others).flat_map(|c| self.cases[*c].ways.clone()).collect();
        let whole = Case { faults: Vec::new(), ways };
        let prepared = deal(self.d, &[whole]).swap_remove(0);
        self.rig(prepared, &[moment], more, self.work[1])
    }

    /// In what ways this breaks: a pin of a chip by itself, everything else as a whole.
    fn next(&self, b: &Beyond) -> Vec<usize> {
        let ends = |name: &str| name.split(" to ").any(|end| end.split(' ').next() == Some(&b.subject));
        let pin = b.subject != self.d.parts[b.part].path;
        let mine = |c: &usize| {
            let of = |f: &usize| self.faults[*f].part == b.part && (!pin || ends(&self.faults[*f].name));
            self.cases[*c].faults.iter().any(of)
        };
        let clock = |e: &list::Effect| matches!(e, list::Effect::Chip(_, list::Chip::Slow | list::Chip::Fast));
        (0..self.cases.len()).filter(mine).filter(|c| !self.cases[*c].ways.iter().flatten().any(clock)).collect()
    }

    /// What a broken part overloads breaks too, in each of its own ways, and this for each way of the first fault that
    /// overloads anything.
    #[allow(clippy::type_complexity)]
    fn chain(&self, case: usize, k: &Known) -> Result<(Vec<(usize, Vec<String>, Seen)>, BTreeSet<String>), Diags> {
        // A way at a moment, what broke after it so far, and the part that is beyond its rating now.
        let mut open: Vec<(usize, usize, Vec<Link>, Beyond)> = Vec::new();
        for (moment, then, seen) in &k.runs {
            let Some(beyond) = seen.overload.as_ref().filter(|_| then.is_empty()) else { continue };
            if open.iter().all(|o| o.1 != seen.way) {
                open.push((*moment, seen.way, Vec::new(), beyond.clone()));
            }
        }
        let was = |moment: usize, way: usize| k.runs.iter().any(|(m, then, s)| *m == moment && s.way == way && !then.is_empty());
        open.retain(|o| !was(o.0, o.1));
        let mut out: Vec<(usize, Vec<String>, Seen)> = Vec::new();
        let mut slow = BTreeSet::new();
        while let Some((moment, way, before, beyond)) = (!open.is_empty()).then(|| open.remove(0)) {
            // What broke in one way does not break in another.
            let next: Vec<usize> = self.next(&beyond).into_iter().filter(|c| *c != case && before.iter().all(|b| b.case != *c)).collect();
            if next.is_empty() || out.len() >= CHAIN_RUNS {
                continue;
            }
            let known: Vec<usize> = std::iter::once(case).chain(before.iter().map(|b| b.case)).collect();
            for next in apart(self.d, self.cases, &known, &next) {
                if out.len() >= CHAIN_RUNS {
                    break;
                }
                let others: Vec<usize> = before.iter().map(|b| b.case).chain(next.iter().copied()).collect();
                let Ok(rig) = self.joint(case, &others, moment, &[])? else {
                    slow.extend(next.iter().map(|c| self.name(*c).to_string()));
                    continue;
                };
                // First each fault in one of its ways.
                let mut links: Vec<Link> = Vec::new();
                for way in 0..next.iter().map(|c| self.cases[*c].ways.len()).max().unwrap_or(0) {
                    let of = next.iter().filter(|c| way < self.cases[**c].ways.len());
                    links.extend(of.map(|c| Link { part: beyond.part, case: *c, way }));
                }
                for link in links.into_iter().take(CHAIN_RUNS - out.len()) {
                    let links: Vec<Link> = before.iter().copied().chain([link]).collect();
                    let seen = self.play_chain(&rig, (case, way), &links, moment);
                    if seen.breach.is_none()
                        && let Some(more) = &seen.overload
                        && links.len() + 1 < LINKS
                    {
                        open.push((moment, way, links.clone(), more.clone()));
                    }
                    let names = links.iter().map(|l| self.name(l.case).to_string()).collect();
                    let broken = seen.breach.is_some();
                    out.push((moment, names, seen));
                    if broken {
                        return Ok((out, slow));
                    }
                }
            }
        }
        Ok((out, slow))
    }

    fn play_chain(&self, rig: &Rig<'a>, (case, way): (usize, usize), links: &[Link], moment: usize) -> Seen {
        let story = self.moments[moment].story;
        let acts = |c: usize, way: usize| rig.prepared.acts(&self.cases[c].ways[way], &self.highest);
        let then: Vec<_> = links.iter().map(|l| (l.part, acts(l.case, l.way))).collect();
        let first = acts(case, way);
        let script = Script { story: &self.stories[story], acts: &first, then: &then };
        Seen { way, ..self.player.play(&rig.bench, &script, &rig.states[&moment], &rig.sounds[&story]) }
    }

    /// Whether it is in an image of its own because it makes a converter slow.
    fn is_slow(&self, case: usize) -> bool {
        is_slow(self.d, &self.cases[case])
    }

    fn name(&self, case: usize) -> &str {
        &self.faults[self.cases[case].faults[0]].name
    }

    /// Nobody was told of a case. Is somebody at the next start? And if not, which second fault is
    /// dangerous with it?
    fn second(&self, case: usize, known: &BTreeMap<usize, &Known>, excluded: &BTreeMap<usize, &Exclusion>) -> Result<Seconds, Diags> {
        let moment = self.moments_of(case)[0];
        let place = self.moments[moment].story;
        let accidents: Vec<usize> = (0..self.stories.len()).filter(|s| self.stories[*s].accident).collect();
        let mut out = Seconds::default();
        let mut groups = apart(self.d, self.cases, &[case], &self.partners(case, known, excluded));
        // The next start is looked at in any case, and with the first of the images.
        if groups.first().is_none_or(|g| self.is_slow(g[0]) && !self.is_slow(case)) {
            groups.insert(0, Vec::new());
        }
        let rig = match self.joint(case, &groups[0], moment, &accidents)? {
            Ok(rig) => rig,
            // Not even the next start.
            Err(_) => {
                out.slow.extend(groups.concat().iter().chain([&case]).map(|c| self.name(*c).to_string()));
                return Ok(out);
            }
        };
        let mut others = vec![None];
        for partners in &groups[1..] {
            match self.joint(case, partners, moment, &[])? {
                Ok(rig) => others.push(Some(rig)),
                Err(_) => {
                    out.slow.extend(partners.iter().map(|c| self.name(*c).to_string()));
                    others.push(None);
                }
            }
        }
        let (story, sound) = (&self.stories[place], &rig.sounds[&place]);
        // What a second fault does depends on what is switched on just then: once more where that is different.
        let first = &self.moments[moment];
        let other = |m: &&Moment| !m.still && m.story == place && m.at > 0.0 && !m.levels.is_empty() && m.levels != first.levels;
        let other = self.moments.iter().find(other);
        let mut times: Vec<f64> = std::iter::once(first).chain(other).map(|m| m.at).collect();
        times.sort_by(f64::total_cmp);
        for way in &self.cases[case].ways {
            let acts = rig.prepared.acts(way, &self.highest);
            let script = Script { story, acts: &acts, then: &[] };
            let mut tell = |seen: &Seen| {
                out.count += 1;
                out.simulated += seen.simulated;
            };
            let (seen, states) = self.player.next_start(&rig.bench, &script, sound, &times);
            if seen.failed.as_ref().is_some_and(|f| f.code == NOT_NOW) {
                continue;
            }
            tell(&seen);
            if seen.breach.is_some() {
                return Ok(Seconds { later: None, second: Some(("the next start".into(), seen)), ..out });
            }
            if seen.told.is_some() {
                out.later = out.later.or(seen.told);
                continue;
            }
            for a in &accidents {
                let script = Script { story: &self.stories[*a], acts: &acts, then: &[] };
                let (seen, _) = self.player.next_start(&rig.bench, &script, &rig.sounds[a], &[]);
                tell(&seen);
                if seen.breach.is_some() {
                    return Ok(Seconds { later: None, second: Some((format!("`{}`", self.stories[*a].sc.name), seen)), ..out });
                }
            }
            for (i, (partners, other)) in groups.iter().zip(&others).enumerate() {
                if i > 0 && other.is_none() {
                    continue;
                }
                // Another image has to come to the same moments first.
                let rig = other.as_ref().unwrap_or(&rig);
                let sound = &rig.sounds[&place];
                let there = other.as_ref().map(|rig| {
                    let acts = rig.prepared.acts(way, &self.highest);
                    self.player.next_start(&rig.bench, &Script { story, acts: &acts, then: &[] }, sound, &times).1
                });
                let states = there.as_ref().unwrap_or(&states);
                for (state, partner) in states.iter().flat_map(|s| partners.iter().map(move |p| (s, p))) {
                    for way in &self.cases[*partner].ways {
                        let acts = rig.prepared.acts(way, &self.highest);
                        let seen = self.player.second(&rig.bench, state, &Script { story, acts: &acts, then: &[] }, sound);
                        tell(&seen);
                        if seen.breach.is_some() {
                            return Ok(Seconds { later: None, second: Some((format!("`{}`", self.name(*partner)), seen)), ..out });
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    /// Faults of parts one or two nets away, and how far.
    fn near(&self, case: usize, excluded: &BTreeMap<usize, &Exclusion>) -> Vec<(usize, usize)> {
        let part = |c: usize| self.faults[self.cases[c].faults[0]].part;
        let far = self.distances(part(case));
        (0..self.cases.len())
            .filter(|c| part(*c) != part(case) && far[part(*c)] <= 2 && !self.cases[*c].faults.iter().any(|f| excluded.contains_key(f)))
            .map(|c| (c, far[part(c)]))
            .collect()
    }

    /// Those of them which alone are not dangerous: first those of which
    /// somebody was told, for what told of them may be what is broken now.
    fn partners(&self, case: usize, known: &BTreeMap<usize, &Known>, excluded: &BTreeMap<usize, &Exclusion>) -> Vec<usize> {
        let usable = |k: &&Known| !k.runs.is_empty() && !k.dangerous() && !k.undecided();
        let mut out: Vec<(usize, usize)> =
            self.near(case, excluded).into_iter().filter(|(c, _)| known.get(c).is_some_and(usable)).collect();
        out.sort_by_key(|(c, far)| (!known[c].told(), *far, self.name(*c)));
        out.truncate(PARTNERS);
        out.into_iter().map(|(c, _)| c).collect()
    }

    /// Nets between two parts, supplies left aside: all hang on those.
    fn distances(&self, from: PartId) -> Vec<usize> {
        let mut far = vec![usize::MAX; self.d.parts.len()];
        far[from] = 0;
        let mut front = vec![from];
        for step in 1..=2 {
            let nets: BTreeSet<NetId> = front.iter().flat_map(|p| self.d.parts[*p].pins.iter().flatten().copied()).collect();
            front.clear();
            for net in nets.into_iter().filter(|n| self.d.nets[*n].volts.is_none() && *n != self.d.ground) {
                for (r, _) in self.d.pins_on(net) {
                    if far[r.part] == usize::MAX {
                        far[r.part] = step;
                        front.push(r.part);
                    }
                }
            }
        }
        far
    }
}

/// A simulation that gave up because nobody wants to wait so long.
const TOO_LONG: &str = "S023";

/// Whether a fault could not be put in at all.
fn left_out(k: &Known) -> bool {
    !k.runs.is_empty() && k.runs.iter().all(|r| r.2.failed.as_ref().is_some_and(|f| f.code == NOT_PLAYED))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A device has a model in a package of its own. What was found out of its faults holds until the model does something else.
    #[test]
    fn another_model_is_another_device() {
        let named = |model: &str, brief: &str| {
            let mut p = Project::detached();
            let part = format!(
                "package \"1.0.0\"\nbrief \"{brief}\"\npart Own {{\n class harness\n brief \"Own\"\n pin 1 A passive\n pin 2 G ground\n \
                 behavior \"own.c\" {{ symbol own }}\n}}\n"
            );
            let files = [("package.nhl", part.as_str()), ("own.c", model), ("own.h", "#define ONE 1\n")];
            let files = files.map(|(name, text)| (name.to_string(), text.as_bytes().to_vec().into())).into();
            p.registry.insert(nihilo_lang::Package { path: "lab/own".into(), files });
            let source = "use lab/own\ndevice Own1 {\n    net GND ground\n    net A\n    harness {\n        u: Own\n        u.A -- A\n        u.G -- GND\n    }\n}\n";
            p.overlay.insert(p.manifest.device.hardware.clone(), source.into());
            let compiled = nihilo_lang::compile(&p);
            let d = compiled.design.unwrap_or_else(|| panic!("{}", compiled.diags.render(&Default::default())));
            base(&p, &d, &[])
        };
        let one = named("#include \"own.h\"\nint one = ONE;\n", "One");
        assert_eq!(one, named("#include \"own.h\"\nint one = ONE;\n", "Another word about it"));
        assert_ne!(one, named("#include \"own.h\"\nint one = ONE + 1;\n", "One"));
    }
}
