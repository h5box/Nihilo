//! What there is to say about the device that runs: for whoever types `nihilo dev` a second time, and in `build/dev/now.json`.

use crate::sim::short;
use crate::step::{Curve, Server};
use nihilo_ir::{Diag, Frame};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Simulated seconds between two looks at lamps and sounders.
const LOOKS: f64 = 0.1;
/// Bytes of a terminal that are told, from its end.
const TAIL: usize = 4 << 10;
/// Lines for people, and how many of them each kind may take at the most; together they are no more than [`LINES`].
const LINES: usize = 40;
const COMPLAINTS: usize = 14;
const SAID: usize = 10;
const LOG: usize = 3;
/// Letters in a line.
const WIDTH: usize = 200;
/// Things of a kind in a line.
const MANY: usize = 8;

/// How the one that runs was started.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct How {
    pub steps: bool,
    pub lan: bool,
    pub exact: bool,
    pub fine: bool,
    pub bare: bool,
    pub words: bool,
    pub port: u16,
    pub ports: bool,
    /// The port that a board is on.
    pub device: Option<String>,
}

/// What lamps and sounders do at the moment: a mean over a while, so it has to be looked at all the time.
#[derive(Default)]
pub struct Senses {
    ids: Vec<(&'static str, String)>,
    curves: Vec<Curve>,
    next: f64,
    last: Vec<f64>,
}

impl Senses {
    pub fn of(server: &Server) -> Senses {
        let mut out = Senses::default();
        for x in server.things() {
            let Some(id) = x["id"].as_str() else { continue };
            let what = match x["kind"].as_str() {
                Some("lamp") => "light",
                Some("sound") => "sound",
                _ => continue,
            };
            if let Ok(curve) = server.curve(&format!("{what} {id}")) {
                out.ids.push((what, id.into()));
                out.curves.push(curve);
            }
        }
        out
    }

    pub fn look(&mut self, server: &mut Server) -> Result<(), Diag> {
        let now = server.session.now();
        // Time may have gone back.
        self.next = self.next.min(now + LOOKS);
        if !self.curves.is_empty() && server.session.has_come(self.next) {
            self.last = server.numbers(&mut self.curves)?;
            self.next = now + LOOKS;
        }
        Ok(())
    }

    /// Whether there is something to say already.
    pub fn knows(&self) -> bool {
        self.curves.is_empty() || self.last.iter().any(|x| x.is_finite())
    }

    fn value(&self, what: &str, id: &str) -> Value {
        let at = self.ids.iter().position(|(w, i)| (*w, i.as_str()) == (what, id));
        json!(at.and_then(|i| self.last.get(i)).filter(|x| x.is_finite()))
    }
}

/// What one sees, hears and feels from outside, each by its name in `things`: lamps, displays, sounders, joints, what is warm, and what
/// stands otherwise than at the start. `set`: what has been turned.
pub fn seen(server: &mut Server, senses: &Senses, set: &Value) -> Result<Vec<Value>, Diag> {
    let things = server.things();
    let pictures: Vec<Frame> = server.pictures()?;
    let name = |server: &Server, f: &Frame| server.path(f.part).to_string();
    let pictures: Vec<(String, Frame)> = pictures.into_iter().map(|f| (name(server, &f), f)).collect();
    let mut out = Vec::new();
    for x in &things {
        let (Some(id), Some(kind)) = (x["id"].as_str(), x["kind"].as_str()) else { continue };
        let mut one = json!({ "id": id, "kind": kind });
        let picture = pictures.iter().find(|(name, _)| name == id).and_then(|(_, f)| Some((f, f.bytes()?)));
        match (kind, picture) {
            // One with a chip of its own says what colour it has.
            ("lamp", Some((_, bytes))) => one["rgb"] = json!(bytes),
            ("lamp", None) => {
                one["colour"] = x["colour"].clone();
                (one["unit"], one["value"]) = (json!("A"), senses.value("light", id));
            }
            ("display", Some((f, bytes))) => {
                one["pixels"] = json!([f.width, f.height]);
                one["lit"] = json!(bytes.chunks(f.channels.max(1).into()).filter(|p| p.iter().any(|c| *c > 0)).count());
            }
            ("sound", _) => (one["unit"], one["value"]) = (json!("Hz"), senses.value("sound", id)),
            ("joint", _) => {
                let what = if x["slides"] == true { "position" } else { "angle" };
                one["unit"] = x["unit"].clone();
                one["value"] = number(server, &format!("{what} {id}"))?;
            }
            ("curve", _) if id.starts_with("temperature ") => {
                one["unit"] = x["unit"].clone();
                one["value"] = number(server, id)?;
            }
            _ => match set.get(id) {
                Some(value) if *value != x["value"] => {
                    one["unit"] = x["unit"].clone();
                    one["value"] = value.clone();
                }
                _ => continue,
            },
        }
        one.as_object_mut().into_iter().for_each(|o| o.retain(|key, v| key == "value" || !v.is_null()));
        out.push(one);
    }
    Ok(out)
}

fn number(server: &mut Server, id: &str) -> Result<Value, Diag> {
    let mut curve = [server.curve(id)?];
    Ok(json!(server.numbers(&mut curve)?.first().filter(|x| x.is_finite())))
}

/// The end of what a terminal has said, and how many bytes before it are left out.
pub fn tail(bytes: &[u8], lost: usize) -> Value {
    let from = bytes.len().saturating_sub(TAIL);
    json!({ "text": String::from_utf8_lossy(&bytes[from..]), "cut": from + lost })
}

/// For people, and for whoever pays for each line. `other`: switches that the one who asks has given and that say otherwise.
pub fn told(now: &Value, other: &[&str]) -> String {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let seconds = |v: &Value| short(v.as_f64().unwrap_or(0.0));
    let mut out = Vec::new();
    let round = &now["round"];
    let clock = if now["how"]["steps"] == true { "by steps" } else { "by the clock" };
    out.push(match (now["ok"] == true, now["seconds"].is_null()) {
        (true, _) => format!("round {round} runs, at {} s {clock}", seconds(&now["seconds"])),
        (false, true) => format!("round {round} does not run, and nothing else does"),
        (false, false) => {
            format!("round {round} does not run; round {} goes on, at {} s {clock}", now["running"], seconds(&now["seconds"]))
        }
    });
    if !other.is_empty() {
        let how = ["steps", "lan", "exact", "fine", "bare", "words", "ports"]
            .into_iter()
            .filter(|x| now["how"][*x] == true)
            .map(|x| format!("--{x}"));
        let how = how.collect::<Vec<_>>().join(" ");
        let how = if how.is_empty() { "without switches".into() } else { format!("with {how}") };
        out.push(format!(
            "{} not heeded: the one that runs here was started {how}, and this only asks it. End that one to begin otherwise",
            if other.len() == 1 { format!("{} is", other[0]) } else { format!("{} are", other.join(", ")) }
        ));
    }
    let complaints: Vec<String> = [&now["check"]["text"], &now["failed"]["text"]]
        .into_iter()
        .flat_map(|t| text(t).lines().map(String::from).collect::<Vec<_>>())
        .collect();
    let more = complaints.len().saturating_sub(COMPLAINTS);
    out.extend(complaints.into_iter().take(COMPLAINTS));
    if more > 0 {
        out.push(format!("{more} more lines of that: `nihilo check`, or build/dev/now.json"));
    }
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let left: Vec<String> = list(&now["left_out"]).iter().map(text).collect();
    if !left.is_empty() {
        out.push(format!("done to the last one, and this one has no place for it: {}", some(&left)));
    }
    let heard = now["heard"].as_object().cloned().unwrap_or_default();
    let mut room = SAID;
    for (i, (terminal, said)) in heard.iter().enumerate() {
        // Each gets its share of what is left.
        let lines: Vec<String> = text(&said["text"]).lines().map(String::from).collect();
        let share = (room / (heard.len() - i)).max(2) - 1;
        let cut = lines.len().saturating_sub(share);
        let before = match (cut, said["cut"].as_u64().unwrap_or(0)) {
            (0, 0) => String::new(),
            (lines, 0) => format!(", after {lines} lines that are in build/dev/now.json"),
            (lines, bytes) => format!(", after {lines} lines that are in build/dev/now.json and {bytes} bytes that are not"),
        };
        out.push(format!("{terminal} has said{before}:"));
        out.extend(lines[cut..].iter().map(|l| format!("  {l}")));
        room = room.saturating_sub(1 + lines.len() - cut);
        if room == 0 && i + 1 < heard.len() {
            out.push(format!("so have {}", some(&heard.keys().skip(i + 1).cloned().collect::<Vec<_>>())));
            break;
        }
    }
    if !now["real"].is_null() {
        out.push(real(&now["real"]));
    }
    let log = list(&now["log"]);
    for l in &log[log.len().saturating_sub(LOG)..] {
        out.push(format!(
            "{} s  {}{}: {}",
            seconds(&l["at"]),
            if l["fault"] == true { "FAULT " } else { "" },
            text(&l["part"]),
            text(&l["text"])
        ));
    }
    out.extend(senses(&list(&now["seen"])));
    if !now["notes"].is_null() {
        out.push(format!("notes that somebody has left, build/dev/notes.json: {}", now["notes"]));
    }
    if let Some(picture) = now["picture"].as_str() {
        out.push(format!("a picture of it: {picture}"));
    }
    out.truncate(LINES);
    out.iter()
        .map(|l| if l.chars().count() > WIDTH { l.chars().take(WIDTH - 1).chain(['…']).collect() } else { l.clone() } + "\n")
        .collect()
}

/// The board on the cable, and beside each of its numbers what the simulation has for it.
fn real(real: &Value) -> String {
    let who = format!("the board on {}: {}", real["port"].as_str().unwrap_or_default(), real["text"].as_str().unwrap_or_default());
    let (Some(channels), Some(values)) = (real["channels"].as_array(), real["values"].as_array()) else { return who };
    let numbers: Vec<String> = channels
        .iter()
        .zip(values)
        .enumerate()
        .map(|(i, (c, v))| {
            let simulated = real["simulated"][i].as_f64().map(|s| format!(" (simulated {})", short(s))).unwrap_or_default();
            let unit = c["unit"].as_str().unwrap_or_default();
            format!("{} {} {unit}{simulated}", c["name"].as_str().unwrap_or_default(), short(v.as_f64().unwrap_or(f64::NAN)))
        })
        .collect();
    format!("{who}: {}", some(&numbers))
}

fn some(all: &[String]) -> String {
    let more = all.len().saturating_sub(MANY);
    all[..all.len() - more].join(", ") + &if more > 0 { format!(" and {more} more") } else { String::new() }
}

/// One line for each kind that is there.
fn senses(seen: &[Value]) -> Vec<String> {
    let of = |kinds: &[&str]| seen.iter().filter(|x| kinds.contains(&x["kind"].as_str().unwrap_or_default())).collect::<Vec<_>>();
    let id = |x: &Value| x["id"].as_str().unwrap_or_default().to_string();
    let value = |x: &Value| x["value"].as_f64();
    let lamp = |x: &Value| match (x["rgb"].as_array(), value(x)) {
        (Some(rgb), _) => format!("{} rgb {}", id(x), rgb.iter().map(Value::to_string).collect::<Vec<_>>().join(" ")),
        (None, Some(a)) if a.abs() < 1e-6 => format!("{} dark", id(x)),
        (None, Some(a)) => format!("{} {:.2} mA", id(x), a * 1e3),
        (None, None) => format!("{} not known yet", id(x)),
    };
    let display = |x: &Value| format!("{} {}x{}, {} pixels lit", id(x), x["pixels"][0], x["pixels"][1], x["lit"]);
    let sound = |x: &Value| match value(x) {
        Some(0.0) => format!("{} silent", id(x)),
        Some(hertz) => format!("{} {hertz:.0} Hz", id(x)),
        None => format!("{} not known yet", id(x)),
    };
    let joint = |x: &Value| match (value(x), x["unit"].as_str()) {
        (Some(m), Some("m")) => format!("{} {:.1} mm", id(x), m * 1e3),
        (Some(rad), _) => format!("{} {:.1} deg", id(x), rad.to_degrees()),
        (None, _) => format!("{} not known yet", id(x)),
    };
    let mut warm = of(&["curve"]);
    warm.sort_by(|a, b| value(b).unwrap_or(f64::NEG_INFINITY).total_cmp(&value(a).unwrap_or(f64::NEG_INFINITY)));
    let warm: Vec<String> =
        warm.into_iter().filter_map(|x| Some(format!("{} {:.1} C", id(x).trim_start_matches("temperature "), value(x)?))).collect();
    let turned = |x: &Value| format!("{} {}{}", id(x), x["value"], x["unit"].as_str().map(|u| format!(" {u}")).unwrap_or_default());
    let all = |kinds: &[&str], f: &dyn Fn(&Value) -> String| of(kinds).into_iter().map(f).collect::<Vec<_>>();
    let lines = [
        ("lamps", all(&["lamp"], &lamp)),
        ("displays", all(&["display"], &display)),
        ("sound", all(&["sound"], &sound)),
        ("joints", all(&["joint"], &joint)),
        ("warm", warm),
        ("set", all(&["button", "switch", "plug", "wire", "slider", "choice"], &turned)),
    ];
    lines.iter().filter(|(_, all)| !all.is_empty()).map(|(what, all)| format!("{what}: {}", some(all))).collect()
}
