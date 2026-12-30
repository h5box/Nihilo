//! `nihilo check`

use crate::made_by::STOPS;
use crate::weighed::compile_machine;
use crate::{Context, Done, Outcome, answers, assumed, frame, hits, pieces, solids};
use nihilo_ir::machine::Machine;
use nihilo_ir::*;
use nihilo_lab::kept::{self, Kept};
use nihilo_lang::{Compiled, CompiledMachine, Found, MachineProject, Project, compile};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// Also list every part with its value and every net with its pins
    #[arg(long)]
    #[serde(default)]
    netlist: bool,
    /// Fail instead of updating nihilo.lock, for continuous integration
    #[arg(long)]
    #[serde(default)]
    locked: bool,
}

impl Check {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let mut project = match Found::load(&ctx.dir)? {
            Found::Device(p) => *p,
            Found::Machine(m) => return self.machine(&m, ctx),
        };
        let (compiled, found) = checked(&project);
        let mut diags = compiled.diags;
        // What inference added is part of the answer, not a complaint.
        diags.0.retain(|x| x.severity > Severity::Note || !x.code.starts_with('I'));
        let Some(d) = &compiled.design else {
            return Ok(Outcome { diags, sources: compiled.sources, ..Outcome::default() });
        };
        diags.extend(found);
        let (solids, unmade) = solids::made(&compiled.solids, &project);
        diags.extend(unmade);
        diags.extend(solids::loose_screws(&compiled.solids, &compiled.assemblies, Some(d)));
        let (gears, gear_numbers, weak) = solids::gears(&compiled.gears, &compiled.solids);
        diags.extend(weak);
        let (together, wrong) = pieces::assembled(&compiled.assemblies, &solids, Some(d), None);
        diags.extend(wrong);

        let mut chosen = None;
        if project.lock != compiled.lock && !diags.has_errors() {
            if self.locked {
                diags.push(
                    Diag::error("E013", format!("{} is out of date", nihilo_lang::LOCK_FILE))
                        .help("run `nihilo check` without --locked and commit the file"),
                );
            } else {
                chosen = chosen_anew(&project, &compiled.lock, nihilo_lang::LOCK_FILE);
                project.lock = compiled.lock;
                save_lock(&project)?;
            }
        }

        diags.extend(pieces::apart(&compiled.assemblies, d).map(Diags::from).unwrap_or_default());
        let sure = crate::known::beforehand(d, &compiled.assemblies, &solids, &diags);
        diags.extend(sure);
        let shown = crate::stages::currents_of(&project).unwrap_or_default();
        diags.extend(nihilo_fab::silent_ground(d, &shown).map(Diags::from).unwrap_or_default());

        let mut text = summary(d);
        let feeders = nihilo_fab::feeders(d);
        if let Some(c) = &feeders {
            let (all, n) = (c.usd, d.limits.quantity);
            let _ =
                writeln!(text, "  feeders {all:.2} USD an order, {:.2} a device at {n} pieces: {}", all / f64::from(n.max(1)), c.basis.en);
        }
        text.push_str(&solids::list(&solids, false));
        text.push_str(&solids::not_looked_at(&solids, &compiled.assemblies, &together));
        text.push_str(&gears);
        text.push_str(&solids::steps(&together));
        for n in &d.notes {
            let _ = writeln!(text, "  {} {}", n.code, n.message);
        }
        if let Some(said) = &chosen {
            let _ = writeln!(text, "  {said}");
        }
        text.push_str(&answers::lines(d));
        if self.netlist {
            text.push_str(&netlist(d));
        }
        let mut result = json!({
            "device": d.name,
            "version": d.version,
            "parts": d.real_parts().count(),
            "nets": d.nets.len(),
            "parts_usd": d.parts_usd(d.limits.quantity),
            "feeders_usd": feeders.map_or(0.0, |c| c.usd),
            "quantity": d.limits.quantity,
            "added": d.notes,
            "assumed": assumed::numbers(d),
            "answers_for": answers::numbers(d),
            "solids": solids::numbers(&solids),
            "gears": gear_numbers,
            "assemblies": solids::assembled_numbers(&together),
            "pins_chosen_anew": chosen.is_some(),
        });
        if self.netlist {
            result["netlist"] = netlist_json(d);
        }
        Ok(Outcome { diags, sources: compiled.sources, text, result, ..Outcome::default() })
    }

    /// Each device once, as if it were alone, and then what they are together.
    fn machine(&self, project: &MachineProject, ctx: &mut Context) -> Done {
        let (c, mut diags) = checked_machine(project, self.locked, ctx.progress)?;
        let Some(m) = &c.machine else { return Ok(Outcome { diags, sources: c.sources, ..Outcome::default() }) };
        for x in diags.0.iter_mut().filter(|x| x.code == "J021") {
            let Some(stop) = m.stops.iter().position(|s| x.subject.contains(&s.name)) else { continue };
            let by = m.scenarios.iter().find(|sc| m.presses(sc).iter().any(|(of, ..)| *of == stop));
            let seen = match by {
                Some(sc) => format!("`nihilo sim {}` presses it and measures these nets", sc.name),
                None => "no scenario presses it yet; `nihilo fab` does so once and measures these nets".into(),
            };
            x.help = Some(x.help.take().map_or_else(String::new, |h| h + "; ") + &seen);
        }
        let mut result = json!({
            "machine": m.name,
            "version": m.version,
            "units": m.units.iter().map(|u| json!({ "name": u.name, "device": m.places[u.design] })).collect::<Vec<_>>(),
            "links": m.links.len(),
            "joints": m.joints.iter().map(|j| &j.name).collect::<Vec<_>>(),
            "cables": m.cables.iter().map(|c| &c.name).collect::<Vec<_>>(),
            "cable_mm": m.cables.iter().map(|c| c.length_mm).fold(0.0, |a, b| a + b),
            "parts_usd": parts_usd(m),
            "levels": levels(m),
            "mass_kg": (0..m.links.len()).map(|l| m.mass(l).kg).fold(0.0, |a, b| a + b),
        });
        let numbers = nihilo_check::numbers(m);
        result["feeds"] =
            (numbers.feeds.iter()).map(|f| json!({ "from": f.from, "amps": f.amps, "units": f.units, "silent": f.silent })).collect();
        let takes = |of: &str| -> Vec<Value> {
            let all = numbers.inlets.iter().filter(|x| x.of == of);
            all.map(|x| json!({ "volts": x.volts, "amps": x.amps, "silent": x.silent })).collect()
        };
        result["takes"] = takes("").into();
        for l in result["levels"].as_array_mut().into_iter().flatten() {
            l["takes"] = takes(l["name"].as_str().unwrap_or_default()).into();
        }
        result["holds"] = numbers
            .holds
            .iter()
            .map(|h| json!({ "joint": h.joint, "torque": h.torque, "most": h.most, "unit": h.unit.symbol() }))
            .collect();
        result["buses"] = numbers.buses.iter().map(|b| json!({ "name": b.name, "share": b.share, "most": b.most })).collect();
        // The numbers of a link belong to its solids; whether these can be made has been said.
        if c.bodies.is_some() {
            (ctx.progress)("makes the solids and looks at what they bear");
        }
        let frame = c.bodies.as_ref().map(|b| frame::made(b, Some(m)));
        let frame = frame.map(|(f, wrong)| {
            diags.extend(wrong);
            diags.extend(f.compared(m));
            f
        });
        if c.bodies.is_some() {
            (ctx.progress)("turns the joints to the ends of their ranges and looks at what touches");
        }
        let (found, skipped) = hits::ranges(m, c.bodies.as_ref());
        diags.0.retain(|d| d.code != "J045" || !only_looked_at(m, d, &found));
        diags.extend(found);
        let mut text = machine_summary(m);
        text.push_str(&told(&numbers));
        text.push_str(&skipped);
        if let Some((b, f)) = c.bodies.as_ref().zip(frame) {
            text.push_str(&frame::told(b, &f, false));
            result["solids"] = solids::numbers(&f.solids);
            result["assemblies"] = solids::assembled_numbers(&f.together);
        }
        if self.netlist {
            let devices = m.designs.iter().zip(&m.places);
            result["netlist"] =
                devices.clone().map(|(d, place)| (place.clone(), netlist_json(d))).collect::<serde_json::Map<_, _>>().into();
            devices.for_each(|(d, place)| {
                let _ = write!(text, "\n{place}\n{}", netlist(d));
            });
        }
        Ok(Outcome { diags, sources: c.sources, text, result, ..Outcome::default() })
    }
}

/// Whether what `d` says that nothing can touch may stand there for a camera: no joint takes the machine to it. Where a machine walks to
/// nobody knows.
fn only_looked_at(m: &Machine, d: &Diag, found: &Diags) -> bool {
    let sees = m.units.iter().any(|u| m.designs[u.design].parts.iter().any(|p| m.designs[u.design].defs[p.def].lens.is_some()));
    let reached = found.0.iter().filter_map(|f| f.data["scene"].as_array()).flatten().filter_map(|h| h["links"].as_array()).flatten();
    sees && m.loose.is_none() && !reached.filter_map(|name| name.as_str()).any(|name| d.subject.iter().any(|a| a == name))
}

/// Each device as if it were alone, and then what they are together. Brings the lock files up to
/// date, or with `locked` says which are not.
pub fn checked_machine(project: &MachineProject, locked: bool, progress: &mut dyn FnMut(&str)) -> Result<(CompiledMachine, Diags), Diags> {
    let mut c = compile_machine(project);
    let mut diags = Diags::default();
    for used in &mut c.devices {
        let mut found = std::mem::take(&mut used.compiled.diags);
        if let Some(d) = &used.compiled.design {
            found.extend(nihilo_check::check(d));
        }
        // In a machine only its own `safety` counts.
        found
            .0
            .retain(|x| x.severity > Severity::Note || !(x.code.starts_with('I') || ["H013", "H014", "J039"].contains(&x.code.as_str())));
        if used.compiled.design.is_some() && !found.has_errors() && used.project.lock != used.compiled.lock {
            if locked {
                let text = format!("{}/{} is out of date", used.place, nihilo_lang::LOCK_FILE);
                diags.push(Diag::error("E013", text).help("run `nihilo check` without --locked and commit the file"));
            } else {
                let file = format!("{}/{}", used.place, nihilo_lang::LOCK_FILE);
                chosen_anew(&used.project, &used.compiled.lock, &file).iter().for_each(|said| progress(said));
                used.project.lock = used.compiled.lock.clone();
                save_lock(&used.project)?;
            }
        }
        diags.extend(used.told(&found));
        c.sources.extend(used.sources());
    }
    diags.extend(std::mem::take(&mut c.diags));
    if let Some(m) = &c.machine {
        // All levels are in `m`, so every law holds on each of them. What an inner machine says of itself alone is how heavy it may be.
        for i in &c.inner {
            for mut d in nihilo_check::weight(&i.machine).0 {
                d.message = format!("{}: {}", i.place, d.message);
                diags.push(d);
            }
        }
        diags.extend(gathered(nihilo_check::check_machine_with(m, &mut |m| proved(project, m, progress))));
    }
    Ok((c, diags))
}

/// One line of a source may stand for many things, by `repeat` or because its machine stands somewhere several times. What is said of all
/// of them in the same words is said once, with the names of the others.
fn gathered(found: Diags) -> Diags {
    const NAMED: usize = 6;
    // Without numbers, and without the levels in front of a name.
    let shape = |text: &str| -> String {
        let words = text.split(' ').map(|w| if w.contains('/') { w.rsplit('/').next().unwrap_or(w) } else { w });
        words.collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_ascii_digit()).collect()
    };
    let mut alike: BTreeMap<(String, String, String), Vec<Diag>> = BTreeMap::new();
    let mut order = Vec::new();
    for d in found.0 {
        let key = (d.code.clone(), format!("{:?}", d.span), shape(&d.message));
        if !alike.contains_key(&key) {
            order.push(key.clone());
        }
        alike.entry(key).or_default().push(d);
    }
    let mut out = Diags::default();
    for key in order {
        let mut all = alike.remove(&key).unwrap_or_default();
        // Two may be the two ends of one cable.
        if all.len() < 3 || all[0].span.is_none() {
            out.0.extend(all);
            continue;
        }
        let rest = all.split_off(1);
        let Some(mut first) = all.pop() else { continue };
        let words: Vec<&str> = first.message.split(' ').collect();
        let differs = |d: &Diag| {
            let other = d.message.split(' ').zip(&words).filter(|(a, b)| a != *b);
            other.map(|(a, _)| a.trim_matches([',', ':', '`'])).collect::<Vec<_>>().join(" ")
        };
        let mut others: Vec<String> = rest.iter().take(NAMED).map(differs).collect();
        if rest.len() > NAMED {
            others.push(format!("{} more", rest.len() - NAMED));
        }
        let text = format!("{}; the same of {}", first.message, others.join(", "));
        first.message = text;
        rest.into_iter().for_each(|d| first.subject.extend(d.subject));
        out.push(first);
    }
    out
}

/// What the search says of a stop, from an earlier run if nothing has changed that it reads.
fn proved(project: &MachineProject, m: &nihilo_ir::machine::Machine, progress: &mut dyn FnMut(&str)) -> Diags {
    let store = Kept::made_by(project.root.join("build"), "stops", STOPS);
    let name = kept::name(&[&kept::without_places(m)]);
    store.get(&name).unwrap_or_else(|| {
        m.stops.iter().for_each(|s| progress(&format!("looks at everything that may fail while {} is pressed", s.name)));
        let found = nihilo_check::proof(m);
        store.put(&name, &found);
        found
    })
}

/// What the parts of all units cost for one machine, each bought for as many as `limits { quantity }` needs.
fn parts_usd(m: &nihilo_ir::machine::Machine) -> Option<f64> {
    parts_usd_of(m, "")
}

/// The same of the units whose names begin so. They are bought together with all others.
fn parts_usd_of(m: &nihilo_ir::machine::Machine, begin: &str) -> Option<f64> {
    let usd = m.designs.iter().enumerate().map(|(i, d)| {
        let all = m.units.iter().filter(|u| u.design == i).count() as u32;
        let here = m.units.iter().filter(|u| u.design == i && u.name.starts_with(begin)).count();
        if here == 0 {
            return Some(0.0);
        }
        Some(d.parts_usd(all.saturating_mul(m.limits.quantity).max(1))? * here as f64)
    });
    // Without any the sum would be -0.
    usd.sum::<Option<f64>>().map(|x| x + 0.0)
}

/// A machine inside of the machine, at any depth, and what adds up in it.
#[derive(serde::Serialize)]
struct Level {
    name: String,
    units: usize,
    cable_mm: f64,
    /// Of its links, and of its units that stand on one.
    mass_kg: f64,
    parts_usd: Option<f64>,
}

/// In the order in which their first units come, each before those inside of it.
fn levels(m: &nihilo_ir::machine::Machine) -> Vec<Level> {
    let mut names: Vec<&str> = Vec::new();
    for u in &m.units {
        let inside = u.name.match_indices('/').map(|(at, _)| &u.name[..at]);
        for name in inside {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    let level = |name: &str| {
        let begin = format!("{name}/");
        let units = || m.units.iter().filter(|u| u.name.starts_with(&begin));
        let links = m.links.iter().filter(|l| l.name.starts_with(&begin)).map(|l| l.mass_kg);
        let on_links = units().filter(|u| u.mount.is_some()).filter_map(|u| u.mass_kg);
        Level {
            name: name.to_string(),
            units: units().count(),
            cable_mm: m.cables.iter().filter(|c| c.name.starts_with(&begin)).map(|c| c.length_mm).fold(0.0, |a, b| a + b),
            mass_kg: links.chain(on_links).fold(0.0, |a, b| a + b),
            parts_usd: parts_usd_of(m, &begin),
        }
    };
    names.into_iter().map(level).collect()
}

/// `row1, row2, row3: 20 units, 3.800 kg, cables of 19.0 m, parts of 182.01 USD`. Those that are alike share a line.
fn levels_told(levels: &[Level]) -> String {
    let mut lines: Vec<(String, Vec<String>)> = Vec::new();
    for l in levels {
        let usd = l.parts_usd.map_or("not every part has a price".to_string(), |usd| format!("parts of {usd:.2} USD"));
        let s = if l.units == 1 { "" } else { "s" };
        let text = format!("{} unit{s}, {:.3} kg, cables of {:.1} m, {usd}", l.units, l.mass_kg, l.cable_mm * 1e-3);
        match lines.iter_mut().find(|(of, _)| *of == text) {
            Some((_, names)) => names.push(l.name.clone()),
            None => lines.push((text, vec![l.name.clone()])),
        }
    }
    let line = |(text, names): (String, Vec<String>)| {
        let each = if names.len() > 1 { " each" } else { "" };
        format!("  {}:{each} {text}\n", in_short(&names))
    };
    lines.into_iter().map(line).collect()
}

/// `arm6 0.1.0: 8 units of 3 devices, 7 links, 6 joints, 7 cables, 4.2 kg`
fn machine_summary(m: &nihilo_ir::machine::Machine) -> String {
    let count = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let mut all = vec![format!("{} of {}", count(m.units.len(), "unit"), count(m.designs.len(), "device"))];
    all.extend(
        [(m.links.len(), "link"), (m.joints.len(), "joint"), (m.cables.len(), "cable"), (m.stops.len(), "stop")].map(|(n, w)| count(n, w)),
    );
    let kg = (0..m.links.len()).map(|l| m.mass(l).kg).fold(0.0, |a, b| a + b);
    let metres = m.cables.iter().map(|c| c.length_mm).fold(0.0, |a, b| a + b) * 1e-3;
    let mut s = format!("{} {}: {}, {kg:.3} kg\n", m.name, m.version, all.join(", "));
    if metres > 0.0 {
        let _ = write!(s, "  cables of {metres:.1} m in all; ");
    } else {
        s += "  ";
    }
    let _ = match parts_usd(m) {
        Some(usd) => writeln!(s, "parts of all boards cost {usd:.2} USD at {} of the machine", m.limits.quantity),
        None => writeln!(s, "not every part has a price"),
    };
    s.push_str(&levels_told(&levels(m)));
    let same = |a: &nihilo_ir::machine::Unit, b: &nihilo_ir::machine::Unit| {
        a.design == b.design && a.mount.as_ref().map(|x| x.0) == b.mount.as_ref().map(|x| x.0)
    };
    for run in m.units.chunk_by(same) {
        // A row of many, as `repeat` makes it, needs no line for each.
        let lines = if run.len() > 4 { vec![run] } else { run.chunks(1).collect() };
        for of in lines {
            let u = &of[0];
            let on = u.mount.as_ref().map(|(l, _)| format!(" on {}", m.links[*l].name)).unwrap_or_default();
            let to = if of.len() > 1 { format!(" to {}, {} units", of[of.len() - 1].name, of.len()) } else { String::new() };
            let _ = writeln!(s, "  {}{to}: {}{on}", u.name, m.places[u.design]);
        }
    }
    s
}

/// Names, those that only count on as the first and the last of them: `a, row1/bar1 to row1/bar20, b`.
fn in_short(names: &[String]) -> String {
    let split = |name: &str| {
        let word = name.trim_end_matches(|c: char| c.is_ascii_digit());
        name[word.len()..].parse::<u64>().ok().map(|n| (word.to_string(), n))
    };
    let next =
        |a: &String, b: &String| matches!((split(a), split(b)), (Some((a, n)), Some((b, m))) if a == b && Some(m) == n.checked_add(1));
    let run = |run: &[String]| if run.len() > 4 { format!("{} to {}", run[0], run[run.len() - 1]) } else { run.join(", ") };
    names.chunk_by(next).map(run).collect::<Vec<_>>().join(", ")
}

/// What the parts of a machine ask of each other, and what they bear.
pub fn told(n: &nihilo_check::Numbers) -> String {
    let mut s = String::new();
    // Of units that say nothing there is no sum.
    for f in n.feeds.iter().filter(|f| f.silent.len() < f.units.len()) {
        let _ = write!(s, "  {} gives at most {} to {}", f.from, format_si(f.amps, Unit::Ampere), in_short(&f.units));
        let _ = match f.silent.is_empty() {
            true => writeln!(s),
            false => writeln!(s, ", not counting {}", in_short(&f.silent)),
        };
    }
    let mut lines: Vec<(String, Vec<String>)> = Vec::new();
    for x in &n.inlets {
        let verb = if x.amps < 0.0 { "gives" } else { "takes" };
        let at = x.volts.map_or(String::new(), |v| format!(" at {}", format_si(v, Unit::Volt)));
        let way = if x.amps < 0.0 { "to" } else { "from" };
        let mut text = format!("{verb} at most {}{at} {way} what is around it", format_si(x.amps.abs(), Unit::Ampere));
        if !x.silent.is_empty() {
            let _ = write!(text, ", not counting {}", in_short(&x.silent));
        }
        let name = if x.of.is_empty() { "all of it".to_string() } else { x.of.clone() };
        match lines.iter_mut().find(|(of, _)| *of == text) {
            Some((_, names)) => names.push(name),
            None => lines.push((text, vec![name])),
        }
    }
    for (text, names) in lines {
        let _ = writeln!(s, "  {}{} {text}", in_short(&names), if names.len() > 1 { ": each" } else { "" });
    }
    for h in &n.holds {
        let _ = write!(s, "  {} has to hold {} in its hardest pose", h.joint, format_si(h.torque, h.unit));
        let _ = match h.most {
            Some(most) => writeln!(s, " and may {}", format_si(most, h.unit)),
            None => writeln!(s),
        };
    }
    for b in &n.buses {
        let _ = writeln!(
            s,
            "  bus {} is taken {} of the time, {} allowed",
            b.name,
            format_si(b.share, Unit::Percent),
            format_si(b.most, Unit::Percent)
        );
    }
    s
}

/// Front end and static laws in one go.
pub fn checked(project: &Project) -> (Compiled, Diags) {
    let c = compile(project);
    let found = c.design.as_ref().map(nihilo_check::check).unwrap_or_default();
    (c, found)
}

/// Said when pins are chosen because no file says which ones a board has.
fn chosen_anew(project: &Project, lock: &nihilo_lang::Lock, file: &str) -> Option<String> {
    let new = !project.root.join(nihilo_lang::LOCK_FILE).exists() && !lock.pins.is_empty();
    let of = match lock.pins.len() {
        1 => "one function".into(),
        n => format!("{n} functions"),
    };
    new.then(|| format!("there was no {file}: the pins of {of} were chosen anew; a board that exists needs its own file back"))
}

pub fn save_lock(project: &Project) -> Result<(), Diags> {
    project.save_lock().map_err(|e| Diags(vec![Diag::error("T001", format!("cannot write {}: {e}", nihilo_lang::LOCK_FILE))]))
}

/// `sentinel 0.1.0: 34 parts, 21 nets, parts cost 4.87 USD at 100 pieces`
pub fn summary(d: &Design) -> String {
    let mut s = format!("{} {}: {} parts, {} nets", d.name, d.version, d.real_parts().count(), d.nets.len());
    let n = d.limits.quantity;
    let _ = match d.parts_usd(n) {
        Some(usd) => writeln!(s, ", parts cost {usd:.2} USD per device at {n} pieces"),
        None => writeln!(s),
    };
    s
}

fn netlist(d: &Design) -> String {
    let mut s = String::new();
    let width = |f: &dyn Fn(PartId) -> usize| (0..d.parts.len()).map(f).max().unwrap_or(0);
    let path = width(&|p| d.parts[p].path.len());
    let ty = width(&|p| d.def(p).name.len());
    s.push('\n');
    for (id, p) in d.parts.iter().enumerate() {
        let value = p.value.map(|v| v.to_string()).unwrap_or_default();
        let _ = writeln!(s, "{:5} {:path$}  {:ty$}  {value:10} {}", p.refdes, p.path, d.def(id).name, p.source.mpn);
    }
    s.push('\n');
    let name = d.nets.iter().map(|n| n.name.len()).max().unwrap_or(0);
    for n in &d.nets {
        let pins: Vec<String> = n.pins.iter().map(|r| d.pin_path(*r)).collect();
        let _ = writeln!(s, "{:name$}  {}", n.name, pins.join(" "));
    }
    s
}

fn netlist_json(d: &Design) -> Value {
    let parts: Vec<Value> = (d.parts.iter().enumerate())
        .map(|(id, p)| {
            json!({
                "path": p.path, "refdes": p.refdes, "type": d.def(id).name,
                "value": p.value, "mpn": p.source.mpn, "inferred": p.inferred,
            })
        })
        .collect();
    let nets: Vec<Value> = (d.nets.iter())
        .map(|n| {
            let pins: Vec<String> = n.pins.iter().map(|r| d.pin_path(*r)).collect();
            json!({ "name": n.name, "kind": n.kind, "volts": n.volts, "pins": pins })
        })
        .collect();
    let functions: Vec<Value> = (d.functions.iter())
        .map(|f| {
            let pins: serde_json::Map<String, Value> =
                f.pins.iter().map(|(role, p)| (role.clone(), json!(d.def(f.part).pins[*p].name))).collect();
            json!({ "name": f.label, "interface": f.interface, "peripheral": f.peripheral, "pins": pins })
        })
        .collect();
    json!({ "parts": parts, "nets": nets, "functions": functions })
}
