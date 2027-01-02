//! The process behind a session: questions and answers over the line of `line.rs`,
//! and what it says on standard error.
//!
//! Once it has died or said something that cannot be understood there is no way
//! back: every further question gets the same diagnostic.

use super::line::{Line, signal};
use super::wire::{Reader, Writer};
use crate::host::{Host, taken_help};
use nihilo_ir::Diag;
use serde_json::json;
use std::io::{Error, ErrorKind};
use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// Requests of `rt/serve.c`, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Start,
    Run,
    Begin,
    Finish,
    Act,
    Inject,
    Hold,
    Break,
    Volts,
    Snapshot,
    Restore,
    Report,
    Forget,
    Allow,
    Worked,
    Counts,
    Hear,
    Motion,
    Move,
    Knobs,
    Params,
    Memory,
    EveryPulse,
    Heat,
    Glow,
}

/// First byte of an answer.
const DONE: u8 = 0;
const BUSY: u8 = 1;
const REFUSED: u8 = 2;
const UNSOLVED: u8 = 3;
const STUCK: u8 = 4;

/// Standard error is emptied at least so often.
pub const PAUSE: Duration = Duration::from_millis(50);
/// A process whose line is dead has so much time to end by itself.
const GRACE: Duration = Duration::from_secs(3);
/// A process that computes for long without coming to its line sends this there, see `on_tick` in `rt/serve.c`, and once
/// more after each so many seconds of its own time. However little of a crowded machine it gets, it is not taken for dead.
const BEAT: u8 = 0x16;
const EVERY: f64 = 0.25;
/// So many bytes of it are kept.
pub const WORDS: usize = 4096;
/// Nobody does this to himself.
const KILL: i32 = 9;
pub const CHUNK: usize = 1 << 18;

pub struct Answer {
    /// Picoseconds.
    pub now: u64,
    pub body: Vec<u8>,
}

/// How long nothing has come, and how much it has computed meanwhile, in beats.
struct Quiet {
    begun: Instant,
    since: Instant,
    beats: usize,
}

impl Quiet {
    fn now() -> Quiet {
        Quiet { begun: Instant::now(), since: Instant::now(), beats: 0 }
    }
}

pub struct Link {
    child: Child,
    line: Line,
    words: Vec<u8>,
    /// It is given up after saying nothing for so long, or after computing for so long without an answer.
    silence: Duration,
    dead: Option<Diag>,
}

impl Link {
    pub fn open(exe: &Path, silence: Duration) -> Result<Link, Diag> {
        Host::here().patiently(|| Link::spawn(exe, silence)).map_err(|e| {
            let d = Diag::error("S021", format!("cannot start `{}`: {e}", exe.display()));
            taken_help(&e, exe).into_iter().fold(d, Diag::help)
        })
    }

    fn spawn(exe: &Path, silence: Duration) -> Result<Link, Error> {
        let (child, line) = Line::to(Command::new(exe))?;
        Ok(Link { child, line, words: Vec::new(), silence, dead: None })
    }

    pub fn process(&self) -> u32 {
        self.child.id()
    }

    pub fn ask(&mut self, what: Request, payload: &[u8]) -> Result<Answer, Diag> {
        if let Some(d) = &self.dead {
            return Err(d.clone());
        }
        let mut head = Writer::default();
        head.u32(payload.len() + 1);
        head.u8(what as u8);
        self.send(&head.0)?;
        self.send(payload)?;
        self.answer()
    }

    /// Also the first thing the runtime says, unasked.
    pub fn answer(&mut self) -> Result<Answer, Diag> {
        loop {
            let head = self.receive(13)?;
            let mut r = Reader(&head);
            let (length, what, now) = (r.u32().unwrap_or(0) as usize, r.u8().unwrap_or(0), r.u64().unwrap_or(0));
            let Some(length) = length.checked_sub(9).filter(|_| what <= STUCK) else { return Err(self.distrust()) };
            let body = self.receive(length)?;
            let code = match what {
                DONE => return Ok(Answer { now, body }),
                BUSY => continue,
                REFUSED => "S022",
                UNSOLVED => "S020",
                _ => "S023",
            };
            return Err(Diag::error(code, String::from_utf8_lossy(&body)));
        }
    }

    /// Its answer makes no sense, so nothing it says is worth anything.
    pub fn distrust(&mut self) -> Diag {
        self.bury("the simulation answered nonsense", false)
    }

    fn send(&mut self, mut bytes: &[u8]) -> Result<(), Diag> {
        let mut quiet = Quiet::now();
        while !bytes.is_empty() {
            match self.line.write(bytes) {
                Ok(count) => {
                    bytes = &bytes[count..];
                    quiet = Quiet::now();
                }
                Err(e) => self.wait(&mut quiet, e)?,
            }
        }
        Ok(())
    }

    fn receive(&mut self, count: usize) -> Result<Vec<u8>, Diag> {
        let mut bytes = Vec::new();
        let mut quiet = Quiet::now();
        while bytes.len() < count {
            let have = bytes.len();
            bytes.resize(count.min(have + CHUNK), 0);
            let got = self.line.read(&mut bytes[have..]);
            bytes.truncate(have + *got.as_ref().unwrap_or(&0));
            match got {
                Ok(0) => return Err(self.died()),
                Ok(_) => quiet = Quiet::now(),
                Err(e) => self.wait(&mut quiet, e)?,
            }
        }
        Ok(bytes)
    }

    /// Nothing came and nothing went, for the reason `e`.
    fn wait(&mut self, quiet: &mut Quiet, e: Error) -> Result<(), Diag> {
        let beats = self.listen();
        let pause = matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted);
        if !pause || matches!(self.child.try_wait(), Ok(Some(_))) {
            return Err(self.died());
        }
        if beats > 0 {
            (quiet.since, quiet.beats) = (Instant::now(), quiet.beats + beats);
        }
        let most = self.silence.as_secs_f64();
        // A model may print this byte as well, but nobody computes for longer than it has been.
        if (quiet.beats as f64 * EVERY).min(quiet.begun.elapsed().as_secs_f64()) >= most {
            return Err(self.bury(&format!("the simulation has computed for {most} s without a word"), false));
        }
        if quiet.since.elapsed() < self.silence {
            return Ok(());
        }
        Err(self.bury(&format!("the simulation has said nothing for {most} s"), false))
    }

    /// Takes what is there of standard error and keeps the end of it. How often its heart has beaten.
    fn listen(&mut self) -> usize {
        let (mut some, mut beats) = ([0; WORDS], 0);
        while let Ok(count @ 1..) = self.line.complaints(&mut some) {
            let had = self.words.len();
            self.words.extend(some[..count].iter().filter(|byte| **byte != BEAT));
            beats += had + count - self.words.len();
            let surplus = self.words.len().saturating_sub(WORDS);
            self.words.drain(..surplus);
        }
        beats
    }

    /// The line is dead. That comes a little before the end of a process, unless it
    /// only hung up.
    fn died(&mut self) -> Diag {
        let start = Instant::now();
        while start.elapsed() < GRACE {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return self.bury("the simulation died", true);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        self.bury("the simulation hung up", false)
    }

    fn bury(&mut self, why: &str, by_itself: bool) -> Diag {
        let _ = self.child.kill();
        let status = self.child.wait().ok().filter(|_| by_itself);
        self.listen();
        let how = status.map(|s| match (signal(s), s.code().unwrap_or(0)) {
            (Some(n), _) => format!("signal {n}"),
            // Windows gives a crash as a number like 0xC0000005.
            (_, code @ ..0) => format!("exit code {code:#x}"),
            (_, code) => format!("exit code {code}"),
        });
        let said = String::from_utf8_lossy(&self.words);
        let last = said.lines().rev().map(str::trim).find(|l| !l.is_empty());
        let about = match (last, &how) {
            (Some(last), _) => format!("{why}: {last}"),
            (None, Some(how)) => format!("{why} ({how})"),
            (None, None) => why.to_string(),
        };
        let mut diag = Diag::error("S021", about).data(json!({ "exit": how, "stderr": said }));
        if status.and_then(signal) == Some(KILL) && last.is_none() {
            diag =
                diag.help("something outside has killed it, usually the system because memory ran out: let fewer programs run beside it");
        }
        self.dead = Some(diag.clone());
        diag
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
