//! Whether a device says something by itself now and then. A scenario that promises of a part of its time that a word does not come
//! finds it kept by chance between two of them, so the device is listened to for longer while nothing happens to it.

use super::attack::{CONNECTED, Start};
use super::bench::Run;
use super::device::{Feed, untouched};
use super::proof::{FOLLOWS_AMBIENT, Held, Proof};
use super::stand::Stand;
use crate::Watch;
use nihilo_ir::*;
use nihilo_native::RunOptions;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// As long as the scenario takes, but at least and at most so long, s.
const LISTENS: [f64; 2] = [60.0, 300.0];
/// No longer than until so much was computed, in the unit of [`nihilo_native::Session::allow`]: about five minutes of a processor. A
/// count and no time, for what is heard must not hang on the computer. Every scenario is listened to for its own length all the same.
pub const WORK: f64 = 2.4e10;
/// So often it is asked how much that was, s.
const STEP: f64 = 0.1;

/// What a scenario finds when it begins: what was set that is not so anyway, and the air.
type Found = (Vec<(PartId, String, u64)>, u64);

fn found(d: &Design, feeds: &[Feed], p: &Proof) -> Found {
    // Supplies were set when the device came to work, and a temperature that was set no longer follows the air.
    let may_differ = |part: PartId, name: &str| name == FOLLOWS_AMBIENT || name == CONNECTED || feeds.iter().any(|f| f.part == part);
    let set = p.found().iter().filter(|(part, name, v)| may_differ(*part, name) || *v != untouched(d, *part, name));
    (set.map(|(part, name, v)| (*part, name.clone(), v.to_bits())).collect(), p.scenario.ambient_c.to_bits())
}

fn wanted(p: &Proof) -> f64 {
    p.seconds().clamp(LISTENS[0], LISTENS[1])
}

/// What came to the terminals and displays of every device until so many seconds after it was left alone.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    until: f64,
    texts: Vec<String>,
}

impl Heard {
    fn says(&self, path: &str, text: &str) -> bool {
        self.texts.iter().any(|t| t.strip_prefix(path).and_then(|t| t.strip_prefix('\n')).is_some_and(|t| t.contains(text)))
    }
}

/// What was heard of a device in one state: at each of the moments that somebody asked for, and where it ended.
pub struct Listened {
    found: Found,
    heard: Vec<Heard>,
}

impl Listened {
    /// What a scenario of this length may take for all that the device says. None if it was not listened to for long enough.
    fn so_far(&self, p: &Proof) -> Option<&Heard> {
        let exactly = self.heard.iter().find(|h| h.until == wanted(p));
        exactly.or(self.heard.last().filter(|h| h.until < wanted(p) && h.until >= p.seconds()))
    }
}

/// Scenarios that find the device in the same state: it is listened to once for all of them.
struct Ear<'p> {
    found: Found,
    all: Vec<&'p Proof>,
    /// Milliseconds that were heard so far.
    far: AtomicU64,
}

impl Ear<'_> {
    fn name(&self) -> String {
        let like = match self.all.len() {
            1 => String::new(),
            n => format!(" and {} that begin{} alike", n - 1, if n == 2 { "s" } else { "" }),
        };
        let most = self.all.iter().map(|p| wanted(p)).fold(0.0, f64::max);
        format!("{}{like}: {:.1} s of {most} s", self.all[0].scenario.name, self.far.load(Relaxed) as f64 / 1e3)
    }

    /// `busy` is called where somebody who listens alone would have stopped.
    fn listen(&self, d: &Design, run: &mut Run, work: f64, busy: impl Fn(&mut Run) -> Result<(), Diag>) -> Result<Vec<Heard>, Diag> {
        let mut moments: Vec<f64> = self.all.iter().map(|p| wanted(p)).collect();
        moments.sort_by(f64::total_cmp);
        moments.dedup();
        let longest = moments.last().copied().unwrap_or(0.0);
        let least = self.all.iter().map(|p| p.seconds()).fold(0.0, f64::max);
        self.all.iter().try_for_each(|p| p.rest(run, &[]))?;
        run.begin(d, &self.all[0].quiet(longest), &RunOptions::default())?;
        let (begun, before) = (run.s.now(), run.s.worked()?.0);
        let (mut out, mut step, mut at) = (Vec::new(), 0u32, 0.0);
        while at < longest {
            let tick = STEP * f64::from(step + 1);
            at = moments.iter().copied().find(|m| *m > at).unwrap_or(longest).min(tick);
            step += u32::from(at == tick);
            run.until(begun + at)?;
            self.far.store((at * 1e3) as u64, Relaxed);
            let ends = at < longest && at >= least && run.s.worked()?.0 - before >= work;
            if ends || moments.contains(&at) {
                let of = |n: NodeReport| n.consoles.into_iter().map(|(path, text)| format!("{path}\n{text}"));
                out.push(Heard { until: at, texts: run.s.report()?.into_iter().flat_map(of).collect() });
                busy(run)?;
            }
            if ends {
                break;
            }
        }
        Ok(out)
    }
}

impl Stand<'_> {
    /// Notes of the promises of a silence which of them an undisturbed device at work keeps wherever the scenario begins, by what it says
    /// while nothing happens to it: a word that comes by itself now and then stays away for a while by chance only.
    pub fn hear_out(&self, proofs: &mut [Proof], w: &mut Watch) -> Result<(), Diags> {
        let d = &self.bench.d;
        let mut known = self.heard.lock().unwrap_or_else(|e| e.into_inner());
        let mut ears: Vec<Ear> = Vec::new();
        for p in proofs.iter().filter(|p| p.times_a_silence()) {
            let found = found(d, &self.feeds, p);
            if known.iter().any(|l| l.found == found && l.so_far(p).is_some()) {
                continue;
            }
            match ears.iter_mut().find(|e| e.found == found) {
                Some(ear) => ear.all.push(p),
                None => ears.push(Ear { found, all: vec![p], far: AtomicU64::new(0) }),
            }
        }
        let busy = |run: &mut Run| {
            self.bench.was_busy(run.s.pace()?);
            Ok(())
        };
        let one = |ear: &Ear| self.undisturbed(Start::Working(0.0), |run| ear.listen(d, run, self.ear_work, busy));
        let heard = w.each_of_few("listening to the undisturbed device", &ears, Ear::name, one)?;
        for (ear, heard) in ears.into_iter().zip(heard) {
            known.push(Listened { found: ear.found, heard: heard? });
        }
        for p in proofs.iter_mut().filter(|p| p.times_a_silence()) {
            let found = found(d, &self.feeds, p);
            let Some(heard) = known.iter().filter(|l| l.found == found).find_map(|l| l.so_far(p)) else { continue };
            let says = |t: Option<(PartId, &str)>| t.is_some_and(|(part, text)| heard.says(&d.parts[part].path, text));
            let said: Vec<bool> = p.timed_silences().map(says).collect();
            p.again.iter_mut().zip(&said).filter(|(_, said)| **said).for_each(|(held, _)| *held = Held::No);
            // Whoever was heard to say it needs no longer look.
            let open: Vec<String> =
                p.timed_silences().zip(&said).filter(|(_, said)| !**said).filter_map(|(t, _)| Some(t?.1.to_string())).collect();
            p.cut_short_ear = (heard.until < wanted(p) && !open.is_empty()).then(|| Unheard {
                seconds: (heard.until * 10.0).round() / 10.0,
                wanted: wanted(p),
                words: open.into_iter().fold(Vec::new(), |mut all, t| {
                    if !all.contains(&t) {
                        all.push(t);
                    }
                    all
                }),
            });
        }
        Ok(())
    }
}

/// Words of which nobody knows whether the device says them by itself now and then, for it was listened to for so short a time.
#[derive(Clone, Debug, PartialEq)]
pub struct Unheard {
    pub seconds: f64,
    pub wanted: f64,
    pub words: Vec<String>,
}

/// That of all scenarios by which somebody is judged.
pub fn told<'p>(all: impl Iterator<Item = &'p Proof>) -> Option<Diag> {
    let mut short: Vec<(&str, &Unheard)> = all.filter_map(|p| Some((p.scenario.name.as_str(), p.cut_short_ear.as_ref()?))).collect();
    short.sort_by(|a, b| a.0.cmp(b.0));
    short.dedup_by(|a, b| a.0 == b.0);
    let one = |(name, u): &(&str, &Unheard)| {
        let words = u.words.iter().map(|t| format!("\"{t}\"")).collect::<Vec<_>>().join(", ");
        format!("`{name}` ({} s of {} s) {words}", u.seconds, u.wanted)
    };
    let text = format!(
        "the undisturbed device takes so much computing that nobody listened for long whether it says by itself now and then what these \
         promise it does not: {}",
        short.iter().map(one).collect::<Vec<_>>().join(", ")
    );
    let help = "an attack that is blamed for one of these words may be innocent: play a longer scenario in which nothing happens, \
                `nihilo sim NAME`, and look whether the word comes";
    let data =
        |(name, u): &(&str, &Unheard)| serde_json::json!({ "scenario": name, "seconds": u.seconds, "wanted": u.wanted, "words": u.words });
    let data = serde_json::json!({ "scenarios": short.iter().map(data).collect::<Vec<_>>() });
    (!short.is_empty()).then(|| Diag::note("R031", text).help(help).data(data))
}

#[cfg(test)]
mod tests {
    use super::super::bench::Bench;
    use super::super::device::Surface;
    use super::*;
    use nihilo_lang::{Project, compile};
    use nihilo_native::{build_firmware, build_with};
    use std::process::Command;
    use std::sync::atomic::AtomicBool;

    /// It says after 4 s and then every 5.5 s that all is well. The first two scenarios and the last find the same.
    const STORIES: &str = "scenario work for 700ms {
    expect term never \"well\" to 300ms
    expect term never \"fire\" to 300ms
}
scenario pressed for 1.5s {
    at 1s press sw for 75ms
    expect term never \"well\" to 1s
}
scenario cold for 500ms {
    ambient 5C
    expect term never \"well\" to 300ms
}
scenario open for 500ms {
    expect volts V3V3 3V..3.6V from 300ms
}
scenario long for 70s {
    expect term never \"well\" to 300ms
}
";

    /// What is heard with so much work, by scenario, and how often somebody listened.
    fn heard(work: f64, names: &[&str]) -> (Vec<Proof>, usize, Vec<Vec<Heard>>) {
        let mut p = Project::detached();
        p.root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/listens");
        p.manifest.device.firmware = vec!["fw/main.c".into()];
        p.manifest.device.defines = [("SAYS_THAT_ALL_IS_WELL".to_string(), "1".to_string())].into();
        p.overlay.insert("fw/main.c".into(), include_str!("../../tests/redteam/patient.c").into());
        let hardware = include_str!("../../tests/redteam/healthy.nhl");
        let text = hardware[..hardware.find("scenario work").unwrap()].to_string() + STORIES;
        p.overlay.insert(p.manifest.device.hardware.clone(), text);
        let c = compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let (cancel, feeds) = (AtomicBool::new(false), Surface::of(&d).feeds);
        let image = build_with(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
        let bench = Bench::new(d.clone(), image, 1, None, &cancel);
        let proofs: Vec<Proof> = names
            .iter()
            .map(|n| {
                let mut p = Proof::new(&d, d.scenarios.iter().find(|s| s.name == *n).unwrap(), &feeds);
                p.again = vec![Held::Yes; p.scenario.expects.len()];
                p
            })
            .collect();
        let mut stand = Stand::new(bench, feeds, proofs[0].clone(), Vec::new(), &[]).unwrap();
        stand.ear_work = work;
        let mut w = Watch { progress: &mut |_| {}, cancel: &cancel };
        let mut all = proofs;
        // In two goes, as the judge comes before the others.
        let (first, rest) = all.split_at_mut(1);
        stand.hear_out(first, &mut w).unwrap();
        stand.hear_out(rest, &mut w).unwrap();
        let heard = stand.heard.into_inner().unwrap();
        (all, heard.len(), heard.into_iter().map(|l| l.heard).collect())
    }

    #[test]
    fn a_device_that_costs_little_is_heard_out() {
        let (all, times, _) = heard(WORK, &["work", "pressed", "cold", "open"]);
        assert_eq!(all[0].again, [Held::No, Held::Yes]);
        assert_eq!((&all[1].again[..], &all[2].again[..], &all[3].again[..]), (&[Held::No][..], &[Held::No][..], &[Held::Yes][..]));
        // `cold` is in other air, and `open` promises no silence.
        assert_eq!(times, 2);
        assert!(all.iter().all(|p| p.cut_short_ear.is_none()) && told(all.iter()).is_none());
    }

    /// The same when somebody else waits for more: none hears more than it would alone.
    #[test]
    fn together_as_alone() {
        let (together, times, all) = heard(f64::INFINITY, &["open", "long", "work"]);
        let (alone, _, one) = heard(f64::INFINITY, &["open", "work"]);
        assert_eq!((&together[2].again, times), (&alone[1].again, 1));
        assert_eq!(all[0].iter().map(|h| h.until).collect::<Vec<_>>(), [60.0, 70.0]);
        assert!(all[0][0] == one[0][0] && all[0][1] != one[0][0]);
    }

    /// Too dear to be heard for a minute: each at least for as long as its scenario, and whoever reads the report is told.
    #[test]
    fn a_device_that_costs_much() {
        let (all, _, _) = heard(1.0, &["work", "pressed"]);
        assert!(all.iter().all(|p| p.again.iter().all(|h| *h == Held::Yes)));
        let d = told(all.iter()).unwrap();
        assert_eq!((d.code.as_str(), d.severity), ("R031", Severity::Note));
        assert_eq!(
            d.data["scenarios"],
            serde_json::json!([
                { "scenario": "pressed", "seconds": 1.5, "wanted": 60.0, "words": ["well"] },
                { "scenario": "work", "seconds": 0.7, "wanted": 60.0, "words": ["well", "fire"] },
            ])
        );
        assert!(d.message.contains("`work` (0.7 s of 60 s) \"well\", \"fire\""), "{}", d.message);
    }

    const ENDS: &str = "it ends:";
    const SOME: f64 = 3e7;

    /// Work that is over somewhere in between, as on no board of ours.
    fn in_between() -> String {
        let (_, _, heard) = heard(SOME, &["work", "pressed", "cold"]);
        let until: Vec<f64> = heard.iter().filter_map(|h| Some(h.last()?.until)).collect();
        assert!(until.len() == 2 && until.iter().all(|t| *t > 2.0 && *t < 59.0), "{until:?}");
        let sum = nihilo_native::cc::hash(heard.iter().flatten().flat_map(|h| h.texts.iter().map(|t| t.as_bytes())));
        format!("{ENDS} {until:?} {sum}")
    }

    #[test]
    #[ignore = "one_processor_hears_as_much_as_all starts it in a process of its own"]
    fn print_where_it_ends() {
        println!("{}", in_between());
    }

    #[test]
    fn one_processor_hears_as_much_as_all() {
        let all = in_between();
        assert_eq!(in_between(), all);
        let mut alone = Command::new("taskset");
        alone.args(["-c", "0"]).arg(std::env::current_exe().unwrap());
        alone.args(["--exact", "redteam::listen::tests::print_where_it_ends", "--ignored", "--nocapture"]);
        let Ok(out) = alone.output() else {
            eprintln!("taskset is not installed: nothing to compare with");
            return;
        };
        let one = String::from_utf8(out.stdout).unwrap();
        assert!(one.contains(&all), "{one}\n{all}");
    }

    #[test]
    fn who_waits_hears_how_far_it_is() {
        let d = super::super::sample::healthy(&[]);
        let p = Proof::new(&d, &d.scenarios[0], &[]);
        let ear = Ear { found: found(&d, &[], &p), all: vec![&p, &p, &p], far: AtomicU64::new(1230) };
        assert_eq!(ear.name(), "work and 2 that begin alike: 1.2 s of 60 s");
    }
}
