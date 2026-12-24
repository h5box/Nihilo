//! Makes small random machines with a stop, asks `nihilo check` what the stop cuts and finds out
//! independently what is true: every state of the pins of controllers and chips, of the other
//! contacts and of the regulators, each solved for direct current; in the machines of the profile
//! `moves` also each pin that a program moves all the time and that has a capacitor.
//!
//!     rustc -O --edition 2024 -o stopproof stopproof.rs
//!     ./stopproof judge PROGRAM               how often it is wrong, by cause, in 14 minutes at most; also `machines=20000`,
//!                                             `minutes=14`, `threads=2`, `from=0` (other machines),
//!                                             `profile=core,chips,all,moves,pulses`, `near` (asks with a limit just below what a
//!                                             net has, so that voltages are judged and not only whether it is cut),
//!                                             `shrink` (examples in work/judge/)
//!     ./stopproof order PROGRAM               whether it says the same with other names and in another order; same options
//!     ./stopproof run core 0 1000 out.csv     machines of the seeds 0 to 999, one line for each net
//!     ./stopproof show core 17                the source, what the program says, what is true
//!     ./stopproof small core 17 b/OUT proof   the smallest machine with the same mistake (`proof`, `near`, `empty`, `alarm`, `soft`)
//!     ./stopproof spice core 0 200            the same states in ngspice, and how far off this solver is
//!     ./stopproof pumps moves 0 90            the same for pins that move, also `pulses`
//!     ./stopproof again core out.csv new.csv  the same table with the causes looked for once more
//!     ./stopproof before core out.csv         which of the false proofs the program calls dead before the press too
//!
//! `NIHILO` is the program; everything is written below the directory `work` beside the current one.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------- numbers

/// Random numbers (xorshift) that are the same on every machine.
struct Random(u64);

impl Random {
    fn new(seed: u64) -> Random {
        let mut r = Random(0x9e37_79b9_7f4a_7c15 ^ (seed + 1).wrapping_mul(0xd134_2543_de82_ef95));
        (0..8).for_each(|_| _ = r.below(2));
        r
    }
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }
}

// ---------------------------------------------------------------- machines

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// plus, ground
    Supply(f64),
    /// ground, minus: a rail below ground
    Minus(f64),
    /// plus, ground: the element `battery`, this voltage when full
    Battery(f64),
    /// VDD, then pins of the controller
    Mcu,
    /// a, b
    Res(f64),
    /// anode, cathode
    Diode,
    /// 1.8 V: a red light
    Led,
    Zener(f64),
    /// drain, gate, source
    Nfet(f64),
    Pfet(f64),
    /// The stop itself: pairs of contacts, closed at rest or not
    Button(&'static [bool]),
    /// Another contact, that anybody opens and closes
    Key,
    /// a, b
    Load(f64),
    /// A, B, Y, VCC: `low-while-low`
    And,
    /// Q, VCC: an output that only pulls down
    Drain,
    /// in, out, enable
    Reg(f64),
    /// coil, coil, common, make
    Relay,
    /// a, b
    Cap,
    /// input, VCC: an analog input with clamps
    Adc,
    /// input, VCC: a digital input with a pull-up inside
    Pulled,
}
use Kind::*;

#[derive(Clone, PartialEq, Debug)]
struct Part {
    board: usize,
    kind: Kind,
    pins: Vec<usize>,
}

#[derive(Clone, PartialEq, Debug)]
struct Net {
    board: usize,
    name: String,
    volts: Option<f64>,
}

impl Net {
    fn ground(&self) -> bool {
        self.name == "GND"
    }
}

#[derive(Clone, Debug, Default)]
struct Machine {
    nets: Vec<Net>,
    parts: Vec<Part>,
    /// Nets of board 0 and board 1 that the cable joins.
    wires: Vec<(usize, usize)>,
    /// Whether it is looked at what a pin does that a program moves all the time.
    moves: bool,
}

const PINS: [&str; 6] = ["PC0", "PC3", "PC4", "PC7", "PD0", "PD2"];
const BOARDS: [(&str, &str, &str); 2] = [("b", "board", "Board"), ("p", "panel", "Panel")];

impl Machine {
    fn net(&mut self, board: usize, name: &str) -> usize {
        if let Some(i) = self.nets.iter().position(|n| n.board == board && n.name == name) {
            return i;
        }
        self.nets.push(Net { board, name: name.into(), volts: None });
        self.nets.len() - 1
    }
    fn add(&mut self, board: usize, kind: Kind, nets: &str) {
        let pins = nets.split_whitespace().map(|n| self.net(board, n)).collect();
        self.parts.push(Part { board, kind, pins });
    }
    fn wire(&mut self, a: &str, b: &str) {
        let w = (self.net(0, a), self.net(1, b));
        self.wires.push(w);
    }
    fn volts(&mut self, board: usize, name: &str, volts: f64) {
        let n = self.net(board, name);
        self.nets[n].volts = Some(volts);
    }
    fn name(&self, net: usize) -> String {
        format!("{}/{}", BOARDS[self.nets[net].board].0, self.nets[net].name)
    }
    fn find(&self, name: &str) -> Option<usize> {
        (0..self.nets.len()).find(|n| self.name(*n) == name)
    }
    fn button(&self) -> Option<usize> {
        self.parts.iter().position(|p| matches!(p.kind, Button(_)))
    }
    fn part_name(&self, part: usize) -> String {
        let p = &self.parts[part];
        let board = BOARDS[p.board].0;
        match p.kind {
            Button(_) => format!("{board}/stop"),
            Mcu => format!("{board}/mcu"),
            _ => format!("{board}/x{part}"),
        }
    }
    /// Nets on which there is something.
    fn used(&self) -> Vec<bool> {
        let mut used = vec![false; self.nets.len()];
        self.parts.iter().flat_map(|p| &p.pins).for_each(|n| used[*n] = true);
        self.wires.iter().for_each(|(a, b)| (used[*a], used[*b]) = (true, true));
        used
    }
    fn two(&self) -> bool {
        self.parts.iter().any(|p| p.board == 1)
    }

    // ------------------------------------------------------------ as a source

    fn device(&self, board: usize) -> String {
        let (_, _, device) = BOARDS[board];
        let used = self.used();
        let mut s = format!("use a/parts\nuse mcu/ch32v003\ndevice {device} {{\n    net GND ground\n");
        for (i, n) in self.nets.iter().enumerate().filter(|(i, n)| n.board == board && used[*i] && !n.ground()) {
            _ = i;
            s += &match n.volts {
                Some(v) => format!("    net {} {v}V\n", n.name),
                None => format!("    net {}\n", n.name),
            };
        }
        let mut world = String::new();
        for (i, p) in self.parts.iter().enumerate().filter(|(_, p)| p.board == board) {
            let n = |k: usize| self.nets[p.pins[k]].name.as_str();
            let x = match p.kind {
                Button(_) => "stop".to_string(),
                Mcu => "mcu".to_string(),
                _ => format!("x{i}"),
            };
            let line = |what: String, pins: &[&str]| {
                let mut l = format!("    {x}: {what}");
                pins.iter().enumerate().for_each(|(k, pin)| l += &format!("; {x}.{pin} -- {}", n(k)));
                l + "\n"
            };
            match p.kind {
                Supply(v) => world += &line(format!("Bench({v}V)"), &["P", "N"]),
                Minus(v) => world += &line(format!("Minus({v}V)"), &["P", "N"]),
                Battery(v) => s += &line(format!("Cell({v}V)"), &["P", "N"]),
                Mcu => {
                    s += &format!("    mcu: Ch32v003; mcu.VSS -- GND; mcu.VDD -- {}", n(0));
                    (1..p.pins.len()).for_each(|k| s += &format!("; mcu.{} -- {}", PINS[k - 1], n(k)));
                    s += "\n";
                }
                Res(o) => s += &line(format!("R({o}ohm)"), &["A", "B"]),
                Diode => s += &line("D".into(), &["A", "K"]),
                Led => s += &line("Light".into(), &["A", "K"]),
                Zener(v) => s += &line(format!("Z({v}V)"), &["A", "K"]),
                Nfet(v) => s += &line(format!("Nfet({v}V)"), &["D", "G", "S"]),
                Pfet(v) => s += &line(format!("Pfet({v}V)"), &["D", "G", "S"]),
                Button(c) => s += &line(button_name(c), &["A", "B", "C", "D"][..2 * c.len()]),
                Key => s += &line("Key".into(), &["A", "B"]),
                Load(o) => s += &line(format!("Load({o}ohm)"), &["A", "B"]),
                And => s += &line("And".into(), &["A", "B", "Y", "VCC"]).replace('\n', &format!("; {x}.G -- GND\n")),
                Drain => s += &line("Drain".into(), &["Q", "VCC"]).replace('\n', &format!("; {x}.G -- GND\n")),
                Reg(v) => s += &line(format!("Reg({v}V)"), &["IN", "OUT", "EN"]).replace('\n', &format!("; {x}.G -- GND\n")),
                Relay => s += &line("Relay".into(), &["C1", "C2", "COM", "NO"]),
                Cap => s += &line("C".into(), &["A", "B"]),
                Adc => s += &line("Adc".into(), &["IN", "VCC"]).replace('\n', &format!("; {x}.G -- GND\n")),
                Pulled => s += &line("Pulled".into(), &["IN", "VCC"]).replace('\n', &format!("; {x}.G -- GND\n")),
            }
        }
        if self.two() && !self.wires.is_empty() {
            s += "    j: Plug";
            for (i, w) in self.wires.iter().enumerate() {
                s += &format!("; j.W{i} -- {}", self.nets[if board == 0 { w.0 } else { w.1 }].name);
            }
            s += "\n";
        }
        if !world.is_empty() {
            s += &format!("    harness {{\n{world}    }}\n");
        }
        s + "}\n"
    }

    /// Stops: each has its name and the nets with their highest voltages.
    fn machine(&self, stops: &[(&str, Vec<(usize, f64)>)]) -> String {
        let mut s = String::from("use board\n");
        if self.two() {
            s += "use panel\n";
        }
        s += "machine M {\n    b: Board\n";
        if self.two() {
            s += "    p: Panel\n";
            if !self.wires.is_empty() {
                s += "    cable line from b/j to p/j { length 500mm; section 0.25mm2";
                (0..self.wires.len()).for_each(|i| s += &format!("; wire W{i} to W{i}"));
                s += " }\n";
            }
        }
        let button = self.button().map(|b| self.part_name(b)).unwrap_or_default();
        for (name, cuts) in stops {
            s += &format!("    stop {name} {{ press {button}");
            // Below ground is not dead either, except where only that is asked.
            let least = |v: f64| if v == 0.0 || v == 1e6 { 0.0 } else { -v };
            cuts.iter().for_each(|(n, v)| s += &format!("; cuts {} {}V..{v}V", self.name(*n), least(*v)));
            s += "; within 50ms }\n";
        }
        s + "}\n"
    }

    fn write(&self, dir: &Path, stops: &[(&str, Vec<(usize, f64)>)]) {
        let put = |path: &str, text: &str| {
            let path = dir.join(path);
            if std::fs::read_to_string(&path).is_ok_and(|t| t == text) {
                return;
            }
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        put("nihilo.toml", "[machine]\nname = \"m\"\n");
        put("hw/main.nhl", &self.machine(stops));
        for (board, (_, place, _)) in BOARDS.iter().enumerate().take(if self.two() { 2 } else { 1 }) {
            put(&format!("{place}/nihilo.toml"), &format!("[device]\nname = \"{place}\"\n"));
            put(&format!("{place}/hw/main.nhl"), &self.device(board));
            put(&format!("{place}/packages/a/parts/package.nhl"), &package());
            _ = std::fs::remove_file(dir.join(place).join("nihilo.lock"));
        }
    }
}

fn button_name(c: &[bool]) -> String {
    c.iter().map(|closed| if *closed { "Nc" } else { "No" }).collect()
}

/// The parts of all machines. What nobody has measured is as good as any other number here.
fn package() -> String {
    let pads = |n: usize| {
        let all: Vec<String> = (0..n).map(|i| format!("pad {} circle 1mm x 1mm at {}mm 0mm", i + 1, 2 * i)).collect();
        format!("    footprint \"F{n}\" {{ {} }}\n}}\n", all.join("; "))
    };
    let mut s = String::from("package \"1.0.0\"\nbrief \"Parts of the random machines\"\n");
    s += "part Bench { class harness; param volts voltage; pin 1 P power-out; pin 2 N ground; model { supply s P N volts volts } }\n";
    s += "part Minus { class harness; param volts voltage; pin 1 P ground; pin 2 N power-out; model { supply s P N volts volts } }\n";
    s += "part Cell { class battery; param volts voltage; pin 1 P power-out; pin 2 N ground\n";
    s += "    model { battery c P N v0 volts v20 volts v40 volts v60 volts v80 volts v100 volts ohms 20mohm coulombs 7200 }\n";
    s += &pads(2);
    for (name, class, param, pins, model) in [
        ("R", "resistor", "value resistance", ["A", "B"], "resistor r A B ohms value"),
        ("Load", "other", "value resistance", ["A", "B"], "resistor r A B ohms value"),
        ("D", "diode", "", ["A", "K"], "diode d A K is 1e-14A"),
        ("Light", "led", "", ["A", "K"], "diode d A K is 1.8e-22A n 1.66"),
        ("Z", "diode", "volts voltage", ["A", "K"], "diode d A K is 1e-14A bv volts"),
        ("C", "capacitor", "", ["A", "B"], "capacitor c A B farads 100nF"),
    ] {
        let param = if param.is_empty() { String::new() } else { format!("param {param}; ") };
        s += &format!("part {name} {{ class {class}; {param}pin 1 {} passive; pin 2 {} passive; model {{ {model} }}\n", pins[0], pins[1]);
        s += &pads(2);
    }
    for (name, element) in [("Nfet", "nmos"), ("Pfet", "pmos")] {
        s += &format!("part {name} {{ class transistor; param vto voltage; pin 1 D passive; pin 2 G passive; pin 3 S passive\n");
        s += &format!("    model {{ {element} m D G S vto vto kp 40 }}\n");
        s += &pads(3);
    }
    s += "part Key { class switch; pin 1 A passive; pin 2 B passive; stimulus turned 0 0..1 \"a hand\"; model { switch k A B closed turned }\n";
    s += &pads(2);
    for c in BUTTONS {
        let n = c.len();
        let pins: Vec<String> = (0..2 * n).map(|i| format!("pin {} {} passive", i + 1, ["A", "B", "C", "D"][i])).collect();
        let model: Vec<String> =
            (0..n).map(|i| format!("switch s{i} {} closed {}", ["A B", "C D"][i], if c[i] { "1" } else { "pressed" })).collect();
        s += &format!("part {} {{ class switch; {}; stimulus pressed 0 0..1 \"a hand\"\n", button_name(c), pins.join("; "));
        s += &format!("    model {{ {} }}\n", model.join("; "));
        s += &pads(2 * n);
    }
    s += "part And { class logic; param low-while-low text \"Y: A B\"; cell in { supply VCC; vih 2V; vil 0.8V }\n";
    s += "    pin 1 A input cell in; pin 2 B input cell in; pin 3 G ground; pin 4 Y output supply VCC drive 23ohm\n";
    s += "    pin 5 VCC power-in operating 1.6V..5.5V\n";
    s += &pads(5);
    s += "part Drain { class logic; pin 1 Q open-drain vih 2V vil 0.8V drive 23ohm; pin 2 G ground; pin 3 VCC power-in operating 1.6V..5.5V\n";
    s += &pads(3);
    s += "part Reg { class regulator; param volts voltage; pin 1 IN power-in operating 2.5V..30V; pin 2 OUT power-out; pin 3 G ground; pin 4 EN input vih 1.5V vil 0.4V\n";
    s += "    model { ldo r IN OUT G EN volts volts dropout_ohms 0.3ohm limit 1A en_volts 1V }\n";
    s += &pads(4);
    s += "part Relay { class relay; param contacts text \"COM NO: C1 C2\"; param releases voltage 0.5V\n";
    s += "    pin 1 C1 passive; pin 2 C2 passive; pin 3 COM passive; pin 4 NO passive\n";
    s += "    model { resistor coil C1 C2 ohms 70ohm; switch no COM NO ron 0.1ohm roff 100Mohm }\n";
    s += &pads(4);
    s += "part Adc { class sensor; pin 1 IN analog supply VCC over-supply 0.3V; pin 2 G ground; pin 3 VCC power-in operating 1.6V..5.5V\n";
    s += &pads(3);
    s += "part Pulled { class sensor; pin 1 IN input supply VCC over-supply 0.3V pull 45k; pin 2 G ground; pin 3 VCC power-in operating 1.6V..5.5V\n";
    s += &pads(3);
    s += "part Plug { class connector\n    ";
    s += &(0..8).map(|i| format!("pin {} W{i} passive", i + 1)).collect::<Vec<_>>().join("; ");
    s += "\n";
    s + &pads(8)
}

const BUTTONS: [&[bool]; 5] = [&[true], &[false], &[true, true], &[true, false], &[false, false]];

// ---------------------------------------------------------------- several at once

/// `work(i, thread)` for 0, 1, 2 .. in this order of results, until there are `n` or the time is over.
fn spread<R: Send>(n: usize, threads: usize, until: Instant, work: impl Fn(usize, usize) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let hand = |thread: usize| {
        let mut mine = Vec::new();
        while Instant::now() < until {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if i >= n {
                break;
            }
            mine.push((i, work(i, thread)));
        }
        mine
    };
    let hand = &hand;
    let mut all: Vec<(usize, R)> = std::thread::scope(|s| {
        let hands: Vec<_> = (0..threads).map(|t| s.spawn(move || hand(t))).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    all.sort_by_key(|(i, _)| *i);
    all.into_iter().map(|(_, r)| r).collect()
}

const THREADS: usize = 2;

fn far_away() -> Instant {
    Instant::now() + Duration::from_secs(1_000_000)
}

// ---------------------------------------------------------------- what the program says

/// What it says of a stop. The text of its messages may change: only the code, how hard it is and the line count.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Answer {
    /// J021: it cuts.
    Proved,
    /// J020 as an error: nothing is built from such a machine.
    Refused,
    /// J024, or J020 that is no error: not proved.
    Doubted,
    /// J022: it takes nothing away, for the net has no more than allowed before the press either.
    Idle,
    Nothing,
}

struct Answers {
    of: Vec<Answer>,
    /// What each proof rests on, as the program tells it.
    rests: Vec<Vec<String>>,
    /// Codes of its other errors.
    others: BTreeSet<String>,
    /// Why there are no answers: the program does not understand the machine, or it crashed.
    unread: Option<String>,
    /// Seconds.
    took: f64,
}

/// Why there are no answers from a program that takes too long.
const LATE: &str = "no answer in 60 s";

/// The names in the text of J021 after "rests on".
fn listed(help: &str) -> Vec<String> {
    let list = help.split_once("rests on").map_or(help, |(_, rest)| rest).split(';').next().unwrap_or("");
    list.split(',').map(|n| n.trim().trim_end_matches(" and its supply").to_string()).filter(|n| !n.is_empty()).collect()
}

/// Asks with one stop for each of these nets, which may have so many volts afterwards.
fn answers(m: &Machine, dir: &Path, nets: &[(usize, f64)]) -> Answers {
    let names: Vec<String> = (0..nets.len()).map(|i| format!("s{i}")).collect();
    m.write(dir, &names.iter().zip(nets).map(|(name, net)| (name.as_str(), vec![*net])).collect::<Vec<_>>());
    let source = std::fs::read_to_string(dir.join("hw/main.nhl")).unwrap();
    let lines: Vec<usize> = names.iter().map(|n| source.lines().position(|l| l.contains(&format!("stop {n} "))).unwrap() + 1).collect();
    let mut command = Command::new("timeout");
    if std::env::var_os("NIHILO_CACHE").is_none() {
        command.env("NIHILO_CACHE", work("cache"));
    }
    let start = Instant::now();
    let out = command.arg("60").arg(program()).arg("-C").arg(dir).arg("check").output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string() + "\n" + &String::from_utf8_lossy(&out.stderr);
    let took = start.elapsed().as_secs_f64();
    let of = vec![Answer::Nothing; nets.len()];
    let mut said = Answers { of, rests: vec![Vec::new(); nets.len()], others: BTreeSet::new(), unread: None, took };
    let (mut last, mut about) = (None, None);
    for line in text.lines() {
        if let (Some(i), Some(help)) = (about, line.trim_start().strip_prefix("help: this rests on")) {
            said.rests[i] = listed(help);
        }
        if let Some((head, message)) = line.split_once("]: ")
            && let Some((hard, code)) = head.split_once('[')
            && ["error", "warning", "note"].contains(&hard)
        {
            (last, about) = (Some((hard, code)), None);
            if code.starts_with('E') && hard == "error" && said.unread.is_none() {
                said.unread = Some(format!("{code}: {message}"));
            }
            if hard == "error" && !code.starts_with("J02") {
                said.others.insert(code.into());
            }
        } else if let Some(place) = line.trim_start().strip_prefix("--> hw/main.nhl:")
            && let Some((hard, code)) = last.take()
            && code.starts_with("J02")
            && let Some(i) = place.split(':').next().and_then(|n| n.parse().ok()).and_then(|n: usize| lines.iter().position(|l| *l == n))
        {
            let answer = match (code, hard) {
                ("J021", _) => Answer::Proved,
                ("J022", _) => Answer::Idle,
                (_, "error") => Answer::Refused,
                _ => Answer::Doubted,
            };
            about = Some(i);
            // A proof stays one whatever else is said beside it.
            if said.of[i] == Answer::Nothing || answer == Answer::Proved || said.of[i] == Answer::Doubted && answer == Answer::Refused {
                said.of[i] = answer;
            }
        }
    }
    let first = || text.lines().find(|l| !l.trim().is_empty()).unwrap_or("no word").to_string();
    // That is how `timeout` ends when it had to stop the program.
    if out.status.code() == Some(124) {
        said.unread = Some(LATE.into());
    } else if !matches!(out.status.code(), Some(0 | 1)) || text.contains("panicked") {
        said.unread = Some(format!(
            "it ended with {}: {}",
            out.status,
            text.lines().find(|l| l.contains("panicked")).map_or_else(first, String::from)
        ));
    } else if said.unread.is_none() && said.of.contains(&Answer::Nothing) {
        said.unread = Some(format!("no answer about a stop; the first line is {:?}", first()));
    }
    said
}

struct Said {
    /// Highest voltage of each net after the press, as far as it says one; infinite where nothing limits it.
    volts: BTreeMap<String, f64>,
    /// The answer to `halt`.
    code: String,
    help: String,
    /// Its other complaints.
    others: BTreeSet<String>,
    text: String,
}

static PROGRAM: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn program() -> &'static str {
    PROGRAM.get_or_init(|| std::env::var("NIHILO").expect("NIHILO is the program"))
}

fn ask(dir: &Path) -> Said {
    let mut command = Command::new(program());
    if std::env::var_os("NIHILO_CACHE").is_none() {
        command.env("NIHILO_CACHE", work("cache"));
    }
    let out = command.arg("-C").arg(dir).arg("check").output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    let mut said = Said { volts: BTreeMap::new(), code: String::new(), help: String::new(), others: BTreeSet::new(), text: text.clone() };
    let mut halt = false;
    for line in text.lines() {
        if let Some(help) = line.trim_start().strip_prefix("help: ") {
            if halt && said.help.is_empty() {
                said.help = help.into();
            }
            continue;
        }
        let Some((head, message)) = line.split_once("]: ") else { continue };
        let Some((severity, code)) = head.split_once('[') else { continue };
        halt = message.contains(" after halt") || message.contains(" before halt") || message.starts_with("halt cuts");
        match code {
            "J020" | "J021" | "J022" if halt => said.code = code.into(),
            "J020" => {
                let words: Vec<&str> = message.split_whitespace().collect();
                if message.starts_with("nothing limits how high") {
                    said.volts.insert(words[4].into(), f64::INFINITY);
                } else if let (Some(net), Some(v)) = (words.first(), words.get(4).and_then(|v| volts(v))) {
                    let most = said.volts.entry(net.to_string()).or_default();
                    *most = most.max(v.abs());
                } else {
                    panic!("what is this: {line}");
                }
            }
            "J021" => {}
            _ if severity == "error" => _ = said.others.insert(code.into()),
            _ => {}
        }
    }
    said
}

/// `1.684V`, `300mV`
fn volts(text: &str) -> Option<f64> {
    let number = text.trim_end_matches(|c: char| !c.is_ascii_digit());
    let unit = &text[number.len()..];
    let scale = match unit {
        "V" => 1.0,
        "mV" => 1e-3,
        "uV" | "µV" => 1e-6,
        "nV" => 1e-9,
        "kV" => 1e3,
        _ => return None,
    };
    number.parse::<f64>().ok().map(|v| v * scale)
}

// ---------------------------------------------------------------- the circuit

const VT: f64 = 0.02569;
/// Siemens between every net and the ground of its board, and between the two grounds: 1 Gohm, as a dirty board has.
const LEAK: f64 = 1e-9;
const WET: f64 = 1e-4;
/// Above so many ohms nobody holds a gate.
const FLOATS: f64 = 2e7;

#[derive(Clone)]
struct Fet {
    p: bool,
    pins: [usize; 3],
    vto: f64,
    forced: bool,
    /// Lifts what is behind it and takes nothing from what is before it.
    gives: bool,
}

#[derive(Clone, Copy)]
struct Dio {
    /// Anode and cathode.
    ends: (usize, usize),
    is: f64,
    n: f64,
    /// Volts at which it breaks down, or 0, and how round its corner is.
    bv: f64,
    corner: f64,
    /// Lifts what is behind it and takes nothing from what is before it.
    gives: bool,
}

/// So much stronger is what only gives: nothing that it feeds holds against it.
const STRONG: f64 = 100.0;

#[derive(Clone, Default)]
struct Circuit {
    n: usize,
    /// Where each node leaks to, the ground of its board, and how many siemens.
    air: Vec<usize>,
    leak: f64,
    /// a, b, siemens
    res: Vec<(usize, usize, f64)>,
    /// plus, minus, volts, siemens
    src: Vec<(usize, usize, f64, f64)>,
    dio: Vec<Dio>,
    fet: Vec<Fet>,
    /// in, out, volts
    reg: Vec<(usize, usize, f64)>,
    /// Both ends of a capacitor in one half of a period and in the other, siemens: what it takes in one it gives back
    /// in the other.
    cap: Vec<([usize; 4], f64)>,
}

/// Current and slope of a diode. From 100 S on it is a line, as if 10 mohm were in series.
fn diode(v: f64, d: &Dio) -> (f64, f64) {
    let Dio { is, n, bv, corner: s, .. } = *d;
    let (most, vt) = (100.0, n * VT);
    let corner = vt * (most * vt / is).ln();
    let (mut i, mut g) = if v > corner {
        (is * ((corner / vt).exp() - 1.0) + most * (v - corner), most)
    } else {
        let e = (v / vt).exp();
        (is * (e - 1.0), is * e / vt)
    };
    if bv > 0.0 {
        let x = (-v - bv) / s;
        i -= s * soft(x);
        g += slope(x);
    }
    (i, g)
}

/// ln(1 + exp x) and its slope
fn soft(x: f64) -> f64 {
    x.max(0.0) + (-x.abs()).exp().ln_1p()
}
fn slope(x: f64) -> f64 {
    if x > 0.0 { 1.0 / (1.0 + (-x).exp()) } else { x.exp() / (1.0 + x.exp()) }
}

/// Current from drain to source of an N channel, and its slopes by drain, gate and source: level 1 of SPICE.
fn nmos(vd: f64, vg: f64, vs: f64, vto: f64) -> (f64, [f64; 3]) {
    const KP: f64 = 40.0;
    if vd < vs {
        let (i, [d, g, s]) = nmos(vs, vg, vd, vto);
        return (-i, [-s, -g, -d]);
    }
    let (over, vds) = (vg - vs - vto, vd - vs);
    let (i, gm, gds) = match () {
        _ if over <= 0.0 => (0.0, 0.0, 0.0),
        _ if vds < over => (KP * (over - vds / 2.0) * vds, KP * vds, KP * (over - vds)),
        _ => (KP / 2.0 * over * over, KP * over, 0.0),
    };
    (i, [gds, gm, -gds - gm])
}

/// Rows of a dense matrix with the right side as last column, solved with pivots.
fn solve(a: &mut [f64], n: usize) -> bool {
    let w = n + 1;
    for i in 0..n {
        let best = (i..n).max_by(|x, y| a[x * w + i].abs().total_cmp(&a[y * w + i].abs())).unwrap();
        if a[best * w + i].abs() < 1e-30 {
            return false;
        }
        if best != i {
            (i..w).for_each(|k| a.swap(i * w + k, best * w + k));
        }
        for r in i + 1..n {
            let f = a[r * w + i] / a[i * w + i];
            if f != 0.0 {
                (i..w).for_each(|k| a[r * w + k] -= f * a[i * w + k]);
            }
        }
    }
    for i in (0..n).rev() {
        let sum: f64 = (i + 1..n).map(|k| a[i * w + k] * a[k * w + n]).sum();
        a[i * w + n] = (a[i * w + n] - sum) / a[i * w + i];
    }
    true
}

/// Farads of every capacitor, and seconds for which a pin that moves stays where it is.
const FARADS: f64 = 100e-9;
const HALF: f64 = 2e-6;

/// A period that is like the one before as one circuit: the first half and beside it the second.
fn period(first: Circuit, second: &Circuit, caps: &[(usize, usize)]) -> Circuit {
    let by = first.n - 1;
    let at = |k: usize| if k == 0 { 0 } else { k + by };
    let mut c = first;
    c.n += by;
    c.air.extend(second.air[1..].iter().map(|k| at(*k)));
    c.res.extend(second.res.iter().map(|(a, b, g)| (at(*a), at(*b), *g)));
    c.src.extend(second.src.iter().map(|(p, m, u, g)| (at(*p), at(*m), *u, *g)));
    c.dio.extend(second.dio.iter().map(|d| Dio { ends: (at(d.ends.0), at(d.ends.1)), ..*d }));
    c.fet.extend(second.fet.iter().map(|f| Fet { pins: f.pins.map(at), ..*f }));
    c.reg.extend(second.reg.iter().map(|(a, b, u)| (at(*a), at(*b), *u)));
    c.cap = caps.iter().map(|(a, b)| ([*a, *b, at(*a), at(*b)], FARADS / HALF)).collect();
    c
}

impl Circuit {
    /// The equations around these voltages; node 0 is ground and has no row.
    fn rows(&self, v: &[f64], hold: Option<(f64, &[f64])>, a: &mut Vec<f64>) {
        let n = self.n - 1;
        let w = n + 1;
        a.clear();
        a.resize(n * w, 0.0);
        let mut add = |r: usize, c: usize, g: f64| {
            if r > 0 && c > 0 {
                a[(r - 1) * w + c - 1] += g;
            }
        };
        // Current `i` flows from `a` to `b`: what is left of it at 0 V goes to the right side.
        let mut right = vec![0.0; self.n];
        let leaks = self.air.iter().enumerate().map(|(k, to)| (k, *to, self.leak));
        for (x, y, g) in self.res.iter().copied().chain(leaks) {
            for (r, c, g) in [(x, x, g), (y, y, g), (x, y, -g), (y, x, -g)] {
                add(r, c, g);
            }
        }
        for (ends, g) in &self.cap {
            let signs = [1.0, -1.0, -1.0, 1.0];
            for (r, x) in ends.iter().zip(signs) {
                ends.iter().zip(signs).for_each(|(c, y)| add(*r, *c, g * x * y));
            }
        }
        for (p, m, u, g) in &self.src {
            for (r, c, g) in [(*p, *p, *g), (*m, *m, *g), (*p, *m, -g), (*m, *p, -g)] {
                add(r, c, g);
            }
            right[*p] += u * g;
            right[*m] -= u * g;
        }
        // Whether the current `i` counts at the side where it goes in and at the one where it comes out, and how much.
        let sides = |gives: bool, i: f64| if gives { (i < 0.0, i >= 0.0, STRONG) } else { (true, true, 1.0) };
        for d in &self.dio {
            let (x, y) = d.ends;
            let u = v[x] - v[y];
            let (i, g) = diode(u, d);
            let (into, out, by) = sides(d.gives, i);
            let (g, rest) = (g * by, (i - g * u) * by);
            if into {
                add(x, x, g);
                add(x, y, -g);
                right[x] -= rest;
            }
            if out {
                add(y, y, g);
                add(y, x, -g);
                right[y] += rest;
            }
        }
        for f in &self.fet {
            let [d, g, s] = f.pins;
            let (i, k) = if f.forced {
                (100.0 * (v[d] - v[s]), [100.0, 0.0, -100.0])
            } else if f.p {
                let (i, k) = nmos(-v[d], -v[g], -v[s], f.vto);
                (-i, k)
            } else {
                nmos(v[d], v[g], v[s], f.vto)
            };
            let (into, out, by) = sides(f.gives, i);
            let rest = (i - k[0] * v[d] - k[1] * v[g] - k[2] * v[s]) * by;
            for (c, k) in [d, g, s].into_iter().zip(k) {
                if into {
                    add(d, c, k * by);
                }
                if out {
                    add(s, c, -k * by);
                }
            }
            right[d] -= if into { rest } else { 0.0 };
            right[s] += if out { rest } else { 0.0 };
        }
        for (x, y, u) in &self.reg {
            let (vi, vo) = (v[*x], v[*y]);
            let (s, x1, x2) = (0.002, (u - vo) / 0.002, (vi - vo) / 0.002);
            let (i1, i2) = (s * soft(x1) / 0.02 + 1e-15, s * soft(x2) / 0.3 + 1e-15);
            let (g1, g2) = (slope(x1) / 0.02, slope(x2) / 0.3);
            let sum = i1 + i2;
            let i = i1 * i2 / sum;
            let (by1, by2) = ((i2 / sum).powi(2), (i1 / sum).powi(2));
            let (gi, go) = (by2 * g2, -by1 * g1 - by2 * g2);
            let rest = i - gi * vi - go * vo;
            for (c, k) in [(*x, gi), (*y, go)] {
                add(*x, c, k);
                add(*y, c, -k);
            }
            right[*x] -= rest;
            right[*y] += rest;
        }
        for k in 1..self.n {
            let (g, i) = hold.map_or((0.0, 0.0), |(g, was)| (g, g * was[k]));
            a[(k - 1) * w + k - 1] += g;
            a[(k - 1) * w + n] = right[k] + i;
        }
    }

    fn newton(&self, v: &mut [f64], hold: Option<(f64, &[f64])>, rounds: usize) -> bool {
        let n = self.n - 1;
        let mut a = Vec::new();
        for round in 0..rounds {
            self.rows(v, hold, &mut a);
            // Amps that are left over anywhere: a transistor at the edge of conducting makes small steps as well.
            let left = |row: &[f64]| {
                let (sum, all) =
                    (0..n).fold((-row[n], row[n].abs()), |(sum, all), k| (sum + row[k] * v[k + 1], all + (row[k] * v[k + 1]).abs()));
                sum.abs() < 1e-11 + 1e-15 * all
            };
            let settled = round >= 12 && a.chunks(n + 1).all(left);
            if !solve(&mut a, n) {
                return false;
            }
            let far = (0..n).map(|k| (a[k * (n + 1) + n] - v[k + 1]).abs()).fold(0.0, f64::max);
            if !far.is_finite() {
                return false;
            }
            // Shorter steps end the circles in which transistors may run.
            let most = [f64::INFINITY, 1.0, 0.2, 0.03][(round / 16).min(3)];
            let share = (most / far).min(1.0);
            (0..n).for_each(|k| v[k + 1] += share * (a[k * (n + 1) + n] - v[k + 1]));
            // Where only leakage holds a net rounding leaves some microvolts.
            if far < if settled { 1e-4 } else { 1e-8 } {
                return true;
            }
        }
        false
    }

    /// Where the voltages go from here with 1 nF at every net.
    fn settle(&self, from: &[f64]) -> Option<Vec<f64>> {
        let mut v = from.to_vec();
        let (mut step, mut failed) = (1e-9, 0);
        while step < 1e7 {
            let was = v.clone();
            if self.newton(&mut v, Some((1e-9 / step, &was)), 80) {
                step *= 2.5;
            } else {
                v = was;
                step /= 30.0;
                failed += 1;
                if failed > 40 {
                    return None;
                }
            }
        }
        self.newton(&mut v, None, 160).then_some(v)
    }

    /// Whether it comes back when something pushes it a little. Transistors that hold each other also have a
    /// solution in between, from which they fall to one side: there one eigenvalue of the conductances is
    /// below zero, and so is their determinant.
    fn stays(&self, v: &[f64]) -> bool {
        let (n, w) = (self.n - 1, self.n);
        let mut a = Vec::new();
        self.rows(v, None, &mut a);
        let mut positive = true;
        for i in 0..n {
            let best = (i..n).max_by(|x, y| a[x * w + i].abs().total_cmp(&a[y * w + i].abs())).unwrap();
            if best != i {
                (i..w).for_each(|k| a.swap(i * w + k, best * w + k));
                positive = !positive;
            }
            positive ^= a[i * w + i] < 0.0;
            for r in i + 1..n {
                let f = a[r * w + i] / a[i * w + i];
                if f != 0.0 {
                    (i..w).for_each(|k| a[r * w + k] -= f * a[i * w + k]);
                }
            }
        }
        positive
    }

    /// The states in which it can stay: from near `hint`, and with every transistor on before.
    fn states(&self, hint: Option<&[f64]>) -> Vec<Vec<f64>> {
        let found = self.balanced(hint);
        if self.fet.len() < 2 || found.iter().all(|v| self.stays(v)) {
            return found;
        }
        let mut all: Vec<Vec<f64>> = Vec::new();
        for v in found {
            let pushed = |by: f64| {
                let from: Vec<f64> =
                    v.iter().enumerate().map(|(k, u)| u + if k == 0 { 0.0 } else { by * (1.0 + (k * 7 % 5) as f64) }).collect();
                self.settle(&from)
            };
            let ends = if self.stays(&v) { vec![Some(v)] } else { vec![pushed(1e-3), pushed(-1e-3)] };
            for v in ends.into_iter().flatten() {
                if all.iter().all(|w| w.iter().zip(&v).any(|(a, b)| (a - b).abs() > 1e-3)) {
                    all.push(v);
                }
            }
        }
        all
    }

    fn balanced(&self, hint: Option<&[f64]>) -> Vec<Vec<f64>> {
        let zero = vec![0.0; self.n];
        let mut low = hint.map_or(zero.clone(), <[f64]>::to_vec);
        let low = if self.newton(&mut low, None, 40) { Some(low) } else { self.settle(&zero) };
        let mut all: Vec<Vec<f64>> = low.into_iter().collect();
        if !self.fet.is_empty() {
            let forced = |f: &Fet| Fet { forced: true, ..*f };
            let on = Circuit { fet: self.fet.iter().map(forced).collect(), ..self.clone() };
            let mut high = all.first().unwrap_or(&zero).clone();
            if (on.newton(&mut high, None, 40) || on.settle(&zero).map(|v| high = v).is_some())
                && let Some(v) = {
                    let mut v = high.clone();
                    if self.newton(&mut v, None, 40) { Some(v) } else { self.settle(&high) }
                }
                && all.iter().all(|w| w.iter().zip(&v).any(|(a, b)| (a - b).abs() > 1e-3))
            {
                all.push(v);
            }
        }
        all
    }

    /// Ohms of small changes between two nodes: a gate that has more than some megohms to its source floats.
    fn ohms(&self, v: &[f64], a: usize, b: usize) -> f64 {
        if a == b {
            return 0.0;
        }
        let n = self.n - 1;
        let mut rows = Vec::new();
        self.rows(v, None, &mut rows);
        for k in 1..=n {
            rows[(k - 1) * (n + 1) + n] = if k == a {
                1.0
            } else if k == b {
                -1.0
            } else {
                0.0
            };
        }
        if !solve(&mut rows, n) {
            return 0.0;
        }
        let at = |k: usize| if k == 0 { 0.0 } else { rows[(k - 1) * (n + 1) + n] };
        at(a) - at(b)
    }
}

// ---------------------------------------------------------------- every state

/// What may differ from the circuit as it is drawn.
#[derive(Clone, Default)]
struct Case {
    pressed: bool,
    /// Thresholds as a share of what the source says, for all transistors or for one.
    vto: BTreeMap<usize, f64>,
    /// Transistors whose gate nobody holds conduct.
    floating: bool,
    /// Supplies are on, at 0 V or not there at all.
    supplies: bool,
    /// Diodes without a voltage of their own.
    ideal: bool,
    /// Zeners that let nothing through below their voltage.
    sharp: bool,
    /// Pins of controllers and gates give 1.1 times 3.3 V at most, whatever their supply has.
    capped: bool,
    /// Relays conduct without a current in the coil.
    stuck: bool,
    /// Capacitors are wires.
    caps: bool,
    /// No program moves a pin all the time.
    still: bool,
    /// Only ordinary ways: without protection diodes and resistors inside of chips and without transistors whose gate
    /// hangs in the air.
    drawn: bool,
    /// Transistors without the diode inside.
    plain: bool,
    /// These transistors never conduct.
    asleep: BTreeSet<usize>,
    /// Chips without a supply can pull down.
    dead: bool,
    /// A gate holds its output low while an input is low, without a supply as well.
    obeys: bool,
    /// Outputs of chips have no resistance.
    firm: bool,
    /// Analog inputs can give what their chip has.
    outs: bool,
    /// An N channel may conduct as soon as its gate is high enough above ground, wherever its source is.
    loose: bool,
    /// A transistor that conducts may as well not: nothing is counted that it pulls down.
    lazy: bool,
    /// What comes through a transistor, a contact or a regulator is as much as before it, whatever hangs on it.
    giving: bool,
    /// The same for diodes.
    lifting: bool,
    /// Everything leaks much more, so that a transient ends soon.
    wet: bool,
    /// Somebody measures this net against the ground of its board, with 10 Mohm.
    meter: Option<usize>,
    /// This wire of the cable is broken.
    broken: Option<usize>,
    /// These transistors always conduct, whatever their gates say.
    shorted: BTreeSet<usize>,
    /// This part is not there, or its ends touch.
    gone: Option<usize>,
    bridged: Option<usize>,
}

/// Something that has several states of its own.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Free {
    /// Low, high, let go: a pin of a controller or the output of a gate.
    Pin(usize, usize),
    /// Low or let go.
    Low(usize),
    Contact(usize),
    Enabled(usize),
    Closed(usize),
    Pull(usize),
    /// Conducts as its gate says, or not at all.
    Idle(usize),
    /// An analog input that gives something.
    Out(usize),
    /// All supplies are on, or one of these is at 0 V, or is not there.
    Off,
}

impl Free {
    fn states(&self, m: &Machine) -> usize {
        match self {
            Free::Pin(..) => 3,
            Free::Off => 1 + 2 * m.supplies().count(),
            _ => 2,
        }
    }
}

/// States for which no voltages were found: the truth may be worse than what is told.
static UNSOLVED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static SOLVED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

struct Worst {
    /// The lowest voltage in any state.
    low: f64,
    volts: f64,
    state: Vec<usize>,
    at: Vec<f64>,
    forced: BTreeSet<usize>,
    /// The pin that moves, by its place in the state.
    moved: Option<usize>,
}

impl Machine {
    /// The node of each net, and how many there are.
    fn nodes(&self, broken: Option<usize>) -> (Vec<usize>, usize) {
        let mut of: Vec<usize> = (0..self.nets.len()).collect();
        let join = |a: usize, b: usize, of: &mut Vec<usize>| {
            let (x, y) = (of[a], of[b]);
            of.iter_mut().filter(|k| **k == y).for_each(|k| *k = x);
        };
        for (i, (a, b)) in self.wires.iter().enumerate() {
            if Some(i) != broken {
                join(*a, *b, &mut of);
            }
        }
        let ground = self.nets.iter().position(|n| n.board == 0 && n.ground()).map(|g| of[g]);
        let mut names: Vec<usize> = Vec::from_iter(ground);
        if names.is_empty() {
            names.push(usize::MAX);
        }
        let nodes = of
            .iter()
            .map(|k| {
                names.iter().position(|n| n == k).unwrap_or_else(|| {
                    names.push(*k);
                    names.len() - 1
                })
            })
            .collect();
        (nodes, names.len())
    }

    fn supplies(&self) -> impl Iterator<Item = usize> {
        (0..self.parts.len()).filter(|i| matches!(self.parts[*i].kind, Supply(_) | Battery(_) | Minus(_)))
    }

    fn free(&self, case: &Case) -> Vec<Free> {
        let mut all = Vec::from_iter(case.supplies.then_some(Free::Off));
        for (i, p) in self.parts.iter().enumerate() {
            match p.kind {
                Mcu => all.extend((1..p.pins.len()).map(|k| Free::Pin(i, k))),
                And => all.push(Free::Pin(i, 2)),
                Drain => all.push(Free::Low(i)),
                Key => all.push(Free::Contact(i)),
                Reg(_) => all.push(Free::Enabled(i)),
                Relay => all.push(Free::Closed(i)),
                Pulled => all.push(Free::Pull(i)),
                Nfet(_) | Pfet(_) if case.lazy => all.push(Free::Idle(i)),
                Adc if case.outs => all.push(Free::Out(i)),
                _ => {}
            }
        }
        all
    }

    fn circuit(&self, case: &Case, free: &[Free], state: &[usize], nodes: &[usize], n: usize) -> Circuit {
        let ground_of = |b: usize| self.nets.iter().position(|x| x.board == b && x.ground()).map_or(0, |g| nodes[g]);
        let on_first = |k: usize| (0..self.nets.len()).any(|i| nodes[i] == k && self.nets[i].board == 0);
        let air = (0..n).map(|k| ground_of(usize::from(!on_first(k)))).enumerate().map(|(k, g)| if g == k { 0 } else { g });
        let mut c = Circuit { n, air: air.collect(), leak: if case.wet { WET } else { LEAK }, ..Circuit::default() };
        if let Some(net) = case.meter {
            c.res.push((nodes[net], ground_of(self.nets[net].board), 1e-7));
        }
        let of = |f: Free| free.iter().position(|x| *x == f).map(|i| state[i]);
        // Some millivolts are left of the voltage of an ideal one.
        let dio = |a: usize, k: usize, is: f64, n: f64, bv: f64| Dio {
            ends: (a, k),
            is: is.max(1e-15),
            n: if case.ideal { 0.03 } else { n },
            bv,
            corner: if case.sharp { 0.002 } else { 0.05 },
            gives: case.lifting,
        };
        let contact = |c: &mut Circuit, a: usize, b: usize, siemens: f64| match case.giving {
            true => c.fet.push(Fet { p: false, pins: [a, 0, b], vto: 1.0, forced: true, gives: true }),
            false => c.res.push((a, b, siemens)),
        };
        for (i, p) in self.parts.iter().enumerate() {
            let at: Vec<usize> = p.pins.iter().map(|k| nodes[*k]).collect();
            // The ground of the board, for those whose pin is not written down.
            let ground = self.nets.iter().position(|n| n.board == p.board && n.ground()).map_or(0, |g| nodes[g]);
            if case.bridged == Some(i) {
                c.res.push((at[0], at[1], 100.0));
                continue;
            }
            if case.gone == Some(i) {
                continue;
            }
            let clamps = |c: &mut Circuit, pin: usize, supply: usize| {
                if case.drawn {
                    return;
                }
                c.dio.push(dio(pin, supply, 1e-13, 1.0, 0.0));
                c.dio.push(dio(ground, pin, 1e-13, 1.0, 0.0));
            };
            match p.kind {
                Supply(v) | Battery(v) | Minus(v) => {
                    let place = self.supplies().position(|k| k == i).unwrap();
                    let g = if case.firm { 1e4 } else { 10.0 };
                    match of(Free::Off).filter(|s| *s > 0 && (s - 1) / 2 == place) {
                        None => c.src.push((at[0], at[1], v, g)),
                        Some(s) if s % 2 == 1 => c.src.push((at[0], at[1], 0.0, g)),
                        _ => {}
                    }
                }
                Mcu => {
                    for k in 1..at.len() {
                        clamps(&mut c, at[k], at[0]);
                        let g = if case.firm { 1e3 } else { 1.0 / 40.0 };
                        match of(Free::Pin(i, k)).unwrap() {
                            1 if case.capped => c.src.push((at[k], ground, 3.63, g)),
                            0 => c.res.push((at[k], ground, g)),
                            1 => c.res.push((at[k], at[0], g)),
                            _ => {}
                        }
                    }
                }
                Res(o) | Load(o) => c.res.push((at[0], at[1], 1.0 / o)),
                Diode => c.dio.push(dio(at[0], at[1], 1e-14, 1.0, 0.0)),
                Led => c.dio.push(if case.ideal {
                    dio(at[0], at[1], 1e-14, 1.0, 0.0)
                } else {
                    Dio { is: 1.8e-22, ..dio(at[0], at[1], 0.0, 1.66, 0.0) }
                }),
                Zener(v) => c.dio.push(dio(at[0], at[1], 1e-14, 1.0, v)),
                Nfet(vto) | Pfet(vto) => {
                    let p = matches!(p.kind, Pfet(_));
                    let vto = vto * case.vto.get(&i).or(case.vto.get(&usize::MAX)).unwrap_or(&1.0);
                    if of(Free::Idle(i)) != Some(1) && !case.asleep.contains(&i) {
                        c.fet.push(Fet { p, pins: [at[0], at[1], at[2]], vto, forced: case.shorted.contains(&i), gives: case.giving });
                    }
                    let (a, k) = if p { (at[0], at[2]) } else { (at[2], at[0]) };
                    if !case.plain {
                        c.dio.push(dio(a, k, 1e-12, 1.0, 0.0));
                    }
                }
                Button(closed) => {
                    for (k, closed) in closed.iter().enumerate() {
                        if *closed != case.pressed {
                            c.res.push((at[2 * k], at[2 * k + 1], 20.0));
                        }
                    }
                }
                Key => {
                    if of(Free::Contact(i)) == Some(1) {
                        contact(&mut c, at[0], at[1], 20.0);
                    }
                }
                And => {
                    (0..3).for_each(|k| clamps(&mut c, at[k], at[3]));
                    let g = if case.firm { 1e3 } else { 1.0 / 23.0 };
                    match of(Free::Pin(i, 2)).unwrap() {
                        1 if case.capped => c.src.push((at[2], ground, 3.63, g)),
                        0 => c.res.push((at[2], ground, 1.0 / 23.0)),
                        1 => c.res.push((at[2], at[3], g)),
                        _ => {}
                    }
                }
                Drain => {
                    if of(Free::Low(i)) == Some(0) {
                        c.res.push((at[0], ground, 1.0 / 23.0));
                    }
                }
                Reg(v) => {
                    if of(Free::Enabled(i)) == Some(1) {
                        match case.giving {
                            true => c.dio.push(Dio { n: 0.03, gives: true, ..dio(at[0], at[1], 1e-14, 0.03, 0.0) }),
                            false => c.reg.push((at[0], at[1], v)),
                        }
                    }
                }
                Relay => {
                    c.res.push((at[0], at[1], 1.0 / 70.0));
                    if of(Free::Closed(i)) == Some(1) {
                        contact(&mut c, at[2], at[3], 10.0);
                    }
                }
                Cap => {
                    if case.caps {
                        contact(&mut c, at[0], at[1], 10.0);
                    }
                }
                Adc => {
                    clamps(&mut c, at[0], at[1]);
                    if of(Free::Out(i)) == Some(1) {
                        c.res.push((at[0], at[1], if case.firm { 1e3 } else { 1.0 / 40.0 }));
                    }
                }
                Pulled => {
                    clamps(&mut c, at[0], at[1]);
                    if of(Free::Pull(i)) == Some(1) && !case.drawn {
                        c.res.push((at[0], at[1], 1.0 / 45e3));
                    }
                }
            }
        }
        c
    }

    /// Whether chips, regulators and relays can be in this state with these voltages.
    fn agrees(&self, case: &Case, free: &[Free], state: &[usize], nodes: &[usize], c: &Circuit, v: &[f64]) -> bool {
        // Below 1.2 V no chip does anything, from 1.6 V on it does what its datasheet says.
        free.iter().zip(state).all(|(f, s)| match f {
            Free::Pin(i, k) => {
                let p = &self.parts[*i];
                let ground = self.nets.iter().position(|n| n.board == p.board && n.ground()).map_or(0, |g| nodes[g]);
                let at = |k: usize| v[nodes[p.pins[k]]] - v[ground];
                if p.kind == Mcu {
                    return *s == 2 || at(0) > 1.2 || (*s == 0 && case.dead);
                }
                debug_assert_eq!(*k, 2);
                let supply = at(3);
                let open = |k: usize| case.floating && c.ohms(v, nodes[p.pins[k]], ground) > FLOATS;
                let low = [0, 1].iter().any(|k| at(*k) < 0.8 && !open(*k));
                let high = [0, 1].iter().all(|k| at(*k) > 2.0 && !open(*k));
                match s {
                    0 => (supply > 1.2 || case.obeys) && !high || case.dead,
                    1 => supply > 1.2 && !low,
                    _ => supply < 1.6 && !(case.obeys && low),
                }
            }
            Free::Low(i) => {
                let p = &self.parts[*i];
                *s == 1 || case.dead || v[nodes[p.pins[1]]] > 1.2
            }
            Free::Enabled(i) => {
                let node = nodes[self.parts[*i].pins[2]];
                let floats = case.floating && c.ohms(v, node, 0) > FLOATS;
                floats || (*s == 1) == (v[node] > 1.0)
            }
            // It closes from three quarters of its 5 V on and stays closed down to a tenth.
            Free::Closed(i) => {
                let p = &self.parts[*i];
                let coil = (v[nodes[p.pins[0]]] - v[nodes[p.pins[1]]]).abs();
                case.stuck || if *s == 1 { coil > 0.5 } else { coil < 3.75 }
            }
            Free::Contact(_) | Free::Pull(_) | Free::Idle(_) | Free::Out(_) | Free::Off => true,
        })
    }

    /// The highest voltage of each net against the ground of its board, over all states.
    fn truth(&self, case: &Case) -> Vec<Worst> {
        let (nodes, n) = self.nodes(case.broken);
        let free = self.free(case);
        let grounds: Vec<usize> = (self.nets.iter())
            .map(|net| self.nets.iter().position(|g| g.board == net.board && g.ground()).map_or(0, |g| nodes[g]))
            .collect();
        let mut worst: Vec<Worst> = self
            .nets
            .iter()
            .map(|_| Worst { low: f64::INFINITY, volts: 0.0, state: vec![], at: vec![], forced: BTreeSet::new(), moved: None })
            .collect();
        let count: usize = free.iter().map(|f| f.states(self)).product();
        // So many are enough: more than that have only a few machines, and those are taken at random.
        let most = 6000;
        let mut r = Random::new(count as u64);
        let mut last: Option<Vec<f64>> = None;
        for index in 0..count.min(most) {
            let mut k = if count > most { r.below(count) } else { index };
            let state: Vec<usize> = free
                .iter()
                .map(|f| {
                    let s = k % f.states(self);
                    k /= f.states(self);
                    s
                })
                .collect();
            let mut todo = vec![BTreeSet::new()];
            if case.loose {
                // The proof begins with all of them open.
                todo.push((0..self.parts.len()).filter(|i| matches!(self.parts[*i].kind, Nfet(_))).collect());
            }
            let mut done: Vec<BTreeSet<usize>> = Vec::new();
            while let Some(forced) = todo.pop() {
                let mut with = case.clone();
                (if case.drawn { &mut with.asleep } else { &mut with.shorted }).extend(forced.iter().copied());
                let c = self.circuit(&with, &free, &state, &nodes, n);
                let found = c.states(last.as_deref());
                last = found.first().cloned().or(last);
                let count = if found.is_empty() { &UNSOLVED } else { &SOLVED };
                count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                for v in found {
                    let gate_of = |i: usize| nodes[self.parts[i].pins[1]];
                    if case.loose {
                        let shut = |i: &usize| {
                            let g = gate_of(*i);
                            matches!(self.parts[*i].kind, Nfet(vto) if v[g] <= 0.51 * vto) && !(case.floating && c.ohms(&v, g, 0) > FLOATS)
                        };
                        let less: BTreeSet<usize> = forced.iter().copied().filter(|i| case.shorted.contains(i) || !shut(i)).collect();
                        if less != forced {
                            if !done.contains(&less) && !todo.contains(&less) {
                                todo.push(less);
                            }
                            continue;
                        }
                    }
                    if case.drawn {
                        let air = |i: &usize| {
                            let (gate, source) = (gate_of(*i), nodes[self.parts[*i].pins[2]]);
                            c.ohms(&v, gate, 0).min(c.ohms(&v, gate, source)) > FLOATS
                        };
                        let fets = (0..self.parts.len()).filter(|i| matches!(self.parts[*i].kind, Nfet(_) | Pfet(_)));
                        let more: BTreeSet<usize> = fets.filter(air).chain(forced.iter().copied()).collect();
                        if more != forced {
                            if !done.contains(&more) && !todo.contains(&more) {
                                todo.push(more);
                            }
                            continue;
                        }
                    }
                    if case.floating || case.loose {
                        let mut more = forced.clone();
                        for (i, p) in self.parts.iter().enumerate() {
                            let (Nfet(vto) | Pfet(vto)) = p.kind else { continue };
                            let gate = nodes[p.pins[1]];
                            let loose = case.loose && matches!(p.kind, Nfet(_)) && v[gate] > 0.51 * vto;
                            let held = || c.ohms(&v, gate, 0).min(c.ohms(&v, gate, nodes[p.pins[2]]));
                            if loose || case.floating && held() > FLOATS {
                                more.insert(i);
                            }
                        }
                        if more != forced && !done.contains(&more) && !todo.contains(&more) {
                            todo.push(more);
                        }
                    }
                    if !self.agrees(case, &free, &state, &nodes, &c, &v) {
                        continue;
                    }
                    for (net, w) in worst.iter_mut().enumerate() {
                        let u = v[nodes[net]] - v[grounds[net]];
                        w.low = w.low.min(u);
                        // Below ground is not dead either.
                        let u = u.abs();
                        if u > w.volts + 1e-9 {
                            *w = Worst { low: w.low, volts: u, state: state.clone(), at: v.clone(), forced: forced.clone(), moved: None };
                        }
                    }
                }
                done.push(forced);
            }
        }
        if self.moves && !case.still && !case.caps {
            self.moved(case, &free, (&nodes, n), &grounds, &mut worst);
        }
        worst
    }

    /// The capacitors, as nodes.
    fn charged(&self, case: &Case, nodes: &[usize]) -> Vec<(usize, usize)> {
        let there = |i: &usize| self.parts[*i].kind == Cap && case.gone != Some(*i) && case.bridged != Some(*i);
        let ends = |i: usize| (nodes[self.parts[i].pins[0]], nodes[self.parts[i].pins[1]]);
        (0..self.parts.len()).filter(there).map(ends).collect()
    }

    /// What a pin that a program moves all the time makes for good, through capacitors and diodes: the mean of a period
    /// once all periods are alike. The other parts stay in one state, those that are worst for some net and a few more.
    fn moved(&self, case: &Case, free: &[Free], (nodes, n): (&[usize], usize), grounds: &[usize], worst: &mut [Worst]) {
        let caps = self.charged(case, nodes);
        let of_controller = |f: &usize| matches!(free[*f], Free::Pin(i, _) if self.parts[i].kind == Mcu);
        let pins: Vec<usize> = (0..free.len()).filter(of_controller).collect();
        if caps.is_empty() {
            return;
        }
        let mut states: BTreeSet<Vec<usize>> = worst.iter().map(|w| w.state.clone()).filter(|s| s.len() == free.len()).collect();
        let mut r = Random::new(caps.len() as u64);
        (0..4).for_each(|_| _ = states.insert(free.iter().map(|f| r.below(f.states(self))).collect()));
        for pin in pins {
            let still: BTreeSet<Vec<usize>> =
                states.iter().map(|s| s.iter().enumerate().map(|(i, x)| if i == pin { 0 } else { *x }).collect()).collect();
            for low in still {
                let high: Vec<usize> = low.iter().enumerate().map(|(i, x)| if i == pin { 1 } else { *x }).collect();
                let halves = [&low, &high].map(|state| self.circuit(case, free, state, nodes, n));
                let [first, second] = &halves;
                let whole = period(first.clone(), second, &caps);
                for v in whole.states(None) {
                    let ends = [v[..n].to_vec(), [&[0.0], &v[n..]].concat()];
                    let agrees = |state: &[usize], half: usize| self.agrees(case, free, state, nodes, &halves[half], &ends[half]);
                    if !agrees(&low, 0) || !agrees(&high, 1) {
                        continue;
                    }
                    let mean: Vec<f64> = ends[0].iter().zip(&ends[1]).map(|(a, b)| (a + b) / 2.0).collect();
                    for (net, w) in worst.iter_mut().enumerate() {
                        let u = mean[nodes[net]] - mean[grounds[net]];
                        w.low = w.low.min(u);
                        if u.abs() > w.volts + 1e-9 {
                            let (state, at) = (high.clone(), mean.clone());
                            *w = Worst { low: w.low, volts: u.abs(), state, at, forced: BTreeSet::new(), moved: Some(pin) };
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------- in ngspice

impl Machine {
    /// What ngspice calls the nodes.
    fn named(&self, nodes: &[usize], n: usize) -> Vec<String> {
        let mut names = vec![String::new(); n];
        for (net, node) in nodes.iter().enumerate() {
            if names[*node].is_empty() || self.nets[net].board == 0 {
                names[*node] = format!("{}_{}", BOARDS[self.nets[net].board].0, self.nets[net].name.to_lowercase());
            }
        }
        names[0] = "0".into();
        names
    }

    /// The same circuit in motion: this pin changes all the time between ground and what its chip has, and the mean counts.
    fn moving_deck(&self, case: &Case, state: &[usize], pin: usize) -> String {
        let (nodes, n) = self.nodes(case.broken);
        let names = self.named(&nodes, n);
        let Free::Pin(chip, k) = self.free(case)[pin] else { panic!("only a pin moves") };
        let let_go: Vec<usize> = state.iter().enumerate().map(|(i, x)| if i == pin { 2 } else { *x }).collect();
        let still = self.deck(case, &let_go, &BTreeSet::new(), None);
        let mut s = still.split(".control").next().unwrap().to_string();
        for (i, (a, b)) in self.charged(case, &nodes).iter().enumerate() {
            s += &format!("C{i} {} {} {FARADS:e}\n", names[*a], names[*b]);
        }
        let of = |pin: usize| &names[nodes[self.parts[chip].pins[pin]]];
        s += &format!("Vclock clock 0 pulse(0 1 0 5n 5n {:e} {:e})\n", HALF - 5e-9, 2.0 * HALF);
        s += &format!("Bmoves moves 0 V=v(clock)*v({})\nRmoves moves {} 40\n", of(0), of(k));
        s += &format!(".control\ntran 50n {:e} 0 100n\n", 1500.0 * 2.0 * HALF);
        for (i, name) in names.iter().enumerate().skip(1) {
            let (from, to) = (1450.0 * 2.0 * HALF, 1500.0 * 2.0 * HALF);
            s += &format!("meas tran m{i} avg v({name}) from={from:e} to={to:e}\necho \"v({name}) = $&m{i}\"\n");
        }
        s + "quit\n.endc\n.end\n"
    }

    /// This state as a netlist. Pins of chips are resistors to their supply or to ground.
    fn deck(&self, case: &Case, state: &[usize], forced: &BTreeSet<usize>, guess: Option<&[f64]>) -> String {
        let (nodes, n) = self.nodes(case.broken);
        let free = self.free(case);
        let mut with = case.clone();
        with.shorted.extend(forced.iter().copied());
        let c = self.circuit(&with, &free, state, &nodes, n);
        let names = self.named(&nodes, n);
        let mut s = String::from("stop\n.options temp=25 tnom=25 gmin=1e-15 abstol=1e-13 reltol=1e-6 vntol=1e-9 itl1=2000\n");
        for (i, (a, b, g)) in c.res.iter().enumerate() {
            s += &format!("R{i} {} {} {}\n", names[*a], names[*b], 1.0 / g);
        }
        for (i, (p, m, v, g)) in c.src.iter().enumerate() {
            s += &format!("V{i} s{i} {} {v}\nRS{i} s{i} {} {}\n", names[*m], names[*p], 1.0 / g);
        }
        for (i, Dio { ends: (a, k), is, n, bv, .. }) in c.dio.iter().enumerate() {
            let (a, k) = (&names[*a], &names[*k]);
            s += &format!("D{i} {a} {k} d{i}\n.model d{i} d is={is:e} n={n} rs=0.01\n");
            if *bv > 0.0 {
                // Breakdown as docs/CIRCUIT has it: `rbv` 1 ohm, a corner of 50 mV.
                s += &format!("BZ{i} {k} {a} I=0.05*ln(1+exp(min(max((v({k})-v({a})-{bv})/0.05,-60),600)))\n");
            }
        }
        for (i, f) in c.fet.iter().enumerate() {
            let [d, g, q] = f.pins.map(|k| names[k].as_str());
            if f.forced {
                s += &format!("RF{i} {d} {q} 0.01\n");
            } else {
                let (kind, vto) = if f.p { ("pmos", -f.vto) } else { ("nmos", f.vto) };
                s += &format!("M{i} {d} {g} {q} {q} m{i}\n.model m{i} {kind} level=1 vto={vto} kp=40 is=1e-30\n");
            }
        }
        for (i, (a, b, v)) in c.reg.iter().enumerate() {
            let (a, b) = (&names[*a], &names[*b]);
            let part = |over: &str, ohms: f64| format!("(0.002*ln(1+exp(min(max(({over})/0.002,-60),600)))/{ohms}+1e-15)");
            let (x, y) = (part(&format!("{v}-v({b})"), 0.02), part(&format!("v({a})-v({b})"), 0.3));
            s += &format!("B{i} {a} {b} I={x}*{y}/({x}+{y})\n");
        }
        for (k, name) in names.iter().enumerate().skip(1) {
            s += &format!("RL{k} {name} {} {:e}\n", names[c.air[k]], 1.0 / c.leak);
            if let Some(v) = guess {
                s += &format!(".nodeset v({name})={}\n", v[k]);
            }
        }
        s += ".control\nop\n";
        names.iter().skip(1).for_each(|name| s += &format!("print v({name})\n"));
        s + "quit\n.endc\n.end\n"
    }
}

/// Voltages of all nodes but ground, in their order.
fn ngspice(deck: &str, file: &Path) -> Option<Vec<f64>> {
    std::fs::write(file, deck).unwrap();
    let out = Command::new("ngspice").arg("-b").arg(file).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let found: Vec<f64> = (text.lines().filter(|l| l.starts_with("v(") && l.contains(" = ")))
        .filter_map(|l| l.split(" = ").nth(1)?.trim().parse().ok())
        .collect();
    (found.len() == deck.matches("print v(").count() + deck.matches("echo \"v(").count()).then_some(found)
}

// ---------------------------------------------------------------- machines nobody has thought of

const OHMS: [f64; 9] = [22.0, 100.0, 1e3, 1e3, 4.7e3, 1e4, 1e4, 1e5, 1e6];

/// `core`: contacts, transistors, resistors, diodes, controllers, supplies, cables. `chips`: with
/// gates, regulators and relays besides. `all`: with everything of which the proof knows less.
fn random(profile: &str, seed: u64) -> Machine {
    let mut r = Random::new(seed);
    let mut m = Machine::default();
    let main = r.pick(&[5.0, 12.0, 12.0, 24.0, 24.0]);
    m.net(0, "GND");
    m.volts(0, "V", main);
    m.volts(0, "V3", 3.3);
    m.add(0, Supply(main), "V GND");
    m.add(0, Supply(3.3), "V3 GND");
    if r.chance(35) {
        m.volts(0, "V5", 5.0);
        m.add(0, Supply(5.0), "V5 GND");
    }
    if r.chance(40) {
        m.volts(0, "OUT", main);
    } else {
        m.net(0, "OUT");
    }
    m.add(0, Mcu, "V3 P0 P1 P2");
    let two = r.chance(35);
    if two {
        m.net(1, "GND");
        if r.chance(94) {
            m.wire("GND", "GND");
        }
        if r.chance(35) {
            let v = r.pick(&[5.0, 12.0, 3.3]);
            m.volts(1, "VP", v);
            m.add(1, Supply(v), "VP GND");
        }
    }
    let chips = profile != "core";
    match r.below(if chips { 15 } else { 10 }) {
        0..=2 => wild(&mut m, &mut r, two),
        3 => supply_contact(&mut m, &mut r, two),
        4 | 5 => rail(&mut m, &mut r, two),
        6 => held_down(&mut m, &mut r, two),
        7 => diodes(&mut m, &mut r, two),
        8 => two_channels(&mut m, &mut r),
        9 => latch(&mut m, &mut r, two),
        10 => regulator(&mut m, &mut r, two),
        11 => relay(&mut m, &mut r, two),
        12 | 13 => gate(&mut m, &mut r, two),
        _ => wild(&mut m, &mut r, two),
    }
    if m.button().is_none() {
        contact(&mut m, &mut r, two);
    }
    if r.chance(70) {
        let ohms = r.pick(&[10.0, 100.0, 1e3, 1e4]);
        m.add(0, Load(ohms), "OUT GND");
    }
    let moves = ["moves", "pulses"].contains(&profile);
    for _ in 0..r.pick(&[0, 0, 1, 1, 2, 2, 3, 4]) {
        change(&mut m, &mut r, if moves { "all" } else { profile });
    }
    m.moves = moves;
    match profile {
        "moves" => (0..r.pick(&[1, 1, 2])).for_each(|i| pump(&mut m, &mut r, i)),
        "pulses" => dose(&mut m, &mut r),
        _ => {}
    }
    // Pins that nobody uses only make more states.
    let used: Vec<usize> =
        m.parts.iter().filter(|p| p.kind != Mcu).flat_map(|p| p.pins.clone()).chain(m.wires.iter().map(|w| w.0)).collect();
    m.parts.iter_mut().filter(|p| p.kind == Mcu).for_each(|p| {
        let rest: Vec<usize> = p.pins[1..].iter().copied().filter(|n| used.contains(n)).collect();
        p.pins.truncate(1);
        p.pins.extend(rest);
    });
    m
}

/// The button: in the wire to one pin of any part, or between two nets.
fn contact(m: &mut Machine, r: &mut Random, two: bool) {
    let kind = r.pick(&BUTTONS);
    let on = usize::from(two && r.chance(70));
    let mut pins = Vec::new();
    for (k, closed) in kind.iter().enumerate() {
        let pair = if *closed {
            let candidates: Vec<(usize, usize)> = (m.parts.iter().enumerate())
                .filter(|(_, p)| p.board == 0 && !matches!(p.kind, Mcu | Supply(_)))
                .flat_map(|(i, p)| (0..p.pins.len()).map(move |k| (i, k)))
                .collect();
            if candidates.is_empty() {
                return;
            }
            let (part, pin) = r.pick(&candidates);
            let was = m.parts[part].pins[pin];
            let new = m.net(0, &format!("S{k}"));
            m.parts[part].pins[pin] = new;
            [was, new]
        } else {
            let nets: Vec<usize> = (0..m.nets.len()).filter(|n| m.nets[*n].board == 0 && m.nets[*n].volts.is_none()).collect();
            [r.pick(&nets), m.net(0, "GND")]
        };
        for (end, net) in pair.into_iter().enumerate() {
            pins.push(if on == 0 { net } else { away(m, net, &format!("L{k}{end}")) });
        }
    }
    m.parts.push(Part { board: on, kind: Button(kind), pins });
}

/// The net of the other board that a wire joins with this one of the first.
fn away(m: &mut Machine, net: usize, name: &str) -> usize {
    if let Some(w) = m.wires.iter().find(|w| w.0 == net) {
        return w.1;
    }
    if m.nets[net].ground() || m.wires.len() == 8 {
        return m.net(1, "GND");
    }
    let new = m.net(1, name);
    m.nets[new].volts = m.nets[net].volts;
    m.wires.push((net, new));
    new
}

/// A contact from one net to another, on the panel if there is one.
fn button(m: &mut Machine, r: &mut Random, two: bool, kind: &'static [bool], nets: &str) {
    let on = usize::from(two && r.chance(80));
    let ends: Vec<usize> = nets.split_whitespace().map(|n| m.net(0, n)).collect();
    let pins = ends.iter().enumerate().map(|(k, n)| if on == 0 { *n } else { away(m, *n, &format!("L{k}")) }).collect();
    m.parts.push(Part { board: on, kind: Button(kind), pins });
}

fn vto(r: &mut Random) -> f64 {
    r.pick(&[1.0, 1.2, 1.4, 1.4, 2.5])
}

/// The contact in the supply itself.
fn supply_contact(m: &mut Machine, r: &mut Random, two: bool) {
    button(m, r, two, &[true], "V OUT");
    if r.chance(60) {
        let (a, b) = (r.pick(&[1e3, 1e4, 1e5]), r.pick(&[1e3, 1e4]));
        m.add(0, Res(a), "OUT P0");
        if r.chance(60) {
            m.add(0, Res(b), "P0 GND");
        }
    }
    if r.chance(40) {
        m.add(0, Diode, "OUT V");
    }
}

/// The usual switch of a rail: a P channel that an N channel turns on.
fn rail(m: &mut Machine, r: &mut Random, two: bool) {
    let (p, n) = (vto(r), vto(r));
    m.add(0, Pfet(p), "OUT A V");
    m.add(0, Res(r.pick(&[1e4, 1e5])), "V A");
    m.add(0, Nfet(n), "B C GND");
    m.add(0, Res(r.pick(&[100.0, 1e3, 1e4])), "P0 C");
    m.add(0, Res(r.pick(&[1e4, 1e5])), "C GND");
    match r.below(3) {
        0 => {
            m.add(0, Res(r.pick(&[1e3, 1e4])), "A D");
            button(m, r, two, &[true], "D B");
        }
        _ => button(m, r, two, &[true], "A B"),
    }
    if r.chance(40) {
        m.add(0, Zener(r.pick(&[5.1, 12.0])), "A V");
    }
    light(m, r, "C");
}

/// Now and then a light with its resistor tells that a net is on.
fn light(m: &mut Machine, r: &mut Random, net: &str) {
    if r.chance(20) {
        m.add(0, Led, &format!("{net} H"));
        m.add(0, Res(r.pick(&[100.0, 1e3, 4.7e3])), "H GND");
    }
}

/// The contact holds a gate down.
fn held_down(m: &mut Machine, r: &mut Random, two: bool) {
    let (p, n) = (vto(r), vto(r));
    m.add(0, Pfet(p), "OUT A V");
    m.add(0, Res(r.pick(&[1e4, 1e5])), "V A");
    m.add(0, Nfet(n), "A C GND");
    m.add(0, Res(r.pick(&[1e3, 1e4])), "P0 C");
    if r.chance(50) {
        m.add(0, Res(1e5), "C GND");
    }
    // Several buttons on one line stand behind a diode each, or behind a light that says which.
    let line = match r.below(10) {
        0 | 1 => "C X",
        2 => "C  X",
        _ => "",
    };
    if !line.is_empty() {
        m.add(0, if line.len() == 3 { Diode } else { Led }, line);
    }
    button(m, r, two, &[false], if line.is_empty() { "C GND" } else { "X GND" });
    light(m, r, "C");
}

/// Holds itself: the net that is switched keeps its switch on.
fn latch(m: &mut Machine, r: &mut Random, two: bool) {
    let (p, n) = (vto(r), vto(r));
    m.add(0, Pfet(p), "OUT A V");
    m.add(0, Res(r.pick(&[1e4, 1e5])), "V A");
    m.add(0, Nfet(n), "A C GND");
    m.add(0, Res(r.pick(&[1e4, 1e5])), "C GND");
    let feeds = r.pick(&[1e3, 1e4, 1e5]);
    if r.chance(50) {
        m.add(0, Res(feeds), "OUT C");
        button(m, r, two, &[false], "C GND");
    } else {
        m.add(0, Res(feeds), "OUT D");
        button(m, r, two, &[true], "D C");
    }
    if r.chance(50) {
        m.add(0, Key, "V3 E");
        m.add(0, Res(1e3), "E C");
    } else {
        m.add(0, Res(r.pick(&[1e3, 1e4])), "P0 C");
    }
}

/// Several supplies that feed one net through diodes.
fn diodes(m: &mut Machine, r: &mut Random, two: bool) {
    button(m, r, two, &[true], "V A");
    if r.chance(50) {
        m.add(0, Diode, "A OUT");
    } else {
        m.add(0, Res(r.pick(&OHMS)), "A E");
        m.add(0, Diode, "E OUT");
    }
    for k in 0..1 + r.below(2) {
        let from = r.pick(&["V3", "P0", "P1", "V"]);
        let mid = format!("F{k}");
        m.add(0, Res(r.pick(&OHMS)), &format!("{from} {mid}"));
        m.add(0, if r.chance(80) { Diode } else { Zener(3.3) }, &format!("{mid} OUT"));
    }
    m.add(0, Res(r.pick(&[100.0, 1e3, 1e4])), "OUT GND");
}

/// One contact in the supply and one at the gate.
fn two_channels(m: &mut Machine, r: &mut Random) {
    let (p, n) = (vto(r), vto(r));
    m.add(0, Pfet(p), "OUT A E");
    m.add(0, Res(1e4), "E A");
    m.add(0, Nfet(n), "B C GND");
    m.add(0, Res(1e3), "P0 C");
    m.add(0, Res(1e4), "C GND");
    m.add(0, Button(&[true, true]), "V E A B");
}

/// A gate of which one input is the line of the button.
fn gate(m: &mut Machine, r: &mut Random, two: bool) {
    let (p, n) = (vto(r), vto(r));
    m.add(0, Pfet(p), "OUT A V");
    m.add(0, Res(1e4), "V A");
    m.add(0, Nfet(n), "A C GND");
    m.add(0, And, "P0 B D V3");
    match r.below(3) {
        0 => m.add(0, Res(r.pick(&[100.0, 1e3])), "D C"),
        _ => {
            let c = m.net(0, "C");
            let d = m.net(0, "D");
            m.parts.iter_mut().flat_map(|p| &mut p.pins).filter(|k| **k == d).for_each(|k| *k = c);
        }
    }
    if r.chance(50) {
        m.add(0, Res(1e5), "C GND");
    }
    if r.chance(25) {
        m.add(0, Res(1e4), "V3 C");
    }
    m.add(0, Res(r.pick(&[1e3, 1e4])), "B GND");
    if r.chance(40) {
        m.add(0, Res(r.pick(&[1e4, 1e5])), "P1 B");
    }
    let from = r.pick(&["V3", "V3", "V3 "]);
    button(m, r, two, &[true], &format!("{from} B"));
}

/// A regulator whose enable pin the button takes away.
fn regulator(m: &mut Machine, r: &mut Random, two: bool) {
    let v = r.pick(&[3.3, 5.0]);
    m.nets.iter_mut().filter(|n| n.name == "OUT").for_each(|n| n.volts = n.volts.map(|_| v));
    m.add(0, Reg(v), "V OUT B");
    m.add(0, Res(r.pick(&[1e4, 1e5])), "B GND");
    match r.below(3) {
        0 => {
            m.add(0, Res(1e3), "P0 A");
            button(m, r, two, &[true], "A B");
        }
        1 => {
            m.add(0, Res(1e4), "P0 B");
            button(m, r, two, &[false], "B GND");
        }
        _ => button(m, r, two, &[true], "V3 B"),
    }
    light(m, r, "B");
}

/// A relay whose coil the button interrupts.
fn relay(m: &mut Machine, r: &mut Random, two: bool) {
    m.volts(0, "V5", 5.0);
    if !m.parts.iter().any(|p| p.kind == Supply(5.0) && p.board == 0) {
        m.add(0, Supply(5.0), "V5 GND");
    }
    m.add(0, Relay, "A B V OUT");
    m.add(0, Diode, "B A");
    m.add(0, Nfet(1.4), "B C GND");
    m.add(0, Res(1e3), "P0 C");
    m.add(0, Res(1e4), "C GND");
    button(m, r, two, &[true], "V5 A");
}

/// Transistors, resistors and diodes between any nets.
fn wild(m: &mut Machine, r: &mut Random, two: bool) {
    let free = ["OUT", "A", "B", "C", "D", "E"];
    let any = ["GND", "V", "V3", "OUT", "A", "B", "C", "D", "E", "P0", "P1", "P2"];
    for _ in 0..2 + r.below(4) {
        let p = r.chance(50);
        let source = if r.chance(65) { if p { "V" } else { "GND" } } else { r.pick(&any) };
        let gate = r.pick(&["A", "B", "C", "D", "E", "P0", "P1", "P2"]);
        let drain = r.pick(&free);
        let v = vto(r);
        let turned = r.chance(10);
        let kind = if p { Pfet(v) } else { Nfet(v) };
        m.add(0, kind, &if turned { format!("{source} {gate} {drain}") } else { format!("{drain} {gate} {source}") });
        if r.chance(75) {
            m.add(0, Res(r.pick(&[1e4, 1e5])), &format!("{gate} {}", if p { source } else { "GND" }));
        }
    }
    for _ in 0..r.below(5) {
        m.add(0, Res(r.pick(&OHMS)), &format!("{} {}", r.pick(&any), r.pick(&free)));
    }
    for _ in 0..r.below(4) {
        let kind = r.pick(&[Diode, Diode, Led, Zener(3.3), Zener(5.1), Zener(12.0)]);
        m.add(0, kind, &format!("{} {}", r.pick(&any), r.pick(&any)));
    }
    if r.chance(80) {
        contact(m, r, two);
    }
}

/// One thing that somebody did differently.
/// A pin, a capacitor and two diodes: whoever moves the pin has a voltage behind them.
fn pump(m: &mut Machine, r: &mut Random, i: usize) {
    let (pin, node) = (format!("P{}", r.below(3)), format!("Q{i}"));
    let gates: Vec<usize> = m.parts.iter().filter(|p| p.board == 0 && matches!(p.kind, Nfet(_) | Pfet(_))).map(|p| p.pins[1]).collect();
    let nets: Vec<usize> = (0..m.nets.len()).filter(|n| m.nets[*n].board == 0 && !m.nets[*n].ground()).collect();
    let to = if !gates.is_empty() && r.chance(60) { r.pick(&gates) } else { r.pick(&nets) };
    let (pin, node, ground) = (m.net(0, &pin), m.net(0, &node), m.net(0, "GND"));
    let from = if r.chance(80) { ground } else { r.pick(&nets) };
    m.parts.push(Part { board: 0, kind: Cap, pins: vec![pin, node] });
    m.parts.push(Part { board: 0, kind: Diode, pins: vec![from, node] });
    m.parts.push(Part { board: 0, kind: Diode, pins: vec![node, to] });
    if r.chance(40) {
        m.parts.push(Part { board: 0, kind: Cap, pins: vec![to, ground] });
    }
}

/// A pin of the controller gives a supply in pulses: most of what hung on it hangs behind a P channel now. And a
/// capacitor keeps a net, mostly a gate, at its average, as those that let a transistor switch on slowly.
fn dose(m: &mut Machine, r: &mut Random) {
    let supplies = m.parts.iter().filter(|p| p.board == 0 && matches!(p.kind, Supply(_))).map(|p| p.pins[0]);
    let rails: Vec<usize> = supplies.filter(|n| m.nets[*n].name != "V3").collect();
    let fets = m.parts.iter().filter(|p| p.board == 0 && matches!(p.kind, Nfet(_) | Pfet(_)));
    let gates: Vec<usize> = fets.map(|p| p.pins[1]).collect();
    let nets: Vec<usize> = (0..m.nets.len()).filter(|n| m.nets[*n].board == 0 && !m.nets[*n].ground()).collect();
    if rails.is_empty() {
        return;
    }
    let (rail, pin) = (r.pick(&rails), format!("P{}", r.below(3)));
    let (behind, gate, pin, ground) = (m.net(0, "W"), m.net(0, "GW"), m.net(0, &pin), m.net(0, "GND"));
    for p in m.parts.iter_mut().filter(|p| p.board == 0 && !matches!(p.kind, Supply(_) | Minus(_) | Battery(_) | Mcu)) {
        for net in p.pins.iter_mut().filter(|n| **n == rail) {
            if r.chance(85) {
                *net = behind;
            }
        }
    }
    let at = if !gates.is_empty() && r.chance(80) { r.pick(&gates) } else { r.pick(&nets) };
    let far = if r.chance(80) { ground } else { r.pick(&nets) };
    for (kind, pins) in [
        (Pfet(1.0), vec![behind, gate, rail]),
        (Res(1e3), vec![rail, gate]),
        (Nfet(1.0), vec![gate, pin, ground]),
        (Res(1e4), vec![behind, ground]),
        (Cap, vec![at, far]),
    ] {
        m.parts.push(Part { board: 0, kind, pins });
    }
}

fn change(m: &mut Machine, r: &mut Random, profile: &str) {
    let nets: Vec<usize> = (0..m.nets.len()).filter(|n| m.nets[*n].board == 0).collect();
    let part = r.below(m.parts.len());
    match r.below(10) {
        // A wire in the wrong place.
        0..=2 => {
            let p = &mut m.parts[part];
            if p.board == 0 && !matches!(p.kind, Supply(_) | Mcu) {
                let k = r.below(p.pins.len());
                p.pins[k] = r.pick(&nets);
            }
        }
        // Drain and source, or a diode, turned round.
        3 => {
            let p = &mut m.parts[part];
            match p.kind {
                Nfet(_) | Pfet(_) => p.pins.swap(0, 2),
                Diode | Led | Zener(_) => p.pins.swap(0, 1),
                _ => {}
            }
        }
        // Something is missing.
        4 => {
            if !matches!(m.parts[part].kind, Supply(_) | Mcu | Button(_)) {
                m.parts.remove(part);
            }
        }
        _ => {
            let mut kinds = vec![Res(r.pick(&OHMS)), Res(r.pick(&OHMS)), Diode, Led, Zener(r.pick(&[3.3, 5.1, 12.0])), Key];
            let v = vto(r);
            kinds.extend([Nfet(v), Pfet(v)]);
            if profile != "core" {
                kinds.extend([And, Relay, Reg(r.pick(&[3.3, 5.0]))]);
            }
            if profile == "all" {
                kinds.extend([Drain, Drain, Adc, Pulled, Cap, Battery(12.6), Minus(12.0)]);
            }
            let kind = r.pick(&kinds);
            let pins = match kind {
                And => vec![r.pick(&nets), r.pick(&nets), r.pick(&nets), m.net(0, "V3")],
                Drain | Adc | Pulled => vec![r.pick(&nets), m.net(0, "V3")],
                Battery(_) => vec![r.pick(&nets), m.net(0, "GND")],
                Minus(_) => vec![m.net(0, "GND"), r.pick(&nets)],
                Nfet(_) | Pfet(_) => vec![r.pick(&nets), r.pick(&nets), r.pick(&nets)],
                Reg(_) => vec![r.pick(&nets), r.pick(&nets), r.pick(&nets)],
                Relay => vec![r.pick(&nets), r.pick(&nets), r.pick(&nets), r.pick(&nets)],
                _ => vec![r.pick(&nets), r.pick(&nets)],
            };
            m.parts.push(Part { board: 0, kind, pins });
        }
    }
}

// ---------------------------------------------------------------- the comparison

/// What the program allows for a net after the press: the net in question may have 1 V.
const LIMIT: f64 = 1.0;
/// Volts by which the models of diodes may differ.
const MARGIN: f64 = 0.05;

fn stops(m: &Machine) -> Vec<(&'static str, Vec<(usize, f64)>)> {
    let used = m.used();
    let out = m.find("b/OUT").filter(|n| used[*n]);
    let all: Vec<(usize, f64)> = (0..m.nets.len()).filter(|n| used[*n] && !m.nets[*n].ground()).map(|n| (n, 0.0)).collect();
    let mut stops = Vec::from_iter(out.map(|n| ("halt", vec![(n, LIMIT)])));
    // Only one direction is told of each net, so the second stop asks how far below ground it can be.
    stops.push(("below", all.iter().map(|(n, _)| (*n, 1e6)).collect()));
    stops.push(("all", all));
    stops
}

fn said(m: &Machine, dir: &Path) -> Said {
    m.write(dir, &stops(m));
    ask(dir)
}

/// The highest voltage that a net has if things are worse than drawn, and how much worse.
fn excuses(m: &Machine, net: usize, limit: f64) -> (&'static str, f64) {
    let after = Case { pressed: true, ..Case::default() };
    let low = |share: f64| BTreeMap::from([(usize::MAX, share)]);
    let mut most: f64 = 0.0;
    let mut try_it = |case: &Case| {
        let v = m.truth(case)[net].volts;
        most = most.max(v);
        v > limit
    };
    if try_it(&Case { floating: true, ..after.clone() }) {
        return ("floating gate", most);
    }
    if try_it(&Case { vto: low(0.51), ..after.clone() }) {
        return ("low threshold", most);
    }
    let fets: Vec<usize> = (0..m.parts.len()).filter(|i| matches!(m.parts[*i].kind, Nfet(_) | Pfet(_))).collect();
    if fets.len() > 1 {
        for f in &fets {
            let one = BTreeMap::from([(*f, 0.51)]);
            let others = BTreeMap::from([(usize::MAX, 0.51), (*f, 1.0)]);
            if [one, others].into_iter().any(|vto| try_it(&Case { vto, ..after.clone() })) {
                return ("low threshold", most);
            }
        }
    }
    if try_it(&Case { supplies: true, ..after.clone() }) {
        return ("another supply is off", most);
    }
    if try_it(&Case { supplies: true, floating: true, vto: low(0.51), ..after.clone() }) {
        return ("several of these", most);
    }
    // From here on nothing that is told excuses it: in what is the proof more careful than that?
    let hardest = Case { supplies: true, floating: true, vto: low(0.51), ..after.clone() };
    let has = |kind: Kind| m.parts.iter().any(|p| p.kind == kind);
    // P channels whose gate hangs on a supply instead of on a resistor to their source.
    let hangs = |i: &usize| matches!(m.parts[*i].kind, Pfet(_)) && !held(m, m.parts[*i].pins[1], m.parts[*i].pins[2]);
    let unheld: BTreeSet<usize> = (0..m.parts.len()).filter(hangs).collect();
    type Careful<'a> = (&'static str, bool, &'a dyn Fn(&mut Case));
    let careful: [Careful; 11] = [
        ("FALSE: only without the voltage of the diodes", true, &|c| c.ideal = true),
        ("FALSE: only with a relay that sticks", has(Relay), &|c| c.stuck = true),
        ("FALSE: only through a capacitor", has(Cap), &|c| c.caps = true),
        ("FALSE: only with a chip that pulls without a supply", has(And) || has(Drain) || has(Mcu), &|c| c.dead = true),
        ("FALSE: only if an analog input gives something", has(Adc), &|c| c.outs = true),
        ("FALSE: only with pins that have no resistance", true, &|c| c.firm = true),
        ("FALSE: only if the gate of an N channel counts against ground", true, &|c| c.loose = true),
        ("FALSE: only if a transistor that pulls down may be off", !fets.is_empty(), &|c| c.lazy = true),
        ("FALSE: only if a P channel conducts whose gate is held by a supply", !unheld.is_empty(), &|c| c.shorted = unheld.clone()),
        ("FALSE: only if a transistor or contact or regulator passes on all volts whatever hangs on it", true, &|c| c.giving = true),
        ("FALSE: only if a diode passes on all volts whatever hangs on it", true, &|c| (c.lifting, c.ideal) = (true, true)),
    ];
    for (why, applies, change) in &careful {
        let mut case = hardest.clone();
        change(&mut case);
        if *applies && m.truth(&case)[net].volts > limit {
            return (why, most);
        }
    }
    // The proof looks at every transistor for itself, in the state that is worst for it.
    if apart(m, &hardest, net) > limit {
        return ("FALSE: only if a pin or supply is high for the source and low for the gate at once", most);
    }
    for (why, applies, change) in &careful {
        let mut case = hardest.clone();
        change(&mut case);
        if *applies && apart(m, &case, net) > limit {
            return (why, most);
        }
    }
    let mut all = hardest;
    careful.iter().for_each(|(_, _, change)| change(&mut all));
    // A capacitor that is a wire can also hold something down.
    for case in [all.clone(), Case { caps: false, ..all }] {
        if m.truth(&case)[net].volts > limit || apart(m, &case, net) > limit {
            return ("FALSE: only with several of these", most);
        }
    }
    ("FALSE: for a reason that is not known here", most)
}

/// The highest voltage of a net if a transistor conducts until the highest voltage of its source and the lowest of its
/// gate, each in the state that is worst for it, say that it does not; an N channel the other way round.
fn apart(m: &Machine, case: &Case, net: usize) -> f64 {
    let mut on: BTreeSet<usize> = (0..m.parts.len()).filter(|i| matches!(m.parts[*i].kind, Nfet(_) | Pfet(_))).collect();
    loop {
        let one_by_one = Case { shorted: on.clone(), loose: false, ..case.clone() };
        // What only lifts would not pull a gate down.
        let low = m.truth(&Case { giving: false, lifting: false, ..one_by_one.clone() });
        let high = m.truth(&one_by_one);
        let shut = |i: &usize| {
            let p = &m.parts[*i];
            let (gate, source) = (p.pins[1], p.pins[2]);
            let opens = match p.kind {
                Pfet(vto) => (high[source].volts - low[gate].low) / vto,
                Nfet(vto) => (high[gate].volts - if case.loose { 0.0 } else { low[source].low }) / vto,
                _ => unreachable!(),
            };
            opens < 0.5 && !case.shorted.contains(i)
        };
        let less: BTreeSet<usize> = on.iter().copied().filter(|i| !shut(i)).collect();
        if less == on {
            return high[net].volts;
        }
        on = less;
    }
}

/// Through which ordinary parts a net stays alive after the press, if through any, whatever steady levels the pins give:
/// J020 is for these. What is left are small ways, for J024: diodes and resistors inside of chips, pins that move, gates
/// in the air.
fn ordinary(m: &Machine, net: usize, limit: f64) -> Option<&'static str> {
    let alive = |less: &dyn Fn(Kind) -> bool, plain: bool| {
        let mut m = m.clone();
        m.parts.retain(|p| !less(p.kind));
        // A pin is a source: what comes back through it into the supply of its chip is inside of the chip.
        let case = Case { pressed: true, still: true, drawn: true, capped: true, plain, meter: Some(net), ..Case::default() };
        m.truth(&case)[net].volts > limit + MARGIN
    };
    let diode = |k: Kind| matches!(k, Diode | Led | Zener(_));
    let chip = |k: Kind| matches!(k, Reg(_));
    if alive(&|k| diode(k) || chip(k), true) {
        Some("wires, contacts, resistors and transistors")
    } else if alive(&chip, true) {
        Some("a diode that is drawn")
    } else if alive(&chip, false) {
        Some("the diode inside a transistor")
    } else {
        alive(&|_| false, false).then_some("a regulator")
    }
}

/// Whether resistors and closed contacts join two nets after the press.
fn held(m: &Machine, from: usize, to: usize) -> bool {
    let (nodes, n) = m.nodes(None);
    let mut seen = vec![false; n];
    let mut queue = vec![nodes[from]];
    seen[nodes[from]] = true;
    while let Some(k) = queue.pop() {
        let mut go = |a: usize, b: usize| {
            for (a, b) in [(nodes[a], nodes[b]), (nodes[b], nodes[a])] {
                // Ground ends the way: what hangs on it does not hang together through it.
                if a == k && !std::mem::replace(&mut seen[b], true) && b != 0 {
                    queue.push(b);
                }
            }
        };
        for p in &m.parts {
            match p.kind {
                Res(_) | Load(_) => go(p.pins[0], p.pins[1]),
                Button(c) => (0..c.len()).filter(|k| !c[*k]).for_each(|k| go(p.pins[2 * k], p.pins[2 * k + 1])),
                _ => {}
            }
        }
    }
    seen[nodes[to]]
}

/// Why a net has more than is said: what has to be otherwise so that the program is right.
fn cause(m: &Machine, net: usize, said: f64) -> String {
    let after = Case { pressed: true, meter: Some(net), ..Case::default() };
    let right = |m: &Machine, c: &Case| m.truth(c)[net].volts <= said + if c.ideal { 5.0 } else { 1.5 } * MARGIN;
    if m.moves && right(m, &Case { still: true, ..after.clone() }) {
        return "a pin that moves, through a capacitor".into();
    }
    if right(m, &Case { sharp: true, ..after.clone() }) {
        return "corner of a zener".into();
    }
    let ideal = Case { ideal: true, sharp: true, ..after.clone() };
    if right(m, &ideal) {
        return "voltage of a diode".into();
    }
    // What a pin gives more than the source says of its rail.
    if right(m, &Case { capped: true, ..after.clone() }) {
        return "rail above what its name says".into();
    }
    let ideal = Case { capped: true, ..ideal };
    if right(m, &ideal) {
        return "rail above what its name says + voltage of a diode".into();
    }
    let ground = |b: usize| m.nets.iter().position(|n| n.board == b && n.ground());
    let mut joined = m.clone();
    let mut alone = None;
    if let (Some(a), Some(b)) = (ground(0), ground(1))
        && m.two()
        && !m.wires.contains(&(a, b))
    {
        joined.wires.push((a, b));
        if right(&joined, &after) {
            return "no ground wire".into();
        }
        alone = right(&joined, &ideal).then_some("no ground wire + voltage of a diode");
    }
    if let Some(alone) = alone {
        return alone.into();
    }
    // The proof only asks how high a net can be.
    let worst = &m.truth(&after)[net];
    if worst.low < 0.0 && worst.low <= 1e-6 - worst.volts {
        return "below ground".into();
    }
    // What the proof believes of a part: that it lifts nothing, as if it were not there.
    let without = |m: &Machine, name: &str| {
        let mut m = m.clone();
        m.parts.retain(|p| match p.kind {
            Battery(_) => name != "battery",
            Minus(_) => name != "below ground",
            Drain => name != "open drain",
            Adc => name != "clamp of an analog input",
            Pulled => name != "internal pull",
            Reg(_) => name != "regulator",
            Cap => name != "capacitor",
            Relay => name != "relay",
            _ => true,
        });
        m
    };
    let gate = "gate without its supply";
    let names =
        [gate, "battery", "below ground", "open drain", "clamp of an analog input", "internal pull", "regulator", "capacitor", "relay"];
    let right_without = |some: &[&str]| {
        let less = some.iter().fold(joined.clone(), |m, name| without(&m, name));
        right(&less, &Case { obeys: some.contains(&gate), ..ideal.clone() })
    };
    let there: Vec<&str> = names
        .into_iter()
        .filter(|n| {
            if *n == gate {
                m.parts.iter().any(|p| p.kind == And)
            } else {
                without(m, n).parts.iter().map(|p| p.kind).ne(m.parts.iter().map(|p| p.kind))
            }
        })
        .collect();
    if let Some(one) = there.iter().find(|n| right_without(&[n])) {
        return one.to_string();
    }
    for (i, a) in there.iter().enumerate() {
        if let Some(b) = there[i + 1..].iter().find(|b| right_without(&[a, b])) {
            return format!("{a} + {b}");
        }
    }
    let with = if there.is_empty() { String::new() } else { format!(", with {}", there.join(" and ")) };
    format!("a cause that is not known here{with}")
}

struct Row {
    cause: String,
    net: String,
    said: f64,
    rest: f64,
    after: f64,
    /// If it is dead then: what it has with a supply that is off, with thresholds of 55 % and of 40 %, with gates that nobody holds.
    worse: [f64; 4],
    excuse: &'static str,
    most: f64,
}

/// All nets of a machine: what is said, what is true.
fn compare(m: &Machine, s: &Said, thorough: bool) -> Vec<Row> {
    let used = m.used();
    let rest = m.truth(&Case::default());
    let after = m.truth(&Case { pressed: true, ..Case::default() });
    let mut worse: Option<[Vec<Worst>; 4]> = None;
    let mut rows = Vec::new();
    for net in (0..m.nets.len()).filter(|n| used[*n] && !m.nets[*n].ground()) {
        let name = m.name(net);
        let most = s.volts.get(&name).copied().unwrap_or(0.0);
        let is = after[net].volts;
        let mut row = Row {
            cause: String::new(),
            net: name.clone(),
            said: most,
            rest: rest[net].volts,
            after: is,
            worse: [is; 4],
            excuse: "",
            most: is,
        };
        if is > most + MARGIN {
            row.cause = cause(m, net, most);
        }
        if most <= LIMIT && is <= LIMIT + MARGIN {
            let worse = worse.get_or_insert_with(|| {
                let after = Case { pressed: true, ..Case::default() };
                let low = |share| BTreeMap::from([(usize::MAX, share)]);
                [
                    Case { supplies: true, ..after.clone() },
                    Case { vto: low(0.55), ..after.clone() },
                    // Eight transistors of the registry have a lowest threshold of 37 to 47 % of the one in their model.
                    Case { vto: low(0.4), ..after.clone() },
                    Case { floating: true, ..after },
                ]
                .map(|c| m.truth(&c))
            });
            row.worse = [0, 1, 2, 3].map(|k| worse[k][net].volts);
        }
        if thorough && most > LIMIT && row.after <= LIMIT && name == "b/OUT" {
            (row.excuse, row.most) = excuses(m, net, LIMIT);
        }
        rows.push(row);
    }
    rows
}

/// What keeps the net alive if it fails alone, in the words of J021: contacts that stay closed, transistors, diodes and
/// capacitors that become a wire, resistors that break, wires of the cable that open.
fn rests(m: &Machine, net: usize) -> BTreeSet<String> {
    let after = Case { pressed: true, ..Case::default() };
    let alive = |c: Case| m.truth(&c)[net].volts > LIMIT + MARGIN && m.truth(&Case { meter: Some(net), ..c })[net].volts > LIMIT + MARGIN;
    let mut told = BTreeSet::new();
    if alive(Case::default()) {
        told.insert(format!("the contacts of {}", m.part_name(m.button().unwrap())));
    }
    for (i, p) in m.parts.iter().enumerate() {
        let fails = match p.kind {
            Nfet(_) | Pfet(_) => Case { shorted: BTreeSet::from([i]), ..after.clone() },
            Res(_) => Case { gone: Some(i), floating: true, ..after.clone() },
            Diode | Led | Zener(_) | Cap => Case { bridged: Some(i), ..after.clone() },
            _ => continue,
        };
        if alive(fails) {
            told.insert(m.part_name(i));
        }
    }
    for w in 0..m.wires.len() {
        if alive(Case { broken: Some(w), floating: true, ..after.clone() }) {
            told.insert(format!("the wire of line at b/j.W{w}"));
        }
    }
    told
}

// ---------------------------------------------------------------- as small as it gets

/// Leaves away and simplifies what it can while `wrong` stays true.
fn small(m: &Machine, wrong: &dyn Fn(&Machine) -> bool) -> Machine {
    let mut m = m.clone();
    loop {
        let mut shorter = false;
        let mut tries: Vec<Machine> = Vec::new();
        for i in (0..m.parts.len()).rev() {
            let mut t = m.clone();
            t.parts.remove(i);
            tries.push(t);
        }
        for i in 0..m.wires.len() {
            let mut t = m.clone();
            t.wires.remove(i);
            tries.push(t);
        }
        // Everything from the panel onto the board.
        if m.two() {
            let mut t = m.clone();
            for p in t.parts.iter_mut().filter(|p| p.board == 1) {
                p.board = 0;
                for k in &mut p.pins {
                    *k = m.wires.iter().find(|w| w.1 == *k).map_or(if m.nets[*k].ground() { 0 } else { *k }, |w| w.0);
                }
            }
            t.nets.iter_mut().filter(|n| n.board == 1 && !n.ground()).for_each(|n| {
                n.board = 0;
                n.name = format!("Y{}", n.name);
            });
            t.wires.clear();
            if t.parts.iter().filter(|p| p.kind == Mcu).count() < 2 {
                tries.push(t);
            }
        }
        for i in 0..m.parts.len() {
            if m.parts[i].kind == Mcu {
                for k in 1..m.parts[i].pins.len() {
                    let mut t = m.clone();
                    t.parts[i].pins.remove(k);
                    tries.push(t);
                }
            }
            if let Button(c) = m.parts[i].kind
                && c.len() == 2
            {
                for k in 0..2 {
                    let mut t = m.clone();
                    t.parts[i].kind = Button(if c[1 - k] { &[true] } else { &[false] });
                    t.parts[i].pins.drain(2 * k..2 * k + 2);
                    tries.push(t);
                }
            }
        }
        // Two nets in one, which leaves a part away that lies between them.
        for i in 0..m.parts.len() {
            if matches!(m.parts[i].kind, Res(_) | Diode | Led | Zener(_) | Key | Load(_) | Nfet(_) | Pfet(_)) {
                let ends = &m.parts[i].pins;
                let (a, b) = (ends[0], ends[ends.len() - 1]);
                for (a, b) in [(a, b), (b, a)] {
                    if a != b
                        && m.nets[a].volts.is_none()
                        && !m.nets[a].ground()
                        && m.nets[a].name != "OUT"
                        && m.nets[a].board == m.nets[b].board
                    {
                        let mut t = m.clone();
                        t.parts.remove(i);
                        t.parts.iter_mut().flat_map(|p| &mut p.pins).filter(|k| **k == a).for_each(|k| *k = b);
                        t.wires.iter_mut().filter(|w| w.0 == a).for_each(|w| w.0 = b);
                        t.wires.iter_mut().filter(|w| w.1 == a).for_each(|w| w.1 = b);
                        tries.push(t);
                    }
                }
            }
            let plain: &[Kind] = match m.parts[i].kind {
                Res(o) if o != 1e4 => &[Res(1e4), Res(1e3)],
                Nfet(v) if v != 1.4 => &[Nfet(1.4)],
                Pfet(v) if v != 1.4 => &[Pfet(1.4)],
                Zener(_) | Led => &[Diode],
                _ => &[],
            };
            for kind in plain {
                if !(m.parts[i].kind == Res(1e3)) {
                    let mut t = m.clone();
                    t.parts[i].kind = *kind;
                    tries.push(t);
                }
            }
        }
        for t in tries {
            if t.button().is_some() && t.parts.iter().any(|p| p.board == 0) && wrong(&t) {
                m = t;
                shorter = true;
                break;
            }
        }
        if !shorter {
            return m;
        }
    }
}

fn kinds(m: &Machine) -> String {
    let mut all: Vec<String> = (m.parts.iter())
        .map(|p| {
            let k = format!("{:?}", p.kind);
            match p.kind {
                Button(c) => button_name(c),
                Supply(_) | Mcu => format!("{k}{}", if p.kind == Mcu { format!("{}", p.pins.len() - 1) } else { String::new() }),
                _ => k.split('(').next().unwrap().to_string(),
            }
        })
        .collect();
    all.sort();
    all.join("+") + if m.two() { "+2boards" } else { "" }
}

// ---------------------------------------------------------------- what can be asked for

fn work(name: &str) -> PathBuf {
    let dir = std::env::current_dir().unwrap().join("work").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map_or("", String::as_str);
    let number = |i: usize| arg(i).parse::<u64>().unwrap_or_else(|_| panic!("argument {i} is a number"));
    match arg(0) {
        "judge" => judge(arg(1), &args[2..].iter().map(String::as_str).collect::<Vec<_>>()),
        "order" => order(arg(1), &args[2..].iter().map(String::as_str).collect::<Vec<_>>()),
        "run" => run(arg(1), number(2), number(3), Path::new(arg(4)), arg(5).parse().unwrap_or(f64::INFINITY)),
        "show" => show(&random(arg(1), number(2))),
        "small" => {
            let m = random(arg(1), number(2));
            let small = smallest(&m, arg(3), arg(4));
            println!("{}", kinds(&small));
            show(&small);
            if !arg(5).is_empty() {
                keep(&small, Path::new(arg(5)), arg(3), arg(4), arg(6));
            }
        }
        "spice" => spice(arg(1), number(2), number(3)),
        "pumps" => pumps(arg(1), number(2), number(3)),
        "before" => before(arg(1), Path::new(arg(2))),
        "again" => again(arg(1), Path::new(arg(2)), Path::new(arg(3))),
        "probe" => {
            // probe PROFILE SEED PRESSED STATE..: one state here and in ngspice
            let m = random(arg(1), number(2));
            let case = Case { pressed: arg(3) == "1", ..Case::default() };
            let state: Vec<usize> = args[4..].iter().map(|a| a.parse().unwrap()).collect();
            let (of, n) = m.nodes(None);
            let c = m.circuit(&case, &m.free(&case), &state, &of, n);
            let deck = m.deck(&case, &state, &BTreeSet::new(), None);
            println!("{deck}");
            let theirs = ngspice(&deck, &work("spice").join("probe.cir"));
            println!("theirs {theirs:.4?}");
            for v in c.states(None) {
                println!("ours   {:.4?}", &v[1..]);
                println!(
                    "  from there {:.4?}",
                    ngspice(&m.deck(&case, &state, &BTreeSet::new(), Some(&v)), &work("spice").join("probe.cir"))
                );
            }
        }
        _ => println!(
            "{}",
            include_str!("stopproof.rs")
                .lines()
                .take_while(|l| l.starts_with("//!"))
                .map(|l| l.trim_start_matches("//!").to_string() + "\n")
                .collect::<String>()
        ),
    }
}

/// What a multimeter shows at the worst: a net that hangs on nothing has no voltage, whatever leaks into it.
fn measured(m: &Machine, net: usize, pressed: bool) -> f64 {
    m.truth(&Case { pressed, meter: Some(net), ..Case::default() })[net].volts
}

fn wrong_proof(m: &Machine, dir: &Path, net: &str) -> bool {
    let Some(n) = m.find(net).filter(|n| m.used()[*n]) else { return false };
    let said = answers(m, dir, &[(n, LIMIT)]);
    said.unread.is_none() && said.of[0] == Answer::Proved && measured(m, n, true) > LIMIT + 10.0 * MARGIN
}

/// A limit just below what a net has when the button is pressed, or the usual one if it has next to nothing.
fn below(volts: f64) -> f64 {
    if volts > 1.5 * LIMIT { (8.0 * volts).round() / 10.0 } else { LIMIT }
}

/// The same with a limit just below what is true: the program takes the net for lower than it is.
fn wrong_near(m: &Machine, dir: &Path, net: &str) -> bool {
    let Some(n) = m.find(net).filter(|n| m.used()[*n]) else { return false };
    let is = measured(m, n, true);
    let limit = below(is);
    let said = answers(m, dir, &[(n, limit)]);
    said.unread.is_none() && matches!(said.of[0], Answer::Proved | Answer::Idle) && is > limit + 10.0 * MARGIN
}

/// J022 about a net that has more than allowed, before the press or after it.
fn wrong_empty(m: &Machine, dir: &Path, net: &str) -> bool {
    let Some(n) = m.find(net).filter(|n| m.used()[*n]) else { return false };
    let said = answers(m, dir, &[(n, LIMIT)]);
    said.unread.is_none() && said.of[0] == Answer::Idle && measured(m, n, false).max(measured(m, n, true)) > LIMIT + 10.0 * MARGIN
}

/// No more than a warning although ordinary parts keep the net alive.
fn wrong_soft(m: &Machine, dir: &Path, net: &str) -> bool {
    let Some(n) = m.find(net).filter(|n| m.used()[*n]) else { return false };
    let said = answers(m, dir, &[(n, LIMIT)]);
    said.unread.is_none() && said.of[0] == Answer::Doubted && ordinary(m, n, LIMIT + 9.0 * MARGIN).is_some()
}

/// Refused although it works and nothing that is told excuses it.
fn wrong_alarm(m: &Machine, dir: &Path, net: &str, excuse: &str) -> bool {
    let Some(n) = m.find(net).filter(|n| m.used()[*n]) else { return false };
    let said = answers(m, dir, &[(n, LIMIT)]);
    said.unread.is_none()
        && matches!(said.of[0], Answer::Refused | Answer::Doubted)
        && m.truth(&Case::default())[n].volts > LIMIT
        && m.truth(&Case { pressed: true, ..Case::default() })[n].volts <= LIMIT
        && excuses(m, n, LIMIT).0 == excuse
}

/// As small as it gets with the same mistake and without any error that was not there before.
fn smallest(m: &Machine, net: &str, what: &str) -> Machine {
    let dir = work("small");
    let n = m.find(net).unwrap();
    let before = answers(m, &dir, &[(n, LIMIT)]).others;
    let silent =
        |t: &Machine| t.find(net).filter(|n| t.used()[*n]).is_some_and(|n| answers(t, &dir, &[(n, LIMIT)]).others.is_subset(&before));
    if what == "proof" {
        assert!(wrong_proof(m, &dir, net), "nothing wrong here");
        small(m, &|t| wrong_proof(t, &dir, net) && silent(t))
    } else if what == "empty" {
        assert!(wrong_empty(m, &dir, net), "nothing wrong here");
        small(m, &|t| wrong_empty(t, &dir, net) && silent(t))
    } else if what == "soft" {
        assert!(wrong_soft(m, &dir, net), "nothing wrong here");
        small(m, &|t| wrong_soft(t, &dir, net) && silent(t))
    } else if what == "near" {
        assert!(wrong_near(m, &dir, net), "nothing wrong here");
        small(m, &|t| wrong_near(t, &dir, net) && silent(t))
    } else {
        let excuse = excuses(m, n, LIMIT).0;
        assert!(wrong_alarm(m, &dir, net, excuse), "nothing wrong here: {excuse}");
        small(m, &|t| wrong_alarm(t, &dir, net, excuse) && silent(t))
    }
}

/// The machine as a directory of its own, with the state in which it is worst for ngspice.
fn keep(m: &Machine, dir: &Path, net: &str, kind: &str, why: &str) {
    _ = std::fs::remove_dir_all(dir);
    let n = m.find(net).unwrap();
    let (kind, limit) =
        if kind == "near" { ("proof", below(measured(m, n, true))) } else { (if kind == "soft" { "proof" } else { kind }, LIMIT) };
    m.write(dir, &[("halt", vec![(n, limit)])]);
    let case = Case { pressed: true, meter: Some(n), ..Case::default() };
    let worst = &m.truth(&case)[n];
    if !worst.state.is_empty() || !worst.at.is_empty() {
        let deck = match worst.moved {
            Some(pin) => m.moving_deck(&case, &worst.state, pin),
            None => m.deck(&case, &worst.state, &worst.forced, Some(&worst.at)),
        };
        std::fs::write(dir.join("truth.cir"), deck).unwrap();
    }
    std::fs::write(dir.join("case.txt"), format!("kind = {kind}\nnet = {net}\nlimit = {limit}V\nwhy = {why}\n")).unwrap();
}

fn show(m: &Machine) {
    let dir = work("show");
    _ = std::fs::remove_dir_all(&dir);
    let s = said(m, &dir);
    println!("{}", m.machine(&stops(m)));
    (0..if m.two() { 2 } else { 1 }).for_each(|b| println!("{}", m.device(b)));
    println!("{}: {}\nother errors: {:?}", s.code, s.help, s.others);
    if s.code.is_empty() {
        println!("{}", s.text);
    }
    println!("{:10}{:>9}{:>9}{:>9}{:>10}{:>9}{:>9}{:>9}", "net", "said", "rest", "after", "one off", "low vto", "least", "floats");
    for r in compare(m, &s, true) {
        let [off, low, least, open] = r.worse;
        println!(
            "{:10}{:9.3}{:9.3}{:9.3}{off:10.3}{low:9.3}{least:9.3}{open:9.3}  {}{}",
            r.net, r.said, r.rest, r.after, r.excuse, r.cause
        );
    }
    let case = Case { pressed: true, ..Case::default() };
    let all = m.truth(&case);
    for (net, w) in all.iter().enumerate().filter(|(n, _)| m.used()[*n] && !m.nets[*n].ground()) {
        let state: Vec<String> = m.free(&case).iter().zip(&w.state).map(|(f, s)| format!("{f:?}={s}")).collect();
        println!("  {} has {:.3} V with {}", m.name(net), w.volts, state.join(" "));
    }
}

fn run(profile: &str, from: u64, to: u64, file: &Path, minutes: f64) {
    use std::io::Write;
    let dir = work(&format!("run-{profile}"));
    let start = std::time::Instant::now();
    let mut out = std::io::BufWriter::new(std::fs::File::create(file).unwrap());
    writeln!(out, "seed,net,answer,said,rest,after,off,low,least,floats,most,excuse,cause,errors,missing,listed").unwrap();
    let (mut machines, mut proofs, mut alarms) = (0, 0, 0);
    for seed in from..to {
        if start.elapsed().as_secs_f64() > 60.0 * minutes {
            break;
        }
        let m = random(profile, seed);
        let s = said(&m, &dir);
        if s.text.contains("error[E") || s.text.contains("panicked") {
            writeln!(out, "{seed},,REFUSED,,,,,,,,,,,{}", s.others.iter().cloned().collect::<Vec<_>>().join(" ")).unwrap();
            continue;
        }
        machines += 1;
        for r in compare(&m, &s, true) {
            let halt = r.net == "b/OUT";
            let (mut missing, mut told) = (String::new(), String::new());
            if halt && s.code == "J021" && r.after <= LIMIT + MARGIN && r.rest > LIMIT && seed % 5 == 0 {
                let names = listed(&s.help);
                let missed: Vec<String> = rests(&m, m.find(&r.net).unwrap()).into_iter().filter(|t| !names.contains(t)).collect();
                (missing, told) = (missed.join(" | "), names.join(" | "));
            }
            proofs += usize::from(r.said <= LIMIT && r.after > LIMIT + MARGIN);
            alarms += usize::from(r.excuse.starts_with("FALSE"));
            writeln!(
                out,
                "{seed},{},{},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{},{},{},{missing},{told}",
                r.net,
                if halt { s.code.as_str() } else { "" },
                r.said,
                r.rest,
                r.after,
                r.worse[0],
                r.worse[1],
                r.worse[2],
                r.worse[3],
                r.most,
                r.excuse,
                r.cause,
                s.others.iter().cloned().collect::<Vec<_>>().join(" ")
            )
            .unwrap();
        }
        if machines % 1000 == 0 {
            out.flush().unwrap();
            println!(
                "{machines} machines, seed {seed}, {:.0} s: {proofs} nets proved falsely, {alarms} false alarms",
                start.elapsed().as_secs_f64()
            );
        }
    }
    out.flush().unwrap();
    println!("{machines} machines in {:.0} s: {proofs} nets proved falsely, {alarms} false alarms", start.elapsed().as_secs_f64());
    let count = |c: &std::sync::atomic::AtomicUsize| c.load(std::sync::atomic::Ordering::Relaxed);
    println!("{} states solved, {} not", count(&SOLVED), count(&UNSOLVED));
}

/// What is found out about one machine.
#[derive(Default)]
struct Found {
    unread: Option<String>,
    /// Seconds that the program took.
    took: f64,
    /// Nets that are proved; those of them that have been dead before.
    proved: usize,
    idle: usize,
    /// Nets of which it says J022.
    empty: usize,
    /// OUT is refused, or not proved with less than an error.
    refused: usize,
    doubted: usize,
    /// What is wrong: a false proof, a false alarm or a needless doubt, the cause, the net and what it has.
    wrong: Vec<(&'static str, String, String, f64)>,
    /// How much there is to read in it.
    size: usize,
    /// Nets asked about with a limit just below what they have.
    near: usize,
    /// Proofs whose list has been looked at.
    lists: usize,
    /// Nets that ordinary parts keep alive, refused or doubted, and those that only small ways do.
    plainly: usize,
    barely: usize,
}

const PROOF: &str = "false proofs";
const ALARM: &str = "false alarms";
const DOUBT: &str = "needless doubts";
/// No more than a warning although ordinary parts keep the net alive.
const SOFT: &str = "too soft";
/// An error although only small ways are left.
const HARD: &str = "too hard";
/// An error on a right machine that would fail with a gate in the air or half a threshold: until 24 December that was told
/// and right, since then J024 is for it.
const STRICT: &str = "strict alarms";
/// J022 about a net that has more than allowed, after the press or before it.
const EMPTY: &str = "wrong J022";
/// Something on which a true proof rests and that J021 does not name.
const LIST: &str = "wrong lists";

/// With `near` each net that is alive after the press gets a limit just below what it has, else each the usual one.
/// With `lists` it is looked at what the proof for `OUT` rests on.
fn look(m: &Machine, dir: &Path, near: bool, lists: bool) -> Found {
    let used = m.used();
    let all: Vec<usize> = (0..m.nets.len()).filter(|n| used[*n] && !m.nets[*n].ground()).collect();
    let truth = if near { m.truth(&Case { pressed: true, ..Case::default() }) } else { Vec::new() };
    let nets: Vec<(usize, f64)> = all.into_iter().map(|n| (n, truth.get(n).map_or(LIMIT, |t| below(t.volts)))).collect();
    let said = answers(m, dir, &nets);
    let mut f = Found { unread: said.unread, took: said.took, size: m.parts.len() + 20 * said.others.len(), ..Found::default() };
    if f.unread.is_some() {
        return f;
    }
    let (rest, after) = (m.truth(&Case::default()), m.truth(&Case { pressed: true, ..Case::default() }));
    f.near = nets.iter().filter(|(_, limit)| *limit != LIMIT).count();
    for (((net, limit), answer), told) in nets.iter().zip(said.of).zip(&said.rests) {
        let (name, limit) = (m.name(*net), *limit);
        // The meter costs time and changes nothing where nothing is wrong.
        let sure = |pressed: bool, is: f64| if is > limit + MARGIN { measured(m, *net, pressed) } else { is };
        let is = if matches!(answer, Answer::Proved | Answer::Idle) { sure(true, after[*net].volts) } else { after[*net].volts };
        let works = rest[*net].volts > limit;
        match answer {
            Answer::Proved => {
                f.proved += 1;
                if is > limit + MARGIN {
                    f.wrong.push((PROOF, cause(m, *net, limit), name, is));
                } else {
                    f.idle += usize::from(!works);
                    if lists && works && name == "b/OUT" && !told.is_empty() {
                        f.lists += 1;
                        for missing in rests(m, *net).into_iter().filter(|t| !told.contains(t)) {
                            let kind = match m.parts.iter().enumerate().find(|(i, _)| m.part_name(*i) == missing) {
                                Some((_, p)) => format!("{:?}", p.kind).split('(').next().unwrap().to_lowercase(),
                                None => missing.split(" of ").next().unwrap().to_string(),
                            };
                            f.wrong.push((LIST, format!("{kind} not named"), name.clone(), is));
                        }
                    }
                }
            }
            Answer::Idle => {
                f.empty += 1;
                if is > limit + MARGIN {
                    f.wrong.push((EMPTY, cause(m, *net, limit), name, is));
                } else if sure(false, rest[*net].volts) > limit + MARGIN {
                    f.wrong.push((EMPTY, "it is alive before the press, and the stop does cut it".into(), name, rest[*net].volts));
                }
            }
            Answer::Refused | Answer::Doubted => {
                let hard = answer == Answer::Refused;
                // Of the other nets nobody wants that they are dead.
                let asked = name == "b/OUT" && limit == LIMIT;
                if asked {
                    *(if hard { &mut f.refused } else { &mut f.doubted }) += 1;
                }
                if sure(true, is) > limit + MARGIN {
                    let way = ordinary(m, *net, limit);
                    *(if way.is_some() { &mut f.plainly } else { &mut f.barely }) += 1;
                    match way {
                        Some(way) if !hard => f.wrong.push((SOFT, format!("J024 although it stays alive through {way}"), name, is)),
                        None if hard => f.wrong.push((HARD, "J020 although only a small way keeps it alive".into(), name, is)),
                        _ => {}
                    }
                } else if asked && works && is <= LIMIT {
                    let why = excuses(m, *net, LIMIT).0;
                    match why.strip_prefix("FALSE: ") {
                        Some(why) => f.wrong.push((if hard { ALARM } else { DOUBT }, why.into(), name, is)),
                        // Without another supply an ordinary way is open.
                        None if hard && why != "another supply is off" => {
                            f.wrong.push((STRICT, format!("J020 on a right machine that would fail with: {why}"), name, is));
                        }
                        None => {}
                    }
                }
            }
            Answer::Nothing => {}
        }
    }
    f
}

/// The same machine with its nets, parts and wires in another order and under other names, and where each net went.
fn mixed(m: &Machine, r: &mut Random) -> (Machine, Vec<usize>) {
    let mut order = |n: usize| {
        let mut all: Vec<usize> = (0..n).collect();
        (1..n).rev().for_each(|i| all.swap(i, r.below(i + 1)));
        all
    };
    let (nets, parts, wires) = (order(m.nets.len()), order(m.parts.len()), order(m.wires.len()));
    let mut to = vec![0; nets.len()];
    nets.iter().enumerate().for_each(|(new, old)| to[*old] = new);
    let name = |new: usize, n: &Net| if n.ground() { n.name.clone() } else { format!("{}{new}", ["Z", "A", "M"][new % 3]) };
    let mut other = Machine { moves: m.moves, ..Machine::default() };
    other.nets = nets.iter().enumerate().map(|(new, old)| Net { name: name(new, &m.nets[*old]), ..m.nets[*old].clone() }).collect();
    other.parts = parts.iter().map(|p| Part { pins: m.parts[*p].pins.iter().map(|n| to[*n]).collect(), ..m.parts[*p].clone() }).collect();
    other.wires = wires.iter().map(|w| (to[m.wires[*w].0], to[m.wires[*w].1])).collect();
    (other, to)
}

/// Whether a program says the same of a machine whatever its nets and parts are called and in which order they stand.
fn order(program: &str, options: &[&str]) {
    let number = |name: &str, usual: usize| {
        options.iter().find_map(|o| o.strip_prefix(name)?.strip_prefix('=')).map_or(usual, |v| v.parse().expect("a number"))
    };
    PROGRAM.set(program.to_string()).unwrap();
    let (machines, from, dir) = (number("machines", 1000), number("from", 0), work("order"));
    let which = |i: usize| (["core", "chips", "all", "moves"][i % 4], (from + i / 4) as u64);
    let until = Instant::now() + Duration::from_secs(60 * number("minutes", 10) as u64);
    let all = spread(machines, number("threads", THREADS), until, |i, thread| {
        let (profile, seed) = which(i);
        let m = random(profile, seed);
        let used = m.used();
        let nets: Vec<usize> = (0..m.nets.len()).filter(|n| used[*n] && !m.nets[*n].ground()).collect();
        let dir = dir.join(format!("machine{thread}"));
        let first = answers(&m, &dir, &nets.iter().map(|n| (*n, LIMIT)).collect::<Vec<_>>());
        let (other, to) = mixed(&m, &mut Random::new(seed ^ 0x0dde));
        let second = answers(&other, &dir, &nets.iter().map(|n| (to[*n], LIMIT)).collect::<Vec<_>>());
        let unread = first.unread.is_some() || second.unread.is_some();
        let two: Vec<String> = (nets.iter().zip(first.of.iter().zip(&second.of)))
            .filter(|(_, (a, b))| a != b && !unread)
            .map(|(n, (a, b))| format!("{}: {a:?}, mixed {b:?}", m.name(*n)))
            .collect();
        (nets.len(), unread, two)
    });
    let unlike: Vec<usize> = (0..all.len()).filter(|i| !all[*i].2.is_empty()).collect();
    for i in unlike.iter().take(20) {
        let (profile, seed) = which(*i);
        println!("`{profile} {seed}`: {}", all[*i].2.join("; "));
    }
    let nets = |of: fn(&(usize, bool, Vec<String>)) -> usize| all.iter().map(of).sum::<usize>();
    println!(
        "{} machines, {} nets: {} with another answer in {} machines; {} not read",
        all.len(),
        nets(|a| a.0),
        nets(|a| a.2.len()),
        unlike.len(),
        all.iter().filter(|a| a.1).count()
    );
}

/// How often a program is wrong, by cause, always on the same machines for the same `from`. What cannot be read counts
/// for nothing: then the result is worth nothing either.
fn judge(program: &str, options: &[&str]) {
    let option = |name: &str| options.iter().find_map(|o| o.strip_prefix(name)?.strip_prefix('='));
    let number = |name: &str, usual: f64| option(name).map_or(usual, |v| v.parse().unwrap_or_else(|_| panic!("{name} is a number")));
    if let Some(what) = options
        .iter()
        .find(|o| !["machines=", "minutes=", "threads=", "from=", "profile=", "shrink", "near"].iter().any(|k| o.starts_with(k)))
    {
        panic!("{what}: there are machines=, minutes=, threads=, from=, profile=, near and shrink");
    }
    let (machines, threads, from) =
        (number("machines", 20_000.0) as usize, number("threads", THREADS as f64) as usize, number("from", 0.0) as u64);
    PROGRAM.set(program.to_string()).unwrap();
    match Command::new(program).arg("--version").output() {
        Ok(o) => println!("{program}: {}", String::from_utf8_lossy(&o.stdout).trim()),
        Err(e) => {
            println!("WORTH NOTHING, {program:?} does not start: {e}");
            std::process::exit(2);
        }
    }
    let (dir, start) = (work("judge"), Instant::now());
    let profiles: Vec<&str> = option("profile").unwrap_or("core,chips,all,moves,pulses").split(',').collect();
    let which = |i: usize| (profiles[i % profiles.len()], from + (i / profiles.len()) as u64);
    let until = start + Duration::from_secs_f64(60.0 * number("minutes", 14.0));
    let all = spread(machines, threads, until, |i, thread| {
        let (profile, seed) = which(i);
        look(&random(profile, seed), &dir.join(format!("machine{thread}")), options.contains(&"near"), i % 5 == 0)
    });
    let sum = |of: fn(&Found) -> usize| all.iter().map(of).sum::<usize>();
    /// How much there is to read, which machine, which net, what it has.
    type Seen<'a> = (usize, usize, &'a str, f64);
    let mut causes: BTreeMap<(&str, &str), Vec<Seen>> = BTreeMap::new();
    let mut unread: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, f) in all.iter().enumerate() {
        if let Some(why) = &f.unread {
            // One reason for all nets, parts and lines.
            let kind = why.split('`').step_by(2).collect::<Vec<_>>().join("..");
            unread.entry(kind).or_default().push(i);
        }
        for (what, why, net, is) in &f.wrong {
            // One that says nothing else and is far off tells most.
            let size = f.size + if *what == PROOF && *is < LIMIT + 11.0 * MARGIN { 100 } else { 0 };
            causes.entry((what, why)).or_default().push((size, i, net, *is));
        }
    }
    println!(
        "{} machines of {machines} in {:.0} s{}",
        all.len(),
        start.elapsed().as_secs_f64(),
        if all.len() < machines { ": the time was over" } else { "" }
    );
    for what in [PROOF, LIST, EMPTY, ALARM, STRICT, SOFT, HARD, DOUBT] {
        let mut of: Vec<_> = causes.iter().filter(|((w, _), _)| *w == what).collect();
        of.sort_by_key(|(_, list)| std::cmp::Reverse(list.len()));
        for ((_, why), list) in of {
            let (_, i, net, is) = list.iter().min_by_key(|x| (x.0, x.1)).unwrap();
            let (profile, seed) = which(*i);
            println!("{:6} {what}: {why}; {net} has {is:.2} V in `show {profile} {seed}`", list.len());
            if options.contains(&"shrink") && ![LIST, HARD, STRICT].contains(&what) {
                let m = random(profile, seed);
                let place = why.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-");
                let small = smallest(
                    &m,
                    net,
                    if [PROOF, EMPTY].contains(&what) && options.contains(&"near") {
                        "near"
                    } else if what == PROOF {
                        "proof"
                    } else if what == EMPTY {
                        "empty"
                    } else if what == SOFT {
                        "soft"
                    } else {
                        "alarm"
                    },
                );
                let kind = match what {
                    PROOF | EMPTY if options.contains(&"near") => "near",
                    PROOF | EMPTY | SOFT => "proof",
                    _ => "alarm",
                };
                keep(&small, &dir.join(place.clone()), net, kind, why);
                println!("       {} in work/judge/{place}", kinds(&small));
            }
        }
    }
    if sum(|f| f.near) > 0 {
        println!("{:6} nets have been asked about with a limit just below what they have", sum(|f| f.near));
    }
    if sum(|f| f.idle) > 0 {
        println!("{:6} true proofs are about a net that is dead before the press as well: there is nothing to cut", sum(|f| f.idle));
    }
    let slow = (0..all.len()).filter(|i| all[*i].took > 5.0).count();
    if let Some(i) = (0..all.len()).max_by(|a, b| all[*a].took.total_cmp(&all[*b].took)).filter(|_| slow > 0) {
        let (profile, seed) = which(i);
        println!("{slow:6} machines took the program more than 5 s; the longest {:.0} s in `show {profile} {seed}`", all[i].took);
    }
    let late = unread.remove(LATE).unwrap_or_default().len();
    for (why, list) in &unread {
        let (profile, seed) = which(list[0]);
        println!("{:6} machines NOT READ by the program, as `show {profile} {seed}`: {why}", list.len());
    }
    let count = |what: &str| causes.iter().filter(|((w, _), _)| *w == what).map(|(_, l)| l.len()).sum::<usize>();
    let bad = unread.values().map(Vec::len).sum::<usize>();
    if sum(|f| f.lists) > 0 {
        println!("what J021 rests on: {} things not named in {} lists of each fifth machine", count(LIST), sum(|f| f.lists));
    }
    println!(
        "nets that stay alive and are not proved: {} through ordinary parts, {} of them with no more than a warning; {} only in small ways",
        sum(|f| f.plainly),
        count(SOFT),
        sum(|f| f.barely)
    );
    println!(
        "errors where only a small way is left: {}; warnings on right machines: {} of {}",
        count(HARD),
        count(DOUBT),
        sum(|f| f.doubted)
    );
    if sum(|f| f.empty) > 0 {
        println!("nothing to cut, it says (J022): wrong {} of {}", count(EMPTY), sum(|f| f.empty));
    }
    println!(
        "{}false proofs {} of {}, false alarms {} of {} and {} that J024 is for, ordinary ways with a warning only {} of {}{}{}",
        if bad > 0 { format!("WORTH NOTHING, {bad} of {} machines not read: ", all.len()) } else { String::new() },
        count(PROOF),
        sum(|f| f.proved),
        count(ALARM),
        sum(|f| f.refused),
        count(STRICT),
        count(SOFT),
        sum(|f| f.plainly),
        if late > 0 { format!(", {late} machines without an answer in 60 s") } else { String::new() },
        // Compare only what has seen the same machines.
        if all.len() < machines { format!(", only {} of {machines} machines in the time given", all.len()) } else { String::new() }
    );
    std::process::exit(if bad > 0 {
        2
    } else {
        i32::from([PROOF, LIST, EMPTY, ALARM, STRICT, SOFT].map(count).iter().sum::<usize>() + late > 0)
    });
}

/// Of the nets that a run found to be proved falsely: how many does the program take for dead before the press as
/// well? There the question whether there is anything to cut would have caught the mistake.
fn before(profile: &str, file: &Path) {
    let dir = work("before");
    let mut wrong: BTreeMap<u64, Vec<(String, String)>> = BTreeMap::new();
    for line in std::fs::read_to_string(file).unwrap().lines().skip(1) {
        let f: Vec<&str> = line.split(',').collect();
        let number = |i: usize| f.get(i).and_then(|t| t.parse::<f64>().ok());
        if let (Some(said), Some(after)) = (number(3), number(5))
            && said <= LIMIT
            && after > LIMIT + MARGIN
        {
            wrong.entry(f[0].parse().unwrap()).or_default().push((f[1].into(), f[12].into()));
        }
    }
    let mut count: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (seed, nets) in wrong {
        // A button that is the other way round is pressed when the true one is not.
        let mut m = random(profile, seed);
        let b = m.button().unwrap();
        let Button(c) = m.parts[b].kind else { unreachable!() };
        if *c == [true, false] {
            m.parts[b].pins.rotate_left(2);
        } else {
            let other = BUTTONS.iter().copied().find(|k| k.len() == c.len() && k.iter().zip(c).all(|(a, b)| a != b));
            m.parts[b].kind = Button(other.unwrap());
        }
        let s = said(&m, &dir);
        for (net, cause) in nets {
            let dead = s.volts.get(&net).copied().unwrap_or(0.0) <= LIMIT;
            for key in [cause, "all".into()] {
                let n = count.entry(key).or_default();
                *n = (n.0 + 1, n.1 + usize::from(dead));
            }
        }
    }
    for (cause, (nets, dead)) in count {
        println!("{cause}: {nets} nets proved falsely, {dead} of them dead for the program before the press as well");
    }
}

/// The table of a run with the causes looked for once more.
fn again(profile: &str, file: &Path, to: &Path) {
    let text = std::fs::read_to_string(file).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let new = spread(lines.len(), THREADS, far_away(), |i, _| {
        let mut f: Vec<String> = lines[i].split(',').map(String::from).collect();
        let (alarm, proof) = (f.len() > 12 && f[11].starts_with("FALSE"), f.len() > 12 && !f[12].is_empty() && f[12] != "cause");
        if alarm || proof {
            let m = random(profile, f[0].parse().unwrap());
            let net = m.find(&f[1]).unwrap();
            if alarm {
                f[11] = excuses(&m, net, LIMIT).0.into();
            }
            if proof {
                f[12] = cause(&m, net, f[3].parse().unwrap());
            }
        }
        f.join(",") + "\n"
    });
    std::fs::write(to, new.concat()).unwrap();
}

/// States taken at random, in ngspice and here.
/// The pins that move, here and in ngspice: the means of all nets where one of them has made something.
fn pumps(profile: &str, from: u64, to: u64) {
    let file = work("spice").join("pump.cir");
    // Else it would take minutes of ngspice's time until all is as it stays.
    let wet = |pressed: bool| Case { pressed, wet: true, ..Case::default() };
    let (mut all, mut silent, mut far) = (0, 0, Vec::new());
    for seed in from..to {
        let m = random(profile, seed);
        let case = wet(true);
        let truth = m.truth(&case);
        let Some(w) = truth.iter().filter(|w| w.moved.is_some()).max_by(|a, b| a.volts.total_cmp(&b.volts)) else { continue };
        // It says 0 V of everything when it has given up on the way.
        let deck = m.moving_deck(&case, &w.state, w.moved.unwrap());
        let Some(theirs) = ngspice(&deck, &file).filter(|t| t.iter().any(|v| v.abs() > 1e-6)) else {
            silent += 1;
            continue;
        };
        all += 1;
        let (k, off) = (w.at[1..].iter().zip(&theirs)).map(|(a, b)| (a - b).abs()).enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        far.push((off, seed, w.at[k + 1], theirs[k]));
        if off > 0.3 {
            let (nodes, n) = m.nodes(None);
            let names = m.named(&nodes, n);
            let two = names[1..].iter().zip(w.at[1..].iter().zip(&theirs)).map(|(n, (a, b))| format!("{n} {a:.3}/{b:.3}"));
            println!("seed {seed}, here/there: {}", two.collect::<Vec<_>>().join(", "));
        }
    }
    far.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("{all} machines in motion, {silent} without an answer of ngspice");
    println!("within 50 mV: {}, within 300 mV: {}", far.iter().filter(|f| f.0 < 0.05).count(), far.iter().filter(|f| f.0 < 0.3).count());
    far.iter().take(12).for_each(|f| println!("{:.3} V off, seed {}: {:.3} V here, {:.3} V there", f.0, f.1, f.2, f.3));
}

fn spice(profile: &str, from: u64, to: u64) {
    let file = work("spice").join("deck.cir");
    let (mut states, mut nodes, mut silent, mut other, mut shorts, mut unsolved) = (0, 0, 0, 0, 0, 0);
    let mut far: Vec<(f64, u64, String)> = Vec::new();
    for seed in from..to {
        let m = random(profile, seed);
        let mut r = Random::new(seed ^ 0x5a5a);
        let case = Case { pressed: r.chance(50), ..Case::default() };
        let (of, n) = m.nodes(None);
        let free = m.free(&case);
        for _ in 0..2 {
            let state: Vec<usize> = free.iter().map(|f| r.below(f.states(&m))).collect();
            let c = m.circuit(&case, &free, &state, &of, n);
            let found = c.states(None);
            // Without a hint, so that ngspice has to find it alone.
            let Some(theirs) = ngspice(&m.deck(&case, &state, &BTreeSet::new(), None), &file) else {
                silent += 1;
                continue;
            };
            if found.is_empty() {
                unsolved += 1;
                println!("nothing found: seed {seed}, pressed {}, {state:?}", case.pressed);
                continue;
            }
            // More than 5 A from a supply: a short, in which only the resistance of diodes counts.
            if c.src.iter().any(|(p, m, v, g)| ((v - (found[0][*p] - found[0][*m])) * g).abs() > 5.0) {
                shorts += 1;
                continue;
            }
            states += 1;
            nodes += n - 1;
            let off = |v: &Vec<f64>| v[1..].iter().zip(&theirs).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            let best = found.iter().map(&off).fold(f64::INFINITY, f64::min);
            if best > 0.05 {
                // Two states are possible: is ours one that ngspice accepts?
                let accepted = found.iter().all(|v| {
                    ngspice(&m.deck(&case, &state, &BTreeSet::new(), Some(v)), &file)
                        .is_some_and(|t| v[1..].iter().zip(&t).all(|(a, b)| (a - b).abs() < 0.05))
                });
                other += usize::from(accepted && !found.is_empty());
                if !accepted || found.is_empty() {
                    far.push((best, seed, format!("{state:?}")));
                }
            } else {
                far.push((best, seed, String::new()));
            }
        }
    }
    far.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!(
        "{states} states, {nodes} voltages; besides {shorts} with a short, {silent} without an answer of ngspice, {unsolved} without one here"
    );
    println!("{other} where ngspice takes another of several states and stays in ours if it begins there");
    println!("within 1 mV: {}, within 50 mV: {}", far.iter().filter(|f| f.0 < 1e-3).count(), far.iter().filter(|f| f.0 < 0.05).count());
    far.iter().take(12).for_each(|f| println!("{:.4} V off, seed {} {}", f.0, f.1, f.2));
}
