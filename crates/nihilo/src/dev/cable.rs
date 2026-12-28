//! A board on a serial port of this computer. A thread of its own reads what it says, and opens the port again when it is back. It sends only the question who is
//! there: nothing here moves a board.

use super::port::{Board, Channel, News};
use super::{Event, wire::wrong};
use nihilo_ir::Diag;
use serde_json::{Value, json};
use serial2::SerialPort;
use std::io::{Error, ErrorKind, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// So long it waits for a byte before it looks at the clock.
const WAITS: Duration = Duration::from_millis(20);
/// Between two tries to open it, and between two looks whether it is over.
const TRIES: Duration = Duration::from_secs(1);
const LOOKS: Duration = Duration::from_millis(50);
/// Before the name of a number that the board says, where simulated ones have the same.
pub const REAL: &str = "real ";
/// Bytes of its text that are kept for who asks.
const TEXT: usize = 4 << 10;

/// What has become of the port.
pub enum Said {
    Open,
    Closed(Diag),
    News(Vec<News>),
}

pub struct Cable {
    port: String,
    /// The sums of the programs that the source makes.
    programs: Arc<Mutex<Vec<u32>>>,
    over: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    pub now: Now,
}

/// What is known of the board.
#[derive(Default)]
pub struct Now {
    is: Is,
    channels: Vec<Channel>,
    program: Option<u32>,
    right: bool,
    row: Option<Row>,
    text: Vec<u8>,
    /// A row has come that nobody has been told of.
    untold: bool,
}

struct Row {
    seconds: f64,
    values: Vec<f64>,
    came: Instant,
}

#[derive(Default)]
enum Is {
    /// The port has not been tried yet.
    #[default]
    Begun,
    Closed(Box<Diag>),
    /// It is open, and nobody has said who is there.
    Silent,
    Stranger(u8),
    Here,
}

/// Why a port cannot be used, and what to do. `all`: the ports that are there.
fn closed(port: &str, e: &Error, all: &[String]) -> Diag {
    let help = match e.kind() {
        ErrorKind::NotFound if all.is_empty() => {
            "there is no serial port on this computer: plug the cable in; it is tried again each second".into()
        }
        ErrorKind::NotFound => format!("there are {}; it is tried again each second", all.join(", ")),
        ErrorKind::PermissionDenied if cfg!(windows) => "another program has it: end that one, such as a serial monitor".into(),
        ErrorKind::PermissionDenied if cfg!(target_os = "linux") => {
            "whoever may use serial ports is in a group of its own, `dialout` or `uucp`: `sudo usermod -aG dialout $USER`, and log in anew"
                .into()
        }
        ErrorKind::ResourceBusy => "another program has it: end that one, such as a serial monitor".into(),
        _ => "it is tried again each second".to_string(),
    };
    Diag::error("T020", format!("the port {port} cannot be used: {e}")).help(help)
}

fn there() -> Vec<String> {
    let all = SerialPort::available_ports().unwrap_or_default();
    let mut all: Vec<String> = all.iter().map(|p| p.display().to_string()).collect();
    all.sort();
    all
}

impl Cable {
    pub fn plugged(port: &str, baud: u32, events: Sender<Event>) -> Cable {
        let (programs, over) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)));
        let holds = Holds { port: port.into(), baud, programs: programs.clone(), over: over.clone(), events };
        let thread = Some(std::thread::spawn(move || holds.runs()));
        Cable { port: port.into(), programs, over, thread, now: Now::default() }
    }

    /// The source makes these now.
    pub fn expects(&self, programs: Vec<u32>) {
        *self.programs.lock().expect("nobody panics with it") = programs;
    }

    /// What to tell of it: for programs, and for people. Rows are no news.
    pub fn hears(&mut self, said: Said) -> Vec<(Value, String)> {
        let port = self.port.clone();
        let mut out = Vec::new();
        let told = |now: &Now, text: String| (now.told(&port), format!("the board on {port}: {text}"));
        let now = &mut self.now;
        match said {
            Said::Open => {
                *now = Now { is: Is::Silent, ..Now::default() };
                out.push(told(now, "the port is open, and nobody has said yet who is there".into()));
            }
            Said::Closed(d) => {
                let text = format!("{}; {}", d.message, d.help.as_deref().unwrap_or_default());
                *now = Now { is: Is::Closed(Box::new(d)), ..Now::default() };
                out.push(told(now, text));
            }
            Said::News(all) => {
                for n in all {
                    match n {
                        News::Here { channels, program, right } => {
                            now.row = now.row.take().filter(|_| now.channels == channels);
                            (now.is, now.channels, now.program, now.right) = (Is::Here, channels, Some(program), right);
                            out.push(told(now, now.who()));
                        }
                        News::Stranger(version) => {
                            *now = Now { is: Is::Stranger(version), ..Now::default() };
                            out.push(told(now, now.who()));
                        }
                        News::Row { seconds, values } => {
                            now.row = Some(Row { seconds, values, came: Instant::now() });
                            now.untold = true;
                        }
                        News::Text(bytes) => {
                            now.text.extend(&bytes);
                            let old = now.text.len().saturating_sub(TEXT);
                            now.text.drain(..old);
                            out.push((json!({ "told": "real-heard", "heard": hex(&bytes) }), String::new()));
                        }
                        News::Restarted => {
                            now.row = None;
                            out.push(told(now, "it has begun anew".into()));
                        }
                        News::Gone => {
                            *now = Now { is: Is::Silent, ..Now::default() };
                            out.push(told(now, "it says nothing any more".into()));
                        }
                        // Nobody has ordered anything.
                        News::Order { .. } => {}
                    }
                }
            }
        }
        out
    }

    /// Its last numbers, if they are new.
    pub fn says(&mut self) -> Option<Value> {
        let row = self.now.row.as_ref().filter(|_| std::mem::take(&mut self.now.untold))?;
        Some(json!({ "told": "real-says", "seconds": row.seconds, "values": row.values }))
    }

    /// Whether it says such a number, as far as that is known.
    pub fn has(&self, name: &str) -> Result<(), Diag> {
        let all = &self.now.channels;
        if !matches!(self.now.is, Is::Here) || all.iter().any(|c| c.name == name) {
            return Ok(());
        }
        let names: Vec<_> = all.iter().map(|c| format!("`{REAL}{}`", c.name)).collect();
        Err(wrong(format!("the board does not say `{name}`"), &format!("it says {}", names.join(", "))))
    }

    pub fn told(&self) -> Value {
        self.now.told(&self.port)
    }

    /// The end of what people are to read.
    pub fn text(&self) -> &[u8] {
        &self.now.text
    }

    /// Nothing sends to it any more.
    pub fn ends(&mut self) {
        self.over.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Now {
    pub fn program(&self) -> Option<u32> {
        self.program.filter(|_| self.right)
    }

    /// No number: nobody says it.
    pub fn value(&self, name: &str) -> f64 {
        let at = self.channels.iter().position(|c| c.name == name);
        at.and_then(|i| self.row.as_ref()?.values.get(i).copied()).unwrap_or(f64::NAN)
    }

    fn who(&self) -> String {
        match &self.is {
            Is::Begun => "the port is not open yet".into(),
            Is::Closed(d) => d.message.clone(),
            Is::Silent => "the port is open, and nobody says who is there".into(),
            Is::Stranger(version) => format!("it speaks version {version} of `firmware/live`, and this program speaks another one"),
            Is::Here if self.right => "it runs the program of this source".into(),
            Is::Here => "it runs another program than this source makes; its numbers are shown all the same".into(),
        }
    }

    fn told(&self, port: &str) -> Value {
        let is = match &self.is {
            Is::Begun | Is::Closed(_) => "closed",
            Is::Silent => "silent",
            Is::Stranger(_) => "stranger",
            Is::Here => "here",
        };
        json!({
            "told": "real",
            "port": port,
            "is": is,
            "text": self.who(),
            "right": self.right,
            "error": if let Is::Closed(d) = &self.is { json!([d]) } else { Value::Null },
            "channels": self.channels.iter().map(|c| json!({ "name": c.name, "unit": c.unit })).collect::<Vec<_>>(),
            "seconds": self.row.as_ref().map(|r| r.seconds),
            "values": self.row.as_ref().map(|r| &r.values),
            "age": self.row.as_ref().map(|r| r.came.elapsed().as_secs_f64()),
        })
    }
}

/// What the thread has.
struct Holds {
    port: String,
    baud: u32,
    programs: Arc<Mutex<Vec<u32>>>,
    over: Arc<AtomicBool>,
    events: Sender<Event>,
}

impl Holds {
    fn is_over(&self) -> bool {
        self.over.load(Ordering::Relaxed)
    }

    fn tells(&self, said: Said) {
        // Nobody listens any more: it is over, and that is seen in `is_over`.
        let _ = self.events.send(Event::Real(said));
    }

    fn runs(self) {
        let mut said = String::new();
        while !self.is_over() {
            let e = match self.opens() {
                Ok(port) => {
                    said.clear();
                    self.tells(Said::Open);
                    self.listens(&port)
                }
                Err(e) => e,
            };
            if self.is_over() {
                return;
            }
            let d = closed(&self.port, &e, &there());
            // The same once.
            let text = format!("{} {:?}", d.message, d.help);
            if text != said {
                self.tells(Said::Closed(d));
                said = text;
            }
            let since = Instant::now();
            while since.elapsed() < TRIES && !self.is_over() {
                std::thread::sleep(LOOKS);
            }
        }
    }

    fn opens(&self) -> Result<SerialPort, Error> {
        let mut port = SerialPort::open(Path::new(&self.port), self.baud)?;
        port.set_read_timeout(WAITS)?;
        // Four bytes, but some ports take nothing at all.
        port.set_write_timeout(WAITS)?;
        Ok(port)
    }

    /// Until it breaks, and why it did; or until it is over.
    fn listens(&self, port: &SerialPort) -> Error {
        let begun = Instant::now();
        let mut board = Board::new(Vec::new());
        let mut bytes = [0; 4096];
        while !self.is_over() {
            let programs = self.programs.lock().expect("nobody panics with it").clone();
            board.expects(programs);
            let read = port.read(&mut bytes);
            let now = begun.elapsed().as_secs_f64();
            match read {
                Ok(0) => return Error::new(ErrorKind::BrokenPipe, "the cable is unplugged"),
                Ok(n) => board.hears(now, &bytes[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(e) => return e,
            }
            board.passes(now);
            let says = board.says();
            if !says.is_empty()
                && let Err(e) = (&mut &*port).write_all(&says)
                // It is asked again.
                && !matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock)
            {
                return e;
            }
            let news = board.news();
            if !news.is_empty() {
                self.tells(Said::News(news));
            }
        }
        ErrorKind::Interrupted.into()
    }
}
