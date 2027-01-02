//! A board on a serial port of this computer, or at an address in a network. A thread of its own reads what it says, and opens the port again when it is back. Unless a person holds the button it
//! sends only the question who is there.

use super::port::{Board, Button, Channel, News, STOPPED, Takes, far, look_only, refused, unanswered, untaken};
use super::record::{Record, What, hex};
use super::{Event, wire::wrong};
use nihilo_ir::Diag;
use serde_json::{Value, json};
use serial2::SerialPort;
use std::collections::BTreeMap;
use std::io::{Error, ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// So long it waits for a byte before it looks at the clock.
const WAITS: Duration = Duration::from_millis(20);
/// Between two tries to open it, and between two looks whether it is over.
const TRIES: Duration = Duration::from_secs(1);
const LOOKS: Duration = Duration::from_millis(50);
/// Whoever holds the button says so ten times a second. After so long without a sign it counts as let go, also if this program itself is what hangs.
pub const GRIP: Duration = Duration::from_millis(250);
/// Through a network: after so long without a word the connection is opened anew, once the board has spoken, and before. What is broken on the way nobody is told
/// of.
const SILENT: Duration = Duration::from_secs(5);
const NEVER_SPOKE: Duration = Duration::from_secs(30);
/// How long the end of this program waits for that of the thread. The name of a board may take longer to be looked up.
const ENDS: Duration = Duration::from_secs(2);
/// Before the name of a number that the board says, where simulated ones have the same.
pub const REAL: &str = "real ";
/// Bytes of its text that are kept for who asks.
const TEXT: usize = 4 << 10;

/// What has become of the port.
pub enum Said {
    Open,
    Closed(Diag),
    News(Vec<News>),
    /// Somebody has pressed the button or let go of it, or the board has answered that.
    Button(Button),
    /// What it says goes into this file, or not any more.
    Kept(Result<PathBuf, Diag>),
    /// What has become of an order, by the number that [`Cable::orders`] gave it. Without an answer of the board nobody knows.
    Order(u64, Result<Option<bool>, Diag>),
}

/// The number of an order at the board, the one that [`Cable::orders`] gave it, and its bytes.
type Unanswered = (u8, u64, Vec<u8>, Option<BTreeMap<String, f64>>);

/// The button: how often it has been pressed, and the last sign that it still is.
#[derive(Clone, Copy, Default)]
struct Grip {
    press: u64,
    at: Option<Instant>,
    /// The last press that counts no more, though nobody has let go.
    spent: u64,
}

impl Grip {
    fn is_fresh(&self) -> bool {
        self.at.is_some_and(|at| at.elapsed() < GRIP)
    }
}

pub struct Cable {
    port: String,
    /// The sums of the programs that the source makes.
    programs: Arc<Mutex<Vec<u32>>>,
    over: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    grip: Arc<Mutex<Grip>>,
    orders: Sender<(u64, Order)>,
    given: u64,
    pub now: Now,
}

/// What somebody orders: in words of its program, or numbers by their names.
pub enum Order {
    Words(Vec<u8>),
    Numbers(BTreeMap<String, f64>),
}

/// What is known of the board.
#[derive(Default)]
pub struct Now {
    is: Is,
    channels: Vec<Channel>,
    program: Option<u32>,
    right: bool,
    look_only: bool,
    texts: bool,
    takes: Vec<Takes>,
    row: Option<Row>,
    text: Vec<u8>,
    /// The file for all that, beginning at the project.
    kept: Option<String>,
    /// A row has come that nobody has been told of.
    untold: bool,
    button: Button,
    /// The board has stopped by itself, and nobody has pressed the button since.
    stopped: bool,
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

/// Host and port of `192.168.3.112:3333`. No serial port is called so: a path has a slash.
fn address(port: &str) -> Option<(&str, u16)> {
    let (host, number) = port.strip_prefix("socket://").unwrap_or(port).rsplit_once(':')?;
    let host = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(host);
    let number = number.parse().ok().filter(|n| *n > 0)?;
    (!host.is_empty() && !host.contains(['/', '\\'])).then_some((host, number))
}

/// The way to the board.
enum Way {
    Serial(SerialPort),
    Net(TcpStream),
}

impl Way {
    fn read(&self, to: &mut [u8]) -> Result<usize, Error> {
        match self {
            Way::Serial(port) => port.read(to),
            Way::Net(stream) => (&mut &*stream).read(to),
        }
    }

    fn write_all(&self, bytes: &[u8]) -> Result<(), Error> {
        match self {
            Way::Serial(port) => (&mut &*port).write_all(bytes),
            Way::Net(stream) => (&mut &*stream).write_all(bytes),
        }
    }

    fn is_net(&self) -> bool {
        matches!(self, Way::Net(_))
    }

    fn ended(&self) -> Error {
        match self {
            Way::Serial(_) => Error::new(ErrorKind::BrokenPipe, "the cable is unplugged"),
            Way::Net(_) => Error::new(ErrorKind::BrokenPipe, "the other end has closed the connection"),
        }
    }
}

/// Why nobody is reached at an address, and what to do.
fn unreached(port: &str, e: &Error) -> Diag {
    let help = match e.kind() {
        ErrorKind::ConnectionRefused | ErrorKind::BrokenPipe | ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted => {
            "its program waits at another port, or another computer looks at it: one at a time"
        }
        _ => "look whether the board is switched on and in the same network, and whether this is its address",
    };
    Diag::error("T020", format!("nobody can be reached at {port}: {e}")).help(format!("{help}; it is tried again each second"))
}

/// The same for who tries it only once.
pub fn shut(port: &str, e: &Error) -> Diag {
    let mut d = closed(port, e, &there());
    let help = d.help.take().unwrap_or_default();
    let help = help.strip_suffix(AGAIN).unwrap_or(&help).trim_end_matches("; ").to_string();
    if help.is_empty() { d } else { d.help(help) }
}

const AGAIN: &str = "it is tried again each second";

/// Why a port cannot be used, and what to do. `all`: the ports that are there.
fn closed(port: &str, e: &Error, all: &[String]) -> Diag {
    let help = match e.kind() {
        ErrorKind::NotFound if all.is_empty() => {
            format!("there is no serial port on this computer: plug the cable in; {AGAIN}")
        }
        ErrorKind::NotFound => format!("there are {}; {AGAIN}", all.join(", ")),
        ErrorKind::PermissionDenied if cfg!(windows) => "another program has it: end that one, such as a serial monitor".into(),
        ErrorKind::PermissionDenied if cfg!(target_os = "linux") => {
            "whoever may use serial ports is in a group of its own, `dialout` or `uucp`: `sudo usermod -aG dialout $USER`, and log in anew"
                .into()
        }
        ErrorKind::ResourceBusy => "another program has it: end that one, such as a serial monitor".into(),
        _ => AGAIN.to_string(),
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
    /// `keeps`: the directory for the records.
    pub fn plugged(port: &str, baud: u32, keeps: PathBuf, events: Sender<Event>) -> Cable {
        let (programs, over) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)));
        let grip = Arc::new(Mutex::new(Grip::default()));
        let (orders, ordered) = channel();
        let holds =
            Holds { port: port.into(), baud, programs: programs.clone(), over: over.clone(), events, grip: grip.clone(), ordered, keeps };
        let thread = Some(std::thread::spawn(move || holds.runs()));
        Cable { port: port.into(), programs, over, thread, grip, orders, given: 0, now: Now::default() }
    }

    /// The source makes these now.
    pub fn expects(&self, programs: Vec<u32>) {
        *self.programs.lock().expect("nobody panics with it") = programs;
    }

    /// Somebody holds the button since they have pressed it for the `press`th time, and the last sign of that came `at`. To be said again and again.
    pub fn holds(&self, press: u64, at: Instant) {
        let mut grip = self.grip.lock().expect("nobody panics with it");
        (grip.press, grip.at) = (press, Some(at));
    }

    /// A sign of this press came too late, or the board has begun anew since.
    pub fn is_spent(&self, press: u64) -> bool {
        press <= self.grip.lock().expect("nobody panics with it").spent
    }

    pub fn lets_go(&self) {
        self.grip.lock().expect("nobody panics with it").at = None;
    }

    /// Why nobody may order anything now, whether somebody holds the button or not.
    pub fn may_be_ordered(&self) -> Result<(), Diag> {
        if address(&self.port).is_some() {
            return Err(far());
        }
        match (&self.now.is, self.now.right) {
            (Is::Here, true) if self.now.look_only => Err(look_only()),
            (Is::Here, true) => Ok(()),
            (Is::Here, false) => {
                Err(refused("it runs another program than this source makes", "flash this one: `nihilo firmware` says how"))
            }
            _ => Err(refused("none is there that says who it is", "look at its cable and its supply")),
        }
    }

    /// An order on its way; [`Said::Order`] tells what has become of it.
    pub fn orders(&mut self, order: Order) -> u64 {
        self.given += 1;
        // If the thread is gone it is over.
        let _ = self.orders.send((self.given, order));
        self.given
    }

    /// What to tell of it: for programs, and for people. Rows are no news.
    pub fn hears(&mut self, said: Said) -> Vec<(Value, String)> {
        let port = self.port.clone();
        let mut out = Vec::new();
        let told = |now: &Now, text: String| (now.told(&port), format!("the board on {port}: {text}"));
        let way = if address(&port).is_some() { "the connection" } else { "the port" };
        let now = &mut self.now;
        match said {
            Said::Open => {
                now.begins_anew(Is::Silent);
                out.push(told(now, format!("{way} is open, and nobody has said yet who is there")));
            }
            Said::Closed(d) => {
                let text = format!("{}; {}", d.message, d.help.as_deref().unwrap_or_default());
                now.begins_anew(Is::Closed(Box::new(d)));
                out.push(told(now, text));
            }
            // That it has stopped has been told already.
            Said::Button(Button::Free) if now.stopped => now.button = Button::Free,
            Said::Button(button) => {
                (now.button, now.stopped) = (button, false);
                let text = match button {
                    Button::Free => "nobody holds the button any more",
                    Button::Pressed => "somebody presses the button, and it has not said yet that it knows",
                    Button::Held => "somebody holds the button, and it knows: it may be ordered",
                    Button::Unanswered => {
                        "somebody holds the button, and it has not answered for a second: whether it knows nobody can say"
                    }
                };
                out.push(told(now, text.into()));
            }
            Said::Kept(Ok(path)) => {
                let names: Vec<_> = path.iter().map(|n| n.to_string_lossy()).collect();
                let path = names[names.len().saturating_sub(4)..].join("/");
                let text = format!("what it says goes into {path}: `nihilo compare {path}` holds the simulated device against it");
                now.kept = Some(path);
                out.push(told(now, text));
            }
            Said::Kept(Err(d)) => {
                now.kept = None;
                out.push(told(now, format!("what it says is not kept any more: {}", d.message)));
            }
            Said::Order(order, what) => {
                let (taken, error) = match what {
                    Ok(Some(true)) => (json!(true), Value::Null),
                    Ok(Some(false)) => (json!(false), json!([untaken()])),
                    Ok(None) => (Value::Null, json!([unanswered()])),
                    Err(d) => (json!(false), json!([d])),
                };
                out.push((json!({ "told": "real-order", "order": order, "taken": taken, "error": error }), String::new()));
            }
            Said::News(all) => {
                for n in all {
                    match n {
                        News::Here { channels, program, right, look_only, texts, takes, .. } => {
                            now.row = now.row.take().filter(|_| now.channels == channels);
                            (now.is, now.channels, now.program) = (Is::Here, channels, Some(program));
                            (now.right, now.look_only, now.texts, now.takes) = (right, look_only, texts, takes);
                            out.push(told(now, now.who()));
                        }
                        News::Stranger(version) => {
                            now.begins_anew(Is::Stranger(version));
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
                        News::Stopped => {
                            (now.button, now.stopped) = (Button::Free, true);
                            out.push(told(now, format!("{STOPPED}: let go of the button and press it once more")));
                        }
                        News::Restarted => {
                            (now.row, now.stopped) = (None, false);
                            out.push(told(now, "it has begun anew".into()));
                        }
                        News::Gone => {
                            now.begins_anew(Is::Silent);
                            out.push(told(now, "it says nothing any more".into()));
                        }
                        // The thread tells of these by their other number.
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
        let since = Instant::now();
        if let Some(thread) = self.thread.take() {
            // To a board on a cable it says the last word, whatever that takes. One in a network has never been told anything.
            while address(&self.port).is_some() && !thread.is_finished() && since.elapsed() < ENDS {
                std::thread::sleep(WAITS);
            }
            if address(&self.port).is_none() || thread.is_finished() {
                let _ = thread.join();
            }
        }
    }
}

impl Now {
    /// The record goes on.
    fn begins_anew(&mut self, is: Is) {
        *self = Now { is, kept: self.kept.take(), ..Now::default() };
    }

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
            "look_only": self.look_only || address(port).is_some(),
            "far": address(port).is_some(),
            "hears": self.texts,
            "takes": self.takes.iter().map(|t| json!({ "name": t.name, "unit": t.unit, "least": t.least(), "most": t.most() })).collect::<Vec<_>>(),
            "held": self.button == Button::Held,
            "button": match self.button {
                Button::Free => "free",
                Button::Pressed => "pressed",
                Button::Held => "held",
                Button::Unanswered => "unanswered",
            },
            "stopped": self.stopped,
            "record": self.kept,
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
    grip: Arc<Mutex<Grip>>,
    ordered: Receiver<(u64, Order)>,
    keeps: PathBuf,
}

/// The record, as long as it can be written.
enum Pen {
    /// Nobody has said yet who is there.
    Dry,
    Writes(Record),
    Broken,
}

impl Pen {
    fn keeps(&mut self, holds: &Holds, at: f64, what: Option<What>) {
        let Some(what) = what else { return };
        if matches!((&self, &what), (Pen::Dry, What::Here { .. })) {
            *self = match Record::begin(&holds.keeps) {
                Ok(r) => {
                    holds.tells(Said::Kept(Ok(r.path().into())));
                    Pen::Writes(r)
                }
                Err(d) => Pen::breaks(holds, d),
            };
        }
        if let Pen::Writes(r) = self
            && let Err(d) = r.keeps(at, what)
        {
            *self = Pen::breaks(holds, d);
        }
    }

    fn flushes(&mut self, holds: &Holds) {
        if let Pen::Writes(r) = self
            && let Err(d) = r.flushes()
        {
            *self = Pen::breaks(holds, d);
        }
    }

    fn breaks(holds: &Holds, d: Diag) -> Pen {
        holds.tells(Said::Kept(Err(d)));
        Pen::Broken
    }
}

/// The first of its addresses that answers.
fn calls(at: (&str, u16)) -> Result<TcpStream, Error> {
    let mut why = Error::new(ErrorKind::NotFound, "this name has no address");
    for at in at.to_socket_addrs()? {
        let stream = TcpStream::connect_timeout(&at, TRIES).and_then(|s| {
            s.set_nodelay(true)?;
            s.set_read_timeout(Some(WAITS))?;
            s.set_write_timeout(Some(WAITS))?;
            Ok(s)
        });
        match stream {
            Ok(s) => return Ok(s),
            Err(e) => why = e,
        }
    }
    Err(why)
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
        let (begun, mut pen, mut waits) = (Instant::now(), Pen::Dry, None);
        while !self.is_over() {
            let e = match self.opens() {
                Ok(port) => {
                    said.clear();
                    self.tells(Said::Open);
                    self.listens(&port, begun, &mut pen, &mut waits)
                }
                Err(e) => e,
            };
            if let Some((_, order, bytes, numbers)) = waits.take() {
                pen.keeps(&self, begun.elapsed().as_secs_f64(), Some(What::Order { send: hex(&bytes), numbers, taken: None }));
                self.tells(Said::Order(order, Ok(None)));
            }
            pen.keeps(&self, begun.elapsed().as_secs_f64(), Some(What::Gone));
            pen.flushes(&self);
            if self.is_over() {
                return;
            }
            let d = if address(&self.port).is_some() { unreached(&self.port, &e) } else { closed(&self.port, &e, &there()) };
            // The same once.
            let text = format!("{} {:?}", d.message, d.help);
            if text != said {
                self.tells(Said::Closed(d));
                said = text;
            }
            let since = Instant::now();
            // Nothing is kept for later.
            for (order, _) in self.ordered.try_iter() {
                self.tells(Said::Order(order, Err(refused("the cable is gone", "plug it in, and press the button once more"))));
            }
            while since.elapsed() < TRIES && !self.is_over() {
                std::thread::sleep(LOOKS);
            }
        }
    }

    fn opens(&self) -> Result<Way, Error> {
        if let Some(at) = address(&self.port) {
            return calls(at).map(Way::Net);
        }
        let mut port = SerialPort::open(Path::new(&self.port), self.baud)?;
        port.set_read_timeout(WAITS)?;
        // Four bytes, but some ports take nothing at all.
        port.set_write_timeout(WAITS)?;
        Ok(Way::Serial(port))
    }

    /// Until it breaks, and why it did; or until it is over. An order that still waits for its answer is left in `waits`.
    fn listens(&self, port: &Way, begun: Instant, pen: &mut Pen, waits: &mut Option<Unanswered>) -> Error {
        let (mut heard, mut spoke) = (Instant::now(), false);
        let mut board = Board::new(Vec::new());
        if port.is_net() {
            board = board.is_far();
        }
        let mut bytes = [0; 4096];
        // Whoever held the button before has to press it once more.
        let mut press = self.grip.lock().expect("nobody panics with it").press;
        let mut button = Button::Free;
        while !self.is_over() {
            let programs = self.programs.lock().expect("nobody panics with it").clone();
            board.expects(programs);
            let read = port.read(&mut bytes);
            let now = begun.elapsed().as_secs_f64();
            match read {
                Ok(0) => return port.ended(),
                Ok(n) => {
                    (heard, spoke) = (Instant::now(), true);
                    board.hears(now, &bytes[..n]);
                }
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(e) => return e,
            }
            let grip = {
                let mut grip = self.grip.lock().expect("nobody panics with it");
                let late = grip.at.is_some() && !grip.is_fresh();
                // A board that has stopped by itself says so until somebody lets go.
                let anew = grip.press == press && !board.is_held() && !board.has_stopped();
                if late || anew {
                    grip.spent = grip.press;
                }
                *grip
            };
            if !grip.is_fresh() {
                board.lets_go();
            } else if grip.press != press {
                press = grip.press;
                // If it may not be, the orders say why.
                let _ = board.presses(now);
            }
            for (order, what) in self.ordered.try_iter() {
                let sent = match what {
                    Order::Words(bytes) => board.orders(now, &bytes).map(|number| (number, order, bytes, None)),
                    Order::Numbers(all) => board.sets(now, &all).map(|(number, bytes)| (number, order, bytes, Some(all))),
                };
                match sent {
                    Ok(sent) => *waits = Some(sent),
                    Err(d) => self.tells(Said::Order(order, Err(d))),
                }
            }
            board.passes(now);
            if port.is_net() {
                let patience = if spoke { SILENT } else { NEVER_SPOKE };
                if heard.elapsed() > patience {
                    return Error::new(ErrorKind::TimedOut, format!("nothing has come for {} s", patience.as_secs()));
                }
            }
            let says = board.says();
            if !says.is_empty() {
                match port.write_all(&says) {
                    Ok(()) => pen.keeps(self, now, Some(What::Sent(hex(&says)))),
                    // It is asked again.
                    Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {}
                    Err(e) => return e,
                }
            }
            let news = board.news();
            for n in &news {
                pen.keeps(self, now, What::of(n));
                if let News::Order { number, taken } = n
                    && let Some((_, order, bytes, numbers)) = waits.take_if(|(mine, ..)| mine == number)
                {
                    pen.keeps(self, now, Some(What::Order { send: hex(&bytes), numbers, taken: *taken }));
                    self.tells(Said::Order(order, Ok(*taken)));
                }
            }
            if !news.is_empty() {
                self.tells(Said::News(news));
            }
            // Each time: people end this with Ctrl-C, and what was said last they want to compare as well.
            pen.flushes(self);
            if board.button() != button {
                button = board.button();
                self.tells(Said::Button(button));
            }
        }
        ErrorKind::Interrupted.into()
    }
}

#[cfg(test)]
mod tests {
    use super::address;

    #[test]
    fn an_address_is_no_port() {
        assert_eq!(address("192.168.3.112:3333"), Some(("192.168.3.112", 3333)));
        assert_eq!(address("socket://127.0.0.1:80"), Some(("127.0.0.1", 80)));
        assert_eq!(address("[fe80::1]:3333"), Some(("fe80::1", 3333)));
        assert_eq!(address("lamp.local:3333"), Some(("lamp.local", 3333)));
        let serial = [
            "/dev/ttyACM0",
            "COM3",
            "\\\\.\\COM12",
            "/dev/serial/by-path/pci-0000:00:14.0-usb-0:1:1",
            "lamp.local",
            ":80",
            "a:0",
            "a:70000",
        ];
        assert!(serial.iter().all(|p| address(p).is_none()));
    }
}
