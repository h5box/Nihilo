//! What a session asks a simulation, and what has been answered to that before.
//!
//! A simulation follows from its program and from what it is told, to the last bit, and neither from
//! the pieces that a run is cut into nor from questions on the way (`tests/session_cuts.rs`). So
//! each state has a [`Name`] made of the program and of all that led there, and each answer that of
//! the state and the question. As long as all is known there is no process. When something is not,
//! one is started and hears what was said so far before it is asked.

use super::answers::{Answers, Name, Near, Said};
use super::link::{Answer, Link, Request};
use super::wire::Reader;
use nihilo_ir::Diag;
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

/// While a process catches up, somebody looks this often whether anybody still waits, in picoseconds of the device.
const LOOK_EVERY: u64 = 20_000_000_000;

thread_local! {
    static STOP: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

/// Sessions that this thread uses give up catching up, with `T011`, once this is set.
pub fn give_up_with(stop: Option<Arc<AtomicBool>>) {
    STOP.with_borrow_mut(|s| *s = stop);
}

fn stopped() -> bool {
    STOP.with_borrow(|s| s.as_ref().is_some_and(|s| s.load(Ordering::Relaxed)))
}

/// How to get a process, and how to begin.
#[derive(Clone, Debug)]
pub struct Way {
    /// The name of the program.
    pub image: String,
    pub exe: PathBuf,
    /// It is given up after saying nothing for so long.
    pub silence: Duration,
    /// What goes with [`Request::Start`].
    pub start: Arc<[u8]>,
}

/// Something that the simulation was told and that changed it.
#[derive(Clone, Debug)]
struct Told {
    what: Request,
    payload: Arc<[u8]>,
    /// It refused, or could not go on.
    fails: bool,
}

#[derive(Clone, Debug)]
enum Root {
    /// The start of the process.
    Power,
    /// With what goes with [`Request::Allow`]: that stays as it was, wherever one goes back to.
    Shot(Arc<Shot>, Arc<[u8]>),
}

/// As much work as it takes.
fn no_limit() -> Arc<[u8]> {
    [f64::INFINITY, 0.0].map(f64::to_ne_bytes).concat().into()
}

/// A state that somebody wants to come back to.
#[derive(Debug)]
pub struct Shot {
    state: Name,
    now: u64,
    /// As the runtime wrote it, once a process has been there.
    bytes: Mutex<Option<Arc<Vec<u8>>>>,
    /// How to get there without them.
    from: Option<(Way, Root, Vec<Told>)>,
    /// By a file, and nobody knows whether they fit.
    given: bool,
}

impl Shot {
    /// From a file.
    pub fn given(now: u64, bytes: Vec<u8>) -> Shot {
        let state = Name::of(&[b"given", &now.to_le_bytes(), &bytes]);
        Shot { state, now, bytes: Mutex::new(Some(Arc::new(bytes))), from: None, given: true }
    }

    /// Takes a process along that it may use, and leaves one there.
    fn load(&self, live: &mut Option<Link>) -> Result<Arc<Vec<u8>>, Diag> {
        // Whoever comes second waits: two would do the same.
        let mut bytes = self.bytes.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(bytes) = &*bytes {
            return Ok(bytes.clone());
        }
        let Some((way, root, trail)) = &self.from else { return Err(Diag::error("S022", "a snapshot without a state")) };
        let mut there = Talk::silent(way.clone());
        (there.live, there.root, there.trail) = (live.take(), root.clone(), trail.clone());
        there.catch_up()?;
        let found = Arc::new(there.link()?.ask(Request::Snapshot, &[])?.body);
        *live = there.live.take();
        Ok(bytes.insert(found).clone())
    }

    pub fn bytes(&self) -> Result<Arc<Vec<u8>>, Diag> {
        self.load(&mut None)
    }
}

/// Of all sessions of this program since it began.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// So much was asked, and of that so much was written down already.
    pub asked: usize,
    pub known: usize,
    /// So many simulations were started.
    pub started: usize,
}

static ASKED: AtomicUsize = AtomicUsize::new(0);
static KNOWN: AtomicUsize = AtomicUsize::new(0);
static STARTED: AtomicUsize = AtomicUsize::new(0);

pub fn tally() -> Tally {
    let of = |n: &AtomicUsize| n.load(Ordering::Relaxed);
    Tally { asked: of(&ASKED), known: of(&KNOWN), started: of(&STARTED) }
}

fn count(live: bool) {
    ASKED.fetch_add(1, Ordering::Relaxed);
    KNOWN.fetch_add(!live as usize, Ordering::Relaxed);
}

/// Runs one after the other are one run to the last end.
#[derive(Clone, Copy)]
struct Course {
    from: Name,
    /// So far somebody has come from there, and so much of it is written down.
    known: u64,
    written: u64,
}

pub struct Talk {
    way: Way,
    /// `None`: everything is asked.
    book: Option<Arc<Answers>>,
    live: Option<Link>,
    /// How much of the trail the process has heard. `None`: it is not on this trail.
    heard: Option<usize>,
    /// The time of the process, in picoseconds.
    at: u64,
    root: Root,
    trail: Vec<Told>,
    state: Name,
    course: Option<Course>,
    now: u64,
    /// The last long answer of this kind.
    near: Option<(Request, Near)>,
    /// The last [`Request::Allow`].
    limit: Arc<[u8]>,
    /// The process answers everything here, and what is written down has to be the same.
    doubts: Option<u64>,
    /// After something that the simulation could not do nobody knows what time it is.
    lost: bool,
    dead: Option<Diag>,
}

const DONE: u8 = 0;
/// Codes of diagnostics that follow from the question.
const SAID: [&str; 3] = ["S020", "S022", "S023"];

fn said(r: &Result<Answer, Diag>) -> Option<Said> {
    match r {
        Ok(a) => Some(Said { code: DONE, now: a.now, body: a.body.clone() }),
        Err(d) => {
            let code = SAID.iter().position(|c| d.code == *c)?;
            Some(Said { code: 1 + code as u8, now: 0, body: d.message.clone().into_bytes() })
        }
    }
}

fn answer(s: Said) -> Result<Answer, Diag> {
    match s.code.checked_sub(1).and_then(|i| SAID.get(i as usize)) {
        None => Ok(Answer { now: s.now, body: s.body }),
        Some(code) => Err(Diag::error(code, String::from_utf8_lossy(&s.body))),
    }
}

/// Others are asked again each time that the program runs.
static SALT: LazyLock<u64> = LazyLock::new(|| {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    Name::of(&[&now.to_le_bytes(), &std::process::id().to_le_bytes()]).number()
});

/// Whether this one of `share` talks is asked again. Most talks begin with the same words, whatever the device: without the image
/// a run of many devices would ask all of them again, or none.
fn doubted(image: &str, root: &Name, salt: u64, share: u64) -> bool {
    let number = Name::of(&[image.as_bytes(), &root.number().to_le_bytes(), &salt.to_le_bytes()]).number();
    number.is_multiple_of(share.max(1))
}

/// Those that leave everything as it is.
fn only_asks(what: Request) -> bool {
    use Request::*;
    matches!(what, Finish | Volts | Snapshot | Report | Worked | Counts | Knobs | Params | Heat)
}

impl Talk {
    fn silent(way: Way) -> Talk {
        Talk {
            way,
            book: None,
            live: None,
            heard: None,
            at: 0,
            root: Root::Power,
            trail: Vec::new(),
            state: Name::of(&[]),
            course: None,
            now: 0,
            near: None,
            limit: no_limit(),
            doubts: None,
            lost: false,
            dead: None,
        }
    }

    /// The first thing that the program says, and somebody to talk to. In one of so many talks as `doubts` says nobody believes what
    /// is written down.
    pub fn open(way: Way, book: Option<Arc<Answers>>, doubts: Option<u64>) -> Result<(Talk, Vec<u8>), Diag> {
        let state = Name::of(&[way.image.as_bytes()]);
        let mut t = Talk::silent(way);
        (t.book, t.doubts, t.state) = (book, doubts, state);
        let name = t.state.then(&[b"greeting"]);
        let kept = t.book.as_ref().and_then(|b| b.get(&name));
        let greeting = match kept {
            Some(kept) => kept.body,
            None => {
                let mut link = Link::open(&t.way.exe, t.way.silence)?;
                let greeting = link.answer()?;
                STARTED.fetch_add(1, Ordering::Relaxed);
                t.live = Some(link);
                if let (Some(book), Some(said)) = (&t.book, said(&Ok(Answer { now: 0, body: greeting.body.clone() }))) {
                    book.put(name, &said);
                }
                greeting.body
            }
        };
        Ok((t, greeting))
    }

    /// Number of the process, if there is one.
    pub fn process(&self) -> Option<u32> {
        self.live.as_ref().map(Link::process)
    }

    fn link(&mut self) -> Result<&mut Link, Diag> {
        self.live.as_mut().ok_or_else(|| Diag::error("S021", "there is no simulation"))
    }

    /// Its answer makes no sense, so nothing it says is worth anything.
    pub fn distrust(&mut self) -> Diag {
        let d = match &mut self.live {
            Some(link) => link.distrust(),
            None => Diag::error("S021", "what the simulation has answered before makes no sense"),
        };
        self.dead = Some(d.clone());
        d
    }

    /// Whether this is one of the talks in which everything is asked again.
    fn checks(&self) -> bool {
        self.doubts.is_some_and(|share| doubted(&self.way.image, &self.state_at_root(), *SALT, share))
    }

    fn state_at_root(&self) -> Name {
        match &self.root {
            Root::Power => Name::of(&[&self.way.start]),
            Root::Shot(s, _) => s.state,
        }
    }

    pub fn ask(&mut self, what: Request, payload: &[u8]) -> Result<Answer, Diag> {
        if let Some(d) = &self.dead {
            return Err(d.clone());
        }
        let Some(book) = self.book.clone() else {
            // The process is where it should be all the time.
            let r = self.link()?.ask(what, payload);
            // A run that failed has come nobody knows how far.
            if let (Request::Run | Request::Glow, Ok(a)) = (what, &r) {
                self.now = a.now;
            }
            return r;
        };
        match what {
            Request::Run => self.run(&book, payload),
            // What a device does does not depend on it, only how long somebody waits for that. So it is part of the names of runs alone.
            Request::Allow => {
                self.write_down(&book);
                self.course = None;
                self.limit = payload.into();
                self.went(Told { what, payload: payload.into(), fails: false }, false);
                Ok(Answer { now: self.now, body: Vec::new() })
            }
            what if only_asks(what) => {
                let name = self.state.then(&[&[what as u8], payload]);
                let (r, live) = self.asked(&book, name, what, payload)?;
                count(live);
                answer(r)
            }
            what => {
                self.write_down(&book);
                self.course = None;
                // How long somebody waits says whether a run comes to its end, here as well.
                let limit: &[u8] = if what == Request::Glow { &self.limit } else { &[] };
                let name = self.state.then(&[&[what as u8], payload, limit]);
                let (r, live) = self.asked(&book, name, what, payload)?;
                if what == Request::Glow && r.code == DONE {
                    self.now = r.now;
                    if live {
                        self.at = r.now;
                    }
                }
                self.lost |= r.code != DONE && SAID[r.code as usize - 1] != "S022";
                self.state = name;
                self.went(Told { what, payload: payload.into(), fails: r.code != DONE }, live);
                answer(r)
            }
        }
    }

    /// What is answered to this, and whether the process was asked. An error is one that nobody may write down.
    fn asked(&mut self, book: &Answers, name: Name, what: Request, payload: &[u8]) -> Result<(Said, bool), Diag> {
        // These grow slowly, and there are many of them.
        let long = matches!(what, Request::Counts | Request::Report);
        let near = self.near.take_if(|n| long && n.0 == what).map(|n| n.1);
        let kept = if self.lost { None } else { book.get_near(&name, near.as_ref()) };
        let heard = |said: &Said, behind| long.then(|| (what, Near { name, body: Arc::new(said.body.clone()), behind }));
        let checks = self.checks();
        let kept = match kept {
            Some((kept, behind)) => {
                self.near = heard(&kept, behind);
                if !checks {
                    return Ok((kept, false));
                }
                Some(kept)
            }
            None => None,
        };
        self.catch_up()?;
        let r = self.link()?.ask(what, payload);
        let Some(said) = said(&r) else {
            let d = r.err().unwrap_or_else(|| Diag::error("S021", "nothing was said"));
            self.dead = Some(d.clone());
            return Err(d);
        };
        if !self.lost {
            if kept.as_ref().is_some_and(|kept| *kept != said) {
                book.put(name, &said);
                return Err(self.differs(what));
            }
            if kept.is_none() {
                let behind = book.put_near(name, &said, near.as_ref());
                self.near = heard(&said, behind);
            }
        }
        Ok((said, true))
    }

    fn run(&mut self, book: &Answers, payload: &[u8]) -> Result<Answer, Diag> {
        let until = Reader(payload).u64().unwrap_or(0);
        let mut course = self.course.unwrap_or_else(|| {
            let known = book.get(&self.state.then(&[b"ran", &self.limit])).map_or(0, |s| s.now);
            Course { from: self.state, known, written: known }
        });
        let name = course.from.then(&[&[Request::Run as u8], payload]);
        let given_up = name.then(&[b"given up", &self.limit]);
        self.course = Some(course);
        let known = until <= course.known && !self.lost;
        if known && !self.checks() {
            self.state = name;
            self.now = until;
            self.went(Told { what: Request::Run, payload: payload.into(), fails: false }, false);
            return Ok(Answer { now: until, body: Vec::new() });
        }
        let (r, live) = if known {
            self.catch_up()?;
            let r = self.link()?.ask(Request::Run, payload);
            let Some(r) = said(&r) else {
                self.dead = r.as_ref().err().cloned();
                return r;
            };
            if r.code != DONE {
                return Err(self.differs(Request::Run));
            }
            self.at = until;
            (r, true)
        } else {
            // That a run came to its end is written down once for all of its pieces, and only failures one by one.
            let kept = if self.lost { None } else { book.get(&given_up) };
            let checks = self.checks();
            match kept {
                Some(kept) if !checks => (kept, false),
                kept => {
                    self.catch_up()?;
                    let r = self.link()?.ask(Request::Run, payload);
                    let Some(r) = said(&r) else {
                        self.dead = r.as_ref().err().cloned();
                        return r;
                    };
                    if r.code != DONE && !self.lost {
                        book.put(given_up, &r);
                    }
                    if kept.is_some_and(|kept| kept != r) {
                        return Err(self.differs(Request::Run));
                    }
                    self.at = until;
                    (r, true)
                }
            }
        };
        let fails = r.code != DONE;
        self.state = if fails { given_up } else { name };
        if fails {
            self.lost = true;
        } else {
            course.known = course.known.max(until);
            self.course = Some(course);
            self.now = until;
        }
        self.went(Told { what: Request::Run, payload: payload.into(), fails }, live);
        answer(r)
    }

    fn write_down(&mut self, book: &Answers) {
        if let Some(c) = &mut self.course
            && c.known > c.written
        {
            book.put(c.from.then(&[b"ran", &self.limit]), &Said { code: DONE, now: c.known, body: Vec::new() });
            c.written = c.known;
        }
    }

    /// `heard`: by the process, too.
    fn went(&mut self, told: Told, heard: bool) {
        count(heard);
        if told.what == Request::Start && !heard {
            // One that has only said who it is.
            self.live = None;
        }
        let goes_on = told.what == Request::Run && self.trail.last().is_some_and(|t| t.what == Request::Run && !t.fails);
        if goes_on {
            self.trail.pop();
        }
        // Of a run that goes further it has heard the beginning.
        self.heard = if heard { Some(self.trail.len() + 1) } else { self.heard.map(|n| n.min(self.trail.len())) };
        self.trail.push(told);
    }

    fn differs(&mut self, what: Request) -> Diag {
        let at = nihilo_ir::format_si(self.now as f64 / 1e12, nihilo_ir::Unit::Second);
        let text = format!("`{what:?}` at {at} was answered in another way before by the same simulation, {}", self.way.image);
        let d = Diag::error("S053", text).help("this is a fault of nihilo and not of the device: please report it");
        self.dead = Some(d.clone());
        d
    }

    /// Lets the process hear what it has not heard yet.
    fn catch_up(&mut self) -> Result<(), Diag> {
        if self.heard == Some(self.trail.len()) && self.live.is_some() {
            return Ok(());
        }
        let mut heard = match (self.heard, &self.live, self.root.clone()) {
            (Some(n), Some(_), _) => n,
            (_, _, Root::Power) => {
                // One that has begun cannot begin again.
                let begun = self.trail.first().is_some_and(|t| t.what == Request::Start) || self.live.is_none();
                if begun {
                    self.live = Some(self.greeted()?);
                }
                self.at = 0;
                0
            }
            (_, _, Root::Shot(shot, limit)) => {
                let bytes = shot.load(&mut self.live)?;
                if self.live.is_none() {
                    let mut link = self.greeted()?;
                    link.ask(Request::Start, &self.way.start)?;
                    self.live = Some(link);
                }
                self.link()?.ask(Request::Restore, &bytes)?;
                self.link()?.ask(Request::Allow, &limit)?;
                self.at = shot.now;
                0
            }
        };
        self.heard = Some(heard);
        while let Some(t) = self.trail.get(heard).cloned() {
            if t.what == Request::Run {
                let until = Reader(&t.payload).u64().unwrap_or(0);
                while self.at + LOOK_EVERY < until && !t.fails {
                    if stopped() {
                        return Err(Diag::error("T011", "interrupted"));
                    }
                    let next = self.at + LOOK_EVERY;
                    let done = self.link()?.ask(Request::Run, &next.to_ne_bytes());
                    self.replayed(&t, done, false)?;
                    self.at = next;
                }
                self.at = until;
            }
            let done = self.link()?.ask(t.what, &t.payload);
            if let (Request::Glow, Ok(a)) = (t.what, &done) {
                self.at = a.now;
            }
            self.replayed(&t, done, t.fails)?;
            heard += 1;
            self.heard = Some(heard);
        }
        Ok(())
    }

    fn replayed(&mut self, t: &Told, done: Result<Answer, Diag>, fails: bool) -> Result<(), Diag> {
        match done {
            Ok(_) if !fails => Ok(()),
            Err(d) if !SAID.contains(&d.code.as_str()) => {
                self.dead = Some(d.clone());
                Err(d)
            }
            Err(_) if fails => Ok(()),
            _ => Err(self.differs(t.what)),
        }
    }

    fn greeted(&self) -> Result<Link, Diag> {
        let mut link = Link::open(&self.way.exe, self.way.silence)?;
        link.answer()?;
        STARTED.fetch_add(1, Ordering::Relaxed);
        Ok(link)
    }

    /// From now on everything is asked, and nothing is written down.
    pub fn close_the_book(&mut self) -> Result<(), Diag> {
        if let Some(book) = self.book.clone() {
            self.catch_up()?;
            self.write_down(&book);
            self.book = None;
        }
        Ok(())
    }

    /// This state, to come back to.
    pub fn shot(&mut self) -> Result<Shot, Diag> {
        if let Some(d) = &self.dead {
            return Err(d.clone());
        }
        let state = self.state;
        if let Some(book) = self.book.clone() {
            self.write_down(&book);
            // Whether anybody needs the bytes nobody knows yet, and they are not there for nothing.
            if self.heard != Some(self.trail.len()) && !self.lost {
                let from = Some((self.way.clone(), self.root.clone(), self.trail.clone()));
                return Ok(Shot { state, now: self.now, bytes: Mutex::new(None), from, given: false });
            }
        }
        let Answer { now, body: bytes } = self.link()?.ask(Request::Snapshot, &[])?;
        if now != self.now {
            return Err(self.distrust());
        }
        Ok(Shot { state, now: self.now, bytes: Mutex::new(Some(Arc::new(bytes))), from: None, given: false })
    }

    pub fn go_back(&mut self, shot: &Arc<Shot>) -> Result<(), Diag> {
        if let Some(d) = &self.dead {
            return Err(d.clone());
        }
        let Some(book) = self.book.clone() else {
            let bytes = shot.bytes()?;
            let back = self.link()?.ask(Request::Restore, &bytes)?;
            if back.now != shot.now {
                return Err(self.distrust());
            }
            self.now = shot.now;
            return Ok(());
        };
        self.write_down(&book);
        self.course = None;
        self.root = Root::Shot(shot.clone(), self.limit.clone());
        self.trail.clear();
        self.heard = None;
        // The work that is allowed counts from here.
        self.state = shot.state.then(&[b"back"]);
        self.now = shot.now;
        self.lost = false;
        // Whoever comes with a file hears at once that it does not fit.
        if shot.given { self.catch_up() } else { Ok(()) }
    }
}

impl Drop for Talk {
    fn drop(&mut self) {
        if let Some(book) = self.book.clone() {
            self.write_down(&book);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_many_devices_that_begin_alike_a_share_is_asked_again() {
        let root = Name::of(&[b"the same first words"]);
        for salt in 0..50 {
            let asked = (0..700).filter(|i| doubted(&format!("image {i}"), &root, salt, 7)).count();
            assert!((50..=160).contains(&asked), "{asked} of 700 with {salt}");
        }
        assert!((0..50).all(|i| doubted(&format!("image {i}"), &root, 3, 1)), "one of one is every one");
    }
}
