//! The small form of a board: its firmware as it is flashed, its plugs, and what people see and hear of it.
//!
//! The program makes it out of any board by itself, and it is worth nothing before every scenario of the board has been
//! played with it and in full: [`Apart`] is what differs.

use crate::build::{Image, build_small};
use crate::firmware::Firmware;
use nihilo_ir::{Design, Diag, Diags, ElementKind, Frame, LogLine, NodeReport, Part, SimReport, Unit, format_si};
use nihilo_lang::Project;
use serde::Serialize;

/// Share by which the current of the supply may differ.
pub const AMPS: f64 = 0.05;
/// Seconds by which something may come earlier or later: less than a person sees or hears, and less than a turn of a loop that
/// waits for a message.
pub const LATE: f64 = 1e-3;
/// Amperes that nobody misses: what a board takes that sleeps.
const LEAST_AMPS: f64 = 1e-6;

/// Firmware and simulator, the circuit in its small form.
pub fn build(p: &Project, d: &Design, firmware: &[Firmware]) -> Result<Image, Diags> {
    let lacking: Diags = Diags(lacks(d));
    if lacking.has_errors() { Err(lacking) } else { build_small(p, d, firmware) }
}

/// Parts for which there is no rule.
fn lacks(d: &Design) -> Vec<Diag> {
    let unknown = |k: ElementKind| matches!(k, ElementKind::Bridge | ElementKind::Pmsm | ElementKind::Dcmotor);
    let of = |part: &Part| {
        let e = part.elements.iter().find(|e| unknown(e.kind))?;
        let what = if e.kind == ElementKind::Bridge { "a bridge" } else { "a motor" };
        let why = format!("the small form does not know {what} yet, and `{}` has one", part.path);
        Some(Diag::error("S042", why).help("this device can only be played in full, with `nihilo sim`"))
    };
    d.parts.iter().filter_map(of).collect()
}

/// What differs between a scenario in full and in the small form.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Apart {
    pub scenario: String,
    /// What has to be equal and is not, in words.
    pub wrong: Vec<String>,
    /// The most by which a line of text, a line of a part or a picture came earlier or later, s.
    pub late: f64,
    /// Average current of the supply, A.
    pub amps: f64,
    pub small_amps: f64,
}

/// `full` and `small` are the same scenario.
pub fn apart(d: &Design, full: &SimReport, small: &SimReport) -> Apart {
    let mut out = Apart { scenario: full.scenario.clone(), ..Apart::default() };
    for (a, b) in full.checks.iter().zip(&small.checks).filter(|(a, b)| a.passed != b.passed) {
        out.wrong.push(format!("`{}`: {} in full, {} in the small form", a.text, a.measured, b.measured));
    }
    for (a, b) in full.nodes.iter().zip(&small.nodes) {
        one(d, a, b, &mut out);
    }
    if out.late > LATE {
        out.wrong.push(format!("something comes {} earlier or later than in full", format_si(out.late, Unit::Second)));
    }
    out
}

fn one(d: &Design, full: &NodeReport, small: &NodeReport, out: &mut Apart) {
    for (part, text) in &full.consoles {
        let other = small.consoles.get(part).map_or("", String::as_str);
        if other != text {
            let (mut a, mut b) = (text.lines(), other.lines());
            let (a, b) = std::iter::from_fn(|| Some((a.next(), b.next()))).find(|(a, b)| a != b || a.is_none()).unwrap_or_default();
            out.wrong.push(format!("{part} reads {:?} in full and {:?} in the small form", a.unwrap_or(""), b.unwrap_or("")));
        }
        let times = [full, small].map(|n| n.lines.get(part).cloned().unwrap_or_default());
        times[0].iter().zip(&times[1]).for_each(|(a, b)| out.late = out.late.max((a - b).abs()));
    }
    let said = |n: &NodeReport| n.log.iter().map(|l: &LogLine| (l.part.clone(), l.text.clone())).collect::<Vec<_>>();
    let (a, b) = (said(full), said(small));
    if let Some(i) = (0..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i)) {
        let line = |l: Option<&(String, String)>| l.map_or("nothing more".to_string(), |(part, text)| format!("{part}: {text}"));
        out.wrong.push(format!("`{}` in full, `{}` in the small form", line(a.get(i)), line(b.get(i))));
    }
    full.log.iter().zip(&small.log).for_each(|(a, b)| out.late = out.late.max((a.at - b.at).abs()));
    pictures(d, &full.frames, &small.frames, out);
    let (a, b) = (full.supply.avg_amps, small.supply.avg_amps);
    out.amps += a;
    out.small_amps += b;
    if (a - b).abs() > (AMPS * a.abs()).max(LEAST_AMPS) {
        out.wrong.push(format!("the supply gives {a:.4} A in full and {b:.4} A in the small form"));
    }
}

/// Both were looked at at the same times.
fn pictures(d: &Design, full: &[Frame], small: &[Frame], out: &mut Apart) {
    let changes = |all: &[Frame], part: usize| {
        let mut of: Vec<Frame> = all.iter().filter(|f| f.part == part).cloned().collect();
        of.dedup_by(|b, a| a.pixels == b.pixels);
        of
    };
    let mut parts: Vec<usize> = full.iter().chain(small).map(|f| f.part).collect();
    parts.sort_unstable();
    parts.dedup();
    for part in parts {
        let (a, b) = (changes(full, part), changes(small, part));
        match (0..a.len().max(b.len())).find(|&i| a.get(i).map(|f| &f.pixels) != b.get(i).map(|f| &f.pixels)) {
            Some(i) => {
                let at = a.get(i).or(b.get(i)).map_or(0.0, |f| f.at);
                out.wrong.push(format!("picture {} of {}, at {at:.3} s, is another one", i + 1, d.parts[part].path));
            }
            None => a.iter().zip(&b).for_each(|(a, b)| out.late = out.late.max((a.at - b.at).abs())),
        }
    }
}
