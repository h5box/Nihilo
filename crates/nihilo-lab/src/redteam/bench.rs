//! Devices that wait for the next attack.

use super::attack::Move;
use super::knobs::Knobs;
use crate::crew::{hurry, mistrust};
use nihilo_ir::*;
use nihilo_native::{Image, Injection, Moves, RunOptions, Session, SessionOptions, Snapshot, run_while};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering, Ordering::Relaxed};

/// Simulated seconds between two looks at whether anybody still waits: less than a
/// tenth of a second of real time even for fine runs of several devices.
const LOOK_EVERY: f64 = 0.02;

pub struct Bench<'a> {
    pub d: Design,
    image: Image,
    pub nodes: usize,
    pub chain: Option<PartId>,
    /// Of the undisturbed devices where they are busiest, see [`Session::pace`]: the bits of a
    /// number that is not negative, so that the larger bits are the larger number.
    pace: AtomicU64,
    /// Work that is given to each at once besides, for a circuit which takes more than the device by itself: the bits of a number
    /// as above.
    slack: AtomicU64,
    /// Sessions nobody uses. What they did before does not matter: whoever takes one
    /// gives it a new state.
    idle: Mutex<Vec<Session>>,
    cancel: &'a AtomicBool,
}

impl<'a> Bench<'a> {
    pub fn new(d: Design, image: Image, nodes: usize, chain: Option<PartId>, cancel: &'a AtomicBool) -> Bench<'a> {
        Bench { d, image, nodes, chain, pace: AtomicU64::new(0), slack: AtomicU64::new(0), idle: Mutex::new(Vec::new()), cancel }
    }

    /// Runs `f` on devices without any charge, before the supply comes.
    pub fn fresh<R>(&self, fidelity: Fidelity, f: impl FnOnce(&mut Run) -> Result<R, Diag>) -> Result<R, Diag> {
        self.keep(Session::start(&self.image, &self.d, &SessionOptions { fidelity, nodes: self.nodes, chain: self.chain })?, f)
    }

    /// None before anybody has watched a device.
    pub fn pace(&self) -> Option<f64> {
        Some(f64::from_bits(self.pace.load(Relaxed))).filter(|p| *p > 0.0)
    }

    /// An undisturbed device has been as busy as this.
    pub fn was_busy(&self, pace: f64) {
        self.pace.fetch_max(pace.max(0.0).to_bits(), Relaxed);
    }

    /// The same limit for one that has begun without any.
    pub fn hurries(&self, run: &mut Run) -> Result<(), Diag> {
        self.pace().map_or(Ok(()), |pace| hurry(run.s, pace, f64::from_bits(self.slack.load(Relaxed))))
    }

    /// From now on each may do so much more than its pace allows.
    pub fn give(&self, work: f64) {
        self.slack.fetch_max(work.max(0.0).to_bits(), Relaxed);
    }

    /// Runs `f` on devices in the state `from`. Who attacks them does not wait for ever.
    pub fn on<R>(&self, from: &Snapshot, f: impl FnOnce(&mut Run) -> Result<R, Diag>) -> Result<R, Diag> {
        self.begin(from, self.pace(), f)
    }

    /// The same with devices to which nobody does anything: they take the time that they need.
    pub fn undisturbed<R>(&self, from: &Snapshot, f: impl FnOnce(&mut Run) -> Result<R, Diag>) -> Result<R, Diag> {
        self.begin(from, None, f)
    }

    fn begin<R>(&self, from: &Snapshot, pace: Option<f64>, f: impl FnOnce(&mut Run) -> Result<R, Diag>) -> Result<R, Diag> {
        let waiting = self.idle.lock().unwrap_or_else(|e| e.into_inner()).pop();
        let options = SessionOptions { fidelity: Fidelity::Fast, nodes: self.nodes, chain: self.chain };
        let s = match waiting {
            Some(s) => s,
            None => Session::start(&self.image, &self.d, &options)?,
        };
        self.keep(s, |run| {
            run.s.restore(from)?;
            run.pace = pace;
            match pace {
                Some(pace) => hurry(run.s, pace, f64::from_bits(self.slack.load(Relaxed)))?,
                // The session may come from somebody who was in a hurry.
                None => run.s.allow(f64::MAX, 0.0)?,
            }
            f(run)
        })
    }

    fn keep<R>(&self, mut s: Session, f: impl FnOnce(&mut Run) -> Result<R, Diag>) -> Result<R, Diag> {
        let knobs = Knobs::of(&self.d);
        let result = f(&mut Run { s: &mut s, cancel: self.cancel, simulated: 0.0, pace: None, knobs });
        if result.as_ref().err().is_none_or(still_sound) {
            self.idle.lock().unwrap_or_else(|e| e.into_inner()).push(s);
        }
        result
    }
}

/// After these the process can go on from a snapshot.
fn still_sound(d: &Diag) -> bool {
    [INTERRUPTED, "S020", "S022", "S023"].contains(&d.code.as_str())
}

pub const INTERRUPTED: &str = "T011";

/// A session under an attack.
pub struct Run<'s> {
    pub s: &'s mut Session,
    cancel: &'s AtomicBool,
    /// Seconds so far.
    pub simulated: f64,
    /// Of the undisturbed devices, once there is a limit.
    pace: Option<f64>,
    pub knobs: Knobs,
}

impl Run<'_> {
    /// Scenario time 0 is now.
    pub fn begin(&mut self, d: &Design, sc: &Scenario, o: &RunOptions) -> Result<(), Diag> {
        let sc = self.knobs.played_here(sc);
        self.s.begin(d, &sc, o)
    }

    /// Lets the world be so, in the words of the scenarios.
    pub fn set(&mut self, part: PartId, stimulus: &str, value: f64, over: f64) -> Result<(), Diag> {
        let place = self.knobs.place(part, stimulus, value);
        self.knobs.went(part, stimulus, place);
        self.s.stimulus(None, part, stimulus, place, over)
    }

    pub fn until(&mut self, seconds: f64) -> Result<(), Diag> {
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(Diag::error(INTERRUPTED, "interrupted"));
            }
            // The clock counts picoseconds, so it may stand beside the moment asked for
            // by the last bit of the number.
            let now = self.s.now();
            let next = seconds.min(now + LOOK_EVERY);
            if next > now {
                self.s.run_until(next)?;
                self.simulated += next - now;
            }
            if next >= seconds {
                return Ok(());
            }
        }
    }

    pub fn wait(&mut self, seconds: f64) -> Result<(), Diag> {
        self.until(self.s.now() + seconds)
    }

    /// The whole scenario as `nihilo sim` plays it.
    pub fn whole(&mut self, d: &Design, sc: &Scenario) -> Result<SimReport, Diag> {
        let cancel = self.cancel;
        let still = |_: f64| if cancel.load(Ordering::Relaxed) { Err(Diag::error(INTERRUPTED, "interrupted")) } else { Ok(()) };
        self.simulated += sc.duration;
        run_while(self.s, d, sc, &RunOptions::default(), &Moves::default(), &still)
    }

    pub fn act(&mut self, m: &Move) -> Result<(), Diag> {
        match m {
            Move::Inject(net, what) => {
                if let (Injection::Sine { .. }, Some(pace)) = (what, self.pace) {
                    mistrust(self.s, pace, true)?;
                }
                self.s.inject(None, *net, *what)
            }
            Move::Set { part, stimulus, value, over } => self.set(*part, stimulus, *value, *over),
            Move::Param { part, element, param, value } => self.s.param(None, *part, element, param, *value),
            Move::Source { part, element, volts } => self.s.source(None, *part, element, *volts),
            Move::Send(part, bytes) => self.s.send(None, *part, bytes),
            Move::Ambient { celsius, over } => self.s.ambient(None, *celsius, *over),
        }
    }

    /// Makes the moves that are due until `end`, seconds after `origin`, and goes
    /// there. Returns those that are left.
    pub fn play<'m>(&mut self, origin: f64, moves: &'m [(f64, Move)], end: f64) -> Result<&'m [(f64, Move)], Diag> {
        let due = moves.iter().take_while(|(at, _)| *at <= end).count();
        for (at, m) in &moves[..due] {
            self.until(origin + at)?;
            self.act(m)?;
        }
        self.until(origin + end)?;
        Ok(&moves[due..])
    }
}
