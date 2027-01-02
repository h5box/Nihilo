//! A board that says how it is over a cable, `registry/firmware/live`, and the end of it at the computer: held against the simulated circuit, which knows
//! what is true. The board is that of `registry/firmware/live/test`, on the smallest chip that can do it.

mod cli;

use nihilo::Context;
use nihilo::dev::port::{Board, Button, News, framed};
use nihilo::dev::record::{Record, What};
use nihilo::step::Server;
use nihilo_ir::{Action, Diag, Fidelity};
use nihilo_lang::{Project, compile};
use nihilo_native::build_firmware;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock, atomic::AtomicBool};

/// Seconds between two looks of the computer at its port.
const LOOK: f64 = 0.005;

fn device() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/firmware/live/test")
}

/// The sum that its program says, and the file it is in.
fn made() -> &'static (u32, PathBuf) {
    static MADE: OnceLock<(u32, PathBuf)> = OnceLock::new();
    MADE.get_or_init(|| built(&device()))
}

fn built(dir: &Path) -> (u32, PathBuf) {
    let project = Project::load(dir).unwrap();
    let design = compile(&project).design.unwrap();
    let made = build_firmware(&project, &design).unwrap();
    (made[0].program.expect("its program has a sum"), made[0].elf.clone())
}

fn program() -> u32 {
    made().0
}

/// A repeatable stream of numbers: xorshift of G. Marsaglia, 2003.
struct Chance(u32);

impl Chance {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    /// Changes a bit of one byte in `of`.
    fn spoils(&mut self, bytes: &mut [u8], of: u32) {
        for b in bytes {
            if self.next().is_multiple_of(of) {
                *b ^= 1 << (self.next() % 8);
            }
        }
    }
}

struct Table {
    server: Server,
    /// The end of the cable, and the nets that are looked at.
    end: &'static str,
    nets: &'static [&'static str],
    board: Board,
    now: f64,
    /// Whether bytes get through to the board, and from it.
    cable: (bool, bool),
    /// One byte in so many is spoilt, both ways.
    noise: Option<(Chance, u32)>,
    news: Vec<News>,
    /// V, at the last look.
    volts: Value,
    /// What `nihilo dev` would write down, if it is asked for.
    record: Option<Record>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect()
}

impl Table {
    fn new(program: u32) -> Table {
        Table::of(device(), program, "term", &["LAMP", "VSENSE", "V3V3"])
    }

    fn of(dir: PathBuf, program: u32, end: &'static str, nets: &'static [&'static str]) -> Table {
        let mut quiet = |_: &str| {};
        let mut ctx = Context { dir, progress: &mut quiet, cancel: Arc::new(AtomicBool::new(false)) };
        let server = Server::start(&mut ctx, Fidelity::Fast).unwrap_or_else(|d| panic!("{d:?}"));
        let board = Board::new(vec![program]);
        Table { server, end, nets, board, now: 0.0, cable: (true, true), noise: None, news: Vec::new(), volts: Value::Null, record: None }
    }

    /// One that has said who it is.
    fn ready() -> Table {
        let mut t = Table::new(program());
        t.goes(0.5);
        assert!(t.news.iter().any(|n| matches!(n, News::Here { right: true, .. })), "{:?}", t.news);
        t.news.clear();
        t
    }

    fn step(&mut self, seconds: f64, send: &[u8], set: &Value) -> Vec<u8> {
        let send = if send.is_empty() { json!({}) } else { json!({ (self.end): hex(send) }) };
        let r = json!({ "do": "step", "seconds": seconds, "send": send, "set": set, "volts": self.nets });
        let a = self.server.answer(serde_json::from_value(r).unwrap()).unwrap();
        self.volts = a["volts"].clone();
        self.now += seconds;
        bytes(a["heard"][self.end].as_str().unwrap_or_default())
    }

    fn look(&mut self) {
        self.board.passes(self.now);
        let mut said = self.board.says();
        self.keeps_what_goes(&said);
        if let Some((chance, of)) = &mut self.noise {
            chance.spoils(&mut said, *of);
        }
        let mut heard = self.step(LOOK, if self.cable.0 { &said } else { &[] }, &json!({}));
        if let Some((chance, of)) = &mut self.noise {
            chance.spoils(&mut heard, *of);
        }
        if self.cable.1 {
            self.board.hears(self.now, &heard);
        }
        self.takes_news();
    }

    fn keeps_what_goes(&mut self, said: &[u8]) {
        if let Some(r) = self.record.as_mut().filter(|_| !said.is_empty()) {
            r.keeps(self.now, What::Sent(hex(said))).unwrap();
        }
    }

    fn takes_news(&mut self) {
        let news = self.board.news();
        if let Some(r) = &mut self.record {
            for n in &news {
                // Every order here is a 1.
                let order = |taken| What::Order { send: hex(b"1"), numbers: None, taken };
                let what = if let News::Order { taken, .. } = n { Some(order(*taken)) } else { What::of(n) };
                what.into_iter().for_each(|w| r.keeps(self.now, w).unwrap());
            }
        }
        self.news.extend(news);
    }

    /// Nothing goes to the board.
    fn keeps_still(&mut self, seconds: f64) {
        if seconds > 0.0 {
            let heard = self.step(seconds, &[], &json!({}));
            self.board.hears(self.now, &heard);
            self.takes_news();
        }
    }

    fn goes(&mut self, seconds: f64) {
        (0..(seconds / LOOK).round() as usize).for_each(|_| self.look());
    }

    /// One number by its name.
    fn sets_number(&mut self, name: &str, value: f64) -> Result<u8, Diag> {
        self.board.sets(self.now, &[(name.to_string(), value)].into()).map(|(number, _)| number)
    }

    fn is_lit(&self) -> bool {
        self.volts["LAMP"].as_f64().unwrap() < 1.0
    }

    /// Seconds until the lamp is dark.
    fn dark_after(&mut self, most: f64) -> f64 {
        let since = self.now;
        while self.is_lit() {
            assert!(self.now - since < most, "it still shines");
            self.look();
        }
        self.now - since
    }

    fn lights(&mut self) {
        self.board.presses(self.now).unwrap();
        self.board.orders(self.now, b"1").unwrap();
        self.goes(0.05);
        assert!(self.is_lit(), "{:?}", self.news);
    }

    fn rows(&self) -> Vec<(f64, Vec<f64>)> {
        self.news
            .iter()
            .filter_map(|n| if let News::Row { seconds, values } = n { Some((*seconds, values.clone())) } else { None })
            .collect()
    }

    /// Something is done to the bench, and what the board says meanwhile is heard.
    fn sets(&mut self, what: &Value) {
        let heard = self.step(LOOK, &[], what);
        self.board.hears(self.now, &heard);
        self.news.extend(self.board.news());
    }

    /// For so long nothing gets to the board. Then all of it comes at once, as over a connection that loses nothing.
    fn holds_up(&mut self, seconds: f64) {
        let mut late = Vec::new();
        for _ in 0..(seconds / LOOK).round() as usize {
            self.board.passes(self.now);
            let said = self.board.says();
            self.keeps_what_goes(&said);
            late.extend(said);
            let heard = self.step(LOOK, &[], &json!({}));
            self.board.hears(self.now, &heard);
            self.takes_news();
        }
        let heard = self.step(LOOK, &late, &json!({}));
        self.board.hears(self.now, &heard);
        self.goes(0.1);
    }
}

/// zlib and binascii of Python find the same sums, and what Python has framed is understood.
#[test]
fn python_agrees() {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    if !Command::new(&python).arg("--version").output().is_ok_and(|o| o.status.success()) {
        println!("skipped: no Python (set NIHILO_PYTHON)");
        return;
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/port/referee.py");
    let out = Command::new(&python).arg(script).arg(&made().1).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let (sum, frames) = said.trim().split_once(' ').unwrap();
    assert_eq!(sum.parse::<u32>().unwrap(), program());
    let mut board = Board::new(vec![program()]);
    board.hears(0.0, &bytes(frames));
    let news = board.news();
    assert!(matches!(&news[0], News::Here { channels, right: true, .. } if channels[0].name == "turn" && channels[0].unit == "rad"));
    assert_eq!(news[1..], [News::Row { seconds: 2.5, values: vec![-1.5] }]);
}

#[test]
fn it_says_what_is_true() {
    let mut t = Table::new(program());
    t.goes(0.5);
    let Some(News::Here { channels, right: true, .. }) = t.news.first() else { panic!("{:?}", t.news) };
    let names: Vec<_> = channels.iter().map(|c| (c.name.as_str(), c.unit.as_str())).collect();
    assert_eq!(names, [("volts VSENSE", "V"), ("volts V3V3", "V"), ("lit", ""), ("left", "rad/s"), ("right", "rad/s")]);
    for volts in [3.3, 3.0] {
        t.step(0.05, &[], &json!({ "main.volts": volts }));
        t.news.clear();
        t.goes(1.0);
        let rows = t.rows();
        // It says 100 a second, as its program wants, and the line has room for them.
        assert!((98..=102).contains(&rows.len()), "{} rows", rows.len());
        assert!(rows.windows(2).all(|w| (w[1].0 - w[0].0 - 0.01).abs() < 0.002), "{rows:?}");
        let (_, last) = rows.last().unwrap();
        for (said, net) in last.iter().zip(["VSENSE", "V3V3"]) {
            // The reference of the chip is good to 2 %, and its converter to a few steps of 1024.
            let is = t.volts[net].as_f64().unwrap();
            assert!((said - is).abs() < 0.03 * is, "{net}: {said}, is {is}");
        }
    }
    assert_eq!(t.board.damaged, 0);
    // What people are to read goes the same way, and what they say comes there only with the button.
    t.board.presses(t.now).unwrap();
    t.board.orders(t.now, b"1?").unwrap();
    t.goes(0.1);
    assert!(t.news.contains(&News::Text(b"lit\n".to_vec())) && t.is_lit(), "{:?}", t.news);
    assert!(t.news.contains(&News::Order { number: 1, taken: Some(true) }));
}

/// `left` and `right` of the program: several at one moment, none of them if one is beyond its limits, and limits that change while it runs.
#[test]
fn numbers_by_their_names() {
    let mut t = Table::new(program());
    t.goes(0.5);
    let limits = |t: &Table| -> Vec<(String, f64, f64)> {
        let here = t.news.iter().rev().find_map(|n| if let News::Here { takes, texts: true, .. } = n { Some(takes) } else { None });
        here.unwrap().iter().map(|x| (x.name.clone(), x.least(), x.most())).collect()
    };
    assert_eq!(limits(&t), [("left".into(), -5.0, 5.0), ("right".into(), -5.0, 5.0)]);
    let both = |left: f64, right: f64| [("left".to_string(), left), ("right".to_string(), right)].into();
    let wheels = |t: &Table| -> Vec<[f64; 2]> { t.rows().iter().map(|r| [r.1[3], r.1[4]]).collect() };
    let answers =
        |t: &Table| -> Vec<_> { t.news.iter().filter_map(|n| if let News::Order { taken, .. } = n { *taken } else { None }).collect() };

    t.board.presses(t.now).unwrap();
    t.news.clear();
    t.board.sets(t.now, &both(1.5, -1.25)).unwrap();
    t.goes(0.2);
    let seen = wheels(&t);
    assert!(seen.iter().all(|w| [[0.0, 0.0], [1.5, -1.25]].contains(w)) && seen.last() == Some(&[1.5, -1.25]), "{seen:?}");
    assert_eq!(answers(&t), [true]);

    // Somebody else at the end of the line, who does not know the limits: the board takes none of the two, and neither a
    // number that it does not have, one twice, nor half a one.
    let set = |which: u8, value: i32| [&[which][..], &value.to_le_bytes()].concat();
    let wrong = [[set(0, 100), set(1, 501)].concat(), set(0, -501), set(2, 0), [set(0, 1), set(0, 2)].concat(), set(0, 100)[..4].to_vec()];
    for (i, body) in wrong.iter().enumerate() {
        t.news.clear();
        let said = framed(&[&[b'V', 100 + i as u8][..], body].concat());
        let heard = t.step(LOOK, &[&[0][..], &said].concat(), &json!({}));
        t.board.hears(t.now, &heard);
        t.goes(0.1);
        assert_eq!(wheels(&t).last(), Some(&[1.5, -1.25]), "{i}");
    }

    // Its limits change, and the computer knows it without having asked.
    t.news.clear();
    t.board.sets(t.now, &both(5.0, 5.0)).unwrap();
    t.goes(0.2);
    assert_eq!((wheels(&t).last(), answers(&t)), (Some(&[5.0, 5.0]), vec![true]));
    assert_eq!(limits(&t), [("left".into(), -5.0, 5.0), ("right".into(), -2.5, 2.5)]);
    assert!(t.sets_number("right", 2.51).unwrap_err().message.contains("-2.5 to 2.5 rad/s for `right`"));
    t.sets_number("right", 2.5).unwrap();
    t.goes(0.1);
    assert_eq!(wheels(&t).last(), Some(&[5.0, 2.5]), "the other one stays");
    t.board.lets_go();
    t.goes(0.1);
    assert_eq!(wheels(&t).last(), Some(&[0.0, 0.0]));
}

#[test]
fn letting_go_stops_it() {
    let mut t = Table::ready();
    assert!(t.board.orders(t.now, b"1").is_err() && !t.is_lit());
    t.lights();
    // As long as somebody holds it.
    t.goes(2.0);
    assert!(t.is_lit());
    t.board.lets_go();
    let told = t.dark_after(0.05);
    // The computer is dead: nothing comes from it any more.
    t.goes(0.2);
    t.lights();
    t.goes(0.5);
    t.cable.0 = false;
    let dead = t.dark_after(0.35);
    assert!(dead > 0.15, "{dead}");
    println!("dark {:.0} ms after letting go, {:.0} ms after the last word of a computer", 1e3 * told, 1e3 * dead);
}

const NONE: [u8; 0] = [];

/// Of which presses the board says that it has heard, in all that has come from it
fn heard_of(said: &[u8]) -> Vec<u8> {
    let frames = said.split_inclusive(|b| *b == 0);
    frames.filter_map(|f| (1..=u8::MAX).find(|n| framed(&[b'W', *n]) == f)).collect()
}

/// Whoever asks gets to know that the board has heard of this press, and only while what is ordered counts.
#[test]
fn it_says_that_it_has_heard_of_the_button() {
    let mut t = Table::ready();
    let sign = |press: u8| framed(&[b'A', press]);
    let asks = |press: u8| framed(&[b'W', press]);
    let mut says = |bytes: &[Vec<u8>]| {
        let mut said = t.step(LOOK, &bytes.concat(), &json!({}));
        for _ in 0..9 {
            said.extend(t.step(LOOK, &[], &json!({})));
        }
        heard_of(&said)
    };
    // Once for each time, and nothing of itself.
    assert_eq!(says(&[sign(7)]), NONE);
    assert_eq!(says(&[sign(7), asks(7)]), [7]);
    assert_eq!(says(&[sign(7)]), NONE);
    assert_eq!(says(&[sign(7), asks(7)]), [7]);
    assert_eq!(says(&[asks(6)]), NONE, "of another press");
    // Nobody holds it any more.
    assert_eq!(says(&[framed(b"X"), asks(7)]), NONE);
    assert_eq!(says(&[sign(9), asks(9)]), [9]);
    // It has stopped by itself: the same press does not count again, the next one does.
    for _ in 0..8 {
        says(&[]);
    }
    assert_eq!(says(&[sign(9), asks(9)]), NONE);
    assert_eq!(says(&[sign(10), asks(10)]), [10]);
}

/// The computer says that the button is held when the board has said so, be the question or the answer lost, and that nobody knows when it says nothing of it.
#[test]
fn the_button_waits_for_the_board() {
    let mut t = Table::ready();
    let goes = |t: &mut Table, seconds: f64| (t.goes(seconds), t.board.button()).1;
    t.board.presses(t.now).unwrap();
    assert_eq!(t.board.button(), Button::Pressed);
    assert_eq!(goes(&mut t, 0.05), Button::Held);
    assert_eq!(goes(&mut t, 2.0), Button::Held);
    t.board.lets_go();
    assert_eq!(goes(&mut t, 0.1), Button::Free);
    // One of the two ways is cut: what is asked does not get there, and then what is answered.
    for way in [false, true] {
        t.board.presses(t.now).unwrap();
        t.cable = (way, !way);
        assert_eq!(goes(&mut t, 0.6), Button::Pressed);
        if !way {
            assert_eq!(goes(&mut t, 0.6), Button::Unanswered);
        }
        t.cable = (true, true);
        assert_eq!(goes(&mut t, 0.2), Button::Held);
        t.board.lets_go();
        t.goes(0.1);
    }
    // It costs no row.
    t.news.clear();
    t.board.presses(t.now).unwrap();
    t.goes(1.0);
    assert!(t.rows().windows(2).all(|w| (w[1].0 - w[0].0 - 0.01).abs() < 0.002), "{:?}", t.rows());
}

/// All signs are on their way for longer than the board waits, and come then, with an order behind them; and what it says meanwhile is lost. It does not go
/// on by itself, whoever still holds the button, and says that it has stopped.
#[test]
fn signs_that_are_late() {
    let mut t = Table::ready();
    for _ in 0..2 {
        t.lights();
        t.goes(0.3);
        t.news.clear();
        let (since, mut late) = (t.now, Vec::new());
        while t.now - since < 0.4 {
            t.board.passes(t.now);
            late.extend(t.board.says());
            t.step(LOOK, &[], &json!({}));
        }
        assert!(!t.is_lit() && t.board.is_held(), "it has stopped by itself, and nobody at the computer knows");
        let number = t.board.orders(t.now, b"1").unwrap();
        late.extend(t.board.says());
        let heard = t.step(LOOK, &late, &json!({}));
        t.board.hears(t.now, &heard);
        t.goes(0.1);
        assert!(!t.is_lit(), "{:?}", t.news);
        assert_eq!(t.news.iter().filter(|n| **n == News::Stopped).count(), 1, "{:?}", t.news);
        assert!(t.news.contains(&News::Order { number, taken: Some(false) }) && !t.board.is_held(), "{:?}", t.news);
        let why = t.board.orders(t.now, b"1").unwrap_err();
        assert!(why.message.contains("stopped by itself") && why.help.unwrap().contains("press it once more"));
        t.goes(0.5);
        assert!(!t.is_lit() && !t.board.is_held());
        t.board.lets_go();
        t.goes(0.1);
    }
    t.lights();
}

/// `nihilo compare` holds the record of that against a board which stops where the real one has stopped by itself: nothing differs, before it, after it and at the next press.
#[test]
fn a_record_of_signs_that_were_late() {
    let dir = std::env::temp_dir().join(format!("nihilo-late-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let mut t = Table::new(program());
    t.record = Some(Record::begin(&dir).unwrap());
    t.sets(&json!({ "main.volts": 3.3 }));
    t.goes(0.5);
    // So long after the press, after the order, and nothing gets there for so long.
    for (press, order, hold) in [(0.0, 0.23, 0.4), (0.07, 0.02, 0.5), (0.31, 0.09, 0.32)] {
        t.board.presses(t.now).unwrap();
        t.goes(press);
        t.board.orders(t.now, b"1").unwrap();
        t.goes(order);
        assert!(t.is_lit());
        t.news.clear();
        t.holds_up(hold);
        assert!(!t.is_lit() && t.news.contains(&News::Stopped), "{:?}", t.news);
        t.goes(0.2);
        t.board.lets_go();
        t.goes(0.13);
    }
    t.lights();
    t.goes(0.4);
    t.board.lets_go();
    t.goes(0.2);
    let mut record = t.record.take().unwrap();
    record.flushes().unwrap();
    let v = cli::nihilo(&device(), &["compare", record.path().to_str().unwrap(), "alone"]);
    std::fs::remove_dir_all(&dir).unwrap();
    let all: Vec<&str> = v["result"]["real"].as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap()).collect();
    assert!(v["ok"] == true && all == ["left", "lit", "right", "volts V3V3", "volts VSENSE"], "{v:#}");
    let run = &v["result"]["runs"][0];
    assert!(run["orders"] == 4 && run["stopped"] == 3 && v["diagnostics"].as_array().is_none_or(Vec::is_empty), "{v:#}");
}

/// Somebody lets go as soon as the board has said once that its light shines, and has ordered that at whatever moment between two rows, of which there is one each 50 ms. What the board has answered
/// before a row it has done before that row, so the simulated one says each of these short lights as well. This board falls behind the clock each time, as one that is simulated on a computer with much
/// to do: so the record does not know to 10 ms when the order got there.
#[test]
fn a_record_of_lights_as_short_as_a_row() {
    const BEHIND: f64 = 0.008;
    let board = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/truth/stm32g431-live");
    let (program, _) = built(&board);
    let dir = std::env::temp_dir().join(format!("nihilo-short-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let mut t = Table::of(board.clone(), program, "pc", &["VREF"]);
    t.record = Some(Record::begin(&dir).unwrap());
    t.goes(0.5);
    for ms in 0..50 {
        t.board.presses(t.now).unwrap();
        t.goes(0.1);
        let since = t.now;
        // The clock of the computer goes on, and the board does not.
        t.now += BEHIND;
        t.board.orders(t.now, b"1").unwrap();
        t.news.clear();
        while t.rows().last().is_none_or(|r| r.1[1] == 0.0) {
            assert!(t.now - since < 0.2, "{ms}: {:?}", t.news);
            t.look();
        }
        t.board.lets_go();
        t.goes(0.095);
        assert_eq!(t.rows().last().unwrap().1[1], 0.0, "{ms}");
        // The next one comes at another moment between two rows.
        let some = f64::from((51 - (((t.now - since - BEHIND) * 1000.0).round() as i32 + 100) % 50) % 50) / 1000.0;
        t.keeps_still(some);
    }
    t.goes(0.2);
    let mut record = t.record.take().unwrap();
    record.flushes().unwrap();
    let v = cli::nihilo(&board, &["compare", record.path().to_str().unwrap()]);
    std::fs::remove_dir_all(&dir).unwrap();
    let all = v["result"]["real"].as_array().unwrap_or_else(|| panic!("{v:#}"));
    assert!(v["ok"] == true && all.len() == 4 && v["result"]["runs"][0]["orders"] == 50, "{v:#}");
}

/// The cable is pulled at each byte of what lights the lamp.
#[test]
fn a_cable_that_is_pulled() {
    let mut t = Table::ready();
    let mut obeyed = 0;
    for cut in 0.. {
        t.board.presses(t.now).unwrap();
        t.board.orders(t.now, b"1").unwrap();
        let said = t.board.says();
        let whole = cut >= said.len();
        let heard = t.step(LOOK, &said[..cut.min(said.len())], &json!({}));
        t.board.hears(t.now, &heard);
        t.cable = (false, false);
        t.goes(0.05);
        assert!(!t.is_lit() || cut + 1 >= said.len(), "with {cut} of {} bytes", said.len());
        obeyed += usize::from(t.is_lit());
        if t.is_lit() {
            t.dark_after(0.35);
        }
        t.goes(1.1);
        assert!(!t.is_lit() && t.news.contains(&News::Gone));
        assert!(t.board.presses(t.now).unwrap_err().message.contains("none is there"));
        // It is plugged in again: everybody looks on, and nothing is done once more.
        t.news.clear();
        t.cable = (true, true);
        t.goes(1.0);
        assert!(t.news.iter().any(|n| matches!(n, News::Here { right: true, .. })), "{cut}: {:?}", t.news);
        assert!(!t.is_lit() && !t.board.is_held() && t.board.orders(t.now, b"1").is_err());
        t.news.clear();
        if whole {
            break;
        }
    }
    assert!(obeyed >= 1, "all of it lights the lamp");
}

#[test]
fn what_is_spoilt_does_no_harm() {
    let mut t = Table::ready();
    t.noise = Some((Chance(0x2545_f491), 60));
    let mut refused = 0;
    for i in 0..40 {
        // A button that is pressed again and again, for a question takes the board for somebody new.
        if t.board.presses(t.now).is_ok() && t.board.orders(t.now, b"1").is_err() {
            refused += 1;
        }
        t.goes(0.1);
        if i % 4 == 3 {
            t.board.lets_go();
            t.noise.as_mut().unwrap().1 = 60;
            t.dark_after(0.35);
        }
    }
    let rows = t.rows();
    assert!(rows.len() > 100 && t.board.damaged > 50, "{} rows, {} damaged, {refused} refused", rows.len(), t.board.damaged);
    let is = ["VSENSE", "V3V3"].map(|net| t.volts[net].as_f64().unwrap());
    let wrong: Vec<_> = rows.iter().filter(|(_, v)| v.iter().zip(is).any(|(said, is)| (said - is).abs() > 0.03 * is)).collect();
    assert!(wrong.is_empty(), "{wrong:?}");
    // And a flood of whatever: a frame that never ends, then anything.
    t.noise = None;
    let mut chance = Chance(1);
    for i in 0..100 {
        let flood: Vec<u8> = (0..50).map(|_| if i < 50 { 0x55 } else { chance.next() as u8 }).collect();
        let heard = t.step(LOOK, &flood, &json!({}));
        t.board.hears(t.now, &heard);
        assert!(!t.is_lit());
    }
    t.news.clear();
    t.board.news();
    t.goes(1.0);
    assert!(t.rows().len() > 80, "{} rows", t.rows().len());
    t.lights();
}

#[test]
fn a_board_that_starts_again() {
    let mut t = Table::ready();
    t.lights();
    t.step(0.05, &[], &json!({ "main.volts": 0 }));
    t.step(0.02, &[], &json!({ "main.volts": 3.3 }));
    t.goes(0.3);
    assert!(t.news.contains(&News::Restarted), "{:?}", t.news);
    assert!(!t.is_lit() && !t.board.is_held() && t.board.orders(t.now, b"1").is_err());
    t.lights();
}

#[test]
fn another_program_is_not_moved() {
    let mut t = Table::new(program() ^ 1);
    t.goes(0.5);
    assert!(t.news.iter().any(|n| matches!(n, News::Here { right: false, .. })) && !t.rows().is_empty());
    assert!(t.board.presses(t.now).unwrap_err().message.contains("another program"));
}

/// The program that waits for the first real board, `examples/truth/rp2040-live`, over the USB of an RP2040. What its light does the lamp knows.
#[test]
fn a_light_obeys_over_usb() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/truth/rp2040-live");
    let (program, _) = built(&dir);
    let mut t = Table::of(dir, program, "pc", &["V3V3"]);
    // Red, green and blue of its only pixel.
    let light = |t: &mut Table| t.server.pictures().unwrap().remove(0).bytes().unwrap();
    t.goes(1.0);
    let Some(News::Here { channels, right: true, starts: true, .. }) = t.news.first() else { panic!("{:?}", t.news) };
    assert_eq!(channels.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["temperature brain.mcu", "lit", "orders", "lost"]);
    let said = t.rows();
    assert!(said.iter().all(|(_, v)| (15.0..35.0).contains(&v[0]) && v[1..3] == [0.0, 0.0]) && said.len() > 20, "{said:?}");
    assert!(said.iter().all(|(_, v)| v[3] == 0.0), "{said:?}");
    assert_eq!(light(&mut t), [0, 0, 0]);
    assert!(t.board.orders(t.now, b"g").is_err());

    t.board.presses(t.now).unwrap();
    t.board.orders(t.now, b"g\n").unwrap();
    t.goes(0.6);
    assert_eq!(light(&mut t), [0, 12, 0]);
    assert_eq!(t.rows().last().unwrap().1[1..], [1.0, 1.0, 0.0]);
    t.board.lets_go();
    t.goes(0.05);
    assert_eq!(light(&mut t), [0, 0, 0], "let go");

    // The computer dies with the finger on the button.
    t.board.presses(t.now).unwrap();
    t.board.orders(t.now, b"w").unwrap();
    t.goes(0.1);
    assert_eq!(light(&mut t), [12, 12, 12]);
    t.cable = (false, false);
    t.goes(0.4);
    assert_eq!(light(&mut t), [0, 0, 0], "0.3 s without a sign");
}

/// A board whose light obeys: what it says of the net `reference` is true to `near` V, and `shines` tells from the volts whether there is light.
fn a_light_obeys(name: &str, nets: &'static [&'static str; 2], near: f64, shines: impl Fn(f64) -> bool) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/truth").join(name);
    let (program, _) = built(&dir);
    let mut t = Table::of(dir, program, "pc", nets);
    let shines = |t: &Table| shines(t.volts[nets[1]].as_f64().unwrap());
    t.goes(1.0);
    let Some(News::Here { channels, right: true, starts: true, .. }) = t.news.first() else { panic!("{:?}", t.news) };
    let names: Vec<_> = channels.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, [&format!("volts {}", nets[0])[..], "lit", "orders", "lost"]);
    let (said, volts) = (t.rows(), t.volts[nets[0]].as_f64().unwrap());
    assert!(said.len() > 10 && said.iter().all(|(_, v)| (v[0] - volts).abs() < near && v[1..3] == [0.0, 0.0]), "{volts}: {said:?}");
    assert!(!shines(&t));

    t.board.presses(t.now).unwrap();
    t.board.orders(t.now, b"1").unwrap();
    t.goes(0.6);
    assert!(shines(&t));
    assert_eq!(t.rows().last().unwrap().1[1..3], [1.0, 1.0]);
    t.board.lets_go();
    t.goes(0.05);
    assert!(!shines(&t), "let go");

    // The computer dies with the finger on the button.
    t.board.presses(t.now).unwrap();
    t.board.orders(t.now, b"1").unwrap();
    t.goes(0.05);
    assert!(shines(&t));
    t.cable = (false, false);
    t.goes(0.2);
    assert!(shines(&t));
    t.goes(0.15);
    assert!(!shines(&t), "0.3 s without a sign");
}

/// `examples/truth/stm32f103-live` runs from the RAM and speaks through the first serial port. Its light hangs on the supply. The reference that it measures by is 1.16 to 1.26 V (DS5319 table 12), and
/// here 1.2 V; one step of the converter is 3 mV of the supply at most.
#[test]
fn a_light_obeys_over_a_serial_cable() {
    a_light_obeys("stm32f103-live", &["V3V3", "lamp.K"], 0.006, |volts| volts < 1.0);
}

/// `examples/truth/stm32g431-live`, put into the RAM by a debugger.
#[test]
fn a_light_obeys_beside_a_debugger() {
    a_light_obeys("stm32g431-live", &["VREF", "lamp.A"], 0.006, |volts| volts > 1.0);
}

/// The program for a small servo, `examples/truth/rp2040-servo`, by the length of the pulses on its wire.
#[test]
fn a_servo_hears_pulses_while_somebody_holds() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/truth/rp2040-servo");
    let (program, _) = built(&dir);
    let mut t = Table::of(dir, program, "pc", &["servo.SIG", "HORN"]);
    // us of the pulses that begin within so many seconds, and us between their beginnings: to 10 us.
    let pulses = |t: &mut Table, seconds: f64| {
        const FINE: f64 = 10e-6;
        let (mut out, mut high, mut last): (Vec<f64>, _, Option<f64>) = (Vec::new(), None, None);
        let mut apart = Vec::new();
        // One that is on its way is none of these.
        while t.volts["servo.SIG"].as_f64().unwrap() > 1.65 {
            t.goes(LOOK);
        }
        // The last one is waited for, but not 2.5 ms.
        let whole = (seconds / FINE).round() as usize;
        for i in 0..whole + 250 {
            if i >= whole && high.is_none() {
                break;
            }
            let mut said = Vec::new();
            if i % 500 == 0 {
                t.board.passes(t.now);
                said = t.board.says();
            }
            let heard = t.step(FINE, &said, &json!({}));
            t.board.hears(t.now, &heard);
            t.news.extend(t.board.news());
            let is_high = t.volts["servo.SIG"].as_f64().unwrap() > 1.65;
            match (high, is_high) {
                (None, true) => {
                    apart.extend(last.map(|l| (t.now - l) * 1e6));
                    (high, last) = (Some(t.now), Some(t.now));
                }
                (Some(since), false) => {
                    out.push((t.now - since) * 1e6);
                    high = None;
                }
                _ => {}
            }
        }
        assert!(high.is_none(), "a pulse has been cut or does not end");
        (out, apart)
    };
    let near = |a: f64, b: f64| (a - b).abs() < 11.0;
    let goes_to = |t: &mut Table, us: f64| t.sets_number("pulse", us).unwrap_or_else(|e| panic!("{us}: {e:?}"));
    let order = |t: &mut Table, what: &str| {
        t.board.orders(t.now, what.as_bytes()).unwrap_or_else(|e| panic!("{what}: {e:?}"));
    };
    // Degrees, 90 of them from 1 to 2 ms as registry/servo/sg90 has it, and to 7 us.
    let stands_at = |t: &Table, us: f64| (t.volts["HORN"].as_f64().unwrap() * 10.0 - (us - 1500.0) * 0.09).abs() < 1.0;
    let last = |t: &Table| t.rows().last().unwrap().1.clone();
    // Red, green and blue of each light of the ring.
    let ring = |t: &mut Table| -> Vec<[u8; 3]> {
        let ring = t.server.design.part_by_path("ring").unwrap();
        let all = t.server.pictures().unwrap();
        all.iter().find(|f| f.part == ring).unwrap().bytes().unwrap().as_chunks::<3>().0.to_vec()
    };
    const DARK: [[u8; 3]; 8] = [[0; 3]; 8];

    t.goes(1.0);
    assert_eq!(ring(&mut t), DARK);
    let Some(News::Here { right: true, texts: true, takes, .. }) = t.news.first() else { panic!("{:?}", t.news) };
    assert!(takes.len() == 1 && (takes[0].least(), takes[0].most()) == (1450.0, 1550.0) && takes[0].unit == "us");
    assert!(pulses(&mut t, 0.1).0.is_empty(), "nobody has said anything");
    // To press the button moves nothing yet.
    t.board.presses(t.now).unwrap();
    assert!(pulses(&mut t, 0.1).0.is_empty());

    // It begins in the middle, and goes no faster than 5 us with each pulse.
    goes_to(&mut t, 1540.0);
    let (long, apart) = pulses(&mut t, 0.25);
    assert!(long.len() >= 11 && apart.iter().all(|a| (19_900.0..21_500.0).contains(a)), "{long:?} {apart:?}");
    for (i, us) in long.iter().enumerate() {
        assert!(near(*us, (1505.0 + 5.0 * i as f64).min(1540.0)), "{long:?}");
    }
    assert_eq!(last(&t)[..4], [1540e-6, 1540e-6, 1.0, 0.0]);
    assert!(stands_at(&t, 1540.0), "{:?}", t.volts);
    // 340 of 600 us are 3.97 of the 7 steps between the lights.
    let red = |r: u8| [r, 0, 0];
    assert_eq!(ring(&mut t), [red(0), red(0), red(0), red(0), red(15), red(0), red(0), red(0)]);

    // More than it takes does not leave the computer, and a number is no word.
    assert!(t.sets_number("pulse", 1560.0).unwrap_err().message.contains("1450 to 1550 us"));
    order(&mut t, "1560");
    t.goes(0.1);
    assert_eq!(last(&t)[..4], [1540e-6, 1540e-6, 1.0, 1.0]);

    // Let go: at once nothing any more, and to press again does not bring it back.
    t.board.lets_go();
    t.goes(0.03);
    assert!(pulses(&mut t, 0.1).0.is_empty());
    assert_eq!(ring(&mut t), DARK);
    t.board.presses(t.now).unwrap();
    assert!(pulses(&mut t, 0.1).0.is_empty());

    // The ring alone. It is never brighter than this.
    order(&mut t, "white");
    t.goes(0.05);
    assert_eq!(ring(&mut t), [[16; 3]; 8]);
    assert!(pulses(&mut t, 0.05).0.is_empty());

    // The computer dies with the finger on the button.
    goes_to(&mut t, 1500.0);
    t.goes(0.2);
    t.cable = (false, true);
    t.goes(0.31);
    for _ in 0..5000 {
        t.step(10e-6, &[], &json!({}));
        assert!(t.volts["servo.SIG"].as_f64().unwrap() < 0.4, "0.3 s without a sign");
    }
    t.cable = (true, true);
    t.goes(1.5);

    // The wider piece has to be asked for, and has an end, too.
    t.board.presses(t.now).unwrap();
    order(&mut t, "wide");
    t.goes(0.1);
    assert!(t.sets_number("pulse", 1801.0).is_err() && t.sets_number("pulse", 1199.0).is_err());
    goes_to(&mut t, 1800.0);
    t.goes(1.5);
    let (long, _) = pulses(&mut t, 0.05);
    assert!(long.len() >= 2 && long.iter().all(|us| near(*us, 1800.0)), "{long:?}");
    assert!(stands_at(&t, 1800.0), "{:?}", t.volts);
    assert_eq!(ring(&mut t)[6..], [red(0), red(16)]);
    order(&mut t, "free");
    t.goes(0.05);
    assert!(pulses(&mut t, 0.1).0.is_empty());

    // The program hangs, while the button is held and the cable is whole.
    goes_to(&mut t, 1500.0);
    t.goes(0.1);
    assert!(pulses(&mut t, 0.05).0.len() >= 2);
    let part = t.server.design.part_by_path("brain.mcu").unwrap();
    t.server.session.act(None, &Action::Hang { part }).unwrap();
    t.goes(0.02);
    assert!(pulses(&mut t, 0.1).0.is_empty());
    assert!(t.board.is_held());
}

/// What became of an order and the numbers that it takes next go before a row, and push none out while there is room: at whatever moment between two rows an order
/// comes. Why it has been refused gets through each time.
#[test]
fn an_order_costs_no_row() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/truth/rp2040-servo");
    let (program, _) = built(&dir);
    let mut t = Table::of(dir, program, "pc", &["VBUS"]);
    t.goes(1.0);
    t.board.presses(t.now).unwrap();
    let before = t.rows().len();
    // It says a row every 20 ms.
    for ms in 0..20 {
        for order in ["wide", "narrow", "nonsense"] {
            t.board.orders(t.now, order.as_bytes()).unwrap();
            t.goes(0.06);
        }
        let heard = t.step(0.001, &[], &json!({}));
        t.board.hears(t.now, &heard);
        t.takes_news();
        assert_eq!(t.rows().last().unwrap().1[2..4], [2.0 * f64::from(ms + 1), f64::from(ms + 1)]);
    }
    let rows = t.rows();
    assert!(rows.len() - before > 170, "{} rows in 3.6 s", rows.len() - before);
    let lost: Vec<_> = rows.iter().map(|r| r.1[4]).collect();
    assert!(lost.iter().all(|n| *n == 0.0), "{lost:?}");
    let refused = t.news.iter().filter(|n| matches!(n, News::Text(text) if text.starts_with(b"refused: "))).count();
    assert_eq!(refused, 20);
}

/// Something holds the servo fast. It takes more than a port of USB 2 gives, which switches off: the board is gone, and the servo with it is free.
#[test]
fn a_port_that_gives_up_frees_the_servo() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/truth/rp2040-servo");
    let (program, _) = built(&dir);
    // At several places between two pulses.
    for after in [0.0, 0.005, 0.01, 0.015, 0.02] {
        let mut t = Table::of(dir.clone(), program, "pc", &["VBUS", "servo.SIG"]);
        t.goes(1.0);
        t.board.presses(t.now).unwrap();
        t.sets_number("pulse", 1550.0).unwrap();
        let mut least = f64::INFINITY;
        for _ in 0..100 {
            t.look();
            least = t.volts["VBUS"].as_f64().unwrap().min(least);
        }
        // Without a load the port bears it, and the servo has its 4.8 V.
        assert!(least > 4.8 && t.rows().last().unwrap().1[0] == 1550e-6, "{least} V, {:?}", t.rows().last());
        t.goes(after);
        // More than the 0.13 Nm that it can hold.
        t.news.clear();
        t.sets(&json!({ "servo.torque": -0.2 }));
        let since = t.now;
        // Half of the 2.97 V from which on the chip works. How long the rest stays in the capacitors, 20 to
        // 60 ms, depends on where the motor stood.
        while t.volts["VBUS"].as_f64().unwrap() > 1.5 {
            assert!(t.now - since < 0.05, "the port bears it: {:?}", t.volts);
            t.look();
        }
        // It comes back. The simulated board still has its program, and does nothing by itself, though the page has not let go.
        t.goes(1.0);
        let told = t.news.iter().position(|n| *n == News::Restarted).unwrap_or_else(|| panic!("{:?}", t.news));
        let rows: Vec<_> =
            t.news[told..].iter().filter_map(|n| if let News::Row { values, .. } = n { Some(values) } else { None }).collect();
        assert!(!t.board.is_held() && rows.len() > 20 && rows.iter().all(|v| v[..2] == [0.0, 0.0]), "{rows:?}");
    }
}

/// What a radio does to somebody who holds the button: a hold-up of 0.2 s stops nothing, one of 0.3 s always, and what is between them depends on when it
/// begins. plan/wlan.md has these numbers.
#[test]
fn how_long_a_sign_may_be_late() {
    let mut t = Table::ready();
    let mut stops = |hold: f64| {
        let mut count = 0;
        for after in [0.01, 0.03, 0.05, 0.07, 0.09] {
            t.lights();
            // The signs come every 0.1 s from the press on.
            t.goes(0.05 + after);
            t.holds_up(hold);
            count += usize::from(!t.is_lit());
            t.board.lets_go();
            t.goes(0.2);
        }
        count
    };
    let (short, between, long) = (stops(0.2), stops(0.25), stops(0.3));
    println!("of 5 hold-ups each: 0.2 s stops {short}, 0.25 s {between}, 0.3 s {long}");
    assert!(short == 0 && (1..5).contains(&between) && long == 5, "{short} {between} {long}");
}

/// The same library behind a radio module: whoever is in the network is told how it is, and nobody moves it.
#[test]
fn through_a_network() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/radio/esp-at/test/live");
    let (program, _) = built(&dir);
    let mut t = Table::of(dir, program, "pc", &["V3V3", "VSENSE"]);
    t.board = Board::new(vec![program]).is_far();
    t.sets(&json!({ "supply.volts": 3.3, "knob.volts": 1.2, "pc.called": 1 }));
    t.goes(5.0);
    // By itself when somebody comes, and once more because it was asked in the meantime.
    let is_here = |t: &Table| t.news.iter().any(|n| matches!(n, News::Here { right: true, look_only: true, .. }));
    assert!(matches!(t.news[0], News::Here { starts: true, .. }) && is_here(&t), "{:?}", t.news);
    let (_, said) = t.rows().last().unwrap().clone();
    let [sense, supply] = ["VSENSE", "V3V3"].map(|n| t.volts[n].as_f64().unwrap());
    assert!((said[0] - sense).abs() < 0.01 * sense && (said[1] - supply).abs() < 0.01 * supply && said[2] == 1.0, "{said:?} {}", t.volts);

    // This end sends no orders, and the board would not take any: another program sends what moves the one on the cable.
    assert!(t.board.presses(t.now).unwrap_err().message.contains("through a network"));
    let mut wired = Table::ready();
    wired.board.presses(wired.now).unwrap();
    wired.board.orders(wired.now, b"1").unwrap();
    let mut heard = t.step(LOOK, &wired.board.says(), &json!({}));
    for _ in 0..40 {
        heard.extend(t.step(LOOK, &[], &json!({})));
    }
    wired.board.hears(wired.now, &heard);
    assert!(wired.board.news().contains(&News::Order { number: 1, taken: Some(false) }));
    t.board.hears(t.now, &heard);
    let mut heard = t.step(LOOK, &[framed(&[b'A', 7]), framed(&[b'W', 7])].concat(), &json!({}));
    for _ in 0..40 {
        heard.extend(t.step(LOOK, &[], &json!({})));
    }
    assert_eq!(heard_of(&heard), NONE, "no button counts here");
    t.board.hears(t.now, &heard);

    // Held up on the way: late, and nothing is lost.
    t.news.clear();
    for hold in [0.2, 0.25, 0.3] {
        let before = t.now;
        t.sets(&json!({ "pc.held": 1 }));
        t.goes(hold - LOOK);
        t.sets(&json!({ "pc.held": 0 }));
        t.goes(1.0 - (t.now - before));
    }
    let rows = t.rows();
    let steps: Vec<f64> = rows.windows(2).map(|r| r[1].0 - r[0].0).collect();
    assert!(rows.len() > 50 && steps.iter().all(|s| (0.02..0.09).contains(s)), "{steps:?}");
    // For longer than a second: gone, and there again.
    t.news.clear();
    t.sets(&json!({ "pc.held": 1 }));
    t.goes(1.5);
    assert!(t.news.contains(&News::Gone));
    t.sets(&json!({ "pc.held": 0 }));
    t.goes(1.0);
    assert!(is_here(&t), "{:?}", t.news);

    // A computer that is switched off without a farewell loses its place after 3 s, and the next one gets it.
    t.step(3.5, &[], &json!({}));
    t.news.clear();
    t.board = Board::new(vec![program]).is_far();
    t.goes(2.0);
    assert_eq!(t.rows().last().unwrap().1[2], 2.0, "it has had two callers");
}
