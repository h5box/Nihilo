//! What a real board has said and been told, `build/dev/real`: a line of JSON for each thing, with the seconds of this computer since the cable was looked for.
//! `nihilo compare` holds it against a simulated device that is told the same.

use super::port::News;
use nihilo_ir::Diag;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

const VERSION: u32 = 1;
/// Bytes, a day of eight numbers 50 times a second. A page that is forgotten does not fill the disk.
const MOST: u64 = 512 << 20;

#[derive(Serialize, Deserialize)]
struct Head {
    real_board: u32,
    /// For whoever opens it.
    note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Name {
    pub name: String,
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    /// It says who it is. `starts`: for the first time since it runs.
    Here {
        program: u32,
        right: bool,
        starts: bool,
        channels: Vec<Name>,
    },
    /// Seconds of its own clock, and what its program takes each number for; `null` is none.
    Row {
        seconds: f64,
        values: Vec<Option<f64>>,
    },
    /// Text for people, in hexadecimal.
    Text(String),
    /// All that went to it, as it was on the line, in hexadecimal.
    Sent(String),
    /// What somebody has ordered, in hexadecimal; it is in `sent`, too.
    Order {
        send: String,
        /// The same, as somebody has named them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        numbers: Option<BTreeMap<String, f64>>,
        /// `None`: the board has not answered.
        taken: Option<bool>,
    },
    /// A sign that the button is held came too late, and it has stopped by itself.
    Stopped,
    Restarted,
    /// It says nothing any more, or the port cannot be used.
    Gone,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub at: f64,
    #[serde(flatten)]
    pub what: What,
}

pub struct Record {
    to: BufWriter<File>,
    path: PathBuf,
    bytes: u64,
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Record {
    /// The next one in `dir`: `1.jsonl`, `2.jsonl`.
    pub fn begin(dir: &Path) -> Result<Record, Diag> {
        let cannot = |e| cannot(dir, &e);
        std::fs::create_dir_all(dir).map_err(cannot)?;
        let mut last = 0;
        for e in std::fs::read_dir(dir).map_err(cannot)? {
            let name = e.map_err(cannot)?.file_name();
            let number = name.to_str().and_then(|n| n.strip_suffix(".jsonl")).and_then(|n| n.parse().ok());
            last = last.max(number.unwrap_or(0u64));
        }
        let path = dir.join(format!("{}.jsonl", last.saturating_add(1)));
        let file = File::create_new(&path).map_err(|e| self::cannot(&path, &e))?;
        let mut out = Record { to: BufWriter::new(file), path, bytes: 0 };
        let note = "what the program of the board believes; nobody has measured it".into();
        out.line(&Head { real_board: VERSION, note })?;
        Ok(out)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn line(&mut self, line: &impl Serialize) -> Result<(), Diag> {
        let mut text = serde_json::to_vec(line).expect("numbers and words can be written");
        text.push(b'\n');
        self.bytes += text.len() as u64;
        self.to.write_all(&text).map_err(|e| cannot(&self.path, &e))
    }

    /// `Err`: it is over with this record.
    pub fn keeps(&mut self, at: f64, what: What) -> Result<(), Diag> {
        if self.bytes >= MOST {
            self.flushes()?;
            let what = format!("{} has {} MiB, and nothing more is written into it", self.path.display(), MOST >> 20);
            return Err(Diag::error("T001", what).help("start `nihilo dev` anew for another one"));
        }
        self.line(&Line { at, what })
    }

    /// What somebody reads has all that has been until now.
    pub fn flushes(&mut self) -> Result<(), Diag> {
        self.to.flush().map_err(|e| cannot(&self.path, &e))
    }
}

fn cannot(path: &Path, e: &std::io::Error) -> Diag {
    Diag::error("T001", format!("cannot write {}: {e}", path.display()))
}

impl What {
    /// Orders are kept with what was ordered, and that the board does not say.
    pub fn of(news: &News) -> Option<What> {
        Some(match news {
            News::Here { channels, program, right, starts, .. } => What::Here {
                program: *program,
                right: *right,
                starts: *starts,
                channels: channels.iter().map(|c| Name { name: c.name.clone(), unit: c.unit.clone() }).collect(),
            },
            News::Row { seconds, values } => {
                What::Row { seconds: *seconds, values: values.iter().map(|v| v.is_finite().then_some(*v)).collect() }
            }
            News::Text(bytes) => What::Text(hex(bytes)),
            News::Stopped => What::Stopped,
            News::Restarted => What::Restarted,
            News::Gone | News::Stranger(_) => What::Gone,
            News::Order { .. } => return None,
        })
    }
}

/// `None`: this is no record of a real board, but something else.
pub fn read(text: &str) -> Option<Result<Vec<Line>, Diag>> {
    let mut lines = text.lines().enumerate();
    let head: Head = serde_json::from_str(lines.next()?.1).ok()?;
    Some(told(&head, lines, text.ends_with('\n')))
}

fn told<'a>(head: &Head, lines: impl Iterator<Item = (usize, &'a str)>, whole: bool) -> Result<Vec<Line>, Diag> {
    if head.real_board != VERSION {
        let what = format!("the record has version {}, and this program reads version {VERSION}", head.real_board);
        return Err(Diag::error("T014", what).help("use the `nihilo` that has written it"));
    }
    let mut out = Vec::new();
    let mut lines = lines.peekable();
    while let Some((i, line)) = lines.next() {
        match serde_json::from_str(line) {
            Ok(line) => out.push(line),
            // The computer died while it was written.
            Err(_) if lines.peek().is_none() && !whole => {}
            Err(e) => {
                let help = "each line is one that `nihilo dev --device` has written";
                return Err(Diag::error("T014", format!("line {} of the record cannot be read: {e}", i + 1)).help(help));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read() {
        let dir = std::env::temp_dir().join(format!("nihilo-record-{}", std::process::id()));
        let all = [
            What::Here { program: 7, right: true, starts: false, channels: vec![Name { name: "volts A".into(), unit: "V".into() }] },
            What::Row { seconds: 1.25, values: vec![Some(0.1), None] },
            What::Sent("003f".into()),
            What::Order { send: "31".into(), numbers: Some([("speed left".to_string(), 1.5)].into()), taken: Some(true) },
            What::Text("0a".into()),
            What::Stopped,
            What::Restarted,
            What::Gone,
        ];
        let wanted: Vec<Line> = all.iter().enumerate().map(|(i, what)| Line { at: i as f64 / 3.0, what: what.clone() }).collect();
        let mut paths = Vec::new();
        for _ in 0..2 {
            let mut r = Record::begin(&dir).unwrap();
            wanted.iter().for_each(|l| r.keeps(l.at, l.what.clone()).unwrap());
            r.flushes().unwrap();
            paths.push(r.path().to_path_buf());
        }
        let text = std::fs::read_to_string(&paths[1]).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(paths, [dir.join("1.jsonl"), dir.join("2.jsonl")]);
        assert_eq!(read(&text).unwrap().unwrap(), wanted);
        // Torn off in the middle of a line, and spoilt in the middle.
        assert_eq!(read(&text[..text.len() - 3]).unwrap().unwrap(), wanted[..wanted.len() - 1]);
        assert!(read(&text.replace("0.1,", "?")).unwrap().is_err());
        assert!(read(&text.replacen(":1,", ":2,", 1)).unwrap().is_err_and(|d| d.message.contains("version 2")));
        assert!(read("edge 157\n").is_none() && read("").is_none());
    }
}
