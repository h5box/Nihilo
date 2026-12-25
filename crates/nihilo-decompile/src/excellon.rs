//! Reads drill files in the formats Excellon 1 and 2 and what programs made of them.

use crate::geometry::{arc, points};
use crate::gerber::Problem;
use crate::inner::Span;
use nihilo_geom::Point;
use nihilo_geom::exact::Edge;
use nihilo_ir::math::Exact as _;
use std::collections::BTreeMap;

const MAX_HOLES: usize = 200_000;

/// A round hole, or a slot between two points.
#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    pub from: Point,
    pub to: Point,
    pub diameter: f64,
    /// None: the file does not say.
    pub plated: Option<bool>,
    /// `ViaDrill`, `ComponentDrill`
    pub function: Option<String>,
    pub span: Span,
}

/// How numbers without a decimal point are meant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Format {
    /// Millimetres per unit.
    pub mm: f64,
    /// Digits before and after the point.
    pub whole: usize,
    pub fraction: usize,
    /// Zeros at the end are left out, otherwise those at the beginning.
    pub trailing_omitted: bool,
}

#[derive(Clone, Debug)]
pub struct Drill {
    pub holes: Vec<Hole>,
    pub format: Format,
    /// The numbers need a format that the file does not state completely.
    pub guessed: bool,
    /// `.FileFunction` and its like, without the dot.
    pub attributes: Vec<(String, Vec<String>)>,
    pub problems: Vec<Problem>,
}

#[derive(Clone, Default)]
struct Tool {
    diameter: Option<f64>,
    plated: Option<bool>,
    function: Option<String>,
}

struct Reader {
    drill: Drill,
    /// A format from outside beats what the file says.
    fixed: bool,
    unit_known: bool,
    digits_known: bool,
    header: bool,
    tools: BTreeMap<u32, Tool>,
    current: Option<u32>,
    at: Point,
    /// Added to all coordinates.
    zero: Point,
    incremental: bool,
    /// Whether the machine mills, and how: the last of G00 to G03.
    route: Option<u32>,
    /// Said by comments for the tools that follow.
    plated: Option<bool>,
    function: Option<String>,
    /// First hole of a pattern that is repeated, and how far it has moved.
    pattern: Option<(usize, usize, Point)>,
    line: usize,
}

type Read = Result<(), String>;

pub fn read(text: &str) -> Drill {
    read_as(text, None)
}

/// With a format from outside, for files that state none or a wrong one.
pub fn read_as(text: &str, format: Option<Format>) -> Drill {
    let mut r = Reader {
        drill: Drill {
            holes: Vec::new(),
            format: format.unwrap_or(Format { mm: 25.4, whole: 2, fraction: 4, trailing_omitted: false }),
            guessed: false,
            attributes: Vec::new(),
            problems: Vec::new(),
        },
        fixed: format.is_some(),
        unit_known: false,
        digits_known: false,
        header: false,
        tools: BTreeMap::new(),
        current: None,
        at: (0.0, 0.0),
        zero: (0.0, 0.0),
        incremental: false,
        route: None,
        plated: None,
        function: None,
        pattern: None,
        line: 0,
    };
    r.scan_units(text);
    if let Err(what) = r.file(text) {
        r.drill.problems.push(Problem { line: r.line, what, fatal: true });
    }
    r.drill
}

impl Reader {
    /// Some files state the unit after the tools, whose sizes depend on it.
    fn scan_units(&mut self, text: &str) {
        let unit = |l: &str| -> Option<f64> {
            let l = l.trim();
            if l.starts_with("METRIC") || l.starts_with("M71") {
                Some(1.0)
            } else if l.starts_with("INCH") || l.starts_with("M72") {
                Some(25.4)
            } else {
                None
            }
        };
        if let Some(mm) = text.lines().take(5000).find_map(unit) {
            self.set_unit(mm);
        }
    }

    fn set_unit(&mut self, mm: f64) {
        self.unit_known = true;
        if !self.fixed && self.drill.format.mm != mm {
            let digits = if mm == 1.0 { (3, 3) } else { (2, 4) };
            let old = self.drill.format;
            let (whole, fraction) = if self.digits_known { (old.whole, old.fraction) } else { digits };
            self.drill.format = Format { mm, whole, fraction, ..old };
        }
    }

    fn set_digits(&mut self, whole: usize, fraction: usize) {
        if !self.fixed && whole + fraction > 0 && whole + fraction < 12 {
            self.digits_known = true;
            self.drill.format.whole = whole;
            self.drill.format.fraction = fraction;
        }
    }

    fn file(&mut self, text: &str) -> Read {
        for raw in text.lines() {
            self.line += 1;
            let line = raw.trim();
            if let Some(comment) = line.strip_prefix(';') {
                self.comment(comment.trim());
                continue;
            }
            let line = line.split(';').next().unwrap_or_default().trim();
            if line.is_empty() {
                continue;
            }
            if self.command(&line.to_ascii_uppercase())? {
                return Ok(());
            }
            if self.drill.holes.len() > MAX_HOLES {
                return Err(format!("more than {MAX_HOLES} holes"));
            }
        }
        Err("the file has no end mark (M30): it is cut off".into())
    }

    /// What programs tell each other where drilling machines do not look.
    fn comment(&mut self, text: &str) {
        let list = |t: &str| t.split(',').map(|f| f.trim().to_string()).collect::<Vec<String>>();
        if let Some(attribute) = text.strip_prefix("#@!").map(str::trim) {
            if let Some(t) = attribute.strip_prefix("TF.") {
                let mut fields = list(t).into_iter();
                let name = fields.next().unwrap_or_default();
                self.drill.attributes.push((name, fields.collect()));
            } else if let Some(t) = attribute.strip_prefix("TA.AperFunction") {
                let fields = list(t);
                self.function = fields.last().filter(|f| f.ends_with("Drill")).cloned();
                let says = |word: &str| fields.iter().any(|f| f == word);
                self.plated = if says("Plated") || says("PTH") {
                    Some(true)
                } else if says("NonPlated") || says("NPTH") {
                    Some(false)
                } else {
                    self.plated
                };
            }
            return;
        }
        let upper = text.to_ascii_uppercase();
        if let Some(kind) = upper.strip_prefix("TYPE=") {
            self.plated = Some(kind.trim() == "PLATED");
        }
        // `FILE_FORMAT=2:5`, `FORMAT={3:3/ absolute / metric / ..}`
        if let Some(at) = upper.find("FORMAT=") {
            let mut digits = upper[at + 7..].trim_start_matches('{').splitn(2, ':');
            let number = |t: Option<&str>| t.map(|t| t.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok());
            if let (Some(Some(a)), Some(Some(b))) = (number(digits.next()), number(digits.next())) {
                self.set_digits(a, b);
            }
        }
        self.tool_in_comment(&upper);
    }

    /// `T01 Holesize 1. = 12.000000 Tolerance = +0.0/-0.0 PLATED MILS Quantity = 124`
    fn tool_in_comment(&mut self, text: &str) {
        let Some((head, tail)) = text.split_once('=') else { return };
        let words: Vec<&str> = head.split_whitespace().collect();
        if !matches!(words[..], ["HOLESIZE", _] | [_, "HOLESIZE", _]) {
            return;
        }
        let digits = |t: &str| t.trim_start_matches('T').trim_end_matches('.').parse::<u32>().ok();
        let Some(number) = digits(words[0]).or_else(|| digits(words[words.len() - 1])) else { return };
        let size: Option<f64> = tail.split_whitespace().next().and_then(|t| t.parse().ok());
        let says = |word: &str| tail.split_whitespace().any(|w| w == word);
        let unit = if says("MILS") { 0.0254 } else { 1.0 };
        if !(says("MILS") || says("MM") || says("PLATED") || says("NON_PLATED")) {
            return;
        }
        let tool = self.tools.entry(number).or_default();
        tool.diameter = tool.diameter.or(size.map(|s| s * unit));
        tool.plated = if says("NON_PLATED") { Some(false) } else { says("PLATED").then_some(true) };
    }

    /// Whether the program ends here.
    fn command(&mut self, line: &str) -> Result<bool, String> {
        for (word, mm) in [("METRIC", 1.0), ("INCH", 25.4), ("M71", 1.0), ("M72", 25.4)] {
            if let Some(rest) = line.strip_prefix(word) {
                self.units(mm, rest);
                return Ok(false);
            }
        }
        match line {
            "%" | "M95" => {
                self.header = false;
                return Ok(false);
            }
            "M48" => {
                self.header = true;
                return Ok(false);
            }
            _ => {}
        }
        let instructions = [
            "FMAT", "VER", "ICI", "DETECT", "ATC", "TCST", "AFS", "CCW", "CP", "OSTOP", "OM48", "RSB", "SBK", "SG", "UP", "ZA", "ZC", "ZS",
            "Z+", "Z-", "R,", "M47", "M97", "M98",
        ];
        if line == "ICI,ON" || line == "ICI" {
            self.incremental = true;
            return Ok(false);
        }
        if instructions.iter().any(|i| line.starts_with(i)) {
            return Ok(false);
        }
        self.words(line)
    }

    /// `,LZ,000.000`
    fn units(&mut self, mm: f64, rest: &str) {
        self.set_unit(mm);
        for part in rest.split(',').map(str::trim) {
            match part {
                "LZ" | "TZ" if !self.fixed => self.drill.format.trailing_omitted = part == "LZ",
                _ => {
                    if let Some((a, b)) = part.split_once('.').filter(|_| part.chars().all(|c| c == '0' || c == '.')) {
                        self.set_digits(a.len(), b.len());
                    }
                }
            }
        }
    }

    fn words(&mut self, line: &str) -> Result<bool, String> {
        let all = split(line).ok_or_else(|| format!("`{}` is not known", shown(line)))?;
        let mut words = &all[..];
        if let [('T', number), rest @ ..] = words {
            self.tool(number, rest)?;
            // The first hole may stand on the same line.
            if !rest.iter().any(|(l, _)| matches!(l, 'X' | 'Y')) {
                return Ok(false);
            }
            words = rest;
        }
        let mut to: [Option<f64>; 2] = [None, None];
        let mut slot_from: Option<[Option<f64>; 2]> = None;
        let (mut offset, mut radius, mut repeat, mut end) = ([0.0, 0.0], None, None, false);
        let mut step = false;
        for (letter, value) in words {
            let code = || value.parse::<u32>().map_err(|_| format!("`{}` is not known", shown(line)));
            match letter {
                'X' | 'Y' => {
                    if to[usize::from(*letter == 'Y')].replace(self.coordinate(value)?).is_some() {
                        return Err(format!("`{}` names two places", shown(line)));
                    }
                }
                'I' => offset[0] = self.coordinate(value)?,
                'J' => offset[1] = self.coordinate(value)?,
                'A' => radius = Some(self.coordinate(value)?),
                'R' => repeat = Some(code()?),
                'G' => match code()? {
                    g @ 0..=3 => self.route = Some(g),
                    5 | 81 => self.route = None,
                    85 => slot_from = Some(std::mem::take(&mut to)),
                    90 => self.incremental = false,
                    91 => self.incremental = true,
                    92 | 93 => {
                        self.zero = (0.0, 0.0);
                        repeat = Some(0);
                    }
                    // Dwell time, compensation off, tool measurement.
                    4 | 40 | 7 => return Ok(false),
                    g => return Err(format!("`G{g:02}` is not supported")),
                },
                'M' => match code()? {
                    0 | 30 => end = true,
                    2 if words.iter().any(|(l, _)| matches!(l, 'X' | 'Y')) => step = true,
                    2 => end = true,
                    25 => self.pattern = Some((self.drill.holes.len(), usize::MAX, (0.0, 0.0))),
                    1 => {
                        if let Some((_, end, _)) = &mut self.pattern {
                            *end = self.drill.holes.len();
                        }
                    }
                    8 => self.pattern = None,
                    // Tool down and up, pauses, vacuum.
                    6 | 9 | 14..=18 | 50 => {}
                    m => return Err(format!("`M{m:02}` is not supported")),
                },
                'N' | 'F' | 'S' | 'B' | 'H' | 'C' => {}
                _ => return Err(format!("`{}` is not known", shown(line))),
            }
        }
        if end {
            return Ok(true);
        }
        if step {
            self.step((to[0].unwrap_or(0.0), to[1].unwrap_or(0.0)))?;
            return Ok(false);
        }
        if repeat == Some(0) {
            self.zero = (to[0].unwrap_or(0.0), to[1].unwrap_or(0.0));
            return Ok(false);
        }
        if to == [None, None] {
            return Ok(false);
        }
        if let Some(n) = repeat {
            return self.row(n, (to[0].unwrap_or(0.0), to[1].unwrap_or(0.0))).map(|()| false);
        }
        if let Some(from) = slot_from {
            self.at = self.moved(from);
        }
        let to = self.moved(to);
        let from = std::mem::replace(&mut self.at, to);
        match self.route {
            Some(0) => Ok(()),
            Some(1) => self.hole(from, self.at),
            Some(g) => self.mill_arc(from, g == 3, offset, radius),
            None if slot_from.is_some() => self.hole(from, self.at),
            None => self.hole(self.at, self.at),
        }?;
        Ok(false)
    }

    fn moved(&self, to: [Option<f64>; 2]) -> Point {
        let axis = |to: Option<f64>, at: f64, zero: f64| match to {
            Some(v) if self.incremental => at + v,
            Some(v) => zero + v,
            None => at,
        };
        (axis(to[0], self.at.0, self.zero.0), axis(to[1], self.at.1, self.zero.1))
    }

    /// Defines a tool in the header, defines and takes it in the program.
    fn tool(&mut self, number: &str, words: &[(char, String)]) -> Read {
        let number: u32 = number.parse().map_err(|_| format!("`T{number}` is no tool"))?;
        // Tool 0 puts the last one away, unless the file has one of that number.
        // Four digits carry an offset number.
        let number = if number > 999 { number / 100 } else { number };
        let size = words.iter().find(|(l, _)| *l == 'C').map(|(_, v)| v);
        let mm = self.drill.format.mm;
        let (plated, function) = (self.plated, self.function.clone());
        if let Some(size) = size {
            let value = if size.contains('.') { decimal(size)? * mm } else { self.coordinate(size)? };
            let tool = self.tools.entry(number).or_default();
            *tool = Tool { diameter: Some(value), plated: plated.or(tool.plated), function };
        }
        if !self.header || size.is_none() {
            self.current = Some(number).filter(|n| *n > 0 || self.tools.contains_key(n));
        }
        Ok(())
    }

    fn hole(&mut self, from: Point, to: Point) -> Read {
        let number = self.current.ok_or("a hole is drilled before a tool is chosen")?;
        let tool = self.tools.get(&number).cloned().unwrap_or_default();
        let diameter =
            tool.diameter.filter(|d| *d > 0.0).ok_or_else(|| format!("tool T{number} is used, but its diameter is not given"))?;
        self.drill.holes.push(Hole { from, to, diameter, plated: tool.plated, function: tool.function, span: None });
        Ok(())
    }

    fn mill_arc(&mut self, from: Point, ccw: bool, offset: [f64; 2], radius: Option<f64>) -> Read {
        let to = self.at;
        let centre = match radius {
            // The shorter of the two arcs with this radius.
            Some(r) => {
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let half = dx.hypot_(dy) / 2.0;
                if half == 0.0 || half > r + 0.01 {
                    return Err("an arc whose radius does not fit its ends".into());
                }
                let up = (r * r - half * half).max(0.0).sqrt() / (2.0 * half) * if ccw { 1.0 } else { -1.0 };
                ((from.0 + to.0) / 2.0 - dy * up, (from.1 + to.1) / 2.0 + dx * up)
            }
            None => (from.0 + offset[0], from.1 + offset[1]),
        };
        let edge = if centre == from { Edge { from, to, arc: None } } else { arc(from, to, centre, ccw) };
        points(&edge).windows(2).try_for_each(|w| self.hole(w[0], w[1]))
    }

    /// `R5X1.0`: five more holes, each 1.0 further.
    fn row(&mut self, times: u32, by: Point) -> Read {
        for _ in 0..times {
            self.at = (self.at.0 + by.0, self.at.1 + by.1);
            self.hole(self.at, self.at)?;
            if self.drill.holes.len() > MAX_HOLES {
                return Err(format!("more than {MAX_HOLES} holes"));
            }
        }
        Ok(())
    }

    /// Drills the pattern again, further by `by` than the last time.
    fn step(&mut self, by: Point) -> Read {
        let Some((first, end, moved)) = &mut self.pattern else {
            return Err("a pattern is repeated that never began".into());
        };
        *end = (*end).min(self.drill.holes.len());
        *moved = (moved.0 + by.0, moved.1 + by.1);
        let (range, by) = (*first..*end, *moved);
        if self.drill.holes.len() + range.len() > MAX_HOLES {
            return Err(format!("more than {MAX_HOLES} holes"));
        }
        let shift = |p: Point| (p.0 + by.0, p.1 + by.1);
        let again: Vec<Hole> = self.drill.holes[range].iter().map(|h| Hole { from: shift(h.from), to: shift(h.to), ..h.clone() }).collect();
        self.drill.holes.extend(again);
        Ok(())
    }

    fn coordinate(&mut self, value: &str) -> Result<f64, String> {
        let f = self.drill.format;
        let mm = if value.contains('.') {
            decimal(value)? * f.mm
        } else {
            self.drill.guessed |= !(self.digits_known && self.unit_known);
            let digits = value.trim_start_matches(['+', '-']);
            let sign = if value.starts_with('-') { -1.0 } else { 1.0 };
            let number: f64 = digits.parse().map_err(|_| format!("`{}` is no coordinate", shown(value)))?;
            let behind = if f.trailing_omitted { digits.len() as i32 - f.whole as i32 } else { f.fraction as i32 };
            sign * number * 10f64.powi_(-behind) * f.mm
        };
        if mm.abs() > 1e5 { Err(format!("coordinate `{}` lies outside any board", shown(value))) } else { Ok(mm) }
    }
}

/// Letters with the number behind each.
fn split(line: &str) -> Option<Vec<(char, String)>> {
    let mut out: Vec<(char, String)> = Vec::new();
    for c in line.chars().filter(|c| !c.is_whitespace() && *c != ',') {
        if c.is_ascii_uppercase() {
            out.push((c, String::new()));
        } else if c.is_ascii_digit() || matches!(c, '+' | '-' | '.') {
            out.last_mut()?.1.push(c);
        } else {
            return None;
        }
    }
    Some(out)
}

fn decimal(text: &str) -> Result<f64, String> {
    text.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("`{}` is no number", shown(text)))
}

fn shown(text: &str) -> String {
    let short: String = text.chars().filter(|c| !c.is_control()).take(30).collect();
    if short.len() < text.len() { format!("{short}...") } else { short }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hole_behind_its_tool() {
        let holes = |program: &str| {
            let drill = read(&format!("M48\nMETRIC\nT1C0.8\nT2C2.7\n%\n{program}M30\n"));
            assert!(drill.problems.is_empty(), "{:?}", drill.problems);
            drill.holes.iter().map(|h| (h.from, h.to, h.diameter)).collect::<Vec<_>>()
        };
        let apart = holes("T1\nX1.0Y2.0\nT2\nX3.5Y3.5\nX6.0\n");
        assert_eq!(apart.len(), 3);
        assert_eq!(holes("T1X1.0Y2.0\nT2X3.5Y3.5\nX6.0\n"), apart);
    }
}
