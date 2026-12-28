//! Who is joined to whom in a machine, in one picture, and the steps in which its boards are fixed and its cables plugged in. Boards of a kind
//! are one step, and of a long line only its ends are drawn.

use crate::prints::File;
use crate::steps::escaped;
use crate::words::Words;
use crate::{board_picture, cables, labels};
use nihilo_ir::machine::{CableEnd, Held, Machine, UnitId};
use nihilo_ir::{Design, Face, Layout, PartId, PinRef};
use std::collections::BTreeSet;
use std::fmt::Write as _;

pub const PAGE: &str = "wiring.html";

/// Boards in a row from which on only the first and the last are drawn.
const LONG: usize = 4;
const PICTURE_PIXELS: f64 = 700.0;

/// One side of a board, with what somebody has to find on it.
pub struct Side {
    png: Vec<u8>,
    /// `J1`, and where it is, in hundredths of the picture from the left and from above.
    marks: Vec<(String, f64, f64)>,
}

/// The sides of a board on which something is plugged in or set.
pub fn sides(m: &Machine, design: usize, d: &Design, l: &Layout) -> Vec<Side> {
    let mut wanted: BTreeSet<PartId> = labels::settings(m, design).into_iter().map(|(part, _)| part).collect();
    wanted
        .extend(m.cables.iter().flat_map(|c| [&c.from, &c.to]).filter(|end| m.units[end.unit].design == design).flat_map(|end| &end.parts));
    let scale = board_picture::scale_for(d, PICTURE_PIXELS);
    let side = |face: Face| {
        let mut marks: Vec<(String, f64, f64)> = wanted
            .iter()
            .filter_map(|part| Some((d.parts[*part].refdes.clone(), l.placement(*part).filter(|p| p.face == face)?)))
            .map(|(name, p)| {
                let (x, y) = board_picture::share(d, face, (p.x_mm, p.y_mm));
                (name, x * 100.0, y * 100.0)
            })
            .collect();
        marks.sort_by_key(|m| labels::natural(&m.0));
        (!marks.is_empty()).then(|| Side { png: board_picture::board(d, l, face, scale, true), marks })
    };
    [Face::Top, Face::Bottom].into_iter().filter_map(side).collect()
}

/// Boards of one kind, each joined to the next by a cable of one kind; or one alone.
struct Run {
    units: Vec<UnitId>,
    /// Between them: one fewer.
    cables: Vec<usize>,
}

/// What stands before the last stroke: `row1` of `row1/tile3`.
fn within(name: &str) -> &str {
    name.rsplit_once('/').map_or("", |(a, _)| a)
}

fn runs(m: &Machine) -> Vec<Run> {
    let kinds = cables::kind_of(m);
    let ends = |c: usize| (&m.cables[c].from, &m.cables[c].to);
    let mut at: Vec<Vec<usize>> = vec![Vec::new(); m.units.len()];
    for c in 0..m.cables.len() {
        let (a, b) = ends(c);
        at[a.unit].push(c);
        at[b.unit].push(c);
    }
    // Whoever has more than two would hide the others in the middle of a run.
    let next = |from: UnitId, came: usize| {
        let c = *at[from].iter().find(|c| **c != came).filter(|_| at[from].len() == 2)?;
        Some(c)
    };
    let other = |c: usize, from: UnitId| if ends(c).0.unit == from { ends(c).1.unit } else { ends(c).0.unit };
    let alike = |a: UnitId, b: UnitId| m.units[a].design == m.units[b].design && within(&m.units[a].name) == within(&m.units[b].name);
    // From one socket to another, seen from the unit that is left.
    let way = |c: usize, from: UnitId| {
        let (a, b) = ends(c);
        if a.unit == from { (kinds[c], &a.parts, &b.parts) } else { (kinds[c], &b.parts, &a.parts) }
    };
    let mut done = vec![false; m.units.len()];
    let mut out = Vec::new();
    for first in 0..m.units.len() {
        if done[first] {
            continue;
        }
        let mut best: Option<Run> = None;
        for start in at[first].iter().copied() {
            // To the end of what is alike, and from there back over all of it.
            let walk = |from: UnitId, by: usize| {
                let mut run = Run { units: vec![from], cables: Vec::new() };
                let (mut here, mut c, is) = (from, by, way(by, from));
                loop {
                    let to = other(c, here);
                    if way(c, here) != is || !alike(here, to) || run.units.contains(&to) || done[to] {
                        return run;
                    }
                    run.units.push(to);
                    run.cables.push(c);
                    here = to;
                    match next(here, c) {
                        Some(more) => c = more,
                        None => return run,
                    }
                }
            };
            let run = walk(first, start);
            let run = match (run.units.last(), run.cables.last()) {
                (Some(last), Some(c)) => walk(*last, *c),
                _ => run,
            };
            if run.units.len() >= LONG && best.as_ref().is_none_or(|b| b.units.len() < run.units.len()) {
                best = Some(run);
            }
        }
        let mut run = best.unwrap_or(Run { units: vec![first], cables: Vec::new() });
        // In the order of the source.
        if run.units.first() > run.units.last() {
            run.units.reverse();
            run.cables.reverse();
        }
        run.units.iter().for_each(|u| done[*u] = true);
        out.push(run);
    }
    out
}

/// `tile1 to tile30, spur1`: what counts up is said by its ends.
fn listed<'a>(names: impl Iterator<Item = &'a str>, words: &Words) -> String {
    let split = |name: &str| {
        let digits = name.len() - name.chars().rev().take_while(char::is_ascii_digit).count();
        (name[..digits].to_string(), name[digits..].to_string())
    };
    let mut groups: Vec<(String, u64, Vec<&str>)> = Vec::new();
    for name in names {
        let (stem, number) = split(name);
        // `a07` is no neighbour of `a8`, and a name longer than any count is none.
        let n = number.parse::<u64>().ok().filter(|n| n.to_string() == number);
        match (groups.last_mut(), n) {
            (Some((s, last, all)), Some(n)) if *s == stem && last.checked_add(1) == Some(n) => {
                *last = n;
                all.push(name);
            }
            (_, Some(n)) => groups.push((stem, n, vec![name])),
            (_, None) => groups.push((name.into(), u64::MAX, vec![name])),
        }
    }
    let one = |all: &Vec<&str>| match &all[..] {
        [one] => one.to_string(),
        [first, .., last] => words.fill("{first} to {last}", &[("first", first), ("last", last)]),
        [] => String::new(),
    };
    groups.iter().map(|g| one(&g.2)).collect::<Vec<_>>().join(", ")
}

fn millimetres(v: f64) -> String {
    ((v * 10.0).round() / 10.0 + 0.0).to_string()
}

/// The whole picture as it is drawn from above to below.
struct Drawing<'a> {
    m: &'a Machine,
    words: &'a Words,
    runs: Vec<Run>,
    /// Which run a unit is in.
    of: Vec<usize>,
    drawn: Vec<bool>,
    used: Vec<bool>,
    svg: String,
    y: f64,
    wide: f64,
}

const LEFT: f64 = 14.0;
const STEP: f64 = 46.0;
const BOX: f64 = 40.0;
const LINE: f64 = 17.0;

impl Drawing<'_> {
    fn text(&mut self, x: f64, y: f64, class: &str, text: &str) {
        let _ = write!(self.svg, "<text x=\"{x}\" y=\"{y}\" class=\"{class}\">{}</text>", escaped(text));
        // Wide enough for any letter of the page, a sign of Chinese twice as much.
        let signs: f64 = text.chars().map(|c| if c.is_ascii() { 8.0 } else { 15.0 }).sum();
        self.wide = self.wide.max(x + signs + 8.0);
    }

    fn line(&mut self, from: (f64, f64), to: (f64, f64), dashed: bool) {
        let dash = if dashed { " stroke-dasharray=\"3 5\"" } else { "" };
        let _ = write!(self.svg, "<path d=\"M{} {}V{}H{}\"{dash}/>", from.0, from.1, to.1, to.0);
    }

    fn unit(&mut self, unit: UnitId, x: f64) {
        let (name, device) = (&self.m.units[unit].name, &self.m.places[self.m.units[unit].design]);
        let signs = name.chars().count().max(device.chars().count()) as f64;
        let _ = write!(self.svg, "<rect x=\"{x}\" y=\"{}\" width=\"{}\" height=\"{BOX}\" rx=\"4\"/>", self.y, signs * 9.0 + 20.0);
        let y = self.y;
        self.text(x + 10.0, y + 17.0, "name", &name.clone());
        self.text(x + 10.0, y + 33.0, "device", &device.clone());
        self.y += BOX;
    }

    /// The cable between two boards, seen from the first.
    fn cable(&self, c: usize, from: UnitId) -> String {
        let cable = &self.m.cables[c];
        let (a, b) = if cable.from.unit == from { (&cable.from, &cable.to) } else { (&cable.to, &cable.from) };
        let with = [
            ("cable", &*cable.name),
            ("length", &*millimetres(cable.length_mm)),
            ("from", &*labels::socket(self.m, a)),
            ("to", &*labels::socket(self.m, b)),
        ];
        self.words.fill("{cable}, {length} mm: {from} to {to}", &with)
    }

    /// A run and all that hangs on it. `enters` is the unit by which it is reached.
    fn run(&mut self, run: usize, enters: Option<UnitId>, x: f64) {
        self.drawn[run] = true;
        let Run { mut units, mut cables } = std::mem::replace(&mut self.runs[run], Run { units: Vec::new(), cables: Vec::new() });
        if units.len() > 1 && enters.is_some() && enters == units.last().copied() {
            units.reverse();
            cables.reverse();
        }
        cables.iter().for_each(|c| self.used[*c] = true);
        let Some((&first, &last)) = units.first().zip(units.last()) else { return };
        self.unit(first, x);
        if units.len() > 1 {
            let top = self.y;
            // What hangs on the first of them stands beside what follows it.
            let between = units[1..units.len() - 1].iter().map(|u| self.m.units[*u].name.as_str());
            let mut inner: Vec<&str> = between.collect();
            let mut own: Vec<&str> = cables.iter().map(|c| self.m.cables[*c].name.as_str()).collect();
            // Counted up, whichever way it is drawn.
            if units.first() > units.last() {
                inner.reverse();
                own.reverse();
            }
            let (n, k) = (inner.len().to_string(), own.len().to_string());
            let (boards, names) = (listed(inner.into_iter(), self.words), listed(own.into_iter(), self.words));
            let c = &self.m.cables[cables[0]];
            let (a, b) = if c.from.unit == first { (&c.from, &c.to) } else { (&c.to, &c.from) };
            let with = [
                ("n", &*k),
                ("cables", &*names),
                ("length", &*millimetres(c.length_mm)),
                ("from", &*labels::socket(self.m, a)),
                ("to", &*labels::socket(self.m, b)),
            ];
            let each = self.words.fill("{n} cables {cables}, {length} mm each: {from} to {to} of the next", &with);
            let more = self.words.fill("{n} more: {boards}", &[("n", &n), ("boards", &boards)]);
            self.text(x + 24.0, top + LINE + 4.0, "cable", &more);
            self.text(x + 24.0, top + 2.0 * LINE + 4.0, "cable", &each);
            self.y = top + 3.0 * LINE + 2.0;
            self.line((x + 10.0, top), (x + 10.0, self.y), true);
            self.unit(last, x);
        }
        // Who hangs on it, each with all cables that lead there.
        let ends: Vec<UnitId> = if first == last { vec![last] } else { vec![first, last] };
        let mut others: Vec<(UnitId, UnitId, Vec<usize>)> = Vec::new();
        for (c, cable) in self.m.cables.iter().enumerate().filter(|(c, _)| !self.used[*c]) {
            for (here, there) in [(cable.from.unit, cable.to.unit), (cable.to.unit, cable.from.unit)] {
                if ends.contains(&here) {
                    match others.iter_mut().find(|o| (o.0, o.1) == (here, there)) {
                        Some(o) if !o.2.contains(&c) => o.2.push(c),
                        Some(_) => {}
                        None => others.push((here, there, vec![c])),
                    }
                }
            }
        }
        let bottom = self.y;
        // A line goes straight on. Where it branches, each branch stands further in.
        let straight = others.len() == 1 && others[0].0 == last;
        for (here, there, all) in others {
            let all: Vec<usize> = all.into_iter().filter(|c| !self.used[*c]).collect();
            if all.is_empty() {
                continue;
            }
            all.iter().for_each(|c| self.used[*c] = true);
            let to = self.of[there];
            let inside = if straight { x } else { x + STEP };
            let from = if here == last { String::new() } else { format!("{} ", self.m.units[here].name) };
            for c in &all {
                self.y += LINE;
                let text = format!("{from}{}", self.cable(*c, here));
                let (at, y) = (if straight { x + 24.0 } else { inside }, self.y + 2.0);
                self.text(at, y, "cable", &text);
            }
            self.y += 9.0;
            if self.drawn[to] {
                // It closes a ring: no second box for the same board.
                let text = self.words.fill("goes to {board}, which is drawn above", &[("board", &self.m.units[there].name)]);
                self.y += 10.0;
                let y = self.y;
                self.line((x + 10.0, bottom), (inside + 10.0, y - 4.0), false);
                self.text(inside + 14.0, y, "cable", &text);
                self.y += 6.0;
            } else {
                let y = if straight { self.y } else { self.y + BOX / 2.0 };
                self.line((x + 10.0, bottom), (if straight { x + 10.0 } else { inside }, y), false);
                self.run(to, Some(there), inside);
            }
        }
    }
}

/// None if nothing is joined to anything.
fn picture(m: &Machine, words: &Words) -> Option<String> {
    if m.cables.is_empty() {
        return None;
    }
    let runs = runs(m);
    let mut of = vec![0; m.units.len()];
    runs.iter().enumerate().for_each(|(i, r)| r.units.iter().for_each(|u| of[*u] = i));
    // To how many others each is joined.
    let mut joined: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); runs.len()];
    for c in &m.cables {
        let (a, b) = (of[c.from.unit], of[c.to.unit]);
        if a != b {
            joined[a].insert(b);
            joined[b].insert(a);
        }
    }
    // A star is drawn from its middle, a line from its end.
    let mut order: Vec<usize> = (0..runs.len()).filter(|r| !joined[*r].is_empty() || !runs[*r].cables.is_empty()).collect();
    let most = joined.iter().map(BTreeSet::len).max().unwrap_or_default();
    order.sort_by_key(|r| if most > 2 { most - joined[*r].len() } else { joined[*r].len() });
    let count = (runs.len(), m.cables.len());
    let mut d =
        Drawing { m, words, runs, of, drawn: vec![false; count.0], used: vec![false; count.1], svg: String::new(), y: 10.0, wide: 0.0 };
    for r in order {
        if !d.drawn[r] {
            d.run(r, None, LEFT);
            d.y += 24.0;
        }
    }
    let (wide, high) = (d.wide.ceil(), d.y.ceil());
    Some(format!("<svg viewBox=\"0 0 {wide} {high}\" style=\"width:{wide}px\" role=\"img\">{}</svg>", d.svg))
}

/// The page, with a table also in its language; `boards` has the pictures by design, as far as somebody has laid them out.
pub fn files(m: &Machine, boards: &[Vec<Side>], english: &Words, other: Option<&Words>) -> Vec<File> {
    if !labels::wanted(m) {
        return Vec::new();
    }
    let own = other.map(|w| (format!("wiring.{}.html", w.lang), page(m, boards, w).into_bytes()));
    [(PAGE.to_string(), page(m, boards, english).into_bytes())].into_iter().chain(own).collect()
}

fn page(m: &Machine, boards: &[Vec<Side>], words: &Words) -> String {
    const LOOKS: &str = "@page{size:A4;margin:12mm}body{font:16px/1.45 system-ui,sans-serif;color:#000;background:#fff;max-width:900px;margin:0 auto;padding:12px}\
                         svg{max-width:100%;max-height:260mm;height:auto}svg rect{fill:#fff;stroke:#000;stroke-width:1.5}svg path{fill:none;stroke:#000;stroke-width:1.5}\
                         svg text{font:13px system-ui,sans-serif}svg .name{font-weight:700;font-size:15px}figure{margin:1.4em 0;break-inside:avoid;border-top:2px solid #000;padding-top:.6em}\
                         figure.long{break-inside:auto}figcaption p{margin:.4em 0 0;overflow-wrap:anywhere}figcaption b{font-size:1.2em;margin-right:.4em}label{float:right}input{width:22px;height:22px}\
                         .board{position:relative;display:inline-block;max-width:420px;margin:0 8px 8px 0}.board img{display:block;width:100%}\
                         .mark{position:absolute;transform:translate(-50%,-50%);background:#fff;border:2px solid #000;border-radius:9px;padding:0 6px;font-weight:700}";
    words.at("wiring");
    let say = |s: &str| escaped(&words.say(s));
    let title = escaped(&words.fill("Wiring of {what}", &[("what", &m.name)]));
    let mut s = format!(
        "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>{title}</title><style>{LOOKS}</style></head><body>\n<h1>{title}</h1>\n",
        words.lang
    );
    if let Some(svg) = picture(m, words) {
        let _ = writeln!(s, "{svg}");
    }
    let _ = writeln!(s, "<h2>{}</h2>", say("Steps"));
    let mut steps: Vec<(String, Vec<String>)> = Vec::new();
    for design in 0..m.designs.len() {
        let mut units: Vec<&nihilo_ir::machine::Unit> = m.units.iter().filter(|u| u.design == design).collect();
        // So that what counts up stands together, however the machine is nested.
        units.sort_by_key(|u| labels::natural(&u.name));
        if units.is_empty() {
            continue;
        }
        let pictures = boards.get(design).map(|all| all.iter().map(shown).collect::<String>()).unwrap_or_default();
        steps.push((pictures, board(m, design, &units, words)));
    }
    for all in cables::kinds_of(m) {
        steps.push((String::new(), plugging(m, &all, words)));
    }
    for (i, (pictures, told)) in steps.iter().enumerate() {
        let told: String = told.iter().map(|t| format!("<p>{}</p>", escaped(t))).collect();
        let long = if told.len() > 3000 { " class=\"long\"" } else { "" };
        let _ = writeln!(
            s,
            "<figure{long}>{pictures}<figcaption><label><input type=\"checkbox\" aria-label=\"{}\"></label><b>{}</b>{told}</figcaption></figure>",
            say("done"),
            i + 1
        );
    }
    s + "</body></html>\n"
}

fn shown(side: &Side) -> String {
    let marks: String = side
        .marks
        .iter()
        .map(|(name, x, y)| format!("<span style=\"left:{x:.1}%;top:{y:.1}%\" class=\"mark\">{}</span>", escaped(name)))
        .collect();
    format!("<div class=\"board\"><img alt=\"\" src=\"data:image/png;base64,{}\">{marks}</div>", nihilo_ir::base64::encode(&side.png))
}

/// What is done to every board of this design.
fn board(m: &Machine, design: usize, units: &[&nihilo_ir::machine::Unit], words: &Words) -> Vec<String> {
    let d = &m.designs[design];
    let names = listed(units.iter().map(|u| u.name.as_str()), words);
    let n = units.len().to_string();
    let with = [("n", &*n), ("boards", &*names), ("device", &*m.places[design])];
    let first =
        if units.len() == 1 { "Take the board {boards} ({device})." } else { "With each of these {n} boards: {boards} ({device}):" };
    let mut out = vec![words.fill(first, &with)];
    out.push(words.say("Stick its label on it. The label says where it goes."));
    if !d.firmware.is_empty() {
        out.push(words.say("Its firmware has to be in it: order.md says which file."));
    }
    let set: Vec<String> = labels::settings(m, design).iter().map(|(part, _)| labels::part(d, *part)).collect();
    if !set.is_empty() {
        out.push(words.fill("Set {switches} as the label says.", &[("switches", &set.join(", "))]));
    }
    // What each solid holds, in the order of the boards.
    let mut held: Vec<(&Held, Vec<&str>)> = Vec::new();
    for u in units {
        let Some(h) = &u.held else { continue };
        match held.iter_mut().find(|(of, _)| *of == h) {
            Some((_, names)) => names.push(&u.name),
            None => held.push((h, vec![&u.name])),
        }
    }
    let by_all = held.len() == 1 && held[0].1.len() == units.len();
    for (h, names) in &held {
        let part = words.say(&h.called);
        let mut told = if by_all {
            words.fill("Put it in its place, where it is held by: {part}.", &[("part", &part)])
        } else {
            let boards = listed(names.iter().copied(), words);
            words.fill("Put {boards} in place, where this holds it: {part}.", &[("boards", &boards), ("part", &part)])
        };
        if !h.how.is_empty() {
            told += " ";
            told += &words.tell(&h.how);
        }
        out.push(told);
    }
    if units.iter().any(|u| u.mount.is_some() && u.held.is_none()) {
        out.push(match crate::frame::holes(d).as_str() {
            "" => words.say("Fix it in its place. It has no holes for screws, and nobody has said what holds it."),
            some => words.fill("Fix it in its place with {screws}, as long as what lies below asks.", &[("screws", some)]),
        });
    }
    out
}

/// All cables of one kind. What follows one another is said once.
fn plugging(m: &Machine, all: &[usize], words: &Words) -> Vec<String> {
    let c = &m.cables[all[0]];
    let with = [("n", &*all.len().to_string()), ("length", &*millimetres(c.length_mm))];
    let (from, to) = (cables::is_soldered(m, &c.from), cables::is_soldered(m, &c.to));
    let first = match (from && to, from || to, all.len()) {
        (true, _, 1) => "Solder in {n} cable of {length} mm.",
        (true, ..) => "Solder in {n} cables of {length} mm.",
        (_, true, 1) => "Solder {n} cable of {length} mm at one end and plug it in at the other.",
        (_, true, _) => "Solder {n} cables of {length} mm at one end and plug them in at the other.",
        (.., 1) => "Plug in {n} cable of {length} mm.",
        _ => "Plug in {n} cables of {length} mm.",
    };
    let mut out = vec![words.fill(first, &with)];
    let mut i = 0;
    while i < all.len() {
        let first = &m.cables[all[i]];
        let mut last = i;
        // Each begins where the one before ends, with the same sockets.
        while let Some(next) = all.get(last + 1).map(|c| &m.cables[*c]) {
            let here = &m.cables[all[last]];
            if (next.from.unit, &next.from.parts, &next.to.parts) != (here.to.unit, &first.from.parts, &first.to.parts) {
                break;
            }
            last += 1;
        }
        let names = listed(all[i..=last].iter().map(|c| m.cables[*c].name.as_str()), words);
        let unit = |u: UnitId| m.units[u].name.as_str();
        let (from, to) = (labels::socket(m, &first.from), labels::socket(m, &first.to));
        let with = [
            ("cables", &*names),
            ("from", &*from),
            ("a", unit(first.from.unit)),
            ("to", &*to),
            ("b", unit(first.to.unit)),
            ("end", unit(m.cables[all[last]].to.unit)),
        ];
        let text = if last == i {
            "{cables}: from {from} of {a} to {to} of {b}."
        } else {
            "{cables}: from {from} of {a} to {to} of {b}, and so on up to {end}."
        };
        out.push(words.fill(text, &with[..if last == i { 5 } else { 6 }]));
        i = last + 1;
    }
    // A plug goes in one way only. Of a hole somebody has to know which wire it takes.
    if from || to {
        let at = |end: &CableEnd, p: PinRef| {
            let d = m.design(end.unit);
            format!("{}.{}", d.parts[p.part].refdes, d.def(p.part).pins[p.pin].name)
        };
        let wires: Vec<String> = c.wires.iter().map(|w| format!("{} - {}", at(&c.from, w.from), at(&c.to, w.to))).collect();
        out.push(words.fill("Each wire has its own hole: {wires}.", &[("wires", &wires.join(", "))]));
    }
    out
}
