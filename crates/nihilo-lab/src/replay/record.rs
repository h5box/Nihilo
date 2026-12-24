//! What a black box printed, taken apart. The other end is registry/firmware/black-box.

use nihilo_ir::{Diag, Unit};
use serde::Serialize;
use std::borrow::Cow;
use std::collections::BTreeMap;

/// Beyond this a line is not from a black box.
const LONGEST_LINE: usize = 400;
/// `HAL_RESET_POWER` and `HAL_RESET_PIN` of hal.h: somebody outside has done it.
const FROM_OUTSIDE: [i64; 2] = [0, 1];
/// `BOX_CHANNELS` of black_box.h.
const CHANNELS: usize = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Input,
    Measured,
    State,
    /// Goes on over a reset, so it may begin anywhere.
    Count,
    Command,
    Event,
}

impl Kind {
    /// Every value is something of its own.
    pub fn is_exact(self) -> bool {
        matches!(self, Kind::State | Kind::Count)
    }

    pub fn is_text(self) -> bool {
        matches!(self, Kind::Command | Kind::Event)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Channel {
    pub name: String,
    pub kind: Kind,
    pub per_unit: f64,
    /// In units of `per_unit`, like the values.
    pub step: f64,
    pub unit: String,
}

impl Channel {
    pub fn show(&self, value: i64) -> String {
        let scaled = value as f64 / self.per_unit;
        match self.unit.as_str() {
            "" => format!("{scaled}"),
            "C" => format!("{scaled} °C"),
            u => match nihilo_ir::Quantity::parse(&format!("1{u}")) {
                Ok(q) if q.unit != Unit::One => nihilo_ir::format_si(scaled * q.value, q.unit),
                _ => format!("{scaled} {u}"),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Value(i64),
    Text(Vec<u8>),
}

/// Seconds since the program started.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub at: f64,
    pub channel: usize,
    pub what: What,
}

/// From one start of the program to the next.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Boot {
    /// `hal_reset_cause`.
    pub cause: i64,
    /// Seconds from the start to where the record begins, if the ring has forgotten what was before,
    /// and what the values were there.
    pub from: Option<f64>,
    pub before: Vec<(usize, i64)>,
    pub changes: Vec<Change>,
    /// When it was last heard of.
    pub end: f64,
}

impl Boot {
    pub fn is_from_outside(&self) -> bool {
        FROM_OUTSIDE.contains(&self.cause)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub device: String,
    /// The line that makes the firmware print it.
    pub ask: String,
    pub channels: Vec<Channel>,
    pub boots: Vec<Boot>,
    /// It was told to keep what it had.
    pub stopped: bool,
}

impl Record {
    /// The command that put it where it was read, if the box had been told to keep what it had: the last that it knows.
    pub fn put_away(&self) -> Option<&[u8]> {
        let last = self.boots.last().filter(|_| self.stopped)?.changes.last()?;
        match &last.what {
            What::Text(t) if self.channels[last.channel].kind == Kind::Command => Some(t.trim_ascii_end()),
            _ => None,
        }
    }

    /// The boots with which a replay can begin: what the device did before does not matter to them.
    pub fn beginnings(&self) -> Vec<usize> {
        let mut all: Vec<usize> = (0..self.boots.len()).filter(|i| self.boots[*i].is_from_outside()).collect();
        // The record does not go back any further.
        if all.is_empty() {
            all.push(0);
        }
        all
    }
}

fn bad(line: usize, what: impl std::fmt::Display) -> Diag {
    Diag::error("H021", format!("line {line}: {what}"))
        .help("ask the device once more for its box, and save all that comes from `@box` to `@end` without changing it")
}

fn crc(line: &str, mut crc: u32) -> u32 {
    for b in line.bytes() {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = crc >> 1 ^ if crc & 1 != 0 { 0xedb8_8320 } else { 0 };
        }
    }
    crc
}

/// A frame of CAN as `candump` writes it into a file, `182#112233` or `182##1112233`, whatever stands before
/// it on the line: its identifier and its bytes.
fn frame(line: &str) -> Option<(u32, Vec<u8>)> {
    let (id, rest) = line.split_whitespace().next_back()?.split_once('#')?;
    let data = match rest.strip_prefix('#') {
        // One digit has the flags of CAN FD.
        Some(fast) => fast.get(1..)?,
        None => rest,
    };
    let hex = |s: &str| s.bytes().all(|b| b.is_ascii_hexdigit());
    if !matches!(id.len(), 3 | 8) || !hex(id) || !hex(data) || data.len() % 2 != 0 {
        return None;
    }
    let bytes = (0..data.len()).step_by(2).map(|i| u8::from_str_radix(&data[i..i + 2], 16).ok());
    Some((u32::from_str_radix(id, 16).ok()?, bytes.collect::<Option<_>>()?))
}

/// The box may have come over CAN, some characters in each frame of one identifier. Then this is what
/// they say together; any other text stays as it is.
fn unpacked(text: &str) -> Cow<'_, str> {
    if text.contains("@box ") {
        return Cow::Borrowed(text);
    }
    let mut by_id: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    for (id, bytes) in text.lines().filter_map(frame) {
        by_id.entry(id).or_default().extend(bytes);
    }
    let has_box = |b: &&Vec<u8>| b.windows(5).any(|w| w == b"@box ");
    let found = by_id.values().find(has_box).map(|b| String::from_utf8_lossy(b).into_owned());
    found.map_or(Cow::Borrowed(text), Cow::Owned)
}

impl Record {
    /// Whether the last box in this text is there to its end.
    pub fn is_whole(text: &str) -> bool {
        let text = unpacked(text);
        let last = text.rfind("\n@box ").map_or(&*text, |at| &text[at..]);
        last.rfind("\n@end ").is_some_and(|at| last[at + 1..].contains('\n'))
    }

    /// The last whole box in what a terminal has shown; whatever else is in there is passed over.
    pub fn read(text: &str) -> Result<Record, Diag> {
        let text = unpacked(text);
        let lines: Vec<&str> = text.split('\n').map(|l| l.trim_end_matches('\r')).collect();
        let first = lines.iter().rposition(|l| l.starts_with("@box "));
        let Some(first) = first else {
            return Err(Diag::error("H021", "there is no black box in it, no line that begins with `@box`")
                .help("send the device the line that makes it print its box, and save what it answers"));
        };
        let mut r = Reader { record: None, now: 0.0, ended: false, pieces: Vec::new() };
        let mut sum = !0;
        for (i, line) in lines.iter().enumerate().skip(first) {
            let number = i + 1;
            if line.len() > LONGEST_LINE {
                return Err(bad(number, "too long for a black box"));
            }
            if line.is_empty() {
                continue;
            }
            if let Some(end) = line.strip_prefix("@end ") {
                // It counts what comes before its number.
                let said: u32 = end.trim().parse().map_err(|_| bad(number, "no checksum"))?;
                if !crc("@end", sum) != said {
                    return Err(bad(number, "the checksum says that something was lost or changed on the way"));
                }
                return r.done().map_err(|e| bad(number, e));
            }
            sum = crc(line, sum);
            r.line(line).map_err(|e| bad(number, e))?;
        }
        Err(bad(lines.len(), "it breaks off before `@end`"))
    }
}

struct Reader {
    record: Option<Record>,
    now: f64,
    ended: bool,
    /// Text under way, by channel.
    pieces: Vec<Vec<u8>>,
}

type Said<T> = Result<T, String>;

fn number(word: Option<&str>) -> Said<i64> {
    word.and_then(|w| w.parse().ok()).ok_or_else(|| "a number is missing".to_string())
}

/// Microseconds, as seconds.
fn time(word: Option<&str>) -> Said<f64> {
    let us = number(word)?;
    if (0..=i64::from(u32::MAX) << 12).contains(&us) { Ok(us as f64 * 1e-6) } else { Err(format!("a time of {us} us")) }
}

impl Reader {
    fn line(&mut self, line: &str) -> Said<()> {
        let mut words = line.split(' ');
        let head = words.next().unwrap_or_default();
        if head == "@box" {
            if words.next() != Some("1") {
                return Err("a box of another version than this program knows".into());
            }
            let device = words.next().unwrap_or_default().to_string();
            let ask = words.collect::<Vec<_>>().join(" ");
            self.record = Some(Record { device, ask, channels: Vec::new(), boots: Vec::new(), stopped: false });
            return Ok(());
        }
        let r = self.record.as_mut().ok_or("it does not begin with `@box`")?;
        if self.ended {
            return Err("something comes after its end".into());
        }
        match head {
            "@channel" => {
                if number(words.next())? != r.channels.len() as i64 || r.channels.len() == CHANNELS {
                    return Err("the channels are not in order".into());
                }
                let kind = match words.next() {
                    Some("input") => Kind::Input,
                    Some("measured") => Kind::Measured,
                    Some("state") => Kind::State,
                    Some("count") => Kind::Count,
                    Some("command") => Kind::Command,
                    Some("event") => Kind::Event,
                    _ => return Err("a channel of an unknown kind".into()),
                };
                let name = words.next().unwrap_or_default().to_string();
                let (per_unit, step) = (number(words.next())?, number(words.next())?);
                if per_unit < 1 || step < 0 {
                    return Err(format!("`{name}` counts in {per_unit} per unit and steps of {step}"));
                }
                let unit = words.collect::<Vec<_>>().join(" ");
                r.channels.push(Channel { name, kind, per_unit: per_unit as f64, step: step as f64, unit });
                self.pieces.push(Vec::new());
            }
            "@from" => {
                let from = time(words.next())?;
                r.boots.push(Boot { from: Some(from), end: from, cause: number(words.next())?, ..Boot::default() });
                self.now = from;
            }
            "@before" => {
                let channel = channel(r, words.next())?;
                let value = number(words.next())?;
                r.boots.last_mut().ok_or("`@before` without `@from`")?.before.push((channel, value));
            }
            "@start" => {
                let alive = time(words.next())?;
                if let Some(last) = r.boots.last_mut() {
                    last.end = self.now + alive;
                }
                self.now = 0.0;
                r.boots.push(Boot { cause: number(words.next())?, ..Boot::default() });
                self.pieces.iter_mut().for_each(Vec::clear);
            }
            "@" => {
                self.now += time(words.next())?;
                let channel = channel(r, words.next())?;
                let value = number(words.next())?;
                let boot = r.boots.last_mut().ok_or("a change before any start")?;
                boot.end = self.now;
                let what = if r.channels[channel].kind.is_text() {
                    let piece = (value as i32).to_le_bytes();
                    let text = &mut self.pieces[channel];
                    text.extend(piece.iter().take_while(|b| **b != 0));
                    if !piece.contains(&0) {
                        return Ok(());
                    }
                    What::Text(std::mem::take(text))
                } else {
                    What::Value(value)
                };
                boot.changes.push(Change { at: self.now, channel, what });
            }
            "@now" | "@stopped" => {
                let boot = r.boots.last_mut().ok_or("it has never started")?;
                boot.end = self.now + time(words.next())?;
                r.stopped = head == "@stopped";
                self.ended = true;
            }
            _ => return Err(format!("`{head}` means nothing here")),
        }
        Ok(())
    }

    fn done(self) -> Said<Record> {
        let r = self.record.ok_or("it does not begin with `@box`")?;
        if !self.ended || r.boots.is_empty() || r.channels.is_empty() {
            return Err("it says nothing about a device".into());
        }
        Ok(r)
    }
}

fn channel(r: &Record, word: Option<&str>) -> Said<usize> {
    let n = number(word)?;
    usize::try_from(n).ok().filter(|n| *n < r.channels.len()).ok_or_else(|| format!("there is no channel {n}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box as text, with its checksum.
    fn boxed(lines: &[&str]) -> String {
        let sum = lines.iter().fold(!0, |sum, l| crc(l, sum));
        format!("noise\r\n{}\r\n@end {}\r\n> ", lines.join("\r\n"), !crc("@end", sum))
    }

    const HEAD: [&str; 5] = [
        "@box 1 lamp box",
        "@channel 0 input sw.pressed 1 0 ",
        "@channel 1 measured supply 1000 20 V",
        "@channel 2 command term 1 0 ",
        "@start 0 0",
    ];

    fn with(more: &[&str]) -> String {
        boxed(&[&HEAD[..], more].concat())
    }

    /// The checksum is CRC-32 of IEEE 802.3, whose value for this text is published.
    #[test]
    fn the_checksum_is_the_usual_one() {
        assert_eq!(!crc("123456789", !0), 0xcbf4_3926);
    }

    #[test]
    fn values_times_and_text() {
        // "box\n" fills a piece, so an empty one follows; "hi" ends in its own.
        let r = Record::read(&with(&["@ 1000 1 4980", "@ 500 2 175664994", "@ 10 2 0", "@ 90 2 26984", "@now 400"])).unwrap();
        assert_eq!((r.device.as_str(), r.ask.as_str()), ("lamp", "box"));
        let b = &r.boots[0];
        let texts: Vec<_> =
            b.changes.iter().filter_map(|c| if let What::Text(t) = &c.what { Some((c.at, &t[..])) } else { None }).collect();
        assert_eq!(texts.len(), 2);
        assert!((texts[0].0 - 1.51e-3).abs() < 1e-9 && texts[0].1 == b"box\n" && texts[1].1 == b"hi", "{texts:?}");
        assert!((b.end - 2e-3).abs() < 1e-9);
        assert_eq!(r.channels[1].show(4980), "4.98V");
    }

    #[test]
    fn frames_of_can_say_the_same() {
        let text = with(&["@ 1000 1 4980", "@now 400"]);
        let mut dump = String::from("181##11309\n");
        for (i, piece) in text.as_bytes().chunks(8).enumerate() {
            let hex: String = piece.iter().map(|b| format!("{b:02X}")).collect();
            // As the tool writes them into a file and as a node of the simulation prints them, among others.
            dump += &if i % 2 == 0 { format!("(1436509052.249713) can0 702#{hex}\n") } else { format!("702##1{hex}\n182#00\n") };
        }
        assert!(Record::is_whole(&dump) && !Record::is_whole(&dump[..dump.len() / 2]));
        assert_eq!(Record::read(&dump).unwrap(), Record::read(&text).unwrap());
    }

    #[test]
    fn what_was_forgotten_and_a_restart() {
        let text = boxed(
            &[&HEAD[..4], &["@from 5000000 0", "@before 1 4900", "@ 2000000 1 3000", "@start 0 2", "@ 10 1 3300", "@now 5"]].concat(),
        );
        let r = Record::read(&text).unwrap();
        assert_eq!((r.boots[0].from, &r.boots[0].before[..], r.boots[0].end), (Some(5.0), &[(1, 4900)][..], 7.0));
        assert_eq!(r.boots[1].cause, 2);
    }

    #[test]
    fn nothing_that_is_damaged_is_believed() {
        let good = with(&["@ 1000 1 4980", "@now 400"]);
        assert!(Record::read(&good).is_ok());
        let what = |text: &str| Record::read(text).unwrap_err().message;
        assert!(what(&good.replace("4980", "4990")).contains("checksum"));
        assert!(what(&good.replace("@now 400\r\n", "")).contains("checksum"));
        assert!(what(good.split("@end").next().unwrap()).contains("breaks off"));
        assert!(what("T=22.1\n").contains("no black box"));
        for (line, why) in [
            ("@ 5 7 1", "no channel 7"),
            ("@ 5 1", "number is missing"),
            ("@ -5 1 1", "a time of -5"),
            ("@ 9223372036854775807 1 1", "a time of"),
            ("@oops", "means nothing"),
            ("@channel 9 input x 1 0 ", "not in order"),
            ("@channel 3 input x 0 0 ", "0 per unit"),
        ] {
            assert!(what(&with(&[line, "@now 0"])).contains(why), "{line}: {}", what(&with(&[line, "@now 0"])));
        }
        assert!(what(&boxed(&HEAD[..4])).contains("nothing about a device"));
    }
}
