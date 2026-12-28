//! `nihilo sim --live`: the device keeps pace with the clock on the wall, and every serial cable
//! that ends at a computer ends at a pseudo terminal of this one, which programs of others open like
//! the port of a USB adapter. One more takes what a scenario would do. Windows has none, so there it ends at a port of TCP.

use nihilo_ir::machine::MachineScenario;
use nihilo_ir::*;
use nihilo_lab::Watch;
use nihilo_native::{Image, RunOptions, Session, SessionOptions, Stand};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

#[path = "live/control.rs"]
mod control;
#[cfg(unix)]
#[path = "live/terminal.rs"]
mod end;
#[cfg(windows)]
#[path = "live/tcp.rs"]
mod end;
use control::Control;
pub use control::Runs;
use end::End;

/// The device is never further behind without an answer to what has been typed, s. Also how much
/// is typed ahead into a terminal.
const STRIDE: f64 = 2e-3;
/// Without anything to do yet.
const NAP: Duration = Duration::from_micros(300);
/// Seconds that it tries to catch up. What it is further behind is lost.
const PATIENCE: f64 = 0.1;
/// Seconds between two looks at how well it keeps pace.
const LOOK: f64 = 5.0;
/// And between two looks at the rates that others have set.
const ASK: f64 = 0.2;
/// Below this share of the pace of the clock somebody should know.
const SLOW: f64 = 0.98;
/// Of a terminal that has no rate, such as a USB port: bytes per second.
const USB: f64 = 1e6;
/// The terminal at which one does to the device what a scenario does.
const CONTROL: &str = "control";
/// Seconds, 46 days: how long a session can be.
const LONGEST: f64 = 4e6;
/// Whoever has said `quit` can read the answer for so long: with this process its terminal is gone, and all that is in it.
const FAREWELL: Duration = Duration::from_millis(200);

/// How long a session is to last, as it is typed.
pub fn length(text: &str) -> Result<f64, String> {
    let seconds = text.parse().ok().filter(|s| *s > 0.0 && *s <= LONGEST);
    seconds.ok_or_else(|| format!("it takes seconds, more than 0 and at most {LONGEST}"))
}

/// How it went.
pub struct Lived {
    /// Of the device, and by the clock.
    pub seconds: f64,
    pub on_the_wall: f64,
    /// Where each terminal was: its path in the device, and that of this computer.
    pub ports: Vec<(String, PathBuf)>,
    /// And that at which the device is told what happens to it.
    pub control: PathBuf,
}

impl Lived {
    pub fn pace(&self) -> f64 {
        self.seconds / self.on_the_wall.max(1e-9)
    }
}

/// One end of a cable.
pub struct Port {
    pub part: PartId,
    /// Of the part in the device.
    path: String,
    end: End,
    /// Its name that is the same the next time.
    at: PathBuf,
    /// Bytes per second on the wire, and since when it is idle.
    rate: f64,
    free: f64,
    /// Bits per second as others have set them, where they can.
    baud: Option<u32>,
    own_baud: Option<u32>,
}

impl Port {
    /// `folder` gets a link to it.
    pub fn open(d: &Design, part: PartId, folder: &Path) -> Result<Port, Diag> {
        let own_baud = baud(d, part);
        let end = End::open(own_baud)?;
        let at = link(folder, &d.parts[part].path, &end)?;
        Ok(Port {
            part,
            path: d.parts[part].path.clone(),
            baud: end.baud(),
            end,
            at,
            rate: own_baud.map_or(USB, |b| f64::from(b) / 10.0),
            free: 0.0,
            own_baud,
        })
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn place(&self) -> String {
        self.at.display().to_string()
    }

    /// Whether that part of another device can be at the end of the same cable.
    pub fn fits(&self, d: &Design, part: PartId) -> bool {
        d.parts[part].path == self.path && baud(d, part) == self.own_baud
    }

    /// It is at the end of it now. What was on its way got lost.
    pub fn joins(&mut self, part: PartId) -> Result<(), Diag> {
        self.part = part;
        self.begins_anew();
        let mut lost = [0; 4096];
        while self.end.read(&mut lost)? > 0 {}
        Ok(())
    }

    /// No byte is on the wire.
    pub fn begins_anew(&mut self) {
        self.free = 0.0;
    }

    pub fn hears(&mut self, bytes: &[u8]) -> Result<(), Diag> {
        self.end.write(bytes)
    }

    /// Its name is gone. If that cannot be, another one will replace it.
    pub fn leaves(&self) {
        let _ = std::fs::remove_file(&self.at);
    }

    /// What others have written, as much of it as the wire takes until `now` and a little more;
    /// the rest waits in the port, and so does whoever writes too much.
    pub fn typed(&mut self, now: f64) -> Result<Vec<u8>, Diag> {
        self.free = self.free.max(now);
        let room = ((now + 2.0 * STRIDE - self.free) * self.rate).ceil().clamp(0.0, 4096.0) as usize;
        let mut bytes = vec![0; room];
        let count = if room == 0 { 0 } else { self.end.read(&mut bytes)? };
        bytes.truncate(count);
        self.free += count as f64 / self.rate;
        Ok(bytes)
    }

    /// Somebody has set another rate than the one that the source gives the terminal.
    pub fn complaint(&mut self) -> Option<String> {
        let baud = self.end.baud();
        let own = self.own_baud?;
        if std::mem::replace(&mut self.baud, baud) == baud || baud == Some(own) {
            return None;
        }
        let baud = baud?;
        Some(format!("a program has set {} to {baud} baud, but `{}` runs at {own}, as the source has it", self.end.name(), self.path))
    }
}

fn baud(d: &Design, part: PartId) -> Option<u32> {
    d.parts[part].params.get("baud").map(|q| q.value.round() as u32)
}

/// A name that is the same the next time: `build/live/term` for the terminal `term`, and `build/live/hub/term`
/// for that of the unit `hub`.
fn link(folder: &Path, name: &str, end: &End) -> Result<PathBuf, Diag> {
    let at = folder.join(name);
    let cannot = |e: std::io::Error| Diag::error("T001", format!("cannot write {}: {e}", at.display()));
    std::fs::create_dir_all(at.parent().unwrap_or(folder)).map_err(cannot)?;
    match std::fs::remove_file(&at) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(cannot(e)),
        _ => end.leave(&at).map_err(cannot)?,
    }
    Ok(at)
}

/// A device whose clock has begun to run. The steps of `sc` happen, but nothing is expected.
pub fn device(image: &Image, d: &Design, sc: Option<&Scenario>, fidelity: Fidelity) -> Result<Session, Diag> {
    let still = Scenario {
        name: "live".into(),
        duration: LONGEST,
        ambient_c: 25.0,
        nodes: 1,
        chain: None,
        judge: false,
        seldom: None,
        air: Vec::new(),
        steps: Vec::new(),
        cuts: Vec::new(),
        expects: Vec::new(),
        origin: None,
    };
    let sc = Scenario { duration: LONGEST, expects: Vec::new(), ..sc.unwrap_or(&still).clone() };
    if sc.nodes > 1 {
        let text = format!("`{}` has {} devices, and only one can run live", sc.name, sc.nodes);
        return Err(Diag::error("T002", text).at_opt(sc.origin.as_ref()).help("choose a scenario with one device, or none"));
    }
    let mut s = Session::start(image, d, &SessionOptions { fidelity, nodes: 1, chain: None })?;
    s.begin(d, &sc, &RunOptions::default())?;
    Ok(s)
}

/// The same for a machine.
pub fn machine(stand: &Stand, sc: Option<&MachineScenario>, fidelity: Fidelity) -> Result<Session, Diag> {
    let still = MachineScenario {
        name: "live".into(),
        duration: LONGEST,
        ambient_c: 25.0,
        pose: BTreeMap::new(),
        steps: Vec::new(),
        expects: Vec::new(),
        origin: None,
    };
    let sc = MachineScenario { duration: LONGEST, expects: Vec::new(), ..sc.unwrap_or(&still).clone() };
    let mut s = stand.start(fidelity)?;
    s.begin_moving(&stand.whole.design, &stand.whole.scenario(&sc)?, &RunOptions::default(), &stand.moves(&sc))?;
    Ok(s)
}

/// Runs until it is cancelled, or for so many seconds by the clock. `folder` gets a link to each pseudo
/// terminal. `look` is called now and then, to take what the session has written down.
pub fn live(
    s: &mut Session,
    d: &Design,
    runs: Runs,
    seconds: Option<f64>,
    folder: &Path,
    look: &mut dyn FnMut(&mut Session) -> Result<(), Diag>,
    w: &mut Watch,
) -> Result<Lived, Diag> {
    let mut ports = s.terminals().into_iter().map(|p| Port::open(d, p, folder)).collect::<Result<Vec<_>, _>>()?;
    let mut lived = Lived { seconds: 0.0, on_the_wall: 0.0, ports: Vec::new(), control: PathBuf::new() };
    for p in &ports {
        w.say(format!("`{}` is {}, also {}", p.path, p.end.name(), p.at.display()));
        lived.ports.push((p.path.clone(), p.at.clone()));
    }
    if ports.is_empty() {
        w.say("there is no serial cable to a computer; notes come here");
    }

    // The name belongs to a terminal of the device if it has one that is called so.
    let name = if ports.iter().any(|p| p.path == CONTROL) { "nihilo-control" } else { CONTROL };
    let end = End::open(None)?;
    let at = link(folder, name, &end)?;
    w.say(format!("{} takes `set PART.STIMULUS VALUE` and `help`, {} is the same", at.display(), end.name()));
    lived.control = at.clone();
    let mut control = Control::new(end, at, runs);

    let begun = Instant::now();
    // Wall time that has been given up, and at the last look: the device's time and the clock's.
    let (mut lost, mut looked, mut slow) = (0.0, (0.0, 0.0), false);
    let mut asked = 0.0;
    let until = seconds.unwrap_or(f64::INFINITY);
    loop {
        let wall = begun.elapsed().as_secs_f64();
        (lived.seconds, lived.on_the_wall) = (s.now(), wall);
        if control.over || w.cancel.load(Ordering::Relaxed) || wall >= until || s.now() + STRIDE >= LONGEST {
            break;
        }
        let due = wall - lost;
        if due <= s.now() {
            std::thread::sleep(NAP);
            continue;
        }
        lost += (due - s.now() - PATIENCE).max(0.0);
        for p in &mut ports {
            let bytes = p.typed(s.now())?;
            if !bytes.is_empty() {
                s.send(None, p.part, &bytes)?;
            }
        }
        control.act(s)?;
        control.serve(s)?.iter().for_each(|text| w.say(text));
        s.run_until(due.min(s.now() + STRIDE).min(control.next()))?;
        for heard in s.hear()? {
            for l in heard.log {
                let sign = if l.fault { "FAULT " } else { "" };
                w.say(format!("{:.6} s  {sign}{}: {}", l.at, l.part, l.text));
            }
            for (part, bytes) in heard.text {
                match ports.iter_mut().find(|p| p.part == part) {
                    Some(p) => p.hears(&bytes)?,
                    None => control.hears(part, &bytes)?.iter().for_each(|text| w.say(text)),
                }
            }
        }
        if wall - looked.1 >= LOOK {
            let pace = (s.now() - looked.0) / (wall - looked.1);
            if pace < SLOW {
                w.say(format!("the device runs at {pace:.2} times the pace of the clock; this computer is not faster"));
            } else if slow {
                w.say("the device keeps pace with the clock again");
            }
            slow = pace < SLOW;
            looked = (s.now(), wall);
        }
        if wall - asked >= ASK {
            asked = wall;
            look(s)?;
            ports.iter_mut().filter_map(Port::complaint).for_each(|text| w.say(&text));
        }
    }
    if control.over {
        std::thread::sleep(FAREWELL);
    }
    Ok(lived)
}
