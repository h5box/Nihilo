//! `nihilo replay`

use crate::stages::{Sound, sound, write_all};
use crate::{Context, Done, Outcome};
use nihilo_ir::*;
use nihilo_lab::{Apart, Kind, Parting, ReplayOptions, ReplayReport};
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Records of a project that are played whenever none is named.
const KEPT: &str = "records";
/// The first line of a kept record, if it was played like a scenario.
const LIKE: &str = "like ";
/// The one after it, if it was not played from the last start.
const START: &str = "start ";
/// The largest box has some 65000 changes of 30 bytes.
const LARGEST: u64 = 16 << 20;
/// Milliseconds within which a control loop and the simulated one see the same thing.
const SLACK_MS: f64 = 25.0;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Replay {
    /// What the device printed when it was asked for its black box, or more of what its terminal showed: the last box in it
    /// counts. Without a file every record in `records` is played
    record: Option<PathBuf>,
    /// Keep the record in `records` of the project, where `nihilo replay` plays it from then on
    #[arg(long, requires = "record")]
    #[serde(default)]
    keep: bool,
    /// The surroundings of the device are those at the beginning of this scenario: supplies that are on, plugs that
    /// are in. The record only knows what the firmware noted
    #[arg(long, value_name = "SCENARIO")]
    like: Option<String>,
    /// Begin with this start of the program, the first in the box is 1, and end before the next one that came from
    /// outside. Without it the last such start is played, and what else the box has is told
    #[arg(long, value_name = "N", requires = "record")]
    start: Option<usize>,
    /// Take moments for the same that are so many milliseconds apart
    #[arg(long, value_name = "MS", default_value_t = SLACK_MS)]
    #[serde(default = "slack")]
    slack: f64,
}

fn slack() -> f64 {
    SLACK_MS
}

fn failed(what: &str, path: &Path, e: &std::io::Error) -> Diag {
    Diag::error("T001", format!("cannot {what} {}: {e}", path.display()))
}

fn read(path: &Path) -> Result<String, Diag> {
    let size = std::fs::metadata(path).map_err(|e| failed("read", path, &e))?.len();
    if size > LARGEST {
        return Err(Diag::error("H021", format!("{} has {size} bytes, more than any black box prints", path.display()))
            .help("cut out what comes from the last `@box` to `@end`"));
    }
    // A terminal shows other bytes, too.
    std::fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| failed("read", path, &e))
}

impl Replay {
    pub fn run(&self, ctx: &mut Context) -> Done {
        if self.record.is_none() && (self.keep || self.start.is_some()) {
            return Err(Diag::error("E004", "`keep` and `start` need a `record` file").help("name the file to replay as `record`").into());
        }
        if !(self.slack > 0.0 && self.slack <= 10_000.0) {
            return Err(Diag::error("E040", format!("a slack of {} ms", self.slack)).help("give it as milliseconds, more than 0").into());
        }
        let s = match sound(ctx)? {
            Ok(s) => s,
            Err(outcome) => return Ok(outcome),
        };
        let home = s.project.build_dir().parent().map(Path::to_path_buf).unwrap_or_default().join(KEPT);
        let files = match &self.record {
            Some(file) => vec![ctx.dir.join(file)],
            None => kept(&home)?,
        };
        let (mut text, mut results, mut found, mut scenarios) = (String::new(), Vec::new(), Diags::default(), Vec::new());
        for file in &files {
            let name = file.file_stem().map_or("record".into(), |n| n.to_string_lossy().into_owned());
            let record = read(file)?;
            let kept = |what: &str| record.lines().take(2).find_map(|l| l.strip_prefix(what)).map(|l| l.trim().to_string());
            let options = ReplayOptions {
                slack: self.slack / 1000.0,
                like: self.like.clone().or_else(|| kept(LIKE)),
                start: self.start.or_else(|| kept(START).and_then(|n| n.parse().ok())),
            };
            let r = match nihilo_lab::replay(&s.project, &s.design, &record, &options, &mut ctx.watch()) {
                Ok(r) => r,
                Err(diags) => return Ok(Outcome { refused: true, ..s.outcome(diags) }),
            };
            if !text.is_empty() {
                text.push('\n');
            }
            told(&s, &name, &r, &mut text);
            found.extend(findings(&s, &r));
            results.push(digest(&name, &r));
            scenarios.push((format!("{name}.nhl"), scenario(&s.design, &name, &r).into_bytes()));
            if self.keep {
                let to = home.join(format!("{name}.box"));
                if to.exists() {
                    return Err(Diag::error("T001", format!("{} is there already", to.display()))
                        .help("give the record another name")
                        .into());
                }
                std::fs::create_dir_all(&home).map_err(|e| failed("make", &home, &e))?;
                let mut first = self.like.as_ref().map_or(String::new(), |l| format!("{LIKE}{l}\n"));
                if let Some(n) = self.start {
                    let _ = writeln!(first, "{START}{n}");
                }
                std::fs::write(&to, first + &record).map_err(|e| failed("write", &to, &e))?;
                let _ = writeln!(text, "kept as {KEPT}/{name}.box; `nihilo replay` plays it from now on");
            }
        }
        for path in write_all(&s.project.build_dir(), "replay", &scenarios)? {
            let _ = writeln!(text, "as a scenario: {}", path.display());
        }
        Ok(Outcome { text, result: json!({ "records": results }), ..s.outcome(found) })
    }
}

fn kept(home: &Path) -> Result<Vec<PathBuf>, Diags> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(home).into_iter().flatten().flatten().map(|e| e.path()).collect();
    all.retain(|p| p.extension().is_some_and(|x| x == "box"));
    all.sort();
    if all.is_empty() {
        let help = "name the file with what the device printed: `nihilo replay FILE`; with `--keep` it stays in the project";
        return Err(Diag::error("H021", format!("the project has no records in `{KEPT}`")).help(help).into());
    }
    Ok(all)
}

/// Seconds of a program, exact enough to find the moment in the record.
fn moment(seconds: f64) -> String {
    format!("{seconds:.3} s")
}

/// `hal_reset_cause` in words.
fn cause(cause: i64) -> &'static str {
    match cause {
        0 => "its supply came back",
        1 => "somebody pressed its reset",
        2 => "its watchdog bit",
        3 => "its program asked for it",
        _ => "nobody knows why",
    }
}

fn text(bytes: Option<&Vec<u8>>) -> String {
    bytes.map_or("nothing".into(), |b| format!("{:?}", String::from_utf8_lossy(b)))
}

/// What was different, on the clock of the device.
fn parted(r: &ReplayReport, p: &Parting) -> String {
    let at = moment(p.at + r.zero);
    let channel = |c: usize| &r.record.channels[c];
    match &p.what {
        Apart::Value { channel: c, device, simulated } if channel(*c).kind == Kind::Count => {
            let (device, simulated) = (device.unwrap_or(0), simulated.unwrap_or(0));
            format!("until {at} `{}` has gone on by {device} in the device and by {simulated} in the simulation", channel(*c).name)
        }
        Apart::Value { channel: c, device, simulated } => {
            let c = channel(*c);
            let shown = |v: Option<i64>| v.map_or("never noted".into(), |v| c.show(v));
            format!("at {at} `{}` is {} in the device and {} in the simulation", c.name, shown(*device), shown(*simulated))
        }
        Apart::Text { channel: c, device, simulated } => format!(
            "at {at} `{}` says {} in the device and {} in the simulation",
            channel(*c).name,
            text(device.as_ref()),
            text(simulated.as_ref())
        ),
        Apart::Restart { cause: why } => {
            format!("after {at} the device started again, because {}, and the simulation did not", cause(*why))
        }
        Apart::SimulatedRestart { cause: why } => {
            format!("after {at} the simulated device started again, because {}, and the real one did not", cause(*why))
        }
    }
}

fn told(s: &Sound, name: &str, r: &ReplayReport, out: &mut String) {
    let boots = &r.record.boots[r.from_boot..];
    let changes: usize = boots.iter().map(|b| b.changes.len()).sum();
    let _ =
        writeln!(out, "{name}: {} of `{}`, {changes} changes of {} channels", moment(r.seconds), r.record.device, r.record.channels.len());
    if !r.elsewhere.is_empty() {
        let others: Vec<String> = r.elsewhere.iter().map(|n| format!("`--start {n}`")).collect();
        let _ = writeln!(
            out,
            "it begins with start {} of the program; the box has more, which this does not say anything about: {}",
            r.from_boot + 1,
            others.join(", ")
        );
    }
    let inputs = r.scenario.len();
    let _ =
        writeln!(out, "played {inputs} steps to `{}`, which noticed them within {:.1} ms of the same moments", s.design.name, r.off * 1e3);
    let Some(p) = &r.parting else {
        let _ = writeln!(out, "the simulated device does the same, from the beginning to the end");
        return;
    };
    let _ = writeln!(out, "first difference: {}", parted(r, p));
    let mut others: Vec<&Parting> = r.each.iter().filter_map(|(_, o)| o.as_ref()).filter(|o| *o != p).collect();
    others.sort_by(|a, b| a.at.total_cmp(&b.at));
    for o in others {
        let _ = writeln!(out, "  then {}", parted(r, o));
    }
    let same: Vec<&str> = r.each.iter().filter(|(_, o)| o.is_none()).map(|(c, _)| r.record.channels[*c].name.as_str()).collect();
    if !same.is_empty() {
        let _ = writeln!(out, "  the same to the end: {}", same.join(", "));
    }
    if r.tolerated {
        let _ = writeln!(out, "devices whose parts are within their tolerances do that as well; one of them has");
        for x in &r.deviations {
            let _ = writeln!(out, "  {x}");
        }
        return;
    }
    let _ = writeln!(out, "{} devices with one difference were asked for what explains it best", r.tried);
    if r.given_up > 0 {
        let _ = writeln!(out, "{} of them broke down in the simulation or took too long, and say nothing", r.given_up);
    }
    for e in &r.explanations {
        let until = if e.whole { "and then they agree to the end" } else { "and then they still differ somewhere" };
        let _ = writeln!(out, "  {}: {} instead of {}, {until}", e.name, e.value, e.nominal);
    }
    if r.explanations.is_empty() {
        let _ = writeln!(out, "  none of them does");
    }
}

fn findings(s: &Sound, r: &ReplayReport) -> Diags {
    let mut all = Diags::default();
    if let Some(from) = r.record.boots[r.from_boot].from {
        let text = format!(
            "the box had forgotten what was before {}: the simulated device begins there with the values of that moment",
            moment(from)
        );
        all.push(Diag::note("H027", text).help("give the box more room, or let it notice smaller changes less often: a larger `step`"));
    }
    if r.off * 1e3 > SLACK_MS {
        let text = format!("the simulated device notices the inputs up to {:.0} ms before or after the real one did", r.off * 1e3);
        all.push(Diag::warning("H028", text).help("note an input where the firmware reads it, before anything else depends on it"));
    }
    let Some(p) = &r.parting else { return all };
    let data = json!({ "at": p.at + r.zero, "explanations": r.explanations });
    let about = match &p.what {
        Apart::Value { channel, .. } | Apart::Text { channel, .. } => r.record.channels[*channel].name.clone(),
        _ => "reset".into(),
    };
    if r.forgotten {
        let text = format!("{}, and the box has forgotten what made it so: nothing can be said about what follows", parted(r, p));
        let help = "give the box more room, so that it goes back to the start of the program, and record it again";
        all.push(Diag::error("H029", text).about(about).help(help).data(data));
        return all;
    }
    if r.tolerated {
        let text = format!("{}, which is within the tolerances of its parts", parted(r, p));
        let help =
            "if the device should not do that, let the design ask for closer parts, or the firmware bear it: `nihilo redteam tolerance`";
        all.push(Diag::warning("H026", text).about(about).help(help).data(data));
        return all;
    }
    // Before the program has noted anything else.
    let at_start = p.at <= r.scenario.first().map_or(f64::INFINITY, |s| s.at);
    let kept = at_start
        && r.record.boots[r.from_boot].cause != 0
        && matches!(&p.what, Apart::Value { channel, .. }
        if r.record.channels[*channel].kind == Kind::State);
    let help = match &r.explanations[..] {
        [] if kept => "the record begins with a restart: if the firmware keeps this number over one, note it as BOX_COUNT, whose \
                       beginning is not compared"
            .into(),
        [] => "no single part, joint or bridge explains it: it may be something that lasted a moment, two things at once, or what the \
             simulation leaves out, docs/STATUS.md"
            .into(),
        [first, ..] if !first.whole => format!(
            "nothing alone explains all of it; closest comes {} of {} instead of {}. Look there first, and for something that lasted a \
             moment or two things at once",
            first.name, first.value, first.nominal
        ),
        [one] => format!("measure it at the device: {} of {} instead of {} explains it best", one.name, one.value, one.nominal),
        [first, more @ ..] => {
            let more: Vec<String> = more.iter().map(|e| format!("{} of {}", e.name, e.value)).collect();
            format!("measure at the device which it is: {} of {} explains it, and as well {}", first.name, first.value, more.join(", "))
        }
    };
    let origin = r.explanations.first().and_then(|e| e.part).and_then(|p| s.design.parts[p].origin.as_ref());
    all.push(Diag::error("H025", parted(r, p)).about(about).at_opt(origin).help(help).data(data));
    all
}

fn digest(name: &str, r: &ReplayReport) -> Value {
    let difference = r
        .parting
        .as_ref()
        .map(|p| json!({ "at": p.at + r.zero, "what": parted(r, p), "within_tolerances": r.tolerated, "deviations": r.deviations }));
    let differ: Vec<&str> = r.each.iter().filter(|(_, o)| o.is_some()).map(|(c, _)| r.record.channels[*c].name.as_str()).collect();
    json!({
        "differ": differ,
        "name": name, "device": r.record.device, "seconds": r.seconds, "steps": r.scenario.len(),
        "start": r.from_boot + 1, "other_starts": r.elsewhere,
        "channels": r.record.channels, "difference": difference, "explanations": r.explanations, "devices_tried": r.tried, "devices_given_up": r.given_up,
        "faults": r.faults.iter().map(|l| json!({ "at": l.at, "part": l.part, "text": l.text })).collect::<Vec<_>>(),
    })
}

/// The replay as source, for whoever wants to go on from there.
fn scenario(d: &Design, name: &str, r: &ReplayReport) -> String {
    let word: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let mut out = format!("// What `{}` recorded, as `nihilo replay` played it.\n", r.record.device.escape_default());
    let kinds = |kind| r.record.channels.iter().filter(move |c| c.kind == kind).map(|c| c.name.escape_default().to_string());
    let measured: Vec<String> =
        kinds(Kind::Measured).chain(kinds(Kind::State)).chain(kinds(Kind::Count)).chain(kinds(Kind::Event)).collect();
    if !measured.is_empty() {
        let _ = writeln!(out, "// The record also has {}: say in `expect` what they should have been.", measured.join(", "));
    }
    let _ = writeln!(out, "scenario field-{} for {}s {{", word.trim_matches('-'), number(r.seconds + 1.0));
    for step in &r.scenario {
        let at = if step.at == 0.0 { String::new() } else { format!("at {}s ", number(step.at)) };
        let path = |p: PartId| d.parts[p].path.as_str();
        let action = match &step.action {
            Action::Set { part, stimulus, value, .. } => format!("set {}.{stimulus} {}", path(*part), exact(d, *part, stimulus, *value)),
            Action::Pulse { part, stimulus, value, hold } => {
                format!("pulse {}.{stimulus} {} for {}s", path(*part), exact(d, *part, stimulus, *value), number(*hold))
            }
            Action::Send { part, bytes } => {
                let shown =
                    String::from_utf8_lossy(bytes).replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\r', "\\r");
                format!("send {} \"{shown}\"", path(*part))
            }
            Action::Hang { part } => format!("hang {}", path(*part)),
            Action::Ambient { celsius, .. } => format!("ambient {}C", number(*celsius)),
        };
        let _ = writeln!(out, "    {at}{action}");
    }
    out.push_str("}\n");
    out
}

/// Without the noise of binary fractions; to a microsecond.
fn number(value: f64) -> String {
    let text = format!("{value:.6}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn exact(d: &Design, part: PartId, stimulus: &str, value: f64) -> String {
    let unit = d.def(part).stimuli.iter().find(|s| s.name == stimulus).map_or(Unit::One, |s| s.default.unit);
    format!("{}{}", number(value), unit.symbol())
}
