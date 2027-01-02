//! A record of a real board, `build/dev/real`, against a simulated one that is told the same at the same time of its own clock.

use super::{May, Rule, TOLERANCES, fits, rules};
use crate::dev::port::{self, Board, News, SILENCE};
use crate::dev::record::{Line, Name, What, hex};
use crate::live;
use crate::step::{Server, unhex};
use crate::{Context, Done, Outcome};
use nihilo_ir::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Seconds by which the two may be apart in time: when an order got to the board is known only from when the computer sent it and when it heard the board.
const APART: f64 = 0.05;
/// Seconds before and after an order in which the numbers of the board say what its clock had come to.
const NEAR: f64 = 1.0;
/// So long a number may be on its way from the board, through a port that hands on what it has 60 times a second.
const ON_ITS_WAY: f64 = 0.02;
/// Between two looks at the simulated board, and until when it has to have said who it is.
const LOOK: f64 = 0.005;
const INTRODUCED: f64 = 5.0;
/// Simulated seconds between two words of how far it is.
const TELLS: f64 = 10.0;

pub struct Real<'a> {
    pub lines: &'a [Line],
    pub scenarios: &'a [String],
    pub file: &'a str,
    pub tolerances: &'a str,
    pub all: bool,
}

/// From a start of the board, or from when somebody first heard it, to the next start.
#[derive(Default)]
struct Run<'a> {
    program: u32,
    from_start: bool,
    names: &'a [Name],
    /// When they came by the clock of the computer, and the seconds of the board.
    rows: Vec<(f64, f64, &'a [Option<f64>])>,
    /// The same clock of the computer.
    sent: Vec<(f64, Vec<u8>)>,
    orders: usize,
    /// When it has stopped by itself, for a sign that the button is held came too late.
    stopped: Vec<Stop>,
    /// So many of `sent` had got there for certain when it last answered an order.
    arrived: usize,
    answered: Vec<Answered>,
}

/// By what stands before it in the record: so many rows, and so many answers.
struct Stop {
    rows: usize,
    answers: usize,
}

fn runs(lines: &[Line]) -> Result<Vec<Run<'_>>, Diag> {
    let mut out: Vec<Run> = Vec::new();
    // Of what comes before somebody says who is there.
    let (mut early, mut restarted) = (Vec::new(), true);
    let mut begins = false;
    for Line { at, what } in lines {
        match what {
            What::Here { program, channels, starts, .. } => {
                let goes_on = !restarted && !starts && out.last().is_some_and(|r| r.program == *program && r.names == channels);
                if !goes_on {
                    let from_start = *starts || begins;
                    out.push(Run { program: *program, from_start, names: channels, sent: std::mem::take(&mut early), ..Run::default() });
                }
                (restarted, begins) = (false, false);
            }
            What::Row { seconds, values } => {
                let Some(run) = out.last_mut().filter(|r| !restarted && r.names.len() == values.len()) else { continue };
                if run.rows.last().is_some_and(|(_, last, _)| last > seconds) {
                    // It has started while nobody listened, or its clock has begun anew.
                    let next = Run { program: run.program, names: run.names, ..Run::default() };
                    out.push(next);
                }
                out.last_mut().expect("one is there").rows.push((*at, *seconds, values));
            }
            What::Sent(text) => {
                let bytes = unhex(text).ok_or_else(|| Diag::error("T014", format!("`{text}` in the record is not hexadecimal")))?;
                match out.last_mut().filter(|_| !restarted) {
                    Some(run) => run.sent.push((*at, bytes)),
                    None => early.push((*at, bytes)),
                }
            }
            What::Order { taken, send, .. } => {
                if let Some(run) = out.last_mut() {
                    run.orders += usize::from(*taken == Some(true));
                    // Without an answer it may have got there or not.
                    if taken.is_none() {
                        continue;
                    }
                    run.has_answered(send);
                }
            }
            What::Restarted => (restarted, begins) = (true, true),
            What::Stopped => {
                if let Some(run) = out.last_mut() {
                    run.stopped.push(Stop { rows: run.rows.len(), answers: run.answered.len() });
                }
            }
            What::Text(_) | What::Gone => {}
        }
    }
    out.retain(|r| !r.rows.is_empty());
    Ok(out)
}

impl Run<'_> {
    /// What the clock of the board had come to at `at` of the computer. The row that took the shortest way says it best.
    fn clock(&self, at: f64) -> f64 {
        let ahead = |(at, seconds, _): &(f64, f64, _)| at - seconds;
        let from = self.rows.partition_point(|r| r.0 < at - NEAR);
        let to = self.rows.partition_point(|r| r.0 <= at + NEAR);
        let near = self.rows[from..to].iter().map(ahead).fold(f64::INFINITY, f64::min);
        let ahead = if near.is_finite() { near } else { ahead(&self.rows[from.min(self.rows.len() - 1)]) };
        // What had been said before it was sent was before, and what is heard next was said soon after, also when one of the two had to wait.
        let next = self.rows.partition_point(|r| r.0 <= at);
        let least = next.checked_sub(1).map_or(0.0, |i| self.rows[i].1);
        let most = self.rows.get(next).map_or(f64::INFINITY, |r| r.1 + ON_ITS_WAY);
        (at - ahead).min(most).max(least)
    }

    /// It has an answer to this order, which may have been said several times.
    fn has_answered(&mut self, send: &str) {
        let of = |bytes: &[u8]| port::told(bytes).1.into_iter().find(|(_, order)| hex(order) == send);
        let since = self.sent[self.arrived..].iter().enumerate();
        let mut all: Vec<_> = since.filter_map(|(i, (_, bytes))| Some((self.arrived + i, of(bytes)?))).collect();
        let Some(last) = all.pop() else { return };
        all.retain(|x| x.1 == last.1);
        let said: Vec<usize> = all.into_iter().chain([last]).map(|x| x.0).collect();
        // It got there at least once: the first is what is certain.
        self.arrived = said[0] + 1;
        self.answered.push(Answered { rows: self.rows.len(), said });
    }

    /// The rows around an answer tell when the board has done it, for it says that at once. Of those that were said the last that was there by then is the one: something on the line has spoiled those
    /// before it, and those behind it came too late to be the first. Which of all it was for each. What the simulated board is told is late by as much as its rows are on their way, for they tell
    /// its clock: without that time in front of the row behind an answer it would do the order only after that row, and never say what was over before the next one.
    fn has_done(&self, all: &mut [(f64, Vec<u8>)]) -> Vec<usize> {
        let one = |a: &Answered| {
            let before = a.rows.checked_sub(1).map_or(0.0, |i| self.rows[i].1);
            let behind = self.rows.get(a.rows).map_or(f64::INFINITY, |r| r.1);
            let done = a.said.iter().copied().rfind(|i| all[*i].0 <= behind).unwrap_or(a.said[0]);
            for i in a.said.iter().copied().filter(|i| *i != done) {
                let bytes = &mut all[i].1;
                *bytes = port::told(bytes).0.map_or_else(Vec::new, port::sign);
            }
            let at = all[done].0.clamp(before, (behind - ON_ITS_WAY).max(before));
            all[done].0 = at;
            // A port keeps the order.
            all[..done].iter_mut().for_each(|x| x.0 = x.0.min(at));
            all[done + 1..].iter_mut().for_each(|x| x.0 = x.0.max(at));
            done
        };
        self.answered.iter().map(one).collect()
    }

    fn last(&self) -> f64 {
        self.rows.last().map_or(0.0, |r| r.1)
    }

    /// All that went to the board, and when it got there by the clock of the board. That clock tells when a sign was late, too: the last one before the board stopped came as long before as it
    /// waits, and everything behind that one only after the stop, for a port keeps the order.
    fn reaches(&self) -> Vec<(f64, Vec<u8>)> {
        let mut all: Vec<_> = self.sent.iter().map(|(at, bytes)| (self.clock(*at), bytes.clone())).collect();
        let done = self.has_done(&mut all);
        let mut added = 0;
        for stop in &self.stopped {
            // Behind the signs that have been put in for the stops before.
            let arrived = done[..stop.answers].last().map_or(0, |i| i + 1 + added);
            let near = &self.rows[stop.rows.saturating_sub(1)..self.rows.len().min(stop.rows + 1)];
            let at = near.iter().map(|r| r.1).sum::<f64>() / near.len() as f64;
            let press = |bytes: &[u8]| port::told(bytes).0;
            let Some(held) = all.iter().take_while(|x| x.0 <= at).filter_map(|x| press(&x.1)).last() else { continue };
            let last = at - SILENCE;
            // The first sign, and each that had certainly been heard, cannot have come later than the last.
            let first = all.iter().position(|x| press(&x.1) == Some(held));
            let begins = all[..arrived].iter().rposition(|x| press(&x.1) == Some(held)).or(first).map_or(0, |i| i + 1);
            for x in &mut all[..begins] {
                x.0 = x.0.min(last);
            }
            let there = all.partition_point(|x| x.0 <= last).max(arrived.min(all.len()));
            for x in &mut all[there..] {
                x.0 = x.0.max(at + LOOK);
            }
            let sign = all.partition_point(|x| x.0 <= last);
            all.insert(sign, (last, port::sign(held)));
            added += 1;
        }
        all.retain(|(_, bytes)| !bytes.is_empty());
        all
    }
}

/// An answer to an order: so many rows came before it, and where in `sent` it was said.
struct Answered {
    rows: usize,
    said: Vec<usize>,
}

/// What the simulated board has said.
#[derive(Default)]
struct Twin {
    names: Vec<String>,
    /// Seconds of its own clock.
    rows: Vec<(f64, Vec<f64>)>,
    restarted: bool,
    /// It had to get into a network first, which takes another time each time.
    joins: bool,
    stopped: usize,
}

impl Twin {
    /// From when on it can be held against the real one.
    fn from(&self) -> f64 {
        self.rows.first().filter(|_| self.joins).map_or(0.0, |r| r.0 - APART)
    }

    /// The least and the most that it has said at about that time. What is `bare`, without a unit, may count or say yes and no.
    fn about(&self, which: usize, seconds: f64, bare: bool) -> Option<(f64, f64)> {
        let (from, to) = (seconds - APART, seconds + APART);
        let first = self.rows.partition_point(|r| r.0 < from);
        let end = self.rows.partition_point(|r| r.0 <= to);
        let inside = self.rows[first..end].iter().map(|r| r.1[which]);
        // Between two rows it goes straight on. But what counts has jumped there, and nobody knows when: it may have been either.
        let between = |at: f64, i: usize| {
            let (a, b) = (self.rows.get(i.checked_sub(1)?)?, self.rows.get(i)?);
            let (x, y) = (a.1[which], b.1[which]);
            let jumps = bare && x.fract() == 0.0 && y.fract() == 0.0;
            let on = x + (y - x) * (at - a.0) / (b.0 - a.0);
            Some(if jumps { [x, y] } else { [on, on] })
        };
        let ends = between(from, first).into_iter().chain(between(to, end)).flatten();
        let all = inside.chain(ends).filter(|v| v.is_finite());
        let (low, high) = all.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| (low.min(v), high.max(v)));
        (low <= high).then_some((low, high))
    }
}

/// Of one name in all runs.
#[derive(Default)]
struct Held {
    unit: String,
    rows: usize,
    /// What the simulated board has nothing for.
    unsaid: usize,
    outside: usize,
    worst: Option<Worst>,
}

#[derive(Clone, Copy)]
struct Worst {
    seconds: f64,
    real: f64,
    simulated: f64,
}

impl Worst {
    fn off(&self) -> f64 {
        self.simulated - self.real
    }
}

struct Judged<'a> {
    name: &'a str,
    held: &'a Held,
    rule: Option<&'a Rule>,
}

impl Judged<'_> {
    fn is_ignored(&self) -> bool {
        self.rule.is_some_and(|r| r.may == May::Ignore)
    }
    fn agrees(&self) -> bool {
        self.is_ignored() || self.held.outside == 0
    }
    fn json(&self) -> Value {
        let Held { unit, rows, unsaid, outside, worst } = self.held;
        let worst = worst.map(|w| json!({ "seconds": w.seconds, "real": w.real, "simulated": w.simulated }));
        json!({ "name": self.name, "unit": unit, "rows": rows, "outside": outside, "not_said": unsaid, "worst": worst,
            "agrees": self.agrees(), "rule": self.rule.map(|r| r.line) })
    }
}

fn may(rules: &[Rule], name: &str) -> May {
    rules.iter().rev().find(|r| fits(&r.name, name)).map_or(May::By(0.0), |r| r.may)
}

fn table(all: &[&Judged]) -> String {
    let width = all.iter().map(|j| j.name.chars().count()).max().unwrap_or(0).max(4);
    let mut out = format!("{:width$}  {:>7}  {:>7}  {:>12}  {:>12}  {:>10}\n", "name", "values", "outside", "simulated", "real", "at");
    for j in all {
        let unit = &j.held.unit;
        let (simulated, real, at) = match &j.held.worst {
            Some(w) => (format!("{:.4} {unit}", w.simulated), format!("{:.4} {unit}", w.real), format!("{:.3} s", w.seconds)),
            None => ("not said".into(), "-".into(), "-".into()),
        };
        let may = if j.agrees() { String::new() } else { j.rule.map_or(May::By(0.0), |r| r.may).words() };
        let _ = writeln!(out, "{:width$}  {:>7}  {:>7}  {simulated:>12}  {real:>12}  {at:>10}{may}", j.name, j.held.rows, j.held.outside);
    }
    out + "(simulated and real where the two are farthest apart)\n"
}

impl Real<'_> {
    pub fn run(self, ctx: &mut Context) -> Done {
        let runs = runs(self.lines)?;
        if runs.is_empty() {
            let help = "its firmware says them with `live_row` of firmware/live, and `nihilo dev --device` writes them down";
            return Err(Diag::error("T014", "the board has said no numbers in this record").help(help).into());
        }
        if self.scenarios.len() > 1 {
            let help = "name the one that does with the simulated board what was done with the real one, or none";
            return Err(Diag::error("T014", "the record of a real board is held against one scenario").help(help).into());
        }
        let scenario = self.scenarios.first().map(String::as_str);
        let names: BTreeSet<&str> = runs.iter().flat_map(|r| r.names).map(|n| n.name.as_str()).collect();
        let (rules, mut found) = rules(self.file, self.tolerances, &names);
        if found.has_errors() {
            return Err(found);
        }
        let mut server = Server::start(ctx, Fidelity::Fast)?;
        let mut held: BTreeMap<&str, Held> = BTreeMap::new();
        let mut told = Vec::new();
        for run in &runs {
            let twin = twin(ctx, &mut server, run, scenario)?;
            said_of(run, &server, &twin, &mut found);
            for (i, name) in run.names.iter().enumerate() {
                let one = held.entry(&name.name).or_default();
                one.unit.clone_from(&name.unit);
                one.holds(run, i, &twin, may(&rules, &name.name));
            }
            let before = run.rows.iter().filter(|r| r.1 < twin.from()).count();
            told.push(json!({ "not_compared": before, "from": run.rows[0].1, "to": run.last(), "from_start": run.from_start, "program": run.program, "orders": run.orders,
                "stopped": run.stopped.len() }));
        }
        let rule = |name: &str| rules.iter().rev().find(|r| fits(&r.name, name));
        let all: Vec<Judged> = held.iter().map(|(name, held)| Judged { name, held, rule: rule(name) }).collect();
        let differ = all.iter().filter(|j| !j.agrees()).count();
        let ignored = all.iter().filter(|j| j.is_ignored()).count();
        let shown: Vec<&Judged> = all.iter().filter(|j| self.all || !j.agrees()).collect();
        let mut text = if shown.is_empty() { String::new() } else { table(&shown) + "\n" };
        for (run, told) in runs.iter().zip(&told) {
            if told["not_compared"] != 0 {
                let what = "numbers from before the simulated board was in its network are not compared";
                let _ = writeln!(text, "{} rows with {what}", told["not_compared"]);
            }
            let since = if run.from_start { "from its start" } else { "not from its start" };
            let _ =
                writeln!(text, "the board from {:.3} s to {:.3} s of its clock, {since}, {} orders", run.rows[0].1, run.last(), run.orders);
        }
        let _ =
            writeln!(text, "{} names of the record: {} agree, {differ} differ, {ignored} ignored", all.len(), all.len() - differ - ignored);
        if self.file.is_empty() {
            let _ = writeln!(text, "nothing may differ, since there is no {TOLERANCES}");
        }
        text += "this is what the program of the board believes: nobody has measured it\n";
        let result = json!({
            "real": all.iter().map(Judged::json).collect::<Vec<_>>(),
            "runs": told,
            "differ": differ,
            "ignored": ignored,
            "measured": false,
        });
        Ok(Outcome { text, result, failed: differ > 0, diags: found, ..Outcome::default() })
    }
}

/// What is not known or not the same, whatever the numbers say.
fn said_of(run: &Run, server: &Server, twin: &Twin, found: &mut Diags) {
    if !run.from_start {
        let what = format!(
            "the board had run for {:.1} s when the record began, and what had been done to it until then is not in it",
            run.rows[0].1
        );
        let help = "reset the board while `nihilo dev --device` runs: then the record has all of it";
        found.push(Diag::warning("T014", what).help(help));
    }
    if !server.programs().any(|(_, sum)| sum == run.program) {
        let what = format!("the board ran the program {:08x}, which is not the one that this source makes", run.program);
        found.push(Diag::warning("T014", what).help("hold the record against the source that the board was flashed from"));
    }
    if twin.restarted {
        let at = twin.rows.last().map_or(0.0, |r| r.0);
        found.push(Diag::warning(
            "T014",
            format!("the simulated board has started anew {at:.3} s after its start, and the real one has not"),
        ));
    }
    if twin.stopped != run.stopped.len() {
        let what = format!(
            "the board has stopped by itself {} times, for a sign that the button is held came too late, and the simulated one {} times",
            run.stopped.len(),
            twin.stopped
        );
        let help = "the signs of the simulated one come when the record says that those of the real one did; where that is wrong the two do other things until the next press";
        found.push(Diag::warning("T014", what).help(help));
    }
}

impl Held {
    fn holds(&mut self, run: &Run, i: usize, twin: &Twin, may: May) {
        let which = twin.names.iter().position(|n| *n == run.names[i].name);
        for (_, seconds, values) in run.rows.iter().filter(|r| r.1 >= twin.from()) {
            let Some(real) = values[i] else { continue };
            self.rows += 1;
            let Some((low, high)) = which.and_then(|w| twin.about(w, *seconds, run.names[i].unit.is_empty())) else {
                self.unsaid += 1;
                self.outside += 1;
                continue;
            };
            let w = Worst { seconds: *seconds, real, simulated: real.clamp(low, high) };
            self.outside += usize::from(!may.allows(w.simulated, real));
            if self.worst.is_none_or(|worst| w.off().abs() > worst.off().abs()) {
                self.worst = Some(w);
            }
        }
    }
}

/// The terminal at which a board says who it is: the one with that program, or the only one there is.
fn terminal(server: &mut Server, program: u32, scenario: Option<&str>) -> Result<PartId, Diag> {
    begins(server, scenario)?;
    let mut boards: BTreeMap<PartId, Board> = BTreeMap::new();
    let mut there = BTreeMap::new();
    while !server.session.has_come(INTRODUCED) {
        server.session.run_until(server.session.now() + LOOK)?;
        for (part, bytes) in server.hears()?.text {
            let board = boards.entry(part).or_insert_with(|| Board::new(Vec::new()));
            board.hears(server.session.now(), &bytes);
            for n in board.news() {
                if let News::Here { program: it, .. } = n {
                    if it == program {
                        return Ok(part);
                    }
                    there.insert(part, it);
                }
            }
        }
    }
    match there.keys().collect::<Vec<_>>()[..] {
        [one] => Ok(*one),
        [] => {
            let what = format!("no simulated board has said within {INTRODUCED} s who it is");
            Err(Diag::error("T014", what)
                .help("the port of its firmware/live goes to a `Terminal`; name a scenario that gives it its supply"))
        }
        _ => {
            let all: Vec<_> = there.keys().map(|p| server.path(*p)).collect();
            let what = format!("none of the simulated boards at {} runs the program of the record", all.join(", "));
            Err(Diag::error("T014", what).help("hold the record against the source that the board was flashed from"))
        }
    }
}

fn begins(server: &mut Server, scenario: Option<&str>) -> Result<(), Diag> {
    server.begin_anew()?;
    if let Some(name) = scenario {
        server.plays(name)?;
    }
    // Whoever has written the record was connected.
    for part in server.session.terminals() {
        if live::is_called(&server.design, part) {
            live::call(&mut server.session, part, true)?;
        }
    }
    Ok(())
}

/// A simulated board from its start, that gets each byte when the clock of the real one was where its own is.
fn twin(ctx: &mut Context, server: &mut Server, run: &Run, scenario: Option<&str>) -> Result<Twin, Diag> {
    let part = terminal(server, run.program, scenario)?;
    begins(server, scenario)?;
    let mut board = Board::new(Vec::new());
    let mut twin = Twin { joins: live::is_called(&server.design, part), ..Twin::default() };
    let mut sent = run.reaches().into_iter().peekable();
    // By so much the time of the simulation is ahead of the clock of its board.
    let mut ahead = f64::INFINITY;
    let mut tells = TELLS;
    loop {
        let now = server.session.now();
        let since = if ahead.is_finite() { ahead } else { 0.0 };
        if now - since > run.last() + APART || twin.restarted {
            return Ok(twin);
        }
        if ctx.cancelled() {
            return Err(Diag::error("T011", "interrupted"));
        }
        if now >= tells {
            tells += TELLS;
            (ctx.progress)(&format!("simulated {now:.0} s of {:.0} s", run.last() + since));
        }
        while let Some((_, bytes)) = sent.next_if(|(at, _)| server.session.has_come(at + since)) {
            server.session.send(None, part, &bytes)?;
            if let Some(press) = port::told(&bytes).0 {
                board.sees_held(server.session.now(), press);
            }
        }
        let next = sent.peek().map_or(f64::INFINITY, |(at, _)| at + since).min(now + LOOK);
        server.session.run_until(next)?;
        let now = server.session.now();
        board.hears(now, server.hears()?.text.get(&part).map_or(&[], Vec::as_slice));
        for n in board.news() {
            match n {
                News::Here { channels, .. } => twin.names = channels.into_iter().map(|c| c.name).collect(),
                News::Row { seconds, values } => {
                    ahead = ahead.min(now - seconds);
                    twin.rows.push((seconds, values));
                }
                News::Restarted => twin.restarted = true,
                News::Stopped => twin.stopped += 1,
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(at: f64, what: What) -> Line {
        Line { at, what }
    }
    fn here(starts: bool) -> What {
        What::Here { program: 7, right: true, starts, channels: vec![Name { name: "a".into(), unit: String::new() }] }
    }
    fn row(seconds: f64) -> What {
        What::Row { seconds, values: vec![Some(1.0)] }
    }

    #[test]
    fn a_record_has_as_many_runs_as_starts() {
        let sent = || What::Sent("3f".into());
        let lines = [
            line(0.0, sent()),
            line(0.1, here(false)),
            line(0.2, row(9.0)),
            // The cable was pulled, and the board has gone on.
            line(1.0, What::Gone),
            line(1.5, here(false)),
            line(1.6, row(10.4)),
            line(2.0, What::Restarted),
            line(2.1, sent()),
            line(2.2, here(false)),
            line(2.3, row(0.1)),
            line(2.4, What::Order { send: "31".into(), numbers: None, taken: Some(true) }),
            line(2.4, What::Order { send: "31".into(), numbers: None, taken: Some(false) }),
            line(3.0, What::Gone),
            line(3.5, here(true)),
            line(3.6, row(0.2)),
            // A start of which nobody has heard.
            line(4.0, What::Gone),
            line(4.5, here(false)),
            line(4.6, row(0.1)),
        ];
        let runs = runs(&lines).unwrap();
        let told: Vec<_> = runs.iter().map(|r| (r.from_start, r.rows.len(), r.sent.len(), r.orders)).collect();
        assert_eq!(told, [(false, 2, 1, 0), (true, 1, 1, 1), (true, 1, 0, 0), (false, 1, 0, 0)]);
        assert!(super::runs(&[line(0.0, What::Sent("3".into()))]).is_err());
    }

    /// It is one, and the simulated board does it when the real one has: at the last if the first was spoiled, at the first if only the answer was late.
    #[test]
    fn an_order_that_was_said_again_is_one() {
        let order = |number, sign: bool| {
            let mut all = if sign { port::sign(1) } else { Vec::new() };
            all.extend(port::framed(&[b'O', number, b'1']));
            all
        };
        let said = |at: f64, bytes: &[u8]| line(at, What::Sent(hex(bytes)));
        let answer = |at: f64, taken| line(at, What::Order { send: "31".into(), numbers: None, taken });
        let told = |seconds: f64| line(1.0 + seconds, row(seconds));
        let start = || {
            vec![line(1.0, here(true)), told(0.1), said(1.12, &order(1, false)), answer(1.13, None), told(0.29), said(1.3, &order(2, true))]
        };
        let reaches = |mut lines: Vec<Line>, more: Vec<Line>, wanted: &[(f64, Vec<u8>)]| {
            lines.extend(more);
            let runs = runs(&lines).unwrap();
            let got = runs[0].reaches();
            let near = got.iter().zip(wanted).all(|(a, b)| (a.0 - b.0).abs() < 0.011 && a.1 == b.1);
            assert!(runs[0].orders == 1 && got.len() == wanted.len() && near, "{got:x?}");
        };
        let (sign, first, again) = (port::sign(1), order(2, true), order(2, false));

        let more = vec![told(0.31), said(1.4, &sign), told(0.41), told(0.49), said(1.5, &again), answer(1.505, Some(true)), told(0.51)];
        reaches(start(), more, &[(0.12, order(1, false)), (0.3, sign.clone()), (0.4, sign.clone()), (0.5, again.clone())]);

        // The computer was busy, and hears only at 1.52 what has been said since 0.3.
        let late = |seconds| line(1.52, row(seconds));
        let more = vec![said(1.4, &sign), said(1.5, &again), answer(1.52, Some(true)), late(0.31), late(0.41), late(0.51), told(0.55)];
        let runs_on = [(0.12, order(1, false)), (0.3, first), (0.32, sign)];
        reaches(start(), more, &runs_on);
    }

    /// The button is let go once the board has said that it is done. The order has to be there before that row, the other behind it.
    #[test]
    fn what_is_answered_before_a_row_is_there_before_it() {
        let said = |at: f64, bytes: &[u8]| line(at, What::Sent(hex(bytes)));
        let told = |seconds: f64| line(1.0 + seconds, row(seconds));
        let (order, lets_go) = (port::framed(&[b'O', 1, b'1']), port::framed(b"X"));
        // By the clock of a computer that was busy the order went out 1 ms before the row, or behind it.
        for sent in [1.36, 1.399, 1.4] {
            let lines = [
                line(1.0, here(true)),
                told(0.3),
                told(0.35),
                said(sent, &order),
                line(1.4, What::Order { send: "31".into(), numbers: None, taken: Some(true) }),
                told(0.4),
                said(1.401, &lets_go),
                told(0.45),
            ];
            let runs = runs(&lines).unwrap();
            let got: Vec<f64> = runs[0].reaches().iter().map(|x| x.0).collect();
            assert!(got.len() == 2 && (0.35..=0.4 - ON_ITS_WAY + 1e-9).contains(&got[0]) && got[1] >= 0.4, "{sent}: {got:?}");
        }
    }

    /// A sign went out with an order that was answered 0.297 s before the stop. The last one that the board heard came 0.3 s before it, so that one was no later.
    #[test]
    fn no_sign_came_later_than_the_last_before_a_stop() {
        let (sign, order) = (port::sign(1), port::framed(&[b'O', 1, b'1']));
        let said = |at: f64, bytes: &[u8]| line(at, What::Sent(hex(bytes)));
        let told = |seconds: f64| line(1.0 + seconds, row(seconds));
        let both = [&order[..], &sign].concat();
        let mut lines = vec![line(1.0, here(true)), told(0.1), said(1.11, &sign), told(0.4), said(1.407, &both)];
        lines.extend([
            line(1.408, What::Order { send: "31".into(), numbers: None, taken: Some(true) }),
            told(0.41),
            told(0.7),
            line(1.705, What::Stopped),
        ]);
        lines.extend([told(0.71), said(1.72, &sign), told(0.8)]);
        let runs = runs(&lines).unwrap();
        let got = runs[0].reaches();
        let before: Vec<f64> = got.iter().filter(|x| x.0 < 0.705 && port::told(&x.1).0.is_some()).map(|x| x.0).collect();
        assert!(before.iter().all(|at| *at <= 0.705 - SILENCE + 1e-9) && before.len() == 3 && got.last().unwrap().0 >= 0.71, "{got:x?}");
    }

    #[test]
    fn when_something_got_there() {
        let run = |rows: &[(f64, f64)]| Run { rows: rows.iter().map(|(at, s)| (*at, *s, &[][..])).collect(), ..Run::default() };
        let is = |r: &Run, at: f64, wanted: f64| assert!((r.clock(at) - wanted).abs() < 1e-9, "{at}: {}", r.clock(at));
        // The second row came by the shortest way.
        let r = run(&[(5.03, 1.0), (5.11, 1.1), (5.23, 1.2), (5.34, 1.3)]);
        is(&r, 5.15, 1.14);
        is(&r, 5.0, 0.99);
        is(&r, 9.0, 4.96);
        // The board stood still from 5.11 to 5.5, and nothing got to it until then.
        let r = run(&[(5.01, 1.0), (5.11, 1.1), (5.5, 1.11), (5.51, 1.2), (5.52, 1.3)]);
        is(&r, 5.3, 1.13);
        // This computer did, and the row had been waiting for it.
        let r = run(&[(5.01, 1.0), (5.5, 1.1), (5.5, 1.48), (5.52, 1.5)]);
        is(&r, 5.5, 1.49);
    }

    #[test]
    fn what_was_said_at_about_that_time() {
        let twin = Twin { names: vec!["a".into()], rows: vec![(1.0, vec![0.0]), (2.0, vec![10.0]), (2.02, vec![-1.0])], ..Twin::default() };
        let near = |at: f64, low: f64, high: f64| {
            let (l, h) = twin.about(0, at, false).unwrap();
            assert!((l - low).abs() < 1e-9 && (h - high).abs() < 1e-9, "{at}: {l} {h}");
        };
        near(1.5, 4.5, 5.5);
        near(1.96, 4.5, 10.0);
        near(2.065, -1.0, 1.75);
        near(0.96, 0.0, 0.1);
        assert!(twin.about(0, 2.08, false).is_none() && twin.about(0, 0.9, false).is_none());
    }

    /// A row each 0.05 s, and an order that one board has done just before its row and the other just after: the count of that one is in a row which comes 1 us too late for what may lie between the two.
    #[test]
    fn a_count_has_no_value_between_two() {
        let twin = |to: f64| Twin {
            names: vec!["orders".into()],
            rows: vec![(0.950175, vec![3.0]), (1.000174, vec![3.0]), (1.050175, vec![to]), (1.100175, vec![to])],
            ..Twin::default()
        };
        assert_eq!(twin(4.0).about(0, 1.000174, true), Some((3.0, 4.0)));
        // An order that never came is still missed, and one that came a row earlier is known to have been there.
        assert_eq!(twin(3.0).about(0, 1.000174, true), Some((3.0, 3.0)));
        assert_eq!(twin(4.0).about(0, 1.150174, true), Some((4.0, 4.0)));
        // A temperature without its unit goes straight on.
        assert_eq!(twin(4.5).about(0, 1.000174, true).map(|(_, high)| high < 4.5), Some(true));
    }
}
