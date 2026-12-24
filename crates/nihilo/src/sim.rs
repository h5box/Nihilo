//! `nihilo sim`

use crate::live::live;
use crate::stages::{Played, built, by_name, played, sound, write_all};
use crate::{Context, Done, picture};
use nihilo_ir::*;
use nihilo_native::{RunOptions, findings};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Seconds between two looks at the displays with `--frames`.
const LOOK_EVERY: f64 = 0.1;
/// Pictures handed to an agent; all of them are files.
const SHOWN: usize = 6;
/// Of a longer text only so many lines from either end are shown, and of a longer line so many
/// characters. All of it is a file.
const LINES: usize = 40;
const CHARS: usize = 200;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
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
    /// Show what lights and displays look like whenever it changes: colours of lights in the
    /// text, pictures of displays in build/sim
    #[arg(long)]
    #[serde(default)]
    frames: bool,
    /// Use the finer tolerances `fab` and `redteam` insist on
    #[arg(long)]
    #[serde(default)]
    exact: bool,
    /// Keep pace with the clock on the wall until it is interrupted, or for so many seconds, and
    /// open a pseudo terminal for each serial cable to a computer. With a scenario its steps
    /// happen, without one nothing does
    #[arg(long, value_name = "SECONDS", num_args = 0..=1, require_equals = true, conflicts_with_all = ["wave", "frames"])]
    #[serde(skip)]
    live: Option<Option<f64>>,
}

impl Sim {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let mut s = match sound(ctx)? {
            Ok(s) => s,
            Err(outcome) => return Ok(outcome),
        };
        let d = &s.design;
        let there: Vec<&str> = d.scenarios.iter().map(|s| s.name.as_str()).collect();
        if there.is_empty() && self.live.is_none() {
            let help = "write a `scenario`: what happens, and what has to be true; `nihilo explain language` shows how";
            return Err(Diag::error("E040", "the device has no scenario, so there is nothing to simulate").help(help).into());
        }
        let chosen = if self.scenarios.is_empty() { (0..there.len()).collect() } else { by_name("scenario", &self.scenarios, &there)? };
        let nets: Vec<&str> = d.nets.iter().map(|n| n.name.as_str()).collect();
        let called = |name: &String| d.net_called(name).map_or(name.clone(), |n| d.nets[n].name.clone());
        let waves = by_name("net", &self.wave.iter().map(called).collect::<Vec<_>>(), &nets)?;

        ctx.watch().say("building the simulator");
        let mut found = Diags::default();
        let image = match built(&s, &mut found) {
            Ok((_, image)) => image,
            // Errors in the firmware are findings like any other.
            Err(diags) => return Ok(s.outcome(diags)),
        };
        if let Some(seconds) = self.live {
            let sc = match &chosen[..] {
                _ if self.scenarios.is_empty() => None,
                [one] => Some(&d.scenarios[*one]),
                _ => return Err(Diag::error("T002", "only one scenario at a time can run live").into()),
            };
            let folder = s.project.build_dir().join("live");
            let fidelity = if self.exact { Fidelity::Exact } else { Fidelity::Fast };
            let lived = match live(&image, d, sc, fidelity, seconds, &folder, &mut ctx.watch()) {
                Ok(lived) => lived,
                Err(e) => return Ok(s.outcome(e.into())),
            };
            let text = format!("{} s simulated, {:.2} times the pace of the clock\n", short(lived.seconds), lived.pace());
            let port = |(part, at): &(String, std::path::PathBuf)| (part.clone(), json!(at));
            let ports: serde_json::Map<String, Value> = lived.ports.iter().map(port).collect();
            let result = json!({ "seconds": lived.seconds, "pace": lived.pace(), "ports": ports });
            return Ok(crate::Outcome { text, result, ..s.outcome(found) });
        }
        let scenarios: Vec<&Scenario> = chosen.iter().map(|&i| &d.scenarios[i]).collect();
        let options = RunOptions { waves, frames_every: self.frames.then_some(LOOK_EVERY) };
        let fidelity = if self.exact { Fidelity::Exact } else { Fidelity::Fast };
        let Played { mut runs, kept } = played(&s, &image, &scenarios, fidelity, &options, &mut found, &mut ctx.watch());
        for n in runs.iter_mut().flat_map(|r| &mut r.nodes) {
            only_changes(&mut n.frames);
        }

        let detailed = runs.len() == 1 || self.frames || !self.wave.is_empty();
        let mut text = self.text(d, &runs, detailed);
        if !kept.is_empty() {
            let _ = writeln!(text, "nothing has changed for {} since an earlier run, so it was not repeated", kept.join(", "));
        }
        let (result, files) = (json!({ "runs": digest(d, &runs), "kept": kept }), files(d, &runs));
        let images = shown(&files);
        found.extend(findings(d, &runs));
        for r in &runs {
            let own =
                |(name, bytes): &(String, Vec<u8>)| Some((name.strip_prefix(&format!("{}/", r.scenario))?.to_string(), bytes.clone()));
            write_all(&s.project, &format!("sim/{}", r.scenario), &files.iter().filter_map(own).collect::<Vec<_>>())?;
        }
        s.answered(&runs, false);
        Ok(crate::Outcome { text, result, images, ..s.outcome(found) })
    }

    fn text(&self, d: &Design, runs: &[SimReport], detailed: bool) -> String {
        let mut out = String::new();
        for r in runs {
            let verdict = match r.checks.is_empty() {
                _ if !r.passed => "FAILED",
                true => "expects nothing",
                false => "passed",
            };
            let _ = writeln!(out, "{:12} {verdict}   {} s simulated, {} times real time", r.scenario, short(r.seconds), pace(r));
            let width = r.checks.iter().map(|c| c.text.chars().count()).max().unwrap_or(0);
            for c in &r.checks {
                let sign = if c.passed { "ok  " } else { "FAIL" };
                let _ = writeln!(out, "  {sign}  {:width$}  {}", c.text, c.measured);
            }
            if detailed {
                for (i, n) in r.nodes.iter().enumerate() {
                    if r.nodes.len() > 1 {
                        let _ = writeln!(out, "  node {i}");
                    }
                    self.node(d, r, i, n, &mut out);
                }
            }
        }
        out
    }

    fn node(&self, d: &Design, r: &SimReport, node: usize, n: &NodeReport, out: &mut String) {
        let amps = |a: f64| format_si(rounded(a), Unit::Ampere);
        let _ = writeln!(
            out,
            "  supply    {} on average, {} at most, at {}",
            amps(n.supply.avg_amps),
            amps(n.supply.peak_amps),
            format_si(rounded(n.supply.peak_at), Unit::Second)
        );
        for f in &n.firmware {
            let whose = if n.firmware.len() > 1 { format!("{}: ", d.parts[f.chip].path) } else { String::new() };
            let _ = writeln!(
                out,
                "  firmware  {whose}{} of {} bytes flash, {} of {} bytes RAM ({} of them stack), core busy {:.1} % of the time",
                f.flash_bytes,
                f.flash_total,
                f.ram_bytes,
                f.ram_total,
                f.stack_bytes,
                100.0 * f.busy
            );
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
                let dark = if picture::is_dark(last) { "dark  " } else { "" };
                let _ = writeln!(out, "  {} at {} s  {dark}{}", d.parts[part].path, short(last.at), frame_file(d, r, node, last));
                if last.channels == 1 && dark.is_empty() {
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

/// How much faster than the clock on the wall it went.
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

fn short(seconds: f64) -> String {
    let text = format!("{seconds:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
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
        json!({
            "consoles": consoles, "console_files": files, "log": n.log, "supply": n.supply, "firmware": n.firmware,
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
        let node = NodeReport {
            consoles: [("term".to_string(), "sentinel\nT=23.0\n".to_string())].into(),
            supply: SupplyUse { avg_amps: 0.0123456, peak_amps: 0.05, peak_at: 0.155, joules: 0.1, ..SupplyUse::default() },
            waves: vec![Wave::new(rail, vec![(0.0, 0.0), (0.1, 3.3), (1.0, 3.3)])],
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

        let sim = Sim { scenarios: Vec::new(), wave: Vec::new(), frames: true, exact: false, live: None };
        // Nobody should take it for a proof.
        assert!(sim.text(&d, &[mute], false).starts_with("mute         expects nothing   2.5 s simulated"));
        let text = sim.text(&d, &runs, true);
        for line in [
            "boot         FAILED   2.5 s simulated, 100 times real time",
            "  FAIL  lit oled 200..  1",
            "  supply    12.35mA on average, 50mA at most",
            "    | T=23.0",
            "  0V..3.3V  build/sim/boot/V3V3.csv  lowest at 0s, highest at 100ms",
            "  oled at 0.3 s  build/sim/boot/oled-0.3s.png",
            "    ⠁⠀",
            "  dled  0.1 s #000000, 0.3 s #00c800",
        ] {
            assert!(text.contains(line), "{line}\n{text}");
        }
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
        let text = sim.text(&d, &runs, true);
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

        // On a slow machine, and with a display that is off in the end.
        let mut slow = runs;
        slow[0].host_seconds = 6.0;
        slow[0].nodes[0].frames.retain(|f| f.at < 0.2);
        let text = sim.text(&d, &slow, true);
        assert!(text.contains("2.5 s simulated, 0.4 times real time"), "{text}");
        assert!(text.contains("  oled at 0.1 s  dark  build/sim/boot/oled-0.1s.png\n") && !text.contains('\u{2800}'), "{text}");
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
