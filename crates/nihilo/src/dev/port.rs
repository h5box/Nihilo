//! The other end of registry/firmware/live: what a board on a cable says, and what it may be told. It knows neither the port nor the clock, but gets
//! both, so that it is the same before a real board and a simulated one.

use nihilo_ir::Diag;
use std::collections::BTreeMap;

const VERSION: u8 = 2;
/// How the board says it is: for the first time since it runs, and not to be ordered.
const FRESH: u8 = 1;
const LOOK_ONLY: u8 = 2;
/// And that it takes orders in words.
const TEXTS: u8 = 4;
/// Of a frame without its sum: with that no piece without zeros is longer than its length can say.
const LONGEST: usize = 251;
/// Whoever has said nothing for so long is gone: a board says something four times a second.
const GONE: f64 = 1.0;
/// Between two questions who is there.
const ASKS: f64 = 0.5;
/// Between two signs that the button is still held. The board waits for three of them.
const HOLDS: f64 = 0.1;
/// Through a network: between two signs that the computer is still there, for a board cannot see that one has been switched off, and keeps its place.
const HERE: f64 = 1.0;
/// So long an answer to an order is waited for, as long as for any word of the board. One that comes late is as true as any other.
const ANSWERS: f64 = GONE;
/// Meanwhile it is said again, for something on the line may have spoiled it. The board answers one that comes twice twice, and does it once.
const REPEATS: f64 = 0.2;
/// What people are told when it has done so.
pub const STOPPED: &str = "a sign that the button is held came too late, and it has stopped by itself";
/// Seconds without a sign after which the board stops by itself, `LIVE_SILENCE_MS`.
pub(crate) const SILENCE: f64 = 0.3;
/// Bytes of an order, `LIVE_ORDER`.
pub const ORDER: usize = 64;

/// An order without an answer: when it was said first and last, and how it is said.
struct Waits {
    number: u8,
    since: f64,
    last: f64,
    frame: Vec<u8>,
}

/// What one number of a row is about.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    pub name: String,
    pub unit: String,
    per_unit: i32,
}

/// A number that its program takes as an order, `live_number` of firmware/live.
#[derive(Clone, Debug, PartialEq)]
pub struct Takes {
    pub name: String,
    pub unit: String,
    per_unit: i32,
    least: i32,
    most: i32,
}

impl Takes {
    pub fn least(&self) -> f64 {
        f64::from(self.least) / f64::from(self.per_unit)
    }

    pub fn most(&self) -> f64 {
        f64::from(self.most) / f64::from(self.per_unit)
    }

    /// As it goes over the line, if it lies between its limits.
    fn of(&self, value: f64) -> Option<i32> {
        let value = (value * f64::from(self.per_unit)).round();
        (f64::from(self.least)..=f64::from(self.most)).contains(&value).then_some(value as i32)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// A board is there, and it is known what it says. `right`: it has the program of this source.
    Here {
        channels: Vec<Channel>,
        /// The sum that it says.
        program: u32,
        right: bool,
        /// It says so for the first time since it runs.
        starts: bool,
        /// Its program takes no orders, `look_only` of firmware/live.
        look_only: bool,
        /// It takes orders in words, `text`.
        texts: bool,
        takes: Vec<Takes>,
    },
    /// One that speaks another version of all this.
    Stranger(u8),
    /// Seconds of its own clock, and a number for each channel.
    Row {
        seconds: f64,
        values: Vec<f64>,
    },
    Text(Vec<u8>),
    /// What has become of an order, as the board says: `Some(false)`, it did not take it. `None`: it has not answered, and nobody knows.
    Order {
        number: u8,
        taken: Option<bool>,
    },
    /// A sign that the button is held came too late, and the board has stopped by itself: it has to be pressed once more.
    Stopped,
    /// The board begins anew: whoever held the button has to press it once more.
    Restarted,
    /// It is not there any more, the same.
    Gone,
}

#[derive(Default)]
struct Ears {
    frame: Vec<u8>,
    left: u8,
    zero: bool,
    too_long: bool,
}

/// Who it says it is, as far as that has come.
struct Known {
    program: u32,
    starts: bool,
    look_only: bool,
    texts: bool,
    takes: Vec<Option<Takes>>,
    channels: Vec<Option<Channel>>,
    told: bool,
}

/// The button that allows orders, as far as anybody knows at the computer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Button {
    #[default]
    Free,
    /// Somebody presses it, and the board has not said yet that it has heard of that.
    Pressed,
    /// It has said so.
    Held,
    /// It has not for longer than an answer takes.
    Unanswered,
}

pub struct Board {
    /// The sums of the programs that this source makes, one for each of its controllers.
    programs: Vec<u32>,
    /// It is not on a cable, and nobody orders it.
    far: bool,
    here: f64,
    ears: Ears,
    known: Option<Known>,
    heard: Option<f64>,
    asked: Option<f64>,
    /// Somebody holds the button, and when the board was told so last.
    held: Option<f64>,
    button: Button,
    pressed: f64,
    /// So often it has been pressed, which goes with each sign; and whether the board has stopped by itself since.
    press: u8,
    stopped: bool,
    waits: Option<Waits>,
    number: u8,
    /// Its clock: the last number of a row, and the seconds since its start.
    clock: Option<(u32, f64)>,
    out: Vec<u8>,
    news: Vec<News>,
    /// Frames whose sum was wrong.
    pub damaged: u64,
}

/// CRC-16 with the polynomial 0x1021 that begins with 0xffff.
fn crc16(bytes: &[u8]) -> u16 {
    bytes
        .iter()
        .fold(0xffff, |sum, b| (0..8).fold(sum ^ u16::from(*b) << 8, |sum, _| if sum & 0x8000 == 0 { sum << 1 } else { sum << 1 ^ 0x1021 }))
}

/// Without zeros, by S. Cheshire and M. Baker, "Consistent Overhead Byte Stuffing", 1999; and a zero behind it.
pub fn framed(content: &[u8]) -> Vec<u8> {
    let sum = crc16(content).to_le_bytes();
    let mut out = Vec::with_capacity(content.len() + 4);
    for piece in content.iter().chain(&sum).copied().collect::<Vec<_>>().split(|b| *b == 0) {
        out.push(piece.len() as u8 + 1);
        out.extend(piece);
    }
    out.push(0);
    out
}

/// What tells the board that the button is held, for the time that it has been pressed so often.
pub(crate) fn sign(press: u8) -> Vec<u8> {
    framed(&[b'A', press])
}

/// Of which press there is a sign in what has gone to a board, and which orders.
pub(crate) fn told(bytes: &[u8]) -> (Option<u8>, Vec<(u8, Vec<u8>)>) {
    let (mut ears, mut press, mut orders) = (Ears::default(), None, Vec::new());
    for frame in bytes.iter().filter_map(|b| ears.hears(*b)).flatten() {
        match &frame[..] {
            [b'A', number] => press = Some(*number),
            [b'O' | b'V', number, order @ ..] => orders.push((*number, order.to_vec())),
            _ => {}
        }
    }
    (press, orders)
}

impl Ears {
    /// `Some` at the end of each frame; `Err`: something was there, but not whole.
    fn hears(&mut self, byte: u8) -> Option<Result<Vec<u8>, ()>> {
        if byte == 0 {
            let ears = std::mem::take(self);
            let mut frame = ears.frame;
            if frame.is_empty() && !ears.too_long && ears.left == 0 {
                return None;
            }
            let sum = frame.split_off(frame.len().saturating_sub(2));
            let sound = !ears.too_long && ears.left == 0 && !frame.is_empty() && sum == crc16(&frame).to_le_bytes();
            return Some(if sound { Ok(frame) } else { Err(()) });
        }
        if self.left > 0 {
            self.left -= 1;
            self.keeps(byte);
        } else {
            if self.zero {
                self.keeps(0);
            }
            self.zero = byte != 0xff;
            self.left = byte - 1;
        }
        None
    }

    fn keeps(&mut self, byte: u8) {
        if self.frame.len() < LONGEST + 2 {
            self.frame.push(byte);
        } else {
            self.too_long = true;
        }
    }
}

/// Name and unit, with a zero between them.
fn names_in(text: &[u8]) -> (String, String) {
    let mut words = text.splitn(2, |x| *x == 0).map(|w| String::from_utf8_lossy(w).into_owned());
    (words.next().unwrap_or_default(), words.next().unwrap_or_default())
}

pub(super) fn refused(why: &str, help: &str) -> Diag {
    Diag::error("T019", format!("the board is not moved: {why}")).help(help)
}

pub(super) fn untaken() -> Diag {
    refused(
        "it says that it has not taken this order",
        "it had just stopped by itself, not read the order before this one, or changed its limits: look at it, and order once more",
    )
}

pub(super) fn unanswered() -> Diag {
    Diag::error("T019", "the board has not answered this order: whether it has taken it nobody knows")
        .help("look at what it says and does before you order something else")
}

pub(super) fn far() -> Diag {
    refused(
        "it is reached through a network, and there it is only looked at",
        "whoever wants to move it plugs its cable in: `nihilo explain T019`",
    )
}

pub(super) fn look_only() -> Diag {
    refused("its program takes no orders", "it sets `look_only` of firmware/live, as one has to that is reached through a network")
}

impl Board {
    /// `programs`: of the firmware that this source makes; without any it is never the right one.
    pub fn new(programs: Vec<u32>) -> Board {
        Board {
            programs,
            far: false,
            here: 0.0,
            ears: Ears::default(),
            known: None,
            heard: None,
            asked: None,
            held: None,
            button: Button::Free,
            pressed: 0.0,
            press: 0,
            stopped: false,
            waits: None,
            number: 0,
            clock: None,
            out: Vec::new(),
            news: Vec::new(),
            damaged: 0,
        }
    }

    /// It is reached through a network, in which everybody could be the one at the other end: it is looked at, and never told anything else.
    pub fn is_far(mut self) -> Board {
        self.far = true;
        self
    }

    /// The source makes others now. If the one on the cable was right and is not any more, whoever holds the button has let go.
    pub fn expects(&mut self, programs: Vec<u32>) {
        if programs == self.programs {
            return;
        }
        self.programs = programs;
        if self.is_right().is_err() {
            self.lets_go();
        }
        if self.is_known() {
            self.tells_who();
        }
    }

    /// What has come over the cable at `now`, seconds of any clock that goes on evenly.
    pub fn hears(&mut self, now: f64, bytes: &[u8]) {
        for byte in bytes {
            match self.ears.hears(*byte) {
                None => {}
                Some(Err(())) => self.damaged += 1,
                Some(Ok(frame)) => self.means(now, &frame),
            }
        }
    }

    /// Time goes by. To be called more often than every 50 ms.
    pub fn passes(&mut self, now: f64) {
        if self.heard.is_some_and(|at| now - at > GONE) {
            self.lets_go();
            self.waits_no_more();
            (self.known, self.heard, self.clock) = (None, None, None);
            self.news.push(News::Gone);
        }
        if !self.is_known() && self.asked.is_none_or(|at| now - at >= ASKS) {
            self.asks(now);
        }
        if self.far && now - self.here >= HERE {
            self.here = now;
            // The end of a frame that has nothing in it.
            self.out.push(0);
        }
        if self.held.is_some_and(|at| now - at >= HOLDS) {
            self.held = Some(now);
            self.signs();
        }
        if self.button() == Button::Pressed && now - self.pressed > ANSWERS {
            self.button = Button::Unanswered;
        }
        if self.waits.as_ref().is_some_and(|w| now - w.since > ANSWERS) {
            self.waits_no_more();
        }
        if self.held.is_some()
            && let Some(w) = self.waits.as_mut().filter(|w| now - w.last >= REPEATS)
        {
            w.last = now;
            self.out.extend_from_slice(&w.frame);
        }
    }

    fn waits_no_more(&mut self) {
        let order = self.waits.take();
        self.news.extend(order.map(|w| News::Order { number: w.number, taken: None }));
    }

    /// What is to go over the cable.
    pub fn says(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.out)
    }

    pub fn news(&mut self) -> Vec<News> {
        std::mem::take(&mut self.news)
    }

    /// Somebody presses the button.
    pub fn presses(&mut self, now: f64) -> Result<(), Diag> {
        self.may_be_ordered()?;
        self.held = Some(now);
        self.press = self.press.wrapping_add(1);
        self.stopped = false;
        // Whatever stands on the line before it ends with this zero, or it would take the first sign with it.
        self.out.push(0);
        (self.button, self.pressed) = (Button::Pressed, now);
        self.signs();
        Ok(())
    }

    /// It is held, and as long as nobody knows whether the board has heard of that it is asked.
    fn signs(&mut self) {
        self.out.extend(sign(self.press));
        if self.button != Button::Held {
            self.out.extend(framed(&[b'W', self.press]));
        }
    }

    /// And lets go of it.
    pub fn lets_go(&mut self) {
        self.stopped = false;
        if self.held.take().is_some() {
            self.out.extend(framed(b"X"));
        }
    }

    /// Somebody else holds the button of this board, and has just told it so.
    pub(crate) fn sees_held(&mut self, now: f64, press: u8) {
        if press != self.press || !self.stopped {
            (self.press, self.held, self.stopped) = (press, Some(now), false);
            // What the real one was asked goes to this one as well.
            self.button = Button::Held;
        }
    }

    /// What the board has said of it. That it does not answer says nothing of what it does.
    pub fn button(&self) -> Button {
        if self.held.is_some() { self.button } else { Button::Free }
    }

    pub fn has_stopped(&self) -> bool {
        self.stopped
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    /// An order in words, if there may be one now. Its number comes back in [`News::Order`].
    pub fn orders(&mut self, now: f64, bytes: &[u8]) -> Result<u8, Diag> {
        self.may_be_ordered_now()?;
        if bytes.is_empty() || bytes.len() > ORDER {
            return Err(refused(&format!("an order has 1 to {ORDER} bytes, and this one has {}", bytes.len()), "send it in pieces"));
        }
        if self.known.as_ref().is_some_and(|k| !k.texts) {
            let help = match &self.names()[..] {
                [] => "it sets neither `takes` nor `text` of firmware/live".to_string(),
                names => format!("it takes numbers: {}", names.join(", ")),
            };
            return Err(refused("its program takes no orders in words", &help));
        }
        Ok(self.sends(now, b'O', bytes))
    }

    /// The same for numbers by their names, which the program gets at one moment. Beside the number of the order what went out, as [`told`] finds it.
    pub fn sets(&mut self, now: f64, numbers: &BTreeMap<String, f64>) -> Result<(u8, Vec<u8>), Diag> {
        self.may_be_ordered_now()?;
        if numbers.is_empty() {
            return Err(refused("this order has no number", "give at least one, by its name"));
        }
        let takes = self.known.iter().flat_map(|k| k.takes.iter().flatten());
        let mut body = Vec::new();
        for (name, value) in numbers {
            let Some((which, t)) = takes.clone().enumerate().find(|(_, t)| t.name == *name) else {
                let help = match &self.names()[..] {
                    [] => "`takes` of firmware/live is empty".to_string(),
                    names => format!("it takes {}", names.join(", ")),
                };
                return Err(refused(&format!("its program takes no number `{name}`"), &help));
            };
            let Some(value) = t.of(*value) else {
                let what = format!("its program takes {} to {} {} for `{name}`, and this is {value}", t.least(), t.most(), t.unit);
                return Err(refused(&what, "order a number between them; nothing has been sent"));
            };
            body.push(which as u8);
            body.extend(value.to_le_bytes());
        }
        Ok((self.sends(now, b'V', &body), body))
    }

    fn names(&self) -> Vec<String> {
        self.known.iter().flat_map(|k| k.takes.iter().flatten()).map(|t| format!("`{}`", t.name)).collect()
    }

    fn sends(&mut self, now: f64, kind: u8, body: &[u8]) -> u8 {
        self.number = self.number.wrapping_add(1);
        // As when the button is pressed: whatever stands on the line before it ends with the zero.
        let frame = [&[0][..], &framed(&[&[kind, self.number][..], body].concat())].concat();
        self.out.extend_from_slice(&frame);
        self.waits = Some(Waits { number: self.number, since: now, last: now, frame });
        self.number
    }

    /// Somebody holds the button, too, and no answer is missing.
    fn may_be_ordered_now(&self) -> Result<(), Diag> {
        self.may_be_ordered()?;
        if self.held.is_none() {
            if self.stopped {
                return Err(refused(STOPPED, "let go of the button and press it once more"));
            }
            return Err(refused("nobody holds the button", "a person presses it on the page and holds it: a program cannot do that"));
        }
        if self.waits.is_some() {
            return Err(refused("it has not answered the order before", "wait for its answer: orders are not kept for later"));
        }
        Ok(())
    }

    fn is_known(&self) -> bool {
        self.known.as_ref().is_some_and(|k| k.told)
    }

    fn may_be_ordered(&self) -> Result<(), Diag> {
        if self.far {
            return Err(far());
        }
        self.is_right()?;
        if self.known.as_ref().is_some_and(|k| k.look_only) { Err(look_only()) } else { Ok(()) }
    }

    fn is_right(&self) -> Result<(), Diag> {
        match self.known.as_ref().filter(|k| k.told) {
            None => Err(refused("none is there that says who it is", "look at its cable and its supply")),
            Some(k) if !self.programs.contains(&k.program) => {
                Err(refused("it runs another program than this source makes", "flash this one: `nihilo firmware` says how"))
            }
            Some(_) => Ok(()),
        }
    }

    fn asks(&mut self, now: f64) {
        self.asked = Some(now);
        // The board takes every question for somebody new.
        (self.held, self.stopped) = (None, false);
        self.waits_no_more();
        // As when the button is pressed.
        self.out.push(0);
        self.out.extend(framed(b"?"));
    }

    fn starts_anew(&mut self) {
        self.lets_go();
        self.waits_no_more();
        self.clock = None;
        self.news.push(News::Restarted);
    }

    fn means(&mut self, now: f64, frame: &[u8]) {
        self.heard = Some(now);
        match frame {
            [b'H', VERSION, how, count, numbers, a, b, c, d] => {
                let (starts, look_only) = (how & FRESH != 0, how & LOOK_ONLY != 0);
                if starts && self.is_known() {
                    self.starts_anew();
                }
                let program = u32::from_le_bytes([*a, *b, *c, *d]);
                self.known = Some(Known {
                    program,
                    starts,
                    look_only,
                    texts: how & TEXTS != 0,
                    takes: vec![None; usize::from(*numbers)],
                    channels: vec![None; usize::from(*count)],
                    told: false,
                });
                self.completes();
            }
            [b'H', version, ..] => {
                self.known = None;
                self.news.push(News::Stranger(*version));
            }
            [b'N', which, a, b, c, d, text @ ..] => {
                let (name, unit) = names_in(text);
                let channel = Channel { name, unit, per_unit: i32::from_le_bytes([*a, *b, *c, *d]) };
                let place = self.known.as_mut().and_then(|k| k.channels.get_mut(usize::from(*which)));
                if let Some(place) = place {
                    *place = Some(channel);
                    self.completes();
                }
            }
            [b'L', which, rest @ ..] => {
                let Some(([per_unit, least, most], text)) = rest.split_first_chunk::<12>().map(|(words, text)| {
                    let words = words.as_chunks::<4>().0;
                    ([0, 1, 2].map(|i| i32::from_le_bytes(words[i])), text)
                }) else {
                    return;
                };
                let (name, unit) = names_in(text);
                let Some(k) = &mut self.known else { return };
                let Some(place) = k.takes.get_mut(usize::from(*which)) else { return };
                *place = Some(Takes { name, unit, per_unit, least, most });
                // It may say others later.
                if k.told { self.tells_who() } else { self.completes() }
            }
            [b'R', _, rest @ ..] => self.row(rest),
            [b'T', text @ ..] if !text.is_empty() => self.news.push(News::Text(text.to_vec())),
            // It says so again until it is let go, and of an older press nobody needs to know.
            [b'S', press] if *press == self.press && self.held.take().is_some() => {
                self.stopped = true;
                self.news.push(News::Stopped);
            }
            [b'W', press] if *press == self.press => self.button = Button::Held,
            [b'K', number, taken] => {
                let mine = self.waits.take_if(|w| w.number == *number);
                self.news.extend(mine.map(|_| News::Order { number: *number, taken: Some(*taken != 0) }));
            }
            _ => {}
        }
    }

    /// Once everything has come that it says of itself.
    fn completes(&mut self) {
        let Some(k) = self.known.as_mut().filter(|k| !k.told) else { return };
        if k.channels.iter().any(Option::is_none) || k.takes.iter().any(Option::is_none) {
            return;
        }
        k.told = true;
        self.tells_who();
    }

    fn tells_who(&mut self) {
        let Some(k) = &mut self.known else { return };
        let right = self.programs.contains(&k.program);
        let starts = std::mem::take(&mut k.starts);
        let channels = k.channels.iter().flatten().cloned().collect();
        let takes = k.takes.iter().flatten().cloned().collect();
        self.news.push(News::Here { channels, program: k.program, right, starts, look_only: k.look_only, texts: k.texts, takes });
    }

    fn row(&mut self, rest: &[u8]) {
        let Some(k) = self.known.as_ref().filter(|k| k.told) else { return };
        let (words, []) = rest.as_chunks::<4>() else { return };
        let Some((us, values)) = words.split_first().filter(|(_, v)| v.len() == k.channels.len()) else { return };
        let of = |(v, c): (&[u8; 4], &Option<Channel>)| {
            c.as_ref().map(|c| f64::from(i32::from_le_bytes(*v)) / f64::from(c.per_unit)).unwrap_or(f64::NAN)
        };
        let values = values.iter().zip(&k.channels).map(of).collect();
        let us = u32::from_le_bytes(*us);
        let later = self.clock.map(|(last, seconds)| (us.wrapping_sub(last), seconds));
        // Its clock begins anew every 72 minutes, and with a small step only then. Any other step back is a new start.
        if later.is_some_and(|(step, _)| step > u32::MAX / 2) {
            self.starts_anew();
            self.known = None;
            return;
        }
        let seconds = later.map_or(f64::from(us) * 1e-6, |(step, seconds)| seconds + f64::from(step) * 1e-6);
        self.clock = Some((us, seconds));
        self.news.push(News::Row { seconds, values });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value that every catalogue of checksums gives for this one, CRC-16/IBM-3740.
    #[test]
    fn the_known_sum() {
        assert_eq!(crc16(b"123456789"), 0x29b1);
    }

    fn heard(bytes: &[u8]) -> Vec<Result<Vec<u8>, ()>> {
        let mut ears = Ears::default();
        bytes.iter().filter_map(|b| ears.hears(*b)).collect()
    }

    #[test]
    fn what_is_framed_comes_back() {
        // Zeros at the beginning, at the end, several in a row, none; and as long as it may be.
        let longest: Vec<u8> = (0..LONGEST).map(|i| (i % 7) as u8 * 41).collect();
        let full: Vec<u8> = (0..251).map(|i| i as u8 + 1).collect();
        for content in [&b"\0"[..], b"\0\0\0", b"R\0a\0\0b", b"abc", b"abc\0", &longest, &full] {
            let bytes = framed(content);
            assert!(bytes.len() == content.len() + 4 && bytes[..bytes.len() - 1].iter().all(|b| *b != 0), "{bytes:?}");
            assert_eq!(heard(&bytes), [Ok(content.to_vec())]);
        }
    }

    #[test]
    fn what_is_not_whole_is_nothing() {
        let bytes = framed(b"R\0a\0\0b");
        for i in 0..bytes.len() - 1 {
            for bit in 0..8 {
                let mut wrong = bytes.clone();
                wrong[i] ^= 1 << bit;
                assert!(heard(&wrong).iter().all(Result::is_err), "{i} {bit}");
            }
            // The cable is pulled there, and plugged in again.
            let cut = [&bytes[..i], &[0][..], &framed(b"T")].concat();
            assert_eq!(heard(&cut).into_iter().flatten().collect::<Vec<_>>(), [b"T"], "{i}");
        }
        assert_eq!(heard(&[&[7; 5000][..], &[0], &framed(b"T")].concat()), [Err(()), Ok(b"T".to_vec())]);
    }

    fn board() -> Board {
        let mut b = Board::new(vec![7]);
        b.passes(0.0);
        assert_eq!(b.says(), [&[0][..], &framed(b"?")].concat());
        b.hears(0.1, &[framed(b"H\x02\x04\x01\0\x07\0\0\0"), framed(b"N\0\x0a\0\0\0angle pivot\0rad")].concat());
        let channels = vec![Channel { name: "angle pivot".into(), unit: "rad".into(), per_unit: 10 }];
        assert_eq!(
            b.news(),
            [News::Here { channels, program: 7, right: true, starts: false, look_only: false, texts: true, takes: Vec::new() }]
        );
        b
    }

    fn row(us: u32, value: i32) -> Vec<u8> {
        framed(&[b"R\0", &us.to_le_bytes()[..], &value.to_le_bytes()].concat())
    }

    /// Something else on the line spoils a frame. The board does one that comes twice once, so it is said again until it is answered, and never once nobody holds the button.
    #[test]
    fn an_order_that_is_spoiled_comes_again() {
        let mut b = board();
        b.presses(0.2).unwrap();
        b.says();
        let number = b.orders(0.2, b"1").unwrap();
        let order = [&[0][..], &framed(&[b'O', number, b'1'])].concat();
        let times = |b: &mut Board| b.says().windows(order.len()).filter(|w| *w == order).count();
        assert_eq!(times(&mut b), 1);
        let mut said = 0;
        for now in [0.25, 0.3, 0.35, 0.45, 0.5, 0.55, 0.65] {
            b.passes(now);
            said += times(&mut b);
        }
        assert_eq!(said, 2);
        b.hears(0.7, &framed(&[b'K', number, 1]));
        b.passes(1.0);
        assert_eq!((b.news(), times(&mut b)), (vec![News::Order { number, taken: Some(true) }], 0));

        for ends in [|b: &mut Board| b.lets_go(), |b: &mut Board| b.hears(1.15, &framed(&[b'S', b.press]))] {
            b.presses(1.1).unwrap();
            b.orders(1.1, b"0").unwrap();
            b.says();
            ends(&mut b);
            b.passes(1.6);
            assert_eq!(told(&b.says()).1, []);
            b.hears(1.7, &framed(&[b'K', b.number, 0]));
        }
    }

    /// Nobody may say that the button is held before the board has.
    #[test]
    fn the_button_counts_when_the_board_says_so() {
        let mut b = board();
        let asks = |b: &mut Board| b.says().windows(framed(b"W\0").len()).filter(|w| **w == framed(&[b'W', b.press])).count();
        assert_eq!(b.button(), Button::Free);
        b.presses(0.2).unwrap();
        assert_eq!((b.button(), asks(&mut b)), (Button::Pressed, 1));
        // Of an older press nobody needs to know.
        b.hears(0.25, &framed(&[b'W', b.press.wrapping_sub(1)]));
        b.passes(0.31);
        assert_eq!((b.button(), asks(&mut b)), (Button::Pressed, 1), "the first question may have been lost");
        b.hears(0.36, &framed(&[b'W', b.press]));
        b.passes(0.47);
        assert_eq!((b.button(), asks(&mut b)), (Button::Held, 0));
        b.lets_go();
        assert_eq!(b.button(), Button::Free);
        // Late words of a button that nobody holds.
        b.hears(0.5, &framed(&[b'W', b.press]));
        assert_eq!(b.button(), Button::Free);

        // It speaks and does not answer.
        b.presses(1.0).unwrap();
        for i in 0..=11 {
            let now = 1.0 + 0.1 * f64::from(i);
            b.hears(now, &framed(b"T"));
            b.passes(now);
            assert_eq!(b.button(), if now - 1.0 > ANSWERS { Button::Unanswered } else { Button::Pressed }, "{now}");
        }
        b.hears(2.2, &framed(&[b'W', b.press]));
        assert_eq!(b.button(), Button::Held);
        b.hears(2.3, &framed(&[b'S', b.press]));
        assert_eq!(b.button(), Button::Free);
        // The one before is no answer for this one.
        b.presses(2.4).unwrap();
        assert_eq!(b.button(), Button::Pressed);
    }

    #[test]
    fn its_clock_goes_on() {
        let mut b = board();
        b.hears(0.2, &[row(u32::MAX - 999_999, -15), row(1_000_000, 15)].concat());
        let News::Row { seconds, values } = &b.news()[1] else { panic!() };
        assert!((seconds - 4_295.967_296).abs() < 1e-9 && *values == [1.5], "{seconds} {values:?}");
        // A step back is a start that nobody has told of.
        b.presses(0.3).unwrap();
        b.hears(0.3, &row(5000, 0));
        assert_eq!(b.news(), [News::Restarted]);
        assert!(!b.is_held() && b.orders(0.3, b"1").is_err());
        b.passes(0.7);
        assert!(b.says().ends_with(&framed(b"?")));
    }

    /// A crowded computer, or a slow board: what has not been answered yet has not been refused.
    #[test]
    fn an_answer_may_be_late() {
        let mut b = board();
        b.presses(0.2).unwrap();
        let first = b.orders(0.2, b"1").unwrap();
        for now in [0.5, 0.8, 1.1] {
            b.hears(now, &framed(b"T"));
            b.passes(now);
            assert_eq!(b.news(), [], "at {now}");
            assert!(b.orders(now, b"0").unwrap_err().message.contains("has not answered"));
        }
        b.hears(1.15, &framed(&[b'K', first, 1]));
        assert_eq!(b.news(), [News::Order { number: first, taken: Some(true) }]);

        // It speaks and does not answer: the order may have got there or not.
        let second = b.orders(1.2, b"0").unwrap();
        b.hears(2.1, &framed(b"T"));
        b.passes(2.3);
        assert_eq!(b.news(), [News::Order { number: second, taken: None }]);
        // A late one is not taken for the answer to the next.
        let third = b.orders(2.3, b"0").unwrap();
        b.hears(2.35, &framed(&[b'K', second, 1]));
        assert_eq!(b.news(), []);

        // It starts anew instead of an answer, and the last one is gone before it says anything.
        b.hears(2.4, &framed(b"H\x02\x05\0\0\x07\0\0\0"));
        assert_eq!(b.news()[..2], [News::Order { number: third, taken: None }, News::Restarted]);
        b.presses(2.4).unwrap();
        let last = b.orders(2.4, b"1").unwrap();
        b.passes(3.5);
        assert_eq!(b.news(), [News::Order { number: last, taken: None }, News::Gone]);
    }

    #[test]
    fn who_may_not_is_told_why() {
        let mut b = board();
        assert!(b.orders(0.2, b"1").unwrap_err().message.contains("nobody holds the button"));
        b.presses(0.2).unwrap();
        assert_eq!(b.orders(0.2, b"1").unwrap(), 1);
        assert_eq!(b.says(), [&[0][..], &framed(b"A\x01"), &framed(b"W\x01"), &[0][..], &framed(b"O\x011")].concat());
        assert!(b.orders(0.21, b"0").unwrap_err().message.contains("has not answered"));
        // The answer to another one is none.
        b.hears(0.22, &framed(b"K\x02\x01"));
        assert_eq!(b.news(), []);
        b.hears(0.23, &framed(b"K\x01\x01"));
        assert_eq!(b.news(), [News::Order { number: 1, taken: Some(true) }]);
        assert!(b.orders(0.25, &[b'x'; ORDER + 1]).is_err() && b.orders(0.25, b"").is_err());
        // The board says that it does not take one.
        b.orders(0.25, b"0").unwrap();
        b.hears(0.26, &framed(b"K\x02\0"));
        assert_eq!(b.news(), [News::Order { number: 2, taken: Some(false) }]);
        b.says();
        b.lets_go();
        b.lets_go();
        assert_eq!(b.says(), framed(b"X"));
        // Silent for more than a second.
        b.presses(0.7).unwrap();
        b.passes(1.3);
        assert_eq!(b.news(), [News::Gone]);
        assert!(!b.is_held() && b.orders(1.3, b"1").unwrap_err().message.contains("none is there"));
        // Another program: it is seen, and not moved.
        b.hears(1.4, &framed(b"H\x02\x04\0\0\x08\0\0\0"));
        assert_eq!(
            b.news(),
            [News::Here {
                channels: Vec::new(),
                program: 8,
                right: false,
                starts: false,
                look_only: false,
                texts: true,
                takes: Vec::new()
            }]
        );
        assert!(b.presses(1.4).unwrap_err().message.contains("another program"));
        // Until the source is that of the board.
        b.expects(vec![7, 8]);
        assert_eq!(
            b.news(),
            [News::Here { channels: Vec::new(), program: 8, right: true, starts: false, look_only: false, texts: true, takes: Vec::new() }]
        );
        b.presses(1.4).unwrap();
        b.expects(vec![7]);
        assert!(!b.is_held());
        b.news();
        b.hears(1.5, &framed(b"H\x01what"));
        assert_eq!(b.news(), [News::Stranger(1)]);
    }

    #[test]
    fn a_number_that_its_program_does_not_take_is_not_sent() {
        let limits = |which: u8, name: &str, least: i32, most: i32| {
            let words: Vec<u8> = [100, least, most].iter().flat_map(|w: &i32| w.to_le_bytes()).collect();
            framed(&[&[b'L', which][..], &words, name.as_bytes(), b"\0rad/s"].concat())
        };
        let set = |all: &[(&str, f64)]| all.iter().map(|(name, value)| (name.to_string(), *value)).collect::<BTreeMap<_, _>>();
        let mut b = Board::new(vec![7]);
        b.hears(0.1, &framed(b"H\x02\0\0\x02\x07\0\0\0"));
        b.hears(0.1, &limits(1, "right", -200, 300));
        assert_eq!(b.news(), [], "it says first all that it takes");
        assert!(b.presses(0.1).is_err());
        b.hears(0.1, &limits(0, "left", -150, 150));
        let News::Here { takes, texts: false, .. } = &b.news()[0] else { panic!() };
        let all: Vec<_> = takes.iter().map(|t| (t.name.as_str(), t.unit.as_str(), t.least(), t.most())).collect();
        assert_eq!(all, [("left", "rad/s", -1.5, 1.5), ("right", "rad/s", -2.0, 3.0)]);
        assert!(b.sets(0.1, &set(&[("left", 1.0)])).unwrap_err().message.contains("nobody holds the button"));
        b.presses(0.2).unwrap();
        b.says();
        for not in [1.51, -1.506, 1e300, f64::INFINITY, f64::NAN] {
            let e = b.sets(0.2, &set(&[("left", not), ("right", 0.0)])).unwrap_err();
            assert!(e.message.contains("takes -1.5 to 1.5 rad/s for `left`") && b.says().is_empty(), "{not}: {e:?}");
        }
        let e = b.sets(0.2, &set(&[("middle", 1.0)])).unwrap_err();
        assert!(e.message.contains("no number `middle`") && e.help.unwrap().contains("`left`, `right`"));
        assert!(b.sets(0.2, &set(&[])).is_err());
        let e = b.orders(0.2, b"1").unwrap_err();
        assert!(e.message.contains("no orders in words") && e.help.unwrap().contains("`left`, `right`") && b.says().is_empty());
        // Both at one moment.
        let (number, body) = b.sets(0.2, &set(&[("right", 3.0), ("left", -1.5)])).unwrap();
        let wanted = [&[0][..], &(-150i32).to_le_bytes(), &[1], &300i32.to_le_bytes()].concat();
        let out = b.says();
        assert_eq!((number, &body), (1, &wanted));
        assert_eq!(out, [&[0][..], &framed(&[&[b'V', 1][..], &wanted].concat())].concat());
        assert_eq!(told(&out).1, [(1, wanted)]);
        assert!(b.sets(0.2, &set(&[("left", 0.0)])).unwrap_err().message.contains("has not answered"));
        b.hears(0.2, &framed(&[b'K', number, 1]));
        // It takes more from now on, and whoever holds the button still holds it.
        b.news();
        b.hears(0.25, &limits(0, "left", -1000, 1000));
        assert!(matches!(&b.news()[..], [News::Here { takes, .. }] if takes.len() == 2 && takes[0].most() == 10.0) && b.is_held());
        b.sets(0.25, &set(&[("left", 10.0)])).unwrap();
        // What is no such frame is none.
        for short in [&b"L"[..], b"L\0", b"L\0\x01\0\0\0\x01\0\0\0\x01\0\0", b"L\x07\x01\0\0\0\x01\0\0\0\x01\0\0\0x\0"] {
            b.hears(0.25, &framed(short));
        }
        assert_eq!(b.news(), []);
    }

    #[test]
    fn through_a_network_it_is_only_looked_at() {
        let mut b = board().is_far();
        for e in [b.presses(0.2).unwrap_err(), b.orders(0.2, b"1").unwrap_err()] {
            assert!(e.code == "T019" && e.message.contains("through a network"), "{e:?}");
        }
        b.lets_go();
        assert!(!b.is_held() && b.says().is_empty());
        b.hears(1.0, &row(5, 0));
        b.passes(1.0);
        b.passes(1.5);
        assert_eq!(b.says(), [0]);
        // And by a program that says so itself, whatever it hangs on.
        let mut b = board();
        b.hears(0.2, &framed(b"H\x02\x02\0\0\x07\0\0\0"));
        assert_eq!(
            b.news(),
            [News::Here { channels: Vec::new(), program: 7, right: true, starts: false, look_only: true, texts: false, takes: Vec::new() }]
        );
        assert!(b.presses(0.2).unwrap_err().message.contains("takes no orders") && !b.is_held());
    }
}
