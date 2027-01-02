//! Runs variants, each on an image that was made for it.

use super::cache::{Cache, key};
use super::score::{Verdict, judge, lost};
use crate::Watch;
use crate::crew::{News, mistrust};
use nihilo_ir::*;
use nihilo_lang::Project;
use nihilo_native::{Firmware, Image, RunOptions, Seconds, Session, SessionOptions, board, build_firmware, build_with};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub struct Bench {
    p: Project,
    /// What the source says now, and its firmware.
    d: Design,
    firmware: Vec<Firmware>,
    /// Macros that follow from values and that the firmware does not use.
    unread: BTreeSet<String>,
    /// By [`Bench::key`].
    images: BTreeMap<String, Image>,
    cache: Cache,
    /// Of the device as it is, once it is known; see [`Verdict::pace`].
    pub pace: Option<f64>,
}

pub struct Job<'a> {
    pub design: &'a Design,
    pub fidelity: Fidelity,
    /// Whether to stop when the variant can no longer hold.
    pub short: bool,
}

/// Looks at a scenario on its way, to see whether the variant is lost. At fixed
/// moments of simulated time, so that a fast machine sees what a slow one does.
const LOOKS: usize = 24;

impl Bench {
    pub fn new(p: &Project, d: &Design, w: &mut Watch) -> Result<Bench, Diags> {
        w.say("building the device as it is");
        let (q, e) = (p.clone(), d.clone());
        let firmware = aside(w.cancel, move || build_firmware(&q, &e))?;
        let unread = unread(d, &firmware);
        let mut b = Bench { p: p.clone(), d: d.clone(), firmware, unread, images: BTreeMap::new(), cache: Cache::new(p), pace: None };
        b.prepare(&[d], w)?;
        Ok(b)
    }

    /// Builds the images these designs need, as far as there are none yet.
    pub fn prepare(&mut self, designs: &[&Design], w: &mut Watch) -> Result<(), Diags> {
        let mut missing: BTreeMap<String, &Design> = designs.iter().map(|d| (self.key(d), *d)).collect();
        missing.retain(|key, _| !self.images.contains_key(key));
        let jobs: Vec<(String, &Design)> = missing.into_iter().collect();
        let cancel = w.cancel;
        let build = |(key, d): &(String, &Design)| {
            let (p, d, firmware) = (self.p.clone(), (*d).clone(), self.firmware_for(d));
            // Behind the first line stands what this firmware would not know.
            let anew = key.contains('\n');
            aside(cancel, move || {
                let firmware = if anew { build_firmware(&p, &d)? } else { firmware };
                build_with(&p, &d, &firmware)
            })
        };
        let total = jobs.len();
        let images = w.each(&jobs, build, |done, _| (total > 1).then(|| News::Far(format!("{done} of {total} firmware images built"))))?;
        for ((key, _), image) in jobs.into_iter().zip(images) {
            self.images.insert(key, image?);
        }
        Ok(())
    }

    /// What was built for the device as it is, for a variant whose parts may have other numbers.
    fn firmware_for(&self, d: &Design) -> Vec<Firmware> {
        let there = |chip: PartId| d.part_by_path(&self.d.parts[chip].path);
        self.firmware.iter().filter_map(|f| Some(Firmware { chip: there(f.chip)?, ..f.clone() })).collect()
    }

    /// Names an image: the design apart from its values, and a line for each thing
    /// the firmware is told that it is not told now.
    fn key(&self, d: &Design) -> String {
        let told = |d: &Design| -> BTreeMap<String, String> {
            let of = |chip| d.defines(chip).into_iter().map(move |m| (told_as(d, chip, &m.name), m.value));
            d.mcus().flat_map(of).collect()
        };
        let (now, then) = (told(&self.d), told(d));
        let names: BTreeSet<&String> = now.keys().chain(then.keys()).filter(|n| !self.unread.contains(*n)).collect();
        let changed = names.into_iter().filter(|n| now.get(*n) != then.get(*n));
        let line = |n: &String| format!("\n{n} {}", then.get(n).map_or("", String::as_str));
        board::identity(d) + &changed.map(line).collect::<String>()
    }

    fn image(&self, d: &Design) -> Result<&Image, Diag> {
        self.images.get(&self.key(d)).ok_or_else(|| Diag::error("S010", "no image was built for this variant"))
    }

    /// Runs all scenarios of each job and judges them, in the order of the jobs.
    pub fn run(&self, jobs: &[Job], w: &mut Watch) -> Result<Vec<Verdict>, Diags> {
        let name = |j: &Job| self.image(j.design).map(|image| key(&image.hash, j.design, j.fidelity, j.short));
        let names: Vec<String> = w.each(jobs, name, |_, _| None)?.into_iter().collect::<Result<_, _>>()?;
        let mut verdicts: Vec<Option<Verdict>> = names.iter().map(|name| self.cache.get(name)).collect();
        let new: Vec<usize> = (0..jobs.len()).filter(|&i| verdicts[i].is_none()).collect();
        for (i, v) in new.iter().zip(self.simulate(&new.iter().map(|&i| &jobs[i]).collect::<Vec<_>>(), w)?) {
            self.cache.put(&names[*i], &v);
            verdicts[*i] = Some(v);
        }
        Ok(verdicts.into_iter().flatten().collect())
    }

    fn simulate(&self, jobs: &[&Job], w: &mut Watch) -> Result<Vec<Verdict>, Diags> {
        let cancel = w.cancel;
        let mut tasks: Vec<(usize, Vec<&Scenario>)> = Vec::new();
        for (i, j) in jobs.iter().enumerate() {
            let mut scenarios: Vec<&Scenario> = j.design.scenarios.iter().collect();
            // Cheap ones first: whoever fails there is spared the others.
            scenarios.sort_by(|a, b| (a.duration * a.nodes as f64).total_cmp(&(b.duration * b.nodes as f64)));
            match j.short {
                true => tasks.push((i, scenarios)),
                // Nothing to spare: side by side, the long ones first so that nobody
                // waits for them at the end.
                false => tasks.extend(scenarios.into_iter().rev().map(|s| (i, vec![s]))),
            }
        }
        let name = |(_, scenarios): &(usize, Vec<&Scenario>)| match scenarios[..] {
            [sc] => sc.name.clone(),
            _ => "all scenarios of a variant".into(),
        };
        let done = w.each_named("the scenarios", &tasks, name, |(i, scenarios)| self.trial(jobs[*i], scenarios, cancel), |_, _, _| None)?;
        let mut parts: Vec<Vec<Ran>> = jobs.iter().map(|_| Vec::new()).collect();
        for ((i, _), ran) in tasks.iter().zip(done) {
            parts[*i].push(ran.ok_or_else(interrupted)?);
        }
        Ok(jobs.iter().zip(parts).map(|(j, ran)| together(j.design, ran)).collect())
    }

    /// `None` when interrupted.
    fn trial(&self, j: &Job, scenarios: &[&Scenario], cancel: &AtomicBool) -> Option<Ran> {
        // A simulator that gives up has not shown that the variant works.
        self.scenarios(j, scenarios, cancel).unwrap_or_else(|e| Some(Ran::Broken(e)))
    }

    fn scenarios(&self, j: &Job, scenarios: &[&Scenario], cancel: &AtomicBool) -> Result<Option<Ran>, Diag> {
        let d = j.design;
        let image = self.image(d)?;
        let mut whole: Vec<SimReport> = Vec::new();
        let mut busiest: f64 = 0.0;
        for (i, sc) in scenarios.iter().enumerate() {
            let mut s = Session::start(image, d, &SessionOptions { fidelity: j.fidelity, nodes: sc.nodes, chain: sc.chain })?;
            if let Some(pace) = self.pace {
                mistrust(&mut s, pace, false)?;
            }
            s.begin(d, sc, &RunOptions::default())?;
            let mut pace = Pace { step: 1e-3, start: s.now(), seconds: Seconds::of(d, None), cancel };
            let looks = if j.short { LOOKS } else { 1 };
            for look in 1..=looks {
                if !pace.go(&mut s, sc.duration * look as f64 / looks as f64)? {
                    return Ok(None);
                }
                if look < looks
                    && let Some(v) = lost(d, &whole, Some(&pace.report(&mut s)?))
                {
                    return Ok(Some(Ran::Lost(v)));
                }
            }
            whole.push(pace.report(&mut s)?);
            busiest = busiest.max(s.pace()?);
            if j.short
                && i + 1 < scenarios.len()
                && let Some(v) = lost(d, &whole, None)
            {
                return Ok(Some(Ran::Lost(v)));
            }
        }
        Ok(Some(Ran::Whole(whole, busiest)))
    }
}

/// How scenarios ended.
enum Ran {
    /// And the pace of the busiest.
    Whole(Vec<SimReport>, f64),
    /// Cut short: the variant cannot hold any more.
    Lost(Verdict),
    Broken(Diag),
}

fn together(d: &Design, ran: Vec<Ran>) -> Verdict {
    let mut whole: Vec<SimReport> = Vec::new();
    let mut busiest: f64 = 0.0;
    for r in ran {
        match r {
            Ran::Whole(more, pace) => {
                whole.extend(more);
                busiest = busiest.max(pace);
            }
            Ran::Lost(v) => return v,
            Ran::Broken(e) => return Verdict::failed(d, e),
        }
    }
    // As the source has them, for messages.
    whole.sort_by_key(|r| d.scenarios.iter().position(|s| s.name == r.scenario));
    Verdict { pace: busiest, ..judge(d, &whole) }
}

/// Lets time pass in steps that are short for whoever waits.
struct Pace<'a> {
    /// Simulated seconds.
    step: f64,
    /// When the scenario began.
    start: f64,
    /// The worst second of every part counts, as in every other run.
    seconds: Seconds,
    cancel: &'a AtomicBool,
}

impl Pace<'_> {
    /// What there is to say until now.
    fn report(&mut self, s: &mut Session) -> Result<SimReport, Diag> {
        let mut r = s.finish()?;
        self.seconds.note(&mut r);
        Ok(r)
    }

    /// Goes on until so many seconds after the start. False when nobody waits any more.
    fn go(&mut self, s: &mut Session, until: f64) -> Result<bool, Diag> {
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                return Ok(false);
            }
            let next = (s.now() - self.start + self.step).min(until);
            let start = Instant::now();
            self.seconds.run_until(s, self.start, next)?;
            match start.elapsed().as_millis() {
                0..50 => self.step *= 2.0,
                200.. => self.step *= 0.5,
                _ => {}
            }
            if next == until {
                return Ok(true);
            }
        }
    }
}

/// Each controller has a `board.h` of its own.
fn told_as(d: &Design, chip: PartId, name: &str) -> String {
    format!("{} {name}", d.parts[chip].path)
}

fn unread(d: &Design, all: &[Firmware]) -> BTreeSet<String> {
    let mut unread = BTreeSet::new();
    for chip in d.mcus() {
        let read = |id: PartId| all.iter().any(|f| f.chip == chip && f.value_parts.contains(&id));
        let mut add = |name: String| unread.insert(told_as(d, chip, &name));
        for (id, _) in d.real_parts().filter(|(id, _)| !read(*id)) {
            d.value_macros(id).into_iter().for_each(|name| {
                add(name);
            });
        }
        for bus in d.buses.iter().filter(|b| b.chip == chip) {
            let on_bus = |net: &Option<NetId>| bus.nets.iter().any(|(_, n)| Some(*n) == *net);
            if !d.real_parts().any(|(id, p)| read(id) && p.pins.iter().any(on_bus)) {
                add(macro_name(&format!("{}_hertz", bus.name)));
            }
        }
    }
    unread
}

fn interrupted() -> Diags {
    Diag::error("T011", "interrupted").into()
}

/// Works on another thread and stops waiting for it when nobody wants the result
/// any more. Compilers cannot be interrupted; what they still write is a cache.
fn aside<R: Send + 'static>(cancel: &AtomicBool, f: impl FnOnce() -> Result<R, Diags> + Send + 'static) -> Result<R, Diags> {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || send.send(f()));
    loop {
        match receive.recv_timeout(Duration::from_millis(50)) {
            Ok(r) => return r,
            Err(mpsc::RecvTimeoutError::Timeout) if !cancel.load(Ordering::Relaxed) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => return Err(interrupted()),
            // It ended without a result.
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(Diag::error("S010", "the build broke off").into()),
        }
    }
}
