//! What a simulation has answered once is not worked out again, and is exactly what it would answer.

mod fake;

use fake::Random;
use nihilo_ir::Design;
use nihilo_native::session::Keeping;
use nihilo_native::{Image, Injection, RunOptions, Session, Snapshot};
use std::fs;
use std::path::{Path, PathBuf};

struct Subject {
    d: Design,
    image: Image,
}

/// An empty place for answers.
fn place(name: &str) -> PathBuf {
    let dir = fake::own_file(name);
    let _ = fs::remove_dir_all(&dir);
    dir
}

impl Subject {
    fn new() -> Subject {
        let (d, image) = fake::bench(fake::EVERYTHING, Some(fake::program("chaos", &[])));
        assert!(image.answers.is_none(), "nobody asked for it");
        Subject { d, image }
    }

    fn kept(&self, dir: &Path, check: Option<u64>) -> Subject {
        let answers = Some(Keeping { dir: dir.to_path_buf(), check });
        Subject { d: self.d.clone(), image: Image { answers, ..self.image.clone() } }
    }

    fn session(&self) -> Session {
        fake::start(&self.image, &self.d, fake::scenario(&self.d, "everything"))
    }

    /// Does something to devices, and from step `turn` on something else, and writes down all it hears. Also gives how many processes
    /// there were, over all steps.
    fn story(&self, seed: u64, turn: usize) -> (Vec<String>, usize) {
        let sc = fake::scenario(&self.d, "everything");
        let nets = self.d.nets.len() as u64;
        let mut r = Random(seed);
        let (mut said, mut busy) = (Vec::new(), 0);
        let mut all = [self.session(), self.session()];
        let mut shots: Vec<Snapshot> = Vec::new();
        let mut lost = [false; 2];
        for step in 0..120 {
            if step == turn {
                r = Random(seed ^ 0xabcdef);
            }
            let which = r.below(2) as usize;
            let s = &mut all[which];
            // After a failure there is only the way back.
            if lost[which] && shots.is_empty() {
                (*s, lost[which]) = (self.session(), false);
            }
            let net = r.below(nets) as usize;
            let what = if lost[which] { 19 } else { r.below(20) };
            let now = s.now();
            let mut hear = |x: String| said.push(format!("{step}: {what} at {now}: {x}"));
            match what {
                0..=5 => {
                    let ways = [1e-9, 1e-6, 3e-5, 2e-4, 1.1e-3, 9e-3];
                    let done = s.run_until(now + *r.pick(&ways));
                    lost[which] = done.is_err();
                    hear(format!("{done:?}"));
                }
                6 => hear(format!("{:?}", s.begin(&self.d, sc, &RunOptions { waves: vec![net], ..RunOptions::default() }))),
                7 => {
                    let mut end = s.finish();
                    end.iter_mut().for_each(|e| e.host_seconds = 0.0);
                    hear(format!("{end:?}"));
                }
                8 => hear(format!("{:?}", s.volts(0, net))),
                9 => hear(format!("{:?}", s.report())),
                10 => hear(format!("{:?}", s.counts())),
                11 => hear(format!("{:?} {:?} {:?}", s.stimuli(0), s.batteries(0), s.worked())),
                12 => hear(format!("{:?}", s.hear())),
                13 => {
                    let volts = r.below(6) as f64;
                    let how = *r.pick(&[Injection::None, Injection::Source { volts, ohms: 1e3 }]);
                    hear(format!("{:?}", s.inject(None, net, how)));
                }
                14 => hear(format!("{:?}", s.hold_core(None, r.below(2) == 1))),
                // Not refused before the simulation has heard of it.
                15 => hear(format!("{:?}", s.peek(0, self.d.part_by_path("rtap").unwrap(), 0, 4))),
                16 => hear(format!("{:?}", s.reset_stats())),
                17 => {
                    // Hardly anything, so that some do not get on.
                    let most = *r.pick(&[1.0, 1e12]);
                    hear(format!("{:?}", s.allow(most, 0.0)));
                }
                18 => shots.push(s.snapshot().unwrap_or_else(|e| panic!("{e:?} after {said:#?}"))),
                _ if shots.is_empty() => {}
                _ => {
                    let shot = r.pick(&shots).clone();
                    lost[which] = false;
                    hear(format!("{:?}", s.restore(&shot)));
                    hear(format!("{}", s.now()));
                }
            }
            busy += all.iter().filter(|s| s.process().is_some()).count();
        }
        for s in &shots {
            said.push(format!("{:?}", nihilo_native::cc::hash([&s.bytes().unwrap()[..]])));
        }
        (said, busy)
    }
}

fn same(a: &[String], b: &[String], about: &str) {
    for (a, b) in a.iter().zip(b) {
        assert!(a == b, "{about}:\n{}\n{}", &a[..a.len().min(600)], &b[..b.len().min(600)]);
    }
    assert_eq!(a.len(), b.len(), "{about}");
}

/// Whatever is done to devices: with no answers, with none yet, with all of them, and with those of a story that went
/// another way from some step on. The last is what a change to whoever judges a device comes to.
#[test]
fn a_story_told_again() {
    let bare = Subject::new();
    let mut failed = 0;
    for seed in 1..=fake::rounds(25) {
        let dir = place("again");
        let kept = bare.kept(&dir, None);
        let (truth, _) = bare.story(seed, usize::MAX);
        failed += truth.iter().filter(|t| t.contains("S023")).count();
        same(&truth, &kept.story(seed, usize::MAX).0, &format!("{seed}, for the first time"));
        // Another program has read what is there.
        let (again, busy) = kept.story(seed, usize::MAX);
        same(&truth, &again, &format!("{seed}, again"));
        // Only the bytes of a snapshot are not kept, and what comes after something that failed.
        if !truth.iter().any(|t| t.contains("S023") || t.contains("S020")) {
            assert_eq!(busy, 0, "{seed}");
        }
        let turn = 20 + 4 * seed as usize % 90;
        same(&bare.story(seed, turn).0, &kept.story(seed, turn).0, &format!("{seed}, another way from step {turn}"));
        same(&truth, &bare.kept(&dir, Some(1)).story(seed, usize::MAX).0, &format!("{seed}, all of it checked"));
    }
    assert!(failed > 0, "no story in which a device does not get on");
}

/// An answer that is not what the simulation says is found by whoever asks again, and not believed twice.
#[test]
fn a_wrong_answer_is_found() {
    let honest = Subject::new();
    let dir = place("wrong");
    let other = fake::bench(fake::EVERYTHING, Some(fake::program("chaos", &[("SEED", 77)]))).1;
    let mut liar = honest.kept(&dir, None);
    liar.image.exe = other.exe;
    let ask = |of: &Subject| {
        let mut s = of.session();
        s.run_until(3e-3)?;
        s.report()
    };
    let (lie, truth) = (ask(&liar).unwrap(), ask(&honest).unwrap());
    assert!(lie != truth);
    assert!(ask(&honest.kept(&dir, None)).unwrap() == lie, "kept under the name of the honest one");
    let e = ask(&honest.kept(&dir, Some(1))).unwrap_err();
    assert_eq!(e.code, "S053", "{e:?}");
    assert!(e.message.contains("`Report` at 3ms") && e.message.contains(&honest.image.hash), "{e:?}");
    assert!(ask(&honest.kept(&dir, None)).unwrap() == truth);
}

/// Somebody was killed while he wrote, or the disk was full: what is not whole counts for nothing.
#[test]
fn half_a_pack() {
    let bare = Subject::new();
    let dir = place("half");
    let kept = bare.kept(&dir, None);
    let (truth, _) = bare.story(4, usize::MAX);
    kept.story(4, usize::MAX);
    let pack = fs::read_dir(dir.join(&bare.image.hash)).unwrap().next().unwrap().unwrap().path();
    let whole = fs::read(&pack).unwrap();
    let mut r = Random(9);
    for _ in 0..fake::rounds(8) {
        let mut some = whole[..r.below(whole.len() as u64) as usize].to_vec();
        if r.below(2) == 1 && !some.is_empty() {
            let at = r.below(some.len() as u64) as usize;
            some[at] ^= 1 << r.below(8);
        }
        fs::remove_dir_all(&dir).unwrap();
        fs::create_dir_all(pack.parent().unwrap()).unwrap();
        fs::write(&pack, &some).unwrap();
        same(&truth, &kept.story(4, usize::MAX).0, &format!("{} bytes of {}", some.len(), whole.len()));
    }
}

/// Many programs one after the other: each leaves a pack, and they become one.
#[test]
fn many_packs_become_one() {
    let bare = Subject::new();
    let dir = place("many");
    let kept = bare.kept(&dir, None);
    let there = || fs::read_dir(dir.join(&bare.image.hash)).unwrap().count();
    let ask = |of: &Subject, i: usize| {
        let mut s = of.session();
        s.run_until(1e-5 * i as f64).unwrap();
        s.report().unwrap()
    };
    let mut most = 0;
    for i in 1..60 {
        assert!(ask(&bare, i) == ask(&kept, i));
        most = most.max(there());
    }
    assert!((10..30).contains(&most), "{most}");
    for i in 1..60 {
        let mut s = kept.session();
        s.run_until(1e-5 * i as f64).unwrap();
        assert!(s.report().unwrap() == ask(&bare, i));
        assert_eq!(s.process(), None, "{i}");
    }
}

/// Each look is written down as what differs from the one before. Whoever looks at some of them only finds those, too.
#[test]
fn one_look_after_the_other() {
    let bare = Subject::new();
    let dir = place("looks");
    let kept = bare.kept(&dir, None);
    let looks = |of: &Subject, every: usize| {
        let mut s = of.session();
        let all = (1..=100).step_by(every).map(|i| {
            s.run_until(2e-5 * i as f64).unwrap();
            (i, format!("{:?}", s.counts().unwrap()))
        });
        let all: Vec<_> = all.collect();
        (all, s.process().is_none())
    };
    let (truth, _) = looks(&bare, 1);
    assert_eq!(looks(&kept, 1).0, truth);
    for every in [1, 7, 30] {
        let (some, nobody) = looks(&kept, every);
        assert!(some.iter().all(|(i, x)| *x == truth[i - 1].1) && nobody, "every {every}");
    }
    let pack = fs::read_dir(dir.join(&bare.image.hash)).unwrap().next().unwrap().unwrap().path();
    let (bytes, one) = (fs::metadata(&pack).unwrap().len(), {
        let alone = bare.kept(&place("look"), None);
        looks(&alone, 1000);
        let dir = fake::own_file("look").join(&bare.image.hash);
        fs::read_dir(dir).unwrap().next().unwrap().unwrap().metadata().unwrap().len()
    });
    assert!(bytes < 60 * one, "{bytes} bytes for a hundred looks, {one} for one");
}
