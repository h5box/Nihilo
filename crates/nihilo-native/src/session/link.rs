//! The process behind a session: questions and answers over the socket that is
//! its standard input, and what it says on standard error.
//!
//! Once it has died or said something that cannot be understood there is no way
//! back: every further question gets the same diagnostic.

use super::wire::{Reader, Writer};
use nihilo_ir::Diag;
use serde_json::json;
use std::io::{Error, ErrorKind, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Requests of `rt/serve.c`, in its order.
#[derive(Clone, Copy, Debug)]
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
    EveryPulse,
}

/// First byte of an answer.
const DONE: u8 = 0;
const BUSY: u8 = 1;
const REFUSED: u8 = 2;
const UNSOLVED: u8 = 3;
const STUCK: u8 = 4;

/// Standard error is emptied at least so often.
const PAUSE: Duration = Duration::from_millis(50);
/// A process whose line is dead has so much time to end by itself.
const GRACE: Duration = Duration::from_secs(3);
/// So many bytes of it are kept.
const WORDS: usize = 4096;
/// Nobody does this to himself.
const KILL: i32 = 9;
const CHUNK: usize = 1 << 18;

pub struct Answer {
    /// Picoseconds.
    pub now: u64,
    pub body: Vec<u8>,
}

pub struct Link {
    child: Child,
    wire: UnixStream,
    stderr: UnixStream,
    words: Vec<u8>,
    /// It is given up after saying nothing for so long.
    silence: Duration,
    dead: Option<Diag>,
}

impl Link {
    pub fn open(exe: &Path, silence: Duration) -> Result<Link, Diag> {
        Link::spawn(exe, silence).map_err(|e| Diag::error("S021", format!("cannot start `{}`: {e}", exe.display())))
    }

    fn spawn(exe: &Path, silence: Duration) -> Result<Link, Error> {
        let (wire, its_wire) = UnixStream::pair()?;
        let (stderr, its_stderr) = UnixStream::pair()?;
        wire.set_read_timeout(Some(PAUSE))?;
        wire.set_write_timeout(Some(PAUSE))?;
        stderr.set_nonblocking(true)?;
        let mut command = Command::new(exe);
        command.stdin(OwnedFd::from(its_wire)).stdout(Stdio::null()).stderr(OwnedFd::from(its_stderr));
        Ok(Link { child: command.spawn()?, wire, stderr, words: Vec::new(), silence, dead: None })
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
        let mut since = Instant::now();
        while !bytes.is_empty() {
            match self.wire.write(bytes) {
                Ok(count) => {
                    bytes = &bytes[count..];
                    since = Instant::now();
                }
                Err(e) => self.wait(since, e)?,
            }
        }
        Ok(())
    }

    fn receive(&mut self, count: usize) -> Result<Vec<u8>, Diag> {
        let mut bytes = Vec::new();
        let mut since = Instant::now();
        while bytes.len() < count {
            let have = bytes.len();
            bytes.resize(count.min(have + CHUNK), 0);
            let got = self.wire.read(&mut bytes[have..]);
            bytes.truncate(have + *got.as_ref().unwrap_or(&0));
            match got {
                Ok(0) => return Err(self.died()),
                Ok(_) => since = Instant::now(),
                Err(e) => self.wait(since, e)?,
            }
        }
        Ok(bytes)
    }

    /// Nothing came and nothing went, for the reason `e`.
    fn wait(&mut self, since: Instant, e: Error) -> Result<(), Diag> {
        self.listen();
        let pause = matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted);
        if !pause || matches!(self.child.try_wait(), Ok(Some(_))) {
            return Err(self.died());
        }
        if since.elapsed() < self.silence {
            return Ok(());
        }
        let why = format!("the simulation has said nothing for {} s", self.silence.as_secs_f64());
        Err(self.bury(&why, false))
    }

    /// Takes what is there of standard error and keeps the end of it.
    fn listen(&mut self) {
        let mut some = [0; WORDS];
        while let Ok(count @ 1..) = self.stderr.read(&mut some) {
            self.words.extend(&some[..count]);
            let surplus = self.words.len().saturating_sub(WORDS);
            self.words.drain(..surplus);
        }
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
        let how = status.map(|s| match (s.signal(), s.code()) {
            (Some(n), _) => format!("signal {n}"),
            (_, code) => format!("exit code {}", code.unwrap_or(0)),
        });
        let said = String::from_utf8_lossy(&self.words);
        let last = said.lines().rev().map(str::trim).find(|l| !l.is_empty());
        let about = match (last, &how) {
            (Some(last), _) => format!("{why}: {last}"),
            (None, Some(how)) => format!("{why} ({how})"),
            (None, None) => why.to_string(),
        };
        let mut diag = Diag::error("S021", about).data(json!({ "exit": how, "stderr": said }));
        if status.and_then(|s| s.signal()) == Some(KILL) && last.is_none() {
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
