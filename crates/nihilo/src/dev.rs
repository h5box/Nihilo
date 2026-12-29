//! `nihilo dev`: a device that runs while it is written. Whatever is saved is checked, built and running again at once, where
//! it was before, and whoever looks on hears of each step.
//!
//! Three threads and those of the guests: one runs what is simulated and answers ([`wire`]), one looks at the files
//! ([`rounds`]), and one builds, until something is saved that makes its work useless.

mod cable;
pub mod load;
mod now;
mod past;
pub mod port;
mod ports;
pub mod record;
mod rounds;
mod socket;
mod wire;

pub(crate) use rounds::root;

use crate::step::Server;
use crate::words::Table;
use nihilo_ir::{Diag, Diags, Fidelity};
use now::How;
use serde_json::{Value, json};
use socket::{Caller, Guest};
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, clap::Args)]
pub struct Dev {
    /// Time goes on when the one who commands has answered, not by the clock: a slow brain gets the same as a fast one
    #[arg(long)]
    steps: bool,
    /// Let other computers in the same network in, if they know the address
    #[arg(long)]
    lan: bool,
    /// Listen on this port, not on one that is free
    #[arg(long, value_name = "PORT", default_value_t = 0, hide_default_value = true)]
    port: u16,
    /// Make no page: for brains alone, and for a small computer
    #[arg(long)]
    bare: bool,
    /// Put the names of the source on the page in the language of this table, too, words.zh.csv
    #[arg(long, value_name = "CSV", conflicts_with = "bare")]
    words: Option<Table>,
    /// Show what the board on this serial port says beside the simulated one, if its firmware uses `firmware/live`: /dev/ttyACM0, COM3. It gets orders only while a person holds the button of the page. Through a network, 192.168.3.112:3333, it gets none
    #[arg(long, value_name = "PORT")]
    device: Option<String>,
    /// Bits a second on that port; USB and a network do not care
    #[arg(long, value_name = "BAUD", default_value_t = 115_200, requires = "device")]
    baud: u32,
    /// First hand the program to the boot loader of the chip on that port, which puts it into the RAM and starts it: for `memory = "ram"` in nihilo.toml. Nothing gets into the flash. It asks for the reset of the board
    #[arg(long, requires = "device")]
    load: bool,
    /// Open the serial cables of the device as ports of this computer, too, as `nihilo sim --live` does: programs that know nothing of the wire reach it at build/live/NAME
    #[arg(long, conflicts_with = "steps")]
    ports: bool,
    /// End after so many seconds by the clock, not when it is interrupted
    #[arg(long = "for", value_name = "SECONDS", value_parser = crate::live::length)]
    seconds: Option<f64>,
    /// Use finer tolerances, and compute every pulse of a converter or a motor's bridge
    #[arg(long, conflicts_with = "fine")]
    exact: bool,
    /// Use the tolerances of `exact`, but the mean of such pulses
    #[arg(long)]
    fine: bool,
}

/// What a browser gets that opens the address, and what it gets as `module`: the page's own simulation, if there is one.
#[derive(Default)]
struct Served {
    html: Vec<u8>,
    module: Vec<u8>,
}

type Page = Arc<Mutex<Arc<Served>>>;

/// What comes in, with the number of who sent it.
enum Event {
    Came(u64, Guest),
    Said(u64, String),
    Left(u64),
    /// The files have been looked at since this one asked for it.
    Looked(u64),
    News(News),
    Real(cable::Said),
}

/// What has become of something that was saved.
enum News {
    Changed {
        /// The first round whose files were all as they are now, or this one.
        like: usize,
        round: usize,
        files: Vec<String>,
        at: Instant,
    },
    Checked {
        round: usize,
        ok: bool,
        diags: Diags,
        /// The same for people, with the lines of the source.
        text: String,
        seconds: f64,
    },
    /// `step` could not be done.
    Failed {
        round: usize,
        step: &'static str,
        diags: Diags,
        text: String,
    },
    Built {
        round: usize,
        server: Box<Server>,
    },
    Drawn {
        round: usize,
        page: Box<crate::page::Page>,
        lacks: Vec<&'static str>,
        seconds: f64,
    },
    /// What a step is doing, for people.
    Doing(String),
}

impl News {
    fn round(&self) -> Option<usize> {
        match self {
            News::Changed { round, .. }
            | News::Checked { round, .. }
            | News::Failed { round, .. }
            | News::Built { round, .. }
            | News::Drawn { round, .. } => Some(*round),
            News::Doing(_) => None,
        }
    }
}

/// Where it says what happens: a line for people, or an object for programs.
struct Terminal<'a> {
    json: bool,
    say: &'a mut dyn FnMut(&str),
}

impl Terminal<'_> {
    fn tell(&mut self, event: &Value, text: &str) {
        if self.json {
            // Whoever reads this may stop early, and the work goes on.
            let _ = std::io::Write::write_all(&mut std::io::stdout(), format!("{event}\n").as_bytes());
        } else if !text.is_empty() {
            (self.say)(text);
        }
    }
}

impl Dev {
    /// Runs until it is interrupted. `say` tells people. If one runs in this directory already it only asks that one what there is to
    /// say, and `false` means that what was saved last does not run.
    pub fn serve(&self, dir: PathBuf, json: bool, say: &mut dyn FnMut(&str)) -> Result<bool, Diags> {
        let root = rounds::root(&dir)?;
        let folder = root.join("build/dev");
        let Some(_alone) = alone(&folder)? else { return Ok(self.asks(&folder, json)?) };
        if let Some(port) = self.device.as_deref().filter(|_| self.load) {
            load::by_cable(&dir, port, say)?;
        }
        let fidelity = match (self.exact, self.fine) {
            (true, _) => Fidelity::Exact,
            (_, true) => Fidelity::Fine,
            _ => Fidelity::Fast,
        };
        let ((events, come), (looks, asked)) = (channel(), channel());
        let page: Page =
            Arc::new(Mutex::new(Arc::new(Served { html: if self.bare { NO_PAGE } else { WAITING }.into(), ..Served::default() })));
        let door = socket::Door::open(self.lan, self.port, page.clone(), events.clone()).map_err(Diags::from)?;
        let over = Arc::new(AtomicBool::new(false));
        let real = self.device.as_ref().map(|port| cable::Cable::plugged(port, self.baud, root.join("build/dev/real"), events.clone()));
        let work =
            rounds::Rounds { dir, root: root.clone(), fidelity, draws: !self.bare, words: self.words.clone(), events, over: over.clone() };
        let watching = std::thread::spawn(move || work.run(&asked));
        let how = How {
            steps: self.steps,
            lan: self.lan,
            exact: self.exact,
            fine: self.fine,
            bare: self.bare,
            words: self.words.is_some(),
            port: door.port(),
            ports: self.ports,
            device: self.device.clone(),
        };
        let options = wire::Options {
            how,
            seconds: self.seconds,
            looks,
            real,
            hand: door.hand().into(),
            ports: self.ports.then(|| ports::Ports::new(ports::folder(&root))),
        };
        let done = wire::serve(&door, page, &come, options, &folder, Terminal { json, say });
        over.store(true, Ordering::Relaxed);
        // It ends what it has begun.
        drop(come);
        let _ = watching.join();
        Ok(done.map(|()| true)?)
    }

    /// What the one that runs here has to say, on standard output, and whether what was saved last runs.
    fn asks(&self, folder: &Path, json: bool) -> Result<bool, Diag> {
        let silent = |text: &str| {
            let text = format!("`nihilo dev` runs in this directory already, and {text}");
            Diag::error("T018", text).help("end that one, and begin anew")
        };
        let begun = Instant::now();
        // One that has only just begun has not written down yet where it is.
        let mut wire = loop {
            let at = std::fs::read_to_string(folder.join("wire")).unwrap_or_default();
            if let Ok(wire) = Caller::to(&at) {
                break wire;
            }
            if begun.elapsed() > BEGINS {
                return Err(silent("does not answer"));
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let gone = || silent("ended before it had answered");
        wire.says(r#"{"do":"now","id":"now"}"#).map_err(|_| gone())?;
        let mut now: Value = loop {
            let said: Value = serde_json::from_str(&wire.hears().ok_or_else(gone)?).map_err(|_| gone())?;
            if said["id"] == "now" {
                break said;
            }
        };
        now.as_object_mut().and_then(|all| all.remove("id"));
        let how: How = serde_json::from_value(now["how"].clone()).map_err(|_| silent("is another version"))?;
        let given = [
            ("--steps", self.steps && !how.steps),
            ("--lan", self.lan && !how.lan),
            ("--exact", self.exact && !how.exact),
            ("--fine", self.fine && !how.fine),
            ("--bare", self.bare && !how.bare),
            ("--words", self.words.is_some() && !how.words),
            ("--port", self.port != 0 && self.port != how.port),
            ("--ports", self.ports && !how.ports),
            ("--device", self.device.is_some() && self.device != how.device),
            ("--for", self.seconds.is_some()),
        ];
        let other: Vec<&str> = given.into_iter().filter(|(_, other)| *other).map(|(name, _)| name).collect();
        let text = if json {
            now["not_heeded"] = json!(other);
            format!("{now}\n")
        } else {
            now::told(&now, &other)
        };
        // Whoever reads this may stop early.
        let _ = std::io::Write::write_all(&mut std::io::stdout(), text.as_bytes());
        Ok(now["ok"] == true)
    }
}

/// A file that nobody else has as long as this one runs, however it ends. Nothing: somebody has it.
fn alone(folder: &Path) -> Result<Option<File>, Diag> {
    let at = folder.join("lock");
    let cannot = |e: std::io::Error| Diag::error("T001", format!("cannot write {}: {e}", at.display()));
    std::fs::create_dir_all(folder).map_err(cannot)?;
    let file = File::options().create(true).truncate(false).write(true).open(&at).map_err(cannot)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        // Some file systems have no locks. Whoever answers there is there.
        Err(TryLockError::Error(_)) => {
            let there = std::fs::read_to_string(folder.join("wire")).is_ok_and(|at| Caller::to(&at).is_ok());
            Ok((!there).then_some(file))
        }
    }
}

/// So long somebody who has only just begun may take until one can ask.
const BEGINS: Duration = Duration::from_secs(10);

/// What a browser gets that opens the address of a run without a page.
const NO_PAGE: &str = "<!DOCTYPE html><meta charset=\"utf-8\"><title>nihilo</title><p>`nihilo dev --bare` has no page: programs \
                       come to this address with <code>wire</code> behind it. 这里没有页面，只有给程序用的线。</p>";

/// And before there is one. It hears how far things are.
const WAITING: &str = include_str!("dev/waiting.html");
