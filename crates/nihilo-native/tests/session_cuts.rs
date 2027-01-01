//! What a run leaves behind depends neither on the pieces it is cut into nor on
//! questions and snapshots on the way.

mod fake;

use fake::Random;
use nihilo_ir::{Design, NodeReport, Scenario, SimReport};
use nihilo_native::session::Tweaks;
use nihilo_native::{Image, RunOptions, Session, Snapshot};

struct Subject {
    d: Design,
    image: Image,
    scenario: String,
    options: RunOptions,
    tweaks: Tweaks,
    /// Moments at which something happens, in seconds, by device.
    busy: Vec<f64>,
}

/// Report and state at the end, and how much work that was; host time is nobody's business.
type Outcome = (SimReport, Vec<u8>, (f64, f64));

fn outcome(s: &mut Session) -> Outcome {
    let mut r = s.finish().unwrap();
    r.host_seconds = 0.0;
    (r, s.snapshot().unwrap().bytes().unwrap().to_vec(), s.worked().unwrap())
}

fn same(a: &Outcome, b: &Outcome, what: &str) {
    for (x, y) in a.0.checks.iter().zip(&b.0.checks) {
        assert_eq!(x, y, "{what}");
    }
    assert!(a.0 == b.0, "{what}: the reports differ");
    // Whoever is given up after so much work is given up at the same moment.
    if a.2.1 == b.2.1 {
        assert_eq!(a.2, b.2, "{what}: work and since when");
    }
    let differs = a.1.iter().zip(&b.1).position(|(x, y)| x != y);
    assert!(a.1 == b.1, "{what}: the states differ, first at {differs:?} of {} and {}", a.1.len(), b.1.len());
}

impl Subject {
    fn new(scenario: &str) -> Subject {
        Subject::of(fake::bench(fake::EVERYTHING, Some(fake::program("chaos", &[]))), scenario, 0.0017)
    }

    fn of((d, image): (Design, Image), scenario: &str, frames_every: f64) -> Subject {
        let options = RunOptions { waves: (1..d.nets.len()).collect(), frames_every: Some(frames_every), ..RunOptions::default() };
        let mut subject = Subject { d, image, scenario: scenario.into(), options, tweaks: Tweaks::default(), busy: Vec::new() };
        let sc = subject.sc();
        let mut s = fake::witnessed(&subject.image, &subject.d, sc);
        s.begin(&subject.d, sc, &subject.options).unwrap();
        s.run_until(sc.duration).unwrap();
        let seen = s.seen().unwrap();
        subject.busy = seen.iter().flatten().map(|e| e.at as f64 / 1e12).collect();
        subject
    }

    fn sc(&self) -> &Scenario {
        fake::scenario(&self.d, &self.scenario)
    }

    /// With a tenth of the room that the curves need, and hardly any for pictures.
    fn tight(mut self) -> Subject {
        self.options.frames_every = Some(20e-6);
        let nodes = |s: &Subject| {
            let mut whole = s.begun();
            whole.run_until(s.end()).unwrap();
            whole.finish().unwrap().nodes
        };
        let points = |n: &NodeReport| n.waves.iter().map(|w| w.points.len()).sum::<usize>();
        let least = nodes(&self).iter().map(points).min().unwrap();
        self.tweaks.tight = (4 << 20) * 10 / least;
        for n in nodes(&self) {
            assert!(points(&n) <= least / 10 + 1, "{} points of {least}", points(&n));
        }
        self
    }

    fn idle(&self) -> Session {
        Session::start_with(&self.image, &self.d, &fake::options(self.sc()), &self.tweaks).unwrap()
    }

    fn begun(&self) -> Session {
        let mut s = self.idle();
        s.begin(&self.d, self.sc(), &self.options).unwrap();
        s
    }

    fn end(&self) -> f64 {
        self.sc().duration
    }

    /// Anywhere, or within a picosecond of something that happens.
    fn moment(&self, r: &mut Random) -> f64 {
        match r.below(4) {
            0 => r.below(1 << 40) as f64 / (1u64 << 40) as f64 * self.end(),
            _ => (*r.pick(&self.busy) + (r.below(3) as f64 - 1.0) * 1e-12).clamp(0.0, self.end()),
        }
    }

    /// Goes to `to` in up to `most` steps, with a question here and there.
    fn stroll(&self, s: &mut Session, to: f64, most: u64, r: &mut Random) {
        let mut stops: Vec<f64> = (0..r.below(most + 1)).map(|_| self.moment(r)).filter(|t| *t >= s.now() && *t <= to).collect();
        stops.sort_by(f64::total_cmp);
        for t in stops {
            s.run_until(t).unwrap();
            match r.below(100) {
                0 => drop(s.report().unwrap()),
                1 => drop(s.finish().unwrap()),
                2 => drop(s.snapshot().unwrap()),
                3 => drop(s.counts().unwrap()),
                4 => drop(s.stimuli(r.below(self.sc().nodes as u64) as usize).unwrap()),
                5 => drop(s.batteries(0).unwrap()),
                6 => drop(s.worked().unwrap()),
                7..=13 => drop(s.volts(r.below(self.sc().nodes as u64) as usize, r.below(self.d.nets.len() as u64) as usize).unwrap()),
                14..=16 => drop(s.glow(&[0], &[t, t]).unwrap()),
                _ => {}
            }
        }
        s.run_until(to).unwrap();
    }
}

fn cuts(subject: Subject, rounds: u64, pieces: u64) {
    let mut whole = subject.begun();
    whole.run_until(subject.end()).unwrap();
    let whole = outcome(&mut whole);
    let mut r = Random(0x5eed);
    let mut marks: Vec<f64> = (0..10).map(|_| subject.moment(&mut r)).collect();
    marks.sort_by(f64::total_cmp);
    let mut at_marks: Vec<Outcome> = Vec::new();
    for round in 0..rounds {
        let mut s = subject.begun();
        for (i, t) in marks.iter().enumerate() {
            subject.stroll(&mut s, *t, pieces, &mut r);
            let here = outcome(&mut s);
            match at_marks.get(i) {
                None => at_marks.push(here),
                Some(there) => same(there, &here, &format!("round {round}, {t} s")),
            }
        }
        subject.stroll(&mut s, subject.end(), pieces, &mut r);
        same(&whole, &outcome(&mut s), &format!("round {round}, at the end"));
    }
}

#[test]
fn pieces_of_a_run() {
    cuts(Subject::new("everything"), fake::rounds(3), 2000);
}

#[test]
fn pieces_of_a_run_of_three() {
    cuts(Subject::new("chain"), fake::rounds(2), 2000);
}

#[test]
fn pieces_of_a_run_with_little_room() {
    cuts(Subject::new("everything").tight(), fake::rounds(3), 2000);
    cuts(Subject::new("chain").tight(), fake::rounds(2), 2000);
}

/// What does not concern the chip is handled while its program is under way. If the program
/// leaves for each event instead, everything is the same.
#[test]
fn events_while_the_core_is_under_way() {
    let mut r = Random(0xc0de);
    for round in 0..fake::rounds(3) {
        let seed = r.below(1 << 32) | 1;
        for scenario in ["everything", "chain"] {
            let [(seen, one), (seen_alone, alone)] = [0, 1].map(|alone| {
                let code = fake::program("chaos", &[("SEED", seed), ("ALONE", alone)]);
                let subject = Subject::of(fake::bench(fake::EVERYTHING, Some(code)), scenario, 0.0017);
                let mut s = subject.begun();
                s.run_until(subject.end()).unwrap();
                (subject.busy, outcome(&mut s))
            });
            same(&one, &alone, &format!("round {round}, {scenario}"));
            assert!(seen == seen_alone, "round {round}, {scenario}");
        }
    }
}

fn branches(subject: Subject, rounds: u64) {
    let mut whole = subject.begun();
    whole.run_until(subject.end()).unwrap();
    let whole = outcome(&mut whole);
    let mut r = Random(0xb4a9c);
    // Another test plays the same scenario with less room at the same time.
    let file = fake::own_file(&format!("{}-{}-{}.snapshot", subject.d.name, subject.scenario, subject.tweaks.tight));
    let mut other = subject.idle();
    for round in 0..rounds {
        let mut s = subject.begun();
        let t = subject.moment(&mut r);
        let about = |what: &str| format!("round {round}, {t} s, {what}");
        subject.stroll(&mut s, t, 3, &mut r);
        let kept = s.snapshot().unwrap();
        subject.stroll(&mut s, subject.end(), 3, &mut r);
        same(&whole, &outcome(&mut s), &about("after taking a snapshot"));
        for s in [&mut s, &mut other] {
            s.restore(&kept).unwrap();
            assert!((s.now() - t).abs() <= 1e-12, "{} s instead of {t} s", s.now());
            assert_eq!(s.snapshot().unwrap().bytes().unwrap(), kept.bytes().unwrap());
        }
        subject.stroll(&mut s, subject.end(), 3, &mut r);
        same(&whole, &outcome(&mut s), &about("restored in the same process"));
        kept.write(&file).unwrap();
        // It does not matter what the other process did before.
        subject.stroll(&mut other, subject.end(), 3, &mut r);
        other.restore(&Snapshot::read(&file).unwrap()).unwrap();
        subject.stroll(&mut other, subject.end(), 3, &mut r);
        same(&whole, &outcome(&mut other), &about("restored in another process"));
    }
}

#[test]
fn snapshots_at_any_moment() {
    branches(Subject::new("everything"), fake::rounds(12));
}

#[test]
fn snapshots_of_three_devices() {
    branches(Subject::new("chain"), fake::rounds(8));
}

#[test]
fn snapshots_with_little_room() {
    branches(Subject::new("everything").tight(), fake::rounds(12));
}

/// The real thing: firmware, circuit and models of the example.
#[test]
fn pieces_of_the_example() {
    if let Some(device) = fake::example() {
        cuts(Subject::of(device, "boot", 0.017), fake::rounds(1), 300);
    }
}

#[test]
fn snapshots_of_the_example() {
    if let Some(device) = fake::example() {
        branches(Subject::of(device, "boot", 0.017), fake::rounds(2));
    }
}

#[test]
fn devices_in_any_order() {
    let subject = Subject::new("chain");
    let sc = subject.sc();
    let mut outcomes = [false, true].map(|backwards| {
        let tweaks = Tweaks { backwards, ..subject.tweaks };
        let mut s = Session::start_with(&subject.image, &subject.d, &fake::options(sc), &tweaks).unwrap();
        s.begin(&subject.d, sc, &subject.options).unwrap();
        s.run_until(sc.duration).unwrap();
        outcome(&mut s)
    });
    let [a, b] = &mut outcomes;
    same(a, b, "forwards and backwards");
}
