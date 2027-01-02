//! `nihilo sim`

use crate::between::{self, Between};
use crate::check::checked_machine;
use crate::dressed::Wardrobe;
use crate::hits::Hits;
use crate::live::{self, Lived, live};
use crate::sees;
use crate::stages::{Played, Sound, building, built, by_name, keep_currents, left_behind, means, played, running, write_all};
use crate::view::runs::played_by;
use crate::warmth::Boards;
use crate::{Context, Done, picture};
use nihilo_ir::machine::{CableEnd, JointKind, Machine, MachineAction, MachineExpectation, MachineScenario, MachineStep, REST_SPEED};
use nihilo_ir::*;
use nihilo_lab::kept::order::{self, Order};
use nihilo_lab::{News, side_by_side};
use nihilo_lang::{CompiledMachine, Found, MachineProject, Project};
use nihilo_motion::film::Film;
use nihilo_motion::machine::Moving;
use nihilo_motion::space::Pose;
use nihilo_motion::{Shape, Solid};
use nihilo_native::firmware::clock_from;
use nihilo_native::judge::lasting;
use nihilo_native::who::{Share, Way, Who, who};
use nihilo_native::{At, Motion, RunOptions, Session, Stand, broken_promises, build_firmware, findings, from_the_start, name_places};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

/// Seconds between two looks at the displays with `--frames`.
const LOOK_EVERY: f64 = 0.1;
/// Pictures handed to an agent; all of them are files.
const SHOWN: usize = 6;
/// Seconds after which somebody who waited is told what for.
const LONG: f64 = 5.0;
/// Of a longer text only so many lines from either end are shown, and of a longer line so many
/// characters. All of it is a file.
const LINES: usize = 40;
const CHARS: usize = 200;

#[derive(Clone, Debug, Default, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sim {
    /// Scenarios to run; all of them when none is named
    #[serde(default)]
    scenarios: Vec<String>,
    /// Record the voltage of a net (`V3V3`, `bus.sda` or `mcu.PD4`): a sketch, and a table
    /// in build/sim. May be repeated
    #[arg(long, value_name = "NET")]
    #[serde(default)]
    wave: Vec<String>,
    /// Say who takes how much current from a net and who gives it, on average over the scenario and over its last
    /// second, the most first: what empties the battery of a device that sleeps. May be repeated
    #[arg(long, value_name = "NET", conflicts_with = "live")]
    #[serde(default)]
    who: Vec<String>,
    /// Show what lights and displays look like whenever it changes: colours of lights in the
    /// text, pictures of displays in build/sim; of a machine also the film of each scenario
    #[arg(long)]
    #[serde(default)]
    frames: bool,
    /// Use finer tolerances, and compute every pulse of a converter or a motor's bridge
    #[arg(long)]
    #[serde(default)]
    exact: bool,
    /// Let `hal_millis()` begin anew at 0 so many seconds after the start, as it does after 49.7 days,
    /// and `hal_micros()` with it
    #[arg(long, value_name = "SECONDS", value_parser = clap::value_parser!(f64))]
    #[serde(default)]
    wrap: Option<f64>,
    /// Use the tolerances of `exact`, but the mean of such pulses: what `fab` and `redteam` do where there are any. `fab` does not
    /// play again what has been played so, or with `exact` where a device has no such pulses, and has not changed since
    #[arg(long, conflicts_with = "exact")]
    #[serde(default)]
    fine: bool,
    /// Compute every board of a machine, however long that takes. Without it a machine that would take more than minutes moves with joints of
    /// a few numbers each, and only the seconds that press them hardest are played in full
    #[arg(long, conflicts_with = "live")]
    #[serde(default)]
    whole: bool,
    /// Keep pace with the clock on the wall until it is interrupted, or for so many seconds, and
    /// open a pseudo terminal, on Windows a TCP port, for each serial cable to a computer. With a
    /// scenario its steps happen, without one nothing does. `build/live/control` is one more such
    /// port: write `press sw` or `set env.temperature 45C over 2s` into it, as a scenario says it,
    /// and it answers `ok` or why not. `list` tells what can be set, `watch PART` shows what a part
    /// reports, `help` the rest
    #[arg(long, value_name = "SECONDS", value_parser = live::length, num_args = 0..=1, require_equals = true, conflicts_with_all = ["wave", "frames"])]
    #[serde(skip)]
    live: Option<Option<f64>>,
}

/// How a live run went, for whoever reads and for programs.
fn told(lived: &Lived) -> (String, Value) {
    let text = format!("{} s simulated, {:.2} times the pace of the clock\n", short(lived.seconds), lived.pace());
    let port = |(part, at): &(String, std::path::PathBuf)| (part.clone(), json!(at));
    let ports: serde_json::Map<String, Value> = lived.ports.iter().map(port).collect();
    (text, json!({ "seconds": lived.seconds, "pace": lived.pace(), "ports": ports, "control": lived.control }))
}

impl Sim {
    /// One scenario of a machine with every board that it has.
    pub fn whole(scenario: &str) -> Sim {
        Sim { scenarios: vec![scenario.into()], whole: true, ..Sim::default() }
    }

    fn fidelity(&self) -> Fidelity {
        match (self.exact, self.fine) {
            (true, _) => Fidelity::Exact,
            (_, true) => Fidelity::Fine,
            _ => Fidelity::Fast,
        }
    }

    /// Makes `--wrap` true for this device, and returns it as it was.
    fn late(&self, s: &mut Sound) -> Result<Option<Design>, Diag> {
        let Some(seconds) = self.wrap else { return Ok(None) };
        let ms = (seconds * 1e3).round();
        if !(1.0..=f64::from(u32::MAX)).contains(&ms) {
            return Err(Diag::error("T002", "`--wrap` takes seconds, from 0.001 to 4294967"));
        }
        let late = clock_from(&s.design, (ms as u32).wrapping_neg());
        Ok(Some(std::mem::replace(&mut s.design, late)))
    }

    /// The scenario that runs live; `None` when none was named.
    fn alone(&self, chosen: &[usize]) -> Result<Option<usize>, Diag> {
        match chosen {
            _ if self.scenarios.is_empty() => Ok(None),
            [one] => Ok(Some(*one)),
            _ => Err(Diag::error("T002", "only one scenario at a time can run live")),
        }
    }

    pub fn run(&self, ctx: &mut Context) -> Done {
        if let Found::Machine(m) = Found::load(&ctx.dir)? {
            return self.machine(&m, ctx);
        }
        let mut s = match running(ctx)? {
            Ok(s) => s,
            Err(outcome) => return Ok(outcome),
        };
        let usual = self.late(&mut s)?;
        let d = &s.design;
        let stories: Vec<&Scenario> = d.stories().collect();
        let there: Vec<&str> = stories.iter().map(|s| s.name.as_str()).collect();
        if there.is_empty() && self.live.is_none() {
            let help = "write a `scenario`: what happens, and what has to be true; `nihilo explain language` shows how";
            return Err(Diag::error("E040", "the device has no scenario, so there is nothing to simulate").help(help).into());
        }
        let chosen = if self.scenarios.is_empty() { (0..there.len()).collect() } else { by_name("scenario", &self.scenarios, &there)? };
        let nets: Vec<&str> = d.nets.iter().map(|n| n.name.as_str()).collect();
        let called = |name: &String| d.net_called(name).map_or(name.clone(), |n| d.nets[n].name.clone());
        let waves = by_name("net", &self.wave.iter().map(called).collect::<Vec<_>>(), &nets)?;
        self.asked(d)?;

        let mut found = Diags::default();
        let image = match built(&s, &mut found, &mut ctx.watch()) {
            Ok((made, image)) => {
                if let Some(usual) = &usual
                    && build_firmware(&s.project, usual)?.iter().map(|f| &f.sha256).eq(made.iter().map(|f| &f.sha256))
                {
                    let why = "`--wrap` changes nothing here: no firmware of this device has `hal_millis()`";
                    return Err(Diag::error("T002", why).into());
                }
                image
            }
            // Errors in the firmware are findings like any other.
            Err(diags) => return Ok(s.outcome(diags)),
        };
        if let Some(seconds) = self.live {
            let sc = self.alone(&chosen)?.map(|i| stories[i]);
            if let Some(sc) = sc.filter(|sc| !sc.cuts.is_empty()) {
                let e = Diag::error("T002", format!("a pin comes off in `{}`, which does not run live", sc.name));
                return Err(e.help("play it without `--live`").into());
            }
            let folder = s.project.build_dir().join("live");
            let mut run = || {
                let mut session = live::device(&image, d, sc, self.fidelity())?;
                live(&mut session, d, live::Runs::Device(d), seconds, &folder, &mut |_| Ok(()), &mut ctx.watch())
            };
            let lived = match run() {
                Ok(lived) => lived,
                Err(e) => return Ok(s.outcome(e.into())),
            };
            let (text, result) = told(&lived);
            return Ok(crate::Outcome { text, result, ..s.outcome(found) });
        }
        let scenarios: Vec<&Scenario> = chosen.iter().map(|&i| stories[i]).collect();
        let fidelity = self.fidelity();
        let mut options = RunOptions { waves: waves.clone(), frames_every: self.frames.then_some(LOOK_EVERY), ..RunOptions::default() };
        if fidelity != Fidelity::Fast {
            // As `fab` plays them, which then need not do it again.
            options = crate::view::recording(d);
            options.waves.extend(waves.iter().filter(|w| !options.waves.contains(w)).copied().collect::<Vec<_>>());
        }
        let Played { mut runs, kept } = played(&s, &image, &scenarios, fidelity, &options, &mut found, &mut ctx.watch());
        // With another clock it is another device.
        if usual.is_none() && self.scenarios.is_empty() {
            keep_currents(&s, fidelity, &runs);
        }
        let mistaken = mistaken(d, &runs);
        for n in runs.iter_mut().flat_map(|r| &mut r.nodes) {
            n.waves.retain(|w| waves.contains(&w.net));
            n.waves.sort_by_key(|w| waves.iter().position(|net| *net == w.net));
            if !self.frames {
                n.frames.clear();
            }
            only_changes(&mut n.frames);
        }

        let detailed = runs.len() == 1 || self.frames || !self.wave.is_empty();
        let mut text = self.text(d, &runs, &[], detailed);
        if !kept.is_empty() {
            let _ = writeln!(text, "nothing has changed for {} since an earlier run, so it was not repeated", kept.join(", "));
        }
        let (mut told, mut files) = (digest(d, &runs), files(d, &runs));
        tell_mistaken(mistaken, &mut text, &mut told, &mut files);
        let mut result = json!({ "runs": told, "kept": kept });
        self.tell_who(d, &runs, &mut text, &mut result)?;
        let images = shown(&files);
        found.extend(findings(d, &runs));
        found.extend(nihilo_physics::overloaded_contacts(d, &runs));
        if fidelity == Fidelity::Fine {
            found.extend(means(&s, &image, &runs, &mut ctx.watch()).unwrap_or_else(|why| why));
        }
        write_runs(&s.project.build_dir(), &runs, &files)?;
        s.answered(&runs, false);
        text += &left_behind(&s.project);
        Ok(crate::Outcome { text, result, images, ..s.outcome(found) })
    }

    /// The nets of `--who`.
    fn asked(&self, d: &Design) -> Result<Vec<NetId>, Diags> {
        let nets: Vec<&str> = d.nets.iter().map(|n| n.name.as_str()).collect();
        let called = |name: &String| d.net_called(name).map_or(name.clone(), |n| d.nets[n].name.clone());
        by_name("net", &self.who.iter().map(called).collect::<Vec<_>>(), &nets)
    }

    fn tell_who(&self, d: &Design, runs: &[SimReport], text: &mut String, result: &mut Value) -> Result<(), Diags> {
        let nets = self.asked(d)?;
        let mut all = Vec::new();
        for r in runs {
            for (i, n) in r.nodes.iter().enumerate() {
                for &net in &nets {
                    let who = who(d, n, net);
                    text.push_str(&takers(d, r, i, n, net, &who));
                    let named = |s: &Share| {
                        let to = s.to.map(|n| &d.nets[n].name);
                        json!({ "part": d.parts[s.part].path, "way": s.way, "to": to, "amps": s.amps, "at_end": s.at_end })
                    };
                    let uncounted: Vec<&String> = who.uncounted.iter().map(|p| &d.parts[*p].path).collect();
                    all.push(json!({
                        "scenario": r.scenario, "node": i, "net": d.nets[net].name, "end_seconds": n.end.as_ref().map(|e| e.seconds),
                        "shares": who.shares.iter().map(named).collect::<Vec<_>>(), "uncounted": uncounted, "rest": who.rest,
                    }));
                }
            }
        }
        if !all.is_empty() {
            result["who"] = json!(all);
        }
        Ok(())
    }

    /// `more`: for each run of a machine what it has besides.
    fn text(&self, d: &Design, runs: &[SimReport], more: &[Moved], detailed: bool) -> String {
        let mut out = String::new();
        for (i, r) in runs.iter().enumerate() {
            let nothing = Moved::default();
            let more = more.get(i).unwrap_or(&nothing);
            out.push_str(&judged(r, more, &patience(d, r).unwrap_or_default()));
            if detailed {
                for (i, n) in r.nodes.iter().enumerate() {
                    if r.nodes.len() > 1 {
                        let _ = writeln!(out, "  node {i}");
                    }
                    self.node(d, r, i, n, more.small, &mut out);
                }
            }
        }
        out
    }

    fn node(&self, d: &Design, r: &SimReport, node: usize, n: &NodeReport, small: bool, out: &mut String) {
        let amps = |a: f64| format_si(rounded(a), Unit::Ampere);
        let _ = match small {
            true => writeln!(out, "  supply    {} on average", amps(n.supply.avg_amps)),
            false => writeln!(
                out,
                "  supply    {} on average, {} at most, at {}{}",
                amps(n.supply.avg_amps),
                amps(n.supply.peak_amps),
                format_si(rounded(n.supply.peak_at), Unit::Second),
                unsettled(d, n).map_or(String::new(), |name| format!(", before {name} has come up"))
            ),
        };
        for b in &n.batteries {
            let _ = write!(out, "  battery   {}: {} on average", d.parts[b.part].path, amps(b.amps));
            if let Some(lasts) = b.lasts() {
                let _ = write!(out, ", a full one lasts {}", lasting(lasts));
                // Coming up or a sleep in the end: the mean says little about either.
                if b.at_end > 0.0 && !(0.8..1.25).contains(&(b.at_end / b.amps)) {
                    let _ = write!(out, "; {} at the {} of the end", lasting(b.coulombs / b.at_end), amps(b.at_end));
                }
            }
            out.push('\n');
        }
        for f in &n.firmware {
            let whose = if n.firmware.len() > 1 { format!("{}: ", d.parts[f.chip].path) } else { String::new() };
            let _ = write!(
                out,
                "  firmware  {whose}{} of {} bytes flash, {} of {} bytes RAM ({} of them stack), core busy {:.1} % of the time",
                f.flash_bytes,
                f.flash_total,
                f.ram_bytes,
                f.ram_total,
                f.stack_bytes,
                100.0 * f.busy
            );
            let r = f.restless;
            if r.longest > 0.0 {
                let time = |t: f64| format_si(t, Unit::Second);
                let _ = write!(out, ", at most {} without a rest, from {} on", time(r.longest), time(r.at));
                let _ = match (r.times, r.other > 0.0) {
                    (_, false) => Ok(()),
                    (1, true) => write!(out, ", else {}", time(r.other)),
                    (n, true) => write!(out, ", {n} times about so long, else {}", time(r.other)),
                };
            }
            out.push('\n');
        }
        for (part, text) in &n.consoles {
            let _ = writeln!(out, "  {part} received");
            let (lines, more) = ends(text);
            let mut lines: Vec<String> = lines.iter().map(|l| format!("| {}", l.escape_debug())).collect();
            if more > 0 {
                lines.insert(LINES, format!("  .. {more} more lines in {}", console_file(r, node, part)));
            }
            lines.iter().for_each(|line| out.extend(["    ", line, "\n"]));
        }
        for l in &n.log {
            let sign = if l.fault { "FAULT " } else { "" };
            let _ = writeln!(out, "  {:>9}  {sign}{}: {}", format_si(rounded(l.at), Unit::Second), l.part, l.text);
        }
        for w in &n.waves {
            if let Some((line, low, high)) = picture::sketch(w, 60) {
                let range = format!("{}..{}", format_si(rounded(low), Unit::Volt), format_si(rounded(high), Unit::Volt));
                let _ = write!(out, "  {}  {line}  {range}  {}", d.nets[w.net].name, wave_file(d, r, node, w));
                // A spike is too short for the sketch.
                let first = |volts| w.points.iter().find(|p| p.1 == volts).map_or(0.0, |p| p.0);
                let at = |volts| format_si(format!("{:.6e}", first(volts)).parse().unwrap_or(0.0), Unit::Second);
                out.push_str(&if low < high { format!("  lowest at {}, highest at {}\n", at(low), at(high)) } else { "\n".into() });
            }
        }
        if let Some(p) = n.waves.iter().find_map(|w| w.pulses.as_ref()) {
            let step = format_si(rounded(p.step), Unit::Second);
            let _ = writeln!(
                out,
                "  too long to keep every edge: between the events of the scenario the tables have one pulse for every {step}, with the lowest, the highest and the mean voltage"
            );
        }
        let mut parts: Vec<PartId> = n.frames.iter().map(|f| f.part).collect();
        parts.dedup();
        for part in parts {
            let all: Vec<&Frame> = n.frames.iter().filter(|f| f.part == part).collect();
            let Some(last) = all.last() else { continue };
            if picture::is_picture(last) {
                let (lit, all_of_it) = picture::lit(last);
                let what = if lit == 0 { "dark".into() } else { format!("{lit} of {all_of_it} pixels lit") };
                let many = match all.len() {
                    _ if !self.frames => String::new(),
                    1 => ", 1 picture".into(),
                    n => format!(", {n} pictures"),
                };
                let _ = writeln!(out, "  {} at {} s  {what}{many}  {}", d.parts[part].path, short(last.at), frame_file(d, r, node, last));
                // Kilobytes that only somebody reads who has asked for them: the file shows the same.
                if self.frames && last.channels == 1 && lit > 0 {
                    let lines = picture::braille(last).unwrap_or_default();
                    out.extend(lines.lines().map(|l| format!("    {l}\n")));
                }
            } else if self.frames {
                let seen = all.iter().filter_map(|f| Some(format!("{} s {}", short(f.at), picture::colour(f)?)));
                let _ = writeln!(out, "  {}  {}", d.parts[part].path, listed(seen, 12));
            }
        }
    }
}

/// The verdict on a run and what it rests on. `more_lines` stand behind the expectations.
pub fn judged(r: &SimReport, more: &Moved, more_lines: &str) -> String {
    let mut out = String::new();
    let verdict = match r.checks.is_empty() {
        _ if !r.passed => "FAILED",
        _ if !more.open.is_empty() => "NOT JUDGED",
        true => "expects nothing",
        false => "passed",
    };
    let _ = writeln!(out, "{:12} {verdict}   {} s simulated, {} times real time", r.scenario, short(r.seconds), pace(r));
    if more.small {
        out += "  every board in its small form\n";
    }
    let width = r.checks.iter().map(|c| c.text.chars().count()).max().unwrap_or(0);
    for c in &r.checks {
        let sign = if c.passed { "ok  " } else { "FAIL" };
        let _ = writeln!(out, "  {sign}  {:width$}  {}", c.text, c.measured);
    }
    out.push_str(more_lines);
    more.open.iter().for_each(|text| out.extend(["  ?     ", text, "  not judged\n"]));
    more.cut.iter().for_each(|(good, text)| out.extend([if *good { "  ok    " } else { "  FAIL  " }, text, "\n"]));
    // Of a whole body those that did something.
    let shown: Vec<&Travel> = more.joints.iter().filter(|j| more.joints.len() <= MANY || j.travelled()).collect();
    shown.iter().for_each(|j| out.extend(["  ", &j.line(), "\n"]));
    if shown.len() < more.joints.len() {
        let _ = writeln!(out, "  the other {} joints moved less than a degree or a millimetre", more.joints.len() - shown.len());
    }
    more.rods.iter().for_each(|r| out.extend(["  ", &r.line(), "\n"]));
    out
}

/// What is known of a run of a machine as soon as it is over. Temperatures and what is seen of a movement are judged once all are.
fn told_at_once(m: &Machine, moving: &Moving, p: &nihilo_native::Played) -> News {
    let mut why = nihilo_lab::missed(&p.report);
    let checks = p.checks.iter().flatten().filter(|c| !c.passed).map(|c| format!("`{}`, seen: {}", c.text, c.measured));
    why.extend(checks);
    let held = p.cut.iter().filter(|x| !x.check.passed);
    why.extend(held.map(|x| format!("{} does not cut {}, seen: {}", m.stops[x.stop].name, m.net_name(x.unit, x.net), x.check.measured)));
    why.extend(nihilo_lab::overdriven(m, moving, &p.motion).into_iter().filter(Diag::is_error).map(|d| d.message));
    let word = match p.report.passed && why.is_empty() {
        false => "failed",
        true if p.checks.iter().any(Option::is_none) => "broke nothing so far, and the rest is judged when all are over,",
        true => "passed",
    };
    let text = nihilo_lab::word(word, p.report.host_seconds, &why);
    if word == "failed" { News::Heard(text) } else { News::Far(text) }
}

/// What a run of a machine has besides the report of its devices.
#[derive(Clone, Default)]
pub struct Moved {
    /// Expectations that nothing judges, as they are written.
    pub open: Vec<String>,
    /// What the nets had that a stop cuts, and whether it may be so.
    pub cut: Vec<(bool, String)>,
    /// The boards were in their small form: what it says of single parts and of moments means nothing.
    pub small: bool,
    joints: Vec<Travel>,
    rods: Vec<Borne>,
}

/// The most that a rod was drawn and pushed, N.
#[derive(Clone, serde::Serialize)]
struct Borne {
    rod: String,
    drawn: f64,
    pushed: f64,
    /// What the source says that it bears.
    force: Option<f64>,
}

impl Borne {
    fn all(m: &Machine, motion: &Motion) -> Vec<Borne> {
        let most = |all: &[f64], sign: f64| all.iter().fold(0.0, |a: f64, v| a.max(sign * v));
        let one = |(r, pulls): (&nihilo_ir::machine::Rod, &Vec<f64>)| Borne {
            rod: r.name.clone(),
            drawn: most(pulls, 1.0),
            pushed: most(pulls, -1.0),
            force: r.force,
        };
        m.rods.iter().zip(&motion.rods).map(one).collect()
    }

    fn line(&self) -> String {
        let newton = |v: f64| format_si(rounded(v), Unit::Newton);
        let bears = self.force.map(|f| format!(", bears {}", newton(f))).unwrap_or_default();
        format!("rod {}  drawn with up to {}, pushed with up to {}{bears}", self.rod, newton(self.drawn), newton(self.pushed))
    }
}

impl Moved {
    pub fn new(open: Vec<String>, joints: Vec<Travel>) -> Moved {
        Moved { open, joints, ..Moved::default() }
    }
}

/// The supply that is the first to have come up after the highest current, and soon: it charged the capacitors there.
fn unsettled<'a>(d: &'a Design, n: &NodeReport) -> Option<&'a str> {
    let late = d.nets.iter().zip(&n.nets).filter(|(net, _)| net.kind == NetKind::Power);
    let soon = |t: &f64| (0.0..10e-3).contains(&(t - n.supply.peak_at)) && *t > n.supply.peak_at;
    let late = late.filter_map(|(net, s)| Some((s.settled_at.filter(soon)?, net.name.as_str())));
    late.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, name)| name)
}

/// How far a joint went, how fast, and what its gear gave at most.
#[derive(Clone, serde::Serialize)]
pub struct Travel {
    joint: String,
    #[serde(skip)]
    slides: bool,
    /// rad or m
    from: f64,
    to: f64,
    /// rad/s or m/s
    speed: f64,
    /// N m or N; `None` without a drive.
    torque: Option<f64>,
}

/// So many joints are told one by one.
const MANY: usize = 12;

impl Travel {
    fn travelled(&self) -> bool {
        self.to - self.from >= if self.slides { 1e-3 } else { 1f64.to_radians() }
    }

    fn line(&self) -> String {
        let (scale, way, push) = match self.slides {
            true => (1e3, "mm", Unit::Newton),
            false => (1f64.to_degrees(), "deg", Unit::NewtonMetre),
        };
        let [from, to, speed] = [self.from, self.to, self.speed].map(|v| short(rounded(v * scale) + 0.0));
        let gave = self.torque.map(|t| format!(", its drive gave up to {}", format_si(rounded(t), push))).unwrap_or_default();
        format!("{}  {from}..{to} {way}, at most {speed} {way}/s{gave}", self.joint)
    }
}

/// Rows of the table of a motion. A joint is seldom looked at more closely.
const MOMENTS: usize = 20_000;

/// The joints that move, each with the index of its link.
fn moving<'a>(m: &'a Machine, bodies: &'a Moving) -> impl Iterator<Item = (&'a nihilo_ir::machine::Joint, usize)> {
    m.joints.iter().zip(bodies.joints.iter().copied()).filter(|(j, _)| j.kind != JointKind::Fixed)
}

pub fn travels(m: &Machine, bodies: &Moving, motion: &Motion) -> Vec<Travel> {
    let most = |all: &[f64]| all.iter().fold(0.0, |a: f64, b| a.max(b.abs()));
    let one = |(j, link): (&nihilo_ir::machine::Joint, usize)| {
        let t = &motion.links[link];
        Travel {
            joint: j.name.clone(),
            slides: j.kind == JointKind::Slide,
            from: t.angle.iter().copied().fold(f64::INFINITY, f64::min),
            to: t.angle.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            speed: most(&t.speed),
            torque: j.drive.as_ref().map(|_| most(&t.torque)),
        }
    };
    moving(m, bodies).map(one).collect()
}

/// What was held or stopped although nothing had moved until then: the scenario passes and has tried nothing.
fn stood(m: &Machine, bodies: &Moving, sc: &MachineScenario, motion: &Motion) -> Diags {
    let still = |link: usize, until: f64| {
        let before = motion.at.iter().zip(&motion.links[link].speed).take_while(|(t, _)| **t <= until);
        before.fold(0.0, |most: f64, (_, v)| most.max(v.abs())) < REST_SPEED
    };
    let driven: Vec<usize> = moving(m, bodies).filter(|(j, _)| j.drive.is_some()).map(|(_, link)| link).collect();
    let stopped = sc.expects.iter().any(|e| matches!(e.check, MachineExpectation::Rest { .. }));
    let mut out = Diags::default();
    for s in &sc.steps {
        let MachineAction::Pinch { joint, thing, hold } = &s.action else { continue };
        let (track, name) = (&motion.links[bodies.joints[*joint]], &m.joints[*joint].name);
        let (touches, side) = m.touches(*joint, thing);
        let when = format_si(rounded(s.at), Unit::Second);
        // Less than a hundredth of the thing is no more than how far a joint at rest gives way.
        let play = (touches - thing.closed).abs() * 0.01;
        if (motion.read_at(&track.angle, s.at) - touches) * side < -play {
            let text = format!("{}: {name} had closed its gap too far at {when} for what is put into it", sc.name);
            let help = "what presses then is not the machine but the thing that is forced in: put it there earlier, or begin with the joint open by `pose`";
            out.push(Diag::error("J042", text).at_opt(sc.origin.as_ref()).help(help));
            continue;
        }
        let until = hold.map_or(f64::INFINITY, |h| s.at + h);
        if !motion.at.iter().zip(&track.pinch).any(|(t, n)| (s.at..=until).contains(t) && *n > 0.0) {
            let text = format!("{}: {name} never came to what has lain in its way from {when} on", sc.name);
            let help = "what the scenario expects of its force holds without having been tried: let the joint close, or wait longer";
            out.push(Diag::warning("J042", text).at_opt(sc.origin.as_ref()).help(help));
        }
    }
    for s in sc.steps.iter().filter(|s| s.at > 0.0) {
        let what = match s.action {
            MachineAction::Block { joint, .. } if still(bodies.joints[joint], s.at) => format!("{} is held", m.joints[joint].name),
            MachineAction::Stop { stop } if stopped && !driven.is_empty() && driven.iter().all(|link| still(*link, s.at)) => {
                format!("{} is pressed", m.stops[stop].name)
            }
            _ => continue,
        };
        let text = format!("{}: {what} at {}, and nothing has moved until then", sc.name, format_si(rounded(s.at), Unit::Second));
        let help = "if it was meant to be moving, the scenario passes without having tried that: `expect speed` before it tells";
        out.push(Diag::note("S032", text).at_opt(sc.origin.as_ref()).help(help));
    }
    out
}

/// What every joint did, as a table.
pub fn motion_table(m: &Machine, bodies: &Moving, motion: &Motion) -> String {
    let mut out = String::from("time");
    for (j, _) in moving(m, bodies) {
        let (way, push) = if j.kind == JointKind::Slide { ("position", "force") } else { ("angle", "torque") };
        let _ = write!(out, ",{0}.{way},{0}.speed,{0}.{push}", j.name);
    }
    let rods = || m.rods.iter().zip(&motion.rods);
    for (r, _) in rods() {
        let _ = write!(out, ",rod {}.force", r.name);
    }
    if !motion.base.is_empty() {
        out += ",base.x,base.y,base.z,base.qw,base.qx,base.qy,base.qz";
    }
    for thing in m.loose_things().iter().take(motion.things.len()) {
        ["x", "y", "z", "qw", "qx", "qy", "qz"].iter().for_each(|what| out += &format!(",{}.{what}", thing.name));
    }
    out.push('\n');
    for i in (0..motion.at.len()).step_by(motion.at.len().div_ceil(MOMENTS).max(1)) {
        let _ = write!(out, "{:.6}", motion.at[i]);
        for (_, link) in moving(m, bodies) {
            let t = &motion.links[link];
            let _ = write!(out, ",{:.6},{:.6},{:.6}", t.angle[i], t.speed[i], t.torque[i]);
        }
        for (_, pulls) in rods() {
            let _ = write!(out, ",{:.6}", pulls[i]);
        }
        let things = motion.things.iter().filter_map(|t| t.get(i));
        for p in motion.base.get(i).into_iter().chain(things) {
            p.at.iter().chain(&p.turn.0).for_each(|x| {
                let _ = write!(out, ",{:.6}", x + 0.0);
            });
        }
        out.push('\n');
    }
    out
}

impl Sim {
    /// All units together, with their cables and what their motors move.
    fn machine(&self, project: &MachineProject, ctx: &mut Context) -> Done {
        if self.wrap.is_some() {
            return Err(Diag::error("T002", "`--wrap` is for a single device: run it in the directory of one").into());
        }
        let (c, mut diags) = checked_machine(project, false, ctx.progress)?;
        diags.0.retain(|x| x.severity > Severity::Note);
        let mut out = crate::Outcome { diags, sources: c.sources.clone(), ..crate::Outcome::default() };
        let Some(m) = c.machine.as_ref().filter(|_| !out.diags.has_errors()) else {
            out.text = "nothing is built from a machine with errors\n".into();
            return Ok(out);
        };
        let there: Vec<&str> = m.scenarios.iter().map(|s| s.name.as_str()).collect();
        if there.is_empty() && self.live.is_none() {
            let help = "write a `scenario`; `nihilo explain language`, Machines, shows how";
            return Err(Diag::error("E040", "the machine has no scenario, so there is nothing to simulate").help(help).into());
        }
        let chosen = if self.scenarios.is_empty() { (0..there.len()).collect() } else { by_name("scenario", &self.scenarios, &there)? };

        if let Some(seconds) = self.live {
            let sc = self.alone(&chosen)?.map(|i| &m.scenarios[i]);
            let stand = match stand(&project.root, &c, m, ctx) {
                Ok(built) => built,
                Err(wrong) => {
                    out.diags.extend(wrong);
                    return Ok(out);
                }
            };
            out.diags.extend(stand.notes.clone());
            let folder = project.root.join("build/live");
            let mut run = || {
                let mut session = live::machine(&stand, sc, self.fidelity())?;
                // Nobody asks for the way of the joints, and it would only grow.
                let mut look = |s: &mut Session| stand.moved(s).map(drop);
                live(&mut session, &stand.whole.design, live::Runs::Machine(&stand, sc), seconds, &folder, &mut look, &mut ctx.watch())
            };
            match run() {
                Ok(lived) => (out.text, out.result) = told(&lived),
                Err(e) => out.diags.push(e),
            }
            return Ok(out);
        }
        let all: Vec<&MachineScenario> = chosen.iter().map(|&i| &m.scenarios[i]).collect();
        // Who asks for the voltage of a net or for finer steps asks for the boards.
        let whole = self.whole || self.exact || self.fine || !self.wave.is_empty() || !self.who.is_empty();
        let small = crate::quick::chosen(m, &all, whole)?;
        let quick: Vec<&MachineScenario> = all.iter().zip(&small).filter(|(_, small)| **small).map(|(sc, _)| *sc).collect();
        let scenarios: Vec<&MachineScenario> = all.iter().zip(&small).filter(|(_, small)| !**small).map(|(sc, _)| *sc).collect();
        let mut quickly = Vec::new();
        if !quick.is_empty() {
            let names: Vec<String> = quick.iter().map(|sc| sc.name.clone()).collect();
            let q = crate::quick::Quick::new(project, &c, m, &names)?;
            for sc in &quick {
                let a = q.play(sc, self.frames, ctx)?;
                out.diags.extend(a.diags);
                out.text += &judged(&a.run, &a.more, &a.text);
                let mut files = vec![(format!("{}/motion.csv", sc.name), a.table.into_bytes())];
                let mut told = json!({
                    "scenario": sc.name, "passed": a.run.passed, "fidelity": a.run.fidelity, "seconds": a.run.seconds, "host_seconds": a.run.host_seconds,
                    "checks": a.run.checks, "nodes": [], "not_judged": a.more.open, "cut": [], "joints": a.more.joints, "quick": a.result,
                    "motion": format!("build/sim/{}/motion.csv", sc.name),
                });
                if let Some(film) = a.film {
                    told["film"] = json!(format!("build/sim/{}/film.html", sc.name));
                    let _ = writeln!(out.text, "build/sim/{}/film.html shows the machine in motion", sc.name);
                    files.push((format!("{}/film.html", sc.name), film.into_bytes()));
                }
                write_runs(&project.root.join("build"), std::slice::from_ref(&a.run), &files)?;
                quickly.push(told);
            }
            out.failed = quickly.iter().any(|r| r["passed"] != true);
            if scenarios.is_empty() {
                out.result = json!({ "runs": quickly });
                return Ok(out);
            }
        }
        let fidelity = self.fidelity();
        let how = How { fidelity: Some(fidelity), loads: false, whole };
        let played = together(&project.root, &c, m, &scenarios, Seen::Named { wave: &self.wave, frames: self.frames }, how, ctx)?;
        let Together { design: d, runs, more, mut tables, films, dressed, diags, .. } = match played {
            Ok(played) => played,
            Err(diags) => {
                out.diags.extend(diags);
                return Ok(out);
            }
        };

        let detailed = runs.len() == 1 || self.frames || !self.wave.is_empty();
        out.diags.extend(diags);
        out.text += &self.text(&d, &runs, &more, detailed);
        let mut told = digest(&d, &runs);
        let mut files = files(&d, &runs);
        tell_mistaken(mistaken(&d, &runs), &mut out.text, &mut told, &mut files);
        for (i, r) in runs.iter().enumerate() {
            told[i]["not_judged"] = json!(more[i].open);
            told[i]["cut"] = more[i].cut.iter().map(|(good, text)| json!({ "passed": good, "text": text })).collect();
            told[i]["joints"] = json!(more[i].joints);
            if !more[i].rods.is_empty() {
                told[i]["rods"] = json!(more[i].rods);
            }
            if more[i].small {
                told[i]["form"] = json!("small");
                for n in told[i]["nodes"].as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
                    ["parts", "nets", "strains"].iter().for_each(|key| drop(n.remove(*key)));
                    n["supply"] = json!({ "avg_amps": n["supply"]["avg_amps"] });
                }
            }
            if !more[i].joints.is_empty() || m.loose.is_some() {
                told[i]["motion"] = json!(format!("build/sim/{}/motion.csv", r.scenario));
                files.push((format!("{}/motion.csv", r.scenario), std::mem::take(&mut tables[i]).into_bytes()));
            }
        }
        if self.frames && !m.links.is_empty() {
            for (i, (r, film)) in runs.iter().zip(films).enumerate() {
                let film = Film { shapes: dressed.shapes.clone(), ..film };
                let played = played_by(m, &d, std::slice::from_ref(r), &more[i..=i], std::slice::from_ref(&film));
                let page = crate::film::page(m, &film, &played, &Diags::default());
                told[i]["film"] = json!(format!("build/sim/{}/film.html", r.scenario));
                let _ = writeln!(out.text, "build/sim/{}/film.html shows the machine in motion", r.scenario);
                files.push((format!("{}/film.html", r.scenario), page.into_bytes()));
            }
            out.text += &dressed.told();
        }
        write_runs(&project.root.join("build"), &runs, &files)?;
        out.images = shown(&files);
        // In the order in which they were asked for.
        let (mut quickly, mut told) = (quickly.into_iter(), told.into_iter());
        let told: Vec<Value> = small.iter().filter_map(|small| if *small { quickly.next() } else { told.next() }).collect();
        out.result = json!({ "runs": told });
        self.tell_who(&d, &runs, &mut out.text, &mut out.result)?;
        Ok(out)
    }
}

/// Gives the links their real shapes and adds the bare boards of the units.
pub fn with_boards(m: &Machine, moving: &Moving, dressed: &Wardrobe, mut film: Film) -> Film {
    dressed.dress(&mut film);
    for (u, (link, at)) in m.units.iter().filter_map(|u| Some((u, u.mount.as_ref()?))) {
        film.links[moving.links[*link]].solids.extend(simply(&m.designs[u.design], &u.name, Pose::from(*at)));
    }
    film
}

/// What is on its board, if it has one: some devices are only what hangs on a cable, such as a camera.
pub fn has_board(d: &Design) -> bool {
    (0..d.parts.len()).any(|p| d.def(p).on_board()) || !(0..d.parts.len()).any(|p| d.def(p).off_board)
}

/// A device on a link as simple solids: the plate of its board, or the bodies of what has none.
pub fn simply(d: &Design, name: &str, at: Pose) -> Vec<Solid> {
    let one = |name: &str, size: (f64, f64, f64), middle: [f64; 3]| {
        let half = [size.0, size.1, size.2].map(|x| x * 0.5e-3);
        Solid {
            name: name.into(),
            pose: at.carry(Pose::NONE.moved(middle.map(|x| x * 1e-3))),
            shape: Shape::Box { half },
            hard: false,
            colour: None,
        }
    };
    if has_board(d) {
        let b = &d.board;
        return vec![one(name, (b.width_mm, b.height_mm, b.thickness_mm), [0.0, 0.0, 0.5 * b.thickness_mm])];
    }
    let bodies = (0..d.parts.len()).filter(|p| d.def(*p).off_board).map(|p| &d.def(p).body);
    bodies
        .filter(|b| b.size_mm.0 * b.size_mm.1 * b.size_mm.2 > 0.0)
        .map(|b| {
            let (x, y, z) = b.offset_mm;
            one(name, b.size_mm, [x, y, z + 0.5 * b.size_mm.2])
        })
        .collect()
}

/// What a scenario cuts until some moment: `cable lead at 100ms`, `the wire of lead from hub/out.P2 to tip/plug.P2 at 100ms`.
fn cuts(m: &Machine, sc: &MachineScenario, until: f64) -> Vec<String> {
    let one = |s: &MachineStep| {
        let MachineAction::Cut { cable, wire, .. } = &s.action else { return None };
        let c = &m.cables[*cable];
        let contact = |e: &CableEnd, at: PinRef| {
            let d = m.design(e.unit);
            format!("{}.{}", m.part_name(e.unit, at.part), d.def(at.part).pins[at.pin].name)
        };
        let what = match wire {
            None => format!("cable {}", c.name),
            Some(w) => {
                let w = &c.wires[*w];
                format!("the wire of {} from {} to {}", c.name, contact(&c.from, w.from), contact(&c.to, w.to))
            }
        };
        Some(format!("{what} at {}", format_si(rounded(s.at), Unit::Second)))
    };
    sc.steps.iter().filter(|s| s.at <= until).filter_map(one).collect()
}

/// What scenarios of a machine showed.
pub struct Together {
    /// All units as one device, with the places of the source as they are seen from the machine.
    pub design: Design,
    pub runs: Vec<SimReport>,
    /// For each run.
    pub more: Vec<Moved>,
    tables: Vec<String>,
    /// Without the shapes, which are the same for all.
    pub films: Vec<Film>,
    /// As it stands before anything happens.
    pub still: Film,
    pub dressed: Wardrobe,
    pub diags: Diags,
}

/// How scenarios of a machine are played.
#[derive(Clone, Copy)]
pub struct How {
    /// Without one it is that of the final word.
    pub fidelity: Option<Fidelity>,
    /// Whether it is told what that does to the boards.
    pub loads: bool,
    /// Every board in full, however long that takes; else the boards of a [`large`](between::large) scenario are in their small form.
    pub whole: bool,
}

/// Of a unit, what the source of its device says is told from the directory of the machine.
fn from_here(c: &CompiledMachine, m: &Machine, unit: &str, span: &mut Option<Span>) {
    if let (Some(u), Some(s)) = (m.units.iter().find(|u| u.name == unit), span) {
        let used = &c.devices[u.design];
        if used.owns(&s.file) || used.project.root.join(&s.file).is_file() {
            s.file = format!("{}/{}", used.place, s.file);
        }
    }
}

/// The same for a finding about parts or pins of the whole.
pub fn told_from_here(c: &CompiledMachine, m: &Machine, whole: &Design, x: &mut Diag) {
    // Only parts have their place in the source of a device; joints, stops and scenarios have it in that of the machine.
    let of_a_part = x
        .subject
        .first()
        .is_some_and(|s| whole.parts.iter().any(|p| s.strip_prefix(&p.path).is_some_and(|r| r.is_empty() || r.starts_with('.'))));
    if let Some((unit, _)) = x.subject.first().filter(|_| of_a_part).and_then(|s| s.rsplit_once('/')) {
        let unit = unit.to_string();
        from_here(c, m, &unit, &mut x.span);
    }
}

/// The simulator of a machine, or what is wrong with its firmware.
pub fn stand(root: &Path, c: &CompiledMachine, m: &Machine, ctx: &mut Context) -> Result<Stand, Diags> {
    let projects: Vec<&Project> = c.devices.iter().map(|u| &u.project).collect();
    building("building the simulator", &mut ctx.watch(), || Stand::build(m, root, &projects)).map_err(|mut wrong| {
        for d in &mut wrong.0 {
            let unit = d.subject.first().cloned().unwrap_or_default();
            from_here(c, m, &unit, &mut d.span);
        }
        wrong
    })
}

/// What is recorded beside the reports.
#[derive(Clone, Copy)]
pub enum Seen<'a> {
    /// These nets, and what the displays show.
    Named { wave: &'a [String], frames: bool },
    /// What a page tells of a run.
    Told,
}

/// What is recorded in the runs of a machine.
fn recorded(stand: &Stand, scenarios: &[&MachineScenario], seen: Seen) -> Result<RunOptions, Diags> {
    let d = &stand.whole.design;
    let nets: Vec<&str> = d.nets.iter().map(|n| n.name.as_str()).collect();
    let called = |name: &String| d.net_called(name).map_or(name.clone(), |n| d.nets[n].name.clone());
    Ok(match seen {
        Seen::Named { wave, frames } => {
            let waves = by_name("net", &wave.iter().map(called).collect::<Vec<_>>(), &nets)?;
            RunOptions { waves, frames_every: frames.then_some(LOOK_EVERY), ..RunOptions::default() }
        }
        Seen::Told => crate::view::recorded(d, &scenarios.iter().filter_map(|sc| stand.whole.scenario(sc).ok()).collect::<Vec<_>>()),
    })
}

/// Plays these of the scenarios, all at once.
#[expect(clippy::too_many_arguments)]
fn side(
    root: &Path,
    stand: &Stand,
    m: &Machine,
    scenarios: &[&MachineScenario],
    which: &[usize],
    fidelity: Fidelity,
    options: &RunOptions,
    ctx: &mut Context,
) -> Result<Vec<Result<nihilo_native::Played, Diag>>, Diags> {
    let long: Vec<_> = which.iter().map(|i| (scenarios[*i].name.as_str(), scenarios[*i].duration)).collect();
    let verdict = |p: &nihilo_native::Played| told_at_once(m, &stand.moving, p);
    let run = |i: usize, at: At| stand.play_while(&mut stand.start(fidelity)?, scenarios[which[i]], options, at);
    let _order = Order::of(&root.join("build"), &["scenarios", &stand.whole.design.name]);
    let all = side_by_side(&long, run, verdict, &mut ctx.watch())?;
    all.iter().zip(&long).filter_map(|(r, (name, _))| Some((name, r.as_ref().ok()?))).for_each(|(name, p)| {
        order::judged(name, !p.report.passed, 0.0);
    });
    Ok(all)
}

/// Plays scenarios of a machine side by side. The inner `Err` is what is wrong with its firmware.
pub fn together(
    root: &Path,
    c: &CompiledMachine,
    m: &Machine,
    scenarios: &[&MachineScenario],
    seen: Seen,
    how: How,
    ctx: &mut Context,
) -> Result<Result<Together, Diags>, Diags> {
    let (mut small, mut diags) = if how.whole { (vec![false; scenarios.len()], Diags::default()) } else { between::chosen(m, scenarios) };
    let named = |which: &[bool]| scenarios.iter().zip(which).filter(|(_, w)| **w).map(|(sc, _)| sc.name.as_str()).collect::<Vec<_>>();
    let mut between = None;
    if small.contains(&true) {
        match Between::new(root, c, m, ctx)? {
            Ok(b) => between = Some(b),
            Err(why) => {
                let said = between::in_full(&named(&small), &why);
                ctx.watch().say(&said.message);
                diags.push(said);
                small.fill(false);
            }
        }
    }
    // First those that are soon over. What leaves the range of a board is played in full like the others.
    let mut played: Vec<Option<Result<nihilo_native::Played, Diag>>> = scenarios.iter().map(|_| None).collect();
    if let Some(b) = &mut between {
        let options = recorded(&b.stand, scenarios, seen)?;
        let which: Vec<usize> = (0..scenarios.len()).filter(|i| small[*i]).collect();
        let runs = side(root, &b.stand, m, scenarios, &which, Fidelity::Fast, &options, ctx)?;
        let whole: Vec<_> = which.iter().zip(&runs).filter_map(|(i, p)| Some((*i, &p.as_ref().ok()?.report))).collect();
        let void = b.void(&whole.iter().map(|(i, r)| (scenarios[*i], *r)).collect::<Vec<_>>(), ctx)?;
        for ((i, _), why) in whole.iter().zip(void) {
            if let Some(why) = why {
                let said = between::left(&scenarios[*i].name, &why);
                ctx.watch().say(&said.message);
                diags.push(said);
                small[*i] = false;
            }
        }
        for (i, p) in which.into_iter().zip(runs).filter(|(i, _)| small[*i]) {
            played[i] = Some(p);
        }
        if small.contains(&true) {
            diags.push(b.told(m, &named(&small)));
        }
    }
    let full = if small.contains(&false) || small.is_empty() {
        match stand(root, c, m, ctx) {
            Ok(stand) => Some(stand),
            Err(wrong) => return Ok(Err(wrong)),
        }
    } else {
        None
    };
    if let Some(stand) = &full {
        let fidelity = how.fidelity.unwrap_or_else(|| nihilo_native::final_word(&stand.whole.design));
        let which: Vec<usize> = (0..scenarios.len()).filter(|i| !small[*i]).collect();
        for (i, p) in which.iter().zip(side(root, stand, m, scenarios, &which, fidelity, &recorded(stand, scenarios, seen)?, ctx)?) {
            played[*i] = Some(p);
        }
    }
    let Some(stand) = full.as_ref().or(between.as_ref().map(|b| &b.stand)) else { unreachable!("one of them plays") };
    diags.extend(stand.notes.clone());
    let mut d = stand.whole.design.clone();
    for p in &mut d.parts {
        let unit = p.path.rsplit_once('/').map_or(String::new(), |(unit, _)| unit.into());
        from_here(c, m, &unit, &mut p.origin);
    }
    let (mut runs, mut more, mut tables, mut films) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let hits = Hits::new(m, &stand.moving, c.bodies.as_ref());
    diags.extend(hits.notes.clone());
    let dressed = Wardrobe::new(m, &stand.moving, c.bodies.as_ref());
    let mut boards = Boards::new(c, m, &stand.whole);
    for ((sc, p), small) in scenarios.iter().zip(played.into_iter().flatten()).zip(&small) {
        let mut p = match p {
            Ok(p) => p,
            Err(e) => {
                diags.push(Diag { message: format!("scenario `{}`: {}", sc.name, e.message), ..e });
                continue;
            }
        };
        d.scenarios.push(stand.whole.scenario(sc)?);
        let mut open = Vec::new();
        for (i, why) in boards.judge(sc, &mut p, &mut ctx.watch()) {
            let e = &sc.expects[i];
            let text = format!("{}: nothing judges `{}`: {why}", sc.name, e.text);
            let help = "only parts on a board that can be laid out, and those whose model tells it, have a temperature";
            diags.push(Diag::warning("S007", text).at_opt(e.origin.as_ref()).help(help));
            open.push(e.text.clone());
        }
        for (i, said) in sees::judge(m, &stand.moving, &hits, sc, &p.motion) {
            let e = &sc.expects[i];
            match said {
                Ok(check) => p.checks[i] = Some(check),
                Err(why) => {
                    let text = format!("{}: nothing judges `{}`: {why}", sc.name, e.text);
                    diags.push(Diag::warning("S007", text).at_opt(e.origin.as_ref()));
                    open.push(e.text.clone());
                }
            }
        }
        let mut cut = Vec::new();
        for x in &p.cut {
            let (stop, net) = (&m.stops[x.stop], m.net_name(x.unit, x.net));
            let (pressed, within) = (format_si(rounded(x.at), Unit::Second), format_si(stop.within, Unit::Second));
            cut.push((x.check.passed, format!("{} at {pressed} cuts {net} within {within}  {}", stop.name, x.check.measured)));
            if !x.check.passed {
                let range =
                    stop.cuts.iter().find(|c| (c.unit, c.net) == (x.unit, x.net)).map_or_else(String::new, |c| c.range.show(Unit::Volt));
                let text = format!(
                    "{}: {} is pressed at {pressed}, and from {within} later on {net} has {} where `cuts` allows {range}",
                    sc.name, stop.name, x.check.measured
                );
                let help = "do not trust a J021 of `nihilo check` here. It does not look at capacitors, which may hold the net: see how it \
                            falls with `--wave`, and give it a resistor or the stop more time";
                diags.push(Diag::error("J023", text).at_opt(stop.origin.as_ref()).about(net).help(help));
            }
        }
        let beyond = nihilo_lab::overdriven(m, &stand.moving, &p.motion);
        let bears = !beyond.iter().any(Diag::is_error);
        diags.extend(Diags(beyond.into_iter().map(|d| Diag { message: format!("{}: {}", sc.name, d.message), ..d }).collect()));
        if p.motion.unsolved > 0 {
            let text = format!("{}: in {} steps the motion was not solved to the end", sc.name, p.motion.unsolved);
            let help = "look at build/sim before you believe it: joints far beyond their range, or links almost without mass";
            diags.push(Diag::warning("S008", text).at_opt(sc.origin.as_ref()).help(help));
        }
        diags.extend(stood(m, &stand.moving, sc, &p.motion));
        diags.extend(hits.judge(sc, &p.motion));
        let checks: Vec<CheckResult> = p.checks.into_iter().flatten().collect();
        let mut r = SimReport {
            passed: p.report.passed && bears && checks.iter().all(|c| c.passed) && p.cut.iter().all(|x| x.check.passed),
            checks,
            ..p.report
        };
        r.nodes.iter_mut().for_each(|n| only_changes(&mut n.frames));
        let since = |c: &CheckResult| {
            sc.expects.iter().filter(|e| e.text == c.text).find_map(|e| match e.check {
                MachineExpectation::MotionBy { from, .. } => Some(from),
                _ => None,
            })
        };
        diags.0.extend(r.checks.iter().filter_map(|c| from_the_start(&r, c, since(c)?)));
        runs.push(r);
        more.push(Moved { open, cut, small: *small, joints: travels(m, &stand.moving, &p.motion), rods: Borne::all(m, &p.motion) });
        tables.push(motion_table(m, &stand.moving, &p.motion));
        films.push(with_boards(m, &stand.moving, &dressed, stand.film(&p.motion)));
    }

    for (id, unit) in m.units.iter().enumerate() {
        name_places(&c.devices[unit.design].project, &m.device(id), &format!("{}/", unit.name), &mut runs);
    }
    // Of a small form nothing but its promises may be asked.
    let of = |which: bool| {
        runs.iter().zip(&more).filter(|(_, more): &(_, &Moved)| more.small == which).map(|(r, _)| r.clone()).collect::<Vec<_>>()
    };
    let (boards_in_full, boards_small) = (of(false), of(true));
    let mut found = findings(&d, &boards_in_full);
    found.extend(broken_promises(&d, &boards_small));
    for x in found.0.iter_mut().filter(|x| x.code == "S001") {
        let sc = scenarios.iter().find(|sc| x.data["scenario"] == sc.name.as_str());
        let cuts = sc.map(|sc| cuts(m, sc, x.data["at"].as_f64().unwrap_or(sc.duration))).unwrap_or_default();
        if !cuts.is_empty() {
            let help = x.help.take().map(|h| format!("; {h}")).unwrap_or_default();
            x.help = Some(format!("before that the scenario cut {}{help}", cuts.join(" and ")));
        }
    }
    diags.extend(found);
    diags.extend(stand.whole.apart(&boards_in_full));
    if how.loads {
        diags.extend(boards.findings(&boards_in_full, &mut ctx.watch()));
    }
    let bodies = &stand.moving.bodies;
    let still = with_boards(m, &stand.moving, &dressed, Film::new(bodies, 1.0, &[bodies.poses(&bodies.at_start())]));
    Ok(Ok(Together { design: d, runs, more, tables, films, still, dressed, diags }))
}

/// Replaces what earlier runs of these scenarios left.
fn write_runs(build: &Path, runs: &[SimReport], files: &[(String, Vec<u8>)]) -> Result<(), Diags> {
    for r in runs {
        let own = |(name, bytes): &(String, Vec<u8>)| Some((name.strip_prefix(&format!("{}/", r.scenario))?.to_string(), bytes.clone()));
        write_all(build, &format!("sim/{}", r.scenario), &files.iter().filter_map(own).collect::<Vec<_>>())?;
    }
    Ok(())
}

/// How much faster than the clock on the wall it went.
/// Where the time goes, for a run that somebody has waited for.
fn patience(d: &Design, r: &SimReport) -> Option<String> {
    let most = r.nodes.iter().filter_map(|n| n.laborious.as_ref()).max_by(|a, b| a.pace.total_cmp(&b.pace))?;
    if r.host_seconds < LONG {
        return None;
    }
    let who: Vec<_> = most.bridges.iter().map(|&p| format!("`{}`", d.parts[p].path)).collect();
    let who = if who.is_empty() { String::new() } else { format!(" with {}", who.join(" and ")) };
    let help = if r.fidelity == Fidelity::Exact && !most.bridges.is_empty() { "; `--fine` takes the mean of its pulses" } else { "" };
    Some(format!(
        "  slow      {:.0} % of the work on circuits is that around {}{who}: about {:.1} s of a processor for a second{help}\n",
        100.0 * most.share,
        d.nets[most.net].name,
        most.pace
    ))
}

fn pace(r: &SimReport) -> String {
    let speed = r.seconds / r.host_seconds.max(1e-9);
    if speed < 9.95 { format!("{speed:.1}") } else { format!("{speed:.0}") }
}

/// The first and the last lines of a terminal, and how many are missing between them.
fn ends(text: &str) -> (Vec<String>, usize) {
    let mut lines: Vec<&str> = text.lines().collect();
    let more = lines.len().saturating_sub(2 * LINES);
    if more > 0 {
        lines.drain(LINES..LINES + more);
    }
    (lines.into_iter().map(shortened).collect(), more)
}
fn shortened(line: &str) -> String {
    match line.char_indices().nth(CHARS) {
        Some((end, _)) => format!("{} .. {} more characters", &line[..end], line[end..].chars().count()),
        None => line.into(),
    }
}
/// What a terminal received, for a program: as it was, unless that is more than anybody reads.
fn excerpt(text: &str, file: &str) -> String {
    let (mut lines, more) = ends(text);
    if more == 0 && text.lines().eq(lines.iter().map(String::as_str)) {
        return text.into();
    }
    if more > 0 {
        lines.insert(LINES, format!(".. {more} more lines in {file}"));
    }
    lines.join("\n")
}

/// The first few, and how many more there are.
fn listed(items: impl Iterator<Item = String>, most: usize) -> String {
    let mut all: Vec<String> = items.collect();
    let more = all.len().saturating_sub(most);
    all.truncate(most);
    if more > 0 {
        all.push(format!("and {more} more"));
    }
    all.join(", ")
}

/// Frames of each display without those that look like the one before.
fn only_changes(frames: &mut Vec<Frame>) {
    frames.sort_by(|a, b| a.part.cmp(&b.part).then(a.at.total_cmp(&b.at)));
    frames.dedup_by(|b, a| a.part == b.part && a.pixels == b.pixels && (a.width, a.height) == (b.width, b.height));
}

pub fn short(seconds: f64) -> String {
    let text = format!("{seconds:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_string()
}

/// Four digits are enough to read.
fn rounded(v: f64) -> f64 {
    format!("{v:.3e}").parse().unwrap_or(v)
}

fn folder(r: &SimReport, node: usize) -> String {
    if r.nodes.len() > 1 { format!("{}/{node}", r.scenario) } else { r.scenario.clone() }
}
fn wave_file(d: &Design, r: &SimReport, node: usize, w: &Wave) -> String {
    format!("build/sim/{}/{}.csv", folder(r, node), d.nets[w.net].name)
}
fn frame_file(d: &Design, r: &SimReport, node: usize, f: &Frame) -> String {
    format!("build/sim/{}/{}-{:.1}s.png", folder(r, node), d.parts[f.part].path, f.at)
}

fn console_file(r: &SimReport, node: usize, part: &str) -> String {
    format!("build/sim/{}/{part}.txt", folder(r, node))
}

/// Shares of a current that are smaller than this part of the largest are told by their number only.
const SMALL_SHARE: f64 = 1e-4;

/// The answer to `--who` as a table: over the scenario, and at its end.
fn takers(d: &Design, r: &SimReport, node: usize, n: &NodeReport, net: NetId, who: &Who) -> String {
    let amps = |a: f64| format_si(rounded(a), Unit::Ampere);
    let name = &d.nets[net].name;
    let on = if r.nodes.len() > 1 { format!(" of node {node}") } else { String::new() };
    let end = n.end.as_ref().map(|e| format!(", and in its last {}", format_si(rounded(e.seconds), Unit::Second)));
    let mut out = format!("{name}{on} in {}: on average{}\n", r.scenario, end.unwrap_or_default());
    let size = |s: &Share| s.amps.abs().max(s.at_end.unwrap_or(0.0).abs());
    let most = who.shares.iter().map(size).fold(0.0, f64::max);
    let (told, small): (Vec<&Share>, Vec<&Share>) = who.shares.iter().partition(|s| size(s) > SMALL_SHARE * most);
    let width = told.iter().map(|s| d.parts[s.part].path.chars().count()).max().unwrap_or(0);
    for s in &told {
        let way = match s.way {
            Way::Takes => "takes",
            Way::Gives => "gives",
            Way::Either => "bears",
        };
        let to = s.to.filter(|_| s.way == Way::Takes).map_or(String::new(), |n| format!("  to {}", d.nets[n].name));
        let at_end = s.at_end.map_or(String::new(), amps);
        let line = format!("  {way}  {:width$}  {:>9}  {at_end:>9}{to}", d.parts[s.part].path, amps(s.amps));
        out.extend([line.trim_end(), "\n"]);
    }
    if told.is_empty() {
        out.push_str("  no part of this net has a current that is counted\n");
    }
    if !small.is_empty() {
        let _ = writeln!(out, "  {} more with less than {}", small.len(), amps(SMALL_SHARE * most));
    }
    if let Some((whole, end)) = who.rest {
        let end = end.map_or(String::new(), |e| format!(", {} in the end", amps(e)));
        let _ = writeln!(out, "  not told apart: {}{end}: pins of signals, capacitors, inner branches of parts", amps(whole));
    }
    if !who.uncounted.is_empty() {
        let names: Vec<&str> = who.uncounted.iter().map(|p| d.parts[*p].path.as_str()).collect();
        let _ = writeln!(out, "  gives, but how much is not counted: {}", names.join(", "));
    }
    out
}

/// What terminals received, waves as tables, frames as pictures, by path below `build/sim`.
fn files(d: &Design, runs: &[SimReport]) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut put = |path: String, bytes: Vec<u8>| out.push((path.trim_start_matches("build/sim/").to_string(), bytes));
    for r in runs {
        for (i, n) in r.nodes.iter().enumerate() {
            for (part, text) in &n.consoles {
                put(console_file(r, i, part), text.clone().into_bytes());
            }
            for w in &n.waves {
                let mut table = String::from("seconds,volts\n");
                for (t, v) in &w.points {
                    let _ = writeln!(table, "{t:.9},{v:.5}");
                }
                put(wave_file(d, r, i, w), table.into_bytes());
            }
            for f in n.frames.iter().filter(|f| picture::is_picture(f)) {
                if let Some(png) = picture::png(f, 4) {
                    put(frame_file(d, r, i, f), png);
                }
            }
        }
    }
    out
}

/// A promise of a picture that was broken.
struct Mistaken {
    /// The number of its run.
    run: usize,
    text: String,
    /// What the display showed, and where that differs if it has the size of the picture. By path.
    files: Vec<(String, Vec<u8>)>,
}

fn mistaken(d: &Design, runs: &[SimReport]) -> Vec<Mistaken> {
    let mut all = Vec::new();
    for (run, r) in runs.iter().enumerate() {
        let expects: Vec<&Expect> = d.stories().filter(|s| s.name == r.scenario).flat_map(|s| &s.expects).collect();
        for (i, c) in r.checks.iter().enumerate().filter(|(_, c)| !c.passed) {
            let promised = expects.iter().find(|e| e.text == c.text && e.origin == c.span).map(|e| &e.check);
            let Some(Expectation::Shows { part, picture, .. } | Expectation::ShowsThroughout { part, picture, .. }) = promised else {
                continue;
            };
            let until = c.at.map_or(f64::INFINITY, |at| at + 1e-9);
            let mut frames = r.nodes.get(c.node).into_iter().flat_map(|n| &n.frames);
            let Some(seen) = frames.rfind(|f| f.part == *part && f.at <= until) else { continue };
            let name = |what: &str| format!("build/sim/{}/{}-{}-{what}.png", folder(r, c.node), d.parts[*part].path, i + 1);
            // The first has the size of a file to compare with, so that it can become one.
            let pictures = [(name("seen"), Some(seen.clone()), 1), (name("differs"), picture::difference(picture, seen), 4)];
            let files = pictures.into_iter().filter_map(|(name, f, scale)| Some((name, picture::png(&f?, scale)?))).collect();
            all.push(Mistaken { run, text: c.text.clone(), files });
        }
    }
    all
}

fn tell_mistaken(all: Vec<Mistaken>, text: &mut String, told: &mut [Value], files: &mut Vec<(String, Vec<u8>)>) {
    for m in all {
        let names: Vec<&String> = m.files.iter().map(|f| &f.0).collect();
        let _ = match names[..] {
            [seen, differs] => {
                writeln!(text, "`{}`: {seen} is what it showed, and in {differs} what is missing is red and what is too much blue", m.text)
            }
            _ => names.iter().try_for_each(|seen| writeln!(text, "`{}`: {seen} is what it showed", m.text)),
        };
        if !told[m.run]["mistaken"].is_array() {
            told[m.run]["mistaken"] = json!([]);
        }
        let said = json!({ "text": m.text, "files": names });
        told[m.run]["mistaken"].as_array_mut().into_iter().for_each(|all| all.push(said.clone()));
        files.extend(m.files.into_iter().map(|(name, bytes)| (name.trim_start_matches("build/sim/").to_string(), bytes)));
    }
}

/// A few pictures from the whole run, the last one among them.
fn shown(files: &[(String, Vec<u8>)]) -> Vec<(String, Vec<u8>)> {
    let all: Vec<_> = files.iter().filter(|(name, _)| name.ends_with(".png")).collect();
    let n = all.len().min(SHOWN);
    (1..=n).map(|i| all[i * all.len() / n - 1].clone()).collect()
}

/// The reports with names in place of numbers.
pub fn digest(d: &Design, runs: &[SimReport]) -> Vec<Value> {
    let node = |r: &SimReport, i: usize, n: &NodeReport| {
        let parts: serde_json::Map<String, Value> = d.parts.iter().zip(&n.parts).map(|(p, s)| (p.path.clone(), json!(s))).collect();
        let nets: serde_json::Map<String, Value> = d.nets.iter().zip(&n.nets).map(|(x, s)| (x.name.clone(), json!(s))).collect();
        let waves: Vec<Value> = n.waves.iter().map(|w| json!({ "net": d.nets[w.net].name, "file": wave_file(d, r, i, w) })).collect();
        let consoles: BTreeMap<&String, String> =
            n.consoles.iter().map(|(part, text)| (part, excerpt(text, &console_file(r, i, part)))).collect();
        let files: BTreeMap<&String, String> = n.consoles.keys().map(|part| (part, console_file(r, i, part))).collect();
        let frame = |f: &Frame| match picture::is_picture(f) {
            true => json!({ "part": d.parts[f.part].path, "at": f.at, "file": frame_file(d, r, i, f) }),
            false => json!({ "part": d.parts[f.part].path, "at": f.at, "colour": picture::colour(f) }),
        };
        let battery = |b: &BatteryUse| json!({ "part": d.parts[b.part].path, "used": b, "lasts_seconds": b.lasts() });
        let batteries: Vec<Value> = n.batteries.iter().map(battery).collect();
        // One that is open or shut bears what each of its limits says for itself.
        let partly = n.strains.iter().filter(|s| s.volts > 1.0 && s.joules / s.seconds > 1.0);
        let strain = |s: &Strain| {
            json!({ "part": d.parts[s.part].path, "seconds": s.seconds, "joules": s.joules, "volts": s.volts,
                    "amps": s.joules / s.seconds / s.volts, "at": s.from })
        };
        let strains: Vec<Value> = partly.map(strain).collect();
        json!({
            "consoles": consoles, "console_files": files, "strains": strains, "log": n.log, "supply": n.supply, "batteries": batteries, "firmware": n.firmware,
            "parts": parts, "nets": nets, "waves": waves, "frames": n.frames.iter().map(frame).collect::<Vec<_>>(),
        })
    };
    let run = |r: &SimReport| {
        json!({
            "scenario": r.scenario, "passed": r.passed, "fidelity": r.fidelity, "seconds": r.seconds,
            "host_seconds": r.host_seconds, "checks": r.checks,
            "nodes": r.nodes.iter().enumerate().map(|(i, n)| node(r, i, n)).collect::<Vec<_>>(),
        })
    };
    runs.iter().map(run).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    /// What a run looks like to a person and to a program.
    #[test]
    fn report_of_a_run() {
        let c = compile(&Project::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel").as_ref()).unwrap());
        let d = c.design.unwrap();
        let (oled, dled, rail) = (d.part_by_path("oled").unwrap(), d.part_by_path("dled").unwrap(), d.net_by_name("V3V3").unwrap());
        let picture = |at, first: u8| {
            let mut pixels = vec![0; 128 * 64];
            pixels[0] = first;
            Frame { part: oled, at, width: 128, height: 64, channels: 1, pixels: base64::encode(&pixels) }
        };
        let light = |at, g| Frame { part: dled, at, width: 1, height: 1, channels: 3, pixels: base64::encode(&[0, g, 0]) };
        let mut frames = vec![picture(0.1, 0), light(0.1, 0), picture(0.2, 0), light(0.2, 0), picture(0.3, 255), light(0.3, 200)];
        only_changes(&mut frames);
        assert_eq!(frames.iter().map(|f| (f.part, f.at)).collect::<Vec<_>>(), {
            let mut all = vec![(oled, 0.1), (oled, 0.3), (dled, 0.1), (dled, 0.3)];
            all.sort_by_key(|(part, _)| *part);
            all
        });
        let mut nets = vec![NetStress::default(); d.nets.len()];
        nets[rail].settled_at = Some(0.157);
        let node = NodeReport {
            nets,
            consoles: [("term".to_string(), "sentinel\nT=23.0\n".to_string())].into(),
            supply: SupplyUse { avg_amps: 0.0123456, peak_amps: 0.05, peak_at: 0.155, joules: 0.1, ..SupplyUse::default() },
            waves: vec![Wave::new(rail, vec![(0.0, 0.0), (0.1, 3.3), (1.0, 3.3)])],
            // One that conducts partly, and one that is open.
            strains: [(0.02, 12.0), (0.01, 0.1)]
                .map(|(joules, volts)| Strain { part: 0, element: 0, seconds: 1e-3, joules, volts, from: 0.2 })
                .into(),
            frames,
            ..NodeReport::default()
        };
        let check = CheckResult { text: "lit oled 200..".into(), node: 0, passed: false, measured: "1".into(), at: None, span: None };
        let run = SimReport {
            scenario: "boot".into(),
            fidelity: Fidelity::Fast,
            passed: false,
            seconds: 2.5,
            host_seconds: 0.025,
            checks: vec![check],
            nodes: vec![node],
        };
        let runs = [run];
        let mute = SimReport { scenario: "mute".into(), passed: true, checks: Vec::new(), nodes: Vec::new(), ..runs[0].clone() };

        let sim = Sim {
            whole: false,
            scenarios: Vec::new(),
            wave: Vec::new(),
            who: Vec::new(),
            frames: true,
            exact: false,
            fine: false,
            wrap: None,
            live: None,
        };
        // Nobody should take it for a proof.
        assert!(sim.text(&d, &[mute], &[], false).starts_with("mute         expects nothing   2.5 s simulated"));
        // Only somebody who has waited is told what for.
        let mut slow = SimReport { host_seconds: 90.0, fidelity: Fidelity::Exact, ..runs[0].clone() };
        slow.nodes[0].laborious = Some(Laborious { net: rail, bridges: vec![0], share: 0.973, pace: 35.2 });
        let waited = sim.text(&d, std::slice::from_ref(&slow), &[], false);
        let line = format!(
            "  slow      97 % of the work on circuits is that around {} with `{}`: about 35.2 s of a processor for a second; `--fine` takes the mean of its pulses\n",
            d.nets[rail].name, d.parts[0].path
        );
        assert!(waited.contains(&line), "{waited}");
        slow.host_seconds = 0.1;
        assert!(!sim.text(&d, &[slow], &[], false).contains("slow"));
        let text = sim.text(&d, &runs, &[], true);
        for line in [
            "boot         FAILED   2.5 s simulated, 100 times real time",
            "  FAIL  lit oled 200..  1",
            "  supply    12.35mA on average, 50mA at most, at 155ms, before V3V3 has come up",
            "    | T=23.0",
            "  0V..3.3V  build/sim/boot/V3V3.csv  lowest at 0s, highest at 100ms",
            "  oled at 0.3 s  1 of 8192 pixels lit, 2 pictures  build/sim/boot/oled-0.3s.png",
            "    ⠁⠀",
            "  dled  0.1 s #000000, 0.3 s #00c800",
        ] {
            assert!(text.contains(line), "{line}\n{text}");
        }
        // Who has not asked for pictures reads where they are, and not the picture in letters.
        let asked = Sim { frames: false, ..sim.clone() }.text(&d, &runs, &[], true);
        assert!(
            asked.contains("  oled at 0.3 s  1 of 8192 pixels lit  build/sim/boot/oled-0.3s.png\n") && !asked.contains('\u{2801}'),
            "{asked}"
        );
        // A rail that is switched on much later has nothing to do with it.
        let mut later = runs[0].clone();
        later.nodes[0].nets[rail].settled_at = Some(0.4);
        assert!(sim.text(&d, &[later], &[], true).contains("50mA at most, at 155ms\n"));
        let files = files(&d, &runs);
        assert_eq!(
            files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(),
            ["boot/term.txt", "boot/V3V3.csv", "boot/oled-0.1s.png", "boot/oled-0.3s.png"]
        );
        assert_eq!(files[0].1, b"sentinel\nT=23.0\n");
        assert_eq!(shown(&files).len(), 2);
        // Nobody reads a flood.
        let mut runs = runs;
        let flood: String = (0..100_000).map(|i| format!("line {i}\n")).chain(["x".repeat(100_000)]).collect();
        runs[0].nodes[0].consoles.insert("term".into(), flood);
        let text = sim.text(&d, &runs, &[], true);
        let term = &text[text.find("term received").unwrap()..];
        let (first, last) =
            (format!("    | line {}\n      .. 99921 more lines in build/sim/boot/term.txt\n", LINES - 1), "x .. 99800 more characters\n");
        assert!(term.contains(&first) && term.contains("    | line 99961\n") && term.contains(last), "{term}");
        assert!(text.len() < 10_000);
        let digest = digest(&d, &runs);
        let node = &digest[0]["nodes"][0];
        let term = node["consoles"]["term"].as_str().unwrap();
        assert!(term.contains(&format!("line {}\n.. 99921 more lines in build/sim/boot/term.txt\nline 99961\n", LINES - 1)), "{term}");
        assert!(term.ends_with(&last[..last.len() - 1]) && term.len() < 2000);
        assert_eq!(node["console_files"]["term"], "build/sim/boot/term.txt");
        assert_eq!(excerpt("a\r\n\tb", "x"), "a\r\n\tb");
        assert_eq!(digest[0]["nodes"][0]["frames"].as_array().unwrap().len(), 4);
        let strains = node["strains"].as_array().unwrap();
        assert!(strains.len() == 1 && strains[0]["part"] == d.parts[0].path.as_str(), "{strains:?}");
        assert!((strains[0]["amps"].as_f64().unwrap() - 20.0 / 12.0).abs() < 1e-9, "{strains:?}");

        // On a slow machine, and with a display that is off in the end.
        let mut slow = runs;
        slow[0].host_seconds = 6.0;
        slow[0].nodes[0].frames.retain(|f| f.at < 0.2);
        let text = sim.text(&d, &slow, &[], true);
        assert!(text.contains("2.5 s simulated, 0.4 times real time"), "{text}");
        assert!(text.contains("  oled at 0.1 s  dark, 1 picture  build/sim/boot/oled-0.1s.png\n") && !text.contains('\u{2800}'), "{text}");
        assert_eq!(digest[0]["nodes"][0]["waves"][0]["net"], "V3V3");
    }

    #[test]
    fn some_of_many_pictures() {
        let files: Vec<_> = (0..20).map(|i| (format!("{i}.png"), Vec::new())).chain([("a.csv".to_string(), Vec::new())]).collect();
        let names: Vec<String> = shown(&files).into_iter().map(|f| f.0).collect();
        assert_eq!(names, ["2.png", "5.png", "9.png", "12.png", "15.png", "19.png"]);
        assert_eq!(listed((0..5).map(|i| i.to_string()), 3), "0, 1, 2, and 2 more");
        assert_eq!((short(2.0), short(0.25), rounded(0.0123456)), ("2".into(), "0.25".into(), 0.01235));
    }
}
