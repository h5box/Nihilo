//! The one wire for pages, brains and whoever else wants to look at what is simulated or to do something to it. It carries
//! the requests and answers of `nihilo step`, and more, see docs/DEV.md.
//!
//! The simulation has this thread for itself. Each guest has two of its own, for what comes and for what goes, so nobody who
//! is slow holds anybody up.

use super::cable::{self, Cable, GRIP, Order, REAL};
use super::now::{How, Senses, seen, tail};
use super::past::{Past, World, redo, within_after};
use super::port::refused;
use super::ports::{self, Ports};
use super::record::hex;
use super::socket::{Door, Guest, Sent, TAKES, same};
use super::{Event, News, Page, Served, Terminal};
use crate::arranged;
use crate::brush::{self, Brush, Eye};
use crate::exposed::{Exposing, exposed};
use crate::page::{LINK, document};
use crate::sight::Camera;
use crate::sim::short;
use crate::step::{Curve, Heard, PROTOCOL, Place, Ready, Request, Server, Turn, unhex};
use nihilo_ir::{Diag, Diags, Frame, Lens, PartId, PictureMode};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant, SystemTime};

/// Whoever says something is heard after so many simulated seconds at the latest.
const STRIDE: f64 = 2e-3;
/// So long an answer to `now` waits for what lamps and sounders do.
const LISTENS: Duration = Duration::from_secs(1);
/// Simulated seconds before the end of a repetition from which on they are looked at.
const LAST: f64 = 0.3;
/// Nothing to do yet.
const NAP: Duration = Duration::from_micros(300);
/// So often it looks whether it is to end while nothing happens until somebody says something.
const REST: Duration = Duration::from_millis(100);
/// Seconds that it tries to catch up with the clock. What it is further behind is lost.
const PATIENCE: f64 = 0.1;
/// Whoever commands and is silent for so long by the clock does so no longer.
const SILENCE: Duration = Duration::from_secs(1);
/// Seconds between two rows of numbers, at the least, and rows that one guest may ask for.
const ROW: f64 = 5e-3;
const ROWS: usize = 16;
/// And between two looks at displays.
const LOOKS: f64 = 0.05;
/// What a brain has not fetched, bytes of all terminals together.
const UNFETCHED: usize = 1 << 20;
/// And lines of the log.
const UNREAD: usize = 1000;
/// Requests that wait for the one before.
const QUEUE: usize = 64;
/// The fastest that may be asked for.
const FASTEST: f64 = 100.0;
/// Between two lines of `listen`, and between two about the pace.
const TELLS: Duration = Duration::from_millis(50);
const PACE: Duration = Duration::from_secs(1);
/// So long a new device is given by the clock to come to where the old one was: nobody waits longer for what they have just
/// saved. How fast it goes is known after the second one.
const REDOES: Duration = Duration::from_secs(4);
const TRIES: Duration = Duration::from_millis(300);
/// Between two words about that.
const SHOWS: Duration = Duration::from_millis(500);
/// And so long it works at that before it looks up.
const SLICE: Duration = Duration::from_millis(20);

pub struct Options {
    pub how: How,
    pub seconds: Option<f64>,
    /// To have the files looked at for this guest.
    pub looks: Sender<u64>,
    /// A board that is there besides, and the word by which a page says that a person holds the button for it.
    pub real: Option<Cable>,
    pub hand: String,
    /// For programs that know nothing of this.
    pub ports: Option<Ports>,
}

/// What only a wire has.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
enum More {
    /// A row of numbers `every` so many seconds from now on.
    Rows {
        /// Curves, as [`Server::curve`] knows them.
        of: Vec<String>,
        every: f64,
        /// One more at once, and after each `back`: what is now, also if that is no multiple of `every` and time stands still.
        #[serde(default)]
        now: bool,
    },
    /// What displays show, whenever that is something else.
    Shows {
        of: Vec<String>,
        /// Seconds between two looks.
        every: f64,
    },
    /// The pictures of cameras.
    Sees {
        of: Vec<String>,
        /// Which of the `modes` of the camera.
        #[serde(default)]
        mode: usize,
        /// One in so many of its pictures; 1 if nothing is said.
        one_in: Option<u32>,
        /// On what stands before it, lx, instead of the `light` of the scene.
        light: Option<f64>,
        /// `false`: no picture differs from the next but by what is seen.
        noise: Option<bool>,
        /// `false`: as bright as the page.
        exposure: Option<bool>,
    },
    /// No more of them.
    Stop {
        rows: u16,
    },
    /// Whatever is worth knowing, without being asked.
    Listen,
    Take,
    Give,
    /// The device begins anew, and nothing has been done to it.
    Restart,
    /// It begins anew and plays a scenario of its source; what somebody does meanwhile is done as well. `null`: nothing happens.
    Play {
        scenario: Option<String>,
    },
    /// Simulated seconds for each second of the clock; 0 halts it.
    Rate {
        rate: f64,
    },
    /// What people have said about things on the page, in `build/dev/notes.json`: `add` says something more, `drop` takes the one with this number
    /// away.
    Notes {
        add: Option<Note>,
        drop: Option<u64>,
    },
    /// How somebody has arranged the page: this text becomes `view.toml` beside `nihilo.toml`.
    Arrange {
        text: String,
    },
    /// A person holds the button for the real board, since they have pressed it for the `press`th time. `hand`: the word that only the page has. `begins`: this
    /// is the press itself. Without it the button has been held on this connection before: a page that was cut off and comes back presses nothing.
    Hold {
        hand: String,
        press: u64,
        #[serde(default)]
        begins: bool,
    },
    LetGo,
    /// To the real board: these bytes in hexadecimal, or numbers by their names.
    Order {
        send: Option<String>,
        numbers: Option<BTreeMap<String, f64>>,
    },
    /// What there is to say, once everything runs that has been saved until now.
    Now,
    /// What the page is drawn from, as it is now: these blocks of it, or all.
    Page {
        #[serde(default)]
        blocks: Vec<String>,
    },
}

/// Names of [`More`], in its order.
const MORE: [&str; 17] = [
    "rows", "shows", "sees", "stop", "listen", "take", "give", "restart", "play", "rate", "notes", "arrange", "hold", "let_go", "order",
    "now", "page",
];
/// Of one note, in bytes, and how many there can be.
const NOTE: usize = 4000;
const NOTES: usize = 200;

/// What somebody has said about something that he pointed at.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Note {
    /// Given by whoever writes it down.
    #[serde(default)]
    number: u64,
    text: String,
    /// What it is about by its name in the source, `hub/sw`, or a word such as `lid`; nothing: all of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    about: Option<String>,
    /// Where that stands in the source: `hw/main.nhl:50`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    /// The place that was pointed at, in millimetres in the axes of the board or the link `on`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    on: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at_mm: Option<[f64; 3]>,
}

struct Rows {
    number: u16,
    every: f64,
    /// The first is of the moment in which they are asked for, or to which somebody has gone back.
    begins: bool,
    next: f64,
    /// As they were asked for; another device may have them elsewhere.
    of: Vec<String>,
    curves: Vec<Curve>,
    /// For each of `of` how many numbers the simulation has for it, or none if it is one of the real board.
    wide: Vec<Option<usize>>,
    /// If this is about displays: which they are, and what was sent of each.
    screens: Option<Vec<(PartId, Option<Frame>)>>,
    /// If it is about cameras.
    sees: Option<Looks>,
}

/// How somebody looks through a camera.
#[derive(Clone, Copy)]
struct Looks {
    mode: usize,
    /// One in so many pictures.
    one_in: u32,
    /// lx, if it is not that of the scene.
    light: Option<f64>,
    noise: bool,
    exposure: bool,
}

/// Whether there is something to draw pictures of cameras from.
enum Scene {
    Drawn,
    /// Not of what runs now, but it is on its way.
    Coming,
    Never(Box<Diag>),
}

/// A step whose time is not over yet.
struct Waits {
    id: Option<Value>,
    until: f64,
    volts: Vec<String>,
}

struct Client {
    guest: Guest,
    asked: VecDeque<String>,
    /// Since its last answer; nothing is kept for who has never asked for a step.
    heard: Option<Heard>,
    lost: usize,
    /// When it was last answered, simulated.
    since: Option<f64>,
    waits: Option<Waits>,
    /// Those who want to know how things are now, and whether the files have been looked at since.
    asks: Vec<(Option<Value>, bool)>,
    rows: Vec<Rows>,
    /// Pictures that have been taken and are not there yet.
    on_the_way: Vec<Taken>,
    given: u16,
    listens: bool,
}

/// A picture of a camera on its way.
struct Taken {
    /// Simulated s.
    due: f64,
    /// For which rows.
    rows: u16,
    picture: Picture,
}

enum Picture {
    /// Drawn when it arrives, and the device stands still for it: by steps.
    Later(Box<dyn FnOnce() -> Vec<u8> + Send>),
    /// Drawn while the device goes on. Whoever talks to it by the clock gets no answer from one that stands still.
    Beside(Receiver<Vec<u8>>, Option<Vec<u8>>),
}

impl Picture {
    fn drawn_beside(draw: impl FnOnce() -> Vec<u8> + Send + 'static) -> Picture {
        let (send, come) = std::sync::mpsc::channel();
        std::thread::spawn(move || send.send(draw()));
        Picture::Beside(come, None)
    }

    fn is_ready(&mut self) -> bool {
        match self {
            Picture::Later(_) => true,
            Picture::Beside(come, here) => {
                let heard = come.try_recv();
                // One that will never come is not waited for.
                let over = matches!(heard, Err(TryRecvError::Disconnected));
                *here = here.take().or(heard.ok());
                here.is_some() || over
            }
        }
    }

    fn taken(self) -> Option<Vec<u8>> {
        match self {
            Picture::Later(draw) => Some(draw()),
            Picture::Beside(_, here) => here,
        }
    }
}

/// A device that has just been built and gets what the one before it got.
struct Next {
    round: usize,
    server: Box<Server>,
    /// Where the one before stood.
    was: f64,
    /// When the next deed is due and all that follow, and after them the end.
    due: VecDeque<f64>,
    deed: usize,
    /// Pauses may be shortened, and have been if it is no longer `Some`.
    hurries: Option<Instant>,
    told: Instant,
    heard: Heard,
    lost: usize,
    left_out: BTreeSet<String>,
    story: Story,
    senses: Senses,
}

/// What nobody has asked for yet.
#[derive(Default)]
struct Unasked {
    heard: Heard,
    lost: usize,
    left_out: BTreeSet<String>,
}

/// What a scenario turns, how much of that it has turned, and when it is over; nothing, if none is played.
#[derive(Default)]
struct Story {
    turns: Vec<Turn>,
    done: usize,
    lasts: f64,
    over: bool,
}

impl Story {
    fn of(server: &mut Server, name: &str) -> Result<Story, Diag> {
        let turns = server.plays(name)?;
        Ok(Story { turns, done: 0, lasts: server.lasts(name).unwrap_or(0.0), over: false })
    }

    /// It is so late, whatever it was before.
    fn stands_at(&mut self, now: f64) {
        self.done = self.turns.partition_point(|t| t.at <= now);
        self.over = self.lasts <= now;
    }
}

struct Wire<'a> {
    how: How,
    real: Option<Cable>,
    hand: String,
    ports: Option<Ports>,
    /// Who holds the button for it, since which press, and the last sign of that.
    holds: Option<(u64, u64, Instant)>,
    /// The last press, by whom, and how many there have been of all pages together.
    pressed: (Option<(u64, u64)>, u64),
    /// Presses that count no more, for whoever commanded meanwhile does so no longer.
    lapsed: u64,
    folder: PathBuf,
    looks: Sender<u64>,
    /// The last round of which it is known whether it runs, and since when.
    done: Option<(usize, bool, Instant)>,
    /// Of the last round, if it could be checked but not built or run.
    broken: Value,
    /// What `build/dev/now.json` says is old.
    unwritten: bool,
    senses: Senses,
    unasked: Unasked,
    server: Option<Box<Server>>,
    next: Option<Next>,
    past: Past,
    clients: BTreeMap<u64, Client>,
    steps: bool,
    /// Who commands, and when it last did.
    commands: Option<(u64, Instant)>,
    /// What has come since the last line of `listen`.
    fresh: Heard,
    /// What has been done to the device since then, by whom; by the scenario if by nobody. And where joints were put.
    did: BTreeMap<Option<u64>, (World, BTreeMap<String, Place>)>,
    /// The scenario that is played.
    story: Story,
    /// Simulated seconds for each of the clock.
    rate: f64,
    begun: Instant,
    /// Seconds of the clock, at its rate, less those of the device, as they are meant to be.
    apart: f64,
    /// When the pace was last told, by both clocks.
    paced: (Instant, f64),
    /// The round that was begun last, and when its files were saved; and the one that everything here is of.
    saved: (usize, Instant),
    /// By round, the first one that had the same files.
    like: BTreeMap<usize, usize>,
    round: usize,
    check: Value,
    /// What `check` said last, for people: nobody reads the same twice.
    said: String,
    /// What a browser gets, and the round that it is of.
    page: Page,
    lan: bool,
    drawn: Option<(usize, Map<String, Value>)>,
    /// Something of that is still to come.
    lacks: bool,
    /// The scene of that page for cameras, once one looks, and the last round that got no page.
    brush: Option<(usize, Arc<Brush>)>,
    undrawn: usize,
    /// The round since which the machine that runs is described to the last word as it is now: a page from then on shows it.
    looks_so_since: usize,
    terminal: Terminal<'a>,
}

pub(super) fn wrong(text: impl Into<String>, help: &str) -> Diag {
    Diag::error("T016", text).help(help)
}

/// Whoever speaks another protocol would take half of what it hears for something else.
fn another(theirs: &Value) -> Diag {
    let text = format!("this `nihilo dev` speaks protocol {PROTOCOL} of the wire, not {theirs}");
    wrong(text, "load the page again; a program needs the version that belongs to this nihilo")
}

/// What the simulation has for each number that the real board says. A net of a unit in a machine has the unit before its name.
fn simulated(server: &mut Server, real: &Cable, channels: &Value) -> Result<Vec<Option<f64>>, Diag> {
    let mut units = server.programs().filter(|(_, sum)| real.now.program() == Some(*sum)).map(|(unit, _)| unit.to_string());
    // Two of the same kind say the same of themselves: nobody knows which one is on the table.
    let unit = units.next().filter(|unit| !unit.is_empty() && units.next().is_none());
    drop(units);
    let mut out = Vec::new();
    for c in channels.as_array().into_iter().flatten() {
        let name = c["name"].as_str().unwrap_or_default();
        let within = unit.as_ref().zip(name.split_once(' ')).map(|(unit, (what, of))| format!("{what} {unit}/{of}"));
        let curve = server.curve(name).ok().or_else(|| server.curve(&within?).ok());
        out.push(match curve {
            Some(curve) => server.numbers(&mut [curve])?.first().copied().filter(|x| x.is_finite()),
            None => None,
        });
    }
    Ok(out)
}

fn nothing_runs() -> Diag {
    wrong("no device runs yet", "it is being built, or its source has mistakes: `listen` tells which, and when it runs")
}

/// Runs until its time is over. `folder` gets a file with the address for programs.
pub fn serve(door: &Door, page: Page, come: &Receiver<Event>, o: Options, folder: &Path, terminal: Terminal) -> Result<(), Diag> {
    let at = folder.join("wire");
    let cannot = |e: std::io::Error| Diag::error("T001", format!("cannot write {}: {e}", at.display()));
    std::fs::create_dir_all(folder).map_err(cannot)?;
    leave(&at, &door.wire()).map_err(cannot)?;
    let mut wire = Wire {
        steps: o.how.steps,
        lan: o.how.lan,
        real: o.real,
        hand: o.hand,
        ports: o.ports,
        holds: None,
        pressed: (None, 0),
        lapsed: 0,
        folder: folder.into(),
        looks: o.looks,
        done: None,
        broken: Value::Null,
        unwritten: false,
        senses: Senses::default(),
        unasked: Unasked::default(),
        server: None,
        next: None,
        past: Past::default(),
        clients: BTreeMap::new(),
        commands: None,
        fresh: Heard::default(),
        did: BTreeMap::new(),
        story: Story::default(),
        rate: 1.0,
        begun: Instant::now(),
        apart: 0.0,
        paced: (Instant::now(), 0.0),
        saved: (0, Instant::now()),
        like: BTreeMap::new(),
        round: 0,
        check: Value::Null,
        said: String::new(),
        page,
        how: o.how,
        drawn: None,
        lacks: false,
        brush: None,
        undrawn: 0,
        looks_so_since: 0,
        terminal,
    };
    let lan = if wire.lan { "\nwhoever is in the same network and has this address can move it" } else { "" };
    let text = format!("open {}\na program takes {}, which stands in build/dev/wire too{lan}", door.page(), door.wire());
    wire.terminal.tell(&json!({ "told": "open", "page": door.page(), "wire": door.wire(), "lan": wire.lan }), &text);
    wire.run(come, o.seconds.unwrap_or(f64::INFINITY));
    if let Some(real) = &mut wire.real {
        real.ends();
    }
    // An address at which nobody is any more.
    let _ = std::fs::remove_file(&at);
    Ok(())
}

/// Whoever may read it may move the machine, so nobody else on this computer may.
fn leave(at: &Path, text: &str) -> std::io::Result<()> {
    if let Err(e) = std::fs::remove_file(at)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(e);
    }
    let mut how = std::fs::OpenOptions::new();
    how.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o600);
    std::io::Write::write_all(&mut how.open(at)?, text.as_bytes())
}

impl Wire<'_> {
    /// What the clock says, at the rate at which it is to go.
    fn wall(&self) -> f64 {
        self.begun.elapsed().as_secs_f64() * self.rate
    }

    fn now(&self) -> f64 {
        self.server.as_ref().map_or(0.0, |s| s.session.now())
    }

    fn device(&mut self) -> Result<&mut Server, Diag> {
        self.server.as_deref_mut().ok_or_else(nothing_runs)
    }

    fn run(&mut self, come: &Receiver<Event>, until: f64) {
        let mut told = Instant::now();
        let mut looked = Instant::now();
        while self.begun.elapsed().as_secs_f64() < until {
            while let Ok(event) = come.try_recv() {
                self.meets(event);
            }
            self.tells_how_things_are();
            self.grips();
            // By the clock, for that is the time of the board, however slow the simulation is.
            if looked.elapsed() >= TELLS {
                looked = Instant::now();
                if let Some(row) = self.real.as_mut().and_then(Cable::says) {
                    self.tell(&row);
                }
            }
            if self.next.is_some() {
                self.redoes();
            } else {
                if let Err(d) = self.goes_on(come) {
                    self.breaks(d);
                }
                if told.elapsed() >= TELLS {
                    told = Instant::now();
                    self.news();
                }
            }
        }
    }

    /// Answers, and moves time on where it is due.
    fn goes_on(&mut self, come: &Receiver<Event>) -> Result<(), Diag> {
        self.obeys()?;
        // Whoever waits for an answer is not silent.
        let waits = |who: &u64| self.clients.get(who).is_some_and(|c| c.waits.is_some());
        if !self.steps && self.commands.is_some_and(|(who, at)| at.elapsed() > SILENCE && !waits(&who)) {
            self.commander(None);
        }
        // The first ones for whoever has just asked, also where time does not go on.
        self.shows()?;
        self.sees()?;
        let wall = self.wall();
        let due = if self.steps { self.commanded().filter(|_| !self.waits_for_a_scene()) } else { Some(wall - self.apart) };
        let due = due.filter(|due| self.server.as_ref().is_some_and(|s| !s.session.has_come(*due)));
        match due {
            Some(due) => {
                if !self.steps {
                    self.apart += (due - self.now() - PATIENCE * self.rate.max(1.0)).max(0.0);
                }
                self.reads()?;
                self.moves(due)?;
            }
            None if self.steps || self.server.is_none() || self.rate == 0.0 => {
                if let Ok(event) = come.recv_timeout(REST) {
                    self.meets(event);
                }
            }
            None => std::thread::sleep(NAP),
        }
        if !self.steps && self.rate > 0.0 && self.server.is_some() && self.paced.0.elapsed() >= PACE {
            let now = self.now();
            let pace = (now - self.paced.1) / self.paced.0.elapsed().as_secs_f64();
            self.tell(&json!({ "told": "pace", "pace": pace, "seconds": now }));
            let complaints = self.ports.as_mut().map(Ports::complaints).unwrap_or_default();
            complaints.iter().for_each(|text| self.terminal.tell(&json!({ "told": "ports", "text": text }), text));
            self.paced = (Instant::now(), now);
        }
        Ok(())
    }

    /// By steps: where the one who commands wants to be.
    fn commanded(&self) -> Option<f64> {
        let (who, _) = self.commands?;
        self.clients.get(&who)?.waits.as_ref().map(|w| w.until)
    }

    /// What programs have written to the ports goes to the device while nobody else commands.
    fn reads(&mut self) -> Result<(), Diag> {
        let now = self.now();
        let Some(typed) = self.ports.as_mut().filter(|_| self.server.is_some()).map(|p| p.typed(now)).transpose()? else { return Ok(()) };
        if let (Some(ports), Some(server)) = (&mut self.ports, &mut self.server) {
            ports.calls(server)?;
        }
        if typed.is_empty() {
            return Ok(());
        }
        let allowed = self.commanding(ports::WHO);
        if self.ports.as_mut().is_some_and(|p| p.is_refused(allowed.is_err())) {
            let names: Vec<&str> = typed.keys().map(String::as_str).collect();
            let who = self.commands.map(|(who, _)| who);
            let text = format!("what a program writes to {} goes nowhere: guest {} commands", names.join(", "), who.unwrap_or_default());
            self.announce(&json!({ "told": "ports", "refused": names, "who": who }), &text);
        }
        if allowed.is_ok() {
            let send = typed.iter().map(|(path, bytes)| (path.clone(), hex(bytes))).collect();
            let request = Request::Step { seconds: 0.0, send, set: BTreeMap::new(), volts: Vec::new() };
            let Request::Step { seconds, send, set, volts } = &request else { return Ok(()) };
            let device = self.device()?;
            let ready = device.ready(*seconds, send, set, volts)?;
            device.does(&ready)?;
            self.done(ports::WHO, now, &request);
        }
        Ok(())
    }

    fn moves(&mut self, due: f64) -> Result<(), Diag> {
        let Some(server) = &mut self.server else { return Ok(()) };
        let rows = self.clients.values().flat_map(|c| c.rows.iter().map(|r| r.next));
        let waits = self.clients.values().filter_map(|c| c.waits.as_ref().map(|w| w.until));
        let arrives = self.clients.values().flat_map(|c| c.on_the_way.iter().map(|p| p.due));
        // One that has just come is not waited for once more.
        let next = rows.chain(waits).chain(arrives).filter(|t| !server.session.has_come(*t)).fold(server.session.now() + STRIDE, f64::min);
        server.session.run_until(next.min(due))?;
        let heard = server.hears()?;
        if let Some(ports) = &mut self.ports {
            ports.hears(&heard.text)?;
        }
        for l in &heard.log {
            let sign = if l.fault { "FAULT " } else { "" };
            let event = json!({ "told": "log", "seconds": l.at, "part": l.part, "text": l.text, "fault": l.fault });
            self.terminal.tell(&event, &format!("{:.6} s  {sign}{}: {}", l.at, l.part, l.text));
        }
        for c in self.clients.values_mut() {
            c.hears(&heard);
        }
        self.unasked.heard.add(&heard);
        self.unasked.lost += self.unasked.heard.shorten();
        self.senses.look(server)?;
        if self.clients.values().any(|c| c.listens) {
            self.fresh.add(&heard);
        }
        let now = server.session.now();
        while let Some(t) = self.story.turns.get(self.story.done).filter(|t| t.at <= now) {
            self.past.world.turn(&t.name, t.value);
            self.did.entry(None).or_default().0.turn(&t.name, t.value);
            self.story.done += 1;
        }
        if self.past.plays.is_some() && !self.story.over && self.story.lasts <= now {
            self.story.over = true;
            let name = self.past.plays.clone();
            self.news();
            self.announce(
                &json!({ "told": "played", "scenario": name, "seconds": now }),
                &format!("{:?} is over", name.unwrap_or_default()),
            );
        }
        self.shows()?;
        // Before anybody is told that it is so late.
        self.sees()
    }

    /// The simulator has given up. Whatever is saved next may repair that.
    fn breaks(&mut self, d: Diag) {
        self.server = None;
        self.next = None;
        self.is_done(self.round, false);
        let diags = Diags::from(d);
        let text = diags.render(&BTreeMap::new());
        self.failed(self.round, "run", &diags, &text);
        for c in self.clients.values_mut() {
            c.rows.clear();
        }
    }

    // -----------------------------------------------------------------------
    // What has become of something that was saved

    fn hears_of(&mut self, news: News) {
        // It was said while the next one began.
        if news.round().is_some_and(|round| round < self.saved.0) {
            return;
        }
        match news {
            News::Doing(what) => {
                if !self.terminal.json {
                    self.terminal.tell(&Value::Null, &what);
                }
            }
            News::Changed { round, files, at, like } => {
                self.saved = (round, at);
                self.like.insert(round, like);
                self.broken = Value::Null;
                if round > 1 {
                    let text = format!("{round}  {}", files.join(", "));
                    let old = self.is_old();
                    self.announce(&json!({ "told": "changed", "round": round, "files": files, "old": old }), &text);
                }
            }
            News::Checked { round, ok, diags, text, seconds } => {
                let check = json!({ "round": round, "ok": ok, "diagnostics": diags.0, "took": seconds });
                let mut line =
                    format!("{round}  {} in {} s", if ok { "checked" } else { "the source has mistakes, found" }, short(seconds));
                if text == self.said && !text.is_empty() {
                    line += ", with the same to say as before";
                } else if !text.is_empty() {
                    line = format!("{text}\n{line}");
                }
                self.said = text;
                let mut event = check.clone();
                event["told"] = json!("check");
                self.check = check;
                self.announce(&event, &line);
                if !ok {
                    self.is_done(round, false);
                }
            }
            News::Failed { round, step, diags, text } => {
                if step == "page" {
                    self.undrawn = round;
                } else {
                    self.is_done(round, false);
                }
                self.failed(round, step, &diags, &text);
            }
            News::Built { round, server } => self.built(round, server),
            News::Drawn { round, page, lacks, seconds } => {
                let html = document(&page, if self.lan { "ws: http:" } else { LINK }).into_bytes();
                let Value::Object(data) = page.data else { return };
                let mut served = self.page.lock().expect("nobody panics with it");
                // Until there is another one the last one stands there: most changes make none necessary.
                let another = !page.wasm.is_empty() && served.module != page.wasm;
                let module = if another { page.wasm } else { served.module.clone() };
                *served = Arc::new(Served { html, module });
                drop(served);
                let before = self.drawn.take().map(|(_, data)| data).unwrap_or_default();
                // What is not computed yet is no news: until then the old one can stand there, marked as old.
                // When `view.toml` goes, the page is arranged as every other one again, and that has to be told.
                let is_new = |name: &str, block: &Value| {
                    (!block.is_null() || name == "arranged") && before.get(name).unwrap_or(&Value::Null) != block
                };
                let has = data.iter().filter(|(name, block)| is_new(name, block)).map(|(name, _)| name.as_str());
                let has: Vec<&str> = has.chain(another.then_some("module")).collect();
                let event = json!({ "told": "page", "round": round, "has": has, "lacks": lacks, "took": seconds });
                self.drawn = Some((round, data));
                self.lacks = !lacks.is_empty();
                let text = match !lacks.is_empty() {
                    true => String::new(),
                    false => format!("{round}  the page is drawn, after {} s", short(seconds)),
                };
                self.announce(&event, &text);
            }
        }
    }

    fn failed(&mut self, round: usize, step: &str, diags: &Diags, text: &str) {
        let what = match step {
            "build" => "it could not be built",
            "run" => "it does not run",
            _ => "it has no page",
        };
        if step != "page" {
            self.broken = json!({ "step": step, "diagnostics": diags.0, "text": text });
        }
        let text = format!("{text}\n{round}  {what}");
        self.announce(&json!({ "told": "failed", "round": round, "step": step, "diagnostics": diags.0 }), &text);
    }

    /// The board may be ordered as long as somebody holds the button, and until whoever commands falls silent.
    fn grips(&mut self) {
        let Some(real) = &self.real else { return };
        match self.holds {
            Some((_, _, at)) if self.pressed.1 > self.lapsed => real.holds(self.pressed.1, at),
            _ => real.lets_go(),
        }
    }

    /// The board, if something is to be done to it.
    fn board(&mut self) -> Result<&mut Cable, Diag> {
        if self.steps {
            return Err(wrong("a real board does not wait", "leave `--steps` out to order one"));
        }
        let real = self.real.as_mut().ok_or_else(|| wrong("there is no board", "`nihilo dev --device PORT` looks at one"))?;
        real.may_be_ordered()?;
        Ok(real)
    }

    fn hears_the_board(&mut self, said: cable::Said) {
        let news = self.real.as_mut().map(|real| real.hears(said)).unwrap_or_default();
        for (event, text) in news {
            self.announce(&event, &text);
        }
    }

    fn built(&mut self, round: usize, server: Box<Server>) {
        if let Some(real) = &self.real {
            real.expects(server.programs().map(|(_, sum)| sum).collect());
        }
        // Where it is still on its way to replace the one that runs, it is the one to compare with.
        let plays = self.past.plays.as_deref();
        let (last, on_its_way) = match &mut self.next {
            Some(next) => (Some(&mut next.server), true),
            None => (self.server.as_mut(), false),
        };
        if let Some(last) = last.filter(|s| s.is_like(&server, plays)) {
            let looks_the_same = last.looks_like(&server);
            let renamed = last.takes_words_of(*server);
            if let Some(next) = &mut self.next {
                next.round = round;
            }
            if !on_its_way {
                self.round = round;
                if !looks_the_same {
                    self.looks_so_since = round;
                }
                self.is_done(round, true);
                if renamed {
                    self.binds();
                }
                let text = format!("{round}  what runs is the same as before");
                let hello = self.described();
                self.announce(&json!({ "told": "same", "round": round, "hello": hello, "seconds": self.now() }), &text);
            }
            return;
        }
        let was = self.now();
        let mut server = server;
        let mut left_out = BTreeSet::new();
        let story = self.past.plays.as_ref().map(|name| (name, Story::of(&mut server, name)));
        let story = match story {
            Some((name, Err(_))) => {
                left_out.insert(format!("scenario {name}"));
                self.past.plays = None;
                Story::default()
            }
            Some((_, Ok(story))) => story,
            None => Story::default(),
        };
        let due = self.past.times().chain([was]).collect();
        // By steps it takes the time that it takes, and is the same each time.
        let hurries = (!self.steps).then(Instant::now);
        let (heard, told, senses) = (Heard::default(), Instant::now(), Senses::of(&server));
        self.next = Some(Next { round, server, was, due, deed: 0, hurries, told, heard, lost: 0, left_out, story, senses });
    }

    /// The new device gets what the old one got, at the same times, as fast as it goes.
    fn redoes(&mut self) {
        let Some(mut next) = self.next.take() else { return };
        match next.goes_on(&self.past) {
            Ok(false) => {
                if next.told.elapsed() >= SHOWS {
                    next.told = Instant::now();
                    let (now, until) = (next.server.session.now(), next.due.back().copied().unwrap_or(next.was));
                    let heard = next.server.said(&next.heard.text);
                    let event = json!({ "told": "redoing", "round": next.round, "seconds": now, "until": until, "heard": heard });
                    let text = format!("{}  the new one catches up, {} of {} s", next.round, short(now), short(until));
                    self.announce(&event, &text);
                }
                self.next = Some(next);
            }
            Ok(true) => self.takes_over(next),
            Err(d) => {
                self.round = next.round;
                self.breaks(d);
            }
        }
    }

    fn takes_over(&mut self, next: Next) {
        let (was, first) = (next.was, self.server.is_none());
        self.server = Some(next.server);
        self.round = next.round;
        self.looks_so_since = next.round;
        self.past.forget_kept();
        let now = self.now();
        self.story = next.story;
        self.story.stands_at(now);
        // What the scenario has turned until now stands so, unless somebody has turned it since.
        for t in &self.story.turns[..self.story.done] {
            if !self.past.has_turned(&t.name, t.at) {
                self.past.world.turn(&t.name, t.value);
            }
        }
        let mut heard = next.heard;
        let lost = heard.shorten();
        self.senses = next.senses;
        self.unasked = Unasked { heard: heard.clone(), lost: next.lost + lost, left_out: next.left_out.clone() };
        self.is_done(self.round, true);
        self.plugs();
        let now = self.now();
        self.settles(was);
        self.binds();
        let took = self.saved.1.elapsed().as_secs_f64();
        let hello = self.described();
        let mut event = json!({ "told": "new", "round": next.round, "hello": hello, "seconds": now, "was": was, "took": took });
        event["left_out"] = json!(next.left_out);
        self.stands(&mut event);
        event["heard"] = json!(self.server.as_ref().map(|s| s.said(&heard.text)));
        event["log"] = json!(heard.log);
        let mut text = match first {
            true => format!("{}  it runs, after {} s", next.round, short(took)),
            false => format!("{}  the new one runs at {} s, {} s after it was saved", next.round, short(now), short(took)),
        };
        if !first && !self.reached(was) {
            text += &format!("; the old one was at {} s: long pauses are shorter", short(was));
        }
        if !next.left_out.is_empty() {
            text += &format!("; it has nothing called {}", next.left_out.into_iter().collect::<Vec<_>>().join(", "));
        }
        self.announce(&event, &text);
    }

    /// The ports go to the device that runs now.
    fn plugs(&mut self) {
        let (Some(ports), Some(server)) = (&mut self.ports, &self.server) else { return };
        let (event, text) = match ports.joins(server) {
            Ok(new) if new.is_empty() => return,
            Ok(new) => {
                let text = new.iter().map(|(name, at)| format!("`{name}` is {at} for programs that open a port"));
                (json!({ "told": "ports", "ports": ports.told() }), text.collect::<Vec<_>>().join("\n"))
            }
            Err(d) => {
                (json!({ "told": "ports", "ports": ports.told(), "error": [d] }), format!("no program can open a port: {}", d.message))
            }
        };
        self.announce(&event, &text);
    }

    fn reached(&self, seconds: f64) -> bool {
        self.server.as_ref().is_some_and(|s| s.session.has_come(seconds))
    }

    /// Time is another one than it was: everything that is to come is as far ahead as it had been.
    fn settles(&mut self, was: f64) {
        let now = self.now();
        let wall = Instant::now();
        self.apart = self.wall() - now;
        self.paced = (wall, now);
        if let Some(ports) = &mut self.ports {
            ports.begins_anew();
        }
        // Nobody could say anything meanwhile.
        self.commands.iter_mut().for_each(|(_, at)| *at = wall);
        for c in self.clients.values_mut() {
            c.since = c.since.map(|t| t + (now - was)).filter(|t| *t >= 0.0);
            c.waits.iter_mut().for_each(|w| w.until += now - was);
            // Who has only the rows to go by learns where it is now, also if time stands still from here on.
            c.rows.iter_mut().for_each(|r| r.next = if r.begins { now } else { r.after(now) });
            c.on_the_way.clear();
        }
    }

    /// Finds everybody's rows in another device.
    fn binds(&mut self) {
        let Some(server) = &self.server else { return };
        for c in self.clients.values_mut() {
            c.lets_go(|r| r.bind(server, self.real.as_ref()).err().map(|d| d.message));
        }
    }

    /// It is known now whether this round runs.
    fn is_done(&mut self, round: usize, runs: bool) {
        self.done = Some((round, runs, Instant::now()));
        self.unwritten = true;
    }

    /// Whether everything that has been seen of the files runs or cannot run, and if it runs, whether lamps and sounders have been
    /// looked at.
    fn is_settled(&self) -> bool {
        let Some((round, runs, since)) = self.done.filter(|_| self.next.is_none()) else { return false };
        let stands = self.steps || self.rate == 0.0 || !runs || self.senses.knows();
        round == self.saved.0 && (stands || since.elapsed() > LISTENS)
    }

    /// Answers `now`, and writes the same down after each round.
    fn tells_how_things_are(&mut self) {
        let asks: Vec<u64> = self.clients.iter().filter(|(_, c)| c.asks.iter().any(|(_, looked)| *looked)).map(|(who, _)| *who).collect();
        if (asks.is_empty() && !self.unwritten) || !self.is_settled() {
            return;
        }
        let now = match self.how_things_are() {
            Ok(now) => now,
            Err(d) => return self.breaks(d),
        };
        if std::mem::take(&mut self.unwritten) {
            let at = self.folder.join("now.json");
            if let Err(e) = nihilo_lang::replace_file(&at, format!("{now}\n")) {
                self.terminal.tell(&Value::Null, &format!("cannot write {}: {e}", at.display()));
            }
        }
        for who in &asks {
            let Some(c) = self.clients.get_mut(who) else { continue };
            let (told, still): (Vec<_>, Vec<_>) = std::mem::take(&mut c.asks).into_iter().partition(|(_, looked)| *looked);
            c.asks = still;
            for (id, _) in told {
                let mut answer = now.clone();
                answer["id"] = json!(id);
                c.guest.tell(answer.to_string());
            }
        }
        if !asks.is_empty() {
            self.unasked = Unasked::default();
        }
    }

    fn how_things_are(&mut self) -> Result<Value, Diag> {
        let mut check = self.check.clone();
        check["text"] = json!(self.said);
        let mut out = json!({
            "round": self.saved.0,
            "ok": self.done.is_some_and(|(_, runs, _)| runs),
            "how": self.how,
            "check": check,
            "failed": self.broken,
            "seconds": null,
        });
        if let Ok(text) = std::fs::read_to_string(self.folder.join("notes.json")) {
            // Whatever stands there somebody wanted to say.
            out["notes"] = serde_json::from_str(&text).unwrap_or(json!(text));
        }
        // One of an earlier run shows something else.
        let begun = SystemTime::now() - self.begun.elapsed();
        if std::fs::metadata(self.folder.join("now.png")).and_then(|m| m.modified()).is_ok_and(|at| at > begun) {
            out["picture"] = json!("build/dev/now.png");
        }
        let world = json!(self.past.world);
        out["real"] = json!(self.real.as_ref().map(|r| {
            let mut told = r.told();
            told["heard"] = tail(r.text(), 0);
            told
        }));
        let Some(server) = self.server.as_deref_mut() else { return Ok(out) };
        if let Some(real) = &self.real {
            out["real"]["simulated"] = json!(simulated(server, real, &out["real"]["channels"])?);
        }
        let heard = &self.unasked.heard;
        let most = heard.text.values().map(Vec::len).max().unwrap_or(0);
        // What had to go was of the one that had said most.
        let lost = |bytes: &[u8]| if bytes.len() == most { self.unasked.lost } else { 0 };
        let said: Map<String, Value> = heard.text.iter().map(|(p, b)| (server.path(*p).to_string(), tail(b, lost(b)))).collect();
        out["running"] = json!(self.round);
        out["seconds"] = json!(server.session.now());
        out["heard"] = json!(said);
        out["log"] = json!(heard.log);
        out["left_out"] = json!(self.unasked.left_out);
        out["seen"] = json!(seen(server, &self.senses, &world["set"])?);
        Ok(out)
    }

    // -----------------------------------------------------------------------
    // Guests

    /// The first line of `nihilo step`, and what can be asked of this one
    fn described(&self) -> Option<Value> {
        let server = self.server.as_ref()?;
        let mut hello = server.hello();
        let can = [("play", true), ("rate", !self.steps), ("go", server.is_ordered())];
        hello["can"] = json!(can.iter().filter(|(_, can)| *can).map(|(word, _)| word).collect::<Vec<_>>());
        let modes = |lens: &Lens| -> Vec<Value> {
            let one = |m: &PictureMode| json!({ "size": m.pixels, "rate": m.hertz, "focus": brush::focus(lens, m) });
            lens.modes.iter().map(one).collect()
        };
        let links = server.links();
        let camera = |c: &Camera| {
            let light = c.lens.light.map(|_| c.light);
            (c.name.clone(), json!({ "on": links[c.link], "late": c.late, "light": light, "modes": modes(c.lens) }))
        };
        hello["cameras"] = Value::Object(server.cameras().iter().map(camera).collect());
        Some(hello)
    }

    /// What was made of other files than those that are there now: what runs, and the page. Who takes a change back has both at once.
    fn is_old(&self) -> Value {
        let like = |round: &usize| self.like.get(round).copied().unwrap_or(*round);
        let now = like(&self.saved.0);
        let runs = self.next.is_none() && like(&self.round) == now;
        let page = !self.lacks && self.drawn.as_ref().is_some_and(|(round, _)| like(round) == now);
        json!({ "runs": !runs, "page": !page })
    }

    fn hello(&self) -> Value {
        let nothing = || json!({ "protocol": PROTOCOL, "name": null, "terminals": [], "stimuli": {}, "nets": [], "values": {}, "can": [], "cameras": {} });
        let mut hello = self.described().unwrap_or_else(nothing);
        hello["clock"] = json!(if self.steps { "steps" } else { "wall" });
        hello["commands"] = json!(self.commands.map(|(who, _)| who));
        hello["rate"] = json!(if self.steps { None } else { Some(self.rate) });
        self.stands(&mut hello);
        hello["seconds"] = json!(self.now());
        hello["round"] = json!(self.round);
        hello["real"] = json!(self.real.as_ref().map(Cable::told));
        hello["stale"] = json!(self.round != self.saved.0);
        hello["old"] = self.is_old();
        hello["check"] = self.check.clone();
        hello["ports"] = json!(self.ports.as_ref().map(Ports::told));
        hello["page"] = json!(self.drawn.as_ref().map(|(round, _)| round));
        hello
    }

    /// What has been done to the device and still is, and which scenario it plays until when.
    fn stands(&self, message: &mut Value) {
        message["world"] = json!(self.past.world);
        message["plays"] =
            json!(self.past.plays.as_ref().filter(|_| !self.story.over).map(|name| json!({ "scenario": name, "until": self.story.lasts })));
    }

    fn meets(&mut self, event: Event) {
        match event {
            Event::News(news) => self.hears_of(news),
            Event::Real(said) => self.hears_the_board(said),
            Event::Came(who, guest) => {
                let mut hello = self.hello();
                hello["you"] = json!(who);
                guest.tell(hello.to_string());
                let (heard, since, waits) = (None, None, None);
                let (asked, rows) = (VecDeque::new(), Vec::new());
                self.clients.insert(
                    who,
                    Client {
                        guest,
                        asked,
                        heard,
                        lost: 0,
                        since,
                        waits,
                        asks: Vec::new(),
                        rows,
                        on_the_way: Vec::new(),
                        given: 0,
                        listens: false,
                    },
                );
                self.terminal.tell(&json!({ "told": "came", "who": who }), &format!("guest {who} has come"));
            }
            Event::Said(who, text) => {
                if let Some(c) = self.clients.get_mut(&who) {
                    if c.asked.len() < QUEUE {
                        c.asked.push_back(text);
                    } else {
                        let e = wrong(format!("{QUEUE} requests wait already"), "wait for an answer before the next request");
                        c.guest.tell(json!({ "error": [e] }).to_string());
                    }
                }
            }
            Event::Left(who) => self.leaves(who),
            Event::Looked(who) => {
                self.clients.get_mut(&who).into_iter().flat_map(|c| &mut c.asks).for_each(|(_, looked)| *looked = true);
            }
        }
    }

    fn leaves(&mut self, who: u64) {
        self.holds.take_if(|(other, _, _)| *other == who);
        if self.clients.remove(&who).is_some() {
            self.terminal.tell(&json!({ "told": "left", "who": who }), &format!("guest {who} has left"));
        }
        if self.commands.is_some_and(|(c, _)| c == who) {
            self.commander(None);
        }
    }

    fn commander(&mut self, who: Option<u64>) {
        let before = self.commands.map(|(who, _)| who);
        self.commands = who.map(|who| (who, Instant::now()));
        if who.is_none() && before.is_some() {
            self.lapsed = self.pressed.1;
        }
        if who != before {
            self.tell(&json!({ "told": "commands", "who": who, "before": before, "seconds": self.now() }));
        }
    }

    /// To all who listen.
    fn tell(&mut self, what: &Value) {
        let text = what.to_string();
        let gone: Vec<u64> = self.clients.iter().filter(|(_, c)| c.listens && !c.guest.tell(text.clone())).map(|(who, _)| *who).collect();
        gone.into_iter().for_each(|who| self.leaves(who));
    }

    /// And to the terminal.
    fn announce(&mut self, event: &Value, text: &str) {
        self.terminal.tell(event, text);
        self.tell(event);
    }

    /// What has been done to the device, to all who listen.
    fn tells_deeds(&mut self) {
        let now = self.now();
        for (who, (world, place)) in std::mem::take(&mut self.did) {
            let mut line = json!(world);
            line.as_object_mut().into_iter().for_each(|all| all.retain(|_, x| x.as_object().is_some_and(|x| !x.is_empty())));
            if !place.is_empty() {
                line["place"] = json!(place);
            }
            (line["told"], line["who"], line["seconds"]) = (json!("did"), json!(who), json!(now));
            self.tell(&line);
        }
    }

    fn news(&mut self) {
        self.tells_deeds();
        let fresh = std::mem::take(&mut self.fresh);
        let Some(server) = self.server.as_ref().filter(|_| !fresh.text.is_empty() || !fresh.log.is_empty()) else { return };
        let mut line = json!({ "told": "heard", "seconds": server.session.now(), "heard": server.said(&fresh.text) });
        if !fresh.log.is_empty() {
            line["log"] = json!(fresh.log);
        }
        self.tell(&line);
    }

    /// Answers whose time has come, and requests that nothing stands before.
    fn obeys(&mut self) -> Result<(), Diag> {
        let all: Vec<u64> = self.clients.keys().copied().collect();
        for who in all {
            while let Some(c) = self.clients.get_mut(&who) {
                let (id, answer) = if let Some(w) = c.waits.take() {
                    // By the clock whoever has something new to say does not wait for its turn: it may be the stop.
                    let more = !self.steps && !c.asked.is_empty();
                    if self.server.as_ref().is_some_and(|s| !more && !s.session.has_come(w.until)) {
                        c.waits = Some(w);
                        break;
                    }
                    (w.id.clone(), self.over(who, &w).map(Some))
                } else if let Some(text) = c.asked.pop_front() {
                    match serde_json::from_str::<Value>(&text) {
                        Err(e) => {
                            let e = wrong(format!("a request that cannot be read: {e}"), "write one JSON object in each message");
                            (None, Err(e))
                        }
                        Ok(mut request) => {
                            let mut takes = |name: &str| request.as_object_mut().and_then(|r| r.remove(name));
                            let (id, speaks) = (takes("id"), takes("protocol"));
                            match speaks.filter(|n| *n != json!(PROTOCOL)) {
                                Some(other) => (id, Err(another(&other))),
                                None => (id.clone(), self.asked(who, id, request)),
                            }
                        }
                    }
                } else {
                    break;
                };
                let Some(mut answer) = answer.unwrap_or_else(|e| Some(json!({ "error": [e] }))) else { continue };
                if let Some(id) = id {
                    answer["id"] = id;
                }
                if self.clients.get(&who).is_some_and(|c| !c.guest.tell(answer.to_string())) {
                    self.leaves(who);
                }
            }
        }
        Ok(())
    }

    /// The answer to a step.
    fn over(&mut self, who: u64, w: &Waits) -> Result<Value, Diag> {
        let now = self.now();
        self.active(who);
        // By steps the lines are the same each time, however fast they are made.
        if self.steps {
            self.tells_deeds();
        }
        let Some(c) = self.clients.get_mut(&who) else { return Ok(Value::Null) };
        let heard = c.heard.replace(Heard::default()).unwrap_or_default();
        let lost = std::mem::take(&mut c.lost);
        c.since = Some(now);
        let server = self.device()?;
        let volts = w.volts.iter().map(|n| Ok((n.clone(), server.net(n)?))).collect::<Result<Vec<_>, Diag>>()?;
        let mut answer = server.tells(&heard, &volts)?;
        if lost > 0 {
            answer["lost"] = json!(lost);
        }
        Ok(answer)
    }

    /// It has not fallen silent.
    fn active(&mut self, who: u64) {
        if let Some((_, at)) = self.commands.as_mut().filter(|(c, _)| *c == who) {
            *at = Instant::now();
        }
    }

    /// Nothing, if the answer takes its time.
    fn asked(&mut self, who: u64, id: Option<Value>, request: Value) -> Result<Option<Value>, Diag> {
        let read = |e: serde_json::Error| {
            wrong(format!("a request that cannot be read: {e}"), "`nihilo explain dev` and `nihilo explain step` have the list")
        };
        if request["do"].as_str().is_some_and(|x| MORE.contains(&x)) {
            let request = serde_json::from_value(request).map_err(read)?;
            if matches!(request, More::Now) {
                self.clients.get_mut(&who).into_iter().for_each(|c| c.asks.push((id.clone(), false)));
                // Nobody looks at the files any more: it is over, and whoever waits hears that.
                let _ = self.looks.send(who);
                return Ok(None);
            }
            return self.more(who, request).map(Some);
        }
        let mut request: Request = serde_json::from_value(request).map_err(read)?;
        if let Request::Go { to } = &request {
            request = self.device()?.goes(to)?;
        }
        let now = self.now();
        match &request {
            Request::Step { seconds, send, set, volts } => {
                let ready = self.device()?.ready(*seconds, send, set, volts)?;
                // What the world does everybody may do, at any time: press a button, pull a plug, hit the stop.
                if !send.is_empty() || (self.steps && *seconds > 0.0) {
                    self.commanding(who)?;
                }
                self.device()?.does(&ready)?;
                self.done(who, now, &request);
                self.waits(who, id, *seconds, ready);
                Ok(None)
            }
            Request::Touch { .. } => {
                let answer = self.device()?.answer(request.clone())?;
                self.done(who, now, &request);
                Ok(Some(answer))
            }
            Request::Go { .. } | Request::Keep | Request::Back { .. } | Request::Vary { .. } | Request::Counts => {
                self.device()?;
                self.commanding(who)?;
                let answer = self.device()?.answer(request.clone())?;
                match request {
                    Request::Keep => self.past.keep(),
                    Request::Back { to } => {
                        self.past.back(to);
                        let there = self.now();
                        self.story.stands_at(there);
                        self.back(now);
                    }
                    _ => {}
                }
                Ok(Some(answer))
            }
        }
    }

    /// Remembers what somebody has done, for the next device and for whoever listens.
    fn done(&mut self, who: u64, now: f64, request: &Request) {
        self.past.add(now, request);
        let (world, places) = self.did.entry(Some(who)).or_default();
        world.add(request);
        if let Request::Touch { place, .. } = request {
            places.extend(place.clone());
        }
        // Whoever only lets time pass has done nothing.
        self.did.retain(|_, (world, places)| !world.is_empty() || !places.is_empty());
    }

    /// By steps so long from now. By the clock so long after its last answer: who thinks for a while gets the next one sooner,
    /// or at once, and all that was heard meanwhile.
    fn waits(&mut self, who: u64, id: Option<Value>, seconds: f64, ready: Ready) {
        let now = self.now();
        let Some(c) = self.clients.get_mut(&who) else { return };
        let since = c.since.filter(|_| !self.steps).unwrap_or(now);
        c.heard.get_or_insert_default();
        c.waits = Some(Waits { id, until: (since + seconds).max(now), volts: ready.volts.into_iter().map(|v| v.0).collect() });
    }

    /// After a return to an earlier moment.
    fn back(&mut self, was: f64) {
        self.settles(was);
        self.fresh = Heard::default();
        self.did.clear();
        self.clients.values_mut().filter(|c| c.heard.is_some()).for_each(|c| c.heard = Some(Heard::default()));
        let mut line = json!({ "told": "back", "seconds": self.now() });
        self.stands(&mut line);
        self.tell(&line);
    }

    fn commanding(&mut self, who: u64) -> Result<(), Diag> {
        match self.commands {
            Some((other, _)) if other != who => {
                let other = if other == ports::WHO { "a program at a port".into() } else { format!("guest {other}") };
                let text = format!("{other} commands, and you are guest {who}");
                Err(wrong(text, "`{\"do\":\"take\"}` takes the command; what the world does, `set` and `touch`, everybody may do"))
            }
            Some(_) => {
                self.active(who);
                Ok(())
            }
            None => {
                self.commander(Some(who));
                Ok(())
            }
        }
    }

    /// The file is the truth: whoever has done what a note asks for takes it out there.
    fn notes(&mut self, add: Option<Note>, drop: Option<u64>) -> Result<Value, Diag> {
        let at = self.folder.join("notes.json");
        let mut all: Vec<Note> = match std::fs::read_to_string(&at) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| wrong(format!("{} is no list of notes: {e}", at.display()), "repair it, or delete it"))?,
            Err(_) => Vec::new(),
        };
        let changes = add.is_some() || drop.is_some();
        let mut said = String::new();
        if let Some(note) = add {
            if note.text.trim().is_empty() || note.text.len() > NOTE || all.len() >= NOTES {
                return Err(wrong(
                    format!("a note has 1 to {NOTE} bytes of text, and there are {NOTES} at the most"),
                    "shorten it, or drop others",
                ));
            }
            let place = [&note.about, &note.from].map(|x| x.as_deref().unwrap_or_default());
            said = format!("somebody says, and it stands in build/dev/notes.json: {} {}: {}", place[0], place[1], note.text);
            let number = all.iter().map(|n| n.number).max().unwrap_or(0) + 1;
            all.push(Note { number, ..note });
        }
        all.retain(|n| Some(n.number) != drop);
        let told = json!({ "told": "notes", "notes": all });
        if changes {
            let text = serde_json::to_string_pretty(&all).expect("a note is plain data");
            nihilo_lang::replace_file(&at, format!("{text}\n"))
                .map_err(|e| Diag::error("T001", format!("cannot write {}: {e}", at.display())))?;
            self.unwritten = true;
            self.announce(&told, &said);
        }
        Ok(json!({ "notes": all }))
    }

    /// The one file of the source that the page writes, and only what can be read as such a file.
    fn arrange(&mut self, text: &str) -> Result<Value, Diag> {
        if self.lan {
            return Err(wrong(
                "the page is arranged on the computer where the source is",
                "open it there, or start `nihilo dev` without `--lan`",
            ));
        }
        arranged::parses(text)?;
        // This one lies in `build/dev` of the project.
        let root = self.folder.ancestors().nth(2).expect("the folder has been made below the project");
        let at = root.join(arranged::FILE);
        nihilo_lang::replace_file(&at, text).map_err(|e| Diag::error("T001", format!("cannot write {}: {e}", arranged::FILE)))?;
        Ok(json!({ "written": arranged::FILE }))
    }

    fn more(&mut self, who: u64, request: More) -> Result<Value, Diag> {
        match request {
            More::Arrange { text } => return self.arrange(&text),
            More::Rows { of, every, now } => return self.rows(who, of, every, now, false),
            More::Shows { of, every } => return self.rows(who, of, every, true, true),
            More::Sees { of, mode, one_in, light, noise, exposure } => {
                let how =
                    Looks { mode, one_in: one_in.unwrap_or(1), light, noise: noise.unwrap_or(true), exposure: exposure.unwrap_or(true) };
                return self.looks_through(who, of, how);
            }
            More::Page { blocks } => return self.data(&blocks),
            More::Notes { add, drop } => return self.notes(add, drop),
            // It is answered when it is known.
            More::Now => {}
            More::Stop { rows } => {
                let c = self.clients.get_mut(&who).into_iter().flat_map(|c| &mut c.rows);
                if !c.map(|r| r.number).any(|n| n == rows) {
                    return Err(wrong(format!("there are no rows {rows}"), "the answer to `rows` has their number"));
                }
                self.clients.get_mut(&who).into_iter().for_each(|c| c.rows.retain(|r| r.number != rows));
            }
            More::Listen => self.clients.get_mut(&who).into_iter().for_each(|c| c.listens = true),
            More::Take => self.commander(Some(who)),
            More::Give => {
                if self.commands.is_some_and(|(c, _)| c == who) {
                    self.commander(None);
                }
            }
            More::Hold { hand, press, begins } => {
                if !same(&hand, &self.hand) {
                    let help = "a person holds the button of the page on the computer that has the cable: a program cannot do that";
                    return Err(wrong("this is not the page with the button", help));
                }
                self.board()?;
                if self.holds.is_some_and(|(other, _, at)| other != who && at.elapsed() < GRIP) {
                    return Err(wrong("somebody holds the button on another page", "one is enough"));
                }
                if self.pressed.0 != Some((who, press)) {
                    if !begins {
                        // Nobody knows whether the finger is still there.
                        return Err(refused(
                            "the button has not been pressed since this connection began",
                            "let go of it and press it once more",
                        ));
                    }
                    self.pressed = (Some((who, press)), self.pressed.1 + 1);
                } else if self.pressed.1 <= self.lapsed || self.real.as_ref().is_some_and(|real| real.is_spent(self.pressed.1)) {
                    self.holds = None;
                    return Err(refused(
                        "the button counts as let go: a sign of it came too late, whoever commands fell silent, or the board began anew",
                        "let go of it and press it once more",
                    ));
                }
                self.holds = Some((who, press, Instant::now()));
                self.active(who);
            }
            More::LetGo => {
                self.holds.take_if(|(other, _, _)| *other == who);
                self.grips();
            }
            More::Order { send, numbers } => {
                let order = match (send, numbers) {
                    (Some(send), None) => {
                        let bytes = unhex(&send);
                        Order::Words(
                            bytes.ok_or_else(|| wrong(format!("`{send}` is no row of bytes"), "two hexadecimal digits for each byte"))?,
                        )
                    }
                    (None, Some(numbers)) => Order::Numbers(numbers),
                    _ => return Err(wrong("an order is either `send` or `numbers`", "`{\"do\":\"order\",\"numbers\":{\"speed\":1.5}}`")),
                };
                self.board()?;
                if self.holds.is_none_or(|(_, _, at)| at.elapsed() >= GRIP) {
                    let help = "a person presses it on the page and holds it: a program cannot do that";
                    return Err(refused("nobody holds the button", help));
                }
                self.commanding(who)?;
                return Ok(json!({ "order": self.board()?.orders(order) }));
            }
            More::Restart => {
                self.device()?;
                self.commanding(who)?;
                let was = self.now();
                self.device()?.begin_anew()?;
                (self.past, self.story) = (Past::default(), Story::default());
                self.back(was);
            }
            More::Play { scenario } => {
                self.device()?;
                self.commanding(who)?;
                let was = self.now();
                self.story = match &scenario {
                    Some(name) => Story::of(self.device()?, name)?,
                    None => {
                        self.device()?.begin_anew()?;
                        Story::default()
                    }
                };
                self.past = Past::of(scenario);
                self.back(was);
            }
            More::Rate { rate } => {
                if self.steps {
                    return Err(wrong("there is no clock here", "by steps time goes on as far as the one who commands says"));
                }
                if !(0.0..=FASTEST).contains(&rate) {
                    let help = format!("from 0, which halts it, to {FASTEST}; what is too fast for this computer is as fast as it can");
                    return Err(wrong(format!("a rate of {rate}"), &help));
                }
                self.commanding(who)?;
                let now = self.now();
                self.rate = rate;
                self.apart = self.wall() - now;
                self.paced = (Instant::now(), now);
                self.tell(&json!({ "told": "rate", "rate": rate, "who": who, "seconds": now }));
            }
        }
        Ok(json!({ "seconds": self.now(), "commands": self.commands.map(|(who, _)| who) }))
    }

    fn data(&self, blocks: &[String]) -> Result<Value, Diag> {
        let none = || wrong("there is no page yet", "`listen` tells when there is one; with `--bare` there is none");
        let (round, data) = self.drawn.as_ref().ok_or_else(none)?;
        let block = |name: &String| {
            let names = data.keys().cloned().collect::<Vec<_>>().join(", ");
            let found = data.get(name).ok_or_else(|| wrong(format!("the page has no block `{name}`"), &format!("there are {names}")))?;
            Ok((name.clone(), found.clone()))
        };
        let page = if blocks.is_empty() { data.clone() } else { blocks.iter().map(block).collect::<Result<_, Diag>>()? };
        Ok(json!({ "round": round, "page": page }))
    }

    fn rows(&mut self, who: u64, of: Vec<String>, every: f64, begins: bool, screens: bool) -> Result<Value, Diag> {
        let (least, help) = match screens {
            true => (LOOKS, "at most 20 a second: write 0.05 or more"),
            false => (ROW, "at most 200 a second: write 0.005 or more"),
        };
        if !(every.is_finite() && every >= least) {
            return Err(wrong(format!("a look every {every} s"), help));
        }
        self.gets(
            who,
            Rows {
                number: 0,
                every,
                begins,
                next: 0.0,
                of,
                curves: Vec::new(),
                wide: Vec::new(),
                screens: screens.then(Vec::new),
                sees: None,
            },
        )
    }

    fn looks_through(&mut self, who: u64, of: Vec<String>, how: Looks) -> Result<Value, Diag> {
        if how.one_in == 0 {
            return Err(wrong("one in 0 pictures", "1 is every picture of the camera, 5 every fifth"));
        }
        if let Some(lux) = how.light.filter(|lux| !(*lux > 0.0 && lux.is_finite())) {
            return Err(wrong(format!("a light of {lux} lx"), "a desk at night has some 50 lx, a lit room 300, a cloudy day 10000"));
        }
        if let Scene::Never(why) = self.scene() {
            return Err(*why);
        }
        let rows = Rows {
            number: 0,
            every: 0.0,
            begins: true,
            next: 0.0,
            of,
            curves: Vec::new(),
            wide: Vec::new(),
            screens: None,
            sees: Some(how),
        };
        self.gets(who, rows)
    }

    fn gets(&mut self, who: u64, mut rows: Rows) -> Result<Value, Diag> {
        let Some(server) = self.server.as_deref() else { return Err(nothing_runs()) };
        let columns = rows.bind(server, self.real.as_ref())?;
        if columns.is_empty() {
            return Err(wrong("rows of nothing", "name something in `of`, such as `volts V3V3`"));
        }
        let now = self.now();
        let Some(c) = self.clients.get_mut(&who) else { return Ok(Value::Null) };
        if c.rows.len() == ROWS {
            return Err(wrong(format!("{ROWS} kinds of rows come already"), "`stop` ends one of them; one row may have many columns"));
        }
        c.given = c.given.wrapping_add(1);
        rows.number = c.given;
        // What never changes, or stands still just now, is seen all the same.
        rows.next = if rows.begins { now } else { rows.after(now) };
        c.rows.push(rows);
        Ok(json!({ "rows": c.given, "columns": columns, "seconds": now }))
    }

    /// The rows whose time is now.
    fn shows(&mut self) -> Result<(), Diag> {
        let Some(server) = &mut self.server else { return Ok(()) };
        let now = server.session.now();
        for c in self.clients.values_mut() {
            for r in &mut c.rows {
                if r.sees.is_some() || !server.session.has_come(r.next) {
                    continue;
                }
                if let Some(screens) = &mut r.screens {
                    r.next = after(now, r.every);
                    let mut all = server.pictures()?;
                    for (i, (part, sent)) in screens.iter_mut().enumerate() {
                        let Some(at) = all.iter().position(|f| f.part == *part) else { continue };
                        let mut new = all.swap_remove(at);
                        new.at = 0.0;
                        if sent.as_ref() != Some(&new) && c.guest.show(picture(r.number, i as u16, now, &new)) {
                            *sent = Some(new);
                        }
                    }
                    continue;
                }
                let mut simulated = server.numbers(&mut r.curves)?.into_iter();
                let mut row = Vec::new();
                for (name, wide) in r.of.iter().zip(&r.wide) {
                    match wide {
                        Some(wide) => row.extend(simulated.by_ref().take(*wide)),
                        None => row.push(self.real.as_ref().map_or(f64::NAN, |b| b.now.value(name.trim_start_matches(REAL)))),
                    }
                }
                r.next = r.after(now);
                let mut bytes = vec![1, 0];
                bytes.extend(r.number.to_le_bytes());
                bytes.extend((row.len() as u32).to_le_bytes());
                bytes.extend(now.to_le_bytes());
                row.iter().for_each(|x| bytes.extend((*x as f32).to_le_bytes()));
                // Its thread says when it has gone.
                c.guest.show(bytes);
            }
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Cameras

    fn scene(&mut self) -> Scene {
        if self.how.bare {
            return Scene::Never(Box::new(wrong("nothing is drawn here", "leave `--bare` out: a camera sees what the page shows")));
        }
        let never = |text: &str| Scene::Never(Box::new(wrong(text, "`listen` tells what is wrong with it; save a source that is right")));
        if self.undrawn == self.round && self.round > 0 {
            return never("there is no page of the machine that runs, and so nothing that a camera sees");
        }
        // By steps the same source gives the same pictures, so they wait for its own page, tracks and all.
        let since = if self.steps { self.round } else { self.looks_so_since };
        let Some((round, data)) = self.drawn.as_ref().filter(|(round, _)| (since..=self.round).contains(round)) else {
            // The page of what runs was given up when something else was saved. If that has mistakes there will be none.
            let given_up = self.saved.0 > self.round && self.done.is_some_and(|(round, runs, _)| round == self.saved.0 && !runs);
            return if given_up { never("the machine that runs was not drawn before something else was saved") } else { Scene::Coming };
        };
        if self.brush.as_ref().is_none_or(|(of, _)| of != round) {
            self.brush = Brush::of(&data["scene"]).map(|b| (*round, Arc::new(b)));
        }
        if self.brush.is_some() { Scene::Drawn } else { never("this program does not understand its own scene") }
    }

    /// By steps nothing goes by unseen.
    fn waits_for_a_scene(&mut self) -> bool {
        self.clients.values().any(|c| c.rows.iter().any(|r| r.sees.is_some())) && matches!(self.scene(), Scene::Coming)
    }

    /// The pictures whose time is now.
    fn sees(&mut self) -> Result<(), Diag> {
        let Some(server) = &self.server else { return Ok(()) };
        let is_due = |c: &Client| {
            let arrives = c.on_the_way.iter().any(|p| server.session.has_come(p.due));
            arrives || c.rows.iter().any(|r| r.sees.is_some() && server.session.has_come(r.next))
        };
        if !self.clients.values().any(is_due) {
            return Ok(());
        }
        match self.scene() {
            Scene::Drawn => {}
            Scene::Coming => return Ok(()),
            Scene::Never(why) => {
                for c in self.clients.values_mut() {
                    c.lets_go(|r| r.sees.map(|_| why.message.clone()));
                }
                return Ok(());
            }
        }
        let (Some(server), Some((_, brush))) = (&mut self.server, &self.brush) else { return Ok(()) };
        let now = server.session.now();
        let mut gone = Vec::new();
        for (who, c) in &mut self.clients {
            for r in &mut c.rows {
                let Some(how) = r.sees.filter(|_| server.session.has_come(r.next)) else { continue };
                r.next = r.after(now);
                // By the clock one after the other: what a camera takes while the last one is being drawn is missed.
                if !self.steps && c.on_the_way.iter_mut().any(|p| p.rows == r.number && !p.picture.is_ready()) {
                    continue;
                }
                let (poses, at) = server.poses()?;
                let (poses, at) = (Arc::new(poses), at.to_vec());
                let cameras = server.cameras();
                for (i, name) in r.of.iter().enumerate() {
                    let Some(camera) = cameras.iter().find(|c| c.name == *name) else { continue };
                    let mode = &camera.lens.modes[how.mode];
                    let (eye, hertz, rows, seed) = (Eye::of(camera, &poses[at[camera.link]], mode), mode.hertz, r.number, seed(name, now));
                    let light = Exposing { light: how.light.unwrap_or(camera.light), noise: how.noise, exposure: how.exposure };
                    let (film, brush, poses) = (camera.lens.light, brush.clone(), poses.clone());
                    let draw = move || {
                        let mut pixels = brush.sees(&poses, &eye);
                        if let Some(film) = &film {
                            exposed(&mut pixels, film, &light, hertz, seed);
                        }
                        head([3, 3], rows, i as u16, now, eye.size, pixels)
                    };
                    let picture = if self.steps { Picture::Later(Box::new(draw)) } else { Picture::drawn_beside(draw) };
                    c.on_the_way.push(Taken { due: now + camera.late, rows, picture });
                }
            }
            let mut here: Vec<Taken> = c.on_the_way.extract_if(.., |p| server.session.has_come(p.due) && p.picture.is_ready()).collect();
            here.sort_by(|a, b| a.due.total_cmp(&b.due));
            for p in here {
                // Who has said `stop` meanwhile does not get it.
                if c.rows.iter().all(|r| r.number != p.rows) {
                    continue;
                }
                let Some(bytes) = p.picture.taken() else { continue };
                // By the clock a picture that nobody has fetched in time is worth nothing.
                let mut sent = c.guest.picture(&bytes);
                let (mut taken, mut since) = (c.guest.taken(), Instant::now());
                while self.steps && sent == Sent::Full && since.elapsed() < TAKES {
                    std::thread::sleep(NAP);
                    if c.guest.taken() != taken {
                        (taken, since) = (c.guest.taken(), Instant::now());
                    }
                    sent = c.guest.picture(&bytes);
                }
                // All others wait as well, and by steps none may be left out without a word.
                if self.steps && sent == Sent::Full {
                    c.fetches_none();
                    continue;
                }
                if sent == Sent::Gone {
                    gone.push(*who);
                    break;
                }
            }
        }
        gone.into_iter().for_each(|who| self.leaves(who));
        Ok(())
    }
}

impl Next {
    /// `true`: everything is done that was done to the one before.
    fn goes_on(&mut self, past: &Past) -> Result<bool, Diag> {
        let slice = Instant::now();
        while slice.elapsed() < SLICE {
            let now = self.server.session.now();
            let mut hopeless = past.is_cut();
            if let Some(began) = self.hurries.filter(|began| began.elapsed() > TRIES) {
                self.hurries = None;
                let left = (REDOES - TRIES).as_secs_f64() * now / began.elapsed().as_secs_f64();
                match within_after(self.story.lasts, now, self.due.make_contiguous(), left) {
                    Some(due) => self.due = due.into(),
                    None => hopeless = true,
                }
            }
            if hopeless {
                for deed in past.world() {
                    redo(&mut self.server, &deed, &mut self.left_out)?;
                }
                return Ok(true);
            }
            let Some(due) = self.due.front().copied() else { return Ok(true) };
            if self.server.session.has_come(due) {
                // The last one is the end.
                if let Some(deed) = past.deed(self.deed) {
                    redo(&mut self.server, deed, &mut self.left_out)?;
                }
                self.deed += 1;
                self.due.pop_front();
                continue;
            }
            self.server.session.run_until(due.min(now + 5.0 * STRIDE))?;
            self.heard.add(&self.server.hears()?);
            self.lost += self.heard.shorten();
            if self.due.back().is_some_and(|end| end - now < LAST) {
                self.senses.look(&mut self.server)?;
            }
        }
        Ok(false)
    }
}

fn after(now: f64, every: f64) -> f64 {
    // A sum of seconds may miss a multiple by the last bit of the number.
    ((now / every + 1e-6).floor() + 1.0) * every
}

/// Of the noise of a picture: another one for each camera and each time.
fn seed(camera: &str, at: f64) -> u64 {
    let bytes = camera.bytes().chain(at.to_bits().to_le_bytes());
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// A picture on its way: its place among those that were asked for, its size, and its rows from the top down.
fn picture(number: u16, i: u16, now: f64, f: &Frame) -> Vec<u8> {
    head([2, f.channels], number, i, now, [f.width as usize, f.height as usize], f.bytes().unwrap_or_default())
}

fn head(kind: [u8; 2], number: u16, i: u16, now: f64, size: [usize; 2], pixels: Vec<u8>) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(20 + pixels.len());
    bytes.extend(kind);
    bytes.extend(number.to_le_bytes());
    bytes.extend(u32::from(i).to_le_bytes());
    bytes.extend(now.to_le_bytes());
    size.into_iter().for_each(|n| bytes.extend((n as u16).to_le_bytes()));
    bytes.extend(pixels);
    bytes
}

impl Rows {
    /// The first multiple of `every` behind `now`, whenever they were asked for: so rows of several guests come together.
    fn after(&self, now: f64) -> f64 {
        after(now, self.every)
    }

    /// Finds what was asked for, and names the columns.
    fn bind(&mut self, server: &Server, real: Option<&Cable>) -> Result<Vec<String>, Diag> {
        if let Some(Looks { mode, one_in, light, .. }) = self.sees {
            let all = server.cameras();
            let mut hertz = f64::INFINITY;
            for name in &self.of {
                let Some(camera) = all.iter().find(|c| c.name == *name) else {
                    let names = all.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ");
                    let help = match names.is_empty() {
                        true => "a camera is a device with a part that has a `lens`, on a link of a machine".into(),
                        false => format!("there are {names}"),
                    };
                    return Err(Diag::error("T013", format!("there is no camera `{name}`")).help(help));
                };
                let modes = &camera.lens.modes;
                let Some(m) = modes.get(mode) else {
                    let help = format!("it has {}, counted from 0; `cameras` of the first message has them", modes.len());
                    return Err(wrong(format!("`{name}` has no mode {mode}"), &help));
                };
                if light.is_some() && camera.lens.light.is_none() {
                    let text = format!("nobody knows what light does to `{name}`");
                    return Err(
                        Diag::error("T013", text).help("the `lens` of its part needs a line such as `light 16lxs noise 0.98% gain ..16`")
                    );
                }
                if hertz.is_finite() && m.hertz != hertz {
                    return Err(wrong("cameras that are not as fast as each other", "ask for each of them by a request of its own"));
                }
                hertz = m.hertz;
            }
            self.every = f64::from(one_in) / hertz;
            return Ok(self.of.clone());
        }
        if let Some(screens) = &mut self.screens {
            *screens = self.of.iter().map(|name| Ok((server.display(name)?, None))).collect::<Result<_, Diag>>()?;
            return Ok(self.of.clone());
        }
        (self.curves, self.wide) = (Vec::new(), Vec::new());
        let mut columns = Vec::new();
        for id in &self.of {
            if let Some(name) = id.strip_prefix(REAL) {
                let real =
                    real.ok_or_else(|| wrong(format!("there is no board to say `{name}`"), "`nihilo dev --device PORT` looks at one"))?;
                real.has(name)?;
                self.wide.push(None);
                columns.push(id.clone());
            } else {
                let curve = server.curve(id)?;
                let names = curve.columns(id);
                self.wide.push(Some(names.len()));
                self.curves.push(curve);
                columns.extend(names);
            }
        }
        Ok(columns)
    }
}

impl Client {
    /// Of those rows for which there is a reason.
    fn lets_go(&mut self, mut why: impl FnMut(&mut Rows) -> Option<String>) {
        self.rows.retain_mut(|r| {
            let Some(why) = why(r) else { return true };
            if self.listens {
                self.guest.tell(json!({ "told": "ended", "rows": r.number, "why": why }).to_string());
            }
            false
        });
    }

    /// No more pictures of cameras for somebody who leaves them lying. Who has asked for them is told, listening or not.
    fn fetches_none(&mut self) {
        let why = format!(
            "none of its pictures has been fetched for {} s, and everybody waited: read while you think, and ask again",
            TAKES.as_secs()
        );
        for r in self.rows.extract_if(.., |r| r.sees.is_some()) {
            self.guest.tell(json!({ "told": "ended", "rows": r.number, "why": why }).to_string());
        }
    }

    fn hears(&mut self, heard: &Heard) {
        if let Some(own) = &mut self.heard {
            own.add(heard);
            self.lost += own.shorten();
        }
    }
}

impl Heard {
    /// Lets go of the oldest where there is too much. Returns how many bytes of terminals.
    fn shorten(&mut self) -> usize {
        self.log.drain(..self.log.len().saturating_sub(UNREAD));
        let lost = self.text.values().map(Vec::len).sum::<usize>().saturating_sub(UNFETCHED);
        let mut many = lost;
        // The oldest of the one that has said most.
        while many > 0 {
            let Some(most) = self.text.values_mut().max_by_key(|b| b.len()) else { break };
            let some = many.min(most.len());
            most.drain(..some);
            many -= some;
        }
        lost
    }
}
